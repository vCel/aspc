use std::collections::BTreeMap;

#[derive(Debug, Default, Clone)]
pub struct AgentConfig {
    pub model: Option<String>,
    pub allow: Vec<String>,
    pub ask: Vec<String>,
    pub deny: Vec<String>,
    /// MCP servers from `.mcp.json` to enable (exported as `enabledMcpjsonServers`).
    pub mcp: Vec<String>,
    /// Restricts which `on <event>` blocks `init` wires into the harness.
    pub hooks: Vec<String>,
    /// Known sub-agents; `init` writes a stub for any that has no definition yet.
    pub agents: Vec<String>,
    pub missing_agent: Option<String>, // "self" (default) | "warn" | "error"
    /// Known skills; `init` writes a `SKILL.md` stub for any that has no definition yet.
    pub skills: Vec<String>,
    pub missing_skill: Option<String>, // "self" (default) | "warn" | "error"
    /// Named commands, usable as `run <name>` in hooks.
    pub cmds: BTreeMap<String, String>,
    /// Coding tools `init` sets up hooks for (`claude` when empty).
    pub targets: Vec<String>,
    /// `on` (default): Codex and OpenCode ask for `config: ask:` rules with
    /// their own prompt. `off`: aspc asks itself (with `aspc approve`).
    pub native_asks: Option<String>,
}

