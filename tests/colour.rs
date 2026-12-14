//! The CLI colours its output only in a terminal or when asked to.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

struct Repo(PathBuf);

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn repo(name: &str) -> Repo {
    let d = std::env::temp_dir().join(format!("aspc-colour-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(d.join("src")).unwrap();
    fs::write(
        d.join("repo.aspc"),
        "layer app src/**:\n  !regex TODO -> \"finish it first\"\n",
    )
    .unwrap();
    fs::write(d.join("src/a.txt"), "TODO\n").unwrap();
    Repo(d)
}

fn cli() -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_aspc"));
    cmd.env_remove("NO_COLOR")
        .env_remove("CLICOLOR_FORCE")
        .env_remove("CLICOLOR");
    cmd
}

fn run(dir: &Path, args: &[&str], env: &[(&str, &str)], status: i32) -> Output {
    let mut cmd = cli();
    cmd.args(args).current_dir(dir);
    for (k, v) in env {
        cmd.env(k, v);
    }
    let out = cmd.output().unwrap();
    assert_eq!(out.status.code(), Some(status), "{args:?}: {out:?}");
    out
}

/// Runs `aspc check` with its output piped, as in CI or a hook.
fn check(dir: &Repo, args: &[&str], env: &[(&str, &str)]) -> String {
    let args: Vec<_> = args.iter().copied().chain(["check"]).collect();
    let out = run(&dir.0, &args, env, 1);
    String::from_utf8(out.stdout).unwrap()
}

const PLAIN: &str = "src/a.txt:1 [app] !regex TODO -> finish it first\n";

#[test]
fn piped_output_is_plain() {
    let d = repo("piped");
    assert_eq!(check(&d, &[], &[]), PLAIN);
    assert_eq!(
        check(&d, &["--color", "never"], &[("CLICOLOR_FORCE", "1")]),
        PLAIN
    );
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
    assert_eq!(
        check(&d, &[], &[("NO_COLOR", "1"), ("CLICOLOR_FORCE", "1")]),
        PLAIN
    );
}

#[test]
fn help_follows_the_colour_choice() {
    let d = repo("help");
    let force = [("CLICOLOR_FORCE", "1")];
    assert!(
        !run(&d.0, &["--color", "never", "--help"], &force, 0)
            .stdout
            .contains(&0x1b)
    );
    assert!(
        run(&d.0, &["check", "--color", "always", "--help"], &[], 0)
            .stdout
            .contains(&0x1b)
    );
    assert!(
        run(&d.0, &["--color=always", "check", "--nope"], &[], 2)
            .stderr
            .contains(&0x1b)
    );
    assert!(
        !run(&d.0, &["--color=never", "check", "--nope"], &force, 2)
            .stderr
            .contains(&0x1b)
    );
}

#[test]
fn exceptions_and_their_summary_use_the_expected_streams_and_colours() {
    let d = repo("exceptions");
    fs::write(
        d.0.join("repo.aspc"),
        "layer app src/**:\n  !regex TODO as unfinished\n",
    )
    .unwrap();
    fs::write(
        d.0.join("src/a.txt"),
        "# aspc-allow unfinished: tracked separately\nTODO\n",
    )
    .unwrap();
    let ansi = regex::Regex::new(r"\x1b\[[0-9;]*m").unwrap();
    for colour in ["never", "always"] {
        let summary = run(&d.0, &["check", "--color", colour], &[], 0);
        assert!(summary.stdout.is_empty(), "{summary:?}");
        let note = String::from_utf8(summary.stderr).unwrap();
        assert_eq!(
            note.contains("\x1b[36mnote:"),
            colour == "always",
            "{note:?}"
        );
        assert_eq!(note.contains('\x1b'), colour == "always", "{note:?}");
        assert!(
            ansi.replace_all(&note, "")
                .starts_with("note: 1 rule breaks are allowed"),
            "{note:?}"
        );

        let report = run(&d.0, &["check", "--exceptions", "--color", colour], &[], 0);
        assert!(report.stderr.is_empty(), "{report:?}");
        let line = String::from_utf8(report.stdout).unwrap();
        assert_eq!(line.contains('\x1b'), colour == "always", "{line:?}");
        assert_eq!(
            ansi.replace_all(&line, ""),
            "src/a.txt:2 [app] !regex TODO (id: unfinished) allowed: tracked separately\n"
        );
    }
}

#[test]
fn check_and_diff_errors_colour_the_label_on_stderr() {
    let d = repo("errors");
    fs::create_dir(d.0.join(".aspc")).unwrap();
    fs::write(d.0.join(".aspc/baseline"), "malformed entry\n").unwrap();
    let ansi = regex::Regex::new(r"\x1b\[[0-9;]*m").unwrap();
    for (args, expected) in [
        (
            &["check"][..],
            "check error: .aspc/baseline:1: expected 4 tab-separated fields",
        ),
        (
            &["diff", "--base=-invalid"][..],
            "diff error: invalid base ref `-invalid`",
        ),
    ] {
        for (colour, env) in [("auto", &[][..]), ("always", &[("NO_COLOR", "1")][..])] {
            let mut command = vec!["--color", colour];
            command.extend_from_slice(args);
            let out = run(&d.0, &command, env, 2);
            assert!(out.stdout.is_empty(), "{out:?}");
            let error = String::from_utf8(out.stderr).unwrap();
            assert_eq!(error.contains('\x1b'), colour == "always", "{error:?}");
            assert_eq!(error.contains("\x1b[31m"), colour == "always", "{error:?}");
            assert!(
                ansi.replace_all(&error, "").starts_with(expected),
                "{error:?}"
            );
        }
    }
}

#[cfg(unix)]
#[test]
fn a_path_that_is_not_unicode_still_reaches_aspc() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    let d = repo("bytes");
    let out = cli()
        .arg("--spec")
        .arg(OsStr::from_bytes(b"missing-\xff.aspc"))
        .arg("check")
        .current_dir(&d.0)
        .output()
        .unwrap();
    // A missing spec is aspc's own error (exit 2), not a crash (101).
    assert_eq!(out.status.code(), Some(2), "{out:?}");
}
