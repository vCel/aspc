use crate::ast::{
    Example,
    AgentConfig, Branch, GlobPat, HookBlock, HookStmt, Layer, Limit, LimitTarget, Measure, RuleDef, RuleKind,
    SelectiveLoad, Spec, StaticRule, Unless, Cond,
};
use crate::paths::{self, RootPaths};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

enum BlockCtx {
    Top,
    Config,
    Cmds,
    Layer(usize),
    Hook(usize),
    Rule(String),
}

/// Bare words a condition may test on their own.
const BARE_CONDITIONS: &[&str] = &["installed", "check_fail", "violations", "path", "cmd", "tool", "file"];

// ---------------------------------------------------------------------------
// Loading
// ---------------------------------------------------------------------------

/// Loads one spec file plus everything it imports (`use x.aspc`, `load ... from`).
pub fn load_spec(entry_path: &Path, root: &RootPaths) -> Result<Spec, String> {
    let mut visited = HashSet::new();
    load_spec_inner(entry_path, root, &mut visited)
}

/// Loads the root spec, then every nested `repo.aspc` under `root_dir`, and
/// validates the result. Every command uses this, so `check`, `diff`, `hook`,
/// `mcp`, `compile` and `init` all enforce the same rules.
///
/// Nested specs may add layers, rules, snippets and hooks. They may not redefine
/// anything the root (or another nested spec) already defines, and their
/// `config:`/`cmds:` blocks are ignored. Their layer globs and `test` paths are
/// relative to their own folder, and their hooks only fire for paths inside it.
pub fn load_repo_spec(spec_path: &Path, root_dir: &Path) -> Result<Spec, String> {
    let root = RootPaths::new(root_dir);
    let mut spec = load_spec(spec_path, &root)?;
    let root_spec_canon = fs::canonicalize(spec_path).ok();

    let mut nested: Vec<PathBuf> = paths::walk_files(&root.given)
        .into_iter()
        .filter(|p| p.file_name().is_some_and(|n| n == "repo.aspc"))
        .filter(|p| fs::canonicalize(p).ok() != root_spec_canon)
        .collect();
    nested.sort();

    for path in nested {
        let Some(parent) = path.parent() else { continue };
        let Some(rel_dir) = root.inside(&parent.to_string_lossy()) else { continue };
        if rel_dir == "." {
            // A second spec at the root (e.g. `--spec other.aspc` with a repo.aspc beside it).
            continue;
        }
        let sub = load_spec(&path, &root)?;
        merge_nested(&mut spec, sub, &rel_dir)?;
    }

    validate_spec(&spec)?;
    Ok(spec)
}

fn rebase(dir: &str, pattern: &str) -> String {
    if let Some(abs) = pattern.strip_prefix('/') {
        return abs.to_string(); // `/x` in a nested spec means root-relative `x`
    }
    format!("{dir}/{}", pattern.trim_start_matches("./"))
}

fn merge_nested(spec: &mut Spec, sub: Spec, rel_dir: &str) -> Result<(), String> {
    if !sub.config.is_empty() {
        eprintln!(
            "warning: {}: `config:` and `cmds:` in a nested spec are ignored; only the root spec sets them",
            sub.source
        );
    }
    spec.guides.extend(sub.guides);
    for mut layer in sub.layers {
        if spec.layers.iter().any(|l| l.name == layer.name) {
            return Err(format!(
                "{}: layer `{}` is already defined; nested specs may add layers but not redefine them",
                sub.source, layer.name
            ));
        }
        for g in &mut layer.globs {
            g.pattern = rebase(rel_dir, &g.pattern);
        }
        for rule in &mut layer.rules {
            if rule.kind == RuleKind::Test {
                rule.patterns = rule.patterns.iter().map(|p| rebase(rel_dir, p)).collect();
            }
        }
        spec.layers.push(layer);
    }
    for (name, rule) in sub.rules {
        if let Some(existing) = spec.rules.get(&name) {
            return Err(format!(
                "{}: rule `{name}` is already defined in {}; nested specs may not redefine rules",
                rule.source, existing.source
            ));
        }
        spec.rules.insert(name, rule);
    }
    for (k, v) in sub.snippets {
        if spec.snippets.get(&k).is_some_and(|e| e != &v) {
            return Err(format!("{}: snippet `{k}` is already defined differently", sub.source));
        }
        spec.snippets.insert(k, v);
    }
    for (k, v) in sub.aliases {
        if spec.aliases.get(&k).is_some_and(|e| e != &v) {
            return Err(format!("{}: alias `{k}` is already defined differently", sub.source));
        }
        spec.aliases.insert(k, v);
    }
    for (k, v) in sub.lazy_specs {
        spec.lazy_specs.insert(format!("{rel_dir}/{k}"), v);
    }
    for mut hook in sub.hooks {
        hook.scope = Some(rel_dir.to_string());
        spec.hooks.push(hook);
    }
    Ok(())
}

/// Resolves a path named inside a spec. Files read from a spec must stay inside
/// the repo root or the spec's own folder.
fn resolve_spec_path(root: &RootPaths, base_dir: &Path, rel: &str) -> Result<PathBuf, String> {
    let cand = paths::clean(&base_dir.join(rel));
    if root.inside(&cand.to_string_lossy()).is_some() || cand.starts_with(base_dir) {
        Ok(cand)
    } else {
        Err(format!("`{rel}` is outside the repository root"))
    }
}

