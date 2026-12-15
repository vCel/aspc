# Contributing to aspc

Thanks for helping. Bug reports, ideas and pull requests are all welcome.

## Reporting a bug or asking for a feature

Open an issue with the template that fits. For a bug, include:

- the aspc version (`aspc --version`),
- the smallest `repo.aspc` that shows the problem,
- the command you ran, what you expected and what happened instead,
- for hook problems, which coding tool you use (Claude Code, Codex, Z Code,
  Cline, Antigravity or OpenCode).

Security problems go through [SECURITY.md](SECURITY.md), not a public issue.

## Building and testing

aspc is a Rust program. You need a recent stable Rust and a C compiler (the
tree-sitter grammars are compiled from C).

```sh
cargo build
cargo test
cargo clippy --all-targets
```

Please keep `cargo test` passing and `cargo clippy --all-targets` free of
warnings.

## Translations

The README and the guides in `docs/` are also in Simplified Chinese
(`zh-CN`), Traditional Chinese (`zh-TW`), Japanese (`ja`), Spanish (`es`) and
Brazilian Portuguese (`pt-BR`): `README.<lang>.md` and `docs/<lang>/`.
English is the reference. When you change an English page, you don't have to
update the translations in the same pull request; a fix to one is welcome on
its own. In a translation:

- keep code blocks, inline code, commands and file names exactly as in English,
- keep the `<a id="...">` line above each heading, which holds the English
  heading's anchor so links keep working,
- keep the language links and the "this is a translation" line at the top.

## Sending a change

1. Fork the repo and make a branch for your change.
2. Add or update tests for what you changed. Most modules keep their tests at
   the bottom of the file.
3. If you change the language or a command, update
   [docs/LANGUAGE.md](docs/LANGUAGE.md), the `aspc explain` entry in
   `src/explain.rs`, and [CHANGELOG.md](CHANGELOG.md).
4. If you change aspc's output, the version or the measured numbers, redraw
   the README images: `python3 docs/assets/gen/make_assets.py`, and
   `python3 docs/assets/gen/make_demo.py target/release/aspc` after a
   release build.
5. Open a pull request that says what changed and why. Small, focused pull
   requests are easier to review.

By sending a contribution, you agree that it is released under the project's
[MIT License](LICENSE).
