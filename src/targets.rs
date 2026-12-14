//! `aspc init` for coding tools other than Claude Code: each tool's hook
//! settings, all calling `.aspc/hook.sh`, which runs `aspc hook` from the
//! project root with that tool's reply format.

use crate::ast::Spec;
use serde_json::{json, Map, Value};
use std::fs;
use std::path::Path;

/// Tools `targets:` may name.
pub const KNOWN: &[&str] = &["claude", "codex", "zcode", "cline", "antigravity", "opencode"];

/// Marks files aspc writes in full; a file without it is the user's and is left alone.
const MARK: &str = "Managed by `aspc init` (edit the spec instead).";

/// The tools init sets up: `targets:`, `all` for every tool, Claude Code alone by default.
pub fn targets(spec: &Spec) -> Vec<String> {
    let t = &spec.config.targets;
    if t.is_empty() {
        return vec!["claude".into()];
    }
    if t.iter().any(|x| x == "all") {
        return KNOWN.iter().map(|s| s.to_string()).collect();
    }
    let mut out = Vec::new();
    for x in t {
        if !out.contains(x) {
            out.push(x.clone());
        }
    }
    out
}

/// The aspc events init wires: `config.hooks`, or every `on` block's event
/// plus `pre_tool`, where the built-in guard runs.
pub fn wired_events(spec: &Spec) -> Vec<String> {
    let mut evs: Vec<String> = if spec.config.hooks.is_empty() {
        let mut e: Vec<String> = spec.hooks.iter().map(|h| h.event.clone()).collect();
        e.push("pre_tool".into());
        e
    } else {
        spec.config.hooks.clone()
    };
    let mut seen = std::collections::BTreeSet::new();
    evs.retain(|e| seen.insert(e.clone()));
    evs
}

/// What each tool's hooks run: `(tool's event, matcher, aspc event)`. After a
/// tool call aspc gets `post_tool` and tells reads from writes itself, since
/// the tools name their file tools differently.
fn plan(events: &[String]) -> Vec<(&'static str, Option<&'static str>, &'static str)> {
    let has = |e: &str| events.iter().any(|x| x == e);
    let mut out = Vec::new();
    if has("pre_tool") {
        out.push(("PreToolUse", Some("*"), "pre_tool"));
    }
    if has("write") || has("read") {
        out.push(("PostToolUse", Some("*"), "post_tool"));
    }
    if has("turn_end") {
        out.push(("Stop", None, "turn_end"));
    }
    out
}

fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// `.aspc/hook.sh <format> <event>`: one place that knows the spec path.
fn hook_script(spec_rel: &str) -> String {
    format!(
        "#!/bin/sh\n# {MARK}\n# Usage: .aspc/hook.sh <format> <event>. Runs aspc's hook from the project root.\ncd \"$(dirname \"$0\")/..\" || exit 2\nexec aspc --spec {} hook --root . --format \"$1\" --exec-run \"$2\"\n",
        shell_quote(spec_rel)
    )
}

/// The command a tool runs. Hooks run where the agent works, so the script is
/// found from the git root (`prefix` is the project's folder inside the repo).
fn launcher(prefix: Option<&str>, format: &str, event: &str) -> String {
    match prefix {
        // The folder part is quoted on its own, so a `$`, quote or space in
        // a folder name is taken literally.
        Some(p) => format!(
            "sh \"$(git rev-parse --show-toplevel)\"/{} {format} {event}",
            shell_quote(&format!("{p}.aspc/hook.sh"))
        ),
        None => format!("sh .aspc/hook.sh {format} {event}"),
    }
}

/// Formats `.aspc/hook.sh` takes; a command is aspc's only if it ends with one
/// of these and an event.
const HOOK_FORMATS: [&str; 7] = ["claude", "codex", "zcode", "cline", "antigravity", "opencode", "aspc"];

/// Only the shapes `launcher` writes (`sh <...>.aspc/hook.sh <format> <event>`)
/// and older `aspc ... hook ...` commands, so someone's own `./lint.sh
/// .aspc/hook.sh` is left alone.
fn is_aspc_command(c: &str) -> bool {
    // A chain or pipeline holds someone else's command too; quoted
    // characters (a folder named `R&D`) are literal.
    if unquoted_has(c, &[';', '&', '|', '\n', '`', '<', '>']) {
        return false;
    }
    // `$(...)`, `$VAR` or a subshell runs or reads something else before
    // aspc does; only the root lookup `launcher` writes itself is allowed.
    let rest = c.replacen("\"$(git rev-parse --show-toplevel)", "\"", 1);
    if expands(&rest) {
        return false;
    }
    let words: Vec<&str> = c.split_whitespace().collect();
    if words.first() == Some(&"aspc") {
        return words.contains(&"hook");
    }
    let n = words.len();
    if n < 4 || words[0] != "sh" {
        return false;
    }
    let script = words[1..n - 2].join(" ");
    (script == ".aspc/hook.sh" || script.starts_with("\"$(git rev-parse --show-toplevel)"))
        && script.trim_end_matches(['\'', '"']).ends_with(".aspc/hook.sh")
        && HOOK_FORMATS.contains(&words[n - 2])
        && words[n - 1].bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
}

