//! Copies `config: ask:` and `deny:` rules into the coding tool's own
//! permission settings, so tools whose hooks can't ask (Codex, OpenCode)
//! show their own approval prompt instead of needing `aspc approve`.
//!
//! - Codex: `.codex/rules/aspc.rules` (`prefix_rule`, shell commands only).
//! - OpenCode: the `permissions` list in `opencode.json(c)`; aspc's entries
//!   go last, so they win over the user's own (last match wins there).
//!
//! `.aspc/native.json` records what was copied, so the hook knows which asks
//! the tool will prompt for itself and init can replace its own entries.

use serde_json::{json, Map, Value};
use std::fs;
use std::path::Path;

pub const RECORD: &str = ".aspc/native.json";
pub const CODEX_RULES: &str = ".codex/rules/aspc.rules";

fn has_glob(s: &str) -> bool {
    s.contains(['*', '?', '[', ']', '{', '}', '"', '\'', '\\', '$', '`'])
}

fn split_rule(rule: &str) -> (&str, Option<&str>) {
    match rule.find('(') {
        Some(open) if rule.ends_with(')') => (rule[..open].trim(), Some(rule[open + 1..rule.len() - 1].trim())),
        _ => (rule.trim(), None),
    }
}

/// `Bash(npm install:*)` → `["npm", "install"]`. Codex rules match a command
/// prefix, so only `:*` rules with plain words convert exactly.
pub fn codex_pattern(rule: &str) -> Option<Vec<String>> {
    let (tool, arg) = split_rule(rule);
    if tool != "Bash" {
        return None;
    }
    let prefix = arg?.strip_suffix(":*")?.trim();
    if prefix.is_empty() || has_glob(prefix) {
        return None;
    }
    Some(prefix.split_whitespace().map(str::to_string).collect())
}

