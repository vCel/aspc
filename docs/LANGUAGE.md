<p align="center"><a href="LANGUAGE.md">English</a> · <a href="zh-CN/LANGUAGE.md">简体中文</a> · <a href="zh-TW/LANGUAGE.md">繁體中文</a> · <a href="ja/LANGUAGE.md">日本語</a> · <a href="es/LANGUAGE.md">Español</a> · <a href="pt-BR/LANGUAGE.md">Português (Brasil)</a></p>

# The aspc language (v0.13)

aspc reads one spec file, `repo.aspc`, and turns it into three things:

- **Checks** that `aspc check`, `aspc diff`, the git pre-commit hook and the
  agent hooks run against your code.
- **Agent context**: the layer rules and guides, written into a block in
  `AGENTS.md` (and linked from `CLAUDE.md`).
- **Harness settings**: permissions and hooks in `.claude/settings.json`,
  and hooks for Codex, Z Code, Cline, Antigravity and OpenCode when
  `targets:` names them (section 9).

The agent never needs to read `repo.aspc`. It reads the compiled block in
`AGENTS.md`, and can run `aspc explain <keyword>` for a short entry on any
keyword it doesn't understand.

Contents:

1. [File basics](#1-file-basics)
2. [config](#2-config)
3. [cmds](#3-cmds)
4. [use and load](#4-use-and-load)
5. [guide](#5-guide)
6. [layer](#6-layer)
7. [Layer rules](#7-layer-rules)
8. [limit](#8-limit)
9. [on: hooks](#9-on-hooks)
10. [Conditions](#10-conditions)
11. [Actions](#11-actions)
12. [rule: reusable logic](#12-rule-reusable-logic)
13. [Agents and skills](#13-agents-and-skills)
14. [Nested specs](#14-nested-specs)
15. [Built-in protection](#15-built-in-protection)
16. [Commands](#16-commands)
17. [What gets enforced](#17-what-gets-enforced)
18. [Recommended setup](#18-recommended-setup)
19. [Baseline](#19-baseline)
20. [Rule ids and exceptions](#20-rule-ids-and-exceptions)
21. [Rule self-tests](#21-rule-self-tests)

---

## 1. File basics

- One statement per line. Blocks are opened by a line ending in `:` and their
  contents are indented under it. Spaces only; any consistent indent works.
- `#` starts a comment, except inside quotes.
- Lists are comma-separated: `allow: Read, Grep, Glob`.
- Quote an item with `"..."` or `'...'` when it contains a comma, `#`, `:`,
  `->`, spaces, or starts with `not `.
- Globs use `*` (one path segment), `**` (any depth) and `{a,b}`. They are
  relative to the repo root (or to a nested spec's folder, see section 14).
- `-> fix` after a rule tells the agent what to do instead. It is printed with
  every violation of that rule.

Top-level statements: `config:`, `cmds:`, `use`, `load`, `guide:`, `layer`,
`rule`, `on`. Anything else at the top level is an error.

## 2. config

Settings for the agent harness. Written into `.claude/settings.json` (and the
other tools' hook settings) by `aspc init`.

```aspc
config:
  model: sonnet
  allow: Read, Grep, Glob
  ask: "Bash(git push:*)"
  deny: "Read(**/.env*)", "Edit(**/*.aspc)"
  mcp: docs-server
  hooks: pre_tool, write, turn_end
  agents: reviewer
  missing_agent: self
  skills: release-notes
  missing_skill: warn
  targets: claude, codex
  native_asks: on
```

| Key | Meaning |
|---|---|
| `model` | Model the harness should use. |
| `allow`, `ask`, `deny` | Permission rules in Claude Code's format, such as `Bash(npm install:*)` or `Read(**/.env*)`. `ask` and `deny` are also enforced by aspc's own `pre_tool` hook. |
| `mcp` | MCP servers from `.mcp.json` to enable. |
| `hooks` | Which events to register hooks for. Default: every event that has an `on` block. |
| `agents` | Sub-agents that count as available even without a file in `.claude/agents/`. |
| `missing_agent` | What `agent.x` does when the agent isn't available: `self` (the agent does it itself, default), `warn` (skip with a warning) or `error` (block). |
| `skills` | Skills that count as available even without a `SKILL.md`. |
| `missing_skill` | Same as `missing_agent`, for `skill.x`. |
| `targets` | Coding tools `aspc init` sets up hooks for: `claude`, `codex`, `zcode`, `cline`, `antigravity`, `opencode`, or `all`. Default: `claude`. See [Coding tools](#coding-tools). |
| `native_asks` | `on` (default): Codex and OpenCode ask for `ask` rules with their own prompt. `off`: aspc asks itself, with `aspc approve`, in every tool. See [Coding tools](#coding-tools). |

Unknown keys are an error. `max_turns` is accepted but ignored (removed in 0.3.1).

## 3. cmds

Named shell commands, used by `run` in hooks.

```aspc
cmds:
  test: npm test
  lint: "npx eslint --max-warnings 0 ."
```

`run test` runs `npm test`. A `run` with a name that isn't here runs the text
as a command.

## 4. use and load

### use

`use <target> as <alias>` gives something a short name. What it does depends
on the target:

| Target | Effect |
|---|---|
| A glob, like `packages/ui/src/primitives/**` | An alias for that glob. Use it in layer headers and conditions (`layer primitives primitives:`, `if path in primitives:`). |
| An `.aspc` file | Imports that spec. Its layers, aliases and snippets are renamed `<alias>.<name>`; its hooks and rules are added as they are. |
| Any other file | A text snippet, for `inject <alias>` in hooks. |

```aspc
use packages/ui/src/primitives/** as primitives
```

### load (top level)

`load <names> from <file.aspc>` copies just the named layers, aliases,
snippets or rules from another spec, without renaming them.

```text
load primitives, classify from shared/base.aspc
```

### load (in a hook)

`load <file.aspc>` or `load <names> from <file.aspc>` inside an `on` block is
lazy: the other spec is read when the spec loads, but its rules only reach the
agent when that hook runs. See section 11.

## 5. guide

Advice for the agent. Nothing checks it.

```aspc
guide: "Write clear commit messages that say why, not just what."
layer features src/features/**:
  guide: "Keep components small and named for what they show."
```

A top-level guide applies to the whole repo; a guide inside a layer applies to
that layer's files. Both are copied into the `AGENTS.md` block, so the agent
reads them at the start of every session. Use `prompt` in a hook instead when
a reminder only matters at a particular moment.

`aspc adopt` turns the text you already have in `AGENTS.md` into guides.

## 6. layer

A layer is a named set of files. Rules indented under it apply only to those
files.

```aspc
use packages/ui/src/primitives/** as primitives
layer features packages/ui/src/features/**, not **/*.test.ts:
  uses primitives
layer primitives primitives, not **/*.test.ts:
  uses none
```

- The header is `layer <name> <globs>:`. Globs may be aliases from `use`.
- `not <glob>` excludes files.
- A file can be in more than one layer; every matching layer's rules apply.

## 7. Layer rules

Each rule is one line inside a layer, optionally ending in `-> fix`, and
optionally in `as <id>` so a human can allow single breaks (see
[Rule ids and exceptions](#20-rule-ids-and-exceptions)).

### uses

Which other layers this layer's files may import from.

```aspc
layer app src/app/**:
  uses features, ui
layer features src/features/**:
  uses ui
layer ui src/ui/**:
  uses none
```

- A layer can always import its own files and files in no layer.
- A layer that also holds the importing file is shared ground, not another
  layer. So a catch-all like `layer secrets **/*.ts` never makes `uses` flag
  an import; only the other layers a file is in count.
- `uses none` means no other layer.
- Every name must be a real layer, and layers can't depend on each other in a
  loop (`a uses b`, `b uses a` is an error when the spec loads).
- aspc follows each import to the file it points at: relative imports,
  `index` files and tsconfig `paths` for JS/TS; `crate::`, `self::` and
  `super::` for Rust; relative imports and your own packages for Python.
  Imports it can't resolve (tsconfig `extends`, workspace packages by name,
  Rust `#[path]`) are skipped, not guessed.

### import (allowlist)

The only modules this layer's files may import.

```aspc
layer primitives src/primitives/**:
  import solid-js, @kobalte/core, ./, ../ -> "ask before adding a dependency"
```

- `react` allows `react` and anything under it (`react/jsx-runtime`), but not
  `react-dom` or `not-react`.
- `./` and `../` allow relative imports.
- Globs work: `@kobalte/*`.
- An import whose name isn't written out (`import(name)`) is reported as
  `import <dynamic>`.

### !import (blocklist)

Modules this layer's files must not import. Same matching as `import`.

```aspc
layer features src/features/**:
  !import @kobalte/core, motion -> primitives/*
```

### !ast

Code this layer's files must not contain. aspc parses JS, TS, TSX, Rust and
Python, so comments and strings never match.

```aspc
layer features src/features/**:
  !ast <button, <dialog -> ui/Button
  !ast fetch(, document.cookie -> api/client
layer core src/**/*.rs:
  !ast dbg! -> "use tracing"
```

| Pattern | Matches |
|---|---|
| `<button` | A JSX element named `button`. |
| `fetch(` | A call to `fetch`. |
| `dbg!` | A Rust macro call. |
| `document.cookie` | That name or member access in code. |
| anything else | A plain text match on the line. |

Files aspc can't parse (`.vue`, `.svelte`, or with syntax errors) get the
plain text match.

### !regex

Text this layer's files must not contain, as a regular expression matched
line by line. Use it for things that aren't code structure.

```aspc
layer features src/features/**:
  !regex "#[0-9a-fA-F]{3,8}" -> tokens.css
```

An unquoted pattern is one regex and may hold quote marks, like
`key\s*=\s*["']`. Its pattern ends at the first ` ->`, so a regex that
contains ` ->` must be quoted. Quote marks after the `->` work as usual.

### lock

Signatures that must not change without approval.

```aspc
layer api src/api/**:
  lock "export function *", "export async function *"
```

`aspc lock` records the current matching signatures in `.aspc/.lock`. After
that, a new, changed or removed signature is a violation until a human runs
`aspc lock` again. Only humans can write `.aspc/` (section 15).

### test

A test file this layer must have.

```aspc
layer features src/features/**:
  test tests/features.test.ts
```

The file must exist. aspc doesn't run it; use `run test` in a hook for that.

## 8. limit

Size limits on a layer's functions or files.

```aspc
layer features src/features/**:
  limit functions:
    lines: 60 -> "split it into smaller functions"
    params: 5 -> "pass an options object instead"
  limit files:
    lines: 300
```

| Block | Measures |
|---|---|
| `limit functions:` | `lines`, `params`, `chars` |
| `limit files:` | `lines`, `chars` |

- `lines` counts from the first line to the last, including comments and
  blank lines.
- `params` doesn't count `self`, `cls` or `this`.
- `chars` counts characters, not bytes, so each Japanese character counts once.
- Functions include methods and arrow functions, in JS/TS, Rust and Python.
  `.vue` files only get file limits.

### unless

Exceptions for a whole block.

```aspc
layer features src/features/**:
  limit functions unless name in render*, main or path in src/features/generated/**:
    lines: 40
  limit files unless path in **/generated/**:
    lines: 300
```

- `name in` matches function names; `*` matches anything. Functions only.
- `path in` matches files by glob.
- Join the two with `or`.

### if / elif / else by file type

Different limits for different file types, inside one block.

```aspc
layer features src/features/**:
  limit files:
    if type in tsx, jsx:
      chars: 8000 -> "move parts into smaller components"
    elif type in ts:
      lines: 300
    else:
      lines: 500
  limit functions unless name in main:
    if type in tsx:
      chars: 800
    else:
      lines: 40
```

- `type in` takes file extensions, with or without the dot, any case.
- `else` covers every type not named above it, including files with no
  extension.
- For functions, the branch goes by the file the function is in.
- A block is either plain lines or branches, not both. One `if` per block, and
  every branch needs at least one line.
- The same measure can appear more than once in a layer only when the file
  types don't overlap. `lines` under `if type in ts` and under `else` is fine;
  `lines` in two plain blocks is an error.

Violations name the branch:
`src/features/util.ts:1 [features] limit files lines 300 for ts (file is 412 lines)`.

## 9. on: hooks

`on <event>:` runs its body when that event happens. The body is conditions
(section 10) and actions (section 11).

```aspc
cmds:
  test: npm test
on write:
  if path in src/**:
    run test
on turn_end:
  check
```

| Event | When (Claude Code) |
|---|---|
| `pre_tool` | Before any tool runs (`PreToolUse`). Can deny or ask. |
| `read` | After a `Read` (`PostToolUse`). |
| `write` | After `Write`, `Edit`, `MultiEdit` or `NotebookEdit` (`PostToolUse`). |
| `turn_end` | When the agent is about to finish its turn (`Stop`). |

Any other event name only runs through `aspc hook <event>` yourself.

A one-line form also works: `on pre_tool if tool = Bash and "rm -rf" in cmd: deny`.

Hooks only do what you write. To check edited files after a write, use
`check_fail`, `check` or `load` (below).

### Coding tools

The same `on` blocks run in other coding tools. `targets:` in `config` picks
the tools, and `aspc init` writes each one's hook settings:

```aspc
config:
  targets: claude, codex, zcode, cline, antigravity, opencode
```

| Tool | `init` writes | `pre_tool` | `write` / `read` | `turn_end` |
|---|---|---|---|---|
| Claude Code | `.claude/settings.json` | deny or ask | feedback after the edit | stops the turn once |
| Codex | `.codex/hooks.json`, `.codex/rules/aspc.rules` | deny, or ask with Codex's own prompt | feedback after the edit | stops the turn once |
| Z Code | `.zcode/config.json` | deny or ask | feedback after the edit | stops the turn once |
| Cline | `.clinerules/hooks/PreToolUse`, `PostToolUse`, `TaskComplete` | cancels the tool call, or asks with `aspc approve` | feedback in the context | stops finishing the task once |
| Antigravity | `.agents/hooks.json` (under the `aspc` key) | deny or ask | feedback added to the tool's result | continues the turn once |
| OpenCode | `.opencode/plugins/aspc.js`, `permissions` in `opencode.json` | blocks the tool call, or asks with OpenCode's own prompt | feedback added to the tool's output | sends the agent back once |

So every tool behaves the same way: a `deny` stops the call, an `ask` waits
for the user, feedback reaches the agent after each edit, and rule breaks
send it back once at the end of a turn.

**Asks in Codex and OpenCode.** Their hooks can't ask the user, so `init` also
copies the `ask` and `deny` rules from `config` into each tool's own
permission settings, and the tool shows its own approval prompt:

- **Codex:** `.codex/rules/aspc.rules`, one `prefix_rule` per rule, with
  `prompt` for `ask` and `forbidden` for `deny`. Codex rules cover shell
  commands only, and only `Bash(<words>:*)` rules convert exactly. Codex loads
  project rules once you trust the project, at the start of a session, so the
  hook leaves an ask to Codex only when the session's transcript was created
  after the rules file was written; a session started before `init`, one that
  sends no transcript, or a file system that keeps no creation time uses
  `aspc approve`. The rules file must also still be exactly the kind of file
  `init` writes (comment lines and `prefix_rule` blocks); anything else in it
  keeps the `aspc approve` fallback. Restart Codex after `init`.
- **OpenCode:** the `permissions` list in `opencode.json` (or
  `opencode.jsonc` if it's plain JSON), with `shell`, `edit` and `read`
  entries. aspc's entries go last, so they win over a broad `allow` of yours,
  and `init` replaces its own entries each time instead of adding more. An
  ask is left out when you deny anything for the same action (`shell`,
  `edit`, `read`, or a wildcard such as `sh*`), so it can't turn your `deny`
  into a prompt; aspc's hook handles that ask instead. One exception: a deny
  of yours that is exactly the same as one aspc wrote is taken for aspc's: the
  next `init` removes it and writes it back only while the spec still has
  that deny. If the spec dropped it, your deny is gone, and if the spec now
  asks for it instead, you get a prompt rather than a deny. Give your own a
  different resource to keep it. A
  `prefix *` shell rule also gets an entry for the bare command, and a path
  rule with no folder gets one for the file at the root. If any agent could
  have its own rules that allow the action (under `agent` or `agents` in the
  project's or your global config, or a Markdown agent in an `agent/` or
  `agents/` folder, or a folder under it, that sets permissions), or a config
  or agent folder can't be read, the hook
  keeps the ask with `aspc approve`, since it can't tell which agent is
  running. The hook
  hands an ask to OpenCode or Codex only while their settings still hold it,
  with nothing of yours after it; otherwise `aspc approve` is used. A settings
  file init can't read is left alone, and what aspc wrote there stays
  recorded so a later `init` can take it out. `aspc init` itself is a human's
  step: the hook asks before an agent runs it. Path
  rules convert when they match at any depth (`Edit(**/*.lock)`,
  `Read(.env)`). This is OpenCode's current permissions format; older
  versions used a `permission` object instead.

`.aspc/native.json` records which rules were copied. Run `aspc init` again
after you change `ask` or `deny`.

Before letting an ask through to the tool's prompt, aspc checks that the
tool's settings still hold the rule: `.codex/rules/aspc.rules` still has its
`prompt` rule, and in OpenCode aspc's entry is still there with no `allow`
for the same kind of call after it. If someone edited or removed them, aspc
asks itself again. aspc can't see whether the running tool has loaded the
file, though. To have aspc ask itself every time, set `native_asks: off`:
`init` then copies only `deny` rules, and every ask uses `aspc approve`, as in
Cline.

```aspc
config:
  targets: codex, opencode
  native_asks: off
```

**Other asks.** Some asks can't go into a settings file: a `hook` that asks,
an edit that adds an `aspc-allow` exception, `aspc baseline`, a rule the tool's
format can't express, a chained shell command in OpenCode, and every ask in
Cline, which has no permission settings. For those aspc refuses the call with
a short code:

```
aspc needs the user's OK for this: aspc config asks before `Bash(npm install:*)`
Ask the user to run `aspc approve 75d00466` in their own terminal, then try
exactly the same action again. Don't run that command yourself.
```

The user runs `aspc approve 75d00466` anywhere in the project, and the agent's
next try of that exact action goes through, once, within 15 minutes. The code
is tied to the tool, the command, the files, the text the edit writes or
replaces in each, and the task, so an edit with other content needs its own
approval. Agents can't approve themselves through their tools: commands that
run `aspc ... approve` (with any spacing, quoting or options, also inside a
script passed to `sh -c`, `eval`, `cmd /c` or `pwsh -c`, or behind `env`, `sudo`,
`xargs` and the like, or after shell keywords such as `then` and `do`) and
`.aspc/approvals` are refused, and `.aspc/` can't be
edited. Only aspc in a command's program position counts, so
`echo aspc approve` is not refused. A command whose text still reads as
`aspc approve`, `init` or `baseline` (without `--prune`) anywhere, such as a
`python -c` script or that `echo`, is asked about, even if it only prints those words. A command that builds those words at
run time can still hide them, and an agent with full shell access could get
around this file, so the
tools' own prompts are the stronger check, and `aspc diff` in CI is the
backstop. Approvals are
kept in `.aspc/approvals`, which `init` keeps out of git.

**Finishing a task in Cline.** Cline finishes with the `attempt_completion`
tool, so aspc checks that call twice. First as a tool call: `pre_tool` rules
and `config` asks and denies apply to it like any other call (for example
`if tool = attempt_completion: deny` with a `prompt` saying why), and
they hold every time. Then as the end of a turn: aspc runs `turn_end` and
cancels the call once when rules still fail, as Stop does in the other tools.
`TaskComplete` still adds feedback to the context.

**Removing a tool.** When you take a tool out of `targets:` and run
`aspc init`, aspc takes out what it set up there: its hooks (keeping yours),
the files it wrote in full, and its entries in Codex's and OpenCode's
permission settings. For Claude Code only the hooks come out of
`.claude/settings.json`; the permissions stay, since they're merged with
yours. In OpenCode aspc takes out one copy of each entry it added, so an
identical entry you wrote yourself stays.

Notes:

- Each tool's names for its shell, read, write and edit tools are mapped to
  Claude Code's (`Bash`, `Read`, `Write`, `Edit`), so `tool = Bash` and
  rules like `deny: "Bash(rm -rf:*)"` or `Edit(**/*.aspc)` mean the same in
  every tool.
- A Codex patch can change several files. Every one of them is checked, and
  the patch is denied if any is protected.
- Every tool's hook calls `.aspc/hook.sh <tool> <event>`, which runs
  `aspc hook` from the project root. The settings files find it from the git
  root, so hooks work from any folder.
- Codex and Z Code run project hooks only once you trust them (`/hooks` in
  Codex). Cline runs them once hooks are turned on in its settings.
- Hooks need a shell (`sh`), so Cline's Windows (PowerShell) hooks aren't
  written.
- Payloads and replies follow each tool's hook docs (December 2026) and are
  covered by tests, but haven't been run inside each tool yet.
- Tools without hooks still get the `AGENTS.md` block, `aspc mcp`, the
  pre-commit hook and `aspc diff` in CI.

## 10. Conditions

```text
if <condition>:
  ...
elif <condition>:
  ...
else:
  ...
```

A branch body can also be on the same line: `if not path: exit`.

### Values

| Value | Meaning |
|---|---|
| `path` | The file the tool touches, relative to the root. |
| `cmd` | The shell command, for Bash. |
| `tool` | The tool name, such as `Write` or `Bash`. |
| `file` | The file name only. |
| `violations` | The violations found so far in this hook. |
| `name(x)` | The value a `rule` returns (section 12). |
| anything else | Itself, as text. Quote it if it has spaces. |

### Operators

| Form | True when |
|---|---|
| `x in <layer>` | The path is in that layer. |
| `x in <alias or globs>` | The path matches. `not` globs exclude. |
| `"text" in cmd` (or `path`, `tool`, `file`) | The field contains the text. |
| `/regex/ in cmd` | The field matches the regex. |
| `x not in y` | The opposite. |
| `a = b`, `a != b` | Text equality. |
| `a < b`, `<=`, `>`, `>=` | Number comparison. False if either isn't a number. |
| `exists(x)` | The file exists, relative to the spec's folder. |
| `installed` | The tool in use is installed. |
| `check_fail` | The edited file breaks a layer rule. |
| `violations` | Some earlier action in this hook found violations. |
| `x` alone | `x` is not empty (`if path:`). |

Combine with `and`, `or` and `not`. `and` binds tighter than `or`.

## 11. Actions

An action line does one thing. `[a, b]` does several.

| Action | Effect |
|---|---|
| `deny` | Block the tool call (`pre_tool`), or report a block. |
| `ask` | Ask the user before the tool call runs. |
| `allow` | Do nothing; useful as an explicit branch. |
| `exit` | Stop this hook here. |
| `check` | Run the full `aspc check`. On `turn_end` it stops the agent once while anything fails, then lets the turn end, so it can't loop. |
| `prompt "text"` or `"text"` | Add a message for the agent. |
| `inject layer.<name>` | Add that layer's compiled rules to the agent's context. |
| `inject <snippet>` | Add a text snippet from `use <file> as <snippet>`. |
| `load <file.aspc>` | Add that spec's rules to the context, run its hooks for this event, and on `write` check the file against it. |
| `load <names> from <file.aspc>` | Add just those layers, aliases or snippets. |
| `run <cmd>` | Run a named command from `cmds:` or a raw command, and report failures. |
| `card.<name>` | Suggest an action by name to the harness. |
| `agent.<name>(args) [or fallback]` | Tell the agent to hand this to a sub-agent (section 13). |
| `skill.<name>(args) [or fallback]` | Tell the agent to use a skill (section 13). |
| `<rule>(x)` | Call a rule (section 12). |
| `return [value]` | Inside a `rule`, return. |

Unknown actions, rules, layers and snippets are errors when the spec loads.

## 12. rule: reusable logic

A rule is a small named function for hooks. It takes at most one parameter
and returns a value.

```aspc
rule classify(p) max 4:
  if p in **/*.test.ts: return test
  elif p in src-tauri/**: return native
  else: return app
on write:
  if classify(path) = native:
    prompt "Check the FFI boundary."
```

- `max N` limits how deep it may call itself (default 8).
- Arguments can do simple arithmetic: `count(n + 1)`.
- A rule can also run actions, which then apply to the hook that called it.

## 13. Agents and skills

```aspc
config:
  agents: reviewer
  skills: release-notes
  missing_skill: warn
on write:
  if path in src-tauri/**:
    agent.reviewer("Audit the FFI boundary", path) or prompt "Review the FFI boundary yourself."
  elif path in src/**:
    skill.release-notes(path)
```

- `agent.reviewer(...)` tells the agent to hand the task to the `reviewer`
  sub-agent, with the arguments as context.
- `skill.release-notes(...)` tells the agent "Use the `release-notes` skill"
  with the arguments.
- A sub-agent is available if listed under `agents:` or it has
  `.claude/agents/<name>.md`, `.cursor/agents/<name>.md` or
  `.aspc/agents/<name>.aspc`. A skill is available if listed under `skills:`
  or it has `.claude/skills/<name>/SKILL.md` or `~/.claude/skills/<name>/SKILL.md`.
- When it isn't available, `or <fallback>` runs instead if given; otherwise
  `missing_agent` / `missing_skill` decides.
- `aspc init` writes a starter file for each listed agent or skill that has
  none, and never changes files that exist.

## 14. Nested specs

Any `repo.aspc` below the root is loaded too.

- Its layer globs and `test` paths are relative to its own folder. Start a
  glob with `/` to mean the repo root.
- Its hooks only run for files inside its folder.
- It may add layers, rules, snippets and hooks, but not redefine anything that
  already exists. Its `config:` and `cmds:` are ignored.

## 15. Built-in protection

These apply without any spec lines:

- The `pre_tool` hook blocks agent edits to `*.aspc` files, `.aspc/`,
  `.claude/`, `.git/hooks/` and the other tools' hook settings (`.codex/`,
  `.zcode/`, `zcode.json`, `.clinerules/hooks/`, `.agents/hooks.json`,
  `.opencode/plugins/`).
- It asks the user before Bash commands that mention `.aspc`, `.claude/`,
  `.git/hooks`, `core.hooksPath`, `--no-verify`, `ASPC_ARCHITECT` or one of
  those settings paths.
- It asks before an edit that adds an `aspc-allow` comment, and before
  `aspc baseline` without `--prune`.
- The pre-commit hook blocks commits that change those files.
- A human sets `ASPC_ARCHITECT=1` to make such changes on purpose.

## 16. Commands

Every command takes `--spec <file>` (default `repo.aspc`) and `--root <dir>`
(default `.`).

In a terminal, `check`, `diff` and their errors are in colour: the file and
line in bold, the layer in magenta, the rule in yellow and the fix in green.
With the default `--color auto`, piped output is plain text. Hooks, MCP and
the AGENTS.md block are always plain text.
`--color never` turns colour off and `--color always` keeps it when piped.
aspc also follows `NO_COLOR` and `CLICOLOR_FORCE`.

| Command | What it does |
|---|---|
| `aspc check` | Check every file against the layer rules. Exit 1 on violations, 2 on a spec error. `--exceptions` also lists breaks that `aspc-allow` comments allow. Files that haven't changed since the last run reuse their results from `.aspc/cache/` (which ignores itself in git); `--no-cache` checks every file again. The cache can't see files that git ignores: after adding or deleting an ignored file that an import points at, delete `.aspc/cache/` and run `aspc check` again (`--no-cache` leaves the stored results in place). The pre-commit hook always runs `--no-cache`. |
| `aspc diff --base main` | Report only violations that are new since a git ref; for CI. `--spec-from-head` judges with the working tree's spec; `--allow-spec-change` permits changes to the spec files; `--allow-exceptions` permits new `aspc-allow` comments. |
| `aspc baseline` | Record every current violation in `.aspc/baseline`, so only new ones fail. `--prune` removes entries that are fixed and never adds any. See [Baseline](#19-baseline). |
| `aspc lock` | Record current `lock` signatures in `.aspc/.lock`. |
| `aspc compile` | Print the compiled rule block that goes into `AGENTS.md`. |
| `aspc init` | Write the hook settings for each tool in `targets:` (`.claude/settings.json` by default), the `AGENTS.md` block, the `@AGENTS.md` line in `CLAUDE.md` (for Claude Code), the pre-commit hook, and agent and skill stubs. Run it again after changing the spec. |
| `aspc adopt` | Show how the hand-written text of the root `AGENTS.md` would move into the spec: each paragraph or list item as a `guide:` line, headings as comments. Code blocks, tables, HTML and `@file` lines stay in `AGENTS.md`. `--write` applies it: it copies `AGENTS.md` to `.aspc/AGENTS.md.bak` first, and changes `AGENTS.md` only after the spec loads with the new guides. |
| `aspc hook <event>` | Run the `on <event>` blocks for a JSON event on stdin. The hooks `init` writes call this. `--exec-run` runs `run` commands; `--run-timeout` sets their limit in seconds. `--format` picks the reply: `claude`, `codex`, `zcode`, `cline`, `antigravity`, `opencode` or `aspc` (default `auto`, from the payload). The event `post_tool` becomes `write` or `read` by the tool that ran. |
| `aspc mcp` | Start an MCP server with `aspc_check`, `aspc_rules` and `aspc_explain`, for harnesses without hooks. |
| `aspc explain [keyword]` | A short entry on one keyword, or the list of keywords. |
| `aspc approve <code>` | Approve one action that aspc asked about where the tool can't show its own prompt (Cline, and asks that Codex's and OpenCode's settings can't express). The agent's next try of it goes through once, within 15 minutes. Run it yourself; agents can't. |

`examples/github-actions-aspc.yml` runs `aspc diff` on pull requests.

## 17. What gets enforced

| Part of the spec | Enforced? |
|---|---|
| `fails:` / `passes:` examples | Yes, every time the spec loads. |
| Layer rules and limits | Yes: `check`, `diff`, pre-commit, and hooks that use `check`, `check_fail` or `load`. |
| `config` `ask` / `deny` | Yes, before each tool call. |
| `deny` / `ask` actions in `pre_tool` | Yes, before the tool call. |
| `check` on `turn_end` | Stops the agent once while anything fails. |
| `guide`, `prompt`, `inject`, agent and skill hand-offs | No. The agent reads them and follows them by choice. |
| Bash edits | Not seen by `write` hooks; caught by `check` on `turn_end`, pre-commit and CI. |

The only gate the agent can't get around is `aspc diff` in CI with branch
protection, because `git commit --no-verify` skips the local hook.

## 18. Recommended setup

To catch drift while the agent works, not only at commit, add these two hooks:

```aspc
on write:
  if check_fail:
    deny
on turn_end:
  check
```

- **`on write`**: after each edit, the agent gets the broken rules for that
  file, with their fixes, and nothing when the file is fine.
- **`on turn_end`**: the first time the agent tries to finish a turn while
  anything fails, it's sent back to fix it; after that the turn can end, so
  it can't loop. If
  the repo already has violations, run `aspc baseline` first, or they will
  stop every turn.

`aspc init` prints a tip when a spec with layers has neither hook. Add
`aspc diff` in CI (see `examples/github-actions-aspc.yml`) as the final gate.

What the agent reads stays small: the `AGENTS.md` block holds the rules once,
hooks send nothing while the code follows them, and a hook never sends more
than 20 violation lines at once (`aspc check` lists them all).

## 19. Baseline

For a repo that already breaks some rules, record those breaks once so only
new ones count:

```
aspc baseline           # record every current violation
aspc baseline --prune   # after fixing some: drop their entries
```

- **What it skips:** `aspc check`, the `check` and `check_fail` hooks and the
  MCP `aspc_check` tool leave out violations listed in `.aspc/baseline`.
  `aspc diff` already reports only new violations, so it doesn't need it.
- **How entries match:** by file, layer, rule and the text of the line, not
  the line number. Moving code up or down keeps its entry. A second copy of
  the same break, or any change to that line, counts as new.
- **Fixed entries:** `aspc check` notes how many entries no longer occur.
  `--prune` removes them and never adds new ones, so the baseline only shrinks.
- **Who can change it:** `.aspc/` is protected, so agents can't edit the file.
  An agent running `aspc baseline` (without `--prune`) is asked for approval,
  because it accepts every current break. The pre-commit hook blocks commits
  that change it unless `ASPC_ARCHITECT=1` is set, and `aspc diff` reports the
  change in CI.

## 20. Rule ids and exceptions

A rule or limit line can end in `as <id>`. Only rules with an id can be
allowed, so the spec decides which rules may have exceptions at all.

```aspc
layer features src/features/**:
  !ast <button -> ui/Button as raw-button
  limit functions:
    params: 4 -> "pass an options object instead" as many-params
```

In code, a comment on the same line as the break, or on the line above it,
allows that one break:

```
// aspc-allow raw-button: the payment embed requires a native button
export const Pay = () => <button onClick={pay}>Pay</button>;
```

- **A reason is required.** `aspc-allow raw-button` with nothing after `:`
  allows nothing, and the violation says so.
- **Violations show the id**, as in `... -> use ui/Button (id: raw-button)`.
- **Unknown ids are errors:** an `aspc-allow` for an id no rule has is
  reported, so a typo can't hide a break.
- **Visible:** `aspc check` notes how many breaks are allowed, and
  `aspc check --exceptions` lists each with its reason. `aspc diff` reports
  every exception the base branch didn't have, and fails unless run with
  `--allow-exceptions`. The CI example passes that flag only when a reviewer
  adds the `aspc-exception` label.
- **Agents ask first:** the `pre_tool` hook asks before an Edit or Write that
  adds an `aspc-allow` comment. An agent that adds one through Bash is still
  caught by `aspc diff` in CI.
- **Ids are unique** across the spec. `test` rules can't take one, because
  they have no line in code to allow. A regex that contains ` as ` must be
  quoted, or its last word is read as an id.
- **Baseline:** allowed breaks are never written to `.aspc/baseline`.

## 21. Rule self-tests

A rule can carry small examples, indented under it. `fails:` is code that
must break the rule, and `passes:` is code that must not.

```aspc
layer features src/features/**/*.tsx:
  !ast <button -> ui/Button
    fails: "const A = () => <button>Pay</button>;"
    passes: "const A = () => <Button>Pay</Button>;"
  !import lodash
    fails: 'import _ from "lodash";'
```

- **When they run:** every time the spec loads, so in `aspc check`, every
  hook, `aspc diff` and MCP. Each example is checked as a file of its own,
  against its rule alone. A wrong result is a spec error (exit 2), naming
  the example's line.
- **What they catch:** a rule that matches nothing, such as a typo like
  `!ast <buton`, makes its `fails` example fail. A rule that matches too
  much makes a `passes` example fail.
- **Which rules:** `import`, `!import`, `!ast` and `!regex`. `uses`, `lock`
  and `test` depend on other files, so they can't take examples.
- **File type:** taken from the layer's glob when it ends in an extension,
  like `*.tsx` or `*.{tsx,ts}`. Otherwise write it after the keyword:
  `fails tsx: "..."`.
- **Quoting:** use double or single quotes. Inside them, `\n` starts a new
  line, `\t` is a tab, and `\"`, `\'` and `\\` stand for themselves.
- **Not in AGENTS.md:** examples stay out of the compiled block, so they
  cost the agent no tokens. `aspc explain fails` describes them.
- An `aspc-allow` comment inside an example allows nothing.