/// True if any of `ops` appears outside quotes (a backtick still counts
/// inside double quotes, where the shell runs it).
fn unquoted_has(c: &str, ops: &[char]) -> bool {
    let (mut single, mut double) = (false, false);
    let mut chars = c.chars();
    while let Some(ch) = chars.next() {
        match ch {
            '\\' if !single => {
                chars.next();
            }
            '\'' if !double => single = !single,
            '"' if !single => double = !double,
            '`' if !single && ops.contains(&'`') => return true,
            _ if !single && !double && ops.contains(&ch) => return true,
            _ => {}
        }
    }
    false
}

/// True if the shell would expand `$` or open a subshell outside single quotes.
fn expands(c: &str) -> bool {
    let (mut single, mut double) = (false, false);
    let mut chars = c.chars();
    while let Some(ch) = chars.next() {
        match ch {
            // Outside single quotes a backslash makes the next character
            // literal, so `\'` is not a quote.
            '\\' if !single => {
                chars.next();
            }
            '\'' if !double => single = !single,
            '"' if !single => double = !double,
            '$' if !single => return true,
            '(' | ')' if !single && !double => return true,
            _ => {}
        }
    }
    false
}

fn is_aspc_group(entry: &Value) -> bool {
    entry
        .get("hooks")
        .and_then(Value::as_array)
        .is_some_and(|hs| hs.iter().any(|h| h.get("command").and_then(Value::as_str).is_some_and(is_aspc_command)))
}

fn read_json(path: &Path, shown: &str) -> Result<Value, String> {
    match fs::read_to_string(path) {
        Ok(raw) if raw.trim().is_empty() => Ok(Value::Null),
        Ok(raw) => serde_json::from_str(&raw)
            .map_err(|e| format!("{shown} is not valid JSON ({e}); fix it first, init won't overwrite it")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Value::Null),
        Err(e) => Err(format!("can't read {shown} ({e}); fix it first, init won't overwrite it")),
    }
}

fn write_json(path: &Path, v: &Value) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let text = serde_json::to_string_pretty(v).map_err(|e| e.to_string())? + "\n";
    fs::write(path, text).map_err(|e| e.to_string())
}

fn as_object(v: Value, shown: &str) -> Result<Map<String, Value>, String> {
    match v {
        Value::Object(m) => Ok(m),
        Value::Null => Ok(Map::new()),
        _ => Err(format!("{shown} must be a JSON object")),
    }
}

/// Replaces aspc's groups in a Claude-style `event -> [groups]` map, keeping
/// every other group.
fn merge_event_map(
    existing: Option<Value>,
    groups: &[(&str, Value)],
    shown: &str,
) -> Result<Value, String> {
    let mut map = as_object(existing.unwrap_or(Value::Null), shown)?;
    for list in map.values_mut() {
        if let Some(arr) = list.as_array_mut() {
            // Take out aspc's own commands only; a group someone shares with
            // their own hooks keeps those, and goes only when nothing is left.
            for g in arr.iter_mut().filter(|g| is_aspc_group(g)) {
                if let Some(hs) = g.get_mut("hooks").and_then(Value::as_array_mut) {
                    hs.retain(|h| !h.get("command").and_then(Value::as_str).is_some_and(is_aspc_command));
                }
            }
            arr.retain(|g| g.get("hooks").and_then(Value::as_array).is_none_or(|hs| !hs.is_empty()));
        }
    }
    for (event, group) in groups {
        map.entry(event.to_string())
            .or_insert_with(|| json!([]))
            .as_array_mut()
            .ok_or_else(|| format!("`{event}` in {shown} must be an array"))?
            .push(group.clone());
    }
    map.retain(|_, v| v.as_array().is_none_or(|a| !a.is_empty()));
    Ok(Value::Object(map))
}

fn group(matcher: Option<&str>, command: String) -> Value {
    let mut g = json!({ "hooks": [{ "type": "command", "command": command, "timeout": 120 }] });
    if let Some(m) = matcher {
        g["matcher"] = json!(m);
    }
    g
}