fn starlark(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// The Codex rules file for these (rule, decision) pairs.
pub fn codex_rules_text(mark: &str, rules: &[(String, &str)]) -> String {
    let mut out = format!(
        "# {mark}\n# aspc's ask and deny rules for shell commands, so Codex asks the user itself.\n"
    );
    for (rule, decision) in rules {
        if let Some(block) = codex_block(rule, decision) {
            out.push_str(&block);
        }
    }
    out
}

/// One `prefix_rule`, or None when the rule doesn't convert.
fn codex_block(rule: &str, decision: &str) -> Option<String> {
    let words = codex_pattern(rule)?;
    let pattern: Vec<String> = words.iter().map(|w| starlark(w)).collect();
    Some(format!(
        "\nprefix_rule(\n    pattern = [{}],\n    decision = \"{}\",\n    justification = {},\n)\n",
        pattern.join(", "),
        if decision == "deny" { "forbidden" } else { "prompt" },
        starlark(&format!("aspc: {rule}")),
    ))
}

/// `Bash(npm install:*)` → `("shell", "npm install *")`, `Edit(**/*.aspc)` →
/// `("edit", "**/*.aspc")`. Paths convert only when they match at any depth,
/// since OpenCode may see an absolute path.
pub fn opencode_entry(rule: &str) -> Option<(&'static str, String)> {
    let (tool, arg) = split_rule(rule);
    let arg = arg.filter(|a| !a.is_empty() && *a != "*");
    match tool {
        "Bash" => match arg {
            None => Some(("shell", "*".into())),
            Some(a) => {
                if let Some(prefix) = a.strip_suffix(":*") {
                    let prefix = prefix.trim();
                    (!prefix.is_empty() && !has_glob(prefix)).then(|| ("shell", format!("{prefix} *")))
                } else {
                    (!has_glob(a)).then(|| ("shell", a.to_string()))
                }
            }
        },
        "Edit" | "Write" | "Read" => {
            let action = if tool == "Read" { "read" } else { "edit" };
            match arg {
                None => Some((action, "*".into())),
                Some(a) => {
                    let pat = if !a.contains('/') { format!("**/{a}") } else { a.to_string() };
                    pat.starts_with("**/").then_some((action, pat))
                }
            }
        }
        _ => None,
    }
}

/// The OpenCode entries for one rule. A `prefix *` shell pattern may need
/// the space before `*`, so the bare command gets its own entry too.
fn opencode_values(rule: &str, decision: &str) -> Vec<Value> {
    let Some((action, resource)) = opencode_entry(rule) else { return Vec::new() };
    let mut out = Vec::new();
    if let Some(bare) = resource.strip_suffix(" *").filter(|_| action == "shell") {
        out.push(json!({ "action": action, "resource": bare, "effect": decision }));
    }
    // `**/x` needs a `/` before `x`, so a file at the root gets its own entry.
    if let Some(at_root) = resource.strip_prefix("**/").filter(|_| action != "shell") {
        out.push(json!({ "action": action, "resource": at_root, "effect": decision }));
    }
    out.push(json!({ "action": action, "resource": resource, "effect": decision }));
    out
}

/// OpenCode's whole-value wildcard: `*` is any run of characters, `?` one.
fn glob_match(pat: &str, s: &str) -> bool {
    let (p, t): (Vec<char>, Vec<char>) = (pat.chars().collect(), s.chars().collect());
    let (mut i, mut j, mut star, mut mark) = (0, 0, None, 0);
    while j < t.len() {
        if i < p.len() && (p[i] == '?' || p[i] == t[j]) {
            i += 1;
            j += 1;
        } else if i < p.len() && p[i] == '*' {
            star = Some(i);
            mark = j;
            i += 1;
        } else if let Some(st) = star {
            i = st + 1;
            mark += 1;
            j = mark;
        } else {
            return false;
        }
    }
    p[i..].iter().all(|c| *c == '*')
}

/// Merges aspc's entries into an OpenCode config: drops the ones aspc wrote
/// last time (`previous`, one copy each), keeps the user's, appends the new
/// ones last.
pub fn merge_opencode(existing: Value, previous: &[Value], new: &[Value]) -> Result<Value, String> {
    let mut obj = match existing {
        Value::Object(m) => m,
        Value::Null => Map::new(),
        _ => return Err("the OpenCode config must be a JSON object".into()),
    };
    let mut list = match obj.remove("permissions") {
        Some(Value::Array(a)) => a,
        None | Some(Value::Null) => Vec::new(),
        Some(_) => return Err("`permissions` in the OpenCode config must be a list".into()),
    };
    // Take out one copy of each entry aspc wrote, from the end, where aspc
    // put them. An entry the user wrote that happens to be the same stays.
    for p in previous.iter().rev() {
        if let Some(i) = list.iter().rposition(|e| e == p) {
            list.remove(i);
        }
    }
    list.extend(new.iter().cloned());
    obj.insert("permissions".into(), Value::Array(list));
    Ok(Value::Object(obj))
}

fn read_record(root: &Path) -> Value {
    fs::read_to_string(root.join(RECORD))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(Value::Null)
}

fn record_list(rec: &Value, key: &str) -> Vec<Value> {
    rec.get(key).and_then(Value::as_array).cloned().unwrap_or_default()
}

/// Writes the native settings for the targets that have them. Returns the
/// files written; a config init can't safely change is left alone with a
/// warning, and its asks keep using `aspc approve`.
pub fn write_native(
    root: &Path,
    mark: &str,
    asks: &[String],
    denies: &[String],
    codex: bool,
    opencode: bool,
) -> Result<Vec<String>, String> {
    let mut written = Vec::new();
    let pairs: Vec<(String, &str)> = denies
        .iter()
        .map(|r| (r.clone(), "deny"))
        .chain(asks.iter().map(|r| (r.clone(), "ask")))
        .collect();
    let prev = read_record(root);
    let mut rec = Map::new();

    let path = root.join(CODEX_RULES);
    let ours = match fs::read_to_string(&path) {
        Ok(t) => Some(t.contains(mark)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) if codex => return Err(format!("can't read {CODEX_RULES} ({e}); init won't overwrite it")),
        Err(e) => {
            eprintln!("warning: can't read {CODEX_RULES} ({e}); init left it alone");
            Some(false)
        }
    };
    if codex {
        if ours != Some(false) {
            fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
            fs::write(&path, codex_rules_text(mark, &pairs)).map_err(|e| e.to_string())?;
            written.push(CODEX_RULES.to_string());
            let covered: Vec<Value> =
                asks.iter().filter(|r| codex_pattern(r).is_some()).map(|r| json!(r)).collect();
            rec.insert("codex".into(), Value::Array(covered));
        } else {
            eprintln!("warning: {CODEX_RULES} exists and isn't aspc's; init left it alone");
        }
    } else if ours == Some(true) {
        // Codex is no longer a target: its rules go with it.
        fs::remove_file(&path).map_err(|e| format!("can't remove {CODEX_RULES}: {e}"))?;
        written.push(format!("{CODEX_RULES} (removed)"));
    }

    let previous = record_list(&prev, "opencode_entries");
    if opencode || !previous.is_empty() {
        let rel = if root.join("opencode.jsonc").exists() { "opencode.jsonc" } else { "opencode.json" };
        let path = root.join(rel);
        let existing = match fs::read_to_string(&path) {
            Ok(t) if t.trim().is_empty() => Ok(Value::Null),
            Ok(t) => serde_json::from_str::<Value>(&t).map_err(|_| ()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Value::Null),
            Err(e) if opencode => return Err(format!("can't read {rel} ({e}); init won't overwrite it")),
            Err(_) => Err(()),
        };
        // aspc's entries go last, and the last match wins, so an ask could
        // turn the user's own deny into a prompt. An ask for an action the
        // user denies something for stays with aspc's hook instead.
        let user_denies: Vec<String> = existing
            .as_ref()
            .ok()
            .and_then(|v| v.get("permissions"))
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter(|e| !previous.contains(e) && e.get("effect").and_then(Value::as_str) == Some("deny"))
            .filter_map(|e| e.get("action").and_then(Value::as_str).map(str::to_string))
            .collect();
        let native_ask = |r: &str| {
            opencode_entry(r).is_some_and(|(action, _)| !user_denies.iter().any(|a| glob_match(a, action)))
        };
        let new: Vec<Value> = if opencode {
            pairs
                .iter()
                .filter(|(r, d)| *d == "deny" || native_ask(r))
                .flat_map(|(r, d)| opencode_values(r, d))
                .collect()
        } else {
            Vec::new()
        };
        let absent = !path.exists();
        match existing.map(|v| merge_opencode(v, &previous, &new)) {
            // OpenCode retired and no config left: nothing to take out.
            Ok(Ok(_)) if !opencode && absent => {}
            Ok(Ok(merged)) => {
                let text = serde_json::to_string_pretty(&merged).map_err(|e| e.to_string())? + "\n";
                fs::write(&path, text).map_err(|e| e.to_string())?;
                if opencode {
                    written.push(rel.to_string());
                    let covered: Vec<Value> = asks.iter().filter(|r| native_ask(r)).map(|r| json!(r)).collect();
                    rec.insert("opencode".into(), Value::Array(covered));
                    rec.insert("opencode_entries".into(), Value::Array(new));
                } else {
                    written.push(format!("{rel} (aspc's permissions removed)"));
                }
            }
            failed => {
                match failed {
                    Ok(Err(e)) => eprintln!("warning: {rel}: {e}; init left it alone"),
                    _ if opencode => eprintln!(
                        "warning: {rel} has comments or isn't plain JSON, so init can't add aspc's permissions; \
                         asks in OpenCode will use `aspc approve` instead"
                    ),
                    _ => eprintln!(
                        "warning: {rel} has comments or isn't plain JSON, so init can't take out the \
                         permissions aspc added earlier; remove them by hand"
                    ),
                }
                // Keep track of what aspc added earlier, so a later init can
                // still take it out.
                if !previous.is_empty() {
                    rec.insert("opencode_entries".into(), Value::Array(previous));
                }
            }
        }
    }

    let path = root.join(RECORD);
    if rec.is_empty() {
        if path.exists() {
            fs::remove_file(&path).map_err(|e| format!("can't remove {RECORD}: {e}"))?;
        }
    } else {
        fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
        let text = serde_json::to_string_pretty(&Value::Object(rec)).map_err(|e| e.to_string())? + "\n";
        fs::write(&path, text).map_err(|e| e.to_string())?;
        written.push(RECORD.to_string());
    }
    Ok(written)
}

/// Does any agent in this OpenCode config have its own rules that could allow
/// `action`? Agents live under `agent` or `agents`; an agent whose rules
/// aren't in the list format, or an agent table aspc can't read, counts as yes.
fn agents_may_allow(cfg: &Value, action: &str) -> bool {
    ["agent", "agents"].iter().any(|key| match cfg.get(*key) {
        None | Some(Value::Null) => false,
        Some(Value::Object(agents)) => agents.values().any(|a| {
            if a.get("permission").is_some() {
                return true;
            }
            match a.get("permissions") {
                None | Some(Value::Null) => false,
                Some(Value::Array(list)) => list.iter().any(|e| {
                    let act = e.get("action").and_then(Value::as_str).unwrap_or("*");
                    glob_match(act, action) && e.get("effect").and_then(Value::as_str) == Some("allow")
                }),
                Some(_) => true,
            }
        }),
        Some(_) => true,
    })
}

/// The places OpenCode reads config and agent files from besides the
/// project's own `opencode.json`: the user's global config folder, and
/// `OPENCODE_CONFIG` / `OPENCODE_CONFIG_DIR` when set.
fn opencode_other_places(root: &Path) -> (Vec<std::path::PathBuf>, Vec<std::path::PathBuf>) {
    let mut dirs = vec![root.join(".opencode")];
    // Tests look at the project only, so a developer's own OpenCode setup
    // can't change what they see.
    if cfg!(test) {
        return (dirs, Vec::new());
    }
    if let Some(x) = std::env::var_os("XDG_CONFIG_HOME") {
        dirs.push(Path::new(&x).join("opencode"));
    }
    if let Some(h) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")) {
        dirs.push(Path::new(&h).join(".config/opencode"));
    }
    if let Some(d) = std::env::var_os("OPENCODE_CONFIG_DIR") {
        dirs.push(d.into());
    }
    let mut files: Vec<std::path::PathBuf> = dirs
        .iter()
        .filter(|d| !d.ends_with(".opencode"))
        .flat_map(|d| ["opencode.json", "opencode.jsonc", "config.json"].map(|f| d.join(f)))
        .collect();
    if let Some(f) = std::env::var_os("OPENCODE_CONFIG") {
        files.push(f.into());
    }
    (dirs, files)
}

