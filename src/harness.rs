//! Adapters for coding tools other than Claude Code: their hook payloads in,
//! their hook replies out.
//!
//! Every tool's payload becomes the same `HookEvent`, with tool names mapped to
//! Claude Code's (`Bash`, `Read`, `Write`, `Edit`, `Grep`, `Glob`), so one
//! `repo.aspc` and its `allow`/`ask`/`deny` rules work in all of them.

use crate::hook::{HookEvent, HookVerdict};
use serde_json::{json, Value};

/// Which tool sent the payload (guessed from its shape).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Client {
    /// aspc's own flat payload (also what the OpenCode plugin sends).
    #[default]
    Flat,
    /// `hook_event_name` payloads: Claude Code, Codex and Z Code.
    ClaudeLike,
    /// `hookName` payloads.
    Cline,
    /// `hookEventName` + `toolCall` payloads.
    Antigravity,
}

/// Maps a tool's own name for a shell, read, write or edit tool to Claude
/// Code's, so permission rules such as `Bash(git push:*)` or `Edit(**/*.aspc)`
/// mean the same thing in every tool. Unknown names are kept as they are.
pub fn normalize_tool(name: &str) -> String {
    let mapped = match name {
        "bash" | "shell" | "execute_command" | "run_command" | "exec_command" | "local_shell" => "Bash",
        "read" | "read_file" | "view_file" | "view" => "Read",
        "write" | "write_to_file" | "write_file" | "create_file" => "Write",
        "edit" | "edit_file" | "replace_in_file" | "str_replace" | "apply_patch" | "patch" | "multiedit" => "Edit",
        "grep" | "search_files" | "grep_search" => "Grep",
        "glob" | "list" | "list_files" | "list_dir" | "find_by_name" => "Glob",
        other => other,
    };
    mapped.to_string()
}

/// What a Codex `apply_patch` changes: every file it adds, updates, deletes or
/// moves to, with the lines it adds to and removes from that file.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Patch {
    /// One entry per file, in the order the patch names them.
    pub files: Vec<PatchFile>,
}

#[derive(Debug, Default, PartialEq, Eq, Clone)]
pub struct PatchFile {
    pub path: String,
    pub added: String,
    pub removed: String,
}

/// Reads the `*** Begin Patch` format Codex sends in `tool_input.command`.
/// Returns `None` when the text has no file headers. Each file keeps its own
/// added and removed lines, so a rule about one file sees only that file's
/// text whatever order the patch lists them in.
pub fn parse_apply_patch(text: &str) -> Option<Patch> {
    let mut paths: Vec<String> = Vec::new();
    let mut added: Vec<Vec<&str>> = Vec::new();
    let mut removed: Vec<Vec<&str>> = Vec::new();
    let mut cur: Option<usize> = None;
    for line in text.lines() {
        let header = ["*** Add File:", "*** Update File:", "*** Delete File:", "*** Move to:"]
            .iter()
            .find_map(|h| line.strip_prefix(h));
        if let Some(path) = header {
            let path = path.trim().to_string();
            if path.is_empty() {
                continue;
            }
            cur = Some(match paths.iter().position(|p| *p == path) {
                Some(i) => i,
                None => {
                    paths.push(path);
                    added.push(Vec::new());
                    removed.push(Vec::new());
                    paths.len() - 1
                }
            });
        } else if line.starts_with("***") || line.starts_with("@@") {
            continue;
        } else if let Some(i) = cur {
            if let Some(l) = line.strip_prefix('+') {
                added[i].push(l);
            } else if let Some(l) = line.strip_prefix('-') {
                removed[i].push(l);
            }
        }
    }
    if paths.is_empty() {
        return None;
    }
    let files = paths
        .into_iter()
        .zip(added.iter().zip(removed.iter()))
        .map(|(path, (a, r))| PatchFile { path, added: a.join("\n"), removed: r.join("\n") })
        .collect();
    Some(Patch { files })
}

