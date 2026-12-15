//! `aspc check` keeps each file's results in `.aspc/cache/check.json`, so a
//! file whose contents haven't changed since the last run isn't parsed or
//! checked again.
//!
//! A result can depend on more than its own file: `uses` rules resolve imports
//! to other files, and `lock` rules read `.aspc/.lock`. So the whole cache is
//! dropped when any of these change: the aspc version, the spec, the lockfile,
//! the list of files, or a `tsconfig.json`, `jsconfig.json` or `Cargo.toml`.
//! One case it can't see is an import that resolves to a file outside that
//! list (one that `.gitignore` hides); `aspc check --no-cache` covers it.
//!
//! The folder holds its own `.gitignore`, so it never shows up in `git status`.
//! A cache that is missing, damaged or from another version is ignored, and so
//! is one where `.aspc`, `.aspc/cache` or `check.json` is a link or not a plain
//! folder or file: aspc then runs without a cache rather than write through it.

use crate::checker::Violation;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Bump when the file layout or what goes into a result changes.
const FORMAT: u32 = 1;

pub fn dir(root: &Path) -> PathBuf {
    root.join(".aspc/cache")
}

fn file(root: &Path) -> PathBuf {
    dir(root).join("check.json")
}

/// What `check` found in one file.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Entry {
    /// [`hash`] of the file's contents.
    pub hash: u64,
    pub violations: Vec<Violation>,
    /// The `lock` keys the file still has, so a removed symbol is noticed.
    pub lock_keys: Vec<String>,
}

#[derive(Serialize, Deserialize)]
struct OnDisk {
    format: u32,
    /// [`key`] of the run that wrote it, as hex.
    key: String,
    files: HashMap<String, Entry>,
}

/// FNV-1a, 64 bits. Stable across Rust versions and platforms, unlike
/// `DefaultHasher`, so a cache written by one build is read the same way by
/// another. Not for anything security-related: a match only skips work.
pub fn hash(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

/// Builds the key that every cached result depends on. `parts` are fed in
/// order, each with its length so that two lists can't run together.
pub fn key<'a>(parts: impl IntoIterator<Item = &'a [u8]>) -> u64 {
    let mut all = Vec::new();
    all.extend_from_slice(&FORMAT.to_le_bytes());
    all.extend_from_slice(env!("CARGO_PKG_VERSION").as_bytes());
    // A build without a grammar fails files that a full build passes, so
    // results from one build must not be reused by a build with other grammars.
    for (_, _, have) in crate::syntax::GRAMMARS {
        all.push(have as u8);
    }
    for p in parts {
        all.extend_from_slice(&(p.len() as u64).to_le_bytes());
        all.extend_from_slice(p);
    }
    hash(&all)
}

/// Largest cache file that is read. Far above what a large repo writes, so it
/// only stops a planted or damaged file from being read into memory whole.
const MAX_BYTES: u64 = 256 * 1024 * 1024;

/// The cached results for `key`, or an empty map when there are none.
///
/// Only a regular file inside real directories is read: a link, a FIFO or a
/// device at any of `.aspc`, `.aspc/cache` or `check.json` means no cache.
pub fn load(root: &Path, key: u64) -> HashMap<String, Entry> {
    if !real_dirs(root, false) {
        return HashMap::new();
    }
    let Some(raw) = read_regular(&file(root)) else { return HashMap::new() };
    match serde_json::from_slice::<OnDisk>(&raw) {
        Ok(d) if d.format == FORMAT && d.key == format!("{key:016x}") => d.files,
        _ => HashMap::new(),
    }
}

/// Reads `path` only if it is a regular file of at most [`MAX_BYTES`]. The file
/// is opened once and every check is made on that open file, so swapping it for
/// a link or a FIFO after a check can't redirect or block the read.
fn read_regular(path: &Path) -> Option<Vec<u8>> {
    let mut opts = OpenOptions::new();
    opts.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        // Without these flags a FIFO swapped in could block the open, so on a
        // target where they aren't known, run without the cache instead.
        if NOFOLLOW == 0 || NONBLOCK == 0 {
            return None;
        }
        // Don't follow a link at `check.json`, and don't wait on a FIFO.
        opts.custom_flags(NOFOLLOW | NONBLOCK);
    }
    let f = opts.open(path).ok()?;
    let m = f.metadata().ok()?;
    if !m.file_type().is_file() || m.len() > MAX_BYTES {
        return None;
    }
    let mut raw = Vec::new();
    // Read one byte past the limit, so a file that grew after the check is caught.
    f.take(MAX_BYTES + 1).read_to_end(&mut raw).ok()?;
    (raw.len() as u64 <= MAX_BYTES).then_some(raw)
}

