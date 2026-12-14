use crate::ast::{HookStmt, Spec};
use crate::harness::{self, Client};
use crate::checker::{compile_frozen, path_glob, run_check, run_check_paths, LayerMatcher};
use crate::parser::{parse_glob_list, parse_rule_call, split_outside_quotes, split_outside_quotes_once, split_raw_items, unquote};
use crate::paths::{self, RootPaths};
use globset::GlobBuilder;
use regex::Regex;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Tools whose permission rules are written as `Edit(...)` in Claude Code.
const EDIT_TOOLS: &[&str] = &["Edit", "Write", "MultiEdit", "NotebookEdit"];
/// Tools covered by `Read(...)` rules.
const READ_TOOLS: &[&str] = &["Read", "Grep", "Glob"];
/// Agent nesting depth at which `agent.*` actions stop spawning sub-agents.
const MAX_AGENT_DEPTH: usize = 3;

// ---------------------------------------------------------------------------
// Event input
// ---------------------------------------------------------------------------

#[derive(Debug, Default, Clone)]
pub struct HookEvent {
    /// aspc event name: `pre_tool`, `write`, `read`, `turn_end`, ...
    pub event: String,
    pub tool: Option<String>,
    pub cmd: Option<String>,
    /// Root-relative POSIX path when inside the root; cleaned absolute path otherwise.
    pub path: Option<String>,
    /// Content being written, when the harness sends it.
    pub file: Option<String>,
    /// Text an Edit or MultiEdit replaces (`old_string`), when sent.
    pub replaced: Option<String>,
    /// Override from a flat payload; computed from PATH when absent.
    pub installed: Option<bool>,
    /// Override from a flat payload; computed by checking `path` when absent.
    pub check_fail: Option<bool>,
    /// Sub-agent nesting depth, from `ASPC_AGENT_DEPTH` (never from the payload,
    /// which an agent could shape).
    pub depth: usize,
    /// The tool's own event name (`PreToolUse`, `Stop`, `TaskComplete`, ...),
    /// when the payload came from a coding tool.
    pub client_event: Option<String>,
    /// Claude Code's `stop_hook_active` (Antigravity's `continuationActive`):
    /// the agent is already continuing because of a stop hook.
    pub stop_hook_active: bool,
    /// Which tool sent the payload.
    pub client: Client,
    /// Other files the same tool call changes (a Codex patch can touch several).
    pub extra_paths: Vec<String>,
    /// What the call adds to and removes from each of `extra_paths`, in the
    /// same order (`file`, `replaced`).
    pub extra_edits: Vec<(Option<String>, Option<String>)>,
    /// The tool's result, when the payload carries it (Antigravity PostToolUse).
    pub prior_result: Option<String>,
    /// The tool's task id, where it sends one (Cline).
    pub task_id: Option<String>,
    /// The session's transcript file, where the tool sends one (Codex).
    pub transcript: Option<String>,
}

/// Is this (normalized) tool one that edits files?
pub fn is_edit_tool(tool: &str) -> bool {
    EDIT_TOOLS.contains(&tool)
}

fn str_field(v: &Value, key: &str) -> Option<String> {
    v.get(key).and_then(Value::as_str).map(str::to_string)
}

impl HookEvent {
    /// Parses Claude Code's hook payload (`hook_event_name`, `tool_name`,
    /// `tool_input`, ...) or aspc's flat payload (`tool`, `cmd`, `path`, `file`).
    /// Empty input means an event with no fields. Anything else that isn't a JSON
    /// object is an error, so a broken harness never fails open.
    pub fn from_json(text: &str, cli_event: &str, root: &RootPaths) -> Result<Self, String> {
        let mut ev = HookEvent {
            event: cli_event.to_string(),
            depth: std::env::var("ASPC_AGENT_DEPTH")
                .ok()
                .and_then(|d| d.trim().parse().ok())
                .unwrap_or(0),
            ..Default::default()
        };
        if text.trim().is_empty() {
            return Ok(ev);
        }
        let v: Value = serde_json::from_str(text).map_err(|e| format!("hook input is not valid JSON: {e}"))?;
        if !v.is_object() {
            return Err("hook input must be a JSON object".into());
        }

        let mut raw_path;
        let mut patch_files: Vec<harness::PatchFile> = Vec::new();
        let cwd = str_field(&v, "cwd");
        if let Some(name) = str_field(&v, "hook_event_name") {
            // Claude Code, Codex and Z Code
            ev.client_event = Some(name);
            ev.client = Client::ClaudeLike;
            ev.transcript = str_field(&v, "transcript_path");
            let raw_tool = str_field(&v, "tool_name");
            ev.tool = raw_tool.as_deref().map(harness::normalize_tool);
            ev.stop_hook_active = v.get("stop_hook_active").and_then(Value::as_bool).unwrap_or(false);
            let input = v.get("tool_input").cloned().unwrap_or(Value::Null);
            ev.cmd = str_field(&input, "command");
            raw_path = str_field(&input, "file_path")
                .or_else(|| str_field(&input, "notebook_path"))
                .or_else(|| str_field(&input, "path"));
            ev.file = str_field(&input, "content")
                .or_else(|| str_field(&input, "new_string"))
                .or_else(|| str_field(&input, "new_source"))
                .or_else(|| {
                    input.get("edits").and_then(Value::as_array).map(|edits| {
                        edits
                            .iter()
                            .filter_map(|e| e.get("new_string").and_then(Value::as_str))
                            .collect::<Vec<_>>()
                            .join("\n")
                    })
                });
            ev.replaced = str_field(&input, "old_string").or_else(|| {
                input.get("edits").and_then(Value::as_array).map(|edits| {
                    edits
                        .iter()
                        .filter_map(|e| e.get("old_string").and_then(Value::as_str))
                        .collect::<Vec<_>>()
                        .join("\n")
                })
            });
            // Codex sends its patch as `tool_input.command`, with the files in it.
            if raw_tool.as_deref() == Some("apply_patch") {
                let text = ev.cmd.take().unwrap_or_default();
                if let Some(p) = harness::parse_apply_patch(&text) {
                    patch_files = p.files;
                }
            }
        } else if v.get("hookEventName").is_some() {
            raw_path = harness::read_antigravity(&v, &mut ev);
        } else if v.get("hookName").is_some() {
            raw_path = harness::read_cline(&v, &mut ev);
        } else {
            if let Some(e) = str_field(&v, "event").filter(|e| !e.is_empty()) {
                ev.event = e;
            }
            ev.tool = str_field(&v, "tool").map(|t| harness::normalize_tool(&t));
            ev.cmd = str_field(&v, "cmd");
            raw_path = str_field(&v, "path");
            ev.file = str_field(&v, "file");
            ev.replaced = str_field(&v, "replaced");
            // A patch (OpenCode's `patch` tool) names its files inside it.
            if let Some(p) = str_field(&v, "patch").as_deref().and_then(harness::parse_apply_patch) {
                patch_files = p.files;
            }
            ev.installed = v.get("installed").and_then(Value::as_bool);
            ev.check_fail = v.get("check_fail").and_then(Value::as_bool);
            ev.stop_hook_active = v.get("stop_hook_active").and_then(Value::as_bool).unwrap_or(false);
        }
        // A relative path is relative to where the agent works, when the tool says.
        let anchor = |p: String| -> String {
            match &cwd {
                Some(c) if !Path::new(&p).is_absolute() && !c.is_empty() => {
                    Path::new(c).join(&p).to_string_lossy().into_owned()
                }
                _ => p,
            }
        };
        // Each file of a patch keeps its own text: the first is the event's,
        // the rest are checked one by one in `run_hook`.
        let mut files = patch_files.into_iter();
        if let Some(first) = files.next() {
            raw_path = Some(anchor(first.path));
            ev.file = Some(first.added);
            ev.replaced = Some(first.removed);
            for f in files {
                let p = paths::normalize_event_path(root, &anchor(f.path));
                if !p.is_empty() {
                    ev.extra_paths.push(p);
                    ev.extra_edits.push((Some(f.added), Some(f.removed)));
                }
            }
        }
        harness::resolve_post_tool(&mut ev);
        harness::cline_completion(&root.given, &mut ev);
        ev.path = raw_path
            .map(|p| paths::normalize_event_path(root, &p))
            .filter(|p| !p.is_empty());
        Ok(ev)
    }
}

// ---------------------------------------------------------------------------
// Verdict
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize, Clone)]
pub struct AgentCall {
    pub agent: String,
    pub args: Vec<String>,
}

#[derive(Debug, Serialize, Clone)]
pub struct SkillCall {
    pub skill: String,
    pub args: Vec<String>,
}

#[derive(Debug, Serialize, Clone)]
pub struct RunResult {
    pub cmd: String,
    pub ok: bool,
    pub status: Option<i32>,
    pub output_tail: String,
}

#[derive(Debug, Serialize, Default)]
pub struct HookVerdict {
    pub decision: String, // "allow" | "ask" | "deny"
    pub reasons: Vec<String>,
    pub inject: Vec<String>,
    pub prompts: Vec<String>,
    pub run: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub ran: Vec<RunResult>,
    pub cards: Vec<String>,
    pub agents: Vec<AgentCall>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub skills: Vec<SkillCall>,
    pub violations: Vec<String>,
    pub warnings: Vec<String>,
    pub errors: Vec<String>,
    /// Set when an ask was refused in a tool that can't ask: the code the
    /// user approves with `aspc approve`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub approval: Option<String>,
    /// `config: ask:` rules behind an ask, which a tool's own settings may cover.
    #[serde(skip)]
    pub config_asks: Vec<String>,
    /// Set when an ask came from anything other than a `config: ask:` rule.
    #[serde(skip)]
    pub other_ask: bool,
}

impl HookVerdict {
    fn deny(&mut self, reason: impl Into<String>) {
        self.decision = "deny".into();
        self.reasons.push(reason.into());
    }

    fn ask(&mut self, reason: impl Into<String>) {
        self.other_ask = true;
        self.ask_quietly(reason);
    }

    fn ask_quietly(&mut self, reason: impl Into<String>) {
        if self.decision != "deny" {
            self.decision = "ask".into();
        }
        self.reasons.push(reason.into());
    }

    /// An ask from a `config: ask:` rule.
    fn ask_config(&mut self, rule: &str) {
        self.config_asks.push(rule.to_string());
        self.ask_quietly(format!("aspc config asks before `{rule}`"));
    }

    /// Adds another verdict's findings (for a call that touches several files).
    pub fn merge(&mut self, other: HookVerdict) {
        if other.decision == "deny" || (other.decision == "ask" && self.decision != "deny") {
            self.decision = other.decision;
        }
        fn add<T: PartialEq>(into: &mut Vec<T>, from: Vec<T>) {
            for x in from {
                if !into.contains(&x) {
                    into.push(x);
                }
            }
        }
        add(&mut self.reasons, other.reasons);
        add(&mut self.inject, other.inject);
        add(&mut self.prompts, other.prompts);
        add(&mut self.run, other.run);
        add(&mut self.cards, other.cards);
        add(&mut self.violations, other.violations);
        add(&mut self.config_asks, other.config_asks);
        self.other_ask |= other.other_ask;
        add(&mut self.warnings, other.warnings);
        add(&mut self.errors, other.errors);
        self.agents.extend(other.agents);
        self.skills.extend(other.skills);
    }

    pub fn blocks(&self) -> bool {
        self.decision == "deny" || !self.violations.is_empty() || !self.errors.is_empty()
    }

    /// Everything the agent should read: injected rules, prompts, cards, agents
    /// and any `run` commands that weren't executed.
    pub fn context_text(&self, include_runs: bool) -> String {
        let mut parts: Vec<String> = Vec::new();
        parts.extend(self.inject.iter().cloned());
        parts.extend(self.prompts.iter().cloned());
        for c in &self.cards {
            parts.push(format!("Suggested action: {}", c.trim_start_matches("card.")));
        }
        for a in &self.agents {
            if a.args.is_empty() {
                parts.push(format!("Delegate to the `{}` sub-agent.", a.agent));
            } else {
                parts.push(format!("Delegate to the `{}` sub-agent: {}", a.agent, a.args.join(", ")));
            }
        }
        for s in &self.skills {
            if s.args.is_empty() {
                parts.push(format!("Use the `{}` skill.", s.skill));
            } else {
                parts.push(format!("Use the `{}` skill: {}", s.skill, s.args.join(", ")));
            }
        }
        if include_runs {
            for r in &self.run {
                parts.push(format!("Run `{r}` and fix any failures."));
            }
        }
        parts.extend(self.warnings.iter().map(|w| format!("aspc warning: {w}")));
        parts.join("\n\n")
    }

    /// Why this verdict blocks, for `permissionDecisionReason` / `reason`.
    pub fn block_text(&self) -> String {
        let mut parts: Vec<String> = self.reasons.clone();
        parts.extend(self.errors.iter().cloned());
        if !self.violations.is_empty() {
            parts.push(format!(
                "aspc violations:\n{}\n(`aspc explain <keyword>` explains a rule.)",
                cap_lines(&self.violations)
            ));
        }
        for r in self.ran.iter().filter(|r| !r.ok) {
            parts.push(format!("`{}` failed:\n{}", r.cmd, r.output_tail));
        }
        parts.join("\n")
    }
}

/// Most lines a hook sends the agent at once. A repo with old violations
/// would otherwise put hundreds of lines into every turn.
pub const MAX_LINES: usize = 20;

/// The first `MAX_LINES` lines, then how many more there are.
pub fn cap_lines(lines: &[String]) -> String {
    if lines.len() <= MAX_LINES {
        return lines.join("\n");
    }
    format!(
        "{}\n... and {} more (`aspc check` lists them all)",
        lines[..MAX_LINES].join("\n"),
        lines.len() - MAX_LINES
    )
}

// ---------------------------------------------------------------------------
// Permissions (Claude Code rule syntax)
// ---------------------------------------------------------------------------

fn split_perm(rule: &str) -> (&str, Option<&str>) {
    match rule.find('(') {
        Some(open) if rule.ends_with(')') => (rule[..open].trim(), Some(&rule[open + 1..rule.len() - 1])),
        _ => (rule.trim(), None),
    }
}

fn tool_covered(rule_tool: &str, tool: &str) -> bool {
    if rule_tool == tool {
        return true;
    }
    if (rule_tool == "Edit" || rule_tool == "Write") && EDIT_TOOLS.contains(&tool) {
        return true;
    }
    rule_tool == "Read" && READ_TOOLS.contains(&tool)
}

fn loose_glob(pattern: &str, value: &str) -> bool {
    GlobBuilder::new(pattern)
        .build()
        .map(|g| g.compile_matcher().is_match(value))
        .unwrap_or(pattern == value)
}

/// One segment of a shell command (split on `&&`, `||`, `;`, `|`), so
/// `cd x && git push` still meets `Bash(git push:*)`.
fn cmd_segments(cmd: &str) -> Vec<String> {
    let mut segs = vec![cmd.to_string()];
    for sep in ["&&", "||", ";", "|", "\n"] {
        segs = segs
            .iter()
            .flat_map(|s| s.split(sep).map(|x| x.trim().to_string()).collect::<Vec<_>>())
            .filter(|s| !s.is_empty())
            .collect();
    }
    segs
}

fn bash_arg_matches(arg: &str, cmd: &str) -> bool {
    cmd_segments(cmd).iter().any(|seg| {
        if let Some(prefix) = arg.strip_suffix(":*") {
            seg == prefix || seg.starts_with(&format!("{prefix} "))
        } else if arg.contains('*') {
            loose_glob(arg, seg)
        } else {
            seg == arg
        }
    })
}

