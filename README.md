# aspc

aspc (Agent Spec) keeps coding agents inside your architecture. You write the
rules once in `repo.aspc`, and aspc checks every file against them, feeds the
breaks back to the agent while it works, and gates pull requests in CI.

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

| Repo | `aspc check` (whole repo) | Hook before a tool call | Hook after an edit |
|---|---|---|---|
| 300 files, 12k lines | 31 ms | 3.5 ms | 4.6 ms |
| 3,000 files, 123k lines | 222 ms | 4.5 ms | 8.1 ms |
| 10,000 files, 410k lines | 683 ms | 7.5 ms | 15.6 ms |

The hooks run on every tool call and edit, so they stay in single-digit
milliseconds for most repos. Starting the program takes about 2 ms.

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

**Binary.** The release build of `aspc` is 10.6 MB, or 9.2 MB stripped, with
the tree-sitter grammars for TypeScript, JavaScript, Python and Rust built in.

## Docs

- [docs/GETTING_STARTED.md](docs/GETTING_STARTED.md): set up aspc for your agents.
- [docs/LANGUAGE.md](docs/LANGUAGE.md): the full language reference.
- [docs/EXAMPLES.md](docs/EXAMPLES.md): worked examples, each compared with a plain AGENTS.md.
- [CHANGELOG.md](CHANGELOG.md): what changed in each version.
- [repo.aspc](repo.aspc): a larger example spec.

## Contributing

Issues and pull requests are welcome. See [CONTRIBUTING.md](CONTRIBUTING.md)
for how to build, test and send a change, and
[CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md) for how we work together. To report
a security problem privately, see [SECURITY.md](SECURITY.md).

## License

aspc is released under the [MIT License](LICENSE).