// `O_NOFOLLOW` and `O_NONBLOCK`, which std doesn't name. Where the values
// aren't listed here they are 0, and `check` runs without the cache there.
#[cfg(all(
    any(target_os = "linux", target_os = "android"),
    any(target_arch = "x86", target_arch = "x86_64", target_arch = "aarch64", target_arch = "riscv64")
))]
const NOFOLLOW: i32 = 0o400000;
#[cfg(all(
    any(target_os = "linux", target_os = "android"),
    any(target_arch = "x86", target_arch = "x86_64", target_arch = "aarch64", target_arch = "riscv64")
))]
const NONBLOCK: i32 = 0o4000;
#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "freebsd",
    target_os = "openbsd",
    target_os = "netbsd",
    target_os = "dragonfly"
))]
const NOFOLLOW: i32 = 0x100;
#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "freebsd",
    target_os = "openbsd",
    target_os = "netbsd",
    target_os = "dragonfly"
))]
const NONBLOCK: i32 = 0x4;
#[cfg(all(
    unix,
    not(any(
        all(
            any(target_os = "linux", target_os = "android"),
            any(target_arch = "x86", target_arch = "x86_64", target_arch = "aarch64", target_arch = "riscv64")
        ),
        target_os = "macos",
        target_os = "ios",
        target_os = "freebsd",
        target_os = "openbsd",
        target_os = "netbsd",
        target_os = "dragonfly"
    ))
))]
const NOFOLLOW: i32 = 0;
#[cfg(all(
    unix,
    not(any(
        all(
            any(target_os = "linux", target_os = "android"),
            any(target_arch = "x86", target_arch = "x86_64", target_arch = "aarch64", target_arch = "riscv64")
        ),
        target_os = "macos",
        target_os = "ios",
        target_os = "freebsd",
        target_os = "openbsd",
        target_os = "netbsd",
        target_os = "dragonfly"
    ))
))]
const NONBLOCK: i32 = 0;

/// Checks that `.aspc` and `.aspc/cache` are real directories, not links, and
/// with `create` makes the ones that are missing. A link in either place could
/// send the cache's writes outside the repo, so the cache is skipped instead.
fn real_dirs(root: &Path, create: bool) -> bool {
    let mut at = root.to_path_buf();
    for part in [".aspc", "cache"] {
        at.push(part);
        match fs::symlink_metadata(&at) {
            Ok(m) if m.file_type().is_dir() => {}
            Ok(_) => return false,
            Err(e) if create && e.kind() == ErrorKind::NotFound => {
                // `create_dir`, not `create_dir_all`: it never follows a link.
                if fs::create_dir(&at).is_err() {
                    return false;
                }
            }
            Err(_) => return false,
        }
    }
    true
}

/// Creates `path` as a new file and writes `bytes`. Fails if anything, a link
/// included, is already there, so it never writes through a planted entry.
fn write_new(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut f = OpenOptions::new().write(true).create_new(true).open(path)?;
    f.write_all(bytes)
}