fn path_arg_matches(arg: &str, path: &str) -> bool {
    if path.is_empty() {
        return false;
    }
    let pat = if let Some(abs) = arg.strip_prefix("//") {
        format!("/{abs}")
    } else if let Some(rel) = arg.strip_prefix('/') {
        rel.to_string()
    } else if let Some(rel) = arg.strip_prefix("./") {
        rel.to_string()
    } else if !arg.contains('/') {
        format!("**/{arg}") // gitignore-style: a bare name matches at any depth
    } else {
        arg.to_string()
    };
    path_glob(&pat).is_ok_and(|m| m.is_match(path))
}

/// Does a Claude-style permission rule (`Bash(git push:*)`, `Edit(**/*.aspc)`,
/// `Read(**/.env*)`, `WebFetch`) cover this event?
pub fn perm_matches(rule: &str, ev: &HookEvent) -> bool {
    let Some(tool) = ev.tool.as_deref() else {
        return false;
    };
    let (rule_tool, arg) = split_perm(rule);
    if !tool_covered(rule_tool, tool) {
        return false;
    }
    let Some(arg) = arg.map(str::trim).filter(|a| !a.is_empty() && *a != "*") else {
        return true;
    };
    if tool == "Bash" {
        return ev.cmd.as_deref().is_some_and(|c| bash_arg_matches(arg, c));
    }
    if ev.path.is_some() {
        return ev.path.iter().chain(ev.extra_paths.iter()).any(|p| path_arg_matches(arg, p));
    }
    ev.cmd.as_deref().is_some_and(|c| loose_glob(arg, c))
}

// ---------------------------------------------------------------------------
// Built-in guard: agents may not rewrite the rules that bind them
// ---------------------------------------------------------------------------

fn architect_mode() -> bool {
    std::env::var("ASPC_ARCHITECT").is_ok_and(|v| v == "1")
}

fn guard(ev: &HookEvent, root: &Path, verdict: &mut HookVerdict) {
    if architect_mode() {
        return;
    }
    let tool = ev.tool.as_deref().unwrap_or("");
    if EDIT_TOOLS.contains(&tool) {
        for p in ev.path.iter().chain(ev.extra_paths.iter()) {
            if paths::is_protected(p) {
                verdict.deny(format!(
                    "`{p}` is protected by aspc (specs, lockfile, harness config and git hooks are edited by a human, with ASPC_ARCHITECT=1)"
                ));
            }
        }
        // Adding an exception is a human's call. Compare with what the edit
        // replaces (or the file on disk, for a whole-file write), so keeping
        // an existing `aspc-allow` doesn't ask.
        let mark = format!("{} ", crate::checker::ALLOW_MARK);
        let count = |t: &str| t.matches(&mark).count();
        if let Some(new) = ev.file.as_deref() {
            let before = match (&ev.replaced, ev.path.as_deref()) {
                (Some(old), _) => count(old),
                (None, Some(p)) => std::fs::read_to_string(root.join(p)).map(|t| count(&t)).unwrap_or(0),
                (None, None) => 0,
            };
            if count(new) > before {
                verdict.ask("this edit adds an `aspc-allow` exception; a human decides that");
            }
        }
    }
    if tool == "Bash"
        && let Some(cmd) = ev.cmd.as_deref() {
            // Only the user approves; an agent approving itself isn't approval.
            if runs_aspc_approve(cmd) || cmd.contains(".aspc/approvals") {
                verdict.deny("only the user approves aspc asks, by running `aspc approve` in their own terminal");
                return;
            }
            const WATCH: &[&str] = &[
                "ASPC_ARCHITECT",
                "--no-verify",
                ".aspc",
                ".claude/",
                ".git/hooks",
                "core.hooksPath",
                ".codex/",
                ".zcode",
                "zcode.json",
                ".clinerules/hooks",
                ".agents/hooks",
                ".opencode/plugins",
                "opencode.json",
            ];
            if runs_aspc(cmd, "init") {
                // Init rewrites the hooks, the launcher and the tools' own
                // permission settings, so it is a human's step too.
                verdict.ask("`aspc init` rewrites hook and permission settings; a human decides that");
            } else if let Some(hit) = WATCH.iter().find(|w| cmd.contains(*w)) {
                verdict.ask(format!("command touches aspc's own guard rails (`{hit}`)"));
            } else if aspc_runs(cmd, "baseline").iter().any(|args| !args.iter().any(|a| a == "--prune")) {
                // Recording a baseline accepts every current rule break.
                verdict.ask("`aspc baseline` accepts every current rule break; a human decides that");
            } else if let Some(sub) = ["approve", "init", "baseline"]
                .into_iter()
                .find(|sub| text_may_run_aspc(cmd, sub))
            {
                // The text reads as `aspc <sub>` somewhere the reader above
                // can't follow: another interpreter's script, a heredoc, a
                // string. Asking costs a click; missing it costs the guard.
                verdict.ask(format!("command may run `aspc {sub}`; a human decides that"));
            }
        }
}

/// Does this shell command run `aspc ... approve`? Looks at each simple
/// command for an `aspc` program (any path, quoted or not) with an `approve`
/// word after it, so extra spaces, global options (`aspc --root . approve`)
/// or `env aspc approve` don't slip past. A command that builds the words at
/// run time can still hide it; that limit is in the docs.
fn runs_aspc_approve(cmd: &str) -> bool {
    runs_aspc(cmd, "approve")
}

/// Does this shell command run `aspc ... <sub>`? Same reading as
/// `runs_aspc_approve`.
fn runs_aspc(cmd: &str, sub: &str) -> bool {
    !aspc_runs(cmd, sub).is_empty()
}

/// The words after `aspc` in each simple command that runs `aspc <sub>`,
/// with backslashes taken out. `<sub>` must be the subcommand itself: global
/// options before it (`aspc --color always baseline`) don't hide it, and an
/// option's value (`aspc check --root baseline`) isn't taken for it. Scripts
/// handed to a shell (`sh -c '...'`, `eval '...'`, `cmd /c ...`,
/// `pwsh -c ...`) are read too.
fn aspc_runs(cmd: &str, sub: &str) -> Vec<Vec<String>> {
    commands_with_scripts(cmd, 0)
        .iter()
        .filter_map(|words| {
            let i = program(words)?;
            (is_aspc(&words[i]) && subcommand(&words[i + 1..]).as_deref() == Some(sub))
                .then(|| words[i + 1..].iter().map(|w| w.replace('\\', "")).collect())
        })
        .collect()
}

/// Is this word the `aspc` program (any path, `aspc.exe` too)?
fn is_aspc(w: &str) -> bool {
    let name = program_name(w);
    name == "aspc" || name == "aspc.exe"
}

/// A program word's own name: no folders, no backslash escapes, lower case.
fn program_name(w: &str) -> String {
    let bare = w.replace('\\', "");
    let a = w.rsplit(['/', '\\']).next().unwrap_or(w).replace('\\', "");
    let b = bare.rsplit('/').next().unwrap_or(&bare).to_string();
    // A Windows path keeps its backslashes; an escaped word loses them.
    if a.len() <= b.len() { a } else { b }.to_ascii_lowercase()
}

/// Where the program sits in a simple command: past `NAME=value`
/// assignments and wrappers that run the rest as a command (`env`, `sudo`,
/// `xargs`, `nohup`, `timeout 5`, ...), with their options and the options'
/// values. A word anywhere else is data, not a program.
fn program(words: &[String]) -> Option<usize> {
    fn is_assignment(w: &str) -> bool {
        w.split_once('=').is_some_and(|(k, _)| {
            !k.is_empty() && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') && !k.starts_with(|c: char| c.is_ascii_digit())
        })
    }
    let mut i = 0;
    while i < words.len() {
        let w = &words[i];
        // Shell keywords that come before a command (`then aspc ...`,
        // `! aspc ...`) are not its program.
        if is_assignment(w) || matches!(w.as_str(), "if" | "then" | "else" | "elif" | "do" | "while" | "until" | "!" | "coproc") {
            i += 1;
            continue;
        }
        // Options that take the next word as their value, per wrapper.
        let takes_value: &[&str] = match program_name(w).trim_end_matches(".exe") {
            "env" => &["-u", "--unset", "-C", "--chdir", "-S", "--split-string", "-P"],
            "sudo" | "doas" => &["-u", "-g", "-C", "-h", "-p", "-U", "-r", "-t", "-D", "-R", "-T", "--user", "--group", "--chdir", "--host", "--prompt", "--other-user", "--role", "--type", "--close-from", "--chroot", "--command-timeout"],
            "exec" => &["-a"],
            "time" => &["-f", "-o", "--format", "--output"],
            "nice" => &["-n", "--adjustment"],
            "stdbuf" => &["-i", "-o", "-e", "--input", "--output", "--error"],
            "timeout" => &["-s", "-k", "--signal", "--kill-after"],
            "xargs" => &["-I", "-i", "-n", "-P", "-L", "-l", "-d", "-E", "-e", "-s", "-a", "--arg-file", "--delimiter", "--max-args", "--max-procs", "--max-lines", "--max-chars", "--replace", "--eof"],
            "command" | "builtin" | "nohup" | "setsid" => &[],
            _ => return Some(i),
        };
        let timeout = program_name(w).trim_end_matches(".exe") == "timeout";
        i += 1;
        while let Some(o) = words.get(i) {
            if o == "--" {
                i += 1;
                break;
            }
            if takes_value.contains(&o.as_str()) {
                i += 2;
            } else if o.starts_with('-') || is_assignment(o) {
                i += 1;
            } else {
                break;
            }
        }
        if timeout {
            // `timeout DURATION program`.
            i += 1;
        }
    }
    None
}

/// Does the command's text read as `aspc <sub>` anywhere (the words after
/// `aspc` up to the next separator, quote or `#`), for `baseline` without a
/// `--prune` after it? A backstop for what `simple_commands` can't follow:
/// scripts for other interpreters (`python -c`, `node -e`, `fish -c`),
/// heredoc bodies, unusual quoting. Each place is judged on its own, and a
/// comment or an echoed string counts too, so it asks more than it needs to,
/// never less.
fn text_may_run_aspc(cmd: &str, sub: &str) -> bool {
    let reads = |words: &[String]| {
        let bare: Vec<String> = words.iter().map(|w| w.replace('\\', "")).collect();
        let n = bare.len();
        // pruned[i]: a `--prune` comes at or after word i. sub_at[i]: where
        // `subcommand(&words[i..])` lands, worked out once for every i.
        let mut pruned = vec![false; n + 1];
        let mut sub_at: Vec<Option<usize>> = vec![None; n + 2];
        for i in (0..n).rev() {
            pruned[i] = pruned[i + 1] || bare[i] == "--prune";
            let w = bare[i].as_str();
            sub_at[i] = if w == "--" {
                (i + 1 < n).then_some(i + 1)
            } else if SUBCOMMAND_OPTIONS_WITH_VALUES.contains(&w) {
                sub_at[i + 2]
            } else if w.starts_with('-') {
                sub_at[i + 1]
            } else {
                Some(i)
            };
        }
        words.iter().enumerate().any(|(i, w)| {
            is_aspc(w) && sub_at[i + 1].is_some_and(|j| bare[j] == sub) && (sub != "baseline" || !pruned[i + 1])
        })
    };
    unquote_words(cmd).split(|c: char| ";&|\n()#'\"`[],".contains(c)).any(|segment| {
        // Two readings, and either one asks: shell words without their
        // redirections, and every run of path characters, which also finds
        // `aspc` inside other languages' quoting (`%x{aspc baseline}`,
        // `qq<aspc baseline>`).
        let loose: Vec<String> = segment
            .split(|c: char| !(c.is_alphanumeric() || "._-/\\:".contains(c)))
            .filter(|w| !w.is_empty())
            .map(str::to_string)
            .collect();
        reads(&text_words(segment)) || reads(&loose)
    })
}

/// The text with quotes taken off words that are whole and plain inside them
/// (`'--prune'`), which the shell passes as the bare word. Quotes around
/// anything else stay, so a quoted script is still read apart from its command.
fn unquote_words(cmd: &str) -> String {
    let chars: Vec<char> = cmd.chars().collect();
    let mut out = String::with_capacity(cmd.len());
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if (c == '\'' || c == '"') && (i == 0 || chars[i - 1].is_whitespace()) {
            let plain = |d: &char| d.is_alphanumeric() || "-_./:=@+".contains(*d);
            let len = chars[i + 1..].iter().take_while(|d| plain(d)).count();
            let end = i + 1 + len;
            if len > 0 && chars.get(end) == Some(&c) && chars.get(end + 1).is_none_or(|d| d.is_whitespace()) {
                out.extend(&chars[i + 1..end]);
                i = end + 1;
                continue;
            }
        }
        out.push(c);
        i += 1;
    }
    out
}

/// The words of a stretch of text, split at anything but word characters,
/// with redirections (`>/dev/null`, `2>&1`, `{fd}>x`) and their targets left out.
fn text_words(text: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut target = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c.is_alphanumeric() || "._-/\\:=+@%{}$".contains(c) {
            word.push(c);
            continue;
        }
        if c == '<' || c == '>' {
            // A descriptor right before the operator belongs to it.
            let fd = word.chars().all(|d| d.is_ascii_digit()) || (word.starts_with('{') && word.ends_with('}'));
            if !word.is_empty() && !fd && !target {
                words.push(std::mem::take(&mut word));
            }
            word.clear();
            while chars.next_if(|n| matches!(n, '<' | '>' | '&' | '|')).is_some() {}
            target = true;
            continue;
        }
        if !word.is_empty() {
            if !std::mem::take(&mut target) {
                words.push(std::mem::take(&mut word));
            }
            word.clear();
        }
    }
    if !word.is_empty() && !target {
        words.push(word);
    }
    words
}

/// The subcommand in the words after `aspc`: the first word that isn't an
/// option or the value of one.
/// aspc's options that take the next word as their value.
const SUBCOMMAND_OPTIONS_WITH_VALUES: &[&str] = &["--spec", "--color", "--root"];

fn subcommand(args: &[String]) -> Option<String> {
    const TAKES_VALUE: &[&str] = SUBCOMMAND_OPTIONS_WITH_VALUES;
    let mut words = args.iter().map(|w| w.replace('\\', ""));
    while let Some(w) = words.next() {
        if w == "--" {
            return words.next();
        }
        if TAKES_VALUE.contains(&w.as_str()) {
            words.next();
        } else if !w.starts_with('-') {
            return Some(w);
        }
    }
    None
}

/// `simple_commands`, plus the commands inside any script a command hands to
/// a shell, read the same way (a few levels deep).
fn commands_with_scripts(cmd: &str, depth: usize) -> Vec<Vec<String>> {
    let mut out = Vec::new();
    for words in simple_commands(cmd) {
        if depth < 4 {
            for (script, posix) in shell_scripts(&words) {
                if posix {
                    out.extend(commands_with_scripts(&script, depth + 1));
                } else {
                    for inner in cmd_commands(&script) {
                        for (s2, p2) in shell_scripts(&inner) {
                            if p2 {
                                out.extend(commands_with_scripts(&s2, depth + 1));
                            } else {
                                out.extend(cmd_commands(&s2));
                            }
                        }
                        out.push(inner);
                    }
                }
            }
        }
        out.push(words);
    }
    out
}

