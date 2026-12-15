use crate::ast::{Cond, GlobPat, Layer, Limit, LimitTarget, Measure, RuleKind, Spec, StaticRule, Unless};
use crate::paths::{self, RootPaths};
use globset::{Glob, GlobBuilder, GlobMatcher};
use rayon::prelude::*;
use crate::resolve::Resolver;
use crate::syntax::{self, AstPat, Family, ImportKind, Lang, Source};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::cell::OnceCell;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Violation {
    pub file: String,
    pub line: usize,
    pub layer: String,
    pub rule: String,
    /// The offending source line, trimmed. `diff` uses it so that a second copy of
    /// an existing violation in the same file still counts as new.
    pub snippet: String,
    pub replacement: Option<String>,
    /// The rule's `as <id>`, if it has one.
    pub id: Option<String>,
    /// The reason from an `aspc-allow <id>: reason` comment that allows this break.
    pub allowed: Option<String>,
}

impl Violation {
    /// `file:line [layer] rule -> fix (id: x)`, as plain text for agents, hooks
    /// and files.
    pub fn render(&self) -> String {
        self.render_with(&Palette::plain())
    }

    /// The same line with terminal colours. `anstream` takes them out again when
    /// the output isn't a terminal or colour is turned off.
    pub fn render_styled(&self) -> String {
        self.render_with(&Palette::styled())
    }

    fn render_with(&self, p: &Palette) -> String {
        let Palette { loc, layer, rule, fix, id } = p;
        let base = format!("{loc}{}:{}{loc:#} {layer}[{}]{layer:#} {rule}{}{rule:#}", self.file, self.line, self.layer, self.rule);
        let base = match &self.replacement {
            // A one-word replacement names what to use; a sentence is shown as written.
            Some(rep) if rep.contains(char::is_whitespace) => format!("{base} {fix}-> {rep}{fix:#}"),
            Some(rep) => format!("{base} {fix}-> use {rep}{fix:#}"),
            None => base,
        };
        match &self.id {
            Some(i) => format!("{base} {id}(id: {i}){id:#}"),
            None => base,
        }
    }

    /// `file:line [layer] rule (id: x) allowed: reason`, for exception lists,
    /// with terminal colours.
    pub fn render_exception_styled(&self) -> String {
        self.render_exception_with(&Palette::styled())
    }

    fn render_exception_with(&self, p: &Palette) -> String {
        let Palette { loc, layer, rule, fix, id } = p;
        format!(
            "{loc}{}:{}{loc:#} {layer}[{}]{layer:#} {rule}{}{rule:#} {id}(id: {}){id:#} {fix}allowed: {}{fix:#}",
            self.file,
            self.line,
            self.layer,
            self.rule,
            self.id.as_deref().unwrap_or("-"),
            self.allowed.as_deref().unwrap_or("")
        )
    }
}

/// Styles for the parts of a violation line. The plain palette writes nothing.
struct Palette {
    loc: anstyle::Style,
    layer: anstyle::Style,
    rule: anstyle::Style,
    fix: anstyle::Style,
    id: anstyle::Style,
}

impl Palette {
    fn plain() -> Self {
        let none = anstyle::Style::new();
        Palette { loc: none, layer: none, rule: none, fix: none, id: none }
    }

    fn styled() -> Self {
        use anstyle::{AnsiColor, Style};
        Palette {
            loc: Style::new().bold(),
            layer: Style::new().fg_color(Some(AnsiColor::Magenta.into())),
            rule: Style::new().fg_color(Some(AnsiColor::Yellow.into())),
            fix: Style::new().fg_color(Some(AnsiColor::Green.into())),
            id: Style::new().dimmed(),
        }
    }
}

/// The comment marker that allows one break of a rule with an id.
pub const ALLOW_MARK: &str = "aspc-allow";

/// Finds `aspc-allow <id>: reason` on line `line` (1-based) or the line above.
/// `Some(Ok(reason))` when found with a reason, `Some(Err(()))` when the
/// reason is missing, `None` when there is no such comment.
fn allow_comment(content: &str, line: usize, id: &str) -> Option<Result<String, ()>> {
    if line == 0 {
        return None;
    }
    let lines: Vec<&str> = content.lines().collect();
    let wanted = format!("{ALLOW_MARK} {id}");
    for n in [line, line - 1] {
        let Some(text) = n.checked_sub(1).and_then(|i| lines.get(i)) else { continue };
        let Some(at) = text.find(&wanted) else { continue };
        let rest = &text[at + wanted.len()..];
        // `aspc-allow raw-button-x` is a different id.
        if rest.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
            continue;
        }
        let reason = rest
            .trim_start()
            .strip_prefix(':')
            .map(|r| {
                r.trim()
                    .trim_end_matches("*/")
                    .trim_end_matches("-->")
                    .trim_end_matches('}')
                    .trim()
                    .to_string()
            })
            .unwrap_or_default();
        return Some(if reason.is_empty() { Err(()) } else { Ok(reason) });
    }
    None
}