/// Does any Markdown agent in this folder, or a folder under it, set
/// permissions? A folder or file that can't be read counts as yes, and so
/// does nesting deeper than aspc looks.
fn md_agent_sets_rules(dir: &Path, depth: usize) -> bool {
    let entries = match fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) => return e.kind() != std::io::ErrorKind::NotFound,
    };
    entries.into_iter().any(|e| {
        let Ok(e) = e else { return true };
        let p = e.path();
        // An entry aspc can't look at (a folder that lists but can't be
        // entered) counts as an agent with unknown rules.
        let Ok(meta) = fs::metadata(&p) else { return true };
        if meta.is_dir() {
            depth >= 8 || md_agent_sets_rules(&p, depth + 1)
        } else {
            p.extension().is_some_and(|x| x == "md")
                && fs::read_to_string(&p).map_or(true, |t| t.to_ascii_lowercase().contains("permission"))
        }
    })
}

/// Could an OpenCode agent defined outside the project's `opencode.json`
/// change what happens to `action`? The hook doesn't know which agent runs,
/// so an agent file (`agent/*.md`, `agents/*.md`) that sets permissions, an
/// agent in another config with rules that could allow it, or a config
/// aspc can't read all count as yes.
fn other_agents_may_allow(root: &Path, action: &str) -> bool {
    let (dirs, files) = opencode_other_places(root);
    agents_elsewhere_may_allow(&dirs, &files, action)
}

