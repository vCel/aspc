//! Source parsing for `import`/`!import` and `!ast` rules.
//!
//! JS, JSX, TS, TSX, Rust and Python files are parsed with tree-sitter, so rules
//! see real import statements and real syntax nodes: comments and strings never
//! match, multi-line imports and JSX tags are read whole, and Rust paths used
//! inline (`std::process::Command::new`) count for blocklists.
//!
//! Other extensions (`.vue`, `.svelte`, `.astro`, ...) and patterns that aren't
//! plain names, calls, macros or JSX tags fall back to the line-based text
//! matching of aspc 0.3. A file that doesn't parse cleanly gets both, so a
//! syntax error can't hide an import from the checker.

use regex::Regex;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};
use tree_sitter::{Node, Parser, Tree};

// ---------------------------------------------------------------------------
// Languages
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    /// `.js`, `.mjs`, `.cjs`, `.jsx`
    Js,
    /// `.ts`, `.mts`, `.cts`
    Ts,
    /// `.tsx`
    Tsx,
    Rust,
    Python,
    /// Anything else: text matching with JS-style import rules.
    Other,
}

/// Which separator a module path uses, for import pattern matching.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    Js,
    Rust,
    Python,
}

impl Lang {
    pub fn of(path: &str) -> Lang {
        let name = path.rsplit('/').next().unwrap_or(path);
        let ext = match name.rsplit_once('.') {
            Some((_, e)) => e,
            None => "",
        };
        match ext {
            "js" | "mjs" | "cjs" | "jsx" => Lang::Js,
            "ts" | "mts" | "cts" => Lang::Ts,
            "tsx" => Lang::Tsx,
            "rs" => Lang::Rust,
            "py" | "pyi" => Lang::Python,
            _ => Lang::Other,
        }
    }

    pub fn family(self) -> Family {
        match self {
            Lang::Rust => Family::Rust,
            Lang::Python => Family::Python,
            _ => Family::Js,
        }
    }

    fn is_js(self) -> bool {
        matches!(self, Lang::Js | Lang::Ts | Lang::Tsx)
    }

    fn grammar(self) -> Option<tree_sitter::Language> {
        match self {
            #[cfg(feature = "lang-js")]
            Lang::Js => Some(tree_sitter_javascript::LANGUAGE.into()),
            #[cfg(feature = "lang-ts")]
            Lang::Ts => Some(tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into()),
            #[cfg(feature = "lang-ts")]
            Lang::Tsx => Some(tree_sitter_typescript::LANGUAGE_TSX.into()),
            #[cfg(feature = "lang-rust")]
            Lang::Rust => Some(tree_sitter_rust::LANGUAGE.into()),
            #[cfg(feature = "lang-python")]
            Lang::Python => Some(tree_sitter_python::LANGUAGE.into()),
            _ => None,
        }
    }

    /// The grammar's index in [`GRAMMARS`], or `None` for `Other`.
    fn grammar_index(self) -> Option<usize> {
        match self {
            Lang::Js => Some(0),
            Lang::Ts | Lang::Tsx => Some(1),
            Lang::Rust => Some(2),
            Lang::Python => Some(3),
            Lang::Other => None,
        }
    }
}

/// Each grammar: its name, the Cargo feature that builds it in, and whether
/// this binary has it.
pub const GRAMMARS: [(&str, &str, bool); 4] = [
    ("JavaScript", "lang-js", cfg!(feature = "lang-js")),
    ("TypeScript", "lang-ts", cfg!(feature = "lang-ts")),
    ("Rust", "lang-rust", cfg!(feature = "lang-rust")),
    ("Python", "lang-python", cfg!(feature = "lang-python")),
];

impl Lang {
    /// The grammar this file needs when this binary was built without it, as
    /// (name, feature), or `None` when it is built in or the file needs none.
    pub fn missing_grammar(self) -> Option<(&'static str, &'static str)> {
        let (name, feature, have) = GRAMMARS[self.grammar_index()?];
        (!have).then_some((name, feature))
    }
}

/// One bit per entry of [`GRAMMARS`]: a file needed that grammar and this
/// binary doesn't have it.
static MISSING: AtomicU8 = AtomicU8::new(0);

/// Records that a checked file needed `lang`'s grammar and this binary
/// doesn't have it. Only real checks call this, not self-test examples or a
/// parse whose tree no rule reads.
pub fn note_missing(lang: Lang) {
    if lang.missing_grammar().is_some()
        && let Some(i) = lang.grammar_index()
    {
        MISSING.fetch_or(1 << i, Ordering::Relaxed);
    }
}

/// Grammars that files needed since the program started but that aren't
/// built in, as (name, feature).
pub fn missing_grammars() -> Vec<(&'static str, &'static str)> {
    let bits = MISSING.load(Ordering::Relaxed);
    GRAMMARS
        .iter()
        .enumerate()
        .filter(|(i, _)| bits & (1 << i) != 0)
        .map(|(_, (name, feature, _))| (*name, *feature))
        .collect()
}