fn load_spec_inner(
    path: &Path,
    root: &RootPaths,
    visited: &mut HashSet<PathBuf>,
) -> Result<Spec, String> {
    let canonical =
        fs::canonicalize(path).map_err(|e| format!("cannot resolve {}: {e}", path.display()))?;

    if !visited.insert(canonical.clone()) {
        return Err(format!("circular import detected: {}", path.display()));
    }

    let raw = fs::read_to_string(&canonical)
        .map_err(|e| format!("error reading {}: {e}", path.display()))?;

    let source = root
        .inside(&canonical.to_string_lossy())
        .unwrap_or_else(|| paths::to_posix(&canonical));
    let mut spec = parse_spec(&raw, &source)?;
    let base_dir = canonical.parent().unwrap_or_else(|| Path::new(".")).to_path_buf();

    // 1. Resolve `use <target> as <alias>`
    let raw_uses = std::mem::take(&mut spec.aliases);
    for (alias, target) in raw_uses {
        let cleaned = paths::clean(&base_dir.join(&target));
        if target.ends_with(".aspc") {
            let candidate = resolve_spec_path(root, &base_dir, &target)
                .map_err(|e| format!("{source}: use {e}"))?;
            let child = load_spec_inner(&candidate, root, visited)?;
            spec.guides.extend(child.guides);
            for mut layer in child.layers {
                layer.name = format!("{alias}.{}", layer.name);
                // `uses` names layers of the imported spec, which are now prefixed too.
                for rule in layer.rules.iter_mut().filter(|r| r.kind == RuleKind::Uses) {
                    for p in rule.patterns.iter_mut().filter(|p| p.as_str() != "none") {
                        *p = format!("{alias}.{p}");
                    }
                }
                spec.layers.push(layer);
            }
            for (k, v) in child.snippets {
                spec.snippets.insert(format!("{alias}.{k}"), v);
            }
            for (k, v) in child.aliases {
                spec.aliases.insert(format!("{alias}.{k}"), v);
            }
            spec.hooks.extend(child.hooks);
            for (name, rule) in child.rules {
                if spec.rules.contains_key(&name) {
                    return Err(format!("{source}: rule `{name}` from {target} is already defined"));
                }
                spec.rules.insert(name, rule);
            }
        } else if cleaned.is_file() {
            let candidate = resolve_spec_path(root, &base_dir, &target)
                .map_err(|e| format!("{source}: use {e}"))?;
            let text = fs::read_to_string(&candidate)
                .map_err(|e| format!("error reading snippet {}: {e}", candidate.display()))?;
            spec.snippets.insert(alias, text);
        } else {
            spec.aliases.insert(alias, target);
        }
    }

    // 2. Resolve top-level `load <x> from <path>`
    let selective = std::mem::take(&mut spec.selective_loads);
    for item in selective {
        let candidate = resolve_spec_path(root, &base_dir, &item.path)
            .map_err(|e| format!("{source}:{}: load {e}", item.line))?;
        let child = load_spec_inner(&candidate, root, visited)?;
        for sym in &item.symbols {
            if let Some(layer) = child.layers.iter().find(|l| &l.name == sym) {
                spec.layers.push(layer.clone());
            } else if let Some(val) = child.aliases.get(sym) {
                spec.aliases.insert(sym.clone(), val.clone());
            } else if let Some(snip) = child.snippets.get(sym) {
                spec.snippets.insert(sym.clone(), snip.clone());
            } else if let Some(rule) = child.rules.get(sym) {
                spec.rules.insert(sym.clone(), rule.clone());
            } else {
                return Err(format!("{source}:{}: `{sym}` not found in {}", item.line, item.path));
            }
        }
    }

    // 3. Expand aliases inside layers & rules
    let aliases_snapshot = spec.aliases.clone();
    for layer in &mut spec.layers {
        let mut expanded_globs = Vec::new();
        for g in &layer.globs {
            if let Some(aliased) = aliases_snapshot.get(&g.pattern) {
                for mut sub in parse_glob_list(aliased) {
                    sub.exclude ^= g.exclude;
                    expanded_globs.push(sub);
                }
            } else {
                expanded_globs.push(g.clone());
            }
        }
        layer.globs = expanded_globs;

        for rule in &mut layer.rules {
            if rule.kind != RuleKind::Regex && rule.kind != RuleKind::Uses {
                rule.patterns = rule
                    .patterns
                    .iter()
                    .flat_map(|p| {
                        aliases_snapshot
                            .get(p)
                            .map(|a| parse_list(a))
                            .unwrap_or_else(|| vec![p.clone()])
                    })
                    .collect();
            }
            if let Some(rep) = &rule.replacement {
                if let Some(aliased) = aliases_snapshot.get(rep) {
                    rule.replacement = Some(aliased.clone());
                }
            }
        }
    }

    // 4. Pre-load JIT `load ...` actions inside `on` and `rule` statements
    let mut jit_loads = Vec::new();
    {
        let mut collect = |line: usize, a: &str| {
            if let Some(rest) = a.trim().strip_prefix("load ") {
                jit_loads.push((line, rest.to_string()));
            }
        };
        for hook in &spec.hooks {
            for_each_action(&hook.stmts, &mut collect);
        }
        for rule in spec.rules.values() {
            for_each_action(&rule.stmts, &mut collect);
        }
    }

    for (line_no, rest) in jit_loads {
        let (syms, raw_path) = match split_outside_quotes_once(&rest, " from ") {
            Some((s, p)) => (Some(parse_list(s.trim())), unquote(p.trim())),
            None => (None, unquote(rest.trim())),
        };
        let rel = spec.aliases.get(&raw_path).cloned().unwrap_or(raw_path);
        let sub = if let Some(existing) = spec.lazy_specs.get(&rel) {
            existing.clone()
        } else {
            let candidate = resolve_spec_path(root, &base_dir, &rel)
                .map_err(|e| format!("{source}:{line_no}: load {e}"))?;
            let parsed = load_spec_inner(&candidate, root, visited)?;
            spec.lazy_specs.insert(rel.clone(), parsed.clone());
            parsed
        };

        if let Some(requested) = syms {
            for sym in requested {
                let exists = sub.layers.iter().any(|l| l.name == sym)
                    || sub.aliases.contains_key(&sym)
                    || sub.snippets.contains_key(&sym)
                    || sub.rules.contains_key(&sym);
                if !exists {
                    return Err(format!("{source}:{line_no}: `{sym}` not found in {rel}"));
                }
            }
        }
    }

    // 5. Validate referenced `agent.<name>` / `skill.<name>` targets against
    //    local files & `config.agents` / `config.skills`
    let mut agent_refs = Vec::new();
    let mut skill_refs = Vec::new();
    {
        let mut collect = |line: usize, a: &str| {
            let a = a.trim();
            let (rest, is_skill) = match (a.strip_prefix("agent."), a.strip_prefix("skill.")) {
                (Some(r), _) => (r, false),
                (_, Some(r)) => (r, true),
                _ => return,
            };
            let call = split_outside_quotes_once(rest, " or ")
                .map(|(lhs, _)| lhs)
                .unwrap_or(rest);
            let name = call.split('(').next().unwrap_or("").trim();
            if !name.is_empty() {
                if is_skill {
                    skill_refs.push((line, name.to_string()));
                } else {
                    agent_refs.push((line, name.to_string()));
                }
            }
        };
        for hook in &spec.hooks {
            for_each_action(&hook.stmts, &mut collect);
        }
        for rule in spec.rules.values() {
            for_each_action(&rule.stmts, &mut collect);
        }
    }

    let policy = spec.config.missing_agent.as_deref().unwrap_or("self");
    for (line_no, agent_name) in agent_refs {
        if !crate::hook::agent_exists(&agent_name, &spec, &root.given) {
            let msg = format!("{source}:{line_no}: unknown agent `{agent_name}`");
            if policy == "error" {
                return Err(msg);
            }
            eprintln!("warning: {msg}");
        }
    }
    let policy = spec.config.missing_skill.as_deref().unwrap_or("self");
    for (line_no, skill_name) in skill_refs {
        if !crate::hook::skill_exists(&skill_name, &spec, &root.given) {
            let msg = format!("{source}:{line_no}: unknown skill `{skill_name}`");
            if policy == "error" {
                return Err(msg);
            }
            eprintln!("warning: {msg}");
        }
    }

    visited.remove(&canonical);
    Ok(spec)
}

/// Calls `f(line, action)` for every action, recursing into nested branches.
pub fn for_each_action(stmts: &[HookStmt], f: &mut impl FnMut(usize, &str)) {
    for stmt in stmts {
        match stmt {
            HookStmt::Action { actions, line } => {
                for a in actions {
                    f(*line, a);
                }
            }
            HookStmt::CondChain(branches) => {
                for b in branches {
                    for_each_action(&b.body, f);
                }
            }
        }
    }
}

