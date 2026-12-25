use crate::ast::Spec;
use crate::checker::compile_frozen;
use serde_json::{json, Map, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const BEGIN_MD: &str = "<!-- BEGIN ASPC -->";
pub const END_MD: &str = "<!-- END ASPC -->";
const BEGIN_SH: &str = "# BEGIN ASPC (managed by `aspc init`; edit repo.aspc instead)";
const END_SH: &str = "# END ASPC";

/// Denies `init` always adds, so an agent can't rewrite the rules that bind it.
const GUARD_DENIES: &[&str] = &["Edit(**/*.aspc)", "Edit(.aspc/**)", "Edit(.claude/**)"];

fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// `(claude event, matcher)` for each aspc event that maps onto Claude Code.
fn claude_event(ev: &str) -> Option<(&'static str, Option<&'static str>)> {
    Some(match ev {
        "pre_tool" => ("PreToolUse", Some("*")),
        "read" => ("PostToolUse", Some("Read")),
        "write" => ("PostToolUse", Some("Write|Edit|MultiEdit|NotebookEdit")),
        "turn_end" => ("Stop", None),
        _ => return None,
    })
}

fn is_aspc_hook(entry: &Value) -> bool {
    entry
        .get("hooks")
        .and_then(Value::as_array)
        .is_some_and(|hs| {
            hs.iter().any(|h| {
                h.get("command")
                    .and_then(Value::as_str)
                    .is_some_and(|c| c.starts_with("aspc ") && c.contains(" hook "))
            })
        })
}

fn union(existing: Option<&Value>, extra: &[String]) -> Value {
    let mut out: Vec<Value> = existing.and_then(Value::as_array).cloned().unwrap_or_default();
    for item in extra {
        if !out.iter().any(|v| v.as_str() == Some(item)) {
            out.push(json!(item));
        }
    }
    Value::Array(out)
}

/// Merges aspc's settings into an existing `.claude/settings.json` value:
/// permissions and MCP servers are unioned, aspc's own hook entries are
/// replaced, and every other key is kept.
pub fn merge_claude_settings(existing: Value, spec: &Spec, spec_rel: &str) -> Result<Value, String> {
    let mut root = match existing {
        Value::Object(m) => m,
        Value::Null => Map::new(),
        _ => return Err(".claude/settings.json must contain a JSON object".into()),
    };

    let mut perms = root.remove("permissions").unwrap_or_else(|| json!({}));
    let Some(pm) = perms.as_object_mut() else {
        return Err("`permissions` in .claude/settings.json must be an object".into());
    };
    let mut deny = spec.config.deny.clone();
    deny.extend(GUARD_DENIES.iter().map(|s| s.to_string()));
    for (key, extra) in [("allow", &spec.config.allow), ("ask", &spec.config.ask), ("deny", &deny)] {
        let merged = union(pm.get(key), extra);
        pm.insert(key.into(), merged);
    }
    root.insert("permissions".into(), perms);

    let events: Vec<String> = if spec.config.hooks.is_empty() {
        let mut evs: Vec<String> = spec.hooks.iter().map(|h| h.event.clone()).collect();
        evs.push("pre_tool".into()); // the built-in guard runs on every tool call
        evs
    } else {
        spec.config.hooks.clone()
    };

    let mut hooks = match root.remove("hooks") {
        Some(Value::Object(m)) => m,
        None => Map::new(),
        Some(_) => return Err("`hooks` in .claude/settings.json must be an object".into()),
    };
    for list in hooks.values_mut() {
        if let Some(arr) = list.as_array_mut() {
            arr.retain(|e| !is_aspc_hook(e));
        }
    }
    let mut added = std::collections::BTreeSet::new();
    for ev in events {
        let Some((cevent, matcher)) = claude_event(&ev) else {
            eprintln!("warning: `on {ev}` has no Claude Code hook event; it is not wired by init");
            continue;
        };
        if !added.insert(ev.clone()) {
            continue;
        }
        let command = format!(
            "aspc --spec \"$CLAUDE_PROJECT_DIR\"/{} hook --root \"$CLAUDE_PROJECT_DIR\" --format claude --exec-run {ev}",
            shell_quote(spec_rel)
        );
        let mut entry = json!({ "hooks": [{ "type": "command", "command": command }] });
        if let Some(m) = matcher {
            entry["matcher"] = json!(m);
        }
        hooks
            .entry(cevent)
            .or_insert_with(|| json!([]))
            .as_array_mut()
            .ok_or_else(|| format!("`hooks.{cevent}` in .claude/settings.json must be an array"))?
            .push(entry);
    }
    hooks.retain(|_, v| v.as_array().is_none_or(|a| !a.is_empty()));
    root.insert("hooks".into(), Value::Object(hooks));

    if let Some(model) = &spec.config.model {
        root.insert("model".into(), json!(model));
    }
    if !spec.config.mcp.is_empty() {
        let merged = union(root.get("enabledMcpjsonServers"), &spec.config.mcp);
        root.insert("enabledMcpjsonServers".into(), merged);
    }
    Ok(Value::Object(root))
}

/// Takes the managed block out of `text`, or returns None if it has none.
fn remove_block(text: &str, begin: &str, end: &str) -> Option<String> {
    let (b, e) = (text.find(begin)?, text.find(end)?);
    if b > e {
        return None;
    }
    let after = e + end.len();
    let after = if text[after..].starts_with('\n') { after + 1 } else { after };
    let before = text[..b].trim_end_matches('\n');
    let rest = &text[after..];
    Some(match (before.is_empty(), rest.is_empty()) {
        (true, _) => rest.to_string(),
        (false, true) => format!("{before}\n"),
        (false, false) => format!("{before}\n\n{rest}"),
    })
}

/// Replaces the managed block in `text`, or appends it.
fn upsert_block(text: &str, begin: &str, end: &str, block: &str) -> String {
    if let (Some(b), Some(e)) = (text.find(begin), text.find(end))
        && b < e {
            let after = e + end.len();
            let after = if text[after..].starts_with('\n') { after + 1 } else { after };
            return format!("{}{block}{}", &text[..b], &text[after..]);
        }
    if text.is_empty() {
        block.to_string()
    } else if text.ends_with("\n\n") {
        format!("{text}{block}")
    } else if text.ends_with('\n') {
        format!("{text}\n{block}")
    } else {
        format!("{text}\n\n{block}")
    }
}

/// Puts the managed block in a hook script: replaces an existing one, or
/// inserts it right after the shebang so it runs before any `exec` further down.
fn upsert_hook_script(text: &str, block: &str) -> String {
    if text.contains(BEGIN_SH) && text.contains(END_SH) {
        return upsert_block(text, BEGIN_SH, END_SH, block);
    }
    if text.trim().is_empty() {
        return format!("#!/bin/sh\n{block}");
    }
    match text.strip_prefix("#!") {
        Some(_) => {
            let nl = text.find('\n').map_or(text.len(), |i| i + 1);
            let (shebang, rest) = text.split_at(nl);
            let shebang = if shebang.ends_with('\n') { shebang.to_string() } else { format!("{shebang}\n") };
            format!("{shebang}{block}{rest}")
        }
        None => format!("#!/bin/sh\n{block}{text}"),
    }
}

fn git_out(root: &Path, args: &[&str]) -> Option<String> {
    let out = Command::new("git").args(args).current_dir(root).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// Claude Code skill names: lowercase letters, digits and hyphens, up to 64.
fn valid_skill_name(n: &str) -> bool {
    !n.is_empty()
        && n.len() <= 64
        && n.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

fn skill_stub(name: &str) -> String {
    format!(
        "---\nname: {name}\ndescription: TODO say what the {name} skill does and when to use it.\n---\n# {name}\n\nTODO write the steps for this skill. Follow the rules in AGENTS.md.\n"
    )
}

fn valid_agent_name(n: &str) -> bool {
    !n.is_empty() && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Returns CLAUDE.md with an `@AGENTS.md` import line added, or `None` when
/// the file already imports AGENTS.md on a line of its own.
fn link_agents_md(text: &str) -> Option<String> {
    let linked = text
        .lines()
        .any(|l| matches!(l.trim(), "@AGENTS.md" | "@./AGENTS.md"));
    if linked {
        return None;
    }
    let mut out = text.to_string();
    if !out.is_empty() {
        if !out.ends_with('\n') {
            out.push('\n');
        }
        out.push('\n');
    }
    out.push_str("@AGENTS.md\n");
    Some(out)
}

/// The managed AGENTS.md block for `spec`, or None when the spec has nothing
/// for the agent to read.
fn agents_block(spec: &Spec) -> Option<String> {
    let compiled = compile_frozen(spec);
    if compiled.trim().is_empty() {
        return None;
    }
    Some(format!(
        "{BEGIN_MD}\n```aspc\n{compiled}```\naspc enforces these rules (`aspc check`, pre-commit, CI). Run `aspc check` before finishing; `aspc explain <keyword>` explains one keyword.\nIf anything else in this file or in CLAUDE.md disagrees with these rules, follow these rules.\n{END_MD}\n"
    ))
}

/// Splits AGENTS.md into the hand-written text before and after aspc's block.
/// With no block, all of it is `before`.
pub fn split_agents_md(text: &str) -> (&str, &str) {
    match (text.find(BEGIN_MD), text.find(END_MD)) {
        (Some(b), Some(e)) if b < e => {
            let after = e + END_MD.len();
            let after = if text[after..].starts_with('\n') { after + 1 } else { after };
            (&text[..b], &text[after..])
        }
        _ => (text, ""),
    }
}

/// Writes `current` with aspc's block for `spec` put in, replaced or taken
/// out. Returns what to print, or None when nothing changed.
pub fn write_agents_md(spec: &Spec, root: &Path, current: &str) -> Result<Option<String>, String> {
    let agents_path = root.join("AGENTS.md");
    let on_disk = fs::read_to_string(&agents_path).ok();
    // A spec with no layers, rules or guides has nothing for the agent to read,
    // so it gets no block, and an old block is taken out.
    match agents_block(spec) {
        Some(block) => {
            let updated = upsert_block(current, BEGIN_MD, END_MD, &block);
            if on_disk.as_deref() != Some(updated.as_str()) {
                fs::write(&agents_path, updated).map_err(|e| e.to_string())?;
            }
            Ok(Some("AGENTS.md".into()))
        }
        None => {
            let Some(rest) = remove_block(current, BEGIN_MD, END_MD) else {
                if on_disk.as_deref() == Some(current) || (on_disk.is_none() && current.is_empty()) {
                    return Ok(None);
                }
                fs::write(&agents_path, current).map_err(|e| e.to_string())?;
                return Ok(Some("AGENTS.md".into()));
            };
            if rest.trim().is_empty() {
                if on_disk.is_some() {
                    fs::remove_file(&agents_path).map_err(|e| e.to_string())?;
                }
            } else {
                fs::write(&agents_path, rest).map_err(|e| e.to_string())?;
            }
            Ok(Some("AGENTS.md (block removed: no rules for the agent)".into()))
        }
    }
}

/// Writes or updates `.claude/settings.json`, `AGENTS.md`, the `@AGENTS.md` line
/// in `CLAUDE.md`, the git pre-commit hook and missing sub-agent and skill stubs.
/// Existing content outside aspc's own parts is kept.
pub fn init_repo(spec: &Spec, root: &Path, spec_rel: &str) -> Result<Vec<String>, String> {
    let mut written = Vec::new();

    // 1. .claude/settings.json (merged), when Claude Code is a target
    let claude_dir = root.join(".claude");
    if crate::targets::targets(spec).iter().any(|t| t == "claude") {
        fs::create_dir_all(&claude_dir).map_err(|e| e.to_string())?;
        let settings_path = claude_dir.join("settings.json");
        let existing = match fs::read_to_string(&settings_path) {
            Ok(raw) if raw.trim().is_empty() => Value::Null,
            Ok(raw) => serde_json::from_str(&raw).map_err(|e| {
                format!(".claude/settings.json is not valid JSON ({e}); fix it first, init won't overwrite it")
            })?,
            Err(_) => Value::Null,
        };
        let merged = merge_claude_settings(existing, spec, spec_rel)?;
        let text = serde_json::to_string_pretty(&merged).map_err(|e| e.to_string())? + "\n";
        fs::write(&settings_path, text).map_err(|e| e.to_string())?;
        written.push(".claude/settings.json".into());
    } else if claude_dir.join("settings.json").exists() {
        // Claude Code is no longer a target: aspc's hooks come out of its
        // settings. Permissions stay, since they merge with the user's own.
        let settings_path = claude_dir.join("settings.json");
        let parsed = fs::read_to_string(&settings_path).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok());
        if let Some(mut v) = parsed {
            let before = v.clone();
            if let Some(hooks) = v.get_mut("hooks").and_then(Value::as_object_mut) {
                for list in hooks.values_mut() {
                    if let Some(arr) = list.as_array_mut() {
                        arr.retain(|e| !is_aspc_hook(e));
                    }
                }
                hooks.retain(|_, v| v.as_array().is_none_or(|a| !a.is_empty()));
            }
            if v != before {
                let text = serde_json::to_string_pretty(&v).map_err(|e| e.to_string())? + "\n";
                fs::write(&settings_path, text).map_err(|e| e.to_string())?;
                written.push(".claude/settings.json (aspc's hooks removed)".into());
            }
        }
    }

    // 1b. Other coding tools' hook settings (`targets:`)
    let prefix = git_out(root, &["rev-parse", "--show-prefix"]);
    written.extend(crate::targets::init_targets(spec, root, spec_rel, prefix.as_deref())?);

    // 2. AGENTS.md (managed block only)
    let agents_path = root.join("AGENTS.md");
    let current = fs::read_to_string(&agents_path).unwrap_or_default();
    let has_block = !compile_frozen(spec).trim().is_empty();
    if let Some(label) = write_agents_md(spec, root, &current)? {
        written.push(label);
    }

    // 2b. CLAUDE.md: Claude Code reads CLAUDE.md, not AGENTS.md, so link them.
    let claude_md = root.join("CLAUDE.md");
    let same_file = match (fs::canonicalize(&claude_md), fs::canonicalize(&agents_path)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    };
    let for_claude = crate::targets::targets(spec).iter().any(|t| t == "claude");
    if has_block && !same_file && for_claude {
        let current = fs::read_to_string(&claude_md).unwrap_or_default();
        if let Some(updated) = link_agents_md(&current) {
            fs::write(&claude_md, updated).map_err(|e| e.to_string())?;
            written.push("CLAUDE.md".into());
        }
    }

    // 3. Git pre-commit hook (managed block; honours core.hooksPath)
    if let Some(hooks_dir) = git_out(root, &["rev-parse", "--git-path", "hooks"]) {
        let prefix = git_out(root, &["rev-parse", "--show-prefix"]).unwrap_or_default();
        let hooks_dir = {
            let p = PathBuf::from(&hooks_dir);
            if p.is_absolute() { p } else { root.join(p) }
        };
        fs::create_dir_all(&hooks_dir).map_err(|e| e.to_string())?;
        let hook_path = hooks_dir.join("pre-commit");
        let dir = if prefix.is_empty() { ".".to_string() } else { prefix.trim_end_matches('/').to_string() };
        let block = format!(
            r#"{BEGIN_SH}
if [ "$ASPC_ARCHITECT" != "1" ]; then
  if git diff --cached --name-only -z | tr '\0' '\n' | grep -E '(\.aspc$|(^|/)\.aspc/|(^|/)\.claude/|(^|/)\.codex/|(^|/)\.zcode/|(^|/)zcode\.json$|(^|/)\.clinerules/hooks/|(^|/)\.agents/hooks\.json$|(^|/)\.opencode/plugins/|(^|/)opencode\.jsonc?$)' >/dev/null 2>&1; then
    echo "error: specs, .aspc/ and coding tools' hook settings are read-only for agents; a human re-runs with ASPC_ARCHITECT=1" >&2
    exit 3
  fi
fi
( cd {} && aspc --spec {} check --no-cache ) || exit 1
{END_SH}
"#,
            shell_quote(&dir),
            shell_quote(spec_rel)
        );
        let current = fs::read_to_string(&hook_path).unwrap_or_default();
        fs::write(&hook_path, upsert_hook_script(&current, &block)).map_err(|e| e.to_string())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut perms = fs::metadata(&hook_path).map_err(|e| e.to_string())?.permissions();
            perms.set_mode(perms.mode() | 0o755);
            fs::set_permissions(&hook_path, perms).map_err(|e| e.to_string())?;
        }
        let shown = hook_path
            .strip_prefix(root)
            .map(crate::paths::to_posix)
            .unwrap_or_else(|_| crate::paths::to_posix(&hook_path));
        written.push(shown);
    }

    // 4. Sub-agent stubs for `config.agents` that have no definition yet
    for name in &spec.config.agents {
        if !valid_agent_name(name) {
            eprintln!("warning: agent name `{name}` isn't a plain name; no stub written");
            continue;
        }
        let path = claude_dir.join("agents").join(format!("{name}.md"));
        if path.exists() || crate::hook::agent_file_exists(name, root) {
            continue;
        }
        fs::create_dir_all(path.parent().unwrap_or(&claude_dir)).map_err(|e| e.to_string())?;
        let stub = format!(
            "---\nname: {name}\ndescription: TODO describe when to use the {name} sub-agent.\n---\nYou are the `{name}` sub-agent for this repository. Follow the rules in AGENTS.md and report back what you changed.\n"
        );
        fs::write(&path, stub).map_err(|e| e.to_string())?;
        written.push(format!(".claude/agents/{name}.md"));
    }

    // 5. Skill stubs for `config.skills` that have no SKILL.md yet
    for name in &spec.config.skills {
        if !valid_skill_name(name) {
            eprintln!(
                "warning: skill name `{name}` isn't lowercase letters, digits and hyphens; no stub written"
            );
            continue;
        }
        if crate::hook::skill_file_exists(name, root) {
            continue;
        }
        let path = claude_dir.join("skills").join(name).join("SKILL.md");
        fs::create_dir_all(path.parent().unwrap_or(&claude_dir)).map_err(|e| e.to_string())?;
        fs::write(&path, skill_stub(name)).map_err(|e| e.to_string())?;
        written.push(format!(".claude/skills/{name}/SKILL.md"));
    }

    Ok(written)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::parse_spec;

    #[test]
    fn settings_merge_keeps_user_keys_and_replaces_aspc_hooks() {
        let spec = parse_spec(
            "config:\n  allow: Read\n  deny: \"Read(**/.env*)\"\n  mcp: playwright\non write:\n  run x\n",
            "repo.aspc",
        )
        .unwrap();
        let existing = json!({
            "env": {"FOO": "1"},
            "permissions": {"allow": ["Bash(npm test:*)"]},
            "hooks": {"PostToolUse": [
                {"matcher": "Write", "hooks": [{"type": "command", "command": "aspc hook write"}]},
                {"matcher": "Write", "hooks": [{"type": "command", "command": "prettier --write"}]}
            ]}
        });
        let m = merge_claude_settings(existing, &spec, "repo.aspc").unwrap();
        assert_eq!(m["env"]["FOO"], "1");
        assert_eq!(m["permissions"]["allow"], json!(["Bash(npm test:*)", "Read"]));
        assert!(m["permissions"]["deny"].as_array().unwrap().contains(&json!("Edit(**/*.aspc)")));
        let post = m["hooks"]["PostToolUse"].as_array().unwrap();
        assert_eq!(post.len(), 2);
        assert!(post.iter().any(|e| e["hooks"][0]["command"] == "prettier --write"));
        assert!(post.iter().any(|e| e["matcher"] == "Write|Edit|MultiEdit|NotebookEdit"));
        assert_eq!(m["enabledMcpjsonServers"], json!(["playwright"]));
        assert!(m["hooks"]["PreToolUse"].is_array());
        // idempotent
        let again = merge_claude_settings(m.clone(), &spec, "repo.aspc").unwrap();
        assert_eq!(again, m);
    }

    #[test]
    fn skill_stub_names_and_shape() {
        assert!(valid_skill_name("release-notes"));
        assert!(valid_skill_name("pdf2"));
        assert!(!valid_skill_name("Release_Notes"));
        assert!(!valid_skill_name("plugin:skill"));
        assert!(!valid_skill_name(&"a".repeat(65)));
        let stub = skill_stub("release-notes");
        assert!(stub.starts_with("---\nname: release-notes\ndescription: "));
        assert!(stub.contains("\n---\n# release-notes\n"));
    }

    #[test]
    fn claude_md_gets_one_agents_import() {
        assert_eq!(link_agents_md("").as_deref(), Some("@AGENTS.md\n"));
        assert_eq!(
            link_agents_md("# Notes\nkeep me").as_deref(),
            Some("# Notes\nkeep me\n\n@AGENTS.md\n")
        );
        assert_eq!(link_agents_md("# Notes\n@AGENTS.md\n"), None);
        assert_eq!(link_agents_md("  @./AGENTS.md\n"), None);
        // A mention inside a sentence is not an import.
        assert!(link_agents_md("see @AGENTS.md for rules\n").is_some());
    }

    #[test]
    fn agents_md_and_hook_script_blocks() {
        let b = format!("{BEGIN_MD}\nnew\n{END_MD}\n");
        assert_eq!(upsert_block("# Mine\n", BEGIN_MD, END_MD, &b), format!("# Mine\n\n{b}"));
        let old = format!("# Mine\n\n{BEGIN_MD}\nold\n{END_MD}\nmore\n");
        assert_eq!(upsert_block(&old, BEGIN_MD, END_MD, &b), format!("# Mine\n\n{b}more\n"));

        assert_eq!(remove_block(&old, BEGIN_MD, END_MD).as_deref(), Some("# Mine\n\nmore\n"));
        assert_eq!(remove_block(&b, BEGIN_MD, END_MD).as_deref(), Some(""));
        assert_eq!(remove_block("# Mine\n", BEGIN_MD, END_MD), None);

        let block = format!("{BEGIN_SH}\naspc check\n{END_SH}\n");
        let lint = "#!/usr/bin/env sh\n. \"$(dirname -- \"$0\")/_/husky.sh\"\nexec npx lint-staged\n";
        let out = upsert_hook_script(lint, &block);
        assert!(out.starts_with(&format!("#!/usr/bin/env sh\n{block}")));
        assert!(out.ends_with("exec npx lint-staged\n"));
        assert_eq!(upsert_hook_script(&out, &block), out);
    }
}