fn agents_elsewhere_may_allow(dirs: &[std::path::PathBuf], files: &[std::path::PathBuf], action: &str) -> bool {
    let agent_file_sets_rules =
        dirs.iter().flat_map(|d| [d.join("agent"), d.join("agents")]).any(|d| md_agent_sets_rules(&d, 0));
    agent_file_sets_rules
        || files.iter().any(|f| match fs::read_to_string(f) {
            Err(e) => e.kind() != std::io::ErrorKind::NotFound,
            Ok(t) => serde_json::from_str::<Value>(&t).map_or(true, |cfg| agents_may_allow(&cfg, action)),
        })
}

/// Has the Codex session that sent this call loaded aspc's rules? Codex reads
/// them at session start, so the session's transcript must be newer than the
/// rules file. Without a transcript to compare, the answer is no.
pub fn codex_rules_loaded(root: &Path, transcript: Option<&str>) -> bool {
    let Some(t) = transcript else { return false };
    // Creation time only: an old session's transcript keeps changing, so its
    // modified time says nothing about when the session read the rules.
    let when = |p: &Path| fs::metadata(p).ok().and_then(|m| m.created().ok());
    let (Some(rules), Some(started)) = (
        fs::metadata(root.join(CODEX_RULES)).ok().and_then(|m| m.modified().ok()),
        when(Path::new(t)),
    ) else {
        return false;
    };
    rules < started
}

/// Is this rules file only comment lines and `prefix_rule` blocks in the exact
/// shape init writes? Then a block found in it is one Codex runs, not text
/// inside a string or behind other code.
fn codex_rules_as_written(text: &str) -> bool {
    let s = r#""(?:[^"\\\n]|\\.)*""#;
    let block = format!(
        r#"\nprefix_rule\(\n    pattern = \[{s}(?:, {s})*\],\n    decision = "(?:prompt|forbidden)",\n    justification = {s},\n\)\n"#
    );
    let whole = regex::Regex::new(&format!("^(?:{block})*$")).unwrap();
    let code: String = text.lines().filter(|l| !l.starts_with('#')).map(|l| format!("{l}\n")).collect();
    whole.is_match(&code)
}

