<p align="center"><a href="GETTING_STARTED.md">English</a> · <a href="zh-CN/GETTING_STARTED.md">简体中文</a> · <a href="zh-TW/GETTING_STARTED.md">繁體中文</a> · <a href="ja/GETTING_STARTED.md">日本語</a> · <a href="es/GETTING_STARTED.md">Español</a> · <a href="pt-BR/GETTING_STARTED.md">Português (Brasil)</a></p>

# Getting started with aspc

This guide takes a project from nothing to an agent that is checked
automatically while it works. It takes about ten minutes.

You do the setup once, by hand. From then on, everything in
[What runs automatically](#6-what-runs-automatically) happens without you or
the agent doing anything.

## 1. Install aspc

aspc is a Rust program. You need Rust (`cargo`) and a C compiler, which the
code parsers need.

```sh
cargo install --git https://github.com/vCel/aspc
# or, from a copy of the repo:
cargo install --path .
```

aspc parses TypeScript, JavaScript, Python and Rust. To make the binary
smaller, build in only the languages you use. If a rule or `limit functions`
needs to parse a file in a language that's left out, `check`, `diff` and the
hooks fail on that file and tell you which feature to add, so leave out only
languages your repository doesn't have:

```sh
cargo install --git https://github.com/vCel/aspc --no-default-features --features lang-ts
# features: lang-ts (TypeScript and TSX), lang-js, lang-python, lang-rust
```

`aspc --version` lists the languages it has.

Check that it's on your `PATH`, because every hook calls `aspc`:

```sh
aspc --version
```

## 2. Write a first spec

Create `repo.aspc` at the root of your project. Start small: two layers, one
rule and the two hooks that catch drift.

```aspc
config:
  targets: claude, codex
  deny: "Bash(rm -rf:*)"
layer ui src/ui/**:
  uses none
layer features src/features/**:
  uses ui
  !import axios -> "use src/api/client instead"
  guide: "Keep each feature in its own folder."
on write:
  if check_fail:
    deny
on turn_end:
  check
```

What each part does:

- **`targets`**: the coding tools to set up. Use any of `claude`, `codex`,
  `zcode`, `cline`, `antigravity`, `opencode`, or `all`. Without it, aspc
  sets up Claude Code only.
- **`deny`**: a permission rule, checked before every tool call.
- **`layer`**: a group of files and the rules for them. Here, `ui` may import
  nothing from other layers, and `features` may import `ui` but not `axios`.
- **`guide`**: advice the agent reads. It isn't checked.
- **`on write` / `on turn_end`**: after each edit the agent hears about any
  rule the file breaks, and the first time it tries to end its turn while
  anything fails, it's sent back to fix it.

Run a check to see where the project stands:

```sh
aspc check
```

`aspc explain` lists every keyword, and [LANGUAGE.md](LANGUAGE.md) covers the
whole language. [EXAMPLES.md](EXAMPLES.md) has larger specs to copy from.

## 3. Existing project? Record today's breaks

If `aspc check` reports breaks you can't fix today, record them, so only new
ones stop the agent:

```sh
aspc baseline
```

Fixed entries drop out with `aspc baseline --prune`.

## 4. Run `aspc init`

```sh
aspc init
```

For the spec above it prints:

```
updated .claude/settings.json
updated .aspc/hook.sh
updated .codex/hooks.json
updated AGENTS.md
updated CLAUDE.md
updated .git/hooks/pre-commit
```

| File | For |
|---|---|
| `AGENTS.md` | A block with the rules, which the agent reads. Your own text in the file is kept. |
| `CLAUDE.md` | An `@AGENTS.md` line, so Claude Code loads that block. |
| `.claude/settings.json` | Claude Code's hooks and permissions. |
| `.codex/hooks.json` | Codex's hooks. |
| `.zcode/config.json` | Z Code's hooks (with `zcode` in `targets`). |
| `.clinerules/hooks/` | Cline's hook scripts (with `cline`). |
| `.agents/hooks.json` | Antigravity's hooks (with `antigravity`). |
| `.opencode/plugins/aspc.js` | An OpenCode plugin (with `opencode`). |
| `.aspc/hook.sh` | The script every tool's hook calls. |
| `.git/hooks/pre-commit` | `aspc check --no-cache` before each commit. |

`aspc check` also keeps `.aspc/cache/`, the results for files that haven't
changed since its last run. The folder ignores itself in git and is safe to
delete; `aspc check --no-cache` skips it. The cache can't see files that git
ignores, so if an import points at an ignored file that you add or delete,
delete `.aspc/cache/` and run `aspc check` again. `--no-cache` alone checks
every file but leaves the stored results as they were, so the next plain
`aspc check` could still reuse them.

### Already have an AGENTS.md?

`aspc init` only writes its own block, between `<!-- BEGIN ASPC -->` and
`<!-- END ASPC -->`, and keeps the rest of the file. The block ends with a
line that tells the agent to follow aspc's rules if anything else in
`AGENTS.md` or `CLAUDE.md` disagrees with them. Files outside the repo, like
`~/.codex/AGENTS.md`, are never touched.

To keep everything in one place, move your own text into the spec:

```sh
aspc adopt          # shows what would move; changes nothing
aspc adopt --write  # does it
```

Each paragraph or list item becomes a `guide:` line at the end of
`repo.aspc`, under a comment with its heading. Code blocks, tables, HTML and
`@file` lines stay in `AGENTS.md` as they are. `--write` first copies
`AGENTS.md` to `.aspc/AGENTS.md.bak`, and takes text out of `AGENTS.md` only
after the spec loads with the new guides. Read the new lines afterwards: a
guide is advice, and one you want checked can become a rule. `adopt` reads
the `AGENTS.md` at the root only.

Run `aspc init` again whenever you change `repo.aspc`. Hook settings that
aren't aspc's are kept.

Commit these files yourself. The pre-commit hook blocks commits that change
the spec or hook settings unless a human sets `ASPC_ARCHITECT=1`:

```sh
ASPC_ARCHITECT=1 git add -A && ASPC_ARCHITECT=1 git commit -m "Set up aspc"
```

## 5. Turn the hooks on in each tool

Some tools run project hooks only after you allow them once:

| Tool | What to do |
|---|---|
| Claude Code | Nothing. It reads `.claude/settings.json` when it starts. |
| Codex | Run `/hooks` and trust the project's hooks. Do it again after `aspc init` changes them. |
| Z Code | Trust the project when Z Code asks. |
| Cline | Turn on hooks in Cline's settings (Features). Hooks need `sh`, so they don't run on Windows without one. |
| Antigravity | Nothing to do that its docs mention. Approve the hooks if it asks. |
| OpenCode | Nothing. It loads plugins from `.opencode/plugins/` when it starts. |

Restart the tool if it was already open.

## 6. What runs automatically

Once set up, nobody has to start aspc:

| When | What happens |
|---|---|
| The agent starts | It reads the rules in `AGENTS.md`. |
| Before each tool call | aspc checks permissions and protects the spec and hook settings from edits. A `deny` stops the call. |
| After each edit | aspc checks the edited file. With `if check_fail: deny`, the agent gets the broken rules and their fixes right away, and nothing when the file is fine. |
| At the end of a turn | With `check`, the agent is sent back once to fix anything that still fails. In Cline this happens when it tries to finish the task. |
| On `git commit` | The pre-commit hook runs `aspc check`. |
| In a pull request | `aspc diff` reports new breaks, new exceptions and spec changes (see below). |

An `ask` works the same everywhere: the action waits for you, in the tool's
own approval prompt. Claude Code, Z Code and Antigravity prompt from the hook.
For Codex and OpenCode, `init` copies your `ask` and `deny` rules into their
own permission settings (`.codex/rules/aspc.rules` and the `permissions` list
in `opencode.json`), so they prompt too. Codex reads those rules once you
trust the project. If you'd rather aspc asked itself there too, add
`native_asks: off` to `config`.

Cline has no permission settings, and a few asks can't be written into one
(see "Other asks" in docs/LANGUAGE.md). For those the agent tells you a code
instead:

```
Ask the user to run `aspc approve 75d00466` in their own terminal, then try
exactly the same action again.
```

Run `aspc approve 75d00466` in your terminal and tell the agent to go ahead.
The code only covers that one action, once, for 15 minutes.

For example, if the agent writes `import axios from "axios"` in
`src/features/cart.ts`, it gets this right after the edit:

```
aspc rules broken in `src/features/cart.ts`:
src/features/cart.ts:1 [features] !import axios -> use src/api/client instead
```

## 7. Add the CI gate

An agent can skip the local pre-commit hook with `git commit --no-verify`.
The gate it can't skip is `aspc diff` in CI with branch protection.

1. Copy `examples/github-actions-aspc.yml` to `.github/workflows/aspc.yml`.
2. In your repository's branch protection, require the `aspc diff` check.
3. Send changes to `*.aspc`, `.aspc/` and the hook settings to a human
   reviewer, for example with CODEOWNERS.

The comments at the top of that workflow explain the two review labels it
uses.

## 8. Changing the rules

Agents can't edit `repo.aspc`, `.aspc/` or the hook settings, and commits that
change them are blocked. To change them yourself, set `ASPC_ARCHITECT=1`:

```sh
# edit repo.aspc, then:
aspc init
ASPC_ARCHITECT=1 git add -A && ASPC_ARCHITECT=1 git commit -m "Update aspc rules"
```

`aspc init` can write new settings files (for example `.codex/hooks.json`
when you add a target), and takes its hooks out of a tool you removed from
`targets:`. `git add -A` stages those too, where `git commit -a`
would leave them out; check `git status` first if you have other work in
progress.

## Tools without hooks

Any agent that reads `AGENTS.md` gets the rules. For tools without hooks,
`aspc mcp` starts an MCP server with `aspc_check`, `aspc_rules` and
`aspc_explain`, and the pre-commit hook and CI still apply.
