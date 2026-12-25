mod adopt;
mod ast;
mod cache;
mod checker;
mod explain;
mod exporter;
mod approve;
mod harness;
mod hook;
mod mcp;
mod native;
mod parser;
mod paths;
mod resolve;
mod syntax;
mod targets;

use clap::{Parser, Subcommand, ValueEnum};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

#[derive(Parser)]
#[command(name = "aspc", version, long_version = syntax::long_version(), about = "Agent Spec — deterministic boundaries & runtime hooks")]
struct Cli {
    #[arg(long, default_value = "repo.aspc")]
    spec: PathBuf,

    /// Colour the output: `auto` (only in a terminal, and not when NO_COLOR is
    /// set), `always` or `never`
    #[arg(long, value_enum, default_value_t = ColorWhen::Auto, global = true)]
    color: ColorWhen,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Clone, Copy, ValueEnum)]
enum HookFormat {
    /// Picked from the input: Claude Code's reply for Claude Code, Codex and Z Code
    /// payloads, Cline's and Antigravity's for theirs, aspc's JSON otherwise
    Auto,
    Claude,
    Codex,
    Zcode,
    Cline,
    Antigravity,
    Opencode,
    Aspc,
}

#[derive(Subcommand)]
enum Commands {
    /// Run offline static checks (import, !import, !ast, !regex, lock, test)
    Check {
        #[arg(long, default_value = ".")]
        root: PathBuf,
        /// Also list the breaks that `aspc-allow` comments allow
        #[arg(long)]
        exceptions: bool,
        /// Check every file again instead of reusing results from
        /// `.aspc/cache` for files that haven't changed
        #[arg(long)]
        no_cache: bool,
    },
    /// Report violations that are new since a base Git ref (for CI PR gates)
    Diff {
        #[arg(long, default_value = "main")]
        base: String,
        #[arg(long, default_value = ".")]
        root: PathBuf,
        /// Judge with the working tree's spec and lockfile instead of the base's
        #[arg(long)]
        spec_from_head: bool,
        /// Don't report changes to specs, .aspc/, agent hook settings or git hooks
        #[arg(long)]
        allow_spec_change: bool,
        /// Don't report new `aspc-allow` exceptions
        #[arg(long)]
        allow_exceptions: bool,
    },
    /// Record current violations in `.aspc/baseline` so only new ones fail
    Baseline {
        #[arg(long, default_value = ".")]
        root: PathBuf,
        /// Only remove entries that are fixed; never add new ones
        #[arg(long)]
        prune: bool,
    },
    /// Capture current `lock` signatures into `.aspc/.lock`
    Lock {
        #[arg(long, default_value = ".")]
        root: PathBuf,
    },
    /// Emit a compact, deterministic rule block for Tier 1 prompt caching
    Compile {
        #[arg(long, default_value = ".")]
        root: PathBuf,
    },
    /// Evaluate `on <event>` rules against a JSON event payload on stdin
    Hook {
        event: String,
        #[arg(long, default_value = ".")]
        root: PathBuf,
        #[arg(long, value_enum, default_value = "auto")]
        format: HookFormat,
        /// Run `run` commands and report failures (otherwise they're only listed)
        #[arg(long)]
        exec_run: bool,
        /// Seconds before a `run` command is stopped
        #[arg(long, default_value_t = 300)]
        run_timeout: u64,
    },
    /// Start stdio MCP server (`aspc_check`, `aspc_rules`) for hookless harnesses
    Mcp {
        #[arg(long, default_value = ".")]
        root: PathBuf,
    },
    /// Generate or update harness configs (hook settings for each target, AGENTS.md, git pre-commit)
    Init {
        #[arg(long, default_value = ".")]
        root: PathBuf,
    },
    /// Move the hand-written text of AGENTS.md into the spec as `guide:` lines.
    /// Shows the plan; `--write` applies it after copying AGENTS.md to
    /// `.aspc/AGENTS.md.bak`. Code blocks, tables, HTML and `@file` lines stay.
    Adopt {
        #[arg(long, default_value = ".")]
        root: PathBuf,
        /// Apply the plan instead of only showing it
        #[arg(long)]
        write: bool,
    },
    /// Explain one rule keyword (`uses`, `!ast`, ...), or list them all
    Explain { keyword: Option<String> },
    /// Approve one action that aspc asked about, in a tool whose hooks can't
    /// ask (Codex, Cline, OpenCode). The agent's next try of it goes through.
    Approve {
        /// The code from the agent's message
        code: String,
        /// Project root (default: the nearest folder up with `.aspc/hook.sh`)
        #[arg(long)]
        root: Option<PathBuf>,
    },
}