/// `aspc 0.13.0` plus the grammars this binary has, for `aspc --version`.
pub fn long_version() -> &'static str {
    static V: OnceLock<String> = OnceLock::new();
    V.get_or_init(|| {
        let have: Vec<&str> = GRAMMARS.iter().filter(|g| g.2).map(|g| g.0).collect();
        let have = if have.is_empty() { "none".to_string() } else { have.join(", ") };
        format!("{}\ngrammars: {have}", env!("CARGO_PKG_VERSION"))
    })
}

// ---------------------------------------------------------------------------
// Parsed source
// ---------------------------------------------------------------------------

pub struct Source<'a> {
    pub text: &'a str,
    pub lang: Lang,
    tree: Option<Tree>,
}

impl<'a> Source<'a> {
    pub fn parse(text: &'a str, lang: Lang) -> Self {
        let grammar = lang.grammar();
        let tree = grammar.and_then(|g| {
            let mut p = Parser::new();
            p.set_language(&g).ok()?;
            p.parse(text, None)
        });
        Source { text, lang, tree }
    }

    /// True when the file was parsed and the parse found no syntax errors.
    pub fn clean(&self) -> bool {
        self.tree.as_ref().is_some_and(|t| !t.root_node().has_error())
    }

    fn src(&self, n: Node) -> &'a str {
        n.utf8_text(self.text.as_bytes()).unwrap_or("")
    }

    /// Node text with all whitespace removed (`a . b` -> `a.b`).
    fn compact(&self, n: Node) -> String {
        self.src(n).chars().filter(|c| !c.is_whitespace()).collect()
    }
}

fn line_of(n: Node) -> usize {
    n.start_position().row + 1
}

/// Calls `f` on every node of the tree, depth first.
fn each_node<'t>(root: Node<'t>, mut f: impl FnMut(Node<'t>)) {
    let mut c = root.walk();
    loop {
        f(c.node());
        if c.goto_first_child() {
            continue;
        }
        loop {
            if c.goto_next_sibling() {
                break;
            }
            if !c.goto_parent() {
                return;
            }
        }
    }
}

fn has_ancestor(n: Node, kind: &str) -> bool {
    let mut p = n.parent();
    while let Some(x) = p {
        if x.kind() == kind {
            return true;
        }
        p = x.parent();
    }
    false
}

// ---------------------------------------------------------------------------
// Functions (for `limit functions:`)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FnInfo {
    pub name: String,
    /// 1-based line where the function starts.
    pub line: usize,
    /// Lines from the first line of the function to its last, inclusive.
    pub lines: usize,
    /// Parameters, not counting `self` / `cls` / `this`.
    pub params: usize,
    /// Characters (not bytes) from the start of the function to its end.
    pub chars: usize,
}

fn is_function(lang: Lang, kind: &str) -> bool {
    match lang.family() {
        Family::Js => matches!(
            kind,
            "function_declaration"
                | "function_expression"
                | "function"
                | "generator_function_declaration"
                | "generator_function"
                | "arrow_function"
                | "method_definition"
        ),
        Family::Rust => kind == "function_item",
        Family::Python => kind == "function_definition",
    }
}

/// Every function, method and arrow function in the file. Empty when the
/// language has no grammar here (for example `.vue`).
pub fn functions(s: &Source) -> Vec<FnInfo> {
    let mut out = Vec::new();
    let Some(tree) = &s.tree else { return out };
    if s.lang == Lang::Other {
        return out;
    }
    each_node(tree.root_node(), |n| {
        if !n.is_named() || !is_function(s.lang, n.kind()) {
            return;
        }
        let name = n
            .child_by_field_name("name")
            .map(|x| s.src(x).to_string())
            .or_else(|| {
                // `const total = () => ...` / `total: function () {}`
                let p = n.parent()?;
                match p.kind() {
                    "variable_declarator" | "assignment_expression" => {
                        p.child_by_field_name("name").or_else(|| p.child_by_field_name("left"))
                    }
                    "pair" => p.child_by_field_name("key"),
                    _ => None,
                }
                .map(|x| s.src(x).to_string())
            })
            .unwrap_or_else(|| "(anonymous)".to_string());
        let params = match n.child_by_field_name("parameters") {
            Some(ps) => {
                let mut c = ps.walk();
                ps.named_children(&mut c)
                    .filter(|p| !matches!(p.kind(), "comment" | "self_parameter"))
                    .filter(|p| {
                        let t = s.src(*p);
                        let head = t.split([':', '=']).next().unwrap_or("").trim();
                        !matches!(head, "self" | "cls" | "this")
                    })
                    .count()
            }
            // `x => x + 1`
            None => usize::from(n.child_by_field_name("parameter").is_some()),
        };
        let start = n.start_position().row;
        let end = n.end_position().row;
        let chars = s.text.get(n.start_byte()..n.end_byte()).map_or(0, |t| t.chars().count());
        out.push(FnInfo { name, line: start + 1, lines: end - start + 1, params, chars });
    });
    out
}