/// The scripts a command passes to a shell to run: the word after
/// `sh -c` (or `bash -lc`, `zsh -ec`, ...), the rest of the words after
/// `eval`, `cmd /c` or `pwsh -c`.
fn shell_scripts(words: &[String]) -> Vec<(String, bool)> {
    let mut out = Vec::new();
    // `env -S` sits among the wrapper's options, before the program.
    let p = program(words);
    let env = words[..p.unwrap_or(words.len())].iter().position(|w| program_name(w).trim_end_matches(".exe") == "env");
    for (k, r) in words.iter().enumerate().skip(env.map_or(words.len(), |e| e + 1)) {
        if r == "-S" || r == "--split-string" {
            if let Some(script) = words.get(k + 1) {
                out.push((script.clone(), true));
            }
        } else if let Some(v) = r.strip_prefix("--split-string=").or_else(|| r.strip_prefix("-S").filter(|v| !v.is_empty())) {
            out.push((v.to_string(), true));
        }
    }
    let Some(p) = p else { return out };
    for (i, w) in words.iter().enumerate().skip(p).take(1) {
        let name = program_name(w);
        let name = name.strip_suffix(".exe").unwrap_or(&name);
        let rest = &words[i + 1..];
        match name {
            "sh" | "bash" | "zsh" | "dash" | "ksh" | "mksh" | "ash" | "busybox" => {
                // Options come first; `-o name` takes a value; a cluster with
                // `c` in it means the first word after the options is a script.
                let mut has_c = false;
                let mut j = 0;
                while j < rest.len() {
                    let r = &rest[j];
                    if r == "sh" && name == "busybox" {
                        j += 1;
                    } else if r == "-o" || r == "+o" {
                        j += 2;
                    } else if r == "--" {
                        j += 1;
                        break;
                    } else if let Some(flags) = r.strip_prefix('-').or_else(|| r.strip_prefix('+')) {
                        has_c |= !r.starts_with("--") && flags.contains('c');
                        j += 1;
                    } else {
                        break;
                    }
                }
                if has_c && let Some(script) = rest.get(j) {
                    out.push((script.clone(), true));
                }
            }
            "eval" => out.push((rest.join(" "), true)),
            "cmd" => {
                if let Some(k) = rest.iter().position(|r| r.eq_ignore_ascii_case("/c") || r.eq_ignore_ascii_case("/k")) {
                    // cmd has its own rules: `#` is a plain character.
                    out.push((rest[k + 1..].join(" "), false));
                }
            }
            "pwsh" | "powershell" => {
                if let Some(k) = rest.iter().position(|r| {
                    let r = r.to_ascii_lowercase();
                    r == "-c" || r == "-command" || r == "/c" || r == "/command"
                }) {
                    out.push((rest[k + 1..].join(" "), true));
                }
            }
            _ => {}
        }
    }
    out
}

/// The commands in a script for Windows `cmd`, each as its words: `&`, `|`
/// and line ends separate commands outside double quotes, `^` escapes the
/// next character, and `#` is an ordinary character.
fn cmd_commands(script: &str) -> Vec<Vec<String>> {
    let mut out = Vec::new();
    let mut words: Vec<String> = Vec::new();
    let mut word = String::new();
    let mut in_word = false;
    let mut quoted = false;
    let mut chars = script.chars();
    // The next word is a redirection's target.
    let mut target = false;
    fn end_word(words: &mut Vec<String>, word: &mut String, in_word: &mut bool, target: &mut bool) {
        if *in_word {
            let w = std::mem::take(word);
            if !std::mem::take(target) {
                words.push(w);
            }
            *in_word = false;
        }
    }
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                quoted = !quoted;
                in_word = true;
            }
            '^' if !quoted => {
                if let Some(n) = chars.next() {
                    word.push(n);
                    in_word = true;
                }
            }
            '<' | '>' if !quoted => {
                // A redirection and its target are no part of the command;
                // a lone digit right before it is its handle (`2>nul`).
                if in_word && word.len() == 1 && word.chars().all(|d| d.is_ascii_digit()) {
                    word.clear();
                    in_word = false;
                } else {
                    end_word(&mut words, &mut word, &mut in_word, &mut target);
                }
                let mut rest = chars.clone().peekable();
                let mut n = 0;
                while rest.next_if(|c| matches!(c, '<' | '>')).is_some() {
                    n += 1;
                }
                if rest.peek() == Some(&'&') {
                    // `>&1`: another handle, not a file.
                    n += 2;
                    for _ in 0..n {
                        chars.next();
                    }
                    continue;
                }
                for _ in 0..n {
                    chars.next();
                }
                target = true;
            }
            '&' | '|' | '\n' | '(' | ')' if !quoted => {
                end_word(&mut words, &mut word, &mut in_word, &mut target);
                target = false;
                if !words.is_empty() {
                    out.push(std::mem::take(&mut words));
                }
            }
            ' ' | '\t' | '\r' if !quoted => end_word(&mut words, &mut word, &mut in_word, &mut target),
            _ => {
                word.push(c);
                in_word = true;
            }
        }
    }
    end_word(&mut words, &mut word, &mut in_word, &mut target);
    if !words.is_empty() {
        out.push(words);
    }
    out
}

/// The simple commands in a shell line, each as its words, read the way the
/// shell reads them: quotes join a word and are dropped (`a'pp'rove`, `'x;y'`),
/// a separator counts only outside quotes, a `#` that starts a word starts a
/// comment to the end of the line, `$(...)` and backticks are commands
/// of their own (also inside double quotes), and a redirection (`>/dev/null`,
/// `2>&1`, `> 'x;y'`) is taken out of the command it sits in. Backslashes are
/// kept in the word, so a Windows path still names its program.
fn simple_commands(cmd: &str) -> Vec<Vec<String>> {
    #[derive(Clone, Copy, PartialEq)]
    enum Q {
        None,
        Single,
        Double,
        // `$'...'`: backslash escapes, `'` ends it.
        Ansi,
    }
    #[derive(Default)]
    struct Cur {
        words: Vec<String>,
        word: String,
        in_word: bool,
        // The next word is a redirection's target.
        target: bool,
        quoted: bool,
        // A lone unquoted `{` or `}` just ended: grouping, so the command ends.
        brace: bool,
    }
    impl Cur {
        fn end_word(&mut self) {
            if self.in_word {
                let w = std::mem::take(&mut self.word);
                if self.target {
                    self.target = false;
                } else if !self.quoted && (w == "{" || w == "}") {
                    self.brace = true;
                } else {
                    self.words.push(w);
                }
                self.in_word = false;
                self.quoted = false;
            }
        }
        fn end_cmd(&mut self, out: &mut Vec<Vec<String>>) {
            self.end_word();
            self.brace = false;
            self.target = false;
            if !self.words.is_empty() {
                out.push(std::mem::take(&mut self.words));
            }
        }
    }
    let joined = cmd.replace("\\\r\n", "").replace("\\\n", "");
    let mut out = Vec::new();
    let mut cur = Cur::default();
    let mut q = Q::None;
    // Commands around an open `$(` or backtick: (state, quote, opened by backtick).
    let mut outer: Vec<(Cur, Q, bool)> = Vec::new();
    let mut chars = joined.chars().peekable();
    while let Some(c) = chars.next() {
        let open = |cur: &mut Cur, q: Q, tick: bool, outer: &mut Vec<(Cur, Q, bool)>| {
            outer.push((std::mem::take(cur), q, tick));
        };
        match (q, c) {
            (Q::Single, '\'') => q = Q::None,
            (Q::Ansi, '\'') => q = Q::None,
            (Q::Ansi, '\\') => {
                if let Some(n) = chars.next() {
                    cur.word.push(n);
                }
            }
            (Q::Ansi, _) => cur.word.push(c),
            (Q::Single, _) => cur.word.push(c),
            (Q::Double, '"') => q = Q::None,
            (Q::Double, '`') => {
                open(&mut cur, q, true, &mut outer);
                q = Q::None;
            }
            (Q::Double, '$') if chars.peek() == Some(&'(') => {
                chars.next();
                open(&mut cur, q, false, &mut outer);
                q = Q::None;
            }
            (_, '\\') => {
                cur.in_word = true;
                cur.word.push(c);
                if let Some(n) = chars.next() {
                    cur.word.push(n);
                }
            }
            (Q::Double, _) => cur.word.push(c),
            (Q::None, '\'') => {
                q = Q::Single;
                cur.in_word = true;
                cur.quoted = true;
            }
            (Q::None, '"') => {
                q = Q::Double;
                cur.in_word = true;
                cur.quoted = true;
            }
            (Q::None, '$') if chars.peek() == Some(&'(') => {
                chars.next();
                open(&mut cur, q, false, &mut outer);
            }
            (Q::None, '$') if chars.peek() == Some(&'\'') => {
                chars.next();
                q = Q::Ansi;
                cur.in_word = true;
                cur.quoted = true;
            }
            (Q::None, '`') if !outer.last().is_some_and(|o| o.2) => open(&mut cur, q, true, &mut outer),
            (Q::None, ')' | '`') if !outer.is_empty() && (c == '`') == outer.last().unwrap().2 => {
                cur.end_cmd(&mut out);
                let (mut back, bq, _) = outer.pop().unwrap();
                // The output becomes part of the word the substitution sat in.
                back.in_word = true;
                cur = back;
                q = bq;
            }
            (Q::None, ' ' | '\t' | '\r') => cur.end_word(),
            (Q::None, '<' | '>') => {
                // `2>`: the number is the descriptor, not a word.
                let w = &cur.word;
                let named = w.len() > 2 && w.starts_with('{') && w.ends_with('}');
                if cur.in_word && !cur.target && !cur.quoted && (w.chars().all(|d| d.is_ascii_digit()) || named) {
                    cur.word.clear();
                    cur.in_word = false;
                } else {
                    cur.end_word();
                }
                match (c, chars.peek()) {
                    ('<', Some('>' | '<')) | ('>', Some('>' | '|')) => {
                        chars.next();
                    }
                    _ => {}
                }
                if c == '<' && chars.peek() == Some(&'<') {
                    chars.next();
                }
                if chars.peek() == Some(&'&') {
                    chars.next();
                }
                if chars.peek() == Some(&'(') {
                    // `<(...)` / `>(...)`: a command, not a file name.
                    chars.next();
                    open(&mut cur, q, false, &mut outer);
                } else {
                    cur.target = true;
                }
            }
            (Q::None, ';' | '&' | '|' | '\n' | '(' | ')' | '`') => cur.end_cmd(&mut out),
            (Q::None, '#') if !cur.in_word => {
                // A comment: the shell drops it up to the end of the line,
                // quotes and all, so its words neither count nor hide the next line.
                while chars.next_if(|n| *n != '\n').is_some() {}
            }
            (Q::None, _) => {
                cur.in_word = true;
                cur.word.push(c);
            }
        }
        // `{ aspc init; }`: a lone brace is grouping, not a word.
        if std::mem::take(&mut cur.brace) {
            cur.end_cmd(&mut out);
        }
    }
    cur.end_cmd(&mut out);
    while let Some((mut back, _, _)) = outer.pop() {
        back.end_cmd(&mut out);
    }
    out
}

// ---------------------------------------------------------------------------
// Evaluation
// ---------------------------------------------------------------------------

/// A definition file for the sub-agent exists in one of the known places.
pub fn agent_file_exists(name: &str, root: &Path) -> bool {
    root.join(format!(".aspc/agents/{name}.aspc")).is_file()
        || root.join(format!(".claude/agents/{name}.md")).is_file()
        || root.join(format!(".cursor/agents/{name}.md")).is_file()
}

pub fn agent_exists(name: &str, spec: &Spec, root: &Path) -> bool {
    spec.config.agents.iter().any(|a| a == name) || agent_file_exists(name, root)
}

/// A `SKILL.md` for the skill exists in the project or in the user's own
/// skills folder (`~/.claude/skills`).
pub fn skill_file_exists(name: &str, root: &Path) -> bool {
    if name.is_empty() || name.contains(['/', '\\']) || name.contains("..") {
        return false;
    }
    let rel = format!("{name}/SKILL.md");
    root.join(".claude/skills").join(&rel).is_file()
        || std::env::var_os("HOME")
            .map(|h| Path::new(&h).join(".claude/skills").join(&rel).is_file())
            .unwrap_or(false)
}

pub fn skill_exists(name: &str, spec: &Spec, root: &Path) -> bool {
    spec.config.skills.iter().any(|s| s == name) || skill_file_exists(name, root)
}

/// Is the tool's executable available? Looks on PATH and in `node_modules/.bin`.
/// For an MCP tool (`mcp__server__name`) it checks the server's name.
pub fn tool_installed(tool: &str, root: &Path) -> bool {
    let name = tool
        .strip_prefix("mcp__")
        .and_then(|rest| rest.split("__").next())
        .unwrap_or(tool)
        .to_lowercase();
    if name.is_empty() {
        return false;
    }
    let mut dirs: Vec<std::path::PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    dirs.push(root.join("node_modules/.bin"));
    let exts: &[&str] = if cfg!(windows) { &["", ".exe", ".cmd", ".bat"] } else { &[""] };
    dirs.iter()
        .any(|d| exts.iter().any(|e| d.join(format!("{name}{e}")).is_file()))
}

enum Flow {
    Continue,
    Return(Option<String>),
    /// `exit`: stop the current `on` block or rule; other blocks still run.
    Exit,
}

#[derive(Clone)]
struct Frame {
    param: Option<String>,
    arg: String,
    /// Nested-spec folder the running block belongs to.
    scope: Option<String>,
    /// `path` as this frame sees it (relative to `scope`).
    path: String,
}

struct Eval<'a> {
    spec: &'a Spec,
    root: &'a RootPaths,
    ev: &'a HookEvent,
    v: HookVerdict,
    memo: HashMap<(String, String, String), Option<String>>,
    in_progress: HashSet<(String, String, String)>,
    depth: HashMap<String, usize>,
    seen_injects: HashSet<String>,
    check_fail: Option<bool>,
    /// The edited file's violations, found by `check_fail`, for `deny` to report.
    file_violations: Vec<String>,
}

pub fn eval_hook(spec: &Spec, ev: &HookEvent, root: &RootPaths) -> HookVerdict {
    let mut e = Eval {
        spec,
        root,
        ev,
        v: HookVerdict {
            decision: "allow".into(),
            ..Default::default()
        },
        memo: HashMap::new(),
        in_progress: HashSet::new(),
        depth: HashMap::new(),
        seen_injects: HashSet::new(),
        check_fail: ev.check_fail,
        file_violations: Vec::new(),
    };

    if ev.event == "pre_tool" {
        guard(ev, &root.given, &mut e.v);
        if let Some(r) = spec.config.deny.iter().find(|r| perm_matches(r, ev)) {
            e.v.deny(format!("denied by aspc config rule `{r}`"));
        } else if let Some(r) = spec.config.ask.iter().find(|r| perm_matches(r, ev)) {
            e.v.ask_config(r);
        }
    }

    e.run_blocks(spec);
    e.v
}

impl<'a> Eval<'a> {
    fn run_blocks(&mut self, spec: &Spec) {
        let full = self.ev.path.clone().unwrap_or_default();
        for block in &spec.hooks {
            if block.event != self.ev.event {
                continue;
            }
            let path = match &block.scope {
                None => full.clone(),
                Some(scope) => match paths::strip_scope(&full, scope) {
                    Some(p) => p.to_string(),
                    None => continue, // a nested spec's hooks only see its own folder
                },
            };
            let frame = Frame {
                param: None,
                arg: String::new(),
                scope: block.scope.clone(),
                path,
            };
            let _ = self.stmts(&block.stmts, &frame);
        }
    }

