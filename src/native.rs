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
        let Some(words) = codex_pattern(rule) else { continue };
        let pattern: Vec<String> = words.iter().map(|w| starlark(w)).collect();
        out.push_str(&format!(
            "\nprefix_rule(\n    pattern = [{}],\n    decision = \"{}\",\n    justification = {},\n)\n",
            pattern.join(", "),
            if *decision == "deny" { "forbidden" } else { "prompt" },
            starlark(&format!("aspc: {rule}")),
        ));
    }
    out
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

fn opencode_value(rule: &str, decision: &str) -> Option<Value> {
    let (action, resource) = opencode_entry(rule)?;
    Some(json!({ "action": action, "resource": resource, "effect": decision }))
}

/// Merges aspc's entries into an OpenCode config: drops the ones aspc wrote
/// last time (`previous`), keeps the user's, appends the new ones last.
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
    list.retain(|e| !previous.contains(e));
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

    if codex {
        let path = root.join(CODEX_RULES);
        let ours = fs::read_to_string(&path).map(|t| t.contains(mark)).unwrap_or(true);
        if ours {
            fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
            fs::write(&path, codex_rules_text(mark, &pairs)).map_err(|e| e.to_string())?;
            written.push(CODEX_RULES.to_string());
            let covered: Vec<Value> =
                asks.iter().filter(|r| codex_pattern(r).is_some()).map(|r| json!(r)).collect();
            rec.insert("codex".into(), Value::Array(covered));
        } else {
            eprintln!("warning: {CODEX_RULES} exists and isn't aspc's; init left it alone");
        }
    }

    if opencode {
        let rel = if root.join("opencode.jsonc").exists() { "opencode.jsonc" } else { "opencode.json" };
        let path = root.join(rel);
        let existing = match fs::read_to_string(&path) {
            Ok(t) if t.trim().is_empty() => Ok(Value::Null),
            Ok(t) => serde_json::from_str::<Value>(&t).map_err(|_| ()),
            Err(_) => Ok(Value::Null),
        };
        let new: Vec<Value> = pairs.iter().filter_map(|(r, d)| opencode_value(r, d)).collect();
        let previous = record_list(&prev, "opencode_entries");
        match existing.map(|v| merge_opencode(v, &previous, &new)) {
            Ok(Ok(merged)) => {
                let text = serde_json::to_string_pretty(&merged).map_err(|e| e.to_string())? + "\n";
                fs::write(&path, text).map_err(|e| e.to_string())?;
                written.push(rel.to_string());
                let covered: Vec<Value> =
                    asks.iter().filter(|r| opencode_entry(r).is_some()).map(|r| json!(r)).collect();
                rec.insert("opencode".into(), Value::Array(covered));
                rec.insert("opencode_entries".into(), Value::Array(new));
            }
            Ok(Err(e)) => eprintln!("warning: {rel}: {e}; init left it alone"),
            Err(()) => eprintln!(
                "warning: {rel} has comments or isn't plain JSON, so init can't add aspc's permissions; \
                 asks in OpenCode will use `aspc approve` instead"
            ),
        }
    }

    let path = root.join(RECORD);
    if rec.is_empty() {
        let _ = fs::remove_file(&path);
    } else {
        fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
        let text = serde_json::to_string_pretty(&Value::Object(rec)).map_err(|e| e.to_string())? + "\n";
        fs::write(&path, text).map_err(|e| e.to_string())?;
        written.push(RECORD.to_string());
    }
    Ok(written)
}

/// Will this tool prompt for this ask rule itself, because init copied it
/// into the tool's own settings? `tool` is "codex" or "opencode".
pub fn covers(root: &Path, tool: &str, rule: &str) -> bool {
    read_record(root)
        .get(tool)
        .and_then(Value::as_array)
        .is_some_and(|a| a.iter().any(|v| v.as_str() == Some(rule)))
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
        assert_eq!(cfg["permissions"].as_array().unwrap().len(), 3);
        assert_eq!(cfg["permissions"][0]["effect"], "allow");
        let rules = fs::read_to_string(dir.join(CODEX_RULES)).unwrap();
        assert!(rules.contains("forbidden") && rules.contains("prompt"));
        let _ = fs::remove_dir_all(&dir);
    }
}