// ---------------------------------------------------------------------------
// Imports
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportKind {
    /// An import statement, `require`, `import()`, `use`, `extern crate`, ...
    Import,
    /// A Rust path used inline without a `use` (`std::process::Command::new`).
    /// Counts for `!import` blocklists only: in an allowlist every `Foo::new`
    /// would need listing.
    Path,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportRef {
    pub line: usize,
    /// `None` for a dynamic import whose module isn't a literal
    /// (`import(name)`, `require(x)`, `importlib.import_module(m)`).
    pub target: Option<String>,
    pub kind: ImportKind,
}

impl ImportRef {
    fn new(line: usize, target: impl Into<String>, kind: ImportKind) -> Self {
        ImportRef { line, target: Some(target.into()), kind }
    }
    fn dynamic(line: usize) -> Self {
        ImportRef { line, target: None, kind: ImportKind::Import }
    }
}

/// Every import in the file, in source order.
pub fn imports(s: &Source) -> Vec<ImportRef> {
    let mut out = match &s.tree {
        Some(t) => match s.lang.family() {
            Family::Js => js_imports(s, t.root_node()),
            Family::Rust => rust_imports(s, t.root_node()),
            Family::Python => py_imports(s, t.root_node()),
        },
        None => Vec::new(),
    };
    if !s.clean() {
        // No tree, or one with syntax errors: add the text reading so an
        // error region can't hide an import.
        for (line, target) in text_imports(s.text, s.lang.family()) {
            let r = ImportRef::new(line, target, ImportKind::Import);
            if !out.contains(&r) {
                out.push(r);
            }
        }
    }
    out.sort_by_key(|r| r.line);
    out
}

/// The value of a string literal, or `None` when it isn't a plain literal
/// (a template with `${}`, an f-string, a concatenation, ...).
fn literal(s: &Source, n: Node) -> Option<String> {
    match n.kind() {
        "string" if s.lang.is_js() => {
            let t = s.src(n);
            Some(t.get(1..t.len().saturating_sub(1))?.to_string())
        }
        "template_string" if s.lang.is_js() => {
            let mut c = n.walk();
            if n.named_children(&mut c).any(|ch| ch.kind() == "template_substitution") {
                return None;
            }
            let t = s.src(n);
            Some(t.get(1..t.len().saturating_sub(1))?.to_string())
        }
        "string" if s.lang == Lang::Python => {
            let mut c = n.walk();
            let mut value = String::new();
            for ch in n.named_children(&mut c) {
                match ch.kind() {
                    "string_start" | "string_end" => {}
                    "string_content" => value.push_str(s.src(ch)),
                    _ => return None, // interpolation
                }
            }
            Some(value)
        }
        _ => None,
    }
}

fn first_arg(n: Node) -> Option<Node> {
    let args = n.child_by_field_name("arguments")?;
    let mut c = args.walk();
    args.named_children(&mut c).find(|a| a.kind() != "comment")
}

fn js_imports(s: &Source, root: Node) -> Vec<ImportRef> {
    let mut out = Vec::new();
    each_node(root, |n| match n.kind() {
        // import x from "a"; import "a"; import type { T } from "a"
        // export { x } from "a"; export * from "a"
        "import_statement" | "export_statement" | "import_require_clause" => {
            if let Some(src) = n.child_by_field_name("source")
                && let Some(v) = literal(s, src) {
                    out.push(ImportRef::new(line_of(src), v, ImportKind::Import));
                }
        }
        // import("a"), require("a")
        "call_expression" => {
            let Some(f) = n.child_by_field_name("function") else { return };
            let is_import = f.kind() == "import" || (f.kind() == "identifier" && s.src(f) == "require");
            if !is_import {
                return;
            }
            match first_arg(n).and_then(|a| literal(s, a)) {
                Some(v) => out.push(ImportRef::new(line_of(n), v, ImportKind::Import)),
                None => out.push(ImportRef::dynamic(line_of(n))),
            }
        }
        _ => {}
    });
    out
}

fn join_rs(prefix: &str, part: &str) -> String {
    let part = part.trim_start_matches("::");
    if prefix.is_empty() {
        part.to_string()
    } else if part == "self" {
        prefix.to_string()
    } else {
        format!("{prefix}::{part}")
    }
}

/// Expands a `use` tree: `use a::{b, c::{d, e as f}, self}` gives
/// `a::b`, `a::c::d`, `a::c::e`, `a`.
fn expand_use(s: &Source, n: Node, prefix: &str, out: &mut Vec<ImportRef>) {
    match n.kind() {
        "scoped_use_list" => {
            let p = match n.child_by_field_name("path") {
                Some(p) => join_rs(prefix, &s.compact(p)),
                None => prefix.to_string(),
            };
            if let Some(list) = n.child_by_field_name("list") {
                expand_use(s, list, &p, out);
            }
        }
        "use_list" => {
            let mut c = n.walk();
            for ch in n.named_children(&mut c) {
                expand_use(s, ch, prefix, out);
            }
        }
        "use_as_clause" => {
            if let Some(p) = n.child_by_field_name("path") {
                out.push(ImportRef::new(line_of(p), join_rs(prefix, &s.compact(p)), ImportKind::Import));
            }
        }
        "use_wildcard" => {
            let mut c = n.walk();
            let path = n.named_children(&mut c).next();
            let target = match path {
                Some(p) => join_rs(prefix, &s.compact(p)),
                None => prefix.to_string(),
            };
            if !target.is_empty() {
                out.push(ImportRef::new(line_of(n), target, ImportKind::Import));
            }
        }
        "comment" | "line_comment" | "block_comment" => {}
        _ => out.push(ImportRef::new(line_of(n), join_rs(prefix, &s.compact(n)), ImportKind::Import)),
    }
}

/// `std::collections::HashMap::<K, V>::new` -> `std::collections::HashMap::new`
fn strip_generics(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    let mut depth = 0usize;
    for ch in path.chars() {
        match ch {
            '<' => depth += 1,
            '>' if depth > 0 => depth -= 1,
            _ if depth == 0 => out.push(ch),
            _ => {}
        }
    }
    out.replace("::::", "::").trim_end_matches("::").trim_start_matches("::").to_string()
}

fn rust_imports(s: &Source, root: Node) -> Vec<ImportRef> {
    let mut out = Vec::new();
    each_node(root, |n| match n.kind() {
        "use_declaration" => {
            if let Some(arg) = n.child_by_field_name("argument") {
                expand_use(s, arg, "", &mut out);
            }
        }
        "extern_crate_declaration" => {
            if let Some(name) = n.child_by_field_name("name") {
                out.push(ImportRef::new(line_of(n), s.src(name), ImportKind::Import));
            }
        }
        "scoped_identifier" | "scoped_type_identifier" => {
            // Only the outermost path, and not inside a `use` (read above).
            if let Some(p) = n.parent() {
                let inner = matches!(p.kind(), "scoped_identifier" | "scoped_type_identifier" | "generic_type")
                    && p.child_by_field_name("path").is_some_and(|x| x.id() == n.id());
                let generic_fn = p.kind() == "generic_function";
                if inner && !generic_fn {
                    return;
                }
            }
            if has_ancestor(n, "use_declaration") || has_ancestor(n, "use_as_clause") {
                return;
            }
            let path = strip_generics(&s.compact(n));
            if path.contains("::") {
                out.push(ImportRef::new(line_of(n), path, ImportKind::Path));
            }
        }
        _ => {}
    });
    out
}

fn py_imports(s: &Source, root: Node) -> Vec<ImportRef> {
    let mut out = Vec::new();
    each_node(root, |n| match n.kind() {
        "import_statement" => {
            let mut c = n.walk();
            for name in n.children_by_field_name("name", &mut c) {
                let module = if name.kind() == "aliased_import" { name.child_by_field_name("name") } else { Some(name) };
                if let Some(m) = module {
                    out.push(ImportRef::new(line_of(m), s.compact(m), ImportKind::Import));
                }
            }
        }
        "import_from_statement" => {
            if let Some(m) = n.child_by_field_name("module_name") {
                out.push(ImportRef::new(line_of(m), s.compact(m), ImportKind::Import));
            }
        }
        "future_import_statement" => out.push(ImportRef::new(line_of(n), "__future__", ImportKind::Import)),
        // importlib.import_module("a"), import_module("a"), __import__("a")
        "call" => {
            let Some(f) = n.child_by_field_name("function") else { return };
            let name = s.compact(f);
            if !matches!(name.as_str(), "importlib.import_module" | "import_module" | "__import__") {
                return;
            }
            match first_arg(n).and_then(|a| literal(s, a)) {
                Some(v) => out.push(ImportRef::new(line_of(n), v, ImportKind::Import)),
                None => out.push(ImportRef::dynamic(line_of(n))),
            }
        }
        _ => {}
    });
    out
}

// ---------------------------------------------------------------------------
// !ast
// ---------------------------------------------------------------------------

/// What an `!ast` pattern asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AstPat {
    /// `<button`, `<Dialog.Root`: a JSX element with that tag, or
    /// `createElement("button")`.
    Tag(String),
    /// `fetch(`, `document.write(`: a call to that function or method.
    Call(String),
    /// `println!`, `std::dbg!`: a Rust macro call.
    Macro(String),
    /// `fetch`, `document.cookie`, `std::process`: that name or path used as
    /// code (identifiers, properties, member and scoped paths).
    Name(String),
    /// Anything else: the 0.3 token-aware line match.
    Text(String),
}