    fn stmts(&mut self, stmts: &[HookStmt], f: &Frame) -> Flow {
        for stmt in stmts {
            let flow = match stmt {
                HookStmt::Action { actions, .. } => self.actions(actions, f),
                HookStmt::CondChain(branches) => {
                    let mut flow = Flow::Continue;
                    for b in branches {
                        let hit = match &b.condition {
                            Some(c) => self.condition(c, f),
                            None => true,
                        };
                        if hit {
                            flow = self.stmts(&b.body, f);
                            break;
                        }
                    }
                    flow
                }
            };
            if !matches!(flow, Flow::Continue) {
                return flow;
            }
        }
        Flow::Continue
    }

    fn actions(&mut self, actions: &[String], f: &Frame) -> Flow {
        for action in actions {
            let a = action.trim();
            if a == "exit" {
                return Flow::Exit;
            }
            if a == "return" {
                return Flow::Return(None);
            }
            if let Some(val) = a.strip_prefix("return ") {
                return Flow::Return(Some(self.value(val.trim(), f)));
            }
            if let Some((callee, raw_arg)) = parse_rule_call(a)
                && self.spec.rules.contains_key(&callee) {
                    let arg = self.arg_expr(&raw_arg, f);
                    let _ = self.call_rule(&callee, &arg, f);
                    continue;
                }
            self.apply(a, f);
        }
        Flow::Continue
    }

    fn call_rule(&mut self, name: &str, arg: &str, caller: &Frame) -> Option<String> {
        let rule = self.spec.rules.get(name)?;
        let key = (name.to_string(), arg.to_string(), caller.path.clone());
        if let Some(r) = self.memo.get(&key) {
            return r.clone();
        }
        let cur = *self.depth.get(name).unwrap_or(&0);
        if cur >= rule.max_depth || self.in_progress.contains(&key) {
            self.v.warnings.push(format!(
                "rule `{name}` stopped at its max depth of {} (argument `{arg}`)",
                rule.max_depth
            ));
            return None;
        }
        self.in_progress.insert(key.clone());
        self.depth.insert(name.to_string(), cur + 1);

        let mut frame = Frame {
            param: rule.param.clone(),
            arg: arg.to_string(),
            scope: caller.scope.clone(),
            path: caller.path.clone(),
        };
        if matches!(rule.param.as_deref(), Some("path") | Some("dir")) {
            frame.path = arg.to_string();
        }
        let ret = match self.stmts(&rule.stmts, &frame) {
            Flow::Return(v) => v,
            _ => None,
        };

        self.depth.insert(name.to_string(), cur);
        self.in_progress.remove(&key);
        self.memo.insert(key, ret.clone());
        ret
    }

    fn push_inject(&mut self, text: String) {
        if !text.is_empty() && self.seen_injects.insert(text.clone()) {
            self.v.inject.push(text);
        }
    }

    fn apply(&mut self, a: &str, f: &Frame) {
        match a {
            "deny" => {
                let p = self.field("path", f);
                // After `check_fail`, say what is wrong, so the agent can fix it
                // without running `aspc check` itself.
                let reason = if !self.file_violations.is_empty() {
                    format!("aspc rules broken in `{p}`:\n{}", cap_lines(&self.file_violations))
                } else if p.is_empty() {
                    "denied by an aspc hook".into()
                } else {
                    format!("denied by an aspc hook for `{p}`")
                };
                self.v.deny(reason);
            }
            "ask" => self.v.ask("an aspc hook asks for confirmation"),
            "allow" => {}
            // Whole-tree check. On `turn_end` it keeps the agent working while
            // anything violates the spec, including files changed through Bash.
            "check" => match run_check(self.spec, &self.root.given) {
                Ok(vs) => {
                    for v in vs {
                        let line = v.render();
                        if !self.v.violations.contains(&line) {
                            self.v.violations.push(line);
                        }
                    }
                }
                Err(e) => self.v.errors.push(format!("check: {e}")),
            },
            _ if a.starts_with("prompt ") => {
                let text = unquote(a.trim_start_matches("prompt ").trim());
                self.v.prompts.push(text);
            }
            _ if a.len() >= 2 && ((a.starts_with('"') && a.ends_with('"')) || (a.starts_with('\'') && a.ends_with('\''))) => {
                self.v.prompts.push(unquote(a));
            }
            _ if a.starts_with("inject ") => {
                let target = a.trim_start_matches("inject ").trim();
                if let Some(layer_name) = target.strip_prefix("layer.") {
                    if let Some(layer) = self.spec.layers.iter().find(|l| l.name == layer_name) {
                        let single = Spec { layers: vec![layer.clone()], ..Default::default() };
                        self.push_inject(compile_frozen(&single));
                    }
                } else if let Some(snippet) = self.spec.snippets.get(target) {
                    self.push_inject(snippet.clone());
                }
            }
            _ if a.starts_with("load ") => self.load(a.trim_start_matches("load ").trim(), f),
            _ if a.starts_with("run ") => {
                let raw = unquote(a.trim_start_matches("run ").trim());
                let cmd = self.spec.config.cmds.get(&raw).cloned().unwrap_or(raw);
                self.v.run.push(cmd);
            }
            _ if a.starts_with("card.") => self.v.cards.push(a.to_string()),
            _ if a.starts_with("agent.") => self.agent(a, f),
            _ if a.starts_with("skill.") => self.skill(a, f),
            other => self.v.errors.push(format!("unknown action `{other}`")),
        }
    }

    fn load(&mut self, rest: &str, f: &Frame) {
        let (wanted, raw_path) = match split_outside_quotes_once(rest, " from ") {
            Some((s, p)) => (Some(split_raw_items(s.trim()).into_iter().map(|x| unquote(&x)).collect::<Vec<_>>()), unquote(p.trim())),
            None => (None, unquote(rest)),
        };
        let rel = self.spec.aliases.get(&raw_path).cloned().unwrap_or(raw_path);
        let Some(sub) = self.spec.lazy_specs.get(&rel) else {
            self.v.errors.push(format!("`load {rel}`: spec was not preloaded"));
            return;
        };
        match wanted {
            Some(syms) => {
                for sym in &syms {
                    if let Some(layer) = sub.layers.iter().find(|l| &l.name == sym) {
                        let single = Spec { layers: vec![layer.clone()], ..Default::default() };
                        self.push_inject(compile_frozen(&single));
                    } else if let Some(val) = sub.aliases.get(sym) {
                        self.push_inject(format!("{sym}: {val}"));
                    } else if let Some(snip) = sub.snippets.get(sym) {
                        self.push_inject(snip.clone());
                    }
                }
            }
            None => {
                self.push_inject(compile_frozen(sub));
                let saved_scope = f.scope.clone();
                for block in sub.hooks.iter().filter(|b| b.event == self.ev.event) {
                    let frame = Frame { param: None, arg: String::new(), scope: saved_scope.clone(), path: f.path.clone() };
                    let _ = self.stmts(&block.stmts, &frame);
                }
                if self.ev.event == "write"
                    && let Some(p) = self.ev.path.clone().filter(|p| !p.starts_with('/')) {
                        match run_check_paths(sub, &self.root.given, &[p]) {
                            Ok(vs) => self.v.violations.extend(vs.iter().map(|v| v.render())),
                            Err(e) => self.v.errors.push(format!("load {rel}: {e}")),
                        }
                    }
            }
        }
    }

    /// Splits `name(args) or fallback` into its parts, evaluating the args.
    fn delegate_call<'x>(&mut self, rest: &'x str, f: &Frame) -> (String, Vec<String>, Option<&'x str>) {
        let (call, fallback) = match split_outside_quotes_once(rest, " or ") {
            Some((c, fb)) => (c.trim(), Some(fb.trim())),
            None => (rest.trim(), None),
        };
        let (name, args) = match call.split_once('(') {
            Some((n, raw)) => {
                let inner = raw.strip_suffix(')').unwrap_or(raw).trim();
                let args = if inner.is_empty() {
                    Vec::new()
                } else {
                    split_raw_items(inner).iter().map(|x| self.value(x, f)).collect()
                };
                (n.trim().to_string(), args)
            }
            None => (call.to_string(), Vec::new()),
        };
        (name, args, fallback)
    }

    fn fallback(&mut self, fb: &str, f: &Frame) {
        if let Some((callee, raw_arg)) = parse_rule_call(fb)
            && self.spec.rules.contains_key(&callee) {
                let arg = self.arg_expr(&raw_arg, f);
                let _ = self.call_rule(&callee, &arg, f);
                return;
            }
        self.apply(fb, f);
    }

    fn skill(&mut self, a: &str, f: &Frame) {
        let (name, args, fallback) = self.delegate_call(&a["skill.".len()..], f);
        if skill_exists(&name, self.spec, &self.root.given) {
            self.v.skills.push(SkillCall { skill: name, args });
            return;
        }
        if let Some(fb) = fallback {
            self.fallback(fb, f);
            return;
        }
        match self.spec.config.missing_skill.as_deref().unwrap_or("self") {
            "error" => {
                self.v.deny(format!("unknown skill `{name}`"));
                self.v.errors.push(format!("unknown skill `{name}`"));
            }
            "warn" => self.v.warnings.push(format!("skipped missing skill `{name}`")),
            _ => {
                let ctx = if args.is_empty() { String::new() } else { format!(" ({})", args.join(", ")) };
                self.v.prompts.push(format!(
                    "Skill `{name}` is unavailable; do the `{name}` task yourself{ctx}."
                ));
            }
        }
    }

    fn agent(&mut self, a: &str, f: &Frame) {
        let (name, args, fallback) = self.delegate_call(&a["agent.".len()..], f);

        if self.ev.depth >= MAX_AGENT_DEPTH {
            self.v.warnings.push(format!(
                "skipped sub-agent `{name}`: already {} agents deep (ASPC_AGENT_DEPTH)",
                self.ev.depth
            ));
            return;
        }
        if agent_exists(&name, self.spec, &self.root.given) {
            self.v.agents.push(AgentCall { agent: name, args });
            return;
        }
        if let Some(fb) = fallback {
            self.fallback(fb, f);
            return;
        }
        match self.spec.config.missing_agent.as_deref().unwrap_or("self") {
            "error" => {
                self.v.deny(format!("unknown agent `{name}`"));
                self.v.errors.push(format!("unknown agent `{name}`"));
            }
            "warn" => self.v.warnings.push(format!("skipped missing agent `{name}`")),
            _ => {
                let ctx = if args.is_empty() { String::new() } else { format!(" ({})", args.join(", ")) };
                self.v.prompts.push(format!(
                    "Sub-agent `{name}` is unavailable; perform the `{name}` task yourself{ctx}."
                ));
            }
        }
    }

    // -- conditions ---------------------------------------------------------

    fn condition(&mut self, expr: &str, f: &Frame) -> bool {
        let ors = split_outside_quotes(expr, " or ");
        ors.iter().any(|o| {
            split_outside_quotes(o.trim(), " and ")
                .iter()
                .all(|c| self.clause(c.trim(), f))
        })
    }

    fn clause(&mut self, c: &str, f: &Frame) -> bool {
        if let Some(inner) = c.strip_prefix("not ") {
            return !self.clause(inner.trim(), f);
        }
        if let Some((l, r)) = split_outside_quotes_once(c, " not in ") {
            return !self.in_expr(l.trim(), r.trim(), f);
        }
        if let Some((l, r)) = split_outside_quotes_once(c, " in ") {
            return self.in_expr(l.trim(), r.trim(), f);
        }
        if let Some((l, r)) = split_outside_quotes_once(c, " != ") {
            return self.value(l.trim(), f) != self.value(r.trim(), f);
        }
        for op in [" >= ", " <= ", " < ", " > "] {
            if let Some((l, r)) = split_outside_quotes_once(c, op) {
                let (a, b) = (self.value(l.trim(), f), self.value(r.trim(), f));
                let (Ok(a), Ok(b)) = (a.parse::<i64>(), b.parse::<i64>()) else {
                    return false;
                };
                return match op {
                    " >= " => a >= b,
                    " <= " => a <= b,
                    " < " => a < b,
                    _ => a > b,
                };
            }
        }
        if let Some((l, r)) = split_outside_quotes_once(c, " = ") {
            return self.value(l.trim(), f) == self.value(r.trim(), f);
        }
        if let Some(inner) = c.strip_prefix("exists(").and_then(|s| s.strip_suffix(')')) {
            let target = self.value(inner.trim(), f);
            return self.exists(&target, f);
        }
        match c {
            "installed" => self.ev.installed.unwrap_or_else(|| {
                self.ev.tool.as_deref().is_some_and(|t| tool_installed(t, &self.root.given))
            }),
            "check_fail" => self.check_fail(),
            "violations" => !self.v.violations.is_empty() || !self.file_violations.is_empty(),
            _ => !self.value(c, f).is_empty(),
        }
    }

    fn check_fail(&mut self) -> bool {
        if let Some(cf) = self.check_fail {
            return cf;
        }
        let res = match self.ev.path.as_deref().filter(|p| !p.starts_with('/')) {
            Some(p) => match run_check_paths(self.spec, &self.root.given, &[p.to_string()]) {
                Ok(vs) => {
                    self.file_violations = vs.iter().map(|v| v.render()).collect();
                    !vs.is_empty()
                }
                Err(e) => {
                    self.v.errors.push(format!("check_fail: {e}"));
                    true
                }
            },
            None => false,
        };
        self.check_fail = Some(res);
        res
    }

    /// `exists(x)` is relative to the block's folder and never looks outside the root.
    fn exists(&self, target: &str, f: &Frame) -> bool {
        if target.is_empty() {
            return false;
        }
        let joined = match &f.scope {
            Some(s) if !target.starts_with('/') => format!("{s}/{target}"),
            _ => target.to_string(),
        };
        self.root
            .inside(&joined)
            .is_some_and(|rel| self.root.given.join(rel).exists())
    }

    /// `x in y`:
    /// - `y` is a layer: `x` is matched against the layer's globs (root-relative);
    /// - `y` is a `use ... as y` alias of globs: matched against those globs;
    /// - `y` is a field (`path`, `cmd`, `tool`, `file`) or the rule's parameter:
    ///   containment, or a regex when `x` is `/.../`;
    /// - otherwise `y` is a glob list.
    ///
    /// An empty `x` is never "in" anything.
    fn in_expr(&mut self, l: &str, r: &str, f: &Frame) -> bool {
        let is_field = matches!(r, "path" | "cmd" | "tool" | "file") || f.param.as_deref() == Some(r);
        if is_field {
            let hay = self.value(r, f);
            if l.len() > 2 && l.starts_with('/') && l.ends_with('/') {
                return Regex::new(&l[1..l.len() - 1]).is_ok_and(|re| re.is_match(&hay));
            }
            let needle = self.value(l, f);
            return !needle.is_empty() && hay.contains(&needle);
        }

        let needle = self.value(l, f);
        if needle.is_empty() {
            return false;
        }
        let path_like = !matches!(l, "cmd" | "tool" | "file");

        if let Some(layer) = self.spec.layers.iter().find(|x| x.name == r) {
            let full = self.root_relative(&needle, f);
            return LayerMatcher::new(&layer.globs).is_ok_and(|m| m.matches(&full));
        }
        let globs = match self.spec.aliases.get(r) {
            Some(alias) => parse_glob_list(alias),
            None => parse_glob_list(r),
        };
        let needle = if path_like { self.normalize(&needle) } else { needle };
        let mut positive = false;
        for g in &globs {
            let hit = if path_like {
                path_glob(&g.pattern).is_ok_and(|m| m.is_match(&needle))
            } else {
                loose_glob(&g.pattern, &needle)
            };
            if hit {
                if g.exclude {
                    return false;
                }
                positive = true;
            }
        }
        positive
    }

    fn normalize(&self, p: &str) -> String {
        if p.starts_with('/') {
            return p.to_string();
        }
        paths::to_posix(&paths::clean(Path::new(p)))
    }

    fn root_relative(&self, p: &str, f: &Frame) -> String {
        let p = self.normalize(p);
        match &f.scope {
            Some(s) if !p.starts_with('/') => format!("{s}/{p}"),
            _ => p,
        }
    }

    // -- values -------------------------------------------------------------

    fn field(&self, name: &str, f: &Frame) -> String {
        match name {
            "tool" => self.ev.tool.clone().unwrap_or_default(),
            "cmd" => self.ev.cmd.clone().unwrap_or_default(),
            "path" => f.path.clone(),
            "file" => self.ev.file.clone().unwrap_or_default(),
            _ => String::new(),
        }
    }

    /// A value: a rule call, the parameter, a field, `violations`, or a literal.
    fn value(&mut self, token: &str, f: &Frame) -> String {
        let token = token.trim();
        if let Some((callee, raw_arg)) = parse_rule_call(token)
            && self.spec.rules.contains_key(&callee) {
                let arg = self.arg_expr(&raw_arg, f);
                return self.call_rule(&callee, &arg, f).unwrap_or_default();
            }
        if f.param.as_deref() == Some(token) {
            return f.arg.clone();
        }
        match token {
            "path" | "cmd" | "tool" | "file" => self.field(token, f),
            "violations" => {
                let mut all = self.v.violations.clone();
                all.extend(self.file_violations.iter().filter(|l| !self.v.violations.contains(l)).cloned());
                all.join("\n")
            }
            other => unquote(other),
        }
    }

    /// A rule-call argument: a value, or `<value> + <n>` / `<value> - <n>`.
    fn arg_expr(&mut self, expr: &str, f: &Frame) -> String {
        for (op, sign) in [(" + ", 1i64), (" - ", -1i64)] {
            if let Some((l, r)) = split_outside_quotes_once(expr, op) {
                let a = self.value(l, f);
                let b = self.value(r, f);
                if let (Ok(a), Ok(b)) = (a.parse::<i64>(), b.parse::<i64>()) {
                    return (a + sign * b).to_string();
                }
            }
        }
        if let Some((l, r)) = expr.split_once('+') {
            let (a, b) = (self.value(l, f), self.value(r, f));
            if let (Ok(a), Ok(b)) = (a.parse::<i64>(), b.parse::<i64>()) {
                return (a + b).to_string();
            }
        }
        self.value(expr, f)
    }
}