#[derive(Clone, Copy, ValueEnum)]
enum ColorWhen {
    Auto,
    Always,
    Never,
}

fn set_color(c: ColorWhen) {
    match c {
        ColorWhen::Auto => {}
        ColorWhen::Always => anstream::ColorChoice::Always.write_global(),
        ColorWhen::Never => anstream::ColorChoice::Never.write_global(),
    }
}

/// The last `--color <when>` or `--color=<when>` before a bare `--`, read
/// before clap parses the arguments. Unknown values are left for clap to
/// report.
fn color_arg(args: impl Iterator<Item = std::ffi::OsString>) -> Option<ColorWhen> {
    // Read the words as the OS gave them: a path that isn't valid Unicode is
    // still fine for clap, so it must not stop this scan either.
    let mut found = None;
    let mut args = args.peekable();
    while let Some(a) = args.next() {
        let Some(a) = a.to_str() else { continue };
        if a == "--" {
            break;
        }
        let value = match a.strip_prefix("--color") {
            Some("") => args.next().and_then(|v| v.into_string().ok()),
            Some(rest) => rest.strip_prefix('=').map(String::from),
            None => None,
        };
        if let Some(v) = value.and_then(|v| ColorWhen::from_str(&v, true).ok()) {
            found = Some(v);
        }
    }
    found
}

fn print_violations(vs: &[checker::Violation]) {
    for v in vs {
        anstream::println!("{}", v.render_styled());
    }
}

/// `label` in bold red, for the start of an error message.
fn error_label(label: &str) -> String {
    let s = anstyle::Style::new().bold().fg_color(Some(anstyle::AnsiColor::Red.into()));
    format!("{s}{label}{s:#}")
}

/// `note:` in bold cyan.
/// Says which grammars files needed that this binary was built without.
/// Returns true when there was one, so `diff` can fail: it compares two runs of
/// the same build, which would hide the per-file break that `check` reports.
fn report_missing_grammars() -> bool {
    let missing = syntax::missing_grammars();
    for (name, feature) in &missing {
        anstream::eprintln!(
            "{} this aspc was built without the {name} grammar, so it can't check {name} files fully; rebuild with `--features {feature}`",
            error_label("error:")
        );
    }
    !missing.is_empty()
}

fn note_label() -> String {
    let s = anstyle::Style::new().bold().fg_color(Some(anstyle::AnsiColor::Cyan.into()));
    format!("{s}note:{s:#}")
}

fn load(spec: &Path, root: &Path) -> Result<ast::Spec, ExitCode> {
    parser::load_repo_spec(spec, root).map_err(|e| {
        eprintln!("{e}");
        ExitCode::from(2)
    })
}

fn run_adopt(spec_path: &Path, root: &Path, write: bool) -> ExitCode {
    let rp = paths::RootPaths::new(root);
    if rp.inside(&spec_path.to_string_lossy()).is_none() {
        anstream::eprintln!("{} {} is outside --root", error_label("adopt error:"), spec_path.display());
        return ExitCode::from(2);
    }
    let agents = match std::fs::read_to_string(root.join("AGENTS.md")) {
        Ok(t) => t,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            println!("no AGENTS.md here, so there is nothing to adopt");
            return ExitCode::SUCCESS;
        }
        Err(e) => {
            anstream::eprintln!("{} can't read AGENTS.md: {e}", error_label("adopt error:"));
            return ExitCode::from(2);
        }
    };
    // The spec must load as it is, so a failure after adding the guides is
    // theirs and can be undone.
    let spec = if spec_path.exists() {
        match load(spec_path, root) {
            Ok(s) => Some(s),
            Err(c) => return c,
        }
    } else {
        None
    };
    let plan = adopt::plan(&agents, spec.as_ref());
    let (before, after) = exporter::split_agents_md(&agents);
    // Only whitespace differs when the plan takes nothing out of AGENTS.md.
    let words = |t: &str| t.split_whitespace().map(String::from).collect::<Vec<_>>();
    let changes = words(&plan.kept()) != words(&format!("{before}\n{after}"));
    if plan.items.is_empty() && !changes {
        println!("AGENTS.md has no hand-written text that can become guides");
        return ExitCode::SUCCESS;
    }
    if !write {
        let name = spec_path.file_name().unwrap_or_default().to_string_lossy();
        println!("aspc adopt would add to {name}:\n");
        print!("{}", plan.spec_text());
        let kept = plan.kept();
        if kept.trim().is_empty() {
            println!("\nand leave no hand-written text in AGENTS.md, only aspc's block.");
        } else {
            println!("\nand keep this in AGENTS.md as it is:\n\n{}", kept.trim_end());
        }
        println!("\nNothing was changed. Run `aspc adopt --write` to do it; AGENTS.md is copied to .aspc/AGENTS.md.bak first.");
        return ExitCode::SUCCESS;
    }
    match adopt::write(&plan, &agents, spec_path, root) {
        Ok(files) => {
            for f in files {
                println!("updated {f}");
            }
            println!("Review the new guides in the spec, then run `aspc init` to update the other settings.");
            ExitCode::SUCCESS
        }
        Err(e) => {
            anstream::eprintln!("{} {e}", error_label("adopt error:"));
            ExitCode::from(2)
        }
    }
}

