<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/logo-dark.svg">
    <img alt="aspc" src="docs/assets/logo-light.svg" width="620">
  </picture>
</h1>

<p align="center">
  <a href="https://github.com/vCel/aspc/actions/workflows/rust.yml"><img alt="CI" src="https://github.com/vCel/aspc/actions/workflows/rust.yml/badge.svg"></a>
  <a href="LICENSE"><img alt="License: MIT" src="docs/assets/badge-license.svg"></a>
  <a href="Cargo.toml"><img alt="Rust 2024 edition" src="docs/assets/badge-rust.svg"></a>
  <a href="CHANGELOG.md"><img alt="Version 0.13.0" src="docs/assets/badge-version.svg"></a>
  <a href="docs/GETTING_STARTED.md"><img alt="Works with 6 coding tools" src="docs/assets/badge-agents.svg"></a>
</p>

<p align="center"><a href="README.md">English</a> · <a href="README.zh-CN.md">简体中文</a> · <a href="README.zh-TW.md">繁體中文</a> · <a href="README.ja.md">日本語</a> · <a href="README.es.md">Español</a> · <a href="README.pt-BR.md">Português (Brasil)</a></p>

aspc (Agent Spec) keeps coding agents inside your architecture. You write the
rules once in `repo.aspc`, and aspc checks every file against them, feeds the
breaks back to the agent while it works, and gates pull requests in CI.

<p align="center">
  <img alt="Terminal demo: aspc check reports a raw button and a fetch call in a feature, then passes after the fix" src="docs/assets/demo.svg" width="880">
</p>

```aspc
cmds:
  test: npm test
layer ui src/ui/**/*.tsx:
  uses none
layer features src/features/**/*.tsx:
  uses ui
  !ast <button -> ui/Button as raw-button
    fails: "const A = () => <button>Pay</button>;"
  limit functions:
    lines: 60 -> "split it into smaller functions"
  guide: "Keep components small and named for what they do."
on write:
  if check_fail:
    deny
on turn_end:
  check
```

With this spec, an agent that writes a raw `<button>` in a feature is told
`!ast <button -> use ui/Button` right after the edit, and is stopped at the end of its turn
if the file still breaks it.

## What it does

- **Checks code**: imports, JSX tags, calls and patterns (`import`, `!import`,
  `!ast`, `!regex`), which layers may use which (`uses`), function and file
  size (`limit`), locked signatures (`lock`) and required tests (`test`).
  Code is parsed with tree-sitter for JS, TS, TSX, Rust and Python.
- **Enforces while the agent works**: `aspc init` writes hooks for Claude
  Code, Codex, Z Code, Cline, Antigravity and OpenCode (`targets:` picks
  them), so breaks are reported after each edit and at the end of each turn.
  One spec works in all of them.
- **Keeps agent context small**: `aspc init` writes the rules once into a
  block in `AGENTS.md` (linked from `CLAUDE.md`). Hooks send nothing while the
  code follows the rules, and `aspc explain <keyword>` explains one keyword
  at a time.
- **Gates pull requests**: `aspc diff` reports only new breaks, new
  exceptions and changes to the spec.
- **Fits existing repos**: `aspc baseline` records the breaks you already
  have, so only new ones fail.
- **Makes exceptions visible**: a rule with an id can be allowed once with
  `// aspc-allow <id>: reason`, and CI lists every new one.
- **Tests its own rules**: `fails:` and `passes:` examples under a rule run
  every time the spec loads.

## AGENTS.md vs aspc