/// Codex: `.codex/hooks.json`, `{"hooks": {event: [groups]}}`.
pub fn merge_codex(existing: Value, events: &[String], prefix: Option<&str>) -> Result<Value, String> {
    let shown = ".codex/hooks.json";
    let mut root = as_object(existing, shown)?;
    let groups: Vec<(&str, Value)> = plan(events)
        .into_iter()
        .map(|(ev, m, aspc_ev)| (ev, group(m, launcher(prefix, "codex", aspc_ev))))
        .collect();
    let hooks = merge_event_map(root.remove("hooks"), &groups, shown)?;
    root.insert("hooks".into(), hooks);
    Ok(Value::Object(root))
}

/// Z Code: `.zcode/config.json`, `{"hooks": {"enabled": true, "events": {...}}}`.
pub fn merge_zcode(existing: Value, events: &[String], prefix: Option<&str>) -> Result<Value, String> {
    let shown = ".zcode/config.json";
    let mut root = as_object(existing, shown)?;
    let mut hooks = as_object(root.remove("hooks").unwrap_or(Value::Null), shown)?;
    let groups: Vec<(&str, Value)> = plan(events)
        .into_iter()
        .map(|(ev, m, aspc_ev)| (ev, group(m, launcher(prefix, "zcode", aspc_ev))))
        .collect();
    let evmap = merge_event_map(hooks.remove("events"), &groups, shown)?;
    hooks.insert("enabled".into(), json!(true));
    hooks.insert("events".into(), evmap);
    root.insert("hooks".into(), Value::Object(hooks));
    Ok(Value::Object(root))
}

/// Antigravity: `.agents/hooks.json`, `{"aspc": {event: [groups]}}`; other
/// named hooks are kept.
pub fn merge_antigravity(existing: Value, events: &[String], prefix: Option<&str>) -> Result<Value, String> {
    let shown = ".agents/hooks.json";
    let mut root = as_object(existing, shown)?;
    let mut ours = Map::new();
    for (ev, m, aspc_ev) in plan(events) {
        // Stop takes its handlers directly; tool events take matcher groups.
        let cmd = launcher(prefix, "antigravity", aspc_ev);
        let entry = if m.is_some() {
            json!([group(m, cmd)])
        } else {
            json!([{ "type": "command", "command": cmd, "timeout": 120 }])
        };
        ours.insert(ev.to_string(), entry);
    }
    if ours.is_empty() {
        root.remove("aspc");
    } else {
        root.insert("aspc".into(), Value::Object(ours));
    }
    Ok(Value::Object(root))
}

/// Cline: one script per hook in `.clinerules/hooks/`, named after the hook.
pub fn cline_scripts(events: &[String]) -> Vec<(&'static str, String)> {
    let mut steps = plan(events);
    // Cline finishes a task with a tool call, so turn_end needs PreToolUse too.
    if steps.iter().any(|(e, _, _)| *e == "Stop") && !steps.iter().any(|(e, _, _)| *e == "PreToolUse") {
        steps.insert(0, ("PreToolUse", Some("*"), "pre_tool"));
    }
    steps
        .into_iter()
        .map(|(ev, _, aspc_ev)| {
            let name = if ev == "Stop" { "TaskComplete" } else { ev };
            let body = format!(
                "#!/bin/sh\n# {MARK}\nexec sh \"$(dirname \"$0\")/../../.aspc/hook.sh\" cline {aspc_ev}\n"
            );
            (name, body)
        })
        .collect()
}