fn for_each_condition(stmts: &[HookStmt], f: &mut impl FnMut(usize, &str)) {
    for stmt in stmts {
        if let HookStmt::CondChain(branches) = stmt {
            for b in branches {
                if let Some(c) = &b.condition {
                    f(b.line, c);
                }
                for_each_condition(&b.body, f);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Validation: fail at load time instead of silently doing nothing at run time
// ---------------------------------------------------------------------------

pub fn validate_spec(spec: &Spec) -> Result<(), String> {
    validate_uses(spec)?;
    // Rule ids name one rule, so an `aspc-allow` comment can't mean two.
    let mut ids: HashMap<&str, String> = HashMap::new();
    for layer in &spec.layers {
        let found = layer
            .rules
            .iter()
            .filter_map(|r| r.id.as_deref().map(|id| (id, &r.source, r.line, r.kind == RuleKind::Test)))
            .chain(layer.limits.iter().filter_map(|l| l.id.as_deref().map(|id| (id, &l.source, l.line, false))));
        for (id, source, line, is_test) in found {
            if is_test {
                return Err(format!("{source}:{line}: `test` rules can't take an id; there is no code line to allow"));
            }
            if let Some(first) = ids.insert(id, format!("{source}:{line}")) {
                return Err(format!("{source}:{line}: rule id `{id}` is already used at {first}"));
            }
        }
    }
    for layer in &spec.layers {
        for (i, l) in layer.limits.iter().enumerate() {
            if layer.limits[..i]
                .iter()
                .any(|o| o.target == l.target && o.measure == l.measure && o.cond.overlaps(&l.cond))
            {
                return Err(format!(
                    "{}:{}: layer `{}` already limits {} {} for these file types; keep one line",
                    l.source,
                    l.line,
                    layer.name,
                    l.target.keyword(),
                    l.measure.keyword()
                ));
            }
        }
        for g in &layer.globs {
            crate::checker::path_glob(&g.pattern)
                .map_err(|e| format!("layer `{}`: {e}", layer.name))?;
        }
        crate::checker::run_self_tests(layer)?;
        for rule in &layer.rules {
            let at = format!("{}:{}", rule.source, rule.line);
            match rule.kind {
                RuleKind::Regex => {
                    for p in &rule.patterns {
                        regex::Regex::new(p)
                            .map_err(|e| format!("{at}: invalid regex `{p}`: {e}"))?;
                    }
                }
                RuleKind::Import | RuleKind::AllowImport => {
                    for p in &rule.patterns {
                        if crate::checker::is_glob(p) {
                            globset::Glob::new(p)
                                .map_err(|e| format!("{at}: invalid pattern `{p}`: {e}"))?;
                        }
                    }
                }
                _ => {}
            }
        }
    }

    for hook in &spec.hooks {
        validate_stmts(&hook.stmts, None, spec, &format!("on {}", hook.event))?;
    }
    for rule in spec.rules.values() {
        validate_stmts(&rule.stmts, rule.param.as_deref(), spec, &format!("{}, rule `{}`", rule.source, rule.name))?;
    }
    for sub in spec.lazy_specs.values() {
        validate_spec(sub)?;
    }
    Ok(())
}

/// `uses` names existing layers, appears at most once per layer, and the
/// layers it connects never form a loop.
fn validate_uses(spec: &Spec) -> Result<(), String> {
    let names: Vec<&str> = spec.layers.iter().map(|l| l.name.as_str()).collect();
    let mut edges: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for layer in &spec.layers {
        let uses: Vec<&crate::ast::StaticRule> = layer.rules.iter().filter(|r| r.kind == RuleKind::Uses).collect();
        if uses.len() > 1 {
            return Err(format!(
                "{}:{}: layer `{}` already has a `uses` line; list every layer on one line",
                uses[1].source, uses[1].line, layer.name
            ));
        }
        let Some(rule) = uses.first() else { continue };
        let at = format!("{}:{}", rule.source, rule.line);
        if rule.patterns.iter().any(|p| p == "none") {
            if rule.patterns.len() > 1 {
                return Err(format!("{at}: `uses none` can't list other layers"));
            }
            continue;
        }
        for p in &rule.patterns {
            if !names.contains(&p.as_str()) {
                return Err(format!(
                    "{at}: `uses {p}`: no layer named `{p}` (layers: {})",
                    names.join(", ")
                ));
            }
            if p == &layer.name {
                continue; // a layer may always use itself
            }
            edges.entry(layer.name.as_str()).or_default().push(p.as_str());
        }
    }
    // Depth-first search for a loop, reported as `a -> b -> a`.
    fn visit<'a>(
        n: &'a str,
        edges: &BTreeMap<&'a str, Vec<&'a str>>,
        stack: &mut Vec<&'a str>,
        done: &mut HashSet<&'a str>,
    ) -> Option<String> {
        if let Some(pos) = stack.iter().position(|s| *s == n) {
            let mut cycle: Vec<&str> = stack[pos..].to_vec();
            cycle.push(n);
            return Some(cycle.join(" -> "));
        }
        if !done.insert(n) {
            return None;
        }
        stack.push(n);
        for next in edges.get(n).into_iter().flatten() {
            if let Some(c) = visit(next, edges, stack, done) {
                return Some(c);
            }
        }
        stack.pop();
        None
    }
    let mut done = HashSet::new();
    for start in edges.keys() {
        if let Some(cycle) = visit(start, &edges, &mut Vec::new(), &mut done) {
            return Err(format!("layers depend on each other in a loop: {cycle}"));
        }
    }
    Ok(())
}

fn validate_stmts(stmts: &[HookStmt], param: Option<&str>, spec: &Spec, ctx: &str) -> Result<(), String> {
    let mut err: Option<String> = None;
    for_each_action(stmts, &mut |line, a| {
        if err.is_none() {
            if let Err(e) = validate_action(a, spec) {
                err = Some(format!("{ctx}, line {line}: {e}"));
            }
        }
    });
    for_each_condition(stmts, &mut |line, c| {
        if err.is_none() {
            if let Err(e) = validate_condition(c, param, spec) {
                err = Some(format!("{ctx}, line {line}: {e}"));
            }
        }
    });
    err.map_or(Ok(()), Err)
}

fn validate_action(action: &str, spec: &Spec) -> Result<(), String> {
    let a = action.trim();
    if matches!(a, "deny" | "ask" | "allow" | "exit" | "return" | "check") {
        return Ok(());
    }
    if let Some(v) = a.strip_prefix("return ") {
        return validate_value(v.trim(), spec);
    }
    if let Some(target) = a.strip_prefix("inject ") {
        let target = target.trim();
        let ok = match target.strip_prefix("layer.") {
            Some(name) => spec.layers.iter().any(|l| l.name == name),
            None => spec.snippets.contains_key(target),
        };
        return if ok { Ok(()) } else { Err(format!("`inject {target}`: no such layer or snippet")) };
    }
    for prefix in ["prompt ", "load ", "run "] {
        if a.starts_with(prefix) {
            return Ok(());
        }
    }
    if a.len() >= 2
        && ((a.starts_with('"') && a.ends_with('"')) || (a.starts_with('\'') && a.ends_with('\'')))
    {
        return Ok(());
    }
    if let Some(card) = a.strip_prefix("card.") {
        if !card.is_empty() {
            return Ok(());
        }
    }
    if let Some(rest) = a.strip_prefix("agent.").or_else(|| a.strip_prefix("skill.")) {
        if let Some((_, fallback)) = split_outside_quotes_once(rest, " or ") {
            return validate_action(fallback, spec);
        }
        return Ok(());
    }
    if let Some((callee, _)) = parse_rule_call(a) {
        if spec.rules.contains_key(&callee) {
            return Ok(());
        }
        return Err(format!("call to unknown rule `{callee}`"));
    }
    Err(format!(
        "unknown action `{a}` (expected deny, ask, allow, check, exit, return, prompt, inject, load, run, card.<x>, agent.<x>, skill.<x>, a quoted prompt or a rule call)"
    ))
}

fn validate_value(token: &str, spec: &Spec) -> Result<(), String> {
    if let Some((callee, _)) = parse_rule_call(token) {
        if !spec.rules.contains_key(&callee) {
            return Err(format!("call to unknown rule `{callee}`"));
        }
    }
    Ok(())
}

fn validate_condition(expr: &str, param: Option<&str>, spec: &Spec) -> Result<(), String> {
    for or_branch in split_outside_quotes(expr, " or ") {
        for clause in split_outside_quotes(or_branch.trim(), " and ") {
            let mut c = clause.trim();
            while let Some(inner) = c.strip_prefix("not ") {
                c = inner.trim();
            }
            if c.is_empty() {
                return Err(format!("empty condition in `{expr}`"));
            }
            let mut binary = false;
            for op in [" not in ", " in ", " != ", " >= ", " <= ", " = ", " < ", " > "] {
                if let Some((l, r)) = split_outside_quotes_once(c, op) {
                    validate_value(l.trim(), spec)?;
                    validate_value(r.trim(), spec)?;
                    binary = true;
                    break;
                }
            }
            if binary || (c.starts_with("exists(") && c.ends_with(')')) {
                continue;
            }
            if BARE_CONDITIONS.contains(&c) || Some(c) == param {
                continue;
            }
            if let Some((callee, _)) = parse_rule_call(c) {
                if spec.rules.contains_key(&callee) {
                    continue;
                }
                return Err(format!("call to unknown rule `{callee}`"));
            }
            return Err(format!("unknown condition `{c}`"));
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Parsing
// ---------------------------------------------------------------------------

pub fn parse_spec(input: &str, source: &str) -> Result<Spec, String> {
    let mut spec = Spec {
        source: source.to_string(),
        ..Default::default()
    };
    let mut ctx = BlockCtx::Top;
    let mut pending: Vec<(usize, String, usize)> = Vec::new();
    // State while inside a `limit` block.
    let mut limit_ctx: Option<LimitBlock> = None;
    let mut limit_blocks = 0usize;
    // Indent of the last rule line in a layer, so `fails:` / `passes:` under it attach to it.
    let mut rule_indent: Option<usize> = None;

    for (idx, raw_line) in input.lines().enumerate() {
        let line_no = idx + 1;
        let stripped = strip_comment(raw_line);
        if stripped.trim().is_empty() {
            continue;
        }

        let indent = stripped.len() - stripped.trim_start().len();
        let line = stripped.trim();

        // Leaving a `limit <target>:` block inside a layer.
        if limit_ctx.as_ref().is_some_and(|b| indent <= b.at) {
            limit_ctx = None;
        }

        if indent == 0 {
            rule_indent = None;
            finish_block(&mut spec, &ctx, &mut pending, source)?;
            ctx = BlockCtx::Top;

            if line == "config:" {
                ctx = BlockCtx::Config;
            } else if line == "cmds:" {
                ctx = BlockCtx::Cmds;
            } else if let Some(rest) = line.strip_prefix("use ") {
                let (val, alias) = split_outside_quotes_once(rest, " as ")
                    .ok_or_else(|| format!("{source}:{line_no}: expected `use <target> as <alias>`"))?;
                spec.aliases
                    .insert(alias.trim().to_string(), unquote(val.trim()));
            } else if let Some(rest) = line.strip_prefix("load ") {
                let (syms_raw, path_raw) = split_outside_quotes_once(rest, " from ").ok_or_else(|| {
                    format!("{source}:{line_no}: expected `load <symbol> from <path>`")
                })?;
                spec.selective_loads.push(SelectiveLoad {
                    symbols: parse_list(syms_raw.trim()),
                    path: unquote(path_raw.trim()),
                    line: line_no,
                });
            } else if let Some(rest) = line.strip_prefix("layer ") {
                let header = rest
                    .strip_suffix(':')
                    .ok_or_else(|| format!("{source}:{line_no}: `layer` header must end with `:`"))?;
                let (name, globs_raw) = header
                    .split_once(char::is_whitespace)
                    .ok_or_else(|| format!("{source}:{line_no}: expected `layer <name> <globs>:`"))?;
                spec.layers.push(Layer {
                    name: name.trim().to_string(),
                    globs: parse_glob_list(globs_raw.trim()),
                    rules: Vec::new(),
                    guides: Vec::new(),
                    limits: Vec::new(),
                });
                ctx = BlockCtx::Layer(spec.layers.len() - 1);
            } else if let Some(rest) = line.strip_prefix("guide:") {
                spec.guides.push(parse_guide(rest, line_no, source)?);
            } else if let Some(rest) = line.strip_prefix("rule ") {
                let header = rest
                    .strip_suffix(':')
                    .ok_or_else(|| format!("{source}:{line_no}: `rule` header must end with `:`"))?;
                let (sig, max_depth) = match header.split_once(" max ") {
                    Some((s, m)) => {
                        let n = m.trim().parse::<usize>().map_err(|_| {
                            format!("{source}:{line_no}: invalid max depth `{m}`")
                        })?;
                        (s.trim(), n)
                    }
                    None => (header.trim(), 8),
                };
                let (name, param) = match sig.split_once('(') {
                    Some((n, p)) => {
                        let p = p.trim_end_matches(')').trim();
                        (n.trim().to_string(), (!p.is_empty()).then(|| p.to_string()))
                    }
                    None => (sig.to_string(), None),
                };
                if spec.rules.contains_key(&name) {
                    return Err(format!("{source}:{line_no}: rule `{name}` is defined twice"));
                }
                spec.rules.insert(
                    name.clone(),
                    RuleDef {
                        name: name.clone(),
                        param,
                        max_depth,
                        stmts: Vec::new(),
                        source: source.to_string(),
                    },
                );
                ctx = BlockCtx::Rule(name);
            } else if let Some(rest) = line.strip_prefix("on ") {
                if let Some((event, inline_rest)) = split_outside_quotes_once(rest, " if ") {
                    let lines = vec![(2, format!("if {inline_rest}"), line_no)];
                    let stmts = parse_block_lines(&lines, source)?;
                    spec.hooks.push(HookBlock {
                        event: event.trim().to_string(),
                        stmts,
                        scope: None,
                    });
                } else {
                    let event = rest
                        .strip_suffix(':')
                        .ok_or_else(|| format!("{source}:{line_no}: `on` block must end with `:`"))?;
                    spec.hooks.push(HookBlock {
                        event: event.trim().to_string(),
                        stmts: Vec::new(),
                        scope: None,
                    });
                    ctx = BlockCtx::Hook(spec.hooks.len() - 1);
                }
            } else {
                return Err(format!("{source}:{line_no}: unexpected top-level statement `{line}`"));
            }
        } else {
            match ctx {
                BlockCtx::Config => parse_config_entry(line, line_no, source, &mut spec.config)?,
                BlockCtx::Cmds => {
                    let (k, v) = split_divider(line)
                        .ok_or_else(|| format!("{source}:{line_no}: expected `name: \"cmd\"`"))?;
                    spec.config
                        .cmds
                        .insert(k.trim().to_string(), unquote(v.trim()));
                }
                BlockCtx::Layer(idx) => {
                    if let Some(block) = limit_ctx.as_mut() {
                        if let Some(limit) = block.line(line, indent, line_no, source)? {
                            spec.layers[idx].limits.push(limit);
                        }
                    } else if let Some(rest) = line.strip_prefix("guide:") {
                        let g = parse_guide(rest, line_no, source)?;
                        spec.layers[idx].guides.push(g);
                    } else if let Some(rest) = line.strip_prefix("limit ") {
                        let (target, unless) = parse_limit_header(rest, line_no, source)?;
                        limit_blocks += 1;
                        limit_ctx = Some(LimitBlock::new(indent, target, unless, limit_blocks));
                    } else if let Some(ex) = match rule_indent {
                        Some(at) if indent > at => parse_example(line, line_no, source)?,
                        _ => None,
                    } {
                        let rule = spec.layers[idx].rules.last_mut().expect("rule_indent is set after a rule");
                        if !matches!(rule.kind, RuleKind::Import | RuleKind::AllowImport | RuleKind::Ast | RuleKind::Regex) {
                            return Err(format!(
                                "{source}:{line_no}: `{}` rules can't take examples; only import, !import, !ast and !regex can",
                                rule.kind.keyword()
                            ));
                        }
                        rule.examples.push(ex);
                    } else {
                        if rule_indent.is_some_and(|at| indent > at) {
                            return Err(format!(
                                "{source}:{line_no}: lines under a rule must be `fails: \"...\"` or `passes: \"...\"`"
                            ));
                        }
                        let rule = parse_static_rule(line, line_no, source)?;
                        spec.layers[idx].rules.push(rule);
                        rule_indent = Some(indent);
                        continue;
                    }
                    rule_indent = rule_indent.filter(|at| indent > *at);
                }
                BlockCtx::Hook(_) | BlockCtx::Rule(_) => {
                    pending.push((indent, line.to_string(), line_no));
                }
                BlockCtx::Top => {
                    return Err(format!("{source}:{line_no}: unexpected indentation"));
                }
            }
        }
    }
    finish_block(&mut spec, &ctx, &mut pending, source)?;

    Ok(spec)
}

fn finish_block(
    spec: &mut Spec,
    ctx: &BlockCtx,
    pending: &mut Vec<(usize, String, usize)>,
    source: &str,
) -> Result<(), String> {
    match ctx {
        BlockCtx::Hook(idx) => spec.hooks[*idx].stmts = parse_block_lines(pending, source)?,
        BlockCtx::Rule(name) => {
            let stmts = parse_block_lines(pending, source)?;
            if let Some(rule) = spec.rules.get_mut(name) {
                rule.stmts = stmts;
            }
        }
        _ => {}
    }
    pending.clear();
    Ok(())
}

/// Builds the statement tree of an `on` or `rule` body from its indented lines.
fn parse_block_lines(lines: &[(usize, String, usize)], source: &str) -> Result<Vec<HookStmt>, String> {
    if lines.is_empty() {
        return Ok(Vec::new());
    }
    let mut i = 0;
    let stmts = parse_block(lines, &mut i, lines[0].0, source)?;
    if let Some((_, _, ln)) = lines.get(i) {
        return Err(format!("{source}:{ln}: indentation doesn't match any enclosing block"));
    }
    Ok(stmts)
}

fn parse_block(
    lines: &[(usize, String, usize)],
    i: &mut usize,
    indent: usize,
    source: &str,
) -> Result<Vec<HookStmt>, String> {
    let mut stmts: Vec<HookStmt> = Vec::new();
    while *i < lines.len() {
        let (ind, text, ln) = (lines[*i].0, lines[*i].1.clone(), lines[*i].2);
        if ind < indent {
            break;
        }
        if ind > indent {
            return Err(format!("{source}:{ln}: unexpected indentation"));
        }
        *i += 1;
        let child_indent = lines.get(*i).map(|l| l.0).filter(|&n| n > indent);

        if let Some(rest) = text.strip_prefix("if ") {
            let (cond, inline) = split_divider(rest)
                .ok_or_else(|| format!("{source}:{ln}: `if` requires `:`"))?;
            let branch = parse_branch(Some(cond), inline, ("if", ln), lines, i, child_indent, source)?;
            stmts.push(HookStmt::CondChain(vec![branch]));
        } else if let Some(rest) = text
            .strip_prefix("elif ")
            .or_else(|| text.strip_prefix("elseif "))
        {
            let (cond, inline) = split_divider(rest)
                .ok_or_else(|| format!("{source}:{ln}: `elif` requires `:`"))?;
            let branch = parse_branch(Some(cond), inline, ("elif", ln), lines, i, child_indent, source)?;
            let Some(HookStmt::CondChain(branches)) = stmts.last_mut() else {
                return Err(format!("{source}:{ln}: `elif` without preceding `if`"));
            };
            if branches.last().and_then(|b| b.condition.as_ref()).is_none() {
                return Err(format!("{source}:{ln}: `elif` cannot follow `else`"));
            }
            branches.push(branch);
        } else if let Some(rest) = text.strip_prefix("else").filter(|r| r.trim_start().starts_with(':')) {
            let inline = rest.trim_start()[1..].to_string();
            let branch = parse_branch(None, &inline, ("else", ln), lines, i, child_indent, source)?;
            let Some(HookStmt::CondChain(branches)) = stmts.last_mut() else {
                return Err(format!("{source}:{ln}: `else` without preceding `if`"));
            };
            if branches.last().and_then(|b| b.condition.as_ref()).is_none() {
                return Err(format!("{source}:{ln}: duplicate `else` branch"));
            }
            branches.push(branch);
        } else {
            stmts.push(HookStmt::Action {
                actions: parse_action_list(&text),
                line: ln,
            });
        }
    }
    Ok(stmts)
}

/// `at` is the branch keyword and its line, for error messages.
fn parse_branch(
    condition: Option<&str>,
    inline: &str,
    at: (&str, usize),
    lines: &[(usize, String, usize)],
    i: &mut usize,
    child_indent: Option<usize>,
    source: &str,
) -> Result<Branch, String> {
    let (kw, ln) = at;
    let condition = condition.map(|c| c.trim().to_string());
    if condition.as_deref() == Some("") {
        return Err(format!("{source}:{ln}: `{kw}` has an empty condition"));
    }
    let mut body = Vec::new();
    if !inline.trim().is_empty() {
        body.push(HookStmt::Action {
            actions: parse_action_list(inline.trim()),
            line: ln,
        });
    }
    if let Some(ci) = child_indent {
        body.extend(parse_block(lines, i, ci, source)?);
    }
    if body.is_empty() {
        return Err(format!("{source}:{ln}: `{kw}` has an empty body"));
    }
    Ok(Branch {
        condition,
        body,
        line: ln,
    })
}

fn parse_config_entry(
    line: &str,
    line_no: usize,
    source: &str,
    cfg: &mut AgentConfig,
) -> Result<(), String> {
    let (key, val_raw) = split_divider(line)
        .ok_or_else(|| format!("{source}:{line_no}: expected `key: value` in `config:`"))?;
    let val = val_raw.trim();
    match key.trim() {
        "model" => cfg.model = Some(unquote(val)),
        "max_turns" => {
            eprintln!(
                "warning: {source}:{line_no}: `max_turns` was removed in 0.3.1 (no harness export uses it) and is ignored"
            );
        }
        "allow" => cfg.allow.extend(parse_list(val)),
        "ask" => cfg.ask.extend(parse_list(val)),
        "deny" => cfg.deny.extend(parse_list(val)),
        "mcp" => cfg.mcp.extend(parse_list(val)),
        "hooks" => cfg.hooks.extend(parse_list(val)),
        "agents" => cfg.agents.extend(parse_list(val)),
        "missing_agent" => {
            let mode = unquote(val);
            match mode.as_str() {
                "self" | "warn" | "error" => cfg.missing_agent = Some(mode),
                _ => {
                    return Err(format!(
                        "{source}:{line_no}: `missing_agent` must be `self`, `warn`, or `error`"
                    ))
                }
            }
        }
        "skills" => cfg.skills.extend(parse_list(val)),
        "targets" => {
            for t in parse_list(val) {
                if t != "all" && !crate::targets::KNOWN.contains(&t.as_str()) {
                    return Err(format!(
                        "{source}:{line_no}: unknown target `{t}` (use {}, or all)",
                        crate::targets::KNOWN.join(", ")
                    ));
                }
                cfg.targets.push(t);
            }
        }
        "native_asks" => {
            let mode = unquote(val);
            match mode.as_str() {
                "on" | "off" => cfg.native_asks = Some(mode),
                _ => return Err(format!("{source}:{line_no}: `native_asks` must be `on` or `off`")),
            }
        }
        "missing_skill" => {
            let mode = unquote(val);
            match mode.as_str() {
                "self" | "warn" | "error" => cfg.missing_skill = Some(mode),
                _ => {
                    return Err(format!(
                        "{source}:{line_no}: `missing_skill` must be `self`, `warn`, or `error`"
                    ))
                }
            }
        }
        other => return Err(format!("{source}:{line_no}: unknown config key `{other}`")),
    }
    Ok(())
}

fn parse_guide(rest: &str, line_no: usize, source: &str) -> Result<String, String> {
    let text = unquote(rest.trim());
    if text.trim().is_empty() {
        return Err(format!("{source}:{line_no}: `guide:` needs some text"));
    }
    Ok(text)
}

/// `lines: 40 -> "split it"` under `limit functions:`.
/// One `limit <target> [unless ...]:` block while it is being read.
struct LimitBlock {
    at: usize,
    target: LimitTarget,
    unless: Unless,
    id: usize,
    /// `(indent of the branch line, its condition)` for the current `if` / `else` branch.
    branch: Option<(usize, Cond)>,
    /// Types named by earlier branches in this block, which `elif` / `else` leave out.
    chain: Vec<String>,
    had_branch: bool,
    had_plain: bool,
    had_else: bool,
    /// Measure lines in the current branch.
    branch_lines: usize,
}

impl LimitBlock {
    fn new(at: usize, target: LimitTarget, unless: Unless, id: usize) -> Self {
        LimitBlock { at, target, unless, id, branch: None, chain: Vec::new(), had_branch: false, had_plain: false, had_else: false, branch_lines: 0 }
    }

    /// Reads one line of the block: a branch header (returns `None`) or a measure line.
    fn line(&mut self, line: &str, indent: usize, line_no: usize, source: &str) -> Result<Option<Limit>, String> {
        let at = format!("{source}:{line_no}");
        let header = if line == "else:" {
            Some(("else", ""))
        } else if line.starts_with("else if ") {
            return Err(format!("{at}: write `elif`, as in hook conditions, not `else if`"));
        } else if let Some(r) = line.strip_prefix("elif ") {
            Some(("elif", r))
        } else {
            line.strip_prefix("if ").map(|r| ("if", r))
        };
        if let Some((kw, rest)) = header {
            if self.had_plain {
                return Err(format!("{at}: put every line of this `limit` block in a branch once it uses `{kw}`"));
            }
            if self.had_branch && self.branch_lines == 0 {
                return Err(format!("{at}: the branch above has no limits; add a line like `lines: 40` under it"));
            }
            match kw {
                "if" if self.had_branch => {
                    return Err(format!("{at}: a `limit` block has one `if`; use `elif` for the next type"))
                }
                "elif" | "else" if !self.had_branch => return Err(format!("{at}: `{kw}` needs an `if` before it")),
                "elif" | "else" if self.had_else => return Err(format!("{at}: nothing can follow `else` in a `limit` block")),
                _ => {}
            }
            let cond = if kw == "else" {
                self.had_else = true;
                Cond { types: Vec::new(), except: self.chain.clone(), is_else: true }
            } else {
                let types = parse_type_cond(rest, &at)?;
                let cond = Cond { types: types.clone(), except: self.chain.clone(), is_else: false };
                self.chain.extend(types);
                cond
            };
            self.had_branch = true;
            self.branch_lines = 0;
            self.branch = Some((indent, cond));
            return Ok(None);
        }
        let mut limit = parse_limit_line(line, self.target, line_no, source)?;
        match &self.branch {
            Some((bi, cond)) if indent > *bi => {
                limit.cond = cond.clone();
                self.branch_lines += 1;
            }
            _ if self.had_branch => {
                return Err(format!("{at}: indent this line under an `if`, `elif` or `else` branch"))
            }
            _ => self.had_plain = true,
        }
        limit.unless = self.unless.clone();
        limit.block = self.id;
        Ok(Some(limit))
    }
}

/// `type in tsx, .ts:` -> `["tsx", "ts"]`.
fn parse_type_cond(rest: &str, at: &str) -> Result<Vec<String>, String> {
    let rest = rest.trim().strip_suffix(':').ok_or_else(|| format!("{at}: a branch line ends with `:`"))?;
    let list = rest
        .trim()
        .strip_prefix("type in ")
        .ok_or_else(|| format!("{at}: a `limit` branch takes `type in <extensions>`, like `if type in tsx, jsx:`"))?;
    let types: Vec<String> = parse_list(list)
        .into_iter()
        .map(|t| t.trim().trim_start_matches('.').to_ascii_lowercase())
        .collect();
    if types.is_empty() || types.iter().any(|t| t.is_empty() || t.contains(['/', '*'])) {
        return Err(format!("{at}: `type in` takes file extensions, like `tsx, ts`"));
    }
    Ok(types)
}

fn parse_limit_line(line: &str, target: LimitTarget, line_no: usize, source: &str) -> Result<Limit, String> {
    let (line, id) = split_rule_id(line);
    let (body, replacement) = match split_outside_quotes_once(line, "->") {
        Some((b, r)) => (b.trim(), Some(unquote(r.trim()))),
        None => (line.trim(), None),
    };
    let (key, val) = body
        .split_once(':')
        .ok_or_else(|| format!("{source}:{line_no}: expected `<measure>: <max>`, like `lines: 40`"))?;
    let measure = match (key.trim(), target) {
        ("lines", _) => Measure::Lines,
        ("chars", _) => Measure::Chars,
        ("params", LimitTarget::Functions) => Measure::Params,
        (other, _) => {
            let allowed = match target {
                LimitTarget::Functions => "`lines`, `params` or `chars`",
                LimitTarget::Files => "`lines` or `chars`",
            };
            return Err(format!(
                "{source}:{line_no}: `limit {}` can't measure `{other}`; use {allowed}",
                target.keyword()
            ));
        }
    };
    let max = val
        .trim()
        .parse::<usize>()
        .map_err(|_| format!("{source}:{line_no}: `{}` needs a whole number, like `{}: 40`", key.trim(), key.trim()))?;
    Ok(Limit {
        target,
        measure,
        max,
        replacement,
        id,
        unless: Unless::default(),
        cond: Cond::default(),
        block: 0,
        line: line_no,
        source: source.to_string(),
    })
}

/// `functions:`, `files:`, or either with `unless name in ... or path in ...:`.
fn parse_limit_header(rest: &str, line_no: usize, source: &str) -> Result<(LimitTarget, Unless), String> {
    let bad = || format!("{source}:{line_no}: expected `limit functions:` or `limit files:`, optionally with `unless ...`");
    let rest = rest.trim().strip_suffix(':').ok_or_else(bad)?.trim();
    let (head, clause) = match rest.split_once(" unless ") {
        Some((h, c)) => (h.trim(), Some(c.trim())),
        None => (rest, None),
    };
    let target = match head {
        "functions" => LimitTarget::Functions,
        "files" => LimitTarget::Files,
        _ => return Err(bad()),
    };
    let mut unless = Unless::default();
    if let Some(clause) = clause {
        for part in clause.split(" or ") {
            let part = part.trim();
            let (what, list) = part
                .split_once(" in ")
                .map(|(w, l)| (w.trim(), parse_list(l)))
                .ok_or_else(|| format!("{source}:{line_no}: expected `name in ...` or `path in ...` after `unless`, got `{part}`"))?;
            if list.is_empty() || list.iter().any(|x| x.is_empty()) {
                return Err(format!("{source}:{line_no}: `unless {what} in` needs at least one pattern"));
            }
            for pat in &list {
                globset::Glob::new(pat.trim_start_matches("./"))
                    .map_err(|e| format!("{source}:{line_no}: invalid pattern `{pat}`: {e}"))?;
            }
            match (what, target) {
                ("name", LimitTarget::Functions) => unless.names.extend(list),
                ("name", LimitTarget::Files) => {
                    return Err(format!("{source}:{line_no}: `limit files` can't use `unless name`; use `unless path in ...`"))
                }
                ("path", _) => unless.paths.extend(list),
                (other, _) => {
                    return Err(format!("{source}:{line_no}: `unless` takes `name in` or `path in`, not `{other} in`"))
                }
            }
        }
        if unless.is_empty() {
            return Err(bad());
        }
    }
    Ok((target, unless))
}

/// Splits a trailing `as <id>` (outside quotes) off a rule or limit line.
/// An id is a letter, then letters, digits, `-` or `_`.
pub fn split_rule_id(s: &str) -> (&str, Option<String>) {
    let mut quote: Option<char> = None;
    let mut last = None;
    for (pos, c) in s.char_indices() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => {}
            None if c == '"' || c == '\'' => quote = Some(c),
            None if c == ' ' && s[pos..].starts_with(" as ") => last = Some(pos),
            None => {}
        }
    }
    let Some(pos) = last else { return (s, None) };
    let id = s[pos + 4..].trim();
    let valid = id.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
        && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if valid {
        (s[..pos].trim_end(), Some(id.to_string()))
    } else {
        (s, None)
    }
}

pub fn parse_static_rule(line: &str, line_no: usize, source: &str) -> Result<StaticRule, String> {
    let (kind, rest) = if let Some(r) = line.strip_prefix("!import ") {
        (RuleKind::Import, r)
    } else if let Some(r) = line.strip_prefix("import ") {
        (RuleKind::AllowImport, r)
    } else if let Some(r) = line.strip_prefix("!ast ") {
        (RuleKind::Ast, r)
    } else if let Some(r) = line.strip_prefix("!regex ") {
        (RuleKind::Regex, r)
    } else if let Some(r) = line.strip_prefix("lock ") {
        (RuleKind::Lock, r)
    } else if let Some(r) = line.strip_prefix("test ") {
        (RuleKind::Test, r)
    } else if let Some(r) = line.strip_prefix("uses ") {
        (RuleKind::Uses, r)
    } else {
        return Err(format!(
            "{source}:{line_no}: expected `import`, `!import`, `!ast`, `!regex`, `lock`, `test`, or `uses`"
        ));
    };

    let bare_regex = kind == RuleKind::Regex && !starts_with_quote(rest);
    let (lhs, rhs, id) = if bare_regex {
        split_bare_regex(rest)
    } else {
        let (rest, id) = split_rule_id(rest);
        match split_outside_quotes_once(rest, "->") {
            Some((l, r)) => (l.trim(), Some(unquote(r.trim())), id),
            None => (rest.trim(), None, id),
        }
    };

    // A regex is one pattern unless written as a quoted list, so commas inside
    // `{3,8}` or `[a,b]` never split it.
    let patterns = if kind == RuleKind::Regex && !(lhs.starts_with('"') || lhs.starts_with('\'')) {
        vec![lhs.to_string()]
    } else {
        parse_list(lhs)
    };
    if patterns.is_empty() {
        return Err(format!("{source}:{line_no}: `{}` needs at least one pattern", kind.keyword()));
    }

    Ok(StaticRule {
        kind,
        patterns,
        replacement: rhs,
        id,
        line: line_no,
        source: source.to_string(),
        examples: Vec::new(),
    })
}

fn starts_with_quote(s: &str) -> bool {
    let t = s.trim_start();
    t.starts_with('"') || t.starts_with('\'')
}

/// An unquoted `!regex` pattern may hold quote marks, like `["']`, so quotes
/// count only after its ` -> `. The pattern ends at the first ` ->`; with no
/// `->`, a last ` as <id>` is still split off.
fn split_bare_regex(rest: &str) -> (&str, Option<String>, Option<String>) {
    if let Some(pos) = rest.find(" ->") {
        let (tail, id) = split_rule_id(&rest[pos + 3..]);
        return (rest[..pos].trim(), Some(unquote(tail.trim())), id);
    }
    if let Some(pos) = rest.rfind(" as ") {
        let (_, id) = split_rule_id(&rest[pos..]);
        if id.is_some() {
            return (rest[..pos].trim(), None, id);
        }
    }
    (rest.trim(), None, None)
}

/// Turns `\\n`, `\\t`, `\\"`, `\\'` and `\\\\` in example code into the characters they stand for.
fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some(q @ ('"' | '\'' | '\\')) => out.push(q),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

/// `fails: "code"`, `passes: "code"`, or with a file type: `fails tsx: "code"`.
/// `\n` in the quoted code starts a new line.
fn parse_example(line: &str, line_no: usize, source: &str) -> Result<Option<Example>, String> {
    let (fails, rest) = if let Some(r) = line.strip_prefix("fails") {
        (true, r)
    } else if let Some(r) = line.strip_prefix("passes") {
        (false, r)
    } else {
        return Ok(None);
    };
    let Some((head, code)) = split_outside_quotes_once(rest, ":") else {
        return Ok(None);
    };
    let head = head.trim();
    if !head.is_empty() && !head.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Ok(None);
    }
    let code = code.trim();
    if !(code.starts_with('"') || code.starts_with('\'')) {
        return Err(format!("{source}:{line_no}: put the example code in quotes, like `fails: \"<button>\"`"));
    }
    Ok(Some(Example {
        fails,
        ext: (!head.is_empty()).then(|| head.to_ascii_lowercase()),
        code: unescape(&unquote(code)),
        line: line_no,
    }))
}

/// Parses either a single action (`agent.reviewer("a", path)`) or a bracketed action list (`[run a, run b]`).
fn parse_action_list(s: &str) -> Vec<String> {
    let trimmed = s.trim();
    if trimmed.starts_with('[') && trimmed.ends_with(']') && trimmed.len() >= 2 {
        split_raw_items(trimmed)
    } else {
        vec![trimmed.to_string()]
    }
}

pub fn parse_glob_list(s: &str) -> Vec<GlobPat> {
    split_raw_items(s)
        .into_iter()
        .map(|raw| {
            let trimmed = raw.trim();
            if let Some(rest) = trimmed.strip_prefix("not ") {
                return GlobPat {
                    pattern: unquote(rest.trim()),
                    exclude: true,
                };
            }
            GlobPat {
                pattern: unquote(trimmed),
                exclude: false,
            }
        })
        .collect()
}

/// `name(arg)` where `name` is a plain identifier.
pub fn parse_rule_call(token: &str) -> Option<(String, String)> {
    let token = token.trim();
    let open = token.find('(')?;
    let inner = token.strip_suffix(')')?;
    let name = token[..open].trim();
    if name.is_empty()
        || name == "exists"
        || !name.chars().all(|c| c.is_alphanumeric() || c == '_')
    {
        return None;
    }
    Some((name.to_string(), inner[open + 1..].trim().to_string()))
}

// ---------------------------------------------------------------------------
// Quote-aware scanning
// ---------------------------------------------------------------------------

/// Marks each char as inside or outside quotes. `"` always opens a quote. `'`
/// only opens one at the start of a token *and* when a closing `'` ends a token
/// later on, so apostrophes (`Don't`) and stray quotes in regexes (`\('`) stay text.
fn scan(s: &str) -> Vec<(usize, char, bool)> {
    let chars: Vec<(usize, char)> = s.char_indices().collect();
    let mut out = Vec::with_capacity(chars.len());
    let mut quote: Option<char> = None;
    for k in 0..chars.len() {
        let (i, ch) = chars[k];
        match quote {
            Some(q) => {
                out.push((i, ch, false));
                if ch == q {
                    quote = None;
                }
            }
            None => {
                if opens_quote(&chars, k) {
                    quote = Some(ch);
                    out.push((i, ch, false));
                } else {
                    out.push((i, ch, true));
                }
            }
        }
    }
    out
}

fn opens_quote(chars: &[(usize, char)], k: usize) -> bool {
    let ch = chars[k].1;
    if ch == '"' {
        return true;
    }
    if ch != '\'' {
        return false;
    }
    let prev = if k == 0 { None } else { Some(chars[k - 1].1) };
    let at_token_start = prev.is_none_or(|p| {
        p.is_whitespace() || matches!(p, ',' | '(' | '[' | '{' | '=' | ':')
    });
    if !at_token_start {
        return false;
    }
    chars[k + 1..].iter().enumerate().any(|(off, &(_, c))| {
        c == '\''
            && chars
                .get(k + 2 + off)
                .is_none_or(|&(_, n)| n.is_whitespace() || matches!(n, ',' | ')' | ']' | '}' | ':'))
    })
}

/// Byte offsets where `sep` starts outside quotes and outside `()[]{}`.
fn find_outside(s: &str, sep: &str) -> Vec<usize> {
    let (hits, balanced) = find_outside_with(s, sep, true);
    if balanced {
        return hits;
    }
    // An unclosed bracket, like the call pattern `fetch(`, is text, not a group.
    find_outside_with(s, sep, false).0
}

/// Positions of `sep` outside quotes (and, with `nest`, outside brackets).
/// Also says whether the brackets were balanced.
fn find_outside_with(s: &str, sep: &str, nest: bool) -> (Vec<usize>, bool) {
    let mut hits = Vec::new();
    let mut depth = 0usize;
    let mut skip_until = 0usize;
    let mut prev = ' ';
    for (i, ch, outside) in scan(s) {
        let escaped = prev == '\\';
        prev = if escaped { ' ' } else { ch }; // a backslash-escaped bracket is literal regex text
        if !outside || escaped {
            continue;
        }
        if nest {
            match ch {
                '(' | '[' | '{' => depth += 1,
                ')' | ']' | '}' => depth = depth.saturating_sub(1),
                _ => {}
            }
        }
        if i >= skip_until && depth == 0 && s[i..].starts_with(sep) {
            hits.push(i);
            skip_until = i + sep.len();
        }
    }
    (hits, depth == 0)
}

pub fn split_divider(s: &str) -> Option<(&str, &str)> {
    find_outside(s, ":").first().map(|&i| (&s[..i], &s[i + 1..]))
}

pub fn split_outside_quotes_once<'a>(s: &'a str, sep: &str) -> Option<(&'a str, &'a str)> {
    find_outside(s, sep)
        .first()
        .map(|&i| (&s[..i], &s[i + sep.len()..]))
}

pub fn split_outside_quotes<'a>(s: &'a str, sep: &str) -> Vec<&'a str> {
    let mut parts = Vec::new();
    let mut last = 0;
    for i in find_outside(s, sep) {
        parts.push(&s[last..i]);
        last = i + sep.len();
    }
    parts.push(&s[last..]);
    parts
}