/// Splits Cline's `replace_in_file` diff (SEARCH / REPLACE blocks) into the
/// replacing text and the replaced text.
pub fn parse_search_replace(diff: &str) -> (String, String) {
    #[derive(PartialEq)]
    enum Part {
        None,
        Search,
        Replace,
    }
    let mut part = Part::None;
    let (mut new, mut old) = (Vec::new(), Vec::new());
    for line in diff.lines() {
        let t = line.trim_end();
        if t.ends_with(" SEARCH") && (t.starts_with("-------") || t.starts_with("<<<<<<<")) {
            part = Part::Search;
        } else if t == "=======" && part == Part::Search {
            part = Part::Replace;
        } else if t.ends_with(" REPLACE") && (t.starts_with("+++++++") || t.starts_with(">>>>>>>")) {
            part = Part::None;
        } else {
            match part {
                Part::Search => old.push(line),
                Part::Replace => new.push(line),
                Part::None => {}
            }
        }
    }
    (new.join("\n"), old.join("\n"))
}

fn str_of(v: &Value, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|k| v.get(*k).and_then(Value::as_str).map(str::to_string))
}

/// Fills `ev` from a Cline payload (`hookName`, `preToolUse` / `postToolUse`
/// with `tool` and `parameters`). Returns the raw path.
pub fn read_cline(v: &Value, ev: &mut HookEvent) -> Option<String> {
    let name = str_of(v, &["hookName"]).unwrap_or_default();
    ev.client_event = Some(name);
    ev.client = Client::Cline;
    let call = v.get("preToolUse").or_else(|| v.get("postToolUse")).cloned().unwrap_or(Value::Null);
    let raw_tool = str_of(&call, &["tool", "toolName", "name"]);
    let params = call
        .get("parameters")
        .or_else(|| call.get("params"))
        .cloned()
        .unwrap_or(Value::Null);
    ev.cmd = str_of(&params, &["command"]);
    ev.file = str_of(&params, &["content"]);
    if let Some(diff) = str_of(&params, &["diff"]) {
        let (new, old) = parse_search_replace(&diff);
        ev.file = Some(new);
        ev.replaced = Some(old);
    }
    ev.tool = raw_tool.map(|t| normalize_tool(&t));
    ev.task_id = str_of(v, &["taskId", "task_id"]);
    str_of(&params, &["path", "file_path", "filePath"])
}

/// Cline finishes a task with the `attempt_completion` tool. Before it runs,
/// aspc checks the turn the way Stop does elsewhere, and lets the agent
/// finish if it was already sent back once in a row (a marker in `.aspc/`).
pub fn cline_completion(root: &std::path::Path, ev: &mut HookEvent) {
    if ev.client != Client::Cline || ev.client_event.as_deref() != Some("PreToolUse") {
        return;
    }
    let marker = cline_marker(root, ev);
    if ev.tool.as_deref() == Some("attempt_completion") {
        ev.event = "turn_end".into();
        ev.stop_hook_active = marker.exists();
    } else if marker.exists() {
        let _ = std::fs::remove_file(&marker);
    }
}

/// One marker per Cline task, so two tasks in the same project don't clear
/// or inherit each other's "already sent back once".
fn cline_marker(root: &std::path::Path, ev: &HookEvent) -> std::path::PathBuf {
    let task = ev.task_id.as_deref().unwrap_or("");
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in task.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    root.join(".aspc").join(".cline-stop").join(format!("{h:016x}"))
}

/// Remembers that Cline was sent back from finishing this task, or forgets it.
/// Returns an error when the marker couldn't be saved: the next finish would
/// then be sent back again, and the one after, so the caller lets it through.
pub fn cline_mark_stop(root: &std::path::Path, ev: &HookEvent, blocked: bool) -> Result<(), String> {
    let marker = cline_marker(root, ev);
    if blocked && !ev.stop_hook_active {
        if let Some(dir) = marker.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        std::fs::write(&marker, ev.task_id.clone().unwrap_or_default())
            .map_err(|e| format!("{}: {e}", marker.display()))
    } else {
        let _ = std::fs::remove_file(&marker);
        Ok(())
    }
}

