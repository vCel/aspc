//! One-time approvals for tools whose hooks can't ask the user (Codex, Cline,
//! OpenCode). An `ask` there is refused with a short code; the user runs
//! `aspc approve <code>` in their own terminal, and the agent's next try of
//! the very same action goes through once. Agents can't approve themselves:
//! the built-in guard refuses `aspc approve` and edits under `.aspc/`.

use crate::hook::HookEvent;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// How long an approval waits for the agent's retry.
pub const VALID_SECS: u64 = 15 * 60;

/// The code for one action: the tool, its command and every path it touches.
pub fn code_for(ev: &HookEvent) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut feed = |s: &str| {
        for b in s.bytes().chain(std::iter::once(0u8)) {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
    };
    feed(ev.tool.as_deref().unwrap_or(""));
    feed(ev.cmd.as_deref().unwrap_or(""));
    feed(ev.path.as_deref().unwrap_or(""));
    for p in &ev.extra_paths {
        feed(p);
    }
    format!("{:08x}", (h ^ (h >> 32)) as u32)
}

fn file(root: &Path) -> PathBuf {
    root.join(".aspc").join("approvals")
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn valid_code(code: &str) -> bool {
    code.len() == 8 && code.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Uses up a fresh approval for `code`, if there is one. Expired entries are
/// dropped on the way.
pub fn take(root: &Path, code: &str) -> bool {
    let path = file(root);
    let Ok(text) = std::fs::read_to_string(&path) else {
        return false;
    };
    let t = now();
    let mut found = false;
    let mut keep = Vec::new();
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        let (Some(c), Some(ts)) = (parts.next(), parts.next().and_then(|s| s.parse::<u64>().ok())) else {
            continue;
        };
        if t.saturating_sub(ts) > VALID_SECS {
            continue;
        }
        if !found && c == code {
            found = true;
            continue;
        }
        keep.push(line.to_string());
    }
    let rest = if keep.is_empty() { String::new() } else { keep.join("\n") + "\n" };
    let _ = std::fs::write(&path, rest);
    found
}

/// Records the user's approval of `code` (from `aspc approve`).
pub fn add(root: &Path, code: &str) -> Result<(), String> {
    let code = code.trim().trim_matches('`').to_ascii_lowercase();
    if !valid_code(&code) {
        return Err(format!("`{code}` is not an aspc approval code (8 letters and digits from 0-9 and a-f)"));
    }
    let dir = root.join(".aspc");
    std::fs::create_dir_all(&dir).map_err(|e| format!("can't create {}: {e}", dir.display()))?;
    let mut text = std::fs::read_to_string(file(root)).unwrap_or_default();
    text.push_str(&format!("{code} {}\n", now()));
    std::fs::write(file(root), text).map_err(|e| format!("can't write {}: {e}", file(root).display()))
}

/// The project root for `aspc approve` run anywhere inside it: the nearest
/// folder up from `start` that has `.aspc/hook.sh`, else `start`.
pub fn find_root(start: &Path) -> PathBuf {
    let abs = std::fs::canonicalize(start).unwrap_or_else(|_| start.to_path_buf());
    let mut dir = Some(abs.as_path());
    while let Some(d) = dir {
        if d.join(".aspc").join("hook.sh").is_file() {
            return d.to_path_buf();
        }
        dir = d.parent();
    }
    start.to_path_buf()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn approval_is_used_once_and_matches_the_action() {
        let d = std::env::temp_dir().join(format!("aspc-approve-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let ev = HookEvent { tool: Some("Bash".into()), cmd: Some("git push".into()), ..Default::default() };
        let other = HookEvent { tool: Some("Bash".into()), cmd: Some("git push -f".into()), ..Default::default() };
        let code = code_for(&ev);
        assert_ne!(code, code_for(&other));
        assert!(!take(&d, &code));
        add(&d, &code).unwrap();
        assert!(!take(&d, &code_for(&other)));
        assert!(take(&d, &code));
        assert!(!take(&d, &code));
        assert!(add(&d, "nope").is_err());
        let _ = std::fs::remove_dir_all(&d);
    }
}