pub fn split_raw_items(s: &str) -> Vec<String> {
    let trimmed = s.trim();
    let inner = if trimmed.starts_with('[') && trimmed.ends_with(']') && trimmed.len() >= 2 {
        &trimmed[1..trimmed.len() - 1]
    } else {
        trimmed
    };

    let mut out = Vec::new();
    let mut last = 0;
    for i in find_outside(inner, ",") {
        let item = inner[last..i].trim();
        if !item.is_empty() {
            out.push(item.to_string());
        }
        last = i + 1;
    }
    let tail = inner[last..].trim();
    if !tail.is_empty() {
        out.push(tail.to_string());
    }
    out
}

pub fn parse_list(s: &str) -> Vec<String> {
    split_raw_items(s).into_iter().map(|x| unquote(&x)).collect()
}

pub fn unquote(s: &str) -> String {
    let trimmed = s.trim();
    if trimmed.len() >= 2
        && ((trimmed.starts_with('"') && trimmed.ends_with('"'))
            || (trimmed.starts_with('\'') && trimmed.ends_with('\'')))
    {
        return trimmed[1..trimmed.len() - 1].to_string();
    }
    trimmed.to_string()
}

/// Strips a `#` comment. `#` only starts a comment when it stands alone
/// (whitespace or line start before it, whitespace or line end after it), so
/// `#[0-9a-f]` in a regex stays.
fn strip_comment(line: &str) -> &str {
    // In an unquoted `!regex` pattern quote marks are regex text, so only the
    // part after ` ->` is read with quotes in mind.
    if let Some(r) = line.trim_start().strip_prefix("!regex ") {
        if !starts_with_quote(r) {
            let base = line.len() - r.len();
            if let Some(p) = r.find(" ->") {
                let cut = base + p + 3;
                return &line[..cut + strip_comment_plain(&line[cut..]).len()];
            }
            if let Some(p) = r.find(" # ") {
                return &line[..base + p];
            }
            return r.strip_suffix(" #").map_or(line, |s| &line[..base + s.len()]);
        }
    }
    strip_comment_plain(line)
}