/// Fills `ev` from an Antigravity payload (`hookEventName`, `toolCall` with
/// `name` and `args`). Returns the raw path.
pub fn read_antigravity(v: &Value, ev: &mut HookEvent) -> Option<String> {
    ev.client_event = str_of(v, &["hookEventName"]);
    ev.client = Client::Antigravity;
    ev.stop_hook_active = v.get("continuationActive").and_then(Value::as_bool).unwrap_or(false);
    ev.prior_result = str_of(v, &["result"]);
    let call = v.get("toolCall").cloned().unwrap_or(Value::Null);
    let args = call.get("args").cloned().unwrap_or(Value::Null);
    ev.tool = str_of(&call, &["name"]).map(|t| normalize_tool(&t));
    ev.cmd = str_of(&args, &["CommandLine", "Command", "command"]);
    ev.file = str_of(&args, &["Content", "Replacement", "content"]);
    ev.replaced = str_of(&args, &["Target"]);
    str_of(&args, &["Path", "AbsolutePath", "TargetFile", "path"])
}

/// `post_tool` (one hook for every finished tool call, as Cline, OpenCode and
/// Antigravity have) becomes `write` or `read` by the tool that ran.
pub fn resolve_post_tool(ev: &mut HookEvent) {
    if ev.event != "post_tool" {
        return;
    }
    let tool = ev.tool.as_deref().unwrap_or("");
    if crate::hook::is_edit_tool(tool) {
        ev.event = "write".into();
    } else if tool == "Read" {
        ev.event = "read".into();
    }
}

// ---------------------------------------------------------------------------
// Replies
// ---------------------------------------------------------------------------

/// What "ask" becomes in tools that can't ask the user from a hook.
pub fn ask_as_deny(reason: &str, code: Option<&str>) -> String {
    match code {
        Some(code) => format!(
            "aspc needs the user's OK for this: {reason}\nAsk the user to run `aspc approve {code}` in their own terminal, then try exactly the same action again. Don't run that command yourself."
        ),
        None => format!(
            "aspc needs a human to approve this: {reason}\nAsk the user to approve it or to do it themselves."
        ),
    }
}

/// Cline: one line of JSON, `{"cancel", "contextModification", "errorMessage"}`.
/// Only PreToolUse cancels; afterwards the feedback goes into the context, since
/// cancelling there would end the task instead of letting the agent fix it.
pub fn render_cline(verdict: &HookVerdict, ev: &HookEvent) -> String {
    let context = verdict.context_text(verdict.ran.is_empty());
    let reason = verdict.block_text();
    let mut out = serde_json::Map::new();
    let before = ev.event == "pre_tool";
    // Finishing a task (attempt_completion) is checked like the end of a turn.
    let finishing = ev.event == "turn_end" && ev.client_event.as_deref() == Some("PreToolUse");
    let stop = (before && (verdict.blocks() || verdict.decision == "ask"))
        || (finishing && verdict.blocks() && !ev.stop_hook_active);
    out.insert("cancel".into(), json!(stop));
    if stop {
        let msg = if verdict.blocks() { reason } else { ask_as_deny(&reason, verdict.approval.as_deref()) };
        out.insert("errorMessage".into(), json!(msg));
        if !context.is_empty() {
            out.insert("contextModification".into(), json!(context));
        }
    } else {
        let text = [reason, context]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("\n\n");
        if !text.is_empty() {
            out.insert("contextModification".into(), json!(text));
        }
    }
    Value::Object(out).to_string()
}