pub fn is_ident_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '$'
}

/// `a`, `a.b`, `a::b::c`: identifiers joined by `.` or `::`.
fn is_path(p: &str) -> bool {
    !p.is_empty()
        && p.replace("::", ".").split('.').all(|seg| !seg.is_empty() && seg.chars().all(is_ident_char))
        && !p.starts_with(|c: char| c.is_ascii_digit())
}

impl AstPat {
    /// True when matching this pattern in a `lang` file reads the syntax tree.
    /// Plain text patterns, and tags or macros outside their language, use
    /// the text match.
    pub fn uses_tree(&self, lang: Lang) -> bool {
        match self {
            AstPat::Text(_) => false,
            AstPat::Tag(_) => lang.is_js(),
            AstPat::Macro(_) => lang == Lang::Rust,
            AstPat::Call(_) | AstPat::Name(_) => true,
        }
    }

    pub fn new(p: &str) -> AstPat {
        let p = p.trim();
        if let Some(tag) = p.strip_prefix('<')
            && is_path(tag) && !tag.contains("::") {
                return AstPat::Tag(tag.to_string());
            }
        if let Some(f) = p.strip_suffix('(')
            && is_path(f) {
                return AstPat::Call(f.to_string());
            }
        if let Some(m) = p.strip_suffix('!')
            && is_path(m) && !m.contains('.') {
                return AstPat::Macro(m.to_string());
            }
        if is_path(p) {
            return AstPat::Name(p.to_string());
        }
        AstPat::Text(p.to_string())
    }
}