impl AgentConfig {
    pub fn is_empty(&self) -> bool {
        self.model.is_none()
            && self.allow.is_empty()
            && self.ask.is_empty()
            && self.deny.is_empty()
            && self.mcp.is_empty()
            && self.hooks.is_empty()
            && self.agents.is_empty()
            && self.missing_agent.is_none()
            && self.skills.is_empty()
            && self.missing_skill.is_none()
            && self.cmds.is_empty()
            && self.targets.is_empty()
            && self.native_asks.is_none()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GlobPat {
    pub pattern: String,
    pub exclude: bool,
}

#[derive(Debug, Clone)]
pub struct Layer {
    pub name: String,
    pub globs: Vec<GlobPat>,
    pub rules: Vec<StaticRule>,
    /// `guide: "..."` — advice for the agent; copied to AGENTS.md, never checked.
    pub guides: Vec<String>,
    /// `limit functions:` / `limit files:` measures.
    pub limits: Vec<Limit>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LimitTarget {
    Functions,
    Files,
}

impl LimitTarget {
    pub fn keyword(self) -> &'static str {
        match self {
            LimitTarget::Functions => "functions",
            LimitTarget::Files => "files",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Measure {
    Lines,
    Params,
    Chars,
}

impl Measure {
    pub fn keyword(self) -> &'static str {
        match self {
            Measure::Lines => "lines",
            Measure::Params => "params",
            Measure::Chars => "chars",
        }
    }
}

/// One `<measure>: <max> [-> fix]` line under `limit <target>:`.
#[derive(Debug, Clone)]
pub struct Limit {
    pub target: LimitTarget,
    pub measure: Measure,
    pub max: usize,
    pub replacement: Option<String>,
    /// `as <id>`, as on rules.
    pub id: Option<String>,
    /// Exceptions from `limit <target> unless ...:`, shared by every line of that block.
    pub unless: Unless,
    /// The `if type in ...` / `elif` / `else` branch this line sits in, if any.
    pub cond: Cond,
    /// Which `limit` block in the layer this line came from, so the block can be written back whole.
    pub block: usize,
    pub line: usize,
    pub source: String,
}

/// `unless name in a, b or path in x/**`: functions named like `names`, or
/// files matching `paths`, are skipped by the limit.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Unless {
    pub names: Vec<String>,
    pub paths: Vec<String>,
}

impl Unless {
    pub fn is_empty(&self) -> bool {
        self.names.is_empty() && self.paths.is_empty()
    }
}

/// A branch inside a `limit` block. `types` are file extensions without the dot.
/// `except` holds the types of earlier branches in the same chain, so `else`
/// (no `types`) means every other type.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Cond {
    pub types: Vec<String>,
    pub except: Vec<String>,
    pub is_else: bool,
}

impl Cond {
    pub fn is_plain(&self) -> bool {
        self.types.is_empty() && !self.is_else
    }

    /// Whether a file with extension `ext` (lowercase, no dot) falls in this branch.
    pub fn applies(&self, ext: &str) -> bool {
        (self.types.is_empty() || self.types.iter().any(|t| t == ext)) && !self.except.iter().any(|t| t == ext)
    }

    /// Whether some file type falls in both branches.
    pub fn overlaps(&self, other: &Cond) -> bool {
        let excluded = |t: &String| self.except.contains(t) || other.except.contains(t);
        match (self.types.is_empty(), other.types.is_empty()) {
            (true, true) => true,
            (false, true) => self.types.iter().any(|t| !excluded(t)),
            (true, false) => other.types.iter().any(|t| !excluded(t)),
            (false, false) => self.types.iter().any(|t| other.types.contains(t) && !excluded(t)),
        }
    }

    /// ` for tsx, ts`, ` for other types`, or nothing.
    pub fn label(&self) -> String {
        if !self.types.is_empty() {
            format!(" for {}", self.types.join(", "))
        } else if self.is_else {
            " for other types".to_string()
        } else {
            String::new()
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RuleKind {
    /// `!import` — blocklist: a matching import is a violation.
    Import,
    /// `import` — allowlist: any import matching none of the patterns is a violation.
    AllowImport,
    Ast,
    Regex,
    Lock,
    Test,
    /// `uses` — which other layers this layer's files may import from.
    Uses,
}

impl RuleKind {
    pub fn keyword(&self) -> &'static str {
        match self {
            RuleKind::Import => "!import",
            RuleKind::AllowImport => "import",
            RuleKind::Ast => "!ast",
            RuleKind::Regex => "!regex",
            RuleKind::Lock => "lock",
            RuleKind::Test => "test",
            RuleKind::Uses => "uses",
        }
    }
}

#[derive(Debug, Clone)]
pub struct StaticRule {
    pub kind: RuleKind,
    pub patterns: Vec<String>,
    pub replacement: Option<String>,
    /// `as <id>`: lets a human allow one break with `aspc-allow <id>: reason`.
    pub id: Option<String>,
    pub line: usize,
    /// Root-relative path of the spec file that declared this rule.
    pub source: String,
    /// `fails:` / `passes:` lines under the rule, run when the spec loads.
    pub examples: Vec<Example>,
}

/// A self-test: a small piece of code that must (`fails`) or must not (`passes`) break its rule.
#[derive(Debug, Clone)]
pub struct Example {
    pub fails: bool,
    /// File type to read the code as, like `tsx`; `None` takes it from the layer's globs.
    pub ext: Option<String>,
    pub code: String,
    pub line: usize,
}

#[derive(Debug, Clone)]
pub struct Branch {
    pub condition: Option<String>, // `Some` for `if`/`elif`, `None` for `else`
    pub body: Vec<HookStmt>,
    pub line: usize,
}

#[derive(Debug, Clone)]
pub enum HookStmt {
    Action { actions: Vec<String>, line: usize },
    CondChain(Vec<Branch>),
}

#[derive(Debug, Clone)]
pub struct HookBlock {
    pub event: String,
    pub stmts: Vec<HookStmt>,
    /// Root-relative folder of a nested spec; its hooks only see paths inside it,
    /// and see them relative to that folder.
    pub scope: Option<String>,
}

#[derive(Debug, Clone)]
pub struct RuleDef {
    pub name: String,
    pub param: Option<String>,
    pub max_depth: usize,
    pub stmts: Vec<HookStmt>,
    pub source: String,
}

#[derive(Debug, Clone)]
pub struct SelectiveLoad {
    pub symbols: Vec<String>,
    pub path: String,
    pub line: usize,
}

#[derive(Debug, Default, Clone)]
pub struct Spec {
    pub config: AgentConfig,
    pub aliases: BTreeMap<String, String>,
    pub snippets: BTreeMap<String, String>,
    pub selective_loads: Vec<SelectiveLoad>,
    pub lazy_specs: BTreeMap<String, Spec>,
    pub layers: Vec<Layer>,
    pub rules: BTreeMap<String, RuleDef>,
    pub hooks: Vec<HookBlock>,
    /// Top-level `guide: "..."` lines.
    pub guides: Vec<String>,
    /// Root-relative path of the entry spec file.
    pub source: String,
}