/// OpenCode: a plugin in `.opencode/plugins/aspc.js` that sends each tool
/// call to aspc and acts on its reply.
pub fn opencode_plugin(events: &[String]) -> String {
    let wired: Vec<&str> = plan(events).into_iter().map(|(_, _, e)| e).collect();
    let list = wired.iter().map(|e| format!("\"{e}\"")).collect::<Vec<_>>().join(", ");
    format!(
        r#"// {MARK}
// Runs aspc's hooks in OpenCode: checks before a tool runs, feedback after it,
// and one more pass for the agent when a turn ends with rule breaks.
import {{ spawnSync }} from "node:child_process";
import {{ fileURLToPath }} from "node:url";
import path from "node:path";

const HOOK = path.join(path.dirname(fileURLToPath(import.meta.url)), "..", "..", ".aspc", "hook.sh");
const EVENTS = new Set([{list}]);

function aspc(event, payload) {{
  const r = spawnSync("sh", [HOOK, "opencode", event], {{ input: JSON.stringify(payload), encoding: "utf8" }});
  // aspc not found, or a spec that doesn't load, blocks rather than letting everything through.
  if (r.error) throw new Error(`aspc could not run: ${{r.error.message}}`);
  if (r.status !== 0) throw new Error(`aspc: ${{(r.stderr || r.stdout || "").trim()}}`);
  const out = (r.stdout || "").trim();
  return out ? JSON.parse(out) : {{}};
}}

// Everything aspc needs to judge the call: the text an edit removes as well
// as what it adds, each edit of a multi-edit, and the whole of a patch.
function call(tool, args = {{}}) {{
  const edits = Array.isArray(args.edits) ? args.edits : [];
  const join = (key) => (edits.length ? edits.map((e) => e?.[key]).filter((s) => typeof s === "string").join("\n") : undefined);
  return {{
    tool,
    cmd: args.command,
    path: args.filePath ?? args.path ?? edits[0]?.filePath,
    file: args.content ?? args.newString ?? join("newString"),
    replaced: args.oldString ?? join("oldString"),
    patch: args.patchText ?? args.patch,
  }};
}}

export const Aspc = async ({{ client }}) => {{
  const continued = new Set();
  // Notes from the check before a call, handed to the agent with its result
  // (OpenCode has no way to add text before a tool runs).
  const pending = new Map();
  return {{
    "tool.execute.before": async (input, output) => {{
      if (!EVENTS.has("pre_tool")) return;
      const r = aspc("pre_tool", call(input.tool, output.args));
      if (r.block) throw new Error(r.block);
      if (r.context && input.callID) pending.set(input.callID, r.context);
    }},
    "tool.execute.after": async (input, output) => {{
      const notes = [pending.get(input.callID)];
      pending.delete(input.callID);
      if (EVENTS.has("post_tool")) {{
        const r = aspc("post_tool", call(input.tool, input.args ?? output.args));
        notes.push(r.block, r.context);
      }}
      const note = notes.filter(Boolean).join("\n\n");
      if (note) output.output = `${{output.output ?? ""}}\n\n${{note}}`;
    }},
    event: async ({{ event }}) => {{
      if (!EVENTS.has("turn_end") || event.type !== "session.idle") return;
      const id = event.properties?.sessionID;
      // Never sends the agent back twice in a row.
      if (continued.has(id)) {{
        continued.delete(id);
        return;
      }}
      const r = aspc("turn_end", {{ stop_hook_active: false }});
      if (r.block && id) {{
        continued.add(id);
        try {{
          const res = await client.session.prompt({{ path: {{ id }}, body: {{ parts: [{{ type: "text", text: r.block }}] }} }});
          // The SDK can resolve with `{{ error }}` instead of throwing.
          if (res?.error) throw new Error(`aspc: couldn't send the agent back: ${{JSON.stringify(res.error)}}`);
        }} catch (e) {{
          // Not delivered: the next idle checks again instead of skipping.
          continued.delete(id);
          throw e;
        }}
      }}
    }},
  }};
}};
"#
    )
}

/// Writes a file aspc owns in full, unless the user has their own file there.
fn write_owned(root: &Path, rel: &str, text: &str, exec: bool, written: &mut Vec<String>) -> Result<(), String> {
    let path = root.join(rel);
    match fs::read_to_string(&path) {
        Ok(cur) if !cur.contains(MARK) => {
            eprintln!("warning: {rel} exists and isn't aspc's; init left it alone (add aspc to it by hand)");
            return Ok(());
        }
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(format!("can't read {rel} ({e}); init won't overwrite it")),
    }
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    fs::write(&path, text).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    if exec {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = fs::metadata(&path).map_err(|e| e.to_string())?.permissions();
        perms.set_mode(perms.mode() | 0o755);
        fs::set_permissions(&path, perms).map_err(|e| e.to_string())?;
    }
    #[cfg(not(unix))]
    let _ = exec;
    written.push(rel.to_string());
    Ok(())
}

/// Applies `edit` to a JSON settings file that exists, writing it back only
/// when something changed. For taking aspc's hooks out of a tool that is no
/// longer a target.
fn retire_json(
    root: &Path,
    rel: &str,
    written: &mut Vec<String>,
    edit: impl FnOnce(Value) -> Result<Value, String>,
) -> Result<(), String> {
    let path = root.join(rel);
    if !path.exists() {
        return Ok(());
    }
    // A file init can't read was never aspc's to fix: leave it and say so.
    let before = match read_json(&path, rel) {
        Ok(v) if v.is_null() => return Ok(()),
        Ok(v) => v,
        Err(e) => {
            eprintln!("warning: couldn't check for old aspc hooks: {e}");
            return Ok(());
        }
    };
    let after = match edit(before.clone()) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("warning: couldn't take old aspc hooks out of {rel}: {e}");
            return Ok(());
        }
    };
    if after != before {
        write_json(&path, &after)?;
        written.push(format!("{rel} (aspc's hooks removed)"));
    }
    Ok(())
}