/// True when `text` is `pat`, or ends with `pat` right after a `.`, `?.` or `::`.
fn path_ends_with(text: &str, pat: &str) -> bool {
    text == pat
        || text
            .strip_suffix(pat)
            .is_some_and(|head| head.ends_with('.') || head.ends_with("::"))
}

const NAME_KINDS: &[&str] = &[
    "identifier",
    "property_identifier",
    "private_property_identifier",
    "shorthand_property_identifier",
    "shorthand_property_identifier_pattern",
    "type_identifier",
    "field_identifier",
    "statement_identifier",
];

const PATH_KINDS: &[&str] = &[
    "member_expression",
    "nested_identifier",
    "nested_type_identifier",
    "attribute",
    "scoped_identifier",
    "scoped_type_identifier",
    "field_expression",
    "dotted_name",
];

/// Lines where `pat` occurs in the file, in order, each once.
pub fn ast_lines(s: &Source, pat: &AstPat) -> Vec<usize> {
    // Tag patterns only mean something in JS, macros only in Rust; elsewhere,
    // and for plain text patterns, use the text match.
    let by_tree = pat.uses_tree(s.lang);
    let mut lines = Vec::new();
    if let (true, Some(tree)) = (by_tree, &s.tree) {
        each_node(tree.root_node(), |n| {
            if node_matches(s, n, pat) {
                lines.push(line_of(n));
            }
        });
    }
    if !by_tree || !s.clean() {
        let raw = match pat {
            AstPat::Tag(t) => format!("<{t}"),
            AstPat::Call(c) => c.clone(),
            AstPat::Macro(m) => format!("{m}!"),
            AstPat::Name(n) | AstPat::Text(n) => n.clone(),
        };
        for (idx, line) in s.text.lines().enumerate() {
            if text_match(line, &raw, s.lang) {
                lines.push(idx + 1);
            }
        }
    }
    lines.sort_unstable();
    lines.dedup();
    lines
}

fn node_matches(s: &Source, n: Node, pat: &AstPat) -> bool {
    match pat {
        AstPat::Tag(tag) => match n.kind() {
            "jsx_opening_element" | "jsx_self_closing_element" => {
                n.child_by_field_name("name").is_some_and(|name| s.compact(name) == *tag)
            }
            "call_expression" => {
                let Some(f) = n.child_by_field_name("function") else { return false };
                let callee = s.compact(f);
                (path_ends_with(&callee, "createElement") || callee == "h" || callee == "jsx" || callee == "jsxs")
                    && first_arg(n).and_then(|a| literal(s, a)).is_some_and(|v| v == *tag)
            }
            _ => false,
        },
        AstPat::Call(name) => match n.kind() {
            "call_expression" | "call" | "new_expression" => {
                let f = n.child_by_field_name("function").or_else(|| n.child_by_field_name("constructor"));
                f.is_some_and(|f| {
                    let callee = strip_generics(&s.compact(f)).replace("?.", ".");
                    path_ends_with(&callee, name)
                })
            }
            _ => false,
        },
        AstPat::Macro(name) => {
            n.kind() == "macro_invocation"
                && n.child_by_field_name("macro").is_some_and(|m| path_ends_with(&s.compact(m), name))
        }
        AstPat::Name(name) => {
            let k = n.kind();
            if !name.contains('.') && !name.contains("::") {
                return NAME_KINDS.contains(&k) && s.src(n) == name;
            }
            if !PATH_KINDS.contains(&k) {
                return false;
            }
            // Report the outermost match only: in `a.b.c` with pattern `a.b`,
            // the `a.b` node matches, not `a.b.c`.
            let text = strip_generics(&s.compact(n)).replace("?.", ".");
            path_ends_with(&text, name)
        }
        AstPat::Text(_) => false,
    }
}