/// Writes the cache. Failing to write it only costs speed, so errors are
/// ignored. Written to a new temporary file first so a reader never sees half,
/// then renamed over `check.json`, which replaces a link there instead of
/// following it.
pub fn save(root: &Path, key: u64, files: HashMap<String, Entry>) {
    if !real_dirs(root, true) {
        return;
    }
    let d = dir(root);
    // A last check that the folder is where it should be, in case a link
    // above the repo's own folders moved it.
    match (fs::canonicalize(&d), fs::canonicalize(root)) {
        (Ok(d), Ok(r)) if d == r.join(".aspc").join("cache") => {}
        _ => return,
    }
    // Already there (written earlier, or planted): leave it alone.
    let _ = write_new(&d.join(".gitignore"), b"# Written by aspc; safe to delete.\n*\n");
    let disk = OnDisk { format: FORMAT, key: format!("{key:016x}"), files };
    let Ok(text) = serde_json::to_vec(&disk) else { return };
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|t| t.as_nanos()).unwrap_or(0);
    let tmp = d.join(format!("check.json.{}.{nanos}.tmp", std::process::id()));
    match write_new(&tmp, &text) {
        Ok(()) => {
            if fs::rename(&tmp, file(root)).is_err() {
                let _ = fs::remove_file(&tmp);
            }
        }
        // Remove only a file this call made, never a planted entry.
        Err(e) if e.kind() != ErrorKind::AlreadyExists => {
            let _ = fs::remove_file(&tmp);
        }
        Err(_) => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_is_stable() {
        // Known FNV-1a 64 values: a change here would drop every user's cache.
        assert_eq!(hash(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(hash(b"a"), 0xaf63_dc4c_8601_ec8c);
    }

    #[test]
    fn key_keeps_parts_apart() {
        assert_ne!(key([&b"ab"[..], b"c"]), key([&b"a"[..], b"bc"]));
    }
    fn entry() -> HashMap<String, Entry> {
        let mut m = HashMap::new();
        m.insert("a.rs".into(), Entry { hash: 1, violations: vec![], lock_keys: vec![] });
        m
    }

    fn tmp_root(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("aspc-cache-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn save_then_load() {
        let root = tmp_root("roundtrip");
        save(&root, 7, entry());
        assert_eq!(load(&root, 7).len(), 1);
        assert!(load(&root, 8).is_empty());
        assert!(dir(&root).join(".gitignore").is_file());
        // No temporary files are left behind.
        let left: Vec<_> = fs::read_dir(dir(&root)).unwrap().flatten()
            .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp")).collect();
        assert!(left.is_empty());
        fs::remove_dir_all(&root).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn linked_cache_folder_is_not_written_through() {
        use std::os::unix::fs::symlink;
        let root = tmp_root("linkdir");
        let outside = tmp_root("linkdir-outside");
        fs::create_dir(root.join(".aspc")).unwrap();
        symlink(&outside, root.join(".aspc/cache")).unwrap();
        save(&root, 7, entry());
        assert_eq!(fs::read_dir(&outside).unwrap().count(), 0);
        assert!(load(&root, 7).is_empty());
        // A linked `.aspc` is refused the same way.
        let root2 = tmp_root("linkaspc");
        symlink(&outside, root2.join(".aspc")).unwrap();
        save(&root2, 7, entry());
        assert_eq!(fs::read_dir(&outside).unwrap().count(), 0);
        for d in [root, root2, outside] {
            fs::remove_dir_all(d).unwrap();
        }
    }

    #[cfg(unix)]
    #[test]
    fn planted_links_inside_the_folder_are_not_followed() {
        use std::os::unix::fs::symlink;
        let root = tmp_root("linkfiles");
        let outside = tmp_root("linkfiles-outside");
        let victim = outside.join("victim");
        fs::write(&victim, "keep").unwrap();
        fs::create_dir_all(dir(&root)).unwrap();
        symlink(&victim, dir(&root).join(".gitignore")).unwrap();
        symlink(&victim, file(&root)).unwrap();
        save(&root, 7, entry());
        assert_eq!(fs::read_to_string(&victim).unwrap(), "keep");
        // `check.json` was replaced by a real file, not written through.
        assert!(fs::symlink_metadata(file(&root)).unwrap().file_type().is_file());
        assert_eq!(load(&root, 7).len(), 1);
        for d in [root, outside] {
            fs::remove_dir_all(d).unwrap();
        }
    }

    #[cfg(unix)]
    #[test]
    fn linked_cache_file_is_not_read() {
        use std::os::unix::fs::symlink;
        let root = tmp_root("linkread");
        save(&root, 7, entry());
        let real = dir(&root).join("real.json");
        fs::rename(file(&root), &real).unwrap();
        symlink(&real, file(&root)).unwrap();
        assert!(load(&root, 7).is_empty());
        fs::remove_dir_all(&root).unwrap();
    }
    #[cfg(unix)]
    #[test]
    fn fifo_cache_file_does_not_block() {
        let root = tmp_root("fifo");
        fs::create_dir_all(dir(&root)).unwrap();
        let ok = std::process::Command::new("mkfifo").arg(file(&root)).status();
        if !ok.is_ok_and(|s| s.success()) {
            return; // no mkfifo here; nothing to test
        }
        // With no writer, a blocking open would hang this test.
        assert!(load(&root, 7).is_empty());
        fs::remove_dir_all(&root).unwrap();
    }
}