/// Will this tool prompt for this ask rule itself, because init copied it
/// into the tool's own settings? `tool` is "codex" or "opencode".
/// The record alone isn't enough: the tool's settings must still hold the
/// ask, with nothing of the user's after it that could win.
pub fn covers(root: &Path, tool: &str, rule: &str) -> bool {
    let rec = read_record(root);
    let recorded = rec.get(tool).and_then(Value::as_array).is_some_and(|a| a.iter().any(|v| v.as_str() == Some(rule)));
    if !recorded {
        return false;
    }
    match tool {
        "codex" => codex_block(rule, "ask").is_some_and(|b| {
            fs::read_to_string(root.join(CODEX_RULES)).is_ok_and(|t| codex_rules_as_written(&t) && t.contains(&b))
        }),
        "opencode" => {
            let rel = if root.join("opencode.jsonc").exists() { "opencode.jsonc" } else { "opencode.json" };
            let Some(cfg) = fs::read_to_string(root.join(rel)).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok())
            else {
                return false;
            };
            let Some(list) = cfg.get("permissions").and_then(Value::as_array).cloned() else { return false };
            // An agent's own rules come after these and the hook doesn't know
            // which agent runs, so any agent rule that could allow the action
            // ends the cover.
            let action = opencode_entry(rule).map_or("", |(a, _)| a);
            if agents_may_allow(&cfg, action) || other_agents_may_allow(root, action) {
                return false;
            }
            let ours = record_list(&rec, "opencode_entries");
            let wanted = opencode_values(rule, "ask");
            !wanted.is_empty()
                && wanted.iter().all(|w| {
                    list.iter()
                        .rposition(|e| e == w)
                        .is_some_and(|i| list[i + 1..].iter().all(|e| ours.contains(e) || cannot_allow(e, w)))
                })
        }
        _ => false,
    }
}