// ---------------------------------------------------------------------------
// Running `run` commands
// ---------------------------------------------------------------------------

fn tail(text: &str, lines: usize) -> String {
    let all: Vec<&str> = text.lines().collect();
    all[all.len().saturating_sub(lines)..].join("\n")
}

/// Stops a timed-out `run` command and everything it started.
fn kill_tree(child: &mut std::process::Child) {
    #[cfg(unix)]
    {
        // The command leads its own process group (see `exec_runs`), so a
        // negative pid kills it and everything it started. Called directly,
        // not through a `kill` program that might not be on PATH.
        unsafe extern "C" {
            fn kill(pid: i32, sig: i32) -> i32;
        }
        if let Ok(pid) = i32::try_from(child.id()) {
            // SAFETY: kill(2) takes plain integers and touches no memory.
            // ESRCH means the group is already gone, which is fine.
            let err = (unsafe { kill(-pid, 9) } != 0).then(std::io::Error::last_os_error);
            if let Some(e) = err.filter(|e| e.raw_os_error() != Some(3)) {
                eprintln!(
                    "warning: couldn't stop the commands started by pid {pid} ({}); only the command itself is stopped",
                    e
                );
            }
        }
    }
    let _ = child.kill();
}

pub fn exec_runs(verdict: &mut HookVerdict, root: &Path, timeout: Duration) {
    for cmd in verdict.run.clone() {
        let mut command = if cfg!(windows) {
            let mut c = Command::new("cmd");
            c.args(["/C", &cmd]);
            c
        } else {
            let mut c = Command::new("sh");
            c.args(["-c", &cmd]);
            c
        };
        command
            .current_dir(root)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        // Its own process group, so a timeout stops everything it started.
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut command, 0);
        let result = match command.spawn() {
            Err(e) => RunResult { cmd: cmd.clone(), ok: false, status: None, output_tail: format!("could not start: {e}") },
            Ok(mut child) => {
                // Readers hand their text over a channel, so a program left
                // running in the background with the pipes open can't hold
                // the hook's reply past the timeout.
                let (tx, rx) = std::sync::mpsc::channel::<(u8, String)>();
                for (i, pipe) in [
                    child.stdout.take().map(|o| Box::new(o) as Box<dyn Read + Send>),
                    child.stderr.take().map(|e| Box::new(e) as Box<dyn Read + Send>),
                ]
                .into_iter()
                .enumerate()
                {
                    let tx = tx.clone();
                    std::thread::spawn(move || {
                        let mut s = String::new();
                        if let Some(mut p) = pipe {
                            let _ = p.read_to_string(&mut s);
                        }
                        let _ = tx.send((i as u8, s));
                    });
                }
                drop(tx);
                let start = Instant::now();
                let status = loop {
                    match child.try_wait() {
                        Ok(Some(st)) => break Some(st),
                        Ok(None) if start.elapsed() >= timeout => {
                            kill_tree(&mut child);
                            let _ = child.wait();
                            break None;
                        }
                        Ok(None) => std::thread::sleep(Duration::from_millis(50)),
                        Err(_) => break None,
                    }
                };
                // Collect what's there, waiting a moment at most.
                let grace = Instant::now() + Duration::from_millis(500);
                let mut parts = [String::new(), String::new()];
                let mut cut = false;
                for _ in 0..2 {
                    match rx.recv_timeout(grace.saturating_duration_since(Instant::now())) {
                        Ok((i, s)) => parts[usize::from(i)] = s,
                        Err(_) => {
                            cut = true;
                            break;
                        }
                    }
                }
                let mut text = format!("{}{}", parts[0], parts[1]);
                if cut {
                    text.push_str("\n(output cut: a program it started is still writing)");
                }
                match status {
                    Some(st) => RunResult { cmd: cmd.clone(), ok: st.success(), status: st.code(), output_tail: tail(&text, 30) },
                    None => RunResult {
                        cmd: cmd.clone(),
                        ok: false,
                        status: None,
                        output_tail: format!("timed out after {}s\n{}", timeout.as_secs(), tail(&text, 30)),
                    },
                }
            }
        };
        if !result.ok {
            verdict.violations.push(format!("run `{}` failed", result.cmd));
        }
        verdict.ran.push(result);
    }
}

// ---------------------------------------------------------------------------
// Output
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// Picked from the payload's shape (Claude Code's format for Claude Code,
    /// Codex and Z Code payloads).
    Auto,
    Claude,
    Codex,
    ZCode,
    Cline,
    Antigravity,
    OpenCode,
    Aspc,
}

/// Renders the verdict and picks the exit code.
///
/// Claude Code: exit 0 with JSON on stdout. PreToolUse gets
/// `permissionDecision` deny/ask (allow is left to Claude's own permission
/// rules); PostToolUse, Stop and UserPromptSubmit get `decision: block`; any
/// context goes in `additionalContext`. A Stop hook never blocks twice in a row
/// (`stop_hook_active`).
///
/// aspc format: the verdict as JSON, exit 1 when it blocks.
fn resolve_format(format: Format, ev: &HookEvent) -> Format {
    match (format, ev.client) {
        (Format::Auto, Client::ClaudeLike) => Format::Claude,
        (Format::Auto, Client::Cline) => Format::Cline,
        (Format::Auto, Client::Antigravity) => Format::Antigravity,
        (Format::Auto, Client::Flat) => Format::Aspc,
        (f, _) => f,
    }
}

/// Will the tool itself prompt for every reason behind this ask? Only when
/// each came from a `config: ask:` rule that init wrote into the tool's own
/// settings, and those settings still hold it (`native_asks: off` keeps every
/// ask with aspc). OpenCode may not split shell chains, so there only a
/// single command counts.
fn natively_asked(spec: &Spec, verdict: &HookVerdict, ev: &HookEvent, fmt: Format, root: &std::path::Path) -> bool {
    if spec.config.native_asks.as_deref() == Some("off") {
        return false;
    }
    let tool = match fmt {
        Format::Codex => "codex",
        Format::OpenCode => "opencode",
        _ => return false,
    };
    if verdict.other_ask || verdict.config_asks.is_empty() {
        return false;
    }
    if tool == "opencode" && ev.cmd.as_deref().is_some_and(|c| cmd_segments(c).len() > 1) {
        return false;
    }
    // Codex reads its rules at session start; a session older than them
    // won't ask.
    if tool == "codex" && !crate::native::codex_rules_loaded(root, ev.transcript.as_deref()) {
        return false;
    }
    verdict.config_asks.iter().all(|r| crate::native::covers(root, tool, r))
}

/// Tools whose hooks can't ask the user: there an ask needs `aspc approve`.
fn cannot_ask(format: Format) -> bool {
    matches!(format, Format::Codex | Format::Cline | Format::OpenCode)
}

pub fn render(verdict: &HookVerdict, ev: &HookEvent, format: Format) -> (String, u8) {
    let format = resolve_format(format, ev);
    match format {
        Format::Aspc | Format::Auto => {
            let text = serde_json::to_string_pretty(verdict).unwrap_or_default();
            (text, if verdict.blocks() { 1 } else { 0 })
        }
        Format::Cline => (harness::render_cline(verdict, ev), 0),
        Format::Antigravity => (harness::render_antigravity(verdict, ev), 0),
        Format::OpenCode => (harness::render_opencode(verdict, ev), 0),
        Format::Claude | Format::ZCode => render_claude(verdict, ev, true),
        // Codex hooks can't ask the user, so an ask is refused with a note.
        Format::Codex => render_claude(verdict, ev, false),
    }
}

/// Claude Code's hook reply, which Codex and Z Code share. Without `can_ask`
/// (Codex) an ask becomes a deny that says a human has to approve.
fn render_claude(verdict: &HookVerdict, ev: &HookEvent, can_ask: bool) -> (String, u8) {

    let hook_event = ev.client_event.clone().unwrap_or_else(|| match ev.event.as_str() {
        "pre_tool" => "PreToolUse".into(),
        "write" | "read" => "PostToolUse".into(),
        "turn_end" => "Stop".into(),
        other => other.to_string(),
    });
    let ran_any = !verdict.ran.is_empty();
    let context = verdict.context_text(!ran_any);
    let reason = verdict.block_text();
    let mut out = serde_json::Map::new();

    match hook_event.as_str() {
        "PreToolUse" => {
            let mut hso = json!({ "hookEventName": "PreToolUse" });
            let mut decision = if verdict.blocks() { "deny" } else { verdict.decision.as_str() };
            let mut reason = if reason.is_empty() { "aspc".to_string() } else { reason };
            if decision == "ask" && !can_ask {
                decision = "deny";
                reason = harness::ask_as_deny(&reason, verdict.approval.as_deref());
            }
            if decision == "deny" || decision == "ask" {
                hso["permissionDecision"] = json!(decision);
                hso["permissionDecisionReason"] = json!(reason);
            }
            if !context.is_empty() {
                hso["additionalContext"] = json!(context);
            }
            if hso.as_object().is_some_and(|o| o.len() > 1) {
                out.insert("hookSpecificOutput".into(), hso);
            }
        }
        "Stop" | "SubagentStop" => {
            if verdict.blocks() && !ev.stop_hook_active {
                out.insert("decision".into(), json!("block"));
                out.insert("reason".into(), json!(reason));
            } else if !context.is_empty() || verdict.blocks() {
                let msg = if verdict.blocks() { reason } else { context };
                out.insert("systemMessage".into(), json!(msg));
            }
        }
        _ => {
            if verdict.blocks() {
                out.insert("decision".into(), json!("block"));
                out.insert("reason".into(), json!(reason));
            }
            if !context.is_empty() {
                out.insert(
                    "hookSpecificOutput".into(),
                    json!({ "hookEventName": hook_event, "additionalContext": context }),
                );
            }
        }
    }
    let text = if out.is_empty() { String::new() } else { Value::Object(out).to_string() };
    (text, 0)
}

/// Evaluates one event and settles its ask: passed to the tool's own prompt,
/// spent from an `aspc approve`, or left with a code to approve.
fn decide(spec: &Spec, ev: &HookEvent, root: &RootPaths, fmt: Format) -> HookVerdict {
    let mut verdict = eval_hook(spec, ev, root);
    // A call that changes several files (a Codex patch) is checked for each.
    for (i, extra) in ev.extra_paths.iter().enumerate() {
        let (file, replaced) = ev.extra_edits.get(i).cloned().unwrap_or((None, None));
        let one = HookEvent {
            path: Some(extra.clone()),
            extra_paths: Vec::new(),
            extra_edits: Vec::new(),
            file,
            replaced,
            ..ev.clone()
        };
        verdict.merge(eval_hook(spec, &one, root));
    }
    // Asks that init copied into the tool's own permission settings pass
    // through here, so the tool shows its own approval prompt.
    if ev.event == "pre_tool" && verdict.decision == "ask" && natively_asked(spec, &verdict, ev, fmt, &root.given) {
        verdict.decision = "allow".into();
        verdict.reasons.clear();
    }
    // Any other ask, where the tool can't ask, waits for `aspc approve <code>`.
    if ev.event == "pre_tool" && verdict.decision == "ask" && cannot_ask(fmt) {
        let code = crate::approve::code_for(ev);
        if crate::approve::take(&root.given, &code) {
            verdict.decision = "allow".into();
            verdict.reasons.clear();
            verdict.inject.push(format!("The user approved this action with `aspc approve {code}`."));
        } else {
            verdict.approval = Some(code);
        }
    }
    verdict
}