fn main() -> ExitCode {
    // Set the colour choice before clap reads the arguments, so its own help
    // and error messages follow `--color` too.
    if let Some(c) = color_arg(std::env::args_os().skip(1)) {
        set_color(c);
    }
    let mut cli = Cli::parse();
    set_color(cli.color);
    if cli.spec.is_relative()
        && let Ok(cwd) = std::env::current_dir() {
            cli.spec = paths::clean(&cwd.join(&cli.spec));
        }

    match cli.command {
        // Needs no spec, so it works even when repo.aspc doesn't load.
        Commands::Approve { code, root } => {
            let root = root.unwrap_or_else(|| approve::find_root(Path::new(".")));
            match approve::add(&root, &code) {
                Ok(()) => {
                    println!(
                        "approved {} for {} minutes; tell the agent to try again",
                        code.trim().to_ascii_lowercase(),
                        approve::VALID_SECS / 60
                    );
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    anstream::eprintln!("{} {e}", error_label("aspc:"));
                    ExitCode::from(2)
                }
            }
        }
        Commands::Explain { keyword } => match keyword {
            None => {
                print!("{}", explain::index());
                ExitCode::SUCCESS
            }
            Some(k) => match explain::explain(&k) {
                Ok(text) => {
                    print!("{text}");
                    ExitCode::SUCCESS
                }
                Err(text) => {
                    eprint!("{text}");
                    ExitCode::from(2)
                }
            },
        },
        Commands::Check { root, exceptions, no_cache } => {
            let spec = match load(&cli.spec, &root) {
                Ok(s) => s,
                Err(c) => return c,
            };
            match checker::run_check_report(&spec, &root, !no_cache) {
                Ok(checker::CheckReport { violations: vs, exceptions: ex, fixed }) => {
                    if exceptions {
                        for e in &ex {
                            anstream::println!("{}", e.render_exception_styled());
                        }
                    } else if !ex.is_empty() {
                        anstream::eprintln!("{} {} rule breaks are allowed by `aspc-allow` comments; `aspc check --exceptions` lists them", note_label(), ex.len());
                    }
                    if fixed > 0 {
                        anstream::eprintln!("{} {fixed} baseline entries are fixed; run `aspc baseline --prune` to remove them", note_label());
                    }
                    if vs.is_empty() {
                        ExitCode::SUCCESS
                    } else {
                        print_violations(&vs);
                        ExitCode::from(1)
                    }
                }
                Err(e) => {
                    anstream::eprintln!("{} {e}", error_label("check error:"));
                    ExitCode::from(2)
                }
            }
        }
        Commands::Baseline { root, prune } => {
            let spec = match load(&cli.spec, &root) {
                Ok(s) => s,
                Err(c) => return c,
            };
            let result = if prune {
                checker::prune_baseline(&spec, &root)
                    .map(|(removed, left)| format!("removed {removed} fixed entries from .aspc/baseline; {left} left"))
            } else {
                checker::record_baseline(&spec, &root).map(|n| {
                    format!("recorded {n} rule breaks in .aspc/baseline; only new ones fail from now on")
                })
            };
            match result {
                Ok(msg) => {
                    println!("{msg}");
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    anstream::eprintln!("{} {e}", error_label("baseline error:"));
                    ExitCode::from(2)
                }
            }
        }
        Commands::Diff {
            base,
            root,
            spec_from_head,
            allow_spec_change,
            allow_exceptions,
        } => {
            let opts = checker::DiffOpts {
                base,
                spec_from_head,
                allow_spec_change,
                allow_exceptions,
            };
            let diff = checker::run_diff(&cli.spec, &root, &opts);
            let missing = diff.is_ok() && report_missing_grammars();
            match diff {
                Ok(vs) if vs.is_empty() && !missing => ExitCode::SUCCESS,
                Ok(vs) => {
                    print_violations(&vs);
                    ExitCode::from(1)
                }
                Err(e) => {
                    anstream::eprintln!("{} {e}", error_label("diff error:"));
                    ExitCode::from(2)
                }
            }
        }
        Commands::Lock { root } => {
            let spec = match load(&cli.spec, &root) {
                Ok(s) => s,
                Err(c) => return c,
            };
            match checker::write_lockfile(&spec, &root) {
                Ok(count) => {
                    println!("locked {count} signature(s) in .aspc/.lock");
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    anstream::eprintln!("{} {e}", error_label("lock error:"));
                    ExitCode::from(2)
                }
            }
        }
        Commands::Compile { root } => match load(&cli.spec, &root) {
            Ok(spec) => {
                print!("{}", checker::compile_frozen(&spec));
                ExitCode::SUCCESS
            }
            Err(c) => c,
        },
        Commands::Hook {
            event,
            root,
            format,
            exec_run,
            run_timeout,
        } => {
            let mut input = String::new();
            if let Err(e) = io::stdin().read_to_string(&mut input) {
                eprintln!("aspc hook: cannot read stdin: {e}");
                return ExitCode::from(2);
            }
            // A spec that doesn't load blocks (exit 2) rather than letting everything through.
            let spec = match load(&cli.spec, &root) {
                Ok(s) => s,
                Err(c) => return c,
            };
            let format = match format {
                HookFormat::Auto => hook::Format::Auto,
                HookFormat::Claude => hook::Format::Claude,
                HookFormat::Codex => hook::Format::Codex,
                HookFormat::Zcode => hook::Format::ZCode,
                HookFormat::Cline => hook::Format::Cline,
                HookFormat::Antigravity => hook::Format::Antigravity,
                HookFormat::Opencode => hook::Format::OpenCode,
                HookFormat::Aspc => hook::Format::Aspc,
            };
            let rp = paths::RootPaths::new(&root);
            let exec = exec_run.then(|| Duration::from_secs(run_timeout));
            match hook::run_hook(&spec, &event, &input, &rp, format, exec) {
                Ok((out, code)) => {
                    if !out.is_empty() {
                        println!("{out}");
                    }
                    ExitCode::from(code)
                }
                Err(e) => {
                    eprintln!("aspc hook: {e}");
                    ExitCode::from(2)
                }
            }
        }
        Commands::Mcp { root } => match mcp::serve_stdio(&cli.spec, &root) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                anstream::eprintln!("{} {e}", error_label("mcp error:"));
                ExitCode::from(2)
            }
        },
        Commands::Adopt { root, write } => run_adopt(&cli.spec, &root, write),
        Commands::Init { root } => {
            let spec = match load(&cli.spec, &root) {
                Ok(s) => s,
                Err(c) => return c,
            };
            let rp = paths::RootPaths::new(&root);
            let Some(spec_rel) = rp.inside(&cli.spec.to_string_lossy()) else {
                anstream::eprintln!("{} {} is outside --root", error_label("init error:"), cli.spec.display());
                return ExitCode::from(2);
            };
            match exporter::init_repo(&spec, &root, &spec_rel) {
                Ok(files) => {
                    for f in files {
                        println!("updated {f}");
                    }
                    // Without these hooks, rules are only checked at commit and in CI,
                    // so the agent can drift for a whole session first.
                    let has = |ev: &str| spec.hooks.iter().any(|h| h.event == ev && h.scope.is_none());
                    if !spec.layers.is_empty() && !(has("write") && has("turn_end")) {
                        eprintln!(
                            "tip: rules are only checked at commit until hooks check them while the agent works. \
                             Add `on write:` with `if check_fail: deny` and `on turn_end:` with `check` \
                             (docs/LANGUAGE.md, \"Recommended setup\")."
                        );
                    }
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    anstream::eprintln!("{} {e}", error_label("init error:"));
                    ExitCode::from(2)
                }
            }
        }
    }
}