/// Removes a file aspc wrote in full (it carries the mark); anything else stays.
fn retire_owned(root: &Path, rel: &str, written: &mut Vec<String>) -> Result<(), String> {
    let path = root.join(rel);
    match fs::read_to_string(&path) {
        Ok(t) if t.contains(MARK) => {
            fs::remove_file(&path).map_err(|e| format!("can't remove {rel}: {e}"))?;
            written.push(format!("{rel} (removed)"));
            Ok(())
        }
        Ok(_) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => {
            eprintln!("warning: can't read {rel} ({e}); init left it alone");
            Ok(())
        }
    }
}

/// Takes out what an earlier init set up for a tool that is no longer in
/// `targets:`, so its hooks stop running. Settings the user wrote stay.
fn retire(root: &Path, tool: &str, written: &mut Vec<String>) -> Result<(), String> {
    match tool {
        "codex" => retire_json(root, ".codex/hooks.json", written, |v| merge_codex(v, &[], None)),
        "zcode" => retire_json(root, ".zcode/config.json", written, |v| {
            let shown = ".zcode/config.json";
            let mut top = as_object(v, shown)?;
            if let Some(hooks) = top.get_mut("hooks").and_then(Value::as_object_mut) {
                if let Some(evmap) = hooks.remove("events") {
                    hooks.insert("events".into(), merge_event_map(Some(evmap), &[], shown)?);
                }
            }
            Ok(Value::Object(top))
        }),
        "antigravity" => retire_json(root, ".agents/hooks.json", written, |v| merge_antigravity(v, &[], None)),
        "cline" => {
            let all = ["pre_tool", "write", "turn_end"].map(String::from);
            for (name, _) in cline_scripts(&all) {
                retire_owned(root, &format!(".clinerules/hooks/{name}"), written)?;
            }
            Ok(())
        }
        "opencode" => retire_owned(root, ".opencode/plugins/aspc.js", written),
        // Claude Code's settings are handled by `init_repo`.
        _ => Ok(()),
    }
}

