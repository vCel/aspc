//! `aspc check` colours its lines only in a terminal or when asked to.

use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn repo(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("aspc-colour-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(d.join("src")).unwrap();
    fs::write(d.join("repo.aspc"), "layer app src/**:\n  !regex TODO -> \"finish it first\"\n").unwrap();
    fs::write(d.join("src/a.txt"), "TODO\n").unwrap();
    d
}

/// Runs `aspc check` with its output piped, as in CI or a hook.
fn check(dir: &PathBuf, args: &[&str], env: &[(&str, &str)]) -> String {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_aspc"));
    cmd.args(args).arg("check").current_dir(dir);
    cmd.env_remove("NO_COLOR").env_remove("CLICOLOR_FORCE").env_remove("CLICOLOR");
    for (k, v) in env {
        cmd.env(k, v);
    }
    let out = cmd.output().unwrap();
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    String::from_utf8(out.stdout).unwrap()
}

const PLAIN: &str = "src/a.txt:1 [app] !regex TODO -> finish it first\n";

#[test]
fn piped_output_is_plain() {
    let d = repo("piped");
    assert_eq!(check(&d, &[], &[]), PLAIN);
    assert_eq!(check(&d, &["--color", "never"], &[("CLICOLOR_FORCE", "1")]), PLAIN);
}

#[test]
fn colour_can_be_forced() {
    let d = repo("forced");
    let ansi = regex::Regex::new(r"\x1b\[[0-9;]*m").unwrap();
    for (args, env) in [
        (&["--color", "always"][..], &[][..]),
        (&[][..], &[("CLICOLOR_FORCE", "1")][..]),
    ] {
        let out = check(&d, args, env);
        assert!(out.contains("\x1b["), "{out:?}");
        let plain = ansi.replace_all(&out, "").to_string();
        assert_eq!(plain, PLAIN);
    }
}

#[test]
fn no_color_wins_over_auto() {
    let d = repo("no-color");
    assert_eq!(check(&d, &[], &[("NO_COLOR", "1"), ("CLICOLOR_FORCE", "1")]), PLAIN);
}

#[test]
fn help_follows_the_colour_choice() {
    let run = |args: &[&str], env: &[(&str, &str)]| {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_aspc"));
        cmd.args(args).env_remove("NO_COLOR").env_remove("CLICOLOR_FORCE").env_remove("CLICOLOR");
        for (k, v) in env {
            cmd.env(k, v);
        }
        let out = cmd.output().unwrap();
        String::from_utf8(out.stdout).unwrap() + &String::from_utf8(out.stderr).unwrap()
    };
    assert!(!run(&["--color", "never", "--help"], &[("CLICOLOR_FORCE", "1")]).contains('\x1b'));
    assert!(run(&["--color", "always", "--help"], &[]).contains('\x1b'));
    assert!(run(&["--color=always", "check", "--nope"], &[]).contains('\x1b'));
    assert!(!run(&["--color=never", "check", "--nope"], &[("CLICOLOR_FORCE", "1")]).contains('\x1b'));
}

#[cfg(unix)]
#[test]
fn a_path_that_is_not_unicode_still_reaches_aspc() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    let d = repo("bytes");
    let out = Command::new(env!("CARGO_BIN_EXE_aspc"))
        .arg("--spec")
        .arg(OsStr::from_bytes(b"missing-\xff.aspc"))
        .arg("check")
        .current_dir(&d)
        .output()
        .unwrap();
    // A missing spec is aspc's own error (exit 2), not a crash (101).
    assert_eq!(out.status.code(), Some(2), "{out:?}");
}