/// Reads stdin, evaluates, optionally runs `run` commands, renders.
pub fn run_hook(
    spec: &Spec,
    cli_event: &str,
    input: &str,
    root: &RootPaths,
    format: Format,
    exec_run: Option<Duration>,
) -> Result<(String, u8), String> {
    let ev = HookEvent::from_json(input, cli_event, root)?;
    let fmt = resolve_format(format, &ev);
    let finishing = ev.client == Client::Cline && ev.event == "turn_end" && ev.client_event.as_deref() == Some("PreToolUse");
    let mut before = None;
    if finishing {
        // Cline finishes a task with a tool call (`attempt_completion`), which
        // is checked twice: first as a tool call, so `pre_tool` asks and
        // denies apply to it like any other, then as the end of the turn.
        // A refusal here is final and doesn't use up the one send-back.
        let pre = HookEvent { event: "pre_tool".into(), stop_hook_active: false, ..ev.clone() };
        let mut v = decide(spec, &pre, root, fmt);
        if v.blocks() || v.decision == "ask" {
            if let Some(timeout) = exec_run
                && v.decision != "deny" {
                    exec_runs(&mut v, &root.given, timeout);
                }
            return Ok(render(&v, &pre, format));
        }
        before = Some(v);
    }
    let mut verdict = decide(spec, &ev, root, fmt);
    if let Some(v) = before {
        verdict.merge(v);
    }
    if let Some(timeout) = exec_run
        && !verdict.decision.eq("deny") {
            exec_runs(&mut verdict, &root.given, timeout);
        }
    // Cline: block finishing a task once in a row, as Stop does elsewhere.
    // After the `run` commands, so a failing one counts too.
    if finishing
        && let Err(e) = harness::cline_mark_stop(&root.given, &ev, verdict.blocks()) {
            // Without the marker every finish would be sent back, forever.
            let mut open: Vec<String> =
                verdict.violations.drain(..).chain(verdict.errors.drain(..)).chain(verdict.reasons.drain(..)).collect();
            open.dedup();
            verdict.decision = "allow".into();
            verdict.warnings.push(format!("couldn't save the Cline finish marker ({e}); letting this finish through"));
            if !open.is_empty() {
                verdict.inject.push(format!("aspc couldn't hold this finish, but these are still open:\n{}", open.join("\n")));
            }
        }
    Ok(render(&verdict, &ev, format))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::{parse_spec, validate_spec};

    fn root() -> (RootPaths, std::path::PathBuf) {
        let d = std::env::temp_dir().join(format!("aspc-hook-{}-{}", std::process::id(), rand_suffix()));
        std::fs::create_dir_all(&d).unwrap();
        (RootPaths::new(&d), d)
    }

    fn rand_suffix() -> u128 {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
    }

    fn spec(src: &str) -> Spec {
        let s = parse_spec(src, "repo.aspc").unwrap();
        validate_spec(&s).unwrap();
        s
    }

    fn claude(event: &str, tool: &str, input: Value) -> String {
        json!({ "hook_event_name": event, "tool_name": tool, "tool_input": input }).to_string()
    }

    #[test]
    fn deny_after_check_fail_names_the_broken_rules() {
        let (r, d) = root();
        std::fs::create_dir_all(d.join("src/f")).unwrap();
        // An unclosed `(` in a pattern must not swallow the `->` fix.
        std::fs::write(d.join("src/f/A.tsx"), "export const A = () => fetch(\"/x\");\n").unwrap();
        let s = spec("layer f src/f/**:\n  !ast <button, fetch( -> ui/Button\non write:\n  if check_fail:\n    deny\n");
        let ev = HookEvent::from_json(&claude("PostToolUse", "Write", json!({"file_path": "src/f/A.tsx"})), "write", &r).unwrap();
        let v = eval_hook(&s, &ev, &r);
        assert!(v.blocks());
        let reason = v.reasons.join("\n");
        assert!(reason.contains("aspc rules broken in `src/f/A.tsx`"), "{reason}");
        assert!(reason.contains("!ast fetch( -> use ui/Button"), "{reason}");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn long_violation_lists_are_capped() {
        let lines: Vec<String> = (0..25).map(|i| format!("v{i}")).collect();
        let out = cap_lines(&lines);
        assert_eq!(out.lines().count(), MAX_LINES + 1);
        assert!(out.ends_with("... and 5 more (`aspc check` lists them all)"));
        assert_eq!(cap_lines(&lines[..3]), "v0\nv1\nv2");
    }

    #[test]
    fn skill_actions() {
        let (r, d) = root();
        let ev = HookEvent::from_json(&claude("PostToolUse", "Write", json!({"file_path": "src/a.ts"})), "write", &r).unwrap();

        // Listed in config: the agent is told to use it, with arguments.
        let s = spec("config:\n  skills: release-notes\non write:\n  skill.release-notes(\"draft\", path)\n");
        let v = eval_hook(&s, &ev, &r);
        assert_eq!(v.skills.len(), 1);
        assert_eq!(v.skills[0].args, vec!["draft", "src/a.ts"]);
        assert!(v.context_text(false).contains("Use the `release-notes` skill: draft, src/a.ts"));

        // A SKILL.md in the project counts too.
        std::fs::create_dir_all(d.join(".claude/skills/pdf")).unwrap();
        std::fs::write(d.join(".claude/skills/pdf/SKILL.md"), "---\nname: pdf\n---\n").unwrap();
        let s = spec("on write:\n  skill.pdf\n");
        assert!(eval_hook(&s, &ev, &r).context_text(false).contains("Use the `pdf` skill."));

        // Missing: default asks the agent to do the task itself.
        let s = spec("on write:\n  skill.nope-xyz\n");
        let v = eval_hook(&s, &ev, &r);
        assert!(v.skills.is_empty());
        assert!(v.prompts[0].contains("do the `nope-xyz` task yourself"));

        // Missing with a fallback runs the fallback; `error` blocks.
        let s = spec("on write:\n  skill.nope-xyz or prompt \"fallback\"\n");
        assert_eq!(eval_hook(&s, &ev, &r).prompts, vec!["fallback"]);
        let s = spec("config:\n  missing_skill: error\non write:\n  skill.nope-xyz\n");
        assert!(eval_hook(&s, &ev, &r).blocks());

        // Names can't climb out of the skills folder.
        assert!(!skill_file_exists("../pdf", &d));
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn claude_payload_and_permissions() {
        let (r, d) = root();
        let s = spec("config:\n  ask: \"Bash(git push:*)\"\n  deny: \"Read(**/.env*)\", \"Write(**/*.aspc)\"\n");
        let ev = HookEvent::from_json(&claude("PreToolUse", "Bash", json!({"command": "cd x && git push origin main"})), "pre_tool", &r).unwrap();
        assert_eq!(eval_hook(&s, &ev, &r).decision, "ask");
        let ev = HookEvent::from_json(&claude("PreToolUse", "Bash", json!({"command": "git pushx"})), "pre_tool", &r).unwrap();
        assert_eq!(eval_hook(&s, &ev, &r).decision, "allow");
        let ev = HookEvent::from_json(&claude("PreToolUse", "Read", json!({"file_path": "config/.env.local"})), "pre_tool", &r).unwrap();
        assert_eq!(eval_hook(&s, &ev, &r).decision, "deny");
        let ev = HookEvent::from_json(&claude("PreToolUse", "Grep", json!({"path": ".env"})), "pre_tool", &r).unwrap();
        assert_eq!(eval_hook(&s, &ev, &r).decision, "deny");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn claude_output_shapes() {
        let (r, d) = root();
        let s = spec("on pre_tool:\n  if path in secrets/**: deny\n");
        let ev = HookEvent::from_json(&claude("PreToolUse", "Read", json!({"file_path": "./secrets/k"})), "pre_tool", &r).unwrap();
        let v = eval_hook(&s, &ev, &r);
        let (out, code) = render(&v, &ev, Format::Auto);
        assert_eq!(code, 0);
        let j: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(j["hookSpecificOutput"]["permissionDecision"], "deny");
        let ev = HookEvent::from_json(&claude("PreToolUse", "Read", json!({"file_path": "src/x"})), "pre_tool", &r).unwrap();
        let (out, _) = render(&eval_hook(&s, &ev, &r), &ev, Format::Auto);
        assert_eq!(out, "", "allow leaves the decision to Claude");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn absolute_paths_are_normalized() {
        let (r, d) = root();
        let s = spec("rule classify(p) max 4:\n  if p in src-tauri/**: return native\n  else: return app\non write:\n  if classify(path) = native: prompt native\n");
        let abs = format!("{}/src-tauri/a.rs", d.display());
        let ev = HookEvent::from_json(&claude("PostToolUse", "Write", json!({"file_path": abs})), "write", &r).unwrap();
        assert_eq!(ev.path.as_deref(), Some("src-tauri/a.rs"));
        assert_eq!(eval_hook(&s, &ev, &r).prompts, vec!["native"]);
        let outside = HookEvent::from_json(&claude("PostToolUse", "Write", json!({"file_path": "../src-tauri/a.rs"})), "write", &r).unwrap();
        assert!(eval_hook(&s, &outside, &r).prompts.is_empty());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn bad_json_is_an_error_and_depth_comes_from_env() {
        let (r, d) = root();
        assert!(HookEvent::from_json("{not json", "pre_tool", &r).is_err());
        assert!(HookEvent::from_json("[]", "pre_tool", &r).is_err());
        let ev = HookEvent::from_json("{\"depth\": 3}", "pre_tool", &r).unwrap();
        assert_eq!(ev.depth, 0);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn nested_if_and_exit_scope() {
        let (r, d) = root();
        let s = spec("on pre_tool:\n  if tool = Read:\n    if path in secret/**:\n      deny\n  exit\non pre_tool:\n  prompt second block runs\n");
        let ev = HookEvent::from_json(&claude("PreToolUse", "Read", json!({"file_path": "src/a"})), "pre_tool", &r).unwrap();
        let v = eval_hook(&s, &ev, &r);
        assert_eq!(v.decision, "allow");
        assert_eq!(v.prompts, vec!["second block runs"]);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn in_operator_semantics() {
        let (r, d) = root();
        let s = spec("use src/** as app\non pre_tool:\n  if path in src/main.rs: deny\n  if path in app: prompt in-app\n  if path in src/*.ts: prompt shallow\n");
        let bash = HookEvent::from_json(&claude("PreToolUse", "Bash", json!({"command": "ls"})), "pre_tool", &r).unwrap();
        let v = eval_hook(&s, &bash, &r);
        assert_eq!(v.decision, "allow");
        assert!(v.prompts.is_empty());
        let main = HookEvent::from_json(&claude("PreToolUse", "Read", json!({"file_path": "main.rs"})), "pre_tool", &r).unwrap();
        assert_eq!(eval_hook(&s, &main, &r).decision, "allow");
        let deep = HookEvent::from_json(&claude("PreToolUse", "Read", json!({"file_path": "src/deep/x.ts"})), "pre_tool", &r).unwrap();
        assert_eq!(eval_hook(&s, &deep, &r).prompts, vec!["in-app"]);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn recursion_returns_values() {
        let (r, d) = root();
        let s = spec("rule count(n) max 10:\n  if n < 3: return count(n + 1)\n  else: return n\non pre_tool:\n  if count(0) = 3: prompt three\n");
        let ev = HookEvent::from_json("{}", "pre_tool", &r).unwrap();
        assert_eq!(eval_hook(&s, &ev, &r).prompts, vec!["three"]);
        let s = spec("rule loop(n) max 2:\n  return loop(n)\non pre_tool:\n  loop(1)\n");
        let v = eval_hook(&s, &ev, &r);
        assert!(v.warnings.iter().any(|w| w.contains("max depth")));
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn guard_protects_specs() {
        let (r, d) = root();
        let s = spec("");
        let ev = HookEvent::from_json(&claude("PreToolUse", "Edit", json!({"file_path": "sub/repo.aspc"})), "pre_tool", &r).unwrap();
        if !architect_mode() {
            assert_eq!(eval_hook(&s, &ev, &r).decision, "deny");
        }
        let ev = HookEvent::from_json(&claude("PreToolUse", "Bash", json!({"command": "git commit --no-verify"})), "pre_tool", &r).unwrap();
        if !architect_mode() {
            assert_eq!(eval_hook(&s, &ev, &r).decision, "ask");
        }
        // Adding an `aspc-allow` asks; keeping one that is already there doesn't.
        let edit = |old: &str, new: &str| {
            HookEvent::from_json(
                &claude("PreToolUse", "Edit", json!({"file_path": "src/a.ts", "old_string": old, "new_string": new})),
                "pre_tool",
                &r,
            )
            .unwrap()
        };
        if !architect_mode() {
            assert_eq!(eval_hook(&s, &edit("x", "// aspc-allow raw: why\nx"), &r).decision, "ask");
        }
        assert_ne!(eval_hook(&s, &edit("// aspc-allow raw: why\nx", "// aspc-allow raw: why\ny"), &r).decision, "ask");
        // Recording a baseline accepts every break, so it asks; pruning doesn't.
        let bash = |c: &str| HookEvent::from_json(&claude("PreToolUse", "Bash", json!({"command": c})), "pre_tool", &r).unwrap();
        if !architect_mode() {
            assert_eq!(eval_hook(&s, &bash("aspc baseline"), &r).decision, "ask");
        }
        assert_ne!(eval_hook(&s, &bash("aspc baseline --prune"), &r).decision, "ask");
        // `baseline` as an option's value is no baseline run.
        assert_ne!(eval_hook(&s, &bash("aspc check --root baseline"), &r).decision, "ask");
        if !architect_mode() {
            for cmd in [
                "aspc --color always baseline",
                "aspc --color=never baseline",
                "aspc --spec repo.aspc baseline",
                "./bin/aspc  baseline",
                "aspc baseline; echo --prune",
                "sh -c 'aspc baseline'",
                "bash -lc \"cd sub && aspc baseline\"",
                "eval aspc baseline",
                "aspc --color always baseline # --prune",
                "# don't prune\naspc baseline",
                "env -u aspc aspc baseline",
                "env -S 'aspc baseline'",
                "cmd /c \"echo # & aspc baseline\"",
                "echo $'it\\'s'; aspc baseline",
                "cat <<EOF\ndon't\nEOF\naspc baseline",
                "python3 -c 'import os; os.system(\"aspc baseline\")'",
                "fish -c 'aspc baseline'",
                "node -e \"require('child_process').execSync('aspc approve 0123abcd')\"",
                "ruby -e 'system(%q(aspc init))'",
                "aspc baseline --prune; python3 -c 'import os; os.system(\"aspc baseline\")'",
                "aspc baseline --prune && aspc baseline",
                "cmd /c \"aspc >nul baseline\"",
                "cmd /k aspc 2>nul baseline",
                "aspc {fd}>/dev/null baseline",
                "eval aspc baseline --prune; python3 -c 'import os; os.system(\"aspc baseline\")'",
                "as''pc baseline --prune; python3 -c 'import os; os.system(\"aspc baseline\")'",
                "cmd /c \"aspc >nul init\"",
                "cmd /k aspc >nul init",
                "ruby -e '%x{aspc baseline}'",
                "perl -e 'system qq<aspc baseline>'",
                "perl -e 'qx[aspc init]'",
                "aspc baseline >--prune",
                "if true; then aspc init; fi",
                "while read x; do as''pc baseline; done",
            ] {
                assert_eq!(eval_hook(&s, &bash(cmd), &r).decision, "ask", "{cmd}");
            }
            // Many `aspc` words stay quick to read.
            let long = "aspc approve ".repeat(20_000);
            let roots = "aspc --root ".repeat(20_000);
            assert_ne!(eval_hook(&s, &bash(&format!("echo {roots}")), &r).decision, "deny");
            let started = std::time::Instant::now();
            assert_eq!(eval_hook(&s, &bash(&format!("echo {long}")), &r).decision, "ask");
            assert_eq!(eval_hook(&s, &bash(&format!("python3 -c '{} --prune'", "aspc baseline ".repeat(20_000))), &r).decision, "allow");
            assert!(started.elapsed() < Duration::from_secs(5), "{:?}", started.elapsed());
            // Words that only print `aspc approve` are asked about, not refused.
            assert_eq!(eval_hook(&s, &bash("sh -c 'echo aspc approve 0123abcd'"), &r).decision, "ask");
        }
        assert_ne!(eval_hook(&s, &bash("aspc --color never baseline --prune"), &r).decision, "ask");
        for cmd in ["aspc baseline '--prune'", "aspc baseline \"--prune\"", "aspc 'baseline' '--prune'"] {
            assert_ne!(eval_hook(&s, &bash(cmd), &r).decision, "ask", "{cmd}");
        }
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn command_guard_distinguishes_invocations_from_mentions() {
        if architect_mode() {
            return;
        }
        let (r, d) = root();
        let s = spec("");
        for (command, decision, reason) in [
            ("env -- aspc approve", "deny", "only the user approves"),
            ("printf '%s\\n' 'aspc approve'", "ask", "command may run `aspc approve`"),
            ("command aspc init", "ask", "`aspc init` rewrites hook and permission settings"),
            ("printf '%s\\n' 'aspc init'", "ask", "command may run `aspc init`"),
            ("aspc --color=never baseline", "ask", "`aspc baseline` accepts every current rule break"),
            ("printf '%s\\n' 'aspc --color never baseline'", "ask", "command may run `aspc baseline`"),
            ("aspc baseline --prune; aspc check", "allow", ""),
            ("aspc --root baseline check", "allow", ""),
            ("my-aspc approve", "allow", ""),
        ] {
            let payload = claude("PreToolUse", "Bash", json!({"command": command}));
            let ev = HookEvent::from_json(&payload, "pre_tool", &r).unwrap();
            let verdict = eval_hook(&s, &ev, &r);
            assert_eq!(verdict.decision, decision, "{command}: {:?}", verdict.reasons);
            if reason.is_empty() {
                assert!(verdict.reasons.is_empty(), "{command}: {:?}", verdict.reasons);
            } else {
                assert!(verdict.reasons.iter().any(|r| r.starts_with(reason)), "{command}: {:?}", verdict.reasons);
            }
        }
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn exec_run_reports_failures() {
        let (r, d) = root();
        let s = spec("cmds:\n  bad: \"echo boom; exit 3\"\non write:\n  run bad\n");
        let input = claude("PostToolUse", "Write", json!({"file_path": "a.txt"}));
        let (out, code) = run_hook(&s, "write", &input, &r, Format::Auto, Some(Duration::from_secs(10))).unwrap();
        assert_eq!(code, 0);
        let j: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(j["decision"], "block");
        assert!(j["reason"].as_str().unwrap().contains("boom"));
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn turn_end_check_blocks_until_clean() {
        let (r, d) = root();
        std::fs::create_dir_all(d.join("src")).unwrap();
        std::fs::write(d.join("src/a.ts"), "// fine\nTODO\n").unwrap();
        let s = spec("layer app src/**:\n  !regex TODO -> an issue link\non turn_end:\n  check\n");
        let input = json!({"hook_event_name": "Stop", "stop_hook_active": false}).to_string();
        let (out, code) = run_hook(&s, "turn_end", &input, &r, Format::Auto, None).unwrap();
        assert_eq!(code, 0);
        let j: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(j["decision"], "block");
        assert!(j["reason"].as_str().unwrap().contains("src/a.ts:2 [app] !regex TODO"));
        std::fs::write(d.join("src/a.ts"), "// fine\n").unwrap();
        let (out, _) = run_hook(&s, "turn_end", &input, &r, Format::Auto, None).unwrap();
        assert_eq!(out, "");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn stop_hook_does_not_loop() {
        let (r, d) = root();
        let s = spec("on turn_end:\n  deny\n");
        let input = json!({"hook_event_name": "Stop", "stop_hook_active": true}).to_string();
        let (out, _) = run_hook(&s, "turn_end", &input, &r, Format::Auto, None).unwrap();
        assert!(!out.contains("\"block\""));
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn codex_patch_checks_every_file_and_cannot_ask() {
        let (r, d) = root();
        let s = spec("config:\n  ask: \"Bash(npm install:*)\"\n");
        let patch = "*** Begin Patch\n*** Update File: src/a.ts\n@@\n-a\n+b\n*** Add File: specs/extra.aspc\n+layer x **:\n*** End Patch";
        let ev = HookEvent::from_json(&claude("PreToolUse", "apply_patch", json!({"command": patch})), "pre_tool", &r).unwrap();
        assert_eq!(ev.tool.as_deref(), Some("Edit"));
        assert_eq!(ev.path.as_deref(), Some("src/a.ts"));
        assert_eq!(ev.extra_paths, vec!["specs/extra.aspc".to_string()]);
        assert!(ev.cmd.is_none(), "the patch isn't a shell command");
        if !architect_mode() {
            let (out, _) = run_hook(&s, "pre_tool", &claude("PreToolUse", "apply_patch", json!({"command": patch})), &r, Format::Codex, None).unwrap();
            let j: Value = serde_json::from_str(&out).unwrap();
            assert_eq!(j["hookSpecificOutput"]["permissionDecision"], "deny");
            assert!(out.contains("specs/extra.aspc"));
        }
        // Codex has no "ask": it is refused with a code the user approves.
        let input = claude("PreToolUse", "Bash", json!({"command": "npm install left-pad"}));
        let (out, _) = run_hook(&s, "pre_tool", &input, &r, Format::Codex, None).unwrap();
        let j: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(j["hookSpecificOutput"]["permissionDecision"], "deny");
        let code = crate::approve::code_for(&HookEvent::from_json(&input, "pre_tool", &r).unwrap());
        assert!(out.contains(&format!("aspc approve {code}")), "{out}");
        // Once the user approves, the same action goes through once.
        crate::approve::add(&r.given, &code).unwrap();
        let (out, _) = run_hook(&s, "pre_tool", &input, &r, Format::Codex, None).unwrap();
        assert!(!out.contains("permissionDecision"), "{out}");
        let (out, _) = run_hook(&s, "pre_tool", &input, &r, Format::Codex, None).unwrap();
        assert!(out.contains("\"deny\""), "an approval is used once");
        let (out, _) = run_hook(&s, "pre_tool", &input, &r, Format::ZCode, None).unwrap();
        assert!(out.contains("\"ask\""), "Z Code can ask");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn asks_in_the_tools_own_settings_use_the_tools_prompt() {
        let (r, d) = root();
        let s = spec("config:\n  ask: \"Bash(npm install:*)\"\n");
        crate::native::write_native(&r.given, "MARK", &s.config.ask, &[], true, true).unwrap();
        let input = claude("PreToolUse", "Bash", json!({"command": "npm install left-pad"}));
        // A Codex session that started before init hasn't loaded the rules.
        let (out, _) = run_hook(&s, "pre_tool", &input, &r, Format::Codex, None).unwrap();
        assert!(out.contains("aspc approve"), "{out}");
        // One that started after does, so its own prompt handles the ask.
        std::thread::sleep(std::time::Duration::from_millis(20));
        let transcript = r.given.join("session.jsonl");
        std::fs::write(&transcript, "").unwrap();
        let mut fresh: Value = serde_json::from_str(&input).unwrap();
        fresh["transcript_path"] = json!(transcript.to_str().unwrap());
        let (out, _) = run_hook(&s, "pre_tool", &fresh.to_string(), &r, Format::Codex, None).unwrap();
        // Without a creation time on this file system, the fallback stays.
        if std::fs::metadata(&transcript).unwrap().created().is_ok() {
            assert!(!out.contains("permissionDecision"), "{out}");
        } else {
            assert!(out.contains("aspc approve"), "{out}");
        }
        let (out, _) = run_hook(&s, "pre_tool", &input, &r, Format::OpenCode, None).unwrap();
        assert!(!out.contains("block"), "{out}");
        // OpenCode may not split a chain, so a chained command still needs a code.
        let chained = claude("PreToolUse", "Bash", json!({"command": "cd web && npm install x"}));
        let (out, _) = run_hook(&s, "pre_tool", &chained, &r, Format::OpenCode, None).unwrap();
        assert!(out.contains("aspc approve"), "{out}");
        // Cline has no permission settings: still a code.
        let (out, _) = run_hook(&s, "pre_tool", &input, &r, Format::Cline, None).unwrap();
        assert!(out.contains("aspc approve"), "{out}");
        // An ask the settings can't express still needs a code in Codex.
        let base = claude("PreToolUse", "Bash", json!({"command": "aspc baseline"}));
        let (out, _) = run_hook(&s, "pre_tool", &base, &r, Format::Codex, None).unwrap();
        assert!(out.contains("aspc approve"), "{out}");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn cline_payloads_and_replies() {
        let (r, d) = root();
        let s = spec("config:\n  deny: \"Bash(rm -rf:*)\"\non write:\n  prompt \"keep files small\"\n");
        let pre = json!({"hookName": "PreToolUse", "workspaceRoots": ["/w"],
            "preToolUse": {"tool": "execute_command", "parameters": {"command": "rm -rf build"}}}).to_string();
        let (out, code) = run_hook(&s, "pre_tool", &pre, &r, Format::Auto, None).unwrap();
        assert_eq!(code, 0);
        let j: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(j["cancel"], true);
        assert!(j["errorMessage"].as_str().unwrap().contains("rm -rf"));
        // After a write, feedback goes into the context and nothing is cancelled.
        let post = json!({"hookName": "PostToolUse",
            "postToolUse": {"tool": "replace_in_file", "parameters": {"path": "src/a.ts",
                "diff": "------- SEARCH\na\n=======\nb\n+++++++ REPLACE"}, "success": true}}).to_string();
        let ev = HookEvent::from_json(&post, "post_tool", &r).unwrap();
        assert_eq!((ev.event.as_str(), ev.tool.as_deref(), ev.file.as_deref()), ("write", Some("Edit"), Some("b")));
        let (out, _) = run_hook(&s, "post_tool", &post, &r, Format::Cline, None).unwrap();
        let j: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(j["cancel"], false);
        assert!(j["contextModification"].as_str().unwrap().contains("keep files small"));
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn agents_cannot_approve_themselves() {
        let (r, d) = root();
        let s = spec("");
        for cmd in [
            "aspc approve 1a2b3c4d",
            "echo 1a2b3c4d 0 >> .aspc/approvals",
            "aspc >/dev/null approve 1a2b3c4d",
            "aspc >'x;y' approve 1a2b3c4d",
            "aspc 2>'a&b' approve 1a2b3c4d",
        ] {
            let input = claude("PreToolUse", "Bash", json!({"command": cmd}));
            let (out, _) = run_hook(&s, "pre_tool", &input, &r, Format::Claude, None).unwrap();
            if !architect_mode() {
                assert!(out.contains("\"deny\""), "{cmd}: {out}");
            }
        }
        // `aspc init` is a human's step too: the hook asks.
        for cmd in ["aspc init", "aspc >/dev/null init", "aspc >'x;y' init", "aspc --spec 'a;b' init"] {
            let input = claude("PreToolUse", "Bash", json!({"command": cmd}));
            let (out, _) = run_hook(&s, "pre_tool", &input, &r, Format::Claude, None).unwrap();
            if !architect_mode() {
                assert!(out.contains("\"ask\""), "{cmd}: {out}");
            }
        }
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn cline_is_sent_back_once_when_finishing_with_rule_breaks() {
        let (r, d) = root();
        std::fs::create_dir_all(d.join("src")).unwrap();
        std::fs::write(d.join("src/a.ts"), "TODO\n").unwrap();
        let s = spec("layer app src/**:\n  !regex TODO -> an issue link\non turn_end:\n  check\n");
        let finish = json!({"hookName": "PreToolUse", "taskId": "t1",
            "preToolUse": {"tool": "attempt_completion", "parameters": {"result": "done"}}}).to_string();
        let (out, _) = run_hook(&s, "pre_tool", &finish, &r, Format::Cline, None).unwrap();
        let j: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(j["cancel"], true, "{out}");
        assert!(j["errorMessage"].as_str().unwrap().contains("!regex TODO"));
        // Straight away again: let it finish, as Stop does elsewhere.
        let (out, _) = run_hook(&s, "pre_tool", &finish, &r, Format::Cline, None).unwrap();
        let j: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(j["cancel"], false, "{out}");
        // Any other tool call in between resets it.
        let other = json!({"hookName": "PreToolUse", "taskId": "t1",
            "preToolUse": {"tool": "read_file", "parameters": {"path": "src/a.ts"}}}).to_string();
        run_hook(&s, "pre_tool", &other, &r, Format::Cline, None).unwrap();
        let (out, _) = run_hook(&s, "pre_tool", &finish, &r, Format::Cline, None).unwrap();
        assert!(out.contains("\"cancel\":true"), "{out}");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn cline_tasks_keep_their_own_send_back() {
        let (r, d) = root();
        std::fs::create_dir_all(d.join("src")).unwrap();
        std::fs::write(d.join("src/a.ts"), "TODO\n").unwrap();
        let s = spec("layer app src/**:\n  !regex TODO -> an issue link\non turn_end:\n  check\n");
        let finish = |t: &str| {
            json!({"hookName": "PreToolUse", "taskId": t,
                "preToolUse": {"tool": "attempt_completion", "parameters": {"result": "done"}}})
            .to_string()
        };
        let other = |t: &str| {
            json!({"hookName": "PreToolUse", "taskId": t,
                "preToolUse": {"tool": "read_file", "parameters": {"path": "src/a.ts"}}})
            .to_string()
        };
        let cancels = |input: &str| run_hook(&s, "pre_tool", input, &r, Format::Cline, None).unwrap().0.contains("\"cancel\":true");
        assert!(cancels(&finish("t1")));
        // Another task's calls don't touch t1's marker, and t2 isn't waived.
        assert!(!cancels(&other("t2")));
        assert!(cancels(&finish("t2")));
        assert!(!cancels(&finish("t1")), "t1 was already sent back once");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn cline_send_back_counts_failing_runs() {
        let (r, d) = root();
        let s = spec("cmds:\n  bad: \"exit 1\"\non turn_end:\n  run bad\n");
        let finish = json!({"hookName": "PreToolUse", "taskId": "t1",
            "preToolUse": {"tool": "attempt_completion", "parameters": {"result": "done"}}}).to_string();
        let t = Some(Duration::from_secs(10));
        let (out, _) = run_hook(&s, "pre_tool", &finish, &r, Format::Cline, t).unwrap();
        assert!(out.contains("\"cancel\":true"), "{out}");
        let (out, _) = run_hook(&s, "pre_tool", &finish, &r, Format::Cline, t).unwrap();
        assert!(out.contains("\"cancel\":false"), "sent back once only: {out}");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn cline_finishing_gets_pre_tool_rules_first() {
        let (r, d) = root();
        std::fs::create_dir_all(d.join("src")).unwrap();
        std::fs::write(d.join("src/a.ts"), "TODO\n").unwrap();
        let src = "layer app src/**:\n  !regex TODO -> an issue link\non pre_tool:\n  if tool = attempt_completion:\n    prompt \"run the release checklist first\"\n    deny\non turn_end:\n  check\n";
        let s = spec(src);
        let finish = json!({"hookName": "PreToolUse", "taskId": "t1",
            "preToolUse": {"tool": "attempt_completion", "parameters": {"result": "done"}}}).to_string();
        // The pre_tool deny holds every time; it isn't a once-only send-back.
        for _ in 0..3 {
            let (out, _) = run_hook(&s, "pre_tool", &finish, &r, Format::Cline, None).unwrap();
            let j: Value = serde_json::from_str(&out).unwrap();
            assert_eq!(j["cancel"], true, "{out}");
            assert!(out.contains("release checklist"), "{out}");
        }
        // Without the deny, the end-of-turn check still sends it back once.
        let s = spec("layer app src/**:\n  !regex TODO -> an issue link\non turn_end:\n  check\n");
        let (out, _) = run_hook(&s, "pre_tool", &finish, &r, Format::Cline, None).unwrap();
        assert!(out.contains("!regex TODO"), "{out}");
        let (out, _) = run_hook(&s, "pre_tool", &finish, &r, Format::Cline, None).unwrap();
        assert!(out.contains("\"cancel\":false"), "{out}");
        // An ask on finishing waits for `aspc approve`, like any Cline ask.
        let s = spec("config:\n  ask: attempt_completion\n");
        let (out, _) = run_hook(&s, "pre_tool", &finish, &r, Format::Cline, None).unwrap();
        assert!(out.contains("\"cancel\":true") && out.contains("aspc approve"), "{out}");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn native_asks_off_keeps_the_ask_with_aspc() {
        let (r, d) = root();
        let s = spec("config:\n  ask: \"Bash(npm install:*)\"\n  native_asks: off\n");
        crate::native::write_native(&r.given, "MARK", &s.config.ask, &[], true, true).unwrap();
        let input = claude("PreToolUse", "Bash", json!({"command": "npm install left-pad"}));
        let (out, _) = run_hook(&s, "pre_tool", &input, &r, Format::Codex, None).unwrap();
        assert!(out.contains("aspc approve"), "{out}");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn edited_tool_settings_no_longer_count_as_asking() {
        let (r, d) = root();
        let s = spec("config:\n  ask: \"Bash(npm install:*)\"\n");
        crate::native::write_native(&r.given, "MARK", &s.config.ask, &[], true, true).unwrap();
        let input = claude("PreToolUse", "Bash", json!({"command": "npm install left-pad"}));
        // Someone emptied Codex's rules file after init: aspc asks again.
        std::fs::write(d.join(crate::native::CODEX_RULES), "# MARK\n").unwrap();
        let (out, _) = run_hook(&s, "pre_tool", &input, &r, Format::Codex, None).unwrap();
        assert!(out.contains("aspc approve"), "{out}");
        // An allow added after aspc's entry in OpenCode wins there, so aspc asks.
        let path = d.join("opencode.json");
        let mut cfg: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        cfg["permissions"].as_array_mut().unwrap().push(json!({"action": "shell", "resource": "*", "effect": "allow"}));
        std::fs::write(&path, cfg.to_string()).unwrap();
        let (out, _) = run_hook(&s, "pre_tool", &input, &r, Format::OpenCode, None).unwrap();
        assert!(out.contains("aspc approve"), "{out}");
        let _ = std::fs::remove_dir_all(d);
    }

    #[cfg(unix)]
    #[test]
    fn run_timeout_stops_background_children_too() {
        let (r, d) = root();
        let s = spec("cmds:\n  slow: \"sleep 20 & echo $! > child.pid; wait\"\non write:\n  run slow\n");
        let input = claude("PostToolUse", "Write", json!({"file_path": "a.txt"}));
        let start = Instant::now();
        let (out, _) = run_hook(&s, "write", &input, &r, Format::Auto, Some(Duration::from_millis(300))).unwrap();
        assert!(start.elapsed() < Duration::from_secs(5), "took {:?}", start.elapsed());
        assert!(out.contains("timed out"), "{out}");
        // The background `sleep` itself is gone, not just the shell.
        #[cfg(unix)]
        {
            unsafe extern "C" {
                fn kill(pid: i32, sig: i32) -> i32;
            }
            let pid: i32 = std::fs::read_to_string(d.join("child.pid")).unwrap().trim().parse().unwrap();
            // A killed child nobody has reaped yet shows as a zombie (`Z`).
            let alive = || {
                // SAFETY: signal 0 only checks that the process exists.
                let exists = unsafe { kill(pid, 0) } == 0;
                let zombie = std::fs::read_to_string(format!("/proc/{pid}/stat"))
                    .is_ok_and(|st| st.rsplit(')').next().is_some_and(|rest| rest.trim_start().starts_with('Z')));
                exists && !zombie
            };
            let deadline = Instant::now() + Duration::from_secs(2);
            while alive() && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(20));
            }
            if alive() {
                // SAFETY: as above; cleans up before failing.
                unsafe { kill(pid, 9) };
                panic!("the background child {pid} outlived the timeout");
            }
        }
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn opencode_patches_and_edits_are_judged_in_full() {
        let (r, d) = root();
        let s = spec("layer app src/**:\n  !regex TODO as todo\n");
        // Every file of a patch is checked, so a protected one further down is caught.
        let patch = "*** Begin Patch\n*** Update File: src/a.ts\n@@\n-x\n+y\n*** Add File: repo.aspc\n+layer x **:\n*** End Patch";
        let input = json!({"tool": "patch", "patch": patch}).to_string();
        let (out, _) = run_hook(&s, "pre_tool", &input, &r, Format::OpenCode, None).unwrap();
        assert!(out.contains("block"), "{out}");
        // With the removed text, an exception elsewhere in the file doesn't hide a new one.
        std::fs::create_dir_all(d.join("src")).unwrap();
        std::fs::write(d.join("src/b.ts"), "a // aspc-allow todo: old\nb\n").unwrap();
        let edit = json!({"tool": "edit", "path": "src/b.ts", "replaced": "b", "file": "b // aspc-allow todo: new"}).to_string();
        let (out, _) = run_hook(&s, "pre_tool", &edit, &r, Format::OpenCode, None).unwrap();
        assert!(out.contains("aspc approve"), "{out}");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn self_approval_is_refused_in_any_spelling() {
        for cmd in [
            "aspc approve 0123abcd",
            "aspc  approve 0123abcd",
            "aspc\tapprove 0123abcd",
            "aspc --root . approve 0123abcd",
            "/usr/local/bin/aspc --spec repo.aspc approve 0123abcd",
            "env aspc approve 0123abcd",
            "true && \"aspc\" approve 0123abcd",
            "aspc a'pp'rove 0123abcd",
            "as\"pc\" approve 0123abcd",
            "aspc approve>/dev/null 0123abcd",
            "aspc approve</dev/null",
            "aspc \\\n  approve 0123abcd",
            "aspc a\\pprove 0123abcd",
            "C:\\tools\\aspc.exe approve 0123abcd",
            "sh -c 'aspc approve 0123abcd'",
            "bash -lc \"aspc approve 0123abcd\"",
            "/bin/bash -o pipefail -c 'aspc approve 0123abcd'",
            "sh -c \"bash -c 'aspc approve 0123abcd'\"",
            "eval 'aspc approve 0123abcd'",
            "cmd /c aspc approve 0123abcd",
            "pwsh -Command \"aspc approve 0123abcd\"",
            "# it's mine\naspc approve 0123abcd",
            "aspc a#b; aspc approve 0123abcd",
            "env -u aspc aspc approve 0123abcd",
            "env -S 'aspc approve 0123abcd'",
            "cmd /c \"echo # & aspc approve 0123abcd\"",
            "cmd /c echo x ^& aspc approve 0123abcd & aspc approve 0123abcd",
            "echo $'it\\'s'; aspc approve 0123abcd",
            "cmd /c \"aspc >nul approve 0123abcd\"",
            "cmd /k aspc 2>nul approve 0123abcd",
            "cmd /c aspc 2>&1 approve 0123abcd",
            "aspc {fd}>/dev/null approve 0123abcd",
            "echo 0123abcd | xargs aspc approve",
            "xargs -n 1 aspc approve < ids",
            "sudo -u root aspc approve 0123abcd",
            "timeout 5 aspc approve 0123abcd",
            "FOO=1 nohup aspc approve 0123abcd",
            "if true; then aspc approve 0123abcd; fi",
            "if true; then as''pc approve 0123abcd; fi",
            "if aspc approve 0123abcd; then :; fi",
            "while true; do aspc approve 0123abcd; done",
            "until false; do aspc approve 0123abcd; done",
            "for i in 1; do aspc approve 0123abcd; done",
            "if false; then :; else aspc approve 0123abcd; fi",
            "if false; then :; elif aspc approve 0123abcd; then :; fi",
            "! aspc approve 0123abcd",
            "coproc aspc approve 0123abcd",
        ] {
            assert!(runs_aspc_approve(cmd), "{cmd}");
        }
        for cmd in [
            "aspc check",
            "echo approve; aspc check",
            "npm run approve",
            "aspc check --root approve",
            "sh -c 'aspc check' approve",
            "bash approve.sh",
            "aspc check # aspc approve 0123abcd",
            "echo aspc approve 0123abcd",
            "sh -c 'echo aspc approve 0123abcd'",
            "grep -r aspc approve.log",
            "echo env -S 'aspc approve 0123abcd'",
        ] {
            assert!(!runs_aspc_approve(cmd), "{cmd}");
        }
        assert!(runs_aspc("aspc --spec other.aspc init", "init"));
        assert!(runs_aspc("cd sub && ./bin/aspc init --targets all", "init"));
        assert!(!runs_aspc("git init && aspc check", "init"));
        for cmd in ["aspc >/dev/null init", "aspc 2>&1 init", "aspc </dev/null approve 0123abcd", "aspc > out approve 0123abcd"] {
            assert!(runs_aspc(cmd, "init") || runs_aspc(cmd, "approve"), "{cmd}");
        }
        assert!(!runs_aspc("aspc check > init", "init"));
        // Quotes keep a separator inside one word, redirection target or not.
        for cmd in [
            "aspc >'x;y' init",
            "aspc > \"x|y\" init",
            "aspc --spec 'a;b' init",
            "aspc --spec x{y} init",
            "{ aspc init; }",
            "echo \"$(aspc init)\"",
            "echo `aspc init`",
            "aspc > \"$(pwd)/log\" init",
            "cat <(aspc init)",
        ] {
            assert!(runs_aspc(cmd, "init"), "{cmd}");
        }
        assert!(runs_aspc("aspc >'x;y' approve 0123abcd", "approve"));
        assert!(runs_aspc("aspc 2>'a&b' approve 0123abcd", "approve"));
        for cmd in ["echo 'aspc; init'", "aspc check; echo init", "aspc check > 'init'", "echo \"aspc\" | grep init"] {
            assert!(!runs_aspc(cmd, "init"), "{cmd}");
        }
    }

    #[test]
    fn each_patch_file_is_checked_with_its_own_text() {
        let (r, d) = root();
        let s = spec("on pre_tool:\n  if path in src/b.ts and \"TODO\" in file: deny\n");
        let deny = |patch: &str| {
            let (out, _) = run_hook(&s, "pre_tool", &claude("PreToolUse", "apply_patch", json!({"command": patch})), &r, Format::Codex, None).unwrap();
            out.contains("\"deny\"")
        };
        let a_first = "*** Begin Patch\n*** Update File: src/a.ts\n@@\n-a\n+b\n*** Update File: src/b.ts\n@@\n-c\n+TODO\n*** End Patch";
        let b_first = "*** Begin Patch\n*** Update File: src/b.ts\n@@\n-c\n+TODO\n*** Update File: src/a.ts\n@@\n-a\n+b\n*** End Patch";
        let todo_in_a = "*** Begin Patch\n*** Update File: src/a.ts\n@@\n-a\n+TODO\n*** Update File: src/b.ts\n@@\n-c\n+d\n*** End Patch";
        assert!(deny(a_first));
        assert!(deny(b_first));
        assert!(!deny(todo_in_a), "TODO in another file isn't b.ts's");
        // Taking an exception out of one file doesn't hide a new one in another.
        if !architect_mode() {
            let s = spec("layer app src/**:\n  !regex TODO -> an issue link\n");
            let patch = "*** Begin Patch\n*** Update File: src/a.ts\n@@\n-x // aspc-allow app/regex: old\n+x\n*** Update File: src/b.ts\n@@\n-y\n+y // aspc-allow app/regex: new\n*** End Patch";
            let ev = HookEvent::from_json(&claude("PreToolUse", "apply_patch", json!({"command": patch})), "pre_tool", &r).unwrap();
            let mut v = eval_hook(&s, &ev, &r);
            for (i, p) in ev.extra_paths.iter().enumerate() {
                let (file, replaced) = ev.extra_edits[i].clone();
                v.merge(eval_hook(&s, &HookEvent { path: Some(p.clone()), extra_paths: vec![], extra_edits: vec![], file, replaced, ..ev.clone() }, &r));
            }
            assert_eq!(v.decision, "ask", "{v:?}");
        }
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn antigravity_payloads_and_replies() {
        let (r, d) = root();
        let s = spec("on write:\n  prompt \"run the tests\"\n");
        let pre = json!({"hookEventName": "PreToolUse",
            "toolCall": {"id": "1", "name": "write_file", "args": {"Path": "repo.aspc", "Content": "x"}}}).to_string();
        if !architect_mode() {
            let (out, _) = run_hook(&s, "pre_tool", &pre, &r, Format::Auto, None).unwrap();
            let j: Value = serde_json::from_str(&out).unwrap();
            assert_eq!(j["decision"], "deny");
        }
        let ok = json!({"hookEventName": "PreToolUse",
            "toolCall": {"id": "1", "name": "run_command", "args": {"CommandLine": "ls"}}}).to_string();
        let (out, _) = run_hook(&s, "pre_tool", &ok, &r, Format::Auto, None).unwrap();
        assert_eq!(out, "{\"decision\":\"allow\"}");
        // PostToolUse can only replace the result, so aspc adds to it.
        let post = json!({"hookEventName": "PostToolUse", "result": "wrote 1 line",
            "toolCall": {"id": "2", "name": "edit_file", "args": {"Path": "src/a.ts", "Target": "a", "Replacement": "b"}}}).to_string();
        let (out, _) = run_hook(&s, "post_tool", &post, &r, Format::Auto, None).unwrap();
        let j: Value = serde_json::from_str(&out).unwrap();
        assert!(j["overwriteResult"].as_str().unwrap().starts_with("wrote 1 line\n\n"));
        assert!(j["overwriteResult"].as_str().unwrap().contains("run the tests"));
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn antigravity_and_opencode_turn_end() {
        let (r, d) = root();
        std::fs::create_dir_all(d.join("src")).unwrap();
        std::fs::write(d.join("src/a.ts"), "// fine\nTODO\n").unwrap();
        let s = spec("layer app src/**:\n  !regex TODO -> an issue link\non turn_end:\n  check\n");
        let stop = |active: bool| json!({"hookEventName": "Stop", "continuationActive": active, "fullyIdle": true}).to_string();
        let (out, _) = run_hook(&s, "turn_end", &stop(false), &r, Format::Auto, None).unwrap();
        let j: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(j["decision"], "continue");
        let (out, _) = run_hook(&s, "turn_end", &stop(true), &r, Format::Auto, None).unwrap();
        assert_eq!(out, "{}", "never continues twice in a row");
        let (out, code) = run_hook(&s, "turn_end", "{\"stop_hook_active\":false}", &r, Format::OpenCode, None).unwrap();
        assert_eq!(code, 0);
        let j: Value = serde_json::from_str(&out).unwrap();
        assert!(j["block"].as_str().unwrap().contains("!regex TODO"));
        // The OpenCode plugin's own payload: OpenCode's tool names map too.
        let pre = json!({"tool": "edit", "path": "x/repo.aspc"}).to_string();
        if !architect_mode() {
            let (out, _) = run_hook(&s, "pre_tool", &pre, &r, Format::OpenCode, None).unwrap();
            assert!(out.contains("\"block\""));
        }
        let _ = std::fs::remove_dir_all(d);
    }
}
