//! Path helpers shared by the hook, MCP server, checker and loader.
//!
//! Every path that reaches a glob is first normalized relative to the repo root,
//! so `./src/a.rs`, `src/a.rs` and `/abs/repo/src/a.rs` all compare the same, and
//! paths that climb out of the root never pass as being inside it.

use std::path::{Component, Path, PathBuf};

/// Lexically cleans a path: drops `.`, resolves `..` against earlier parts.
/// Never touches the filesystem, so it works for files that don't exist yet.
pub fn clean(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                // Only pop a normal component; `..` past the root of an absolute
                // path stays at the root, and leading `..` on a relative path is kept.
                let popped = matches!(out.components().next_back(), Some(Component::Normal(_)));
                if popped {
                    out.pop();
                } else if !out.has_root() {
                    out.push("..");
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

pub fn to_posix(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

/// Root as both given (cleaned, absolute) and canonical, so paths reported by a
/// harness match whichever spelling it uses (e.g. `/tmp` vs `/private/tmp`).
pub struct RootPaths {
    pub given: PathBuf,
    pub canon: PathBuf,
}

impl RootPaths {
    pub fn new(root: &Path) -> Self {
        let abs = if root.is_absolute() {
            root.to_path_buf()
        } else {
            std::env::current_dir().unwrap_or_default().join(root)
        };
        let given = clean(&abs);
        let canon = std::fs::canonicalize(&given).unwrap_or_else(|_| given.clone());
        Self { given, canon }
    }

    /// Normalizes `raw` to a root-relative POSIX path (`src/a.rs`, or `.` for the
    /// root itself). Paths outside the root come back as `Err(absolute_posix)`.
    pub fn relativize(&self, raw: &str) -> Result<String, String> {
        let raw = raw.replace('\\', "/");
        let p = Path::new(&raw);
        let abs = if p.is_absolute() {
            clean(p)
        } else {
            clean(&self.given.join(p))
        };
        for base in [&self.given, &self.canon] {
            if let Ok(rel) = abs.strip_prefix(base) {
                let s = to_posix(rel);
                return Ok(if s.is_empty() { ".".into() } else { s });
            }
        }
        // The file may not exist yet; try canonicalizing its nearest existing parent.
        if let Some(parent) = abs.parent()
            && let Ok(cp) = std::fs::canonicalize(parent) {
                let full = cp.join(abs.file_name().unwrap_or_default());
                if let Ok(rel) = full.strip_prefix(&self.canon) {
                    return Ok(to_posix(rel));
                }
            }
        Err(to_posix(&abs))
    }

    /// Normalizes and returns `None` for paths outside the root.
    pub fn inside(&self, raw: &str) -> Option<String> {
        self.relativize(raw).ok()
    }
}

/// Every file under `root` that a check should see: honours `.gitignore`,
/// includes dotfiles (so `.github/` and `.env` files are checked), skips `.git/`.
pub fn walk_files(root: &Path) -> Vec<PathBuf> {
    ignore::WalkBuilder::new(root)
        .hidden(false)
        // `.aspc/cache` is aspc's own scratch space, never source to check.
        .filter_entry(|e| e.file_name() != ".git" && !e.path().ends_with(".aspc/cache"))
        .build()
        .flatten()
        .filter(|e| e.file_type().is_some_and(|t| t.is_file()))
        .map(|e| e.into_path())
        .collect()
}

/// Normalizes an event path for matching: root-relative when inside the root,
/// cleaned absolute otherwise (so relative globs can't match it).
pub fn normalize_event_path(root: &RootPaths, raw: &str) -> String {
    if raw.trim().is_empty() {
        return String::new();
    }
    match root.relativize(raw) {
        Ok(rel) => rel,
        Err(abs) => abs,
    }
}

/// Returns `path` relative to `scope` (a root-relative folder), or `None` when
/// the path isn't under that folder.
pub fn strip_scope<'a>(path: &'a str, scope: &str) -> Option<&'a str> {
    if scope.is_empty() || scope == "." {
        return Some(path);
    }
    path.strip_prefix(scope)
        .and_then(|rest| rest.strip_prefix('/'))
}

/// True for paths an agent must not edit without the architect's approval.
/// Settings folders count at any depth, because `aspc init` can set up a
/// project below the repository root (`sub/.codex/hooks.json`).
pub fn is_protected(rel: &str) -> bool {
    let rel = rel.trim_start_matches("./");
    if rel.ends_with(".aspc") {
        return true;
    }
    std::iter::once(rel)
        .chain(rel.match_indices('/').map(|(i, _)| &rel[i + 1..]))
        .any(protected_from_here)
}

/// The protected names, matched from the start of `rel`.
fn protected_from_here(rel: &str) -> bool {
    rel == ".aspc"
        || rel.starts_with(".aspc/")
        || rel == ".claude"
        || rel.starts_with(".claude/")
        || rel.starts_with(".git/hooks/")
        // other coding tools' hook settings, which run aspc
        || rel == ".codex"
        || rel.starts_with(".codex/")
        || rel == ".zcode"
        || rel.starts_with(".zcode/")
        || rel == "zcode.json"
        || rel.starts_with(".clinerules/hooks/")
        || rel == ".agents/hooks.json"
        || rel.starts_with(".opencode/plugins/")
        // the permission settings init writes aspc's asks into
        || rel == "opencode.json"
        || rel == "opencode.jsonc"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_resolves_dots() {
        assert_eq!(clean(Path::new("a/./b/../c")), PathBuf::from("a/c"));
        assert_eq!(clean(Path::new("../x")), PathBuf::from("../x"));
        assert_eq!(clean(Path::new("/a/../../b")), PathBuf::from("/b"));
    }

    #[test]
    fn relativize_inside_and_outside() {
        let dir = std::env::temp_dir().join(format!("aspc-paths-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let root = RootPaths::new(&dir);
        assert_eq!(root.relativize("./src/a.rs").unwrap(), "src/a.rs");
        assert_eq!(root.relativize("src/../src/a.rs").unwrap(), "src/a.rs");
        let abs = format!("{}/src/b.rs", dir.display());
        assert_eq!(root.relativize(&abs).unwrap(), "src/b.rs");
        assert!(root.relativize("../outside/x").is_err());
        assert!(root.relativize("sub/../../outside").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn scope_strip() {
        assert_eq!(strip_scope("sub/a.rs", "sub"), Some("a.rs"));
        assert_eq!(strip_scope("subway/a.rs", "sub"), None);
        assert_eq!(strip_scope("a.rs", ""), Some("a.rs"));
    }

    #[test]
    fn protected_paths() {
        assert!(is_protected("repo.aspc"));
        assert!(is_protected("sub/repo.aspc"));
        assert!(is_protected(".aspc/.lock"));
        assert!(is_protected(".claude/settings.json"));
        assert!(is_protected(".git/hooks/pre-commit"));
        assert!(!is_protected("src/main.rs"));
        // a project set up below the repository root
        assert!(is_protected("sub/.codex/hooks.json"));
        assert!(is_protected("apps/web/opencode.json"));
        assert!(is_protected("apps/web/.clinerules/hooks/PreToolUse"));
        assert!(is_protected("sub/.claude/settings.json"));
        assert!(!is_protected("src/codex/hooks.json"));
        assert!(!is_protected("src/my-opencode.json"));
    }
}