// ---------------------------------------------------------------------------
// Text fallback (aspc 0.3 behavior)
// ---------------------------------------------------------------------------

fn re(cell: &'static OnceLock<Regex>, src: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(src).expect("built-in regex"))
}

fn is_comment_line(trimmed: &str, lang: Lang) -> bool {
    match lang {
        Lang::Python => trimmed.starts_with('#'),
        _ => trimmed.starts_with("//") || trimmed.starts_with("/*") || trimmed.starts_with('*'),
    }
}

/// Line-based import reading, used for files without a grammar and as a
/// backstop for files with syntax errors.
pub fn text_imports(content: &str, family: Family) -> Vec<(usize, String)> {
    static JS: OnceLock<Regex> = OnceLock::new();
    static RS_USE: OnceLock<Regex> = OnceLock::new();
    static RS_CRATE: OnceLock<Regex> = OnceLock::new();
    static PY_FROM: OnceLock<Regex> = OnceLock::new();
    static PY_IMPORT: OnceLock<Regex> = OnceLock::new();

    let comment_lang = match family {
        Family::Python => Lang::Python,
        _ => Lang::Js,
    };
    let mut out = Vec::new();
    for (idx, line) in content.lines().enumerate() {
        let trimmed = line.trim_start();
        if is_comment_line(trimmed, comment_lang) {
            continue;
        }
        let ln = idx + 1;
        match family {
            Family::Js => {
                let js = re(
                    &JS,
                    r#"(?:\bfrom\s*|^import\s*|\bimport\s*\(\s*|\brequire\s*\(\s*)["'`]([^"'`]+)["'`]"#,
                );
                for cap in js.captures_iter(trimmed) {
                    out.push((ln, cap[1].to_string()));
                }
            }
            Family::Rust => {
                let use_re = re(
                    &RS_USE,
                    r"^(?:pub(?:\([^)]*\))?\s+)?use\s+(?:::)?([A-Za-z_][A-Za-z0-9_]*(?:::[A-Za-z_][A-Za-z0-9_]*)*)",
                );
                let crate_re = re(&RS_CRATE, r"^extern\s+crate\s+([A-Za-z_][A-Za-z0-9_]*)");
                if let Some(c) = use_re.captures(trimmed).or_else(|| crate_re.captures(trimmed)) {
                    out.push((ln, c[1].to_string()));
                }
            }
            Family::Python => {
                let from_re = re(&PY_FROM, r"^from\s+(\.*[A-Za-z0-9_.]*)\s+import\b");
                let import_re = re(&PY_IMPORT, r"^import\s+(.+)$");
                if let Some(c) = from_re.captures(trimmed) {
                    out.push((ln, c[1].to_string()));
                } else if let Some(c) = import_re.captures(trimmed) {
                    for part in c[1].split(',') {
                        let name = part.split_whitespace().next().unwrap_or("");
                        if !name.is_empty() {
                            out.push((ln, name.to_string()));
                        }
                    }
                }
            }
        }
    }
    out
}

