//! One-time approvals for tools whose hooks can't ask the user (Codex, Cline,
//! OpenCode). An `ask` there is refused with a short code; the user runs
//! `aspc approve <code>` in their own terminal, and the agent's next try of
//! the very same action goes through once. Agents can't approve themselves:
//! the built-in guard refuses `aspc approve` and edits under `.aspc/`.

use crate::hook::HookEvent;
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// How long an approval waits for the agent's retry.
pub const VALID_SECS: u64 = 15 * 60;

/// The code for one action: the tool, its command, every path it touches,
/// the text it writes or replaces in each, and the task it belongs to. A
/// retry of the very same action gets the same code; an edit with other
/// content, or the same edit from another task, needs its own approval.
pub fn code_for(ev: &HookEvent) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut feed = |s: Option<&str>| {
        // A tag byte keeps "no value" apart from "empty value".
        let tag = if s.is_some() { 1u8 } else { 2u8 };
        for b in std::iter::once(tag).chain(s.unwrap_or("").bytes()).chain(std::iter::once(0u8)) {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
    };
    feed(ev.tool.as_deref());
    feed(ev.cmd.as_deref());
    feed(ev.path.as_deref());
    feed(ev.file.as_deref());
    feed(ev.replaced.as_deref());
    feed(ev.task_id.as_deref());
    for (i, p) in ev.extra_paths.iter().enumerate() {
        feed(Some(p));
        let (file, replaced) = ev.extra_edits.get(i).cloned().unwrap_or((None, None));
        feed(file.as_deref());
        feed(replaced.as_deref());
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

/// Holds an exclusive lock on `.aspc/approvals.lock`, so two hook calls (or a
/// hook and `aspc approve`) never read and rewrite the approvals at once. The
/// lock is a file of its own because the approvals file is replaced whole on
/// every write. It is released when this is dropped.
struct Locked {
    _lock: File,
    path: PathBuf,
}

impl Locked {
    fn read(&self) -> std::io::Result<String> {
        match std::fs::read_to_string(&self.path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
            r => r,
        }
    }

    /// Writes a temporary file, syncs it and renames it over the old one, so
    /// a crash leaves either the old approvals or the new ones, never half.
    fn rewrite(&self, text: &str) -> std::io::Result<()> {
        let tmp = self.path.with_file_name(format!("approvals.{}.tmp", std::process::id()));
        let written = (|| {
            let mut f = File::create(&tmp)?;
            f.write_all(text.as_bytes())?;
            f.sync_all()
        })();
        if let Err(e) = written.and_then(|()| std::fs::rename(&tmp, &self.path)) {
            let _ = std::fs::remove_file(&tmp);
            return Err(e);
        }
        Ok(())
    }
}

/// With `create` false there must already be an approvals file.
fn open_locked(root: &Path, create: bool) -> std::io::Result<Locked> {
    let path = file(root);
    if !create && !path.is_file() {
        return Err(std::io::ErrorKind::NotFound.into());
    }
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(root.join(".aspc").join("approvals.lock"))?;
    lock.lock()?;
    Ok(Locked { _lock: lock, path })
}

/// Uses up a fresh approval for `code`, if there is one. Expired entries are
/// dropped on the way. Returns true only once the approval is spent: if the
/// file can't be locked or rewritten, nothing is allowed.
pub fn take(root: &Path, code: &str) -> bool {
    let Ok(f) = open_locked(root, false) else {
        return false;
    };
    let Ok(text) = f.read() else {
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
    if rest == text {
        return found;
    }
    f.rewrite(&rest).is_ok() && found
}

/// Records the user's approval of `code` (from `aspc approve`).
pub fn add(root: &Path, code: &str) -> Result<(), String> {
    let code = code.trim().trim_matches('`').to_ascii_lowercase();
    if !valid_code(&code) {
        return Err(format!("`{code}` is not an aspc approval code (8 letters and digits from 0-9 and a-f)"));
    }
    let dir = root.join(".aspc");
    std::fs::create_dir_all(&dir).map_err(|e| format!("can't create {}: {e}", dir.display()))?;
    let path = file(root);
    let f = open_locked(root, true).map_err(|e| format!("can't lock {}: {e}", path.display()))?;
    let mut text = f.read().map_err(|e| format!("can't read {}: {e}", path.display()))?;
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    text.push_str(&format!("{code} {}\n", now()));
    f.rewrite(&text).map_err(|e| format!("can't write {}: {e}", path.display()))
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

    #[test]
    fn approval_covers_the_reviewed_content_only() {
        let edit = |new: &str| HookEvent {
            tool: Some("Edit".into()),
            path: Some("src/a.ts".into()),
            file: Some(new.into()),
            replaced: Some("old".into()),
            task_id: Some("t1".into()),
            ..Default::default()
        };
        assert_eq!(code_for(&edit("new")), code_for(&edit("new")));
        assert_ne!(code_for(&edit("new")), code_for(&edit("other")));
        let other_task = HookEvent { task_id: Some("t2".into()), ..edit("new") };
        assert_ne!(code_for(&edit("new")), code_for(&other_task));
        let patch = |b: &str| HookEvent {
            extra_paths: vec!["src/b.ts".into()],
            extra_edits: vec![(Some(b.into()), Some(String::new()))],
            ..edit("new")
        };
        assert_ne!(code_for(&patch("x")), code_for(&patch("y")));
    }

    #[test]
    fn concurrent_takes_spend_one_approval_once() {
        let d = std::env::temp_dir().join(format!("aspc-approve-race-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        for _ in 0..20 {
            add(&d, "0123abcd").unwrap();
            let wins: usize = std::thread::scope(|s| {
                let hs: Vec<_> = (0..8).map(|_| s.spawn(|| take(&d, "0123abcd") as usize)).collect();
                hs.into_iter().map(|h| h.join().unwrap()).sum()
            });
            assert_eq!(wins, 1);
        }
        let _ = std::fs::remove_dir_all(&d);
    }
}