fn strip_comment_plain(line: &str) -> &str {
    for (i, ch, outside) in scan(line) {
        if outside && ch == '#' {
            let prev_space = i == 0 || line[..i].ends_with(char::is_whitespace);
            let next_space = line[i + 1..].starts_with(char::is_whitespace) || i + 1 == line.len();
            if prev_space && next_space {
                return &line[..i];
            }
        }
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(src: &str) -> Spec {
        parse_spec(src, "repo.aspc").unwrap()
    }

    #[test]
    fn guide_and_limit_errors() {
        let err = |src: &str| {
            parse_spec(src, "repo.aspc").and_then(|s| validate_spec(&s).map(|_| s)).unwrap_err()
        };
        assert!(err("guide:\n").contains("needs some text"));
        assert!(err("layer a a/**:\n  limit classes:\n    lines: 3\n").contains("limit functions:"));
        assert!(err("layer a a/**:\n  limit files:\n    params: 3\n").contains("use `lines`"));
        assert!(err("layer a a/**:\n  limit functions:\n    lines: many\n").contains("whole number"));
        assert!(err("layer a a/**:\n  limit functions:\n    lines: 3\n  limit functions:\n    lines: 4\n").contains("keep one line"));
        assert!(err("layer a a/**:\n  limit files unless name in main:\n    lines: 3\n").contains("use `unless path in"));
        assert!(err("layer a a/**:\n  limit functions unless size in 3:\n    lines: 3\n").contains("not `size in`"));
        assert!(err("layer a a/**:\n  limit functions unless main:\n    lines: 3\n").contains("`name in ...` or `path in ...`"));
        assert!(err("layer a a/**:\n  limit functions unless path in a/[:\n    lines: 3\n").contains("invalid pattern"));
        assert!(err("layer a a/**:\n  limit files:\n    params: 3\n").contains("`lines` or `chars`"));
        assert!(err("layer a a/**:\n  limit files:\n    else:\n      lines: 3\n").contains("needs an `if`"));
        assert!(err("layer a a/**:\n  limit files:\n    if type in ts:\n      lines: 3\n    if type in js:\n      lines: 3\n").contains("use `elif`"));
        assert!(err("layer a a/**:\n  limit files:\n    if type in ts:\n    else:\n      lines: 3\n").contains("has no limits"));
        assert!(err("layer a a/**:\n  limit files:\n    lines: 3\n    if type in ts:\n      lines: 2\n").contains("in a branch"));
        assert!(err("layer a a/**:\n  limit files:\n    if type in ts:\n      lines: 3\n    lines: 2\n").contains("indent this line"));
        assert!(err("layer a a/**:\n  limit files:\n    if path in x:\n      lines: 3\n").contains("`type in"));
        assert!(err("layer a a/**:\n  limit files:\n    if type in ts:\n      lines: 3\n  limit files:\n    lines: 9\n").contains("for these file types"));
        assert!(err("layer a a/**:\n  limit files:\n    if type in ts:\n      lines: 3\n    else if type in js:\n      lines: 3\n").contains("write `elif`"));
        // Same measure in separate branches is fine.
        let s = parse_spec("layer a a/**:\n  limit files:\n    if type in ts:\n      lines: 3\n    else:\n      lines: 9\n", "repo.aspc").unwrap();
        validate_spec(&s).unwrap();
        // A rule after the limit block belongs to the layer again.
        let s = parse_spec("layer a a/**:\n  limit files:\n    lines: 3\n  uses none\n", "repo.aspc").unwrap();
        assert_eq!(s.layers[0].rules.len(), 1);
        assert_eq!(s.layers[0].limits.len(), 1);
    }

    #[test]
    fn skills_config_and_action() {
        let s = parse_spec("config:\n  skills: pdf, release-notes\n  missing_skill: warn\non write:\n  skill.pdf(path) or prompt \"x\"\n", "repo.aspc").unwrap();
        assert_eq!(s.config.skills, vec!["pdf", "release-notes"]);
        assert_eq!(s.config.missing_skill.as_deref(), Some("warn"));
        validate_spec(&s).unwrap();
        assert!(parse_spec("config:\n  missing_skill: maybe\n", "repo.aspc").is_err());
        let s = parse_spec("config:\n  native_asks: off\n", "repo.aspc").unwrap();
        assert_eq!(s.config.native_asks.as_deref(), Some("off"));
        assert!(parse_spec("config:\n  native_asks: both\n", "repo.aspc").is_err());
    }

    #[test]
    fn regex_with_commas_is_one_pattern() {
        let r = parse_static_rule("!regex  #[0-9a-f]{3,8}  -> tokens.css", 1, "x").unwrap();
        assert_eq!(r.patterns, vec!["#[0-9a-f]{3,8}"]);
        assert_eq!(r.replacement.as_deref(), Some("tokens.css"));
        let r = parse_static_rule(r#"!regex "a{1,2}", "b" -> c"#, 1, "x").unwrap();
        assert_eq!(r.patterns, vec!["a{1,2}", "b"]);
    }

    #[test]
    fn import_and_blocklist_kinds() {
        let r = parse_static_rule("import react, ./ -> primitives", 1, "x").unwrap();
        assert_eq!(r.kind, RuleKind::AllowImport);
        assert_eq!(r.patterns, vec!["react", "./"]);
        let r = parse_static_rule("!import motion", 1, "x").unwrap();
        assert_eq!(r.kind, RuleKind::Import);
        let err = parse_static_rule("!imports x", 3, "x").unwrap_err();
        assert!(err.contains("`import`, `!import`, `!ast`, `!regex`, `lock`, `test`, or `uses`"));
    }

    #[test]
    fn apostrophes_are_text() {
        let r = parse_static_rule(r"!regex console\.log\(' -> logger", 1, "x").unwrap();
        assert_eq!(r.patterns, vec![r"console\.log\('"]);
        assert_eq!(r.replacement.as_deref(), Some("logger"));
        assert_eq!(split_divider("if a: prompt Don't: x").unwrap().0, "if a");
        assert_eq!(parse_list("'a b', c"), vec!["a b", "c"]);
    }

    #[test]
    fn nested_if_builds_a_tree() {
        let s = parse("on pre_tool:\n  if path in src/**:\n    if tool = Edit:\n      deny\n    prompt hi\n  else:\n    ask\n");
        let HookStmt::CondChain(branches) = &s.hooks[0].stmts[0] else { panic!() };
        assert_eq!(branches.len(), 2);
        assert_eq!(branches[0].body.len(), 2);
        assert!(matches!(&branches[0].body[0], HookStmt::CondChain(inner) if inner[0].body.len() == 1));
    }

    #[test]
    fn bad_indentation_errors() {
        assert!(parse_spec("on write:\n  run a\n    run b\n", "x").is_err());
        assert!(parse_spec("on write:\n    run a\n  run b\n", "x").is_err());
        assert!(parse_spec("on write:\n  if path:\n", "x").is_err());
    }

    #[test]
    fn unknown_actions_and_conditions_fail_validation() {
        let s = parse("on pre_tool:\n  if path in secrets/**: denny\n");
        assert!(validate_spec(&s).unwrap_err().contains("unknown action `denny`"));
        let s = parse("on pre_tool:\n  if instaled: deny\n");
        assert!(validate_spec(&s).unwrap_err().contains("unknown condition"));
        let s = parse("on pre_tool:\n  if nope(path) = x: deny\n");
        assert!(validate_spec(&s).unwrap_err().contains("unknown rule `nope`"));
        let s = parse("rule r(p):\n  if p in a/**: return x\non write:\n  if r(path) = x: deny\n");
        validate_spec(&s).unwrap();
    }

    #[test]
    fn bad_regex_fails_at_load() {
        let s = parse("layer l src/**:\n  !regex (unclosed\n");
        assert!(validate_spec(&s).unwrap_err().contains("repo.aspc:2"));
    }

    #[test]
    fn comments_and_hash_regex() {
        let s = parse("# top comment\nlayer l src/**: # trailing\n  !regex #[0-9a-f]{3,8}\n");
        assert_eq!(s.layers[0].rules[0].patterns, vec!["#[0-9a-f]{3,8}"]);
    }

    #[test]
    fn duplicate_rule_rejected() {
        assert!(parse_spec("rule a:\n  return x\nrule a:\n  return y\n", "x").is_err());
    }

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("aspc-parse-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn nested_specs_add_but_cannot_redefine() {
        let d = tmp("nested");
        fs::write(d.join("repo.aspc"), "rule guard(p):\n  return x\nlayer app src/**:\n  !regex TODO\n").unwrap();
        fs::create_dir_all(d.join("pkg")).unwrap();
        fs::write(d.join("pkg/repo.aspc"), "layer pkg lib/**:\n  test t/pkg.test.ts\non write:\n  prompt pkg\n").unwrap();
        let s = load_repo_spec(&d.join("repo.aspc"), &d).unwrap();
        let pkg = s.layers.iter().find(|l| l.name == "pkg").unwrap();
        assert_eq!(pkg.globs[0].pattern, "pkg/lib/**");
        assert_eq!(pkg.rules[0].patterns, vec!["pkg/t/pkg.test.ts"]);
        assert_eq!(s.hooks[0].scope.as_deref(), Some("pkg"));

        fs::write(d.join("pkg/repo.aspc"), "rule guard(p):\n  return y\n").unwrap();
        assert!(load_repo_spec(&d.join("repo.aspc"), &d).unwrap_err().contains("may not redefine"));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn spec_files_must_stay_inside_the_root() {
        let d = tmp("outside");
        let inner = d.join("repo");
        fs::create_dir_all(&inner).unwrap();
        fs::write(d.join("secret.txt"), "s").unwrap();
        fs::write(inner.join("repo.aspc"), "use ../secret.txt as s\n").unwrap();
        assert!(load_repo_spec(&inner.join("repo.aspc"), &inner).unwrap_err().contains("outside"));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn inline_on_if() {
        let s = parse("on write if path in gen/**: exit\n");
        assert_eq!(s.hooks.len(), 1);
        validate_spec(&s).unwrap();
    }

    #[test]
    fn bare_regex_may_hold_quote_marks() {
        let spec = parse("layer s **/*.ts:\n  !regex key\\s*=\\s*[\"'] -> \"read it from the environment\" as hardcoded-key # note\n  !regex [\"']{3} as triple\n  !regex a\"b # c\n  !regex \"x\", \"y\" -> \"z\"\n");
        let r = &spec.layers[0].rules;
        assert_eq!(r[0].patterns, vec!["key\\s*=\\s*[\"']".to_string()]);
        assert_eq!(r[0].replacement.as_deref(), Some("read it from the environment"));
        assert_eq!(r[0].id.as_deref(), Some("hardcoded-key"));
        assert_eq!(r[1].patterns, vec!["[\"']{3}".to_string()]);
        assert_eq!(r[1].id.as_deref(), Some("triple"));
        assert_eq!(r[2].patterns, vec!["a\"b".to_string()]);
        assert_eq!(r[2].replacement, None);
        assert_eq!(r[3].patterns, vec!["x".to_string(), "y".to_string()]);
    }

    #[test]
    fn uses_names_layers_without_loops() {
        let ok = parse("use src/ui/** as ui\nlayer ui ui:\n  uses none\nlayer features src/features/**:\n  uses ui -> ask first\n");
        validate_spec(&ok).unwrap();
        assert_eq!(ok.layers[1].rules[0].kind, RuleKind::Uses);
        assert_eq!(ok.layers[1].rules[0].patterns, vec!["ui"]);
        let err = |src: &str| validate_spec(&parse(src)).unwrap_err();
        assert!(err("layer a a/**:\n  uses b\n").contains("no layer named `b`"));
        assert!(err("layer a a/**:\n  uses b\nlayer b b/**:\n  uses c\nlayer c c/**:\n  uses a\n")
            .contains("loop: a -> b -> c -> a"));
        assert!(err("layer a a/**:\n  uses none, a\n").contains("uses none"));
        assert!(err("layer a a/**:\n  uses a\n  uses a\n").contains("one line"));
        validate_spec(&parse("layer a a/**:\n  uses a\n")).unwrap();
        assert!(parse_spec("layer a a/**:\n  usez b\n", "repo.aspc").unwrap_err().contains("or `uses`"));
    }
}