/// An entry after aspc's ask that can't let the call through: it's for
/// another action, or it asks or denies too.
fn cannot_allow(e: &Value, want: &Value) -> bool {
    let action = e.get("action").and_then(Value::as_str).unwrap_or("*");
    let effect = e.get("effect").and_then(Value::as_str).unwrap_or("");
    !glob_match(action, want["action"].as_str().unwrap_or("")) || effect == "ask" || effect == "deny"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codex_patterns_only_for_plain_prefixes() {
        assert_eq!(codex_pattern("Bash(npm install:*)"), Some(vec!["npm".into(), "install".into()]));
        assert_eq!(codex_pattern("Bash(git push)"), None);
        assert_eq!(codex_pattern("Bash(rm -rf *:*)"), None);
        assert_eq!(codex_pattern("Edit(**/*.aspc)"), None);
        let text = codex_rules_text("MARK", &[("Bash(npm install:*)".into(), "ask"), ("Bash(git push:*)".into(), "deny")]);
        assert!(text.contains("pattern = [\"npm\", \"install\"],\n    decision = \"prompt\""));
        assert!(text.contains("pattern = [\"git\", \"push\"],\n    decision = \"forbidden\""));
    }

    #[test]
    fn opencode_asks_never_weaken_the_users_deny() {
        let dir = std::env::temp_dir().join(format!("aspc-native-deny-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let user_deny = json!({ "action": "shell", "resource": "rm *", "effect": "deny" });
        fs::write(dir.join("opencode.json"), json!({ "permissions": [user_deny.clone()] }).to_string()).unwrap();
        let asks = vec!["Bash".to_string(), "Edit(*.aspc)".to_string()];
        write_native(&dir, "MARK", &asks, &[], false, true).unwrap();
        let cfg: Value = serde_json::from_str(&fs::read_to_string(dir.join("opencode.json")).unwrap()).unwrap();
        let list = cfg["permissions"].as_array().unwrap();
        // The shell ask would come after the user's deny and win, so it isn't written.
        assert!(!list.iter().any(|e| e["action"] == "shell" && e["effect"] == "ask"), "{list:?}");
        assert!(list.contains(&user_deny));
        assert!(list.iter().any(|e| e["action"] == "edit" && e["effect"] == "ask"));
        assert!(!covers(&dir, "opencode", "Bash"));
        assert!(covers(&dir, "opencode", "Edit(*.aspc)"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn unreadable_native_settings_are_left_alone() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("aspc-native-unread-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join(".codex/rules")).unwrap();
        fs::write(dir.join(CODEX_RULES), "someone's rules\n").unwrap();
        fs::write(dir.join("opencode.json"), "{\"theirs\": 1}").unwrap();
        for f in [CODEX_RULES, "opencode.json"] {
            fs::set_permissions(dir.join(f), fs::Permissions::from_mode(0o200)).unwrap();
        }
        // Root can read anything; the check only means something otherwise.
        if fs::read_to_string(dir.join(CODEX_RULES)).is_err() {
            // Either a warning or an error is fine; what matters is that nothing is overwritten.
            let _ = write_native(&dir, "MARK", &["Bash".to_string()], &[], true, true);
            for f in [CODEX_RULES, "opencode.json"] {
                fs::set_permissions(dir.join(f), fs::Permissions::from_mode(0o600)).unwrap();
            }
            assert_eq!(fs::read_to_string(dir.join(CODEX_RULES)).unwrap(), "someone's rules\n");
            assert_eq!(fs::read_to_string(dir.join("opencode.json")).unwrap(), "{\"theirs\": 1}");
            assert!(!covers(&dir, "codex", "Bash") && !covers(&dir, "opencode", "Bash"));
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn native_cover_needs_the_settings_to_still_ask() {
        let dir = std::env::temp_dir().join(format!("aspc-native-stale-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let asks = vec!["Bash(npm install:*)".to_string()];
        write_native(&dir, "MARK", &asks, &[], true, true).unwrap();
        assert!(covers(&dir, "codex", &asks[0]) && covers(&dir, "opencode", &asks[0]));
        let cfg: Value = serde_json::from_str(&fs::read_to_string(dir.join("opencode.json")).unwrap()).unwrap();
        // The bare command gets an entry of its own.
        assert!(cfg["permissions"].as_array().unwrap().iter().any(|e| e["resource"] == "npm install"));
        // A user's allow after aspc's ask, or a removed rules file, ends the cover.
        let mut list = cfg["permissions"].as_array().unwrap().clone();
        list.push(json!({ "action": "shell", "resource": "*", "effect": "allow" }));
        fs::write(dir.join("opencode.json"), json!({ "permissions": list }).to_string()).unwrap();
        fs::remove_file(dir.join(CODEX_RULES)).unwrap();
        assert!(!covers(&dir, "codex", &asks[0]) && !covers(&dir, "opencode", &asks[0]));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn root_files_agents_and_codex_sessions() {
        let dir = std::env::temp_dir().join(format!("aspc-native-root-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let asks = vec!["Read(secret.txt)".to_string(), "Bash(git push:*)".to_string()];
        write_native(&dir, "MARK", &asks, &[], true, true).unwrap();
        let cfg: Value = serde_json::from_str(&fs::read_to_string(dir.join("opencode.json")).unwrap()).unwrap();
        let list = cfg["permissions"].as_array().unwrap();
        assert!(list.iter().any(|e| e["resource"] == "secret.txt") && list.iter().any(|e| e["resource"] == "**/secret.txt"));
        assert!(covers(&dir, "opencode", &asks[1]));
        // A custom agent that allows shell commands could win over the ask.
        let mut with_agent = cfg.clone();
        with_agent["agent"] = json!({ "ship": { "permissions": [{ "action": "shell", "resource": "git push *", "effect": "allow" }] } });
        fs::write(dir.join("opencode.json"), with_agent.to_string()).unwrap();
        assert!(!covers(&dir, "opencode", &asks[1]));
        assert!(covers(&dir, "opencode", &asks[0]));
        // The same under `agents`, and an agent table in another shape.
        let mut plural = cfg.clone();
        plural["agents"] = json!({ "ship": { "permissions": [{ "action": "*", "effect": "allow" }] } });
        fs::write(dir.join("opencode.json"), plural.to_string()).unwrap();
        assert!(!covers(&dir, "opencode", &asks[1]));
        plural["agents"] = json!(["ship"]);
        fs::write(dir.join("opencode.json"), plural.to_string()).unwrap();
        assert!(!covers(&dir, "opencode", &asks[1]));
        // A Markdown agent that sets permissions could win too; one that
        // doesn't leaves the cover alone.
        fs::write(dir.join("opencode.json"), cfg.to_string()).unwrap();
        fs::create_dir_all(dir.join(".opencode/agent")).unwrap();
        fs::write(dir.join(".opencode/agent/docs.md"), "---\ndescription: writes docs\n---\nWrite docs.\n").unwrap();
        assert!(covers(&dir, "opencode", &asks[1]));
        fs::write(dir.join(".opencode/agent/ship.md"), "---\npermission:\n  bash: allow\n---\nShip it.\n").unwrap();
        assert!(!covers(&dir, "opencode", &asks[1]));
        fs::remove_file(dir.join(".opencode/agent/ship.md")).unwrap();
        // Agents in subfolders count too.
        fs::create_dir_all(dir.join(".opencode/agents/team")).unwrap();
        fs::write(dir.join(".opencode/agents/team/ship.md"), "---\npermission:\n  bash: allow\n---\n").unwrap();
        assert!(!covers(&dir, "opencode", &asks[1]));
        fs::remove_dir_all(dir.join(".opencode/agents")).unwrap();
        assert!(covers(&dir, "opencode", &asks[1]));
        // A folder that lists but can't be entered keeps the ask (root can
        // enter anything, so this part only runs as a normal user).
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let agents = dir.join(".opencode/agents");
            fs::create_dir_all(agents.join("team")).unwrap();
            fs::set_permissions(&agents, fs::Permissions::from_mode(0o444)).unwrap();
            if fs::metadata(agents.join("team")).is_err() {
                assert!(!covers(&dir, "opencode", &asks[1]));
            }
            fs::set_permissions(&agents, fs::Permissions::from_mode(0o755)).unwrap();
            fs::remove_dir_all(&agents).unwrap();
        }
        // A folder aspc can't look into keeps the ask.
        fs::write(dir.join(".opencode/agents"), "not a folder").unwrap();
        assert!(!covers(&dir, "opencode", &asks[1]));
        fs::remove_dir_all(dir.join(".opencode")).unwrap();
        // The user's global config counts the same way.
        let global = dir.join("global");
        fs::create_dir_all(&global).unwrap();
        let conf = global.join("opencode.json");
        assert!(!agents_elsewhere_may_allow(std::slice::from_ref(&global), std::slice::from_ref(&conf), "shell"));
        fs::write(&conf, json!({ "agent": { "ship": { "permissions": [{ "action": "sh*", "effect": "allow" }] } } }).to_string()).unwrap();
        assert!(agents_elsewhere_may_allow(std::slice::from_ref(&global), std::slice::from_ref(&conf), "shell"));
        fs::write(&conf, "{ // a comment aspc can't read\n}").unwrap();
        assert!(agents_elsewhere_may_allow(std::slice::from_ref(&global), std::slice::from_ref(&conf), "shell"));
        // A Codex session is trusted only when it started after the rules.
        assert!(!codex_rules_loaded(&dir, None));
        let missing = dir.join("missing.jsonl");
        assert!(!codex_rules_loaded(&dir, missing.to_str()));
        let older = dir.join("old.jsonl");
        fs::write(&older, "").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        write_native(&dir, "MARK", &asks, &[], true, false).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        // An old session that keeps writing its transcript is still old.
        fs::write(&older, "more\n").unwrap();
        assert!(!codex_rules_loaded(&dir, older.to_str()));
        let newer = dir.join("new.jsonl");
        fs::write(&newer, "").unwrap();
        // Where the file system keeps no creation time, nothing counts as newer.
        let has_birth = fs::metadata(&newer).unwrap().created().is_ok();
        assert_eq!(codex_rules_loaded(&dir, newer.to_str()), has_birth);
        // The block only counts as written by init, not quoted inside a string.
        assert!(covers(&dir, "codex", &asks[1]));
        let block = codex_block(&asks[1], "ask").unwrap();
        fs::write(dir.join(CODEX_RULES), format!("# MARK\n\"\"\"{block}\"\"\"\n")).unwrap();
        assert!(!covers(&dir, "codex", &asks[1]));
        fs::write(dir.join(CODEX_RULES), format!("# MARK\nif False:{block}")).unwrap();
        assert!(!covers(&dir, "codex", &asks[1]));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn wildcard_user_denies_and_unreadable_settings() {
        assert!(glob_match("sh*", "shell") && glob_match("*", "edit") && glob_match("s?ell", "shell"));
        assert!(!glob_match("sh", "shell") && !glob_match("e*t", "edits"));
        let dir = std::env::temp_dir().join(format!("aspc-native-glob-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("opencode.json"), json!({ "permissions": [{ "action": "sh*", "resource": "*", "effect": "deny" }] }).to_string()).unwrap();
        write_native(&dir, "MARK", &["Bash".to_string()], &["Bash(rm:*)".to_string()], false, true).unwrap();
        let cfg: Value = serde_json::from_str(&fs::read_to_string(dir.join("opencode.json")).unwrap()).unwrap();
        assert!(!cfg["permissions"].as_array().unwrap().iter().any(|e| e["effect"] == "ask"));
        // When the file later can't be used, what aspc wrote stays recorded.
        fs::write(dir.join("opencode.json"), "// comment\n{}").unwrap();
        write_native(&dir, "MARK", &[], &[], false, true).unwrap();
        assert_eq!(record_list(&read_record(&dir), "opencode_entries").len(), 2);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn opencode_entries_and_merge_keep_the_users_own() {
        assert_eq!(opencode_entry("Bash(npm install:*)"), Some(("shell", "npm install *".into())));
        assert_eq!(opencode_entry("Edit(**/*.aspc)"), Some(("edit", "**/*.aspc".into())));
        assert_eq!(opencode_entry("Read(.env)"), Some(("read", "**/.env".into())));
        assert_eq!(opencode_entry("Edit(src/secret/**)"), None);
        assert_eq!(opencode_entry("WebFetch"), None);
        let user = json!({ "action": "shell", "resource": "*", "effect": "allow" });
        let old = json!({ "action": "shell", "resource": "old *", "effect": "ask" });
        let new = json!({ "action": "shell", "resource": "npm install *", "effect": "ask" });
        let cfg = json!({ "model": "x", "permissions": [user, old] });
        let merged = merge_opencode(cfg, std::slice::from_ref(&old), std::slice::from_ref(&new)).unwrap();
        assert_eq!(merged["model"], "x");
        assert_eq!(merged["permissions"], json!([user, new]));
    }

    #[test]
    fn merge_takes_out_one_copy_of_each_aspc_entry() {
        let same = json!({ "action": "shell", "resource": "npm install *", "effect": "ask" });
        // The user wrote the same entry aspc writes; aspc's copy is the last one.
        let cfg = json!({ "permissions": [same, same] });
        let merged = merge_opencode(cfg, std::slice::from_ref(&same), &[]).unwrap();
        assert_eq!(merged["permissions"], json!([same]));
    }

    #[test]
    fn dropped_tools_lose_aspcs_rules() {
        let dir = std::env::temp_dir().join(format!("aspc-native-drop-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let user = json!({ "action": "shell", "resource": "*", "effect": "allow" });
        fs::write(dir.join("opencode.json"), json!({ "permissions": [user] }).to_string()).unwrap();
        let asks = vec!["Bash(npm install:*)".to_string()];
        write_native(&dir, "MARK", &asks, &[], true, true).unwrap();
        assert!(dir.join(CODEX_RULES).exists());
        write_native(&dir, "MARK", &asks, &[], false, false).unwrap();
        assert!(!dir.join(CODEX_RULES).exists());
        let cfg: Value = serde_json::from_str(&fs::read_to_string(dir.join("opencode.json")).unwrap()).unwrap();
        assert_eq!(cfg["permissions"], json!([user]));
        assert!(!dir.join(RECORD).exists());
        // A Codex rules file someone else wrote is never removed.
        fs::write(dir.join(CODEX_RULES), "prefix_rule(pattern = [\"ls\"])\n").unwrap();
        write_native(&dir, "MARK", &asks, &[], false, false).unwrap();
        assert!(dir.join(CODEX_RULES).exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn ownership_survives_a_config_init_cant_parse() {
        let dir = std::env::temp_dir().join(format!("aspc-native-keep-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let asks = vec!["Bash(npm install:*)".to_string()];
        write_native(&dir, "MARK", &asks, &[], false, true).unwrap();
        let good = fs::read_to_string(dir.join("opencode.json")).unwrap();
        // Someone adds a comment; init can't edit the file, but still knows
        // which entries are aspc's for when the file is plain JSON again.
        fs::write(dir.join("opencode.json"), format!("// mine\n{good}")).unwrap();
        write_native(&dir, "MARK", &asks, &[], false, false).unwrap();
        assert!(!record_list(&read_record(&dir), "opencode_entries").is_empty());
        fs::write(dir.join("opencode.json"), &good).unwrap();
        write_native(&dir, "MARK", &asks, &[], false, false).unwrap();
        let cfg: Value = serde_json::from_str(&fs::read_to_string(dir.join("opencode.json")).unwrap()).unwrap();
        assert_eq!(cfg["permissions"], json!([]));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn write_native_records_what_the_tools_will_ask() {
        let dir = std::env::temp_dir().join(format!("aspc-native-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("opencode.json"), "{\"permissions\":[{\"action\":\"shell\",\"resource\":\"*\",\"effect\":\"allow\"}]}").unwrap();
        let asks = vec!["Bash(npm install:*)".to_string(), "Edit(src/x/**)".to_string()];
        let denies = vec!["Bash(git push --force:*)".to_string()];
        write_native(&dir, "MARK", &asks, &denies, true, true).unwrap();
        assert!(covers(&dir, "codex", "Bash(npm install:*)"));
        assert!(!covers(&dir, "codex", "Edit(src/x/**)"));
        assert!(covers(&dir, "opencode", "Bash(npm install:*)"));
        assert!(!covers(&dir, "opencode", "Edit(src/x/**)"));
        // Running init again replaces aspc's entries instead of adding more.
        write_native(&dir, "MARK", &asks, &denies, true, true).unwrap();
        let cfg: Value = serde_json::from_str(&fs::read_to_string(dir.join("opencode.json")).unwrap()).unwrap();
        assert_eq!(cfg["permissions"].as_array().unwrap().len(), 5);
        assert_eq!(cfg["permissions"][0]["effect"], "allow");
        let rules = fs::read_to_string(dir.join(CODEX_RULES)).unwrap();
        assert!(rules.contains("forbidden") && rules.contains("prompt"));
        let _ = fs::remove_dir_all(&dir);
    }
}
