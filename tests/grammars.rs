//! A build without a grammar fails only where a check needs that grammar.
//! CI runs these without grammars: `cargo test --no-default-features missing_grammar`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

struct Repo(PathBuf);

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn git(dir: &Path, args: &[&str]) {
    let ok = Command::new("git").args(args).current_dir(dir).output().unwrap().status.success();
    assert!(ok, "git {args:?}");
}

/// A git repo with `spec` as repo.aspc and one committed Python file.
fn repo(name: &str, spec: &str) -> Repo {
    let d = std::env::temp_dir().join(format!("aspc-grammars-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(d.join("app")).unwrap();
    fs::write(d.join("repo.aspc"), spec).unwrap();
    fs::write(d.join("app/a.py"), "x = 1\n").unwrap();
    git(&d, &["init", "-q"]);
    git(&d, &["config", "user.email", "t@example.com"]);
    git(&d, &["config", "user.name", "t"]);
    git(&d, &["add", "-A"]);
    git(&d, &["commit", "-q", "-m", "base"]);
    Repo(d)
}

fn status(dir: &Path, args: &[&str]) -> i32 {
    let out = Command::new(env!("CARGO_BIN_EXE_aspc")).args(args).current_dir(dir).output().unwrap();
    out.status.code().unwrap()
}

const FULL: bool = cfg!(feature = "lang-python");

#[test]
fn missing_grammar_fails_diff_when_a_rule_reads_the_tree() {
    let r = repo("import", "layer app app/**:\n  !import requests\n");
    assert_eq!(status(&r.0, &["diff", "--base", "HEAD"]), if FULL { 0 } else { 1 });
    assert_eq!(status(&r.0, &["check"]), if FULL { 0 } else { 1 });
}

#[test]
fn missing_grammar_is_not_needed_by_text_rules_or_skipped_examples() {
    // A plain text `!ast` pattern, and a self-test that a reduced build skips,
    // don't count as needing the grammar.
    let spec = "layer app app/**:\n  !ast import requests\nlayer ex nothing/**/*.py:\n  !import requests\n    passes: \"x = 1\"\n";
    let r = repo("text", spec);
    assert_eq!(status(&r.0, &["diff", "--base", "HEAD"]), 0);
    assert_eq!(status(&r.0, &["check"]), 0);
}