/// Sets up every target other than Claude Code (which `init_repo` does itself),
/// and takes out what an earlier init set up for tools no longer listed.
/// `prefix` is the project's folder inside its git repo (`Some("")` at the
/// repo root, `None` outside git).
pub fn init_targets(spec: &Spec, root: &Path, spec_rel: &str, prefix: Option<&str>) -> Result<Vec<String>, String> {
    let mut written = Vec::new();
    let chosen = targets(spec);
    let others: Vec<String> = chosen.iter().filter(|t| *t != "claude").cloned().collect();
    for t in KNOWN.iter().filter(|t| **t != "claude" && !chosen.iter().any(|c| c == *t)) {
        retire(root, t, &mut written)?;
    }
    let has = |t: &str| others.iter().any(|x| x == t);
    // `native_asks: off` keeps every ask with aspc; denies still go native.
    let asks: &[String] = if spec.config.native_asks.as_deref() == Some("off") { &[] } else { &spec.config.ask };
    if others.is_empty() {
        // No other tool left: aspc's native rules and launcher go too.
        written.extend(crate::native::write_native(root, MARK, &[], &[], false, false)?);
        retire_owned(root, ".aspc/hook.sh", &mut written)?;
        return Ok(written);
    }
    let events = wired_events(spec);
    write_owned(root, ".aspc/hook.sh", &hook_script(spec_rel), true, &mut written)?;
    // Approvals and the Cline marker are local state, never committed.
    let ignore = root.join(".aspc/.gitignore");
    let mut text = match std::fs::read_to_string(&ignore) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(format!("can't read .aspc/.gitignore ({e})")),
    };
    let missing: Vec<&str> = ["approvals", "approvals.lock", "approvals.*.tmp", ".cline-stop"]
        .into_iter()
        .filter(|l| !text.lines().any(|x| x.trim() == *l))
        .collect();
    if !missing.is_empty() {
        if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
        for l in missing {
            text.push_str(l);
            text.push('\n');
        }
        std::fs::write(&ignore, text).map_err(|e| format!("can't write .aspc/.gitignore: {e}"))?;
        written.push(".aspc/.gitignore".into());
    }
    for t in &others {
        match t.as_str() {
            "codex" => {
                let path = root.join(".codex/hooks.json");
                let merged = merge_codex(read_json(&path, ".codex/hooks.json")?, &events, prefix)?;
                write_json(&path, &merged)?;
                written.push(".codex/hooks.json".into());
            }
            "zcode" => {
                let path = root.join(".zcode/config.json");
                let merged = merge_zcode(read_json(&path, ".zcode/config.json")?, &events, prefix)?;
                write_json(&path, &merged)?;
                written.push(".zcode/config.json".into());
            }
            "antigravity" => {
                let path = root.join(".agents/hooks.json");
                let merged = merge_antigravity(read_json(&path, ".agents/hooks.json")?, &events, prefix)?;
                write_json(&path, &merged)?;
                written.push(".agents/hooks.json".into());
            }
            "cline" => {
                let wanted = cline_scripts(&events);
                for (name, body) in &wanted {
                    write_owned(root, &format!(".clinerules/hooks/{name}"), body, true, &mut written)?;
                }
                // A hook aspc wrote earlier for an event that's no longer
                // wired goes, so a fresh init and a re-init behave the same.
                // Scripts without aspc's mark are the user's and stay.
                let all = ["pre_tool", "write", "turn_end"].map(String::from);
                for (name, _) in cline_scripts(&all) {
                    if !wanted.iter().any(|(n, _)| *n == name) {
                        retire_owned(root, &format!(".clinerules/hooks/{name}"), &mut written)?;
                    }
                }
            }
            "opencode" => {
                write_owned(root, ".opencode/plugins/aspc.js", &opencode_plugin(&events), false, &mut written)?;
            }
            other => return Err(format!("unknown target `{other}`")),
        }
    }
    // Asks and denies go into Codex's and OpenCode's own permission settings,
    // so those tools show their own approval prompt. A tool no longer listed
    // has aspc's entries taken out.
    written.extend(crate::native::write_native(
        root,
        MARK,
        asks,
        &spec.config.deny,
        has("codex"),
        has("opencode"),
    )?);
    Ok(written)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn evs(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn codex_keeps_other_hooks_and_replaces_its_own() {
        let existing = json!({
            "description": "mine",
            "hooks": { "PreToolUse": [
                { "matcher": "Bash", "hooks": [{ "type": "command", "command": "./lint.sh" }] },
                { "matcher": "*", "hooks": [{ "type": "command", "command": "sh .aspc/hook.sh codex pre_tool" }] }
            ] }
        });
        let v = merge_codex(existing, &evs(&["pre_tool", "write", "turn_end"]), Some("")).unwrap();
        let pre = v["hooks"]["PreToolUse"].as_array().unwrap();
        assert_eq!(pre.len(), 2);
        assert_eq!(pre[0]["hooks"][0]["command"], "./lint.sh");
        assert_eq!(
            pre[1]["hooks"][0]["command"],
            "sh \"$(git rev-parse --show-toplevel)\"/'.aspc/hook.sh' codex pre_tool"
        );
        for (cmd, ours) in [
            ("sh .aspc/hook.sh codex pre_tool", true),
            ("sh \"$(git rev-parse --show-toplevel)/sub/.aspc/hook.sh\" codex pre_tool", true),
            ("sh \"$(git rev-parse --show-toplevel)\"/'my dir/.aspc/hook.sh' zcode turn_end", true),
            ("aspc --spec repo.aspc hook --format codex", true),
            ("./lint.sh .aspc/hook.sh", false),
            ("sh check.sh .aspc/hook.sh codex", false),
            ("sh .aspc/hook.sh codex pre_tool && ./deploy.sh", false),
            ("sh ./lint.sh && sh .aspc/hook.sh codex pre_tool", false),
            ("sh ./lint.sh .aspc/hook.sh codex pre_tool", false),
            ("aspc hook --format codex; ./deploy.sh", false),
            ("aspc hook --format \"$(./get-format.sh)\"", false),
            ("aspc hook --format $FMT", false),
            ("aspc hook --format \\'$(./get-format.sh)\\'", false),
            ("sh \"$(git rev-parse --show-toplevel)\"/'R&D/.aspc/hook.sh' codex pre_tool", true),
            ("sh \"$(git rev-parse --show-toplevel)\"/'a;b|c/.aspc/hook.sh' codex pre_tool", true),
            ("sh .aspc/hook.sh codex pre_tool '&&' ./deploy.sh", false),
            ("aspc hook --format \\\"$(./get-format.sh)\\\"", false),
            ("sh \"$(git rev-parse --show-toplevel)\"/'it'\\''s/.aspc/hook.sh' codex pre_tool", true),
            ("sh .aspc/hook.sh \"$(./fmt.sh)\" pre_tool", false),
            ("sh \"$(git rev-parse --show-toplevel)\"/'$x/.aspc/hook.sh' codex pre_tool", true),
            ("sh \"$(git rev-parse --show-toplevel)\"/\"$(./x)\"/.aspc/hook.sh codex pre_tool", false),
        ] {
            assert_eq!(is_aspc_command(cmd), ours, "{cmd}");
        }
        assert!(v["hooks"]["PostToolUse"][0]["hooks"][0]["command"].as_str().unwrap().ends_with("codex post_tool"));
        assert!(v["hooks"]["Stop"][0].get("matcher").is_none());
        assert_eq!(v["description"], "mine");
    }

    #[test]
    fn zcode_and_antigravity_shapes() {
        let z = merge_zcode(Value::Null, &evs(&["pre_tool"]), None).unwrap();
        assert_eq!(z["hooks"]["enabled"], true);
        assert_eq!(z["hooks"]["events"]["PreToolUse"][0]["matcher"], "*");
        let a = merge_antigravity(json!({"lint": {}}), &evs(&["pre_tool", "turn_end"]), Some("app/")).unwrap();
        assert!(a.get("lint").is_some());
        assert_eq!(a["aspc"]["Stop"][0]["type"], "command");
        assert!(a["aspc"]["PreToolUse"][0]["hooks"][0]["command"]
            .as_str()
            .unwrap()
            .contains("/'app/.aspc/hook.sh' antigravity pre_tool"));
    }

    #[test]
    fn cline_and_opencode_only_wire_used_events() {
        let names: Vec<&str> = cline_scripts(&evs(&["pre_tool", "turn_end"])).into_iter().map(|(n, _)| n).collect();
        assert_eq!(names, vec!["PreToolUse", "TaskComplete"]);
        let only_end: Vec<&str> = cline_scripts(&["turn_end".to_string()]).iter().map(|(n, _)| *n).collect();
        assert_eq!(only_end, vec!["PreToolUse", "TaskComplete"], "finishing is a tool call in Cline");
        let js = opencode_plugin(&evs(&["pre_tool", "write"]));
        assert!(js.contains("new Set([\"pre_tool\", \"post_tool\"])"));
    }

    #[test]
    fn shared_groups_keep_the_users_hooks() {
        let existing = json!({ "hooks": { "PreToolUse": [
            { "matcher": "*", "hooks": [
                { "type": "command", "command": "sh .aspc/hook.sh codex pre_tool" },
                { "type": "command", "command": "./lint.sh" }
            ] }
        ] } });
        let v = merge_codex(existing, &evs(&[]), Some("")).unwrap();
        let pre = v["hooks"]["PreToolUse"].as_array().unwrap();
        assert_eq!(pre.len(), 1);
        assert_eq!(pre[0]["hooks"].as_array().unwrap().len(), 1);
        assert_eq!(pre[0]["hooks"][0]["command"], "./lint.sh");
    }

    #[test]
    fn unreadable_files_are_not_overwritten() {
        let d = std::env::temp_dir().join(format!("aspc-targets-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("hooks.json");
        std::fs::write(&p, b"{\"a\": \"\xff\"}").unwrap();
        assert!(read_json(&p, "hooks.json").is_err());
        assert_eq!(read_json(&d.join("missing.json"), "missing.json").unwrap(), Value::Null);
        let mut w = Vec::new();
        let rel = "PreToolUse";
        std::fs::write(d.join(rel), b"#!/bin/sh\n# mine \xff\n").unwrap();
        assert!(write_owned(&d, rel, "new", false, &mut w).is_err());
        assert_eq!(std::fs::read(d.join(rel)).unwrap(), b"#!/bin/sh\n# mine \xff\n");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn reinit_tidies_gitignore_and_old_cline_hooks() {
        let d = std::env::temp_dir().join(format!("aspc-targets-re-{}", std::process::id()));
        std::fs::create_dir_all(d.join(".aspc")).unwrap();
        std::fs::write(d.join(".aspc/.gitignore"), "baseline").unwrap();
        let both = crate::parser::parse_spec(
            "config:\n  targets: cline\nlayer app src/**:\n  !regex TODO -> x\non write:\n  check\non pre_tool:\n  prompt \"careful\"\n",
            "repo.aspc",
        )
        .unwrap();
        init_targets(&both, &d, "repo.aspc", None).unwrap();
        let ignore = std::fs::read_to_string(d.join(".aspc/.gitignore")).unwrap();
        assert!(ignore.lines().any(|l| l == "baseline") && ignore.lines().any(|l| l == "approvals"), "{ignore}");
        assert!(d.join(".clinerules/hooks/PostToolUse").exists());
        std::fs::write(d.join(".clinerules/hooks/Mine"), "#!/bin/sh\n").unwrap();
        let pre_only = crate::parser::parse_spec("config:\n  targets: cline\non pre_tool:\n  prompt \"careful\"\n", "repo.aspc").unwrap();
        init_targets(&pre_only, &d, "repo.aspc", None).unwrap();
        assert!(!d.join(".clinerules/hooks/PostToolUse").exists());
        assert!(d.join(".clinerules/hooks/PreToolUse").exists());
        assert!(d.join(".clinerules/hooks/Mine").exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn dropping_a_target_takes_its_hooks_out() {
        let d = std::env::temp_dir().join(format!("aspc-targets-drop-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join(".codex")).unwrap();
        // The user's own Codex hook and OpenCode permission must survive.
        std::fs::write(
            d.join(".codex/hooks.json"),
            json!({"hooks": {"PreToolUse": [{"matcher": "Bash", "hooks": [{"type": "command", "command": "./lint.sh"}]}]}}).to_string(),
        )
        .unwrap();
        let user = json!({"action": "shell", "resource": "*", "effect": "allow"});
        std::fs::write(d.join("opencode.json"), json!({"permissions": [user]}).to_string()).unwrap();
        let spec = |targets: &str| {
            crate::parser::parse_spec(
                &format!("config:\n  targets: {targets}\n  ask: \"Bash(npm install:*)\"\non turn_end:\n  prompt \"done?\"\n"),
                "repo.aspc",
            )
            .unwrap()
        };
        init_targets(&spec("all"), &d, "repo.aspc", None).unwrap();
        for f in [".clinerules/hooks/TaskComplete", ".opencode/plugins/aspc.js", ".codex/rules/aspc.rules", ".aspc/native.json"] {
            assert!(d.join(f).exists(), "{f}");
        }
        let out = init_targets(&spec("claude"), &d, "repo.aspc", None).unwrap();
        for f in [".clinerules/hooks/TaskComplete", ".opencode/plugins/aspc.js", ".codex/rules/aspc.rules", ".aspc/native.json", ".aspc/hook.sh"] {
            assert!(!d.join(f).exists(), "{f} should be gone: {out:?}");
        }
        let codex = std::fs::read_to_string(d.join(".codex/hooks.json")).unwrap();
        assert!(codex.contains("./lint.sh") && !codex.contains(".aspc/hook.sh"), "{codex}");
        for f in [".zcode/config.json", ".agents/hooks.json"] {
            let t = std::fs::read_to_string(d.join(f)).unwrap();
            assert!(!t.contains(".aspc/hook.sh"), "{f}: {t}");
        }
        let oc: Value = serde_json::from_str(&std::fs::read_to_string(d.join("opencode.json")).unwrap()).unwrap();
        assert_eq!(oc["permissions"], json!([user]));
        // Dropping one tool of several leaves the others set up.
        init_targets(&spec("codex, opencode"), &d, "repo.aspc", None).unwrap();
        init_targets(&spec("codex"), &d, "repo.aspc", None).unwrap();
        assert!(d.join(".codex/rules/aspc.rules").exists() && !d.join(".opencode/plugins/aspc.js").exists());
        let oc: Value = serde_json::from_str(&std::fs::read_to_string(d.join("opencode.json")).unwrap()).unwrap();
        assert_eq!(oc["permissions"], json!([user]));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn native_asks_off_writes_denies_only() {
        let d = std::env::temp_dir().join(format!("aspc-targets-off-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let s = crate::parser::parse_spec(
            "config:\n  targets: codex\n  native_asks: off\n  ask: \"Bash(npm install:*)\"\n  deny: \"Bash(git push --force:*)\"\n",
            "repo.aspc",
        )
        .unwrap();
        init_targets(&s, &d, "repo.aspc", None).unwrap();
        let rules = std::fs::read_to_string(d.join(".codex/rules/aspc.rules")).unwrap();
        assert!(rules.contains("forbidden") && !rules.contains("\"prompt\""), "{rules}");
        assert!(!crate::native::covers(&d, "codex", "Bash(npm install:*)"));
        let _ = std::fs::remove_dir_all(&d);
    }
}