The same rules, written two ways ([full example](docs/EXAMPLES.md#1-a-layered-app)):

<table>
<tr><th>Plain AGENTS.md</th><th>repo.aspc</th></tr>
<tr>
<td valign="top">

```md
- src/ui must not import from features
  or app.
- src/features may import from src/ui only.
- In features, never use a raw <button>;
  use the components in src/ui.
- In features, never call fetch() directly;
  use the api client in src/app/api.ts.
- Before finishing, make sure none of
  these rules are broken.
```

</td>
<td valign="top">

```aspc
layer ui src/ui/**:
  uses none
layer features src/features/**:
  uses ui
  !ast <button -> ui/Button
  !ast fetch( -> "use src/app/api.ts"
on write:
  if check_fail:
    deny
on turn_end:
  check
```

</td>
</tr>
<tr>
<td valign="top">The agent reads the rules and follows them if it remembers to.</td>
<td valign="top">The agent reads the same rules, and every edit is checked: a break goes straight back to the agent, and new breaks fail CI.</td>
</tr>
</table>

## How it works

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/how-it-works-dark.svg">
    <img alt="aspc init turns repo.aspc into an AGENTS.md block, hooks for six coding tools and a pre-commit hook. The hooks check each edit while the agent works, and aspc diff checks pull requests in CI." src="docs/assets/how-it-works-light.svg" width="900">
  </picture>
</p>

## Get started

[docs/GETTING_STARTED.md](docs/GETTING_STARTED.md) walks through install, a
first spec, `aspc init` for each tool, and what then runs automatically.

## Install

aspc is a Rust program. Building it needs Rust and a C compiler (for the
tree-sitter grammars).

```sh
cargo install --path .
```

## Quick start

```sh
aspc check                # check the repo against repo.aspc
aspc baseline             # in an existing repo: accept today's breaks
aspc init                 # write AGENTS.md, hook settings for each tool, pre-commit hook
aspc explain              # list keywords; `aspc explain uses` for one
aspc diff --base main     # in CI: fail on new breaks only
```

Run `aspc init` again after you change `repo.aspc`. To set up tools other
than Claude Code, add them to `config`:

```aspc
config:
  targets: claude, codex, opencode    # or: all
```
`examples/github-actions-aspc.yml` is a GitHub Actions workflow for `aspc diff`.

## Commands

| Command | What it does |
|---|---|
| `aspc check` | Check every file against the layer rules. |
| `aspc diff --base <ref>` | Report only what is new since a git ref; for CI. |
| `aspc baseline` | Record current breaks so only new ones fail. `--prune` drops fixed ones. |
| `aspc lock` | Approve the current `lock` signatures. |
| `aspc compile` | Print the block that goes into `AGENTS.md`. |
| `aspc init` | Write the agent files, settings, hooks and pre-commit hook. |
| `aspc adopt` | Move your own `AGENTS.md` text into the spec as `guide:` lines. `--write` applies it. |
| `aspc hook <event>` | Run the `on <event>` blocks; called by the hooks `init` writes. |
| `aspc mcp` | MCP server for harnesses without hooks. |
| `aspc explain [keyword]` | A short entry on one keyword. |

## What is and isn't enforced

Layer rules, limits, permissions and `deny`/`ask` hooks are enforced.
`guide`, `prompt` and `inject` text is advice the agent follows by choice.
The local pre-commit hook can be skipped with `--no-verify`, so the gate an
agent can't get around is `aspc diff` in CI with branch protection.

## Numbers

Measured on aspc 0.13.0, a release build, on a 4-core 2.1 GHz Intel Xeon
cloud machine running Linux. The scripts are in [bench/](bench/), so you can
rerun them on your own machine.

**Speed.** A generated TypeScript repo checked against the spec from
[example 1](docs/EXAMPLES.md#1-a-layered-app) (three layers, `uses`, an
import allowlist, `!ast` rules and function limits), with a rule break in one
features file in 30. Each time is the median of several runs, including
process start.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/speed-dark.svg">
    <img alt="aspc check takes 31 ms on 300 files, 222 ms on 3,000 and 683 ms on 10,000. The hook before a tool call takes 3.5, 4.5 and 7.5 ms; the hook after an edit takes 4.6, 8.1 and 15.6 ms." src="docs/assets/speed-light.svg" width="900">
  </picture>
</p>

| Repo | `aspc check` (whole repo) | Hook before a tool call | Hook after an edit |
|---|---|---|---|
| 300 files, 12k lines | 31 ms | 3.5 ms | 4.6 ms |
| 3,000 files, 123k lines | 222 ms | 4.5 ms | 8.1 ms |
| 10,000 files, 410k lines | 683 ms | 7.5 ms | 15.6 ms |

`aspc check` remembers each file's results in `.aspc/cache/`, so a run where
nothing or one file changed reads the files but parses only what changed: on
3,000 files it takes 12 ms instead of 154 ms, and on 10,000 files 30 ms
instead of 490 ms. The table above is with `--no-cache`. The hooks run on
every tool call and edit, so they stay in single-digit milliseconds for most
repos. Starting the program takes about 2 ms.

**Size of what the agent always reads.** The rules from
[docs/EXAMPLES.md](docs/EXAMPLES.md) written as a plain AGENTS.md, against the
block `aspc init` writes into AGENTS.md:

| Example | Plain AGENTS.md | aspc block |
|---|---|---|
| 1. A layered app | 636 characters, 109 words | 640 characters, 96 words |
| 7. A desktop app | 1,489 characters, 242 words | 1,301 characters, 174 words |

So the always-loaded rules are about the same size for a small spec and
around 13% smaller for a larger one. These are character and word counts;
no tokenizer was run, and token counts vary by model. The bigger saving is what
the agent doesn't read up front: notes like example 7's FFI guide are added
only when the agent opens a matching file, and rules are enforced by the
hooks instead of repeated in prose.

**Binary.** The release build of `aspc` is 8.6 MB, with the tree-sitter
grammars for TypeScript, JavaScript, Python and Rust built in. It is built
with link-time optimization and stripped of debug symbols (see
`[profile.release]` in Cargo.toml). Each grammar is a Cargo feature, so you
can leave out the languages you don't use: with only TypeScript it is 6.7 MB,
and with none it is 3.7 MB. A file in a left-out language fails `check`
instead of passing unchecked (see
[docs/GETTING_STARTED.md](docs/GETTING_STARTED.md#1-install-aspc)).

## Docs

- [docs/GETTING_STARTED.md](docs/GETTING_STARTED.md): set up aspc for your agents.
- [docs/LANGUAGE.md](docs/LANGUAGE.md): the full language reference.
- [docs/EXAMPLES.md](docs/EXAMPLES.md): worked examples, each compared with a plain AGENTS.md.
- [CHANGELOG.md](CHANGELOG.md): what changed in each version.

The README and the three guides are also in 简体中文, 繁體中文, 日本語, Español
and Português (Brasil): use the links at the top of each page. English is the
reference; a translation may lag behind it.
- [repo.aspc](repo.aspc): a larger example spec.

## Contributing

Issues and pull requests are welcome. See [CONTRIBUTING.md](CONTRIBUTING.md)
for how to build, test and send a change, and
[CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md) for how we work together. To report
a security problem privately, see [SECURITY.md](SECURITY.md).

## License

aspc is released under the [MIT License](LICENSE).