/// Every `aspc-allow <id>` in a file whose id no rule has: (line, id).
fn unknown_allows(content: &str, ids: &HashSet<String>) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    for (i, text) in content.lines().enumerate() {
        let mut rest = text;
        while let Some(at) = rest.find(ALLOW_MARK) {
            rest = &rest[at + ALLOW_MARK.len()..];
            let Some(after) = rest.strip_prefix(' ') else { continue };
            let id: String = after
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
                .collect();
            if !id.is_empty() && !ids.contains(&id) {
                out.push((i + 1, id));
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Globs
// ---------------------------------------------------------------------------

/// A path glob: `*` stays inside one folder, `**` crosses folders.
pub fn path_glob(pattern: &str) -> Result<GlobMatcher, String> {
    let pattern = pattern.trim_start_matches("./");
    GlobBuilder::new(pattern)
        .literal_separator(true)
        .build()
        .map(|g| g.compile_matcher())
        .map_err(|e| format!("invalid glob `{pattern}`: {e}"))
}

pub fn is_glob(p: &str) -> bool {
    p.contains(['*', '?', '[', '{'])
}

pub struct LayerMatcher {
    globs: Vec<(GlobMatcher, bool)>,
}

impl LayerMatcher {
    pub fn new(globs: &[GlobPat]) -> Result<Self, String> {
        let globs = globs
            .iter()
            .map(|g| path_glob(&g.pattern).map(|m| (m, g.exclude)))
            .collect::<Result<_, _>>()?;
        Ok(Self { globs })
    }

    /// True when a positive glob matches and no `not` glob does.
    pub fn matches(&self, path: &str) -> bool {
        if path.is_empty() {
            return false;
        }
        let mut positive = false;
        for (m, exclude) in &self.globs {
            if m.is_match(path) {
                if *exclude {
                    return false;
                }
                positive = true;
            }
        }
        positive
    }
}

// ---------------------------------------------------------------------------
// Imports
// ---------------------------------------------------------------------------

/// A compiled `import`/`!import` pattern.
pub enum ImportPat {
    Glob(GlobMatcher),
    Prefix(String),
}

impl ImportPat {
    pub fn new(p: &str) -> Result<Self, String> {
        if is_glob(p) {
            Glob::new(p)
                .map(|g| ImportPat::Glob(g.compile_matcher()))
                .map_err(|e| format!("invalid import pattern `{p}`: {e}"))
        } else {
            Ok(ImportPat::Prefix(p.to_string()))
        }
    }

    /// A pattern matches a module and everything under it: `react` matches `react`
    /// and `react/jsx-runtime` but not `react-dom` or `@/promotion`; `std` matches
    /// `std::fs`; `os` matches `os.path`. A pattern that already ends in a
    /// separator (`./`, `../`, `crate::`) is a plain prefix. Globs match the whole target.
    pub fn matches(&self, target: &str, family: Family) -> bool {
        match self {
            ImportPat::Glob(g) => g.is_match(target),
            ImportPat::Prefix(p) => {
                if p.is_empty() {
                    return false;
                }
                if target == p {
                    return true;
                }
                if p.ends_with('/') || p.ends_with("::") || (family == Family::Python && p.ends_with('.')) {
                    return target.starts_with(p.as_str());
                }
                let Some(rest) = target.strip_prefix(p.as_str()) else {
                    return false;
                };
                match family {
                    Family::Js => rest.starts_with('/'),
                    Family::Rust => rest.starts_with("::"),
                    Family::Python => rest.starts_with('.'),
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// lock
// ---------------------------------------------------------------------------

const LOCK_VERSION: u32 = 2;
const MAX_SIG_LINES: usize = 40;

#[derive(Serialize, Deserialize, Default, Debug, Clone)]
pub struct Lockfile {
    pub version: u32,
    /// `layer::file::symbol[#n]` -> full normalized signature
    pub signatures: BTreeMap<String, String>,
}

pub enum LockState {
    Missing,
    Ok(Lockfile),
    /// A v0.3.0 lockfile (hashes from an unstable hasher). It can't be compared;
    /// `aspc lock` rewrites it.
    OldFormat,
    Invalid(String),
}

pub fn lock_path(root: &Path) -> PathBuf {
    root.join(".aspc/.lock")
}

pub fn load_lockfile(root: &Path) -> LockState {
    parse_lockfile(fs::read(lock_path(root)).ok().as_deref())
}

/// Parse lockfile bytes (`None` when there is no lockfile).
fn parse_lockfile(raw: Option<&[u8]>) -> LockState {
    let Some(raw) = raw else {
        return LockState::Missing;
    };
    let Ok(raw) = std::str::from_utf8(raw) else {
        return LockState::Invalid("not UTF-8".into());
    };
    let value: serde_json::Value = match serde_json::from_str(raw) {
        Ok(v) => v,
        Err(e) => return LockState::Invalid(e.to_string()),
    };
    if value.get("version").is_none() {
        return LockState::OldFormat;
    }
    match serde_json::from_value::<Lockfile>(value) {
        Ok(l) if l.version == LOCK_VERSION => LockState::Ok(l),
        Ok(l) => LockState::Invalid(format!("unsupported lock version {}", l.version)),
        Err(e) => LockState::Invalid(e.to_string()),
    }
}

/// One locked declaration: its line, symbol name and normalized signature.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LockedSig {
    pub line: usize,
    pub symbol: String,
    pub sig: String,
}

fn lock_prefix(pat: &str) -> &str {
    pat.trim_end_matches('*').trim_end()
}

fn starts_with_prefix(line: &str, prefix: &str) -> bool {
    let Some(rest) = line.strip_prefix(prefix) else {
        return false;
    };
    rest.is_empty() || rest.starts_with(|c: char| c.is_whitespace() || matches!(c, '(' | '<' | '*'))
}

fn is_continuation(next: &str) -> bool {
    let t = next.trim_start();
    ["->", ":", "where", "|", "&", "=>", ")"]
        .iter()
        .any(|p| t.starts_with(p))
}

/// Reads the whole declaration starting at `lines[start]`: parameters and return
/// types spread over several lines are included, the body is not.
fn collect_signature(lines: &[&str], start: usize) -> String {
    let mut sig = String::new();
    let mut depth: i32 = 0; // () [] <> and type-level {}
    let mut prev_sig_char = ' ';
    'outer: for (k, raw) in lines.iter().enumerate().skip(start).take(MAX_SIG_LINES) {
        let line = raw.trim();
        let chars: Vec<char> = line.chars().collect();
        let mut j = 0;
        while j < chars.len() {
            let c = chars[j];
            let next = chars.get(j + 1).copied();
            if (c == '-' || c == '=') && next == Some('>') {
                sig.push(c);
                sig.push('>');
                prev_sig_char = '>';
                j += 2;
                continue;
            }
            if c == '/' && next == Some('/') {
                break; // trailing comment
            }
            match c {
                '(' | '[' | '<' => depth += 1,
                ')' | ']' | '>' => depth = (depth - 1).max(0),
                '{' => {
                    if depth == 0 && !matches!(prev_sig_char, ':' | '|' | '&' | ',' | '<' | '(') {
                        break 'outer; // the body starts here
                    }
                    depth += 1;
                }
                '}' => depth = (depth - 1).max(0),
                ';' if depth == 0 => break 'outer,
                _ => {}
            }
            sig.push(c);
            if !c.is_whitespace() {
                prev_sig_char = c;
            }
            j += 1;
        }
        sig.push(' ');
        if depth == 0 {
            match lines.get(k + 1) {
                Some(next) if is_continuation(next) => continue,
                _ => break,
            }
        }
    }
    let sig = sig.split_whitespace().collect::<Vec<_>>().join(" ");
    sig.trim_end_matches(['=', ' ']).trim().to_string()
}

fn symbol_after_prefix(sig: &str, prefix: &str) -> String {
    let rest = sig[prefix.len().min(sig.len())..].trim_start_matches(|c: char| c.is_whitespace() || c == '*');
    let rest = rest.strip_prefix("async ").unwrap_or(rest).trim_start();
    let name: String = rest.chars().take_while(|&c| syntax::is_ident_char(c)).collect();
    if name.is_empty() {
        "default".into()
    } else {
        name
    }
}

pub fn extract_locked_signatures(content: &str, patterns: &[String]) -> Vec<LockedSig> {
    let lines: Vec<&str> = content.lines().collect();
    let mut found = Vec::new();
    let mut seen: HashMap<String, usize> = HashMap::new();
    for (idx, raw) in lines.iter().enumerate() {
        let line = raw.trim();
        if line.starts_with("//") || line.starts_with('#') || line.starts_with('*') {
            continue;
        }
        // Longest matching prefix wins, so `export default function *` beats `export *`.
        let Some(prefix) = patterns
            .iter()
            .map(|p| lock_prefix(p))
            .filter(|p| !p.is_empty() && starts_with_prefix(line, p))
            .max_by_key(|p| p.len())
        else {
            continue;
        };
        let sig = collect_signature(&lines, idx);
        let base = symbol_after_prefix(&sig, prefix);
        let n = seen.entry(base.clone()).or_insert(0);
        *n += 1;
        let symbol = if *n == 1 { base } else { format!("{base}#{n}") };
        found.push(LockedSig {
            line: idx + 1,
            symbol,
            sig,
        });
    }
    found
}

fn lock_key(layer: &str, file: &str, symbol: &str) -> String {
    format!("{layer}::{file}::{symbol}")
}

/// Splits `layer::file::symbol` back into its parts.
fn split_lock_key(key: &str) -> Option<(&str, &str, &str)> {
    let (layer, rest) = key.split_once("::")?;
    let (file, symbol) = rest.rsplit_once("::")?;
    Some((layer, file, symbol))
}

// ---------------------------------------------------------------------------
// Compiled layers
// ---------------------------------------------------------------------------

enum CompiledRule<'a> {
    Import { rule: &'a StaticRule, pats: Vec<ImportPat>, allow: bool },
    Regex { rule: &'a StaticRule, res: Vec<(String, Regex)> },
    Ast { rule: &'a StaticRule, pats: Vec<(String, AstPat)> },
    Lock(&'a StaticRule),
    Test(&'a StaticRule),
    /// `uses`: layers this layer may import from (empty for `uses none`).
    Uses { rule: &'a StaticRule, allowed: Vec<String> },
}

struct CompiledLayer<'a> {
    layer: &'a Layer,
    matcher: LayerMatcher,
    rules: Vec<CompiledRule<'a>>,
}

fn compile_layers(spec: &Spec) -> Result<Vec<CompiledLayer<'_>>, String> {
    spec.layers
        .iter()
        .map(|layer| {
            let matcher = LayerMatcher::new(&layer.globs).map_err(|e| format!("layer `{}`: {e}", layer.name))?;
            let rules = layer.rules.iter().map(compile_rule).collect::<Result<_, String>>()?;
            Ok(CompiledLayer { layer, matcher, rules })
        })
        .collect()
}

fn compile_rule(rule: &StaticRule) -> Result<CompiledRule<'_>, String> {
    let at = format!("{}:{}", rule.source, rule.line);
    Ok(match rule.kind {
        RuleKind::Import | RuleKind::AllowImport => CompiledRule::Import {
            rule,
            pats: rule
                .patterns
                .iter()
                .map(|p| ImportPat::new(p).map_err(|e| format!("{at}: {e}")))
                .collect::<Result<_, _>>()?,
            allow: rule.kind == RuleKind::AllowImport,
        },
        RuleKind::Regex => CompiledRule::Regex {
            rule,
            res: rule
                .patterns
                .iter()
                .map(|p| {
                    Regex::new(p)
                        .map(|r| (p.clone(), r))
                        .map_err(|e| format!("{at}: invalid regex `{p}`: {e}"))
                })
                .collect::<Result<_, _>>()?,
        },
        RuleKind::Ast => CompiledRule::Ast {
            rule,
            pats: rule.patterns.iter().map(|p| (p.clone(), AstPat::new(p))).collect(),
        },
        RuleKind::Lock => CompiledRule::Lock(rule),
        RuleKind::Test => CompiledRule::Test(rule),
        RuleKind::Uses => CompiledRule::Uses {
            rule,
            allowed: rule.patterns.iter().filter(|p| p.as_str() != "none").cloned().collect(),
        },
    })
}

/// The file type a layer's files have, read from a glob like `src/**/*.tsx` or `*.{tsx,ts}`.
fn layer_ext(layer: &Layer) -> Option<String> {
    layer.globs.iter().filter(|g| !g.exclude).find_map(|g| {
        let last = g.pattern.rsplit('/').next()?;
        let ext = last.rsplit_once("*.")?.1;
        let ext = ext.trim_start_matches('{').split([',', '}']).next()?.trim();
        (!ext.is_empty() && ext.chars().all(|c| c.is_ascii_alphanumeric())).then(|| ext.to_ascii_lowercase())
    })
}

/// Runs every `fails:` / `passes:` example of a layer's rules. Each example is
/// checked as a file of its own, against its rule alone.
pub fn run_self_tests(layer: &Layer) -> Result<(), String> {
    if layer.rules.iter().all(|r| r.examples.is_empty()) {
        return Ok(());
    }
    let resolver = Resolver::new(Path::new("."));
    let locks = LockState::Missing;
    for rule in layer.rules.iter().filter(|r| !r.examples.is_empty()) {
        let mut alone = rule.clone();
        alone.id = None; // an `aspc-allow` comment in an example allows nothing
        alone.examples.clear();
        let compiled = compile_rule(&alone)?;
        let one = Layer { rules: vec![alone.clone()], guides: Vec::new(), limits: Vec::new(), ..layer.clone() };
        let cl = CompiledLayer {
            layer: &one,
            matcher: LayerMatcher::new(&[]).map_err(|e| format!("layer `{}`: {e}", layer.name))?,
            rules: vec![compiled],
        };
        let ctx = CheckCtx { layers: &[], resolver: &resolver, locks: &locks };
        let text = format!("{}{}", rule.kind.keyword(), if rule.patterns.is_empty() { String::new() } else { format!(" {}", rule.patterns.join(", ")) });
        for ex in &rule.examples {
            let at = format!("{}:{}", rule.source, ex.line);
            let ext = ex.ext.clone().or_else(|| layer_ext(layer)).ok_or_else(|| {
                format!(
                    "{at}: can't tell this example's file type from layer `{}`; write it like `{} tsx: \"...\"`",
                    layer.name,
                    if ex.fails { "fails" } else { "passes" }
                )
            })?;
            let rel = format!("aspc-example.{ext}");
            // Without the grammar the example can't be judged: the text fallback
            // may disagree with a full build, and the missing-grammar break would
            // count as a match. Skip it before checking, so it isn't recorded as a
            // missing grammar either. A full build still runs it.
            let lang = Lang::of(&rel);
            if lang.missing_grammar().is_some() && needs_tree(&cl, lang, &rel) {
                continue;
            }
            let mut out = Vec::new();
            let mut keys = Vec::new();
            check_file(&cl, &ctx, &rel, &ex.code, &mut out, &mut keys);
            match (ex.fails, out.first()) {
                (true, None) => {
                    return Err(format!("{at}: self-test failed: this `fails` example doesn't break `{text}`, so the rule may match nothing"))
                }
                (false, Some(v)) => {
                    return Err(format!("{at}: self-test failed: this `passes` example breaks `{text}` on its line {}", v.line))
                }
                _ => {}
            }
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// check
// ---------------------------------------------------------------------------

fn snippet_of(content: &str, line: usize) -> String {
    content.lines().nth(line.saturating_sub(1)).unwrap_or("").trim().to_string()
}

/// What a file's checks need to know beyond the file itself.
struct CheckCtx<'a, 'l> {
    layers: &'a [CompiledLayer<'l>],
    resolver: &'a Resolver,
    locks: &'a LockState,
}

/// True when checking `rel` against this layer reads the syntax tree: an
/// import or `uses` rule, an `!ast` pattern that isn't plain text, or a
/// function limit that applies to the file. Without the grammar, those results
/// would differ from a full build's.
fn needs_tree(cl: &CompiledLayer, lang: Lang, rel: &str) -> bool {
    let ext = Path::new(rel).extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    cl.rules.iter().any(|cr| match cr {
        CompiledRule::Import { .. } | CompiledRule::Uses { .. } => true,
        CompiledRule::Ast { pats, .. } => pats.iter().any(|(_, p)| p.uses_tree(lang)),
        _ => false,
    }) || cl.layer.limits.iter().any(|l| {
        matches!(l.target, LimitTarget::Functions) && l.cond.applies(&ext) && !path_excepted(&l.unless, rel)
    })
}

fn check_file(cl: &CompiledLayer, ctx: &CheckCtx, rel: &str, content: &str, out: &mut Vec<Violation>, seen_keys: &mut Vec<String>) {
    let locks = ctx.locks;
    let lang = Lang::of(rel);
    let family = lang.family();
    let layer = &cl.layer.name;
    // Parsed once, and only when an import or !ast rule needs the tree.
    let parsed: OnceCell<Source> = OnceCell::new();
    let source = || parsed.get_or_init(|| Source::parse(content, lang));
    // The id of the rule being checked, so `push` can look for its `aspc-allow`.
    let current_id: std::cell::RefCell<Option<String>> = std::cell::RefCell::new(None);
    let mut push = |line: usize, rule: String, replacement: &Option<String>| {
        let id = current_id.borrow().clone();
        let (rule, allowed) = match id.as_deref().and_then(|i| allow_comment(content, line, i)) {
            Some(Ok(reason)) => (rule, Some(reason)),
            Some(Err(())) => (format!("{rule} (`{ALLOW_MARK}` needs a reason after `:`)"), None),
            None => (rule, None),
        };
        out.push(Violation {
            file: rel.to_string(),
            line,
            layer: layer.clone(),
            snippet: snippet_of(content, line),
            rule,
            replacement: replacement.clone(),
            id,
            allowed,
        });
    };

    for cr in &cl.rules {
        let rule_id = match cr {
            CompiledRule::Import { rule, .. }
            | CompiledRule::Regex { rule, .. }
            | CompiledRule::Ast { rule, .. }
            | CompiledRule::Uses { rule, .. } => rule.id.clone(),
            CompiledRule::Lock(rule) | CompiledRule::Test(rule) => rule.id.clone(),
        };
        *current_id.borrow_mut() = rule_id;
        match cr {
            CompiledRule::Import { rule, pats, allow } => {
                for imp in syntax::imports(source()) {
                    match (&imp.target, *allow) {
                        // A module name aspc can't read can't be shown to be on the list.
                        (None, true) => push(
                            imp.line,
                            format!("import <dynamic> (not a literal, so not checkable against allowlist: {})", rule.patterns.join(", ")),
                            &rule.replacement,
                        ),
                        (None, false) => {}
                        (Some(target), true) => {
                            if imp.kind == ImportKind::Import && !pats.iter().any(|p| p.matches(target, family)) {
                                push(
                                    imp.line,
                                    format!("import {target} (not in allowlist: {})", rule.patterns.join(", ")),
                                    &rule.replacement,
                                );
                            }
                        }
                        (Some(target), false) => {
                            if pats.iter().any(|p| p.matches(target, family)) {
                                push(imp.line, format!("!import {target}"), &rule.replacement);
                            }
                        }
                    }
                }
            }
            CompiledRule::Regex { rule, res } => {
                for (pat, re) in res {
                    for (idx, line) in content.lines().enumerate() {
                        if re.is_match(line) {
                            push(idx + 1, format!("!regex {pat}"), &rule.replacement);
                        }
                    }
                }
            }
            CompiledRule::Ast { rule, pats } => {
                for (raw, pat) in pats {
                    for line in syntax::ast_lines(source(), pat) {
                        push(line, format!("!ast {raw}"), &rule.replacement);
                    }
                }
            }
            CompiledRule::Lock(rule) => {
                let empty = BTreeMap::new();
                let approved = match locks {
                    LockState::Ok(lock) => &lock.signatures,
                    LockState::Missing => &empty, // nothing approved yet
                    _ => continue,                // reported once by the caller
                };
                for s in extract_locked_signatures(content, &rule.patterns) {
                    let key = lock_key(layer, rel, &s.symbol);
                    match approved.get(&key) {
                        None => push(
                            s.line,
                            format!("lock unapproved signature `{}` (run `aspc lock` to approve)", s.sig),
                            &rule.replacement,
                        ),
                        Some(was) if was != &s.sig => push(
                            s.line,
                            format!("lock signature drift on `{}`: was `{was}`, now `{}`", s.symbol, s.sig),
                            &rule.replacement,
                        ),
                        _ => {}
                    }
                    seen_keys.push(key);
                }
            }
            CompiledRule::Test(_) => {} // checked once per layer, below
            CompiledRule::Uses { rule, allowed } => {
                // Both statements and inline Rust paths: `crate::ui::button()` uses
                // the ui layer as much as `use crate::ui::button` does.
                let mut seen: HashSet<(usize, String)> = HashSet::new();
                for imp in syntax::imports(source()) {
                    let Some(target) = &imp.target else { continue };
                    let Some(file) = ctx.resolver.resolve(rel, target, family) else { continue };
                    let owners: Vec<&str> = ctx
                        .layers
                        .iter()
                        .filter(|l| l.matcher.matches(&file) && !l.matcher.matches(rel))
                        .map(|l| l.layer.name.as_str())
                        .collect();
                    // Unlayered files, and files that are also in this layer, are fine.
                    // A layer that also holds the importing file (a catch-all like
                    // `secrets **/*.ts`) is shared ground, not another layer.
                    if owners.is_empty() || owners.contains(&layer.as_str()) {
                        continue;
                    }
                    if owners.iter().any(|o| allowed.iter().any(|a| a == o)) {
                        continue;
                    }
                    if !seen.insert((imp.line, file.clone())) {
                        continue;
                    }
                    let list = if allowed.is_empty() { "none".to_string() } else { allowed.join(", ") };
                    push(
                        imp.line,
                        format!("uses {target} (in layer {}, not in: {list})", owners.join(", ")),
                        &rule.replacement,
                    );
                }
            }
        }
    }

    let ext = Path::new(rel).extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    if let Some((name, feature)) = lang.missing_grammar()
        && needs_tree(cl, lang, rel)
    {
        syntax::note_missing(lang);
        *current_id.borrow_mut() = None;
        push(1, missing_grammar_rule(name, feature), &None);
    }
    for limit in &cl.layer.limits {
        if !limit.cond.applies(&ext) || path_excepted(&limit.unless, rel) {
            continue;
        }
        *current_id.borrow_mut() = limit.id.clone();
        let head = format!(
            "limit {} {} {}{}",
            limit.target.keyword(),
            limit.measure.keyword(),
            limit.max,
            limit.cond.label()
        );
        match limit.target {
            LimitTarget::Files => {
                let (n, what) = match limit.measure {
                    Measure::Chars => (content.chars().count(), "has"),
                    _ => (content.lines().count(), "is"),
                };
                if n > limit.max {
                    push(1, format!("{head} (file {what} {n} {})", limit.measure.keyword()), &limit.replacement);
                }
            }
            LimitTarget::Functions => {
                for f in syntax::functions(source()) {
                    if name_excepted(&limit.unless, &f.name) {
                        continue;
                    }
                    let n = match limit.measure {
                        Measure::Lines => f.lines,
                        Measure::Params => f.params,
                        Measure::Chars => f.chars,
                    };
                    if n > limit.max {
                        push(
                            f.line,
                            format!("{head} ({} has {n} {})", f.name, limit.measure.keyword()),
                            &limit.replacement,
                        );
                    }
                }
            }
        }
    }
}

/// True when `rel` (root-relative) matches one of the limit's `unless path in` patterns.
fn path_excepted(u: &Unless, rel: &str) -> bool {
    u.paths.iter().any(|p| path_glob(p).is_ok_and(|g| g.is_match(rel)))
}

/// True when a function's name matches one of the limit's `unless name in` patterns.
/// `*` matches any run of characters, so `render*` covers `renderRow`.
fn name_excepted(u: &Unless, name: &str) -> bool {
    u.names.iter().any(|p| Glob::new(p).is_ok_and(|g| g.compile_matcher().is_match(name)))
}

/// Checks the whole tree.
/// Every violation, leaving out those recorded in `.aspc/baseline` and those
/// allowed by an `aspc-allow` comment.
pub fn run_check(spec: &Spec, root: &Path) -> Result<Vec<Violation>, String> {
    Ok(run_check_report(spec, root, false)?.violations)
}

pub struct CheckReport {
    pub violations: Vec<Violation>,
    /// Breaks allowed by an `aspc-allow <id>: reason` comment.
    pub exceptions: Vec<Violation>,
    /// Baseline entries that no longer occur.
    pub fixed: usize,
}

/// With `cache`, files that haven't changed since the last cached run reuse
/// their results from `.aspc/cache` (see `cache.rs`). `aspc check` uses it.
pub fn run_check_report(spec: &Spec, root: &Path, cache: bool) -> Result<CheckReport, String> {
    let (exceptions, all): (Vec<Violation>, Vec<Violation>) =
        run_check_all(spec, root, cache)?.into_iter().partition(|v| v.allowed.is_some());
    let mut base = load_baseline(root)?;
    let violations = apply_baseline(all, &mut base);
    Ok(CheckReport { violations, exceptions, fixed: base.values().sum() })
}

/// Every violation, baseline or not. `aspc baseline` records these.
pub fn run_check_raw(spec: &Spec, root: &Path) -> Result<Vec<Violation>, String> {
    run_check_all(spec, root, false)
}

fn run_check_all(spec: &Spec, root: &Path, cache: bool) -> Result<Vec<Violation>, String> {
    // One read of the lockfile serves both the check and the cache key, so a
    // concurrent `aspc lock` can't file old results under the new lock.
    let lock_raw = fs::read(lock_path(root)).ok();
    let locks = parse_lockfile(lock_raw.as_deref());
    let cache_lock = cache.then(|| lock_raw.clone().unwrap_or_default());
    run_check_inner(spec, root, &locks, None, cache_lock.as_deref())
}

/// Checks only `only` (root-relative paths). Used by the `write` hook's `load`,
/// so one edit doesn't re-scan the repository. Baseline entries are left out.
pub fn run_check_paths(spec: &Spec, root: &Path, only: &[String]) -> Result<Vec<Violation>, String> {
    let set: HashSet<String> = only.iter().cloned().collect();
    let all: Vec<Violation> = run_check_with(spec, root, &load_lockfile(root), Some(&set))?
        .into_iter()
        .filter(|v| v.allowed.is_none())
        .collect();
    let mut base = load_baseline(root)?;
    Ok(apply_baseline(all, &mut base))
}

// ---------------------------------------------------------------------------
// Baseline: known violations that don't fail checks or stop the agent
// ---------------------------------------------------------------------------

pub fn baseline_path(root: &Path) -> PathBuf {
    root.join(".aspc/baseline")
}

const BASELINE_HEADER: &str = "# aspc baseline: known rule breaks that don't fail `aspc check` or stop the agent.\n\
# Edited by a human only. After fixing some, run `aspc baseline --prune`.\n\
# file<TAB>layer<TAB>rule<TAB>source line (no line numbers, so moving code keeps its entry)\n";

/// An entry matches a violation by file, layer, rule and source line, not by
/// line number, so code moving up or down doesn't turn old breaks into new ones.
fn baseline_key(v: &Violation) -> String {
    let clean = |t: &str| t.replace(['\t', '\n', '\r'], " ");
    format!("{}\t{}\t{}\t{}", clean(&v.file), clean(&v.layer), clean(&v.rule), clean(&v.snippet))
}

/// Entry -> how many times it is recorded. A missing file is an empty baseline.
pub fn load_baseline(root: &Path) -> Result<HashMap<String, usize>, String> {
    let Ok(raw) = fs::read_to_string(baseline_path(root)) else {
        return Ok(HashMap::new());
    };
    let mut out = HashMap::new();
    for (i, line) in raw.lines().enumerate() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        if line.split('\t').count() != 4 {
            return Err(format!(
                ".aspc/baseline:{}: expected 4 tab-separated fields; rewrite it with `aspc baseline`",
                i + 1
            ));
        }
        *out.entry(line.to_string()).or_insert(0) += 1;
    }
    Ok(out)
}

/// Drops each violation that has an unused baseline entry, using that entry up.
/// What is left in `base` afterwards no longer occurs.
fn apply_baseline(vs: Vec<Violation>, base: &mut HashMap<String, usize>) -> Vec<Violation> {
    if base.is_empty() {
        return vs;
    }
    vs.into_iter()
        .filter(|v| match base.get_mut(&baseline_key(v)) {
            Some(n) if *n > 0 => {
                *n -= 1;
                false
            }
            _ => true,
        })
        .collect()
}

fn write_baseline(root: &Path, keys: &[String]) -> Result<(), String> {
    let mut keys = keys.to_vec();
    keys.sort();
    let mut text = BASELINE_HEADER.to_string();
    for k in &keys {
        text.push_str(k);
        text.push('\n');
    }
    let p = baseline_path(root);
    if let Some(dir) = p.parent() {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    fs::write(&p, text).map_err(|e| format!("{}: {e}", p.display()))
}

/// Records every current violation. Returns how many.
/// The rule text for a file whose grammar this binary leaves out.
fn missing_grammar_rule(name: &str, feature: &str) -> String {
    format!("{MISSING_GRAMMAR} {name} grammar, which this aspc build leaves out; rebuild with `--features {feature}`")
}

const MISSING_GRAMMAR: &str = "needs the";

/// True for the break that [`missing_grammar_rule`] makes.
pub fn is_missing_grammar(v: &Violation) -> bool {
    v.id.is_none() && v.rule.starts_with(MISSING_GRAMMAR) && v.rule.contains("grammar, which this aspc build leaves out")
}

/// A baseline written by a build without some grammars would record breaks
/// that a full build sees differently, so it isn't written.
fn refuse_missing_grammars(vs: &[Violation]) -> Result<(), String> {
    match vs.iter().find(|v| is_missing_grammar(v)) {
        Some(v) => Err(format!("{}: {}; the baseline was not changed", v.file, v.rule)),
        None => Ok(()),
    }
}

pub fn record_baseline(spec: &Spec, root: &Path) -> Result<usize, String> {
    let vs = run_check_raw(spec, root)?;
    refuse_missing_grammars(&vs)?;
    let keys: Vec<String> = vs
        .iter()
        .filter(|v| v.allowed.is_none())
        .map(baseline_key)
        .collect();
    write_baseline(root, &keys)?;
    Ok(keys.len())
}

/// Removes entries that no longer occur, and never adds any. Returns (removed, left).
pub fn prune_baseline(spec: &Spec, root: &Path) -> Result<(usize, usize), String> {
    let mut base = load_baseline(root)?;
    let before: usize = base.values().sum();
    let mut keep = Vec::new();
    let vs = run_check_raw(spec, root)?;
    refuse_missing_grammars(&vs)?;
    for v in vs.into_iter().filter(|v| v.allowed.is_none()) {
        let k = baseline_key(&v);
        if let Some(n) = base.get_mut(&k)
            && *n > 0 {
                *n -= 1;
                keep.push(k);
            }
    }
    if before > 0 {
        write_baseline(root, &keep)?;
    }
    Ok((before - keep.len(), keep.len()))
}

pub fn run_check_with(
    spec: &Spec,
    root: &Path,
    locks: &LockState,
    only: Option<&HashSet<String>>,
) -> Result<Vec<Violation>, String> {
    run_check_inner(spec, root, locks, only, None)
}

/// One file's violations, its `lock` keys, the layers it is in, and what to
/// cache for it.
type FileResult = (Vec<Violation>, Vec<String>, Vec<usize>, Option<crate::cache::Entry>);

fn run_check_inner(
    spec: &Spec,
    root: &Path,
    locks: &LockState,
    only: Option<&HashSet<String>>,
    cache_lock: Option<&[u8]>,
) -> Result<Vec<Violation>, String> {
    // `cache_lock` is the lockfile bytes that `locks` was parsed from; `Some`
    // turns the cache on.
    let cache_lock = cache_lock.filter(|_| only.is_none());
    let layers = compile_layers(spec)?;
    let has_lock_rules = layers
        .iter()
        .any(|l| l.rules.iter().any(|r| matches!(r, CompiledRule::Lock(_))));

    let mut all = Vec::new();
    if has_lock_rules {
        match locks {
            LockState::Missing | LockState::Ok(_) => {}
            LockState::OldFormat => all.push(Violation {
                file: ".aspc/.lock".into(),
                line: 0,
                layer: "-".into(),
                rule: "lockfile is in the 0.3.0 format; run `aspc lock` once to rewrite it".into(),
                snippet: String::new(),
                replacement: None,
                id: None,
                allowed: None,
            }),
            LockState::Invalid(e) => return Err(format!(".aspc/.lock: {e}")),
        }
    }

    let files: Vec<(PathBuf, String)> = paths::walk_files(root)
        .into_iter()
        .filter_map(|p| {
            let rel = paths::to_posix(p.strip_prefix(root).ok()?);
            Some((p, rel))
        })
        .filter(|(_, rel)| only.is_none_or(|o| o.contains(rel)))
        .collect();

    let rule_ids: HashSet<String> = layers
        .iter()
        .flat_map(|l| {
            l.layer
                .rules
                .iter()
                .filter_map(|r| r.id.clone())
                .chain(l.layer.limits.iter().filter_map(|x| x.id.clone()))
        })
        .collect();
    // Everything a cached result can depend on beyond its own file.
    let mut snapshot = std::collections::HashMap::new();
    let cache_key = cache_lock.map(|lock_raw| {
        let spec_text = format!("{spec:?}");
        let mut list = String::new();
        let mut dirs = std::collections::BTreeSet::new();
        for (_, rel) in &files {
            list.push_str(rel);
            list.push('\n');
            let mut dir = rel.rsplit_once('/').map_or("", |(d, _)| d);
            loop {
                if !dirs.insert(dir.to_string()) {
                    break;
                }
                match dir.rsplit_once('/') {
                    Some((up, _)) => dir = up,
                    None if dir.is_empty() => break,
                    None => dir = "",
                }
            }
        }
        // The resolver reads these whether or not git ignores them, in each
        // file's folder and every folder above it. Read each once and hand
        // the same bytes to the resolver, so the key and the check agree.
        let mut configs = Vec::new();
        for dir in &dirs {
            for name in crate::resolve::CONFIG_FILES {
                let rel = if dir.is_empty() { name.to_string() } else { format!("{dir}/{name}") };
                configs.extend_from_slice(rel.as_bytes());
                let path = root.join(&rel);
                // A file that exists but can't be read still counts as there
                // (the Rust resolver only needs Cargo.toml to exist); its
                // contents are then empty.
                let bytes = match fs::read(&path) {
                    Ok(bytes) => {
                        configs.push(1);
                        configs.extend_from_slice(&crate::cache::hash(&bytes).to_le_bytes());
                        Some(bytes)
                    }
                    Err(_) if path.is_file() => {
                        configs.push(2);
                        Some(Vec::new())
                    }
                    Err(_) => {
                        configs.push(0);
                        None
                    }
                };
                snapshot.insert(rel, bytes);
            }
        }
        crate::cache::key([spec_text.as_bytes(), lock_raw, list.as_bytes(), &configs])
    });
    let resolver = Resolver::with_snapshot(root, snapshot);
    let ctx = CheckCtx { layers: &layers, resolver: &resolver, locks };
    let cached = cache_key.map(|k| crate::cache::load(root, k)).unwrap_or_default();

    let per_file: Vec<FileResult> = files
        .par_iter()
        .map(|(path, rel)| {
            let matching: Vec<usize> = layers
                .iter()
                .enumerate()
                .filter(|(_, l)| l.matcher.matches(rel))
                .map(|(i, _)| i)
                .collect();
            let mut vs = Vec::new();
            let mut keys = Vec::new();
            if matching.is_empty() {
                return (vs, keys, matching, None);
            }
            let Ok(content) = fs::read_to_string(path) else {
                return (vs, keys, matching, None); // binary or unreadable
            };
            let hash = cache_lock.is_some().then(|| crate::cache::hash(content.as_bytes()));
            if let (Some(h), Some(hit)) = (hash, cached.get(rel))
                && hit.hash == h
            {
                return (hit.violations.clone(), hit.lock_keys.clone(), matching, Some(hit.clone()));
            }
            for &i in &matching {
                check_file(&layers[i], &ctx, rel, &content, &mut vs, &mut keys);
            }
            // An `aspc-allow` for an id no rule has allows nothing; say so.
            for (line, id) in unknown_allows(&content, &rule_ids) {
                vs.push(Violation {
                    file: rel.clone(),
                    line,
                    layer: "-".into(),
                    rule: format!("{ALLOW_MARK} `{id}`: no rule has this id"),
                    snippet: snippet_of(&content, line),
                    replacement: None,
                    id: None,
                    allowed: None,
                });
            }
            let entry = hash.map(|hash| crate::cache::Entry {
                hash,
                violations: vs.clone(),
                lock_keys: keys.clone(),
            });
            (vs, keys, matching, entry)
        })
        .collect();

    if let Some(k) = cache_key {
        let entries = files
            .iter()
            .zip(&per_file)
            .filter_map(|((_, rel), r)| Some((rel.clone(), r.3.clone()?)))
            .collect();
        crate::cache::save(root, k, entries);
    }

    let mut seen_keys = HashSet::new();
    let mut layer_hit = vec![false; layers.len()];
    for (vs, keys, matching, _) in per_file {
        all.extend(vs);
        seen_keys.extend(keys);
        for i in matching {
            layer_hit[i] = true;
        }
    }

    // `test` rules: once per layer, reported at the rule itself, only when the
    // layer covers at least one file.
    for (i, cl) in layers.iter().enumerate() {
        if !layer_hit[i] {
            continue;
        }
        for cr in &cl.rules {
            let CompiledRule::Test(rule) = cr else { continue };
            for test_path in &rule.patterns {
                let ok = RootPaths::new(root)
                    .inside(test_path)
                    .is_some_and(|rel| root.join(rel).is_file());
                if !ok {
                    all.push(Violation {
                        file: rule.source.clone(),
                        line: rule.line,
                        layer: cl.layer.name.clone(),
                        rule: format!("test missing `{test_path}`"),
                        snippet: format!("test {test_path}"),
                        replacement: rule.replacement.clone(),
                        id: None,
                        allowed: None,
                    });
                }
            }
        }
    }

    // Locked symbols that disappeared (deleted, renamed, or no longer exported).
    if let LockState::Ok(lock) = locks {
        let lock_layers: HashSet<&str> = layers
            .iter()
            .filter(|l| l.rules.iter().any(|r| matches!(r, CompiledRule::Lock(_))))
            .map(|l| l.layer.name.as_str())
            .collect();
        for (key, was) in &lock.signatures {
            let Some((layer, file, symbol)) = split_lock_key(key) else { continue };
            if !lock_layers.contains(layer) || seen_keys.contains(key) {
                continue;
            }
            if only.is_some_and(|o| !o.contains(file)) {
                continue;
            }
            all.push(Violation {
                file: file.to_string(),
                line: 0,
                layer: layer.to_string(),
                rule: format!("lock removed `{symbol}` (was `{was}`); run `aspc lock` if intended"),
                snippet: was.clone(),
                replacement: None,
                id: None,
                allowed: None,
            });
        }
    }

    all.sort_by(|a, b| a.file.cmp(&b.file).then(a.line.cmp(&b.line)).then(a.rule.cmp(&b.rule)));
    Ok(all)
}

pub fn write_lockfile(spec: &Spec, root: &Path) -> Result<usize, String> {
    let layers = compile_layers(spec)?;
    let mut signatures = BTreeMap::new();
    let files = paths::walk_files(root);
    for cl in &layers {
        let pats: Vec<&StaticRule> = cl
            .rules
            .iter()
            .filter_map(|r| if let CompiledRule::Lock(r) = r { Some(*r) } else { None })
            .collect();
        if pats.is_empty() {
            continue;
        }
        for path in &files {
            let Ok(rel) = path.strip_prefix(root).map(paths::to_posix) else { continue };
            if !cl.matcher.matches(&rel) {
                continue;
            }
            let Ok(content) = fs::read_to_string(path) else { continue };
            for rule in &pats {
                for s in extract_locked_signatures(&content, &rule.patterns) {
                    signatures.insert(lock_key(&cl.layer.name, &rel, &s.symbol), s.sig);
                }
            }
        }
    }
    let n = signatures.len();
    let lock = Lockfile {
        version: LOCK_VERSION,
        signatures,
    };
    let dir = root.join(".aspc");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let json = serde_json::to_string_pretty(&lock).map_err(|e| e.to_string())? + "\n";
    fs::write(lock_path(root), json).map_err(|e| e.to_string())?;
    Ok(n)
}

// ---------------------------------------------------------------------------
// diff
// ---------------------------------------------------------------------------

pub struct DiffOpts {
    pub base: String,
    /// Judge the PR by the spec and lockfile in the working tree instead of the base's.
    pub spec_from_head: bool,
    /// Don't report changes to `*.aspc`, `.aspc/`, `.claude/`, other tools' hook settings or `.git/hooks/`.
    pub allow_spec_change: bool,
    /// Don't report new `aspc-allow` exceptions.
    pub allow_exceptions: bool,
}

fn git(dir: &Path, args: &[&str]) -> Result<String, String> {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .map_err(|e| format!("failed to run git: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "git {} failed: {}",
            args.first().unwrap_or(&""),
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// A temporary worktree that is removed even when the diff fails part-way.
struct Worktree {
    repo: PathBuf,
    path: PathBuf,
}

impl Worktree {
    fn add(repo: &Path, sha: &str) -> Result<Self, String> {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.subsec_nanos())
            .unwrap_or(0);
        let mut path = None;
        for attempt in 0..100u32 {
            let cand = std::env::temp_dir().join(format!("aspc-diff-{}-{nanos}-{attempt}", std::process::id()));
            // create_dir fails if it exists, so two runs never share a folder.
            if fs::create_dir(&cand).is_ok() {
                path = Some(cand);
                break;
            }
        }
        let path = path.ok_or("could not create a temporary folder for the base worktree")?;
        let wt = Worktree {
            repo: repo.to_path_buf(),
            path,
        };
        git(repo, &["worktree", "add", "--detach", "--quiet", &wt.path.to_string_lossy(), sha])?;
        Ok(wt)
    }
}

impl Drop for Worktree {
    fn drop(&mut self) {
        let p = self.path.to_string_lossy().to_string();
        let _ = git(&self.repo, &["worktree", "remove", "--force", &p]);
        let _ = git(&self.repo, &["worktree", "prune"]);
        let _ = fs::remove_dir_all(&self.path);
    }
}

type DiffKey = (String, String, String, String);

fn diff_key(v: &Violation) -> DiffKey {
    (v.file.clone(), v.layer.clone(), v.rule.clone(), v.snippet.clone())
}

/// Violations in the working tree that the base ref doesn't have, plus any
/// change to protected spec/harness files.
pub fn run_diff(spec_path: &Path, root: &Path, opts: &DiffOpts) -> Result<Vec<Violation>, String> {
    if opts.base.starts_with('-') {
        return Err(format!("invalid base ref `{}`", opts.base));
    }
    let root = RootPaths::new(root).given;
    let toplevel = PathBuf::from(git(&root, &["rev-parse", "--show-toplevel"])?.trim());
    let prefix = git(&root, &["rev-parse", "--show-prefix"])?.trim().to_string();
    let sha = git(
        &root,
        &["rev-parse", "--verify", "--quiet", "--end-of-options", &format!("{}^{{commit}}", opts.base)],
    )
    .map_err(|_| format!("base ref `{}` is not a commit", opts.base))?
    .trim()
    .to_string();

    let rp = RootPaths::new(&root);
    let spec_rel = rp
        .inside(&spec_path.to_string_lossy())
        .ok_or_else(|| format!("{} is outside --root", spec_path.display()))?;

    let wt = Worktree::add(&toplevel, &sha)?;
    let base_root = wt.path.join(&prefix);

    let head_spec = crate::parser::load_repo_spec(&root.join(&spec_rel), &root)?;
    let base_spec_path = base_root.join(&spec_rel);
    let (gate_spec, gate_lock) = if opts.spec_from_head {
        (head_spec, load_lockfile(&root))
    } else if base_spec_path.is_file() {
        (
            crate::parser::load_repo_spec(&base_spec_path, &base_root)
                .map_err(|e| format!("spec at {}: {e}", opts.base))?,
            load_lockfile(&base_root),
        )
    } else {
        eprintln!("note: {} has no {spec_rel}; judging with the working tree's spec", opts.base);
        (head_spec, load_lockfile(&root))
    };

    let head_vs = run_check_with(&gate_spec, &root, &gate_lock, None)?;
    let base_vs = run_check_with(&gate_spec, &base_root, &gate_lock, None)?;

    // new path -> old path, so violations in renamed files aren't counted as new.
    let mut renames: HashMap<String, String> = HashMap::new();
    // With `-z` each entry is `status\0path\0`, or `R…\0old\0new\0` for a rename.
    let status = git(&root, &["diff", "--name-status", "-M", "--relative", "-z", &sha, "--"])?;
    let mut fields = status.split('\0').filter(|f| !f.is_empty());
    while let Some(kind) = fields.next() {
        if kind.starts_with('R') || kind.starts_with('C') {
            if let (Some(old), Some(new)) = (fields.next(), fields.next())
                && kind.starts_with('R') {
                    renames.insert(new.to_string(), old.to_string());
                }
        } else {
            fields.next();
        }
    }

    // A break that existed at the base, allowed or not, isn't new.
    let mut base_counts: HashMap<DiffKey, usize> = HashMap::new();
    let mut base_allowed: HashMap<DiffKey, usize> = HashMap::new();
    for v in &base_vs {
        *base_counts.entry(diff_key(v)).or_default() += 1;
        if v.allowed.is_some() {
            *base_allowed.entry(diff_key(v)).or_default() += 1;
        }
    }
    let mut new_vs = Vec::new();
    for v in head_vs {
        let mut k = diff_key(&v);
        if let Some(old) = renames.get(&k.0) {
            k.0 = old.clone();
        }
        if v.allowed.is_some() {
            // An exception the base didn't have needs a reviewer's eye.
            match base_allowed.get_mut(&k) {
                Some(n) if *n > 0 => *n -= 1,
                _ if opts.allow_exceptions => {}
                _ => new_vs.push(Violation {
                    rule: format!(
                        "new exception: {} allowed with `{ALLOW_MARK} {}`: {} (pass --allow-exceptions once reviewed)",
                        v.rule,
                        v.id.as_deref().unwrap_or("-"),
                        v.allowed.as_deref().unwrap_or("")
                    ),
                    replacement: None,
                    id: None,
                    ..v
                }),
            }
            continue;
        }
        match base_counts.get_mut(&k) {
            Some(n) if *n > 0 => *n -= 1,
            _ => new_vs.push(v),
        }
    }

    if !opts.allow_spec_change {
        // `-z` keeps paths raw: without it git quotes non-ASCII names
        // (`"caf\303\251/opencode.json"`) and they'd miss the protected list.
        let split = |out: String| -> Vec<String> {
            out.split('\0').filter(|p| !p.is_empty()).map(str::to_string).collect()
        };
        let mut changed = split(git(&root, &["diff", "--name-only", "--relative", "-z", &sha, "--"])?);
        changed.extend(split(git(&root, &["ls-files", "--others", "--exclude-standard", "-z"])?));
        changed.sort();
        changed.dedup();
        for f in changed.into_iter().filter(|f| paths::is_protected(f)) {
            new_vs.push(Violation {
                file: f,
                line: 0,
                layer: "-".into(),
                rule: "protected file changed; needs a human review (pass --allow-spec-change once reviewed)".into(),
                snippet: String::new(),
                replacement: None,
                id: None,
                allowed: None,
            });
        }
    }

    drop(wt);
    new_vs.sort_by(|a, b| a.file.cmp(&b.file).then(a.line.cmp(&b.line)));
    Ok(new_vs)
}

// ---------------------------------------------------------------------------
// compile
// ---------------------------------------------------------------------------

/// Quotes a list item when the parser would otherwise split or strip it.
fn quote_item(s: &str) -> String {
    let needs = s.is_empty()
        || s.contains([',', '#', ' ', '\t', '"', '\'', ':', '['])
        || s.contains("->")
        || s.starts_with("not ");
    if !needs {
        return s.to_string();
    }
    if s.contains('"') {
        format!("'{s}'")
    } else {
        format!("\"{s}\"")
    }
}

/// Deterministic, canonical output suitable for Tier 1 prompt caching. It parses
/// back to the same layers and commands.
pub fn compile_frozen(spec: &Spec) -> String {
    let mut out = String::new();

    if !spec.config.cmds.is_empty() {
        out.push_str("cmds:\n");
        for (k, v) in &spec.config.cmds {
            out.push_str(&format!("  {k}: \"{}\"\n", v.replace('"', "'")));
        }
    }

    for g in &spec.guides {
        out.push_str(&format!("guide: {}\n", quote_guide(g)));
    }

    for layer in &spec.layers {
        let globs: Vec<String> = layer
            .globs
            .iter()
            .map(|g| {
                let q = quote_item(&g.pattern);
                if g.exclude {
                    format!("not {q}")
                } else {
                    q
                }
            })
            .collect();
        out.push_str(&format!("layer {} {}:\n", layer.name, globs.join(", ")));

        for rule in &layer.rules {
            let op = rule.kind.keyword();
            let force_quote = rule.kind == RuleKind::Regex && rule.patterns.len() > 1;
            let pats: Vec<String> = rule
                .patterns
                .iter()
                .map(|p| {
                    if force_quote || (rule.kind == RuleKind::Regex && (p.starts_with(['"', '\'']) || p.contains("->") || p.contains(" # "))) {
                        if p.contains('"') { format!("'{p}'") } else { format!("\"{p}\"") }
                    } else if rule.kind == RuleKind::Regex {
                        p.clone()
                    } else {
                        quote_item(p)
                    }
                })
                .collect();
            let pats = pats.join(", ");
            let id = rule.id.as_deref().map(|i| format!(" as {i}")).unwrap_or_default();
            match &rule.replacement {
                Some(rep) => out.push_str(&format!("  {op} {pats} -> {}{id}\n", quote_item(rep))),
                None => out.push_str(&format!("  {op} {pats}{id}\n")),
            }
        }
        for g in &layer.guides {
            out.push_str(&format!("  guide: {}\n", quote_guide(g)));
        }
        // Each `limit` block written back whole, functions first, in source order.
        let mut blocks: Vec<(LimitTarget, &str, usize)> = Vec::new();
        for target in [LimitTarget::Functions, LimitTarget::Files] {
            for l in layer.limits.iter().filter(|l| l.target == target) {
                let key = (target, l.source.as_str(), l.block);
                if !blocks.contains(&key) {
                    blocks.push(key);
                }
            }
        }
        for (target, src, id) in blocks {
            let ls: Vec<&Limit> = layer
                .limits
                .iter()
                .filter(|l| l.target == target && l.source == src && l.block == id)
                .collect();
            out.push_str(&format!("  limit {}{}:\n", target.keyword(), unless_clause(&ls[0].unless)));
            let mut current: Option<&Cond> = None;
            for (i, l) in ls.iter().enumerate() {
                let pad = if l.cond.is_plain() { "    " } else { "      " };
                if !l.cond.is_plain() && current != Some(&l.cond) {
                    let kw = if l.cond.is_else {
                        "else".to_string()
                    } else {
                        let list = l.cond.types.iter().map(|t| quote_item(t)).collect::<Vec<_>>().join(", ");
                        format!("{}type in {list}", if i == 0 { "if " } else { "elif " })
                    };
                    out.push_str(&format!("    {kw}:\n"));
                    current = Some(&l.cond);
                }
                let lid = l.id.as_deref().map(|i| format!(" as {i}")).unwrap_or_default();
                match &l.replacement {
                    Some(rep) => out.push_str(&format!("{pad}{}: {} -> {}{lid}\n", l.measure.keyword(), l.max, quote_item(rep))),
                    None => out.push_str(&format!("{pad}{}: {}{lid}\n", l.measure.keyword(), l.max)),
                }
            }
        }
    }
    out
}

/// ` unless name in a, b or path in x/**`, or nothing when there are no exceptions.
fn unless_clause(u: &Unless) -> String {
    let list = |v: &[String]| v.iter().map(|x| quote_item(x)).collect::<Vec<_>>().join(", ");
    let mut parts = Vec::new();
    if !u.names.is_empty() {
        parts.push(format!("name in {}", list(&u.names)));
    }
    if !u.paths.is_empty() {
        parts.push(format!("path in {}", list(&u.paths)));
    }
    if parts.is_empty() {
        String::new()
    } else {
        format!(" unless {}", parts.join(" or "))
    }
}

/// Guide text always quoted, so `->`, `#` or `:` inside it can't change its meaning.
fn quote_guide(g: &str) -> String {
    if g.contains('"') {
        format!("'{g}'")
    } else {
        format!("\"{g}\"")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::parse_spec;

    fn tmpdir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("aspc-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn write(root: &Path, rel: &str, text: &str) {
        let p = root.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    }

    /// In a build without the Python grammar (`cargo test --no-default-features
    /// missing_grammar`), a file that needs it fails `check` and `baseline`
    /// refuses to record; in a full build nothing changes.
    #[test]
    fn missing_grammar_fails_check_and_baseline() {
        let root = tmpdir("missing-grammar");
        write(&root, "app/a.py", "import requests\n");
        write(&root, "app/b.py", "x = 1\n");
        write(&root, "notes/c.py", "import requests\n");
        let spec = parse_spec(
            "layer app app/**:\n  !import requests\nlayer notes notes/**:\n  !regex TODO\n",
            "repo.aspc",
        )
        .unwrap();
        let vs = run_check_raw(&spec, &root).unwrap();
        let missing: Vec<&str> = vs.iter().filter(|v| is_missing_grammar(v)).map(|v| v.file.as_str()).collect();
        if cfg!(feature = "lang-python") {
            assert!(missing.is_empty(), "{vs:?}");
            assert!(record_baseline(&spec, &root).is_ok());
        } else {
            // b.py is parsed for the import rule too; c.py only gets a text rule.
            assert_eq!(missing, vec!["app/a.py", "app/b.py"], "{vs:?}");
            assert!(syntax::missing_grammars().contains(&("Python", "lang-python")));
            let err = record_baseline(&spec, &root).unwrap_err();
            assert!(err.contains("--features lang-python"), "{err}");
            assert!(!root.join(".aspc/baseline").exists());
        }

        // A function limit needs the grammar even with no rule that parses.
        let limits = parse_spec("layer notes notes/**:\n  limit functions:\n    lines: 40\n", "repo.aspc").unwrap();
        let n = run_check_raw(&limits, &root).unwrap().iter().filter(|v| is_missing_grammar(v)).count();
        assert_eq!(n, if cfg!(feature = "lang-python") { 0 } else { 1 });

        // A plain text `!ast` pattern never reads the tree, so it needs no grammar.
        let text = parse_spec("layer notes notes/**:\n  !ast import requests\n", "repo.aspc").unwrap();
        let vs = run_check_raw(&text, &root).unwrap();
        assert!(!vs.iter().any(is_missing_grammar), "{vs:?}");
        assert_eq!(vs.len(), 1, "{vs:?}");

        // A self-test that needs the grammar is left to a full build: neither a
        // `fails` that doesn't match nor a valid `passes` is judged without it.
        let examples = "layer app app/**/*.py:\n  !import requests\n    fails: \"import os\"\n    passes: \"import requests\"\n";
        let ok = crate::parser::validate_spec(&parse_spec(examples, "repo.aspc").unwrap());
        assert_eq!(ok.is_ok(), !cfg!(feature = "lang-python"), "{ok:?}");
    }

    #[test]
    fn check_cache_reuses_unchanged_files_and_drops_on_any_input_change() {
        let root = tmpdir("cache");
        let spec = parse_spec(
            "layer ui src/ui/**:\n  !ast <button -> ui/Button\nlayer app src/app/**:\n  uses ui\n",
            "repo.aspc",
        )
        .unwrap();
        let cached = |root: &Path| {
            let mut v: Vec<String> =
                run_check_report(&spec, root, true).unwrap().violations.iter().map(|v| v.render()).collect();
            v.sort();
            v
        };
        let fresh = |root: &Path| {
            let mut v: Vec<String> = run_check(&spec, root).unwrap().iter().map(|v| v.render()).collect();
            v.sort();
            v
        };
        write(&root, "src/ui/a.tsx", "export const A = () => <button/>;\n");
        write(&root, "src/app/b.ts", "import { A } from '../ui/a';\n");
        let first = cached(&root);
        assert_eq!(first.len(), 1, "{first:?}");
        assert!(root.join(".aspc/cache/check.json").is_file());
        assert_eq!(fs::read_to_string(root.join(".aspc/cache/.gitignore")).unwrap().lines().last(), Some("*"));

        // A hit gives the same answer; a planted wrong entry shows it was read.
        assert_eq!(cached(&root), first);
        let path = root.join(".aspc/cache/check.json");
        let planted = fs::read_to_string(&path).unwrap().replace("ui/Button", "ui/Planted");
        fs::write(&path, &planted).unwrap();
        assert!(cached(&root)[0].contains("ui/Planted"));

        // Changing the file, the spec's file list or the lockfile each check again.
        write(&root, "src/ui/a.tsx", "export const A = () => <button/>;\nexport const B = () => <button/>;\n");
        assert_eq!(cached(&root), fresh(&root));
        assert_eq!(cached(&root).len(), 2);
        fs::write(&path, fs::read_to_string(&path).unwrap().replace("ui/Button", "ui/Planted")).unwrap();
        write(&root, "src/ui/c.ts", "export const C = 1;\n");
        assert_eq!(cached(&root), fresh(&root));
        fs::write(&path, fs::read_to_string(&path).unwrap().replace("ui/Button", "ui/Planted")).unwrap();
        write(&root, ".aspc/.lock", "{}");
        assert_eq!(cached(&root), fresh(&root));

        // Moving a file changes the file list, so `uses` results are worked out again.
        fs::rename(root.join("src/app/b.ts"), root.join("src/ui/b.ts")).unwrap();
        assert_eq!(cached(&root), fresh(&root));

        // A damaged cache is ignored, and the cache folder is never checked as source.
        fs::write(&path, "not json").unwrap();
        assert_eq!(cached(&root), fresh(&root));
        let all = parse_spec("layer all **:\n  !regex Planted -> x\n", "repo.aspc").unwrap();
        fs::write(&path, &planted).unwrap();
        assert!(run_check(&all, &root).unwrap().iter().all(|v| !v.file.starts_with(".aspc/cache")));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn check_cache_sees_resolver_configs_that_git_ignores() {
        let root = tmpdir("cache-ignored-config");
        let spec = parse_spec(
            "layer ui src/ui/**:\n  !regex NOPE\nlayer other src/other/**:\n  !regex NOPE\nlayer app src/app/**:\n  uses ui\n",
            "repo.aspc",
        )
        .unwrap();
        let count = |cache: bool| {
            if cache { run_check_report(&spec, &root, true).unwrap().violations.len() } else { run_check(&spec, &root).unwrap().len() }
        };
        fs::create_dir_all(root.join(".git")).unwrap();
        write(&root, ".gitignore", "tsconfig.json\n");
        write(&root, "tsconfig.json", "{ \"compilerOptions\": { \"paths\": { \"@/*\": [\"src/*\"] } } }");
        write(&root, "src/ui/b.ts", "export const b = 1;\n");
        write(&root, "src/other/ui/b.ts", "export const b = 1;\n");
        write(&root, "src/app/a.ts", "import { b } from '@/ui/b';\n");
        assert!(paths::walk_files(&root).iter().all(|p| !p.ends_with("tsconfig.json")));
        assert_eq!(count(true), 0);
        // Pointing `@/*` at a layer `app` may not use is caught on a cached run too.
        write(&root, "tsconfig.json", "{ \"compilerOptions\": { \"paths\": { \"@/*\": [\"src/other/*\"] } } }");
        assert_eq!(count(false), 1);
        assert_eq!(count(true), 1);
        // So is removing the config.
        fs::remove_file(root.join("tsconfig.json")).unwrap();
        assert_eq!(count(true), count(false));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn styled_lines_match_plain_lines_once_colours_are_taken_out() {
        let strip = |s: &str| Regex::new(r"\x1b\[[0-9;]*m").unwrap().replace_all(s, "").to_string();
        let mut v = Violation {
            file: "src/a.ts".into(),
            line: 3,
            layer: "ui".into(),
            rule: "!ast fetch(".into(),
            snippet: String::new(),
            replacement: Some("call the api client".into()),
            id: Some("no-fetch".into()),
            allowed: None,
        };
        for (rep, expected_fix) in [
            (Some("call the api client"), " -> call the api client"),
            (Some("Button"), " -> use Button"),
            (None, ""),
        ] {
            v.replacement = rep.map(String::from);
            for (id, expected_id) in [(Some("no-fetch"), " (id: no-fetch)"), (None, "")] {
                v.id = id.map(String::from);
                let styled = v.render_styled();
                let plain = format!("src/a.ts:3 [ui] !ast fetch({expected_fix}{expected_id}");
                assert_eq!(v.render(), plain);
                assert_eq!(strip(&styled), plain);
                for fragment in ["\x1b[1msrc/a.ts:3", "\x1b[35m[ui]", "\x1b[33m!ast fetch("] {
                    assert!(styled.contains(fragment), "missing {fragment:?} in {styled:?}");
                }
                if rep.is_some() {
                    assert!(styled.contains(&format!("\x1b[32m{}", expected_fix.trim_start())), "{styled:?}");
                }
                if id.is_some() {
                    assert!(styled.contains("\x1b[2m(id: no-fetch)"), "{styled:?}");
                }
            }
        }
        v.id = Some("no-fetch".into());
        v.allowed = Some("legacy page".into());
        let exception = v.render_exception_styled();
        assert!(exception.contains("\x1b[32mallowed: legacy page"), "{exception:?}");
        assert_eq!(
            strip(&exception),
            "src/a.ts:3 [ui] !ast fetch( (id: no-fetch) allowed: legacy page"
        );
    }

    #[test]
    fn diff_sees_protected_files_with_non_ascii_paths() {
        let root = tmpdir("diff-utf8");
        let run = |args: &[&str]| {
            let ok = Command::new("git").args(args).current_dir(&root).output().unwrap().status.success();
            assert!(ok, "git {args:?}");
        };
        run(&["init", "-q"]);
        run(&["config", "user.email", "t@example.com"]);
        run(&["config", "user.name", "t"]);
        write(&root, "repo.aspc", "layer f src/**:\n  !regex TODO\n");
        write(&root, "src/a.txt", "ok\n");
        run(&["add", "-A"]);
        run(&["commit", "-q", "-m", "base"]);
        write(&root, "caf\u{e9}/opencode.json", "{}\n");
        let opts = DiffOpts { base: "HEAD".into(), spec_from_head: false, allow_spec_change: false, allow_exceptions: false };
        let vs = run_diff(&root.join("repo.aspc"), &root, &opts).unwrap();
        assert!(
            vs.iter().any(|v| v.file.contains("caf\u{e9}/opencode.json") && v.rule.starts_with("protected file changed")),
            "{:?}",
            vs.iter().map(|v| (&v.file, &v.rule)).collect::<Vec<_>>()
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn self_tests_run_when_the_spec_is_validated() {
        let ok = "layer f src/**/*.tsx:\n  !ast <button -> ui/Button as raw\n    fails: \"const A = () => <button/>;\"\n    passes: \"const A = () => <Button/>;\"\n  !import lodash\n    fails: 'import _ from \"lodash\";'\n  import react, ./\n    fails: \"import v from \\\"vue\\\";\"\n    passes: \"import { useState } from \\\"react\\\";\"\n  !regex console\\.log\n    fails rs: \"fn main() {\\n  console.log(1)\\n}\"\n";
        let spec = parse_spec(ok, "repo.aspc").unwrap();
        assert_eq!(spec.layers[0].rules[0].examples.len(), 2);
        crate::parser::validate_spec(&spec).unwrap();

        // A typo'd pattern matches nothing, so its `fails` example catches it.
        let typo = parse_spec("layer f src/**/*.tsx:\n  !ast <buton\n    fails: \"const A = () => <button/>;\"\n", "repo.aspc").unwrap();
        let e = crate::parser::validate_spec(&typo).unwrap_err();
        assert!(e.contains("repo.aspc:3") && e.contains("doesn't break"), "{e}");

        let broad = parse_spec("layer f src/**/*.tsx:\n  !ast <button\n    passes: \"const A = () => <button/>;\"\n", "repo.aspc").unwrap();
        assert!(crate::parser::validate_spec(&broad).unwrap_err().contains("`passes` example breaks"));

        // No file type in the glob and none on the example.
        let untyped = parse_spec("layer f src/**:\n  !ast <button\n    fails: \"<button/>\"\n", "repo.aspc").unwrap();
        assert!(crate::parser::validate_spec(&untyped).unwrap_err().contains("file type"));

        // An `aspc-allow` comment in an example allows nothing.
        let allowed = parse_spec("layer f src/**/*.tsx:\n  !ast <button as raw\n    fails: \"// aspc-allow raw: x\\nconst A = () => <button/>;\"\n", "repo.aspc").unwrap();
        crate::parser::validate_spec(&allowed).unwrap();

        assert!(parse_spec("layer f src/**:\n  uses none\n    fails: \"x\"\n", "repo.aspc").unwrap_err().contains("can't take examples"));
        assert!(parse_spec("layer f src/**:\n  !ast <a\n    whatever\n", "repo.aspc").unwrap_err().contains("lines under a rule"));
        assert!(parse_spec("layer f src/**:\n  !ast <a\n    fails: <a>\n", "repo.aspc").unwrap_err().contains("quotes"));
        // Examples stay out of the AGENTS.md block.
        assert!(!compile_frozen(&spec).contains("fails"));
    }

    #[test]
    fn aspc_allow_needs_an_id_and_a_reason() {
        let root = tmpdir("allow");
        let src = "layer f src/**:\n  !ast <button -> ui/Button as raw-button\n  !ast <dialog -> ui/Dialog\n  limit functions:\n    params: 1 as few-params\n";
        let spec = parse_spec(src, "repo.aspc").unwrap();
        crate::parser::validate_spec(&spec).unwrap();
        write(
            &root,
            "src/a.tsx",
            "// aspc-allow raw-button: third-party embed needs a native button\n\
             export const A = () => <button>x</button>;\n\
             export const B = () => <button>y</button>; // aspc-allow raw-button\n\
             export const C = () => <dialog />; // aspc-allow raw-dialog: nope\n\
             // aspc-allow few-params: matches the callback signature\n\
             export function f(a, b) { return a + b; }\n",
        );
        let r = run_check_report(&spec, &root, false).unwrap();
        let rendered: Vec<String> = r.violations.iter().map(|v| v.render()).collect();
        // Line 2 is allowed; line 3 has no reason; dialog has no id; raw-dialog is unknown.
        assert_eq!(r.exceptions.len(), 2, "{:?}", r.exceptions);
        assert!(r.exceptions.iter().any(|e| e.line == 2 && e.allowed.as_deref() == Some("third-party embed needs a native button")));
        assert!(r.exceptions.iter().any(|e| e.line == 6 && e.id.as_deref() == Some("few-params")));
        assert!(rendered.iter().any(|l| l.contains(":3 ") && l.contains("needs a reason") && l.ends_with("(id: raw-button)")), "{rendered:?}");
        assert!(rendered.iter().any(|l| l.contains(":4 ") && l.contains("!ast <dialog")), "{rendered:?}");
        assert!(rendered.iter().any(|l| l.contains("`raw-dialog`: no rule has this id")), "{rendered:?}");
        assert_eq!(r.violations.len(), 3, "{rendered:?}");

        // Ids round-trip through compile; duplicates and ids on `test` are errors.
        let again = parse_spec(&compile_frozen(&spec), "repo.aspc").unwrap();
        assert_eq!(again.layers[0].rules[0].id.as_deref(), Some("raw-button"));
        assert_eq!(again.layers[0].limits[0].id.as_deref(), Some("few-params"));
        let dup = parse_spec("layer f src/**:\n  !ast <a as x\n  !ast <b as x\n", "repo.aspc").unwrap();
        assert!(crate::parser::validate_spec(&dup).unwrap_err().contains("already used"));
        let t = parse_spec("layer f src/**:\n  test t.ts as x\n", "repo.aspc").unwrap();
        assert!(crate::parser::validate_spec(&t).unwrap_err().contains("can't take an id"));
        // `as` inside quotes isn't an id.
        let q = parse_spec("layer f src/**:\n  !ast <a -> \"use x as y\"\n", "repo.aspc").unwrap();
        assert_eq!(q.layers[0].rules[0].id, None);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn baseline_hides_known_breaks_until_they_change() {
        let root = tmpdir("baseline");
        let spec = parse_spec("layer f src/**:\n  !ast <button -> ui/Button\n", "repo.aspc").unwrap();
        write(&root, "src/a.tsx", "export const A = () => <button>x</button>;\n");
        write(&root, "src/b.tsx", "export const B = () => <button>x</button>;\n");
        assert_eq!(run_check(&spec, &root).unwrap().len(), 2);

        assert_eq!(record_baseline(&spec, &root).unwrap(), 2);
        assert!(run_check(&spec, &root).unwrap().is_empty());

        // Moving the line keeps its entry; a second copy is new.
        write(&root, "src/a.tsx", "\n\nexport const A = () => <button>x</button>;\n");
        assert!(run_check(&spec, &root).unwrap().is_empty());
        write(&root, "src/a.tsx", "export const A = () => <button>x</button>;\nexport const C = () => <button>x</button>;\n");
        let vs = run_check(&spec, &root).unwrap();
        assert_eq!(vs.len(), 1);
        assert_eq!(vs[0].line, 2);
        assert_eq!(run_check_paths(&spec, &root, &["src/a.tsx".into()]).unwrap().len(), 1);

        // Fixing b leaves a stale entry; prune removes it and never adds the new break.
        write(&root, "src/b.tsx", "export const B = 1;\n");
        assert_eq!(run_check_report(&spec, &root, false).unwrap().fixed, 1);
        assert_eq!(prune_baseline(&spec, &root).unwrap(), (1, 1));
        assert_eq!(run_check(&spec, &root).unwrap().len(), 1);

        // A broken file is an error, not silently empty.
        write(&root, ".aspc/baseline", "only\ttwo\n");
        assert!(run_check(&spec, &root).unwrap_err().contains("4 tab-separated fields"));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn import_prefix_matching() {
        let p = ImportPat::new("motion").unwrap();
        assert!(p.matches("motion", Family::Js));
        assert!(p.matches("motion/react", Family::Js));
        assert!(!p.matches("@/promotion/banner", Family::Js));
        assert!(!p.matches("motion-dom", Family::Js));
        let p = ImportPat::new("@kobalte/core").unwrap();
        assert!(p.matches("@kobalte/core/button", Family::Js));
        let p = ImportPat::new("./").unwrap();
        assert!(p.matches("./x", Family::Js));
        assert!(!p.matches("../x", Family::Js));
        let p = ImportPat::new("std").unwrap();
        assert!(p.matches("std::fs", Family::Rust));
        assert!(!p.matches("stdx", Family::Rust));
        let p = ImportPat::new("os").unwrap();
        assert!(p.matches("os.path", Family::Python));
        let p = ImportPat::new("@radix-ui/*").unwrap();
        assert!(p.matches("@radix-ui/react-dialog", Family::Js));
    }

    #[test]
    fn blocklist_and_allowlist() {
        let root = tmpdir("imports");
        write(&root, "src/features/a.ts", "import { Button } from '@kobalte/core';\nimport { x } from '@/promotion/banner';\n");
        write(&root, "src/primitives/b.ts", "import { splitProps } from 'solid-js';\nimport { y } from './util';\nimport z from 'lodash';\n");
        let spec = parse_spec(
            "layer features src/features/**:\n  !import @kobalte/core, motion -> primitives\nlayer primitives src/primitives/**:\n  import solid-js, ./ -> ask before adding a dependency\n",
            "repo.aspc",
        )
        .unwrap();
        let vs = run_check(&spec, &root).unwrap();
        let rules: Vec<(&str, usize, &str)> = vs.iter().map(|v| (v.file.as_str(), v.line, v.rule.as_str())).collect();
        assert_eq!(
            rules,
            vec![
                ("src/features/a.ts", 1, "!import @kobalte/core"),
                ("src/primitives/b.ts", 3, "import lodash (not in allowlist: solid-js, ./)"),
            ]
        );
        assert_eq!(vs[1].replacement.as_deref(), Some("ask before adding a dependency"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn parsed_rules_ignore_comments_and_read_whole_statements() {
        let root = tmpdir("parsed");
        write(
            &root,
            "src/features/a.tsx",
            "// import { Dialog } from '@kobalte/core';\nconst msg = \"don't import from '@kobalte/core'\";\nimport {\n  Dialog,\n} from \"@kobalte/core\";\nexport const A = () => (\n  <button\n    onClick={go}\n  />\n);\n// <button> in a comment\n",
        );
        write(&root, "src/primitives/b.ts", "import { x } from 'solid-js';\nconst m = await import(name);\n");
        write(&root, "src/native/c.rs", "use serde::Serialize;\nfn main() {\n    let _ = std::process::Command::new(\"sh\");\n    let _ = Vec::<u8>::new();\n}\n");
        let spec = parse_spec(
            "layer features src/features/**:\n  !import @kobalte/core\n  !ast <button -> Button\nlayer primitives src/primitives/**:\n  import solid-js\nlayer native src/native/**:\n  !import std::process -> the sandboxed runner\n  import std\n",
            "repo.aspc",
        )
        .unwrap();
        let vs = run_check(&spec, &root).unwrap();
        let got: Vec<(&str, usize, &str)> = vs.iter().map(|v| (v.file.as_str(), v.line, v.rule.as_str())).collect();
        assert_eq!(
            got,
            vec![
                ("src/features/a.tsx", 5, "!import @kobalte/core"),
                ("src/features/a.tsx", 7, "!ast <button"),
                ("src/native/c.rs", 1, "import serde::Serialize (not in allowlist: std)"),
                ("src/native/c.rs", 3, "!import std::process::Command::new"),
                ("src/primitives/b.ts", 2, "import <dynamic> (not a literal, so not checkable against allowlist: solid-js)"),
            ]
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn lock_reads_multiline_signatures() {
        let src = "export function Card(\n  props: { title: string },\n  extra: number,\n): JSX.Element {\n  return null;\n}\nexport async function load(id: string): Promise<{ ok: boolean }> {\n}\nexport function Cardigan() {}\nexport const x = 1;\n";
        let sigs = extract_locked_signatures(src, &["export function *".into(), "export async function *".into()]);
        assert_eq!(sigs.len(), 3);
        assert_eq!(sigs[0].symbol, "Card");
        assert_eq!(sigs[0].sig, "export function Card( props: { title: string }, extra: number, ): JSX.Element");
        assert_eq!(sigs[1].symbol, "load");
        assert_eq!(sigs[1].sig, "export async function load(id: string): Promise<{ ok: boolean }>");
        assert_eq!(sigs[2].symbol, "Cardigan");
    }

    #[test]
    fn lock_prefix_needs_a_word_boundary() {
        let sigs = extract_locked_signatures("export functional x\nexport function* gen() {}\n", &["export function *".into()]);
        assert_eq!(sigs.len(), 1);
        assert_eq!(sigs[0].symbol, "gen");
    }

    #[test]
    fn lock_drift_and_removal() {
        let root = tmpdir("lock");
        write(&root, "src/a.ts", "export function A(x: number) {}\nexport function B() {}\n");
        let spec = parse_spec("layer l src/**:\n  lock \"export function *\"\n", "repo.aspc").unwrap();
        assert_eq!(write_lockfile(&spec, &root).unwrap(), 2);
        assert!(run_check(&spec, &root).unwrap().is_empty());
        write(&root, "src/a.ts", "export function A(\n  x: string,\n) {}\nfunction B() {}\n");
        let vs = run_check(&spec, &root).unwrap();
        let rules: Vec<&str> = vs.iter().map(|v| v.rule.as_str()).collect();
        assert_eq!(vs.len(), 2, "{rules:?}");
        assert!(rules.iter().any(|r| r.starts_with("lock removed `B`")));
        assert!(rules.iter().any(|r| r.contains("drift on `A`: was `export function A(x: number)`, now `export function A( x: string, )`")));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn old_lockfile_is_reported() {
        let root = tmpdir("oldlock");
        write(&root, ".aspc/.lock", "{\"l::src/a.ts::export function A()\": \"00ff\"}");
        write(&root, "src/a.ts", "export function A() {}\n");
        let spec = parse_spec("layer l src/**:\n  lock \"export function *\"\n", "repo.aspc").unwrap();
        let vs = run_check(&spec, &root).unwrap();
        assert!(vs[0].rule.contains("0.3.0 format"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn test_rule_reported_once_at_the_rule() {
        let root = tmpdir("testrule");
        write(&root, "src/a.ts", "x\n");
        write(&root, "src/b.ts", "y\n");
        let spec = parse_spec("layer l src/**:\n  test tests/l.test.ts\nlayer empty none/**:\n  test tests/none.test.ts\n", "repo.aspc").unwrap();
        let vs = run_check(&spec, &root).unwrap();
        assert_eq!(vs.len(), 1);
        assert_eq!((vs[0].file.as_str(), vs[0].line), ("repo.aspc", 2));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn single_star_stays_in_one_folder_and_dotfiles_are_checked() {
        let root = tmpdir("globs");
        write(&root, "src/x.ts", "TODO\n");
        write(&root, "src/deep/y.ts", "TODO\n");
        write(&root, ".github/z.yml", "TODO\n");
        let spec = parse_spec("layer top src/*.ts:\n  !regex TODO\nlayer gh .github/**:\n  !regex TODO\n", "repo.aspc").unwrap();
        let files: Vec<String> = run_check(&spec, &root).unwrap().into_iter().map(|v| v.file).collect();
        assert_eq!(files, vec![".github/z.yml", "src/x.ts"]);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn uses_limits_which_layers_a_layer_imports() {
        let root = tmpdir("uses");
        write(&root, "tsconfig.json", "{ \"compilerOptions\": { \"paths\": { \"@/*\": [\"src/*\"] } } }");
        write(&root, "src/ui/button.ts", "export const b = 1;\n");
        write(&root, "src/app/store.ts", "export const s = 1;\n");
        write(&root, "src/lib/fmt.ts", "export const f = 1;\n");
        write(
            &root,
            "src/features/card.ts",
            "import { b } from '../ui/button';\nimport { s } from '@/app/store';\nimport { f } from '../lib/fmt';\nimport react from 'react';\nimport { c } from './other';\n",
        );
        write(&root, "src/features/other.ts", "export const c = 1;\n");
        write(&root, "src/ui/theme.ts", "import { s } from '../app/store';\n");
        write(&root, "Cargo.toml", "[package]\nname = \"x\"\n");
        write(&root, "src/lib.rs", "mod ui;\nmod core;\n");
        write(&root, "src/core/mod.rs", "pub fn run() {}\n");
        write(&root, "src/ui/mod.rs", "use crate::core::run;\nfn f() { crate::core::run(); }\n");
        let spec = parse_spec(
            "layer ui src/ui/**:\n  uses none -> keep ui free of app code\nlayer app src/app/**, src/core/**:\nlayer features src/features/**:\n  uses ui\n",
            "repo.aspc",
        )
        .unwrap();
        crate::parser::validate_spec(&spec).unwrap();
        let vs = run_check(&spec, &root).unwrap();
        let got: Vec<(&str, usize, &str)> = vs.iter().map(|v| (v.file.as_str(), v.line, v.rule.as_str())).collect();
        assert_eq!(
            got,
            vec![
                ("src/features/card.ts", 2, "uses @/app/store (in layer app, not in: ui)"),
                ("src/ui/mod.rs", 1, "uses crate::core::run (in layer app, not in: none)"),
                ("src/ui/mod.rs", 2, "uses crate::core::run (in layer app, not in: none)"),
                ("src/ui/theme.ts", 1, "uses ../app/store (in layer app, not in: none)"),
            ]
        );
        assert_eq!(vs[1].render(), "src/ui/mod.rs:1 [ui] uses crate::core::run (in layer app, not in: none) -> keep ui free of app code");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn catch_all_layers_dont_count_for_uses() {
        let root = tmpdir("uses-catchall");
        write(&root, "src/app/store.ts", "export const s = 1;\n");
        write(&root, "src/lib/fmt.ts", "export const f = 1;\n");
        write(&root, "src/ui/button.ts", "import { f } from '../lib/fmt';\nimport { s } from '../app/store';\n");
        let spec = parse_spec(
            "layer secrets src/**/*.ts:\n  !regex api_key\nlayer app src/app/**:\nlayer ui src/ui/**:\n  uses none\n",
            "repo.aspc",
        )
        .unwrap();
        crate::parser::validate_spec(&spec).unwrap();
        let vs = run_check(&spec, &root).unwrap();
        let got: Vec<&str> = vs.iter().map(|v| v.rule.as_str()).collect();
        // lib/fmt is only in `secrets`, which holds the importing file too, so it's shared ground.
        assert_eq!(got, vec!["uses ../app/store (in layer app, not in: none)"]);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn limits_report_long_functions_and_files() {
        let d = tmpdir("limits");
        write(&d, "src/f/a.ts", &format!("function big(a, b, c) {{\n{}}}\nfunction ok() {{\n}}\n", "  x();\n".repeat(5)));
        write(&d, "src/other.ts", &format!("function big() {{\n{}}}\n", "  x();\n".repeat(9)));
        let spec = parse_spec(
            "layer f src/f/**:\n  guide: \"Keep it small.\"\n  limit functions:\n    lines: 5 -> \"split it\"\n    params: 2\n  limit files:\n    lines: 8\n",
            "repo.aspc",
        )
        .unwrap();
        let vs = run_check(&spec, &d).unwrap();
        let rendered: Vec<String> = vs.iter().map(|v| v.render()).collect();
        assert_eq!(
            rendered,
            vec![
                "src/f/a.ts:1 [f] limit files lines 8 (file is 9 lines)",
                "src/f/a.ts:1 [f] limit functions lines 5 (big has 7 lines) -> split it",
                "src/f/a.ts:1 [f] limit functions params 2 (big has 3 params)",
            ]
        );
        let _ = fs::remove_dir_all(d);
    }

    #[test]
    fn limit_unless_skips_matching_names_and_paths() {
        let d = tmpdir("limits-unless");
        let long = "  x();\n".repeat(6);
        write(&d, "src/f/a.ts", &format!("function renderRow() {{\n{long}}}\nfunction main() {{\n{long}}}\nfunction big() {{\n{long}}}\n"));
        write(&d, "src/f/gen/b.ts", &format!("function big() {{\n{long}}}\n"));
        let spec = parse_spec(
            "layer f src/f/**:\n  limit functions unless name in render*, main or path in src/f/gen/**:\n    lines: 5\n  limit files unless path in **/gen/**:\n    lines: 10\n",
            "repo.aspc",
        )
        .unwrap();
        let rendered: Vec<String> = run_check(&spec, &d).unwrap().iter().map(|v| v.render()).collect();
        assert_eq!(
            rendered,
            vec![
                "src/f/a.ts:1 [f] limit files lines 10 (file is 24 lines)",
                "src/f/a.ts:17 [f] limit functions lines 5 (big has 8 lines)",
            ]
        );
        let _ = fs::remove_dir_all(d);
    }

    #[test]
    fn limits_branch_by_file_type_and_count_chars() {
        let d = tmpdir("limits-types");
        // 12 lines; each body line "  x(); // 1234567\n" is 18 chars.
        let body = "  x(); // 1234567\n".repeat(10);
        write(&d, "src/f/A.tsx", &format!("function Big() {{\n{body}}}\n"));
        write(&d, "src/f/b.ts", &format!("function big() {{\n{body}}}\n"));
        write(&d, "src/f/c.ts", "function ok() {\n}\n");
        let spec = parse_spec(
            "layer f src/f/**:\n  limit files:\n    if type in .TSX:\n      chars: 150 -> \"split the component\"\n    else:\n      lines: 10\n  limit functions:\n    if type in ts:\n      chars: 100\n",
            "repo.aspc",
        )
        .unwrap();
        crate::parser::validate_spec(&spec).unwrap();
        let rendered: Vec<String> = run_check(&spec, &d).unwrap().iter().map(|v| v.render()).collect();
        assert_eq!(
            rendered,
            vec![
                "src/f/A.tsx:1 [f] limit files chars 150 for tsx (file has 199 chars) -> split the component",
                "src/f/b.ts:1 [f] limit files lines 10 for other types (file is 12 lines)",
                "src/f/b.ts:1 [f] limit functions chars 100 for ts (big has 198 chars)",
            ]
        );
        let _ = fs::remove_dir_all(d);
    }

    #[test]
    fn compile_keeps_type_branches() {
        let src = "layer f src/**:\n  limit files unless path in gen/**:\n    if type in tsx, jsx:\n      chars: 8000\n      lines: 400\n    elif type in ts:\n      lines: 300\n    else:\n      lines: 500 -> \"split it\"\n  limit functions:\n    lines: 40\n";
        let spec = parse_spec(src, "repo.aspc").unwrap();
        crate::parser::validate_spec(&spec).unwrap();
        let out = compile_frozen(&spec);
        let again = parse_spec(&out, "repo.aspc").unwrap();
        assert_eq!(compile_frozen(&again), out);
        assert!(out.contains("  limit functions:\n    lines: 40\n  limit files unless path in gen/**:\n    if type in tsx, jsx:\n      chars: 8000\n      lines: 400\n    elif type in ts:\n      lines: 300\n    else:\n      lines: 500 -> \"split it\"\n"));
        let other = &again.layers[0].limits[4].cond;
        assert!(other.is_else && other.applies("rs") && !other.applies("tsx") && !other.applies("ts"));
    }

    #[test]
    fn compile_keeps_limit_exceptions() {
        let src = "layer f src/**:\n  limit functions unless name in render*, main:\n    lines: 40\n  limit functions:\n    params: 4\n  limit files unless path in \"gen dir/**\":\n    lines: 300\n";
        let spec = parse_spec(src, "repo.aspc").unwrap();
        let out = compile_frozen(&spec);
        let again = parse_spec(&out, "repo.aspc").unwrap();
        assert_eq!(compile_frozen(&again), out);
        assert_eq!(again.layers[0].limits[0].unless.names, vec!["render*", "main"]);
        assert!(again.layers[0].limits[1].unless.is_empty());
        assert_eq!(again.layers[0].limits[2].unless.paths, vec!["gen dir/**"]);
        assert!(out.contains("  limit functions unless name in render*, main:\n    lines: 40\n  limit functions:\n    params: 4\n"));
    }

    #[test]
    fn compile_keeps_guides_and_limits() {
        let src = "guide: \"Write clear commit messages.\"\nlayer f src/**:\n  uses none\n  guide: 'Say \"why\" in comments -> not what'\n  limit files:\n    lines: 300\n  limit functions:\n    lines: 40 -> \"split it into smaller functions\"\n    params: 4\n";
        let spec = parse_spec(src, "repo.aspc").unwrap();
        let out = compile_frozen(&spec);
        let again = parse_spec(&out, "repo.aspc").unwrap();
        assert_eq!(compile_frozen(&again), out);
        assert_eq!(again.guides, vec!["Write clear commit messages."]);
        assert_eq!(again.layers[0].guides, vec!["Say \"why\" in comments -> not what"]);
        assert_eq!(again.layers[0].limits.len(), 3);
        assert!(out.contains("  limit functions:\n    lines: 40 -> \"split it into smaller functions\"\n    params: 4\n  limit files:\n    lines: 300\n"));
    }

    #[test]
    fn compile_round_trips() {
        let src = "layer f src/**, not \"**/a b.ts\":\n  uses g\n  !import @kobalte/core, motion -> primitives/*\n  import solid-js, ./\n  !ast <button, <dialog\n  !regex #[0-9a-f]{3,8} -> tokens.css\n  !regex \"a,b\", \"x -> y\"\n  lock \"export function *\"\n  test tests/f.test.ts\n";
        let spec = parse_spec(src, "repo.aspc").unwrap();
        let out = compile_frozen(&spec);
        let again = parse_spec(&out, "repo.aspc").unwrap();
        assert_eq!(compile_frozen(&again), out);
        for (a, b) in spec.layers[0].rules.iter().zip(&again.layers[0].rules) {
            assert_eq!((&a.kind, &a.patterns, &a.replacement), (&b.kind, &b.patterns, &b.replacement));
        }
        assert_eq!(spec.layers[0].globs, again.layers[0].globs);
        assert!(out.contains("  import solid-js, ./\n"));
        assert!(out.contains("  uses g\n"));
        assert!(out.contains("  !import @kobalte/core, motion -> primitives/*\n"));
    }
}
