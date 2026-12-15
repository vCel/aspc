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
//! A cache that is missing, damaged or from another version is ignored.

use crate::checker::Violation;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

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

/// The cached results for `key`, or an empty map when there are none.
pub fn load(root: &Path, key: u64) -> HashMap<String, Entry> {
    let Ok(raw) = fs::read(file(root)) else { return HashMap::new() };
    match serde_json::from_slice::<OnDisk>(&raw) {
        Ok(d) if d.format == FORMAT && d.key == format!("{key:016x}") => d.files,
        _ => HashMap::new(),
    }
}

/// Writes the cache. Failing to write it only costs speed, so errors are
/// ignored. Written to a temporary file first so a reader never sees half.
pub fn save(root: &Path, key: u64, files: HashMap<String, Entry>) {
    let d = dir(root);
    if fs::create_dir_all(&d).is_err() {
        return;
    }
    let ignore = d.join(".gitignore");
    if !ignore.exists() {
        let _ = fs::write(&ignore, "# Written by aspc; safe to delete.\n*\n");
    }
    let disk = OnDisk { format: FORMAT, key: format!("{key:016x}"), files };
    let Ok(text) = serde_json::to_vec(&disk) else { return };
    let tmp = d.join(format!("check.json.{}.tmp", std::process::id()));
    if fs::write(&tmp, text).is_ok() && fs::rename(&tmp, file(root)).is_err() {
        let _ = fs::remove_file(&tmp);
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
}