/// Antigravity: PreToolUse needs a `decision`; PostToolUse can only replace the
/// tool's result, so aspc's feedback is added after the result it was given;
/// Stop continues with `decision: continue` (once in a row).
pub fn render_antigravity(verdict: &HookVerdict, ev: &HookEvent) -> String {
    let context = verdict.context_text(verdict.ran.is_empty());
    let reason = verdict.block_text();
    let event = ev.client_event.clone().unwrap_or_else(|| match ev.event.as_str() {
        "pre_tool" => "PreToolUse".into(),
        "turn_end" => "Stop".into(),
        _ => "PostToolUse".into(),
    });
    match event.as_str() {
        "PreToolUse" => {
            let decision = if verdict.blocks() { "deny" } else { verdict.decision.as_str() };
            let mut out = json!({ "decision": decision });
            if decision == "deny" || decision == "ask" {
                out["reason"] = json!(if reason.is_empty() { "aspc".to_string() } else { reason });
            }
            out.to_string()
        }
        "Stop" => {
            if verdict.blocks() && !ev.stop_hook_active {
                json!({ "decision": "continue", "reason": reason }).to_string()
            } else {
                "{}".into()
            }
        }
        _ => {
            let note = [reason, context]
                .into_iter()
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join("\n\n");
            if note.is_empty() {
                return "{}".into();
            }
            let result = ev.prior_result.clone().unwrap_or_default();
            let joined = if result.is_empty() { note } else { format!("{result}\n\n{note}") };
            json!({ "overwriteResult": joined }).to_string()
        }
    }
}

/// OpenCode: read by the plugin `aspc init` writes. `block` is thrown as an
/// error before a tool runs, or sent back to the agent after one (and at the
/// end of a turn); `context` is added to the tool's output.
pub fn render_opencode(verdict: &HookVerdict, ev: &HookEvent) -> String {
    let context = verdict.context_text(verdict.ran.is_empty());
    let reason = verdict.block_text();
    let mut out = serde_json::Map::new();
    if verdict.blocks() {
        out.insert("block".into(), json!(reason));
    } else if verdict.decision == "ask" && ev.event == "pre_tool" {
        out.insert("block".into(), json!(ask_as_deny(&reason, verdict.approval.as_deref())));
    }
    if !context.is_empty() {
        out.insert("context".into(), json!(context));
    }
    Value::Object(out).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tool_names_map_to_claude_codes() {
        assert_eq!(normalize_tool("execute_command"), "Bash");
        assert_eq!(normalize_tool("run_command"), "Bash");
        assert_eq!(normalize_tool("write_to_file"), "Write");
        assert_eq!(normalize_tool("apply_patch"), "Edit");
        assert_eq!(normalize_tool("read_file"), "Read");
        assert_eq!(normalize_tool("Write"), "Write");
        assert_eq!(normalize_tool("mcp__x__y"), "mcp__x__y");
    }

    #[test]
    fn apply_patch_lists_every_file() {
        let patch = "*** Begin Patch\n*** Update File: src/a.ts\n@@\n-old\n+new\n*** Add File: repo.aspc\n+layer x **:\n*** Delete File: b.ts\n*** End Patch";
        let p = parse_apply_patch(patch).unwrap();
        let paths: Vec<_> = p.files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(paths, vec!["src/a.ts", "repo.aspc", "b.ts"]);
        assert_eq!((p.files[0].added.as_str(), p.files[0].removed.as_str()), ("new", "old"));
        assert_eq!((p.files[1].added.as_str(), p.files[1].removed.as_str()), ("layer x **:", ""));
        assert_eq!(p.files[2].added, "");
        assert!(parse_apply_patch("ls -la").is_none());
    }

    #[test]
    fn search_replace_blocks_split() {
        let diff = "------- SEARCH\nconst a = 1;\n=======\nconst a = 2;\n+++++++ REPLACE\n<<<<<<< SEARCH\nx\n=======\ny\n>>>>>>> REPLACE";
        let (new, old) = parse_search_replace(diff);
        assert_eq!(new, "const a = 2;\ny");
        assert_eq!(old, "const a = 1;\nx");
    }
}