/// Token-aware line match: `<button` matches `<button>` but not
/// `<buttonGroup`, `fetch` doesn't match `prefetch`. Comment lines are skipped.
pub fn text_match(line: &str, pat: &str, lang: Lang) -> bool {
    if pat.is_empty() || is_comment_line(line.trim_start(), lang) {
        return false;
    }
    let first_ident = pat.chars().next().is_some_and(is_ident_char);
    let last_ident = pat.chars().last().is_some_and(is_ident_char);
    let mut from = 0;
    while let Some(off) = line[from..].find(pat) {
        let start = from + off;
        let end = start + pat.len();
        let before_ok = !first_ident || !line[..start].chars().next_back().is_some_and(is_ident_char);
        let after_ok = !last_ident || !line[end..].chars().next().is_some_and(is_ident_char);
        if before_ok && after_ok {
            return true;
        }
        from = start + pat.chars().next().map_or(1, char::len_utf8);
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_version_lists_built_in_grammars() {
        let v = long_version();
        assert!(v.starts_with(env!("CARGO_PKG_VERSION")));
        for (name, _, have) in GRAMMARS {
            assert_eq!(v.contains(name), have, "{v}");
        }
    }

    /// Run with `cargo test --no-default-features missing_grammar`.
    #[cfg(not(feature = "lang-python"))]
    #[test]
    fn missing_grammar_falls_back_to_text_and_is_noted() {
        let s = Source::parse("import requests\n\ndef f():\n    pass\n", Lang::Python);
        assert!(!s.clean());
        let found: Vec<_> = imports(&s).into_iter().map(|r| r.target).collect();
        assert_eq!(found, vec![Some("requests".to_string())]);
        assert!(functions(&s).is_empty());
        // Parsing alone records nothing; a check that needs the tree does.
        note_missing(Lang::Python);
        assert!(missing_grammars().contains(&("Python", "lang-python")));
    }

    fn targets(src: &str, path: &str) -> Vec<(usize, Option<String>, ImportKind)> {
        let s = Source::parse(src, Lang::of(path));
        imports(&s).into_iter().map(|r| (r.line, r.target, r.kind)).collect()
    }

    fn names(src: &str, path: &str) -> Vec<String> {
        targets(src, path).into_iter().filter(|x| x.2 == ImportKind::Import).filter_map(|x| x.1).collect()
    }

    fn fns(src: &str, path: &str) -> Vec<(String, usize, usize, usize)> {
        functions(&Source::parse(src, Lang::of(path)))
            .into_iter()
            .map(|f| (f.name, f.line, f.lines, f.params))
            .collect()
    }

    #[test]
    fn finds_functions_and_counts_them() {
        let ts = "function a(x: number, y = 2) {\n  return x;\n}\nconst b = (p) => {\n  return p;\n};\nconst c = q => q;\nclass K {\n  m(this: K, a: string) {\n  }\n}\n";
        assert_eq!(
            fns(ts, "a.ts"),
            vec![
                ("a".into(), 1, 3, 2),
                ("b".into(), 4, 3, 1),
                ("c".into(), 7, 1, 1),
                ("m".into(), 9, 2, 1),
            ]
        );
        let rs = "impl S {\n    fn go(&self, a: u8, b: u8) -> u8 {\n        a + b\n    }\n}\nfn free() {}\n";
        assert_eq!(fns(rs, "a.rs"), vec![("go".into(), 2, 3, 2), ("free".into(), 6, 1, 0)]);
        let py = "class C:\n    def m(self, a, *rest, k=1):\n        pass\n\ndef f():\n    pass\n";
        assert_eq!(fns(py, "a.py"), vec![("m".into(), 2, 2, 3), ("f".into(), 5, 2, 0)]);
        assert!(fns("<script>function x(){}</script>", "a.vue").is_empty());
    }

    fn hits(src: &str, path: &str, pat: &str) -> Vec<usize> {
        ast_lines(&Source::parse(src, Lang::of(path)), &AstPat::new(pat))
    }

    #[test]
    fn languages_by_extension() {
        assert_eq!(Lang::of("a/b.tsx"), Lang::Tsx);
        assert_eq!(Lang::of("a/b.mts"), Lang::Ts);
        assert_eq!(Lang::of("a/b.jsx"), Lang::Js);
        assert_eq!(Lang::of("a/b.pyi"), Lang::Python);
        assert_eq!(Lang::of("a/b.vue"), Lang::Other);
        assert_eq!(Lang::of("a.d/Makefile"), Lang::Other);
    }

    #[test]
    fn js_imports_from_the_tree() {
        let src = r#"import {
  Dialog,
  Popover,
} from "@kobalte/core";
import type { T } from './types';
// import x from "commented";
const s = "import y from 'in-a-string'";
export * from "re";
const a = await import("dyn");
const b = require(`tpl`);
const c = import(name);
const d = require(`a/${x}`);
"#;
        assert_eq!(
            targets(src, "a.ts"),
            vec![
                (4, Some("@kobalte/core".into()), ImportKind::Import),
                (5, Some("./types".into()), ImportKind::Import),
                (8, Some("re".into()), ImportKind::Import),
                (9, Some("dyn".into()), ImportKind::Import),
                (10, Some("tpl".into()), ImportKind::Import),
                (11, None, ImportKind::Import),
                (12, None, ImportKind::Import),
            ]
        );
        assert_eq!(names("import x = require(\"old\");\n", "a.ts"), vec!["old"]);
        assert_eq!(names("import { a } from 'a';\nconst el = <div>{a}</div>;\n", "a.tsx"), vec!["a"]);
    }

    #[test]
    fn rust_use_trees_and_inline_paths() {
        let src = "use std::{fs, io::{self, Read as R}, collections::*};\npub use crate::x::{a, b};\nuse ::serde::Serialize;\nextern crate libc;\n// use nope;\nfn main() {\n    let _ = std::process::Command::new(\"sh\");\n    let _: Vec<std::fs::File> = Vec::new();\n    let s = \"use fake;\";\n}\n";
        assert_eq!(
            names(src, "a.rs"),
            vec!["std::fs", "std::io", "std::io::Read", "std::collections", "crate::x::a", "crate::x::b", "serde::Serialize", "libc"]
        );
        let paths: Vec<String> =
            targets(src, "a.rs").into_iter().filter(|x| x.2 == ImportKind::Path).filter_map(|x| x.1).collect();
        assert_eq!(paths, vec!["std::process::Command::new", "std::fs::File", "Vec::new"]);
    }

    #[test]
    fn python_imports_from_the_tree() {
        let src = "import os, sys as s\nfrom a.b import (\n    c,\n    d,\n)\nfrom . import e\nfrom ..pkg import f\nfrom __future__ import annotations\n# import g\nx = \"import h\"\ndef f():\n    import json\nm = importlib.import_module(\"plugins.x\")\nn = __import__(name)\n";
        assert_eq!(
            targets(src, "a.py").into_iter().map(|x| (x.0, x.1)).collect::<Vec<_>>(),
            vec![
                (1, Some("os".into())),
                (1, Some("sys".into())),
                (2, Some("a.b".into())),
                (6, Some(".".into())),
                (7, Some("..pkg".into())),
                (8, Some("__future__".into())),
                (12, Some("json".into())),
                (13, Some("plugins.x".into())),
                (14, None),
            ]
        );
    }

    #[test]
    fn syntax_errors_fall_back_to_text_too() {
        // The broken line can confuse the tree; the text reading still finds the import.
        let src = "const = = ;\nimport { x } from \"still-found\";\n";
        assert!(names(src, "a.ts").contains(&"still-found".to_string()));
        assert_eq!(names("import a from 'a';\n", "a.vue"), vec!["a"]);
    }

    #[test]
    fn ast_patterns_classify() {
        assert_eq!(AstPat::new("<button"), AstPat::Tag("button".into()));
        assert_eq!(AstPat::new("<Dialog.Root"), AstPat::Tag("Dialog.Root".into()));
        assert_eq!(AstPat::new("fetch("), AstPat::Call("fetch".into()));
        assert_eq!(AstPat::new("println!"), AstPat::Macro("println".into()));
        assert_eq!(AstPat::new("document.cookie"), AstPat::Name("document.cookie".into()));
        assert_eq!(AstPat::new("std::process"), AstPat::Name("std::process".into()));
        assert_eq!(AstPat::new("#[derive"), AstPat::Text("#[derive".into()));
    }

    #[test]
    fn ast_jsx_tags() {
        let src = "// <button> in a comment\nconst s = \"<button>\";\nreturn (\n  <button\n    onClick={go}>ok</button>\n);\nconst g = <buttonGroup />;\nconst r = React.createElement(\"button\");\nconst d = <Dialog.Root />;\n";
        assert_eq!(hits(src, "a.tsx", "<button"), vec![4, 8]);
        assert_eq!(hits(src, "a.tsx", "<Dialog.Root"), vec![9]);
        assert_eq!(hits("<button>\n", "a.vue", "<button"), vec![1]);
    }

    #[test]
    fn ast_names_calls_and_macros() {
        let js = "prefetch();\nawait fetch(url);\nwindow.fetch(u);\nconst s = 'fetch(x)';\n/* fetch(y) */\nconst f = fetch;\ndocument.cookie = 'a';\nx.document.cookie;\napi?.fetch(z);\n";
        assert_eq!(hits(js, "a.js", "fetch("), vec![2, 3, 9]);
        assert_eq!(hits(js, "a.js", "fetch"), vec![2, 3, 6, 9]);
        assert_eq!(hits(js, "a.js", "document.cookie"), vec![7, 8]);
        let rs = "fn main() {\n    println!(\"dbg!\");\n    std::dbg!(x);\n    dbg!(y);\n    let _ = std::process::Command::new(\"sh\");\n    // dbg!(z)\n}\n";
        assert_eq!(hits(rs, "a.rs", "dbg!"), vec![3, 4]);
        assert_eq!(hits(rs, "a.rs", "std::process"), vec![5]);
        assert_eq!(hits(rs, "a.rs", "Command::new("), vec![5]);
        let py = "import subprocess\nsubprocess.run(['ls'])\nx = 'subprocess.run'\nfrom os import system as run\nrun('x')\n";
        assert_eq!(hits(py, "a.py", "subprocess.run("), vec![2]);
        assert_eq!(hits(py, "a.py", "eval"), Vec::<usize>::new());
    }
}
