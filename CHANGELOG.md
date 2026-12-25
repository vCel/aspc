# Unreleased

## Added
- `aspc adopt` moves the hand-written text of `AGENTS.md` into the spec:
  each paragraph or list item becomes a `guide:` line, with its heading as a
  comment above it. It only shows the plan unless given `--write`, which
  first copies `AGENTS.md` to `.aspc/AGENTS.md.bak` and takes text out of
  `AGENTS.md` only after the spec loads with the new guides. Code blocks,
  tables, HTML, `@file` lines and anything that can't be written as a guide
  stay in `AGENTS.md`. Guides the spec already has aren't added twice.
- Each language grammar is a Cargo feature (`lang-ts`, `lang-js`,
  `lang-python`, `lang-rust`; all on by default), so a build can leave out
  languages it doesn't need: 8.6 MB with all four, 6.7 MB with only
  TypeScript, 3.7 MB with none. A file in a left-out language fails `check`,
  `diff` and the hooks when a rule or `limit functions` needs to parse it,
  and `aspc baseline` won't record or prune while one does, so a smaller
  build can't pass where a full build would fail. `aspc --version` lists the
  grammars a build has.
- `aspc check` keeps each file's results in `.aspc/cache/check.json` and
  reuses them for files whose contents haven't changed: 12 ms instead of
  154 ms on 3,000 files when nothing or one file changed. The whole cache is
  dropped when the aspc version, the grammars built in, the spec, the lockfile, the list of files
  or a `tsconfig.json`, `jsconfig.json` or `Cargo.toml` in a checked file's
  folder or above it changes, even one that git ignores. Those configs are
  read once per run, and import resolution uses the same bytes, so a
  config edited mid-run can't leave a result under the wrong key. The folder ignores
  itself in git. `--no-cache` checks every file; `diff`, `baseline`, the
  hooks and MCP never use the cache, and the pre-commit hook that `aspc init`
  writes runs `aspc check --no-cache`.
- The README, `docs/GETTING_STARTED.md`, `docs/LANGUAGE.md` and
  `docs/EXAMPLES.md` in Simplified Chinese, Traditional Chinese, Japanese,
  Spanish and Brazilian Portuguese (`README.<lang>.md`, `docs/<lang>/`), with
  a language switcher at the top of every page. English stays the reference.
- Release builds use link-time optimization, one codegen unit and strip
  debug symbols: the binary goes from 10.8 MB to 8.6 MB and `check` is a
  little faster. A release build takes about twice as long.
- Colour in the terminal for `check`, `diff`, `check --exceptions` and error
  and note labels. Only when printing to a terminal; `--color auto|always|never`
  and `NO_COLOR` / `CLICOLOR_FORCE` change that. Hook, MCP and agent output
  stay plain.
- `native_asks: off` in `config`: aspc asks itself, with `aspc approve`, even
  in Codex and OpenCode. `init` then copies only `deny` rules into their
  settings. Default `on`.

## Changed
- The `AGENTS.md` block that `aspc init` writes ends with a line telling the
  agent to follow aspc's rules if anything else in `AGENTS.md` or
  `CLAUDE.md` disagrees with them.
- The ask before `aspc baseline` reads the command's words, so global options
  (`aspc --spec x baseline`, `aspc --color always baseline`) or a `--prune`
  elsewhere on the line no longer get past it. It, and the guards on
  `approve` and `init`, also read scripts passed to `sh -c`, `eval`,
  `cmd /c` or `pwsh -c`, and count only the subcommand itself, so
  `aspc check --root baseline` no longer asks. Shell comments are skipped,
  so `# --prune` or a quote in a comment no longer changes what they see.
  `env -u aspc aspc ...`, `env -S`, `$'...'` quoting and `cmd /c` scripts
  (where `#` is plain text) are read too. As a backstop, a command whose
  text reads as `aspc approve`, `init` or `baseline` in a way the reader
  can't follow (a `python -c` or `node -e` script, a heredoc) asks. Each
  place is judged on its own, and redirections (`>nul`, `2>&1`,
  `{fd}>file`) are left out, in `cmd` scripts too. Only aspc as the program
  (also behind `env`, `sudo`, `xargs`, `timeout`, `nohup` and the like,
  or after `then`, `do`, `else`, `!` and other shell keywords) is refused,
  so a script that only prints `aspc approve` is asked about instead. The
  backstop also finds aspc inside other languages' quoting, such as Ruby's
  `%x{...}` or Perl's `qq<...>`, and reads `'--prune'` as `--prune`.
- Rust edition 2024 (was 2021). Building aspc now needs Rust 1.90 or
  newer, set as `rust-version` in `Cargo.toml`.
- Before handing an ask to Codex's or OpenCode's own prompt, aspc checks that
  their settings still hold the rule, and asks itself if they don't.
- `aspc init` takes out what it set up for tools no longer in `targets:`:
  their hooks, the files it wrote, and its Codex and OpenCode permission
  rules. Your own hooks and entries stay.
- OpenCode: `init` takes out one copy of each entry it added earlier, from
  the end, so an identical entry of yours is kept. It also keeps track of its
  entries when `opencode.json` can't be edited, to take them out later.
- Cline: finishing a task (`attempt_completion`) gets `pre_tool` rules and
  `config` asks and denies first, every time, before the once-only end of
  turn check.
- Docs: the force-push example now also asks on combined or quoted flags
  like `-fu`, `"-f"` and `\-f`, the Tauri example runs the tests after edits in
  `src/state` and `src/ipc`, the monorepo example runs `pnpm -r test` at the
  end of each turn, and the docs say that `turn_end` sends the agent back
  once, then lets the turn end (not every tool shows a warning).

## Security
- The check cache no longer writes through links. If `.aspc` or
  `.aspc/cache` is a link or not a real folder, `check` runs without a cache.
  The temporary file and `.gitignore` are created only when nothing is there
  yet, so a planted link at either path is never followed, and `check.json`
  is replaced by a rename rather than written in place. The cache is read
  only from a regular file of at most 256 MiB, checked on the file once it
  is open, so a link, FIFO or device there, even one swapped in mid-run,
  can't redirect or block `check`.

# aspc 0.13.0

aspc's hooks now work in Codex, Z Code, Cline, Antigravity and OpenCode, not
only Claude Code.

## Added
- `targets:` in `config`: `claude`, `codex`, `zcode`, `cline`, `antigravity`,
  `opencode` or `all` (default `claude`). `aspc init` writes each tool's hook
  settings: `.codex/hooks.json`, `.zcode/config.json`,
  `.clinerules/hooks/*`, `.agents/hooks.json` and `.opencode/plugins/aspc.js`,
  keeping hooks that aren't aspc's.
- `.aspc/hook.sh <tool> <event>`: the one script every tool's hook calls. It
  runs `aspc hook` from the project root.
- `aspc hook` reads each tool's payload (Codex and Z Code share Claude Code's;
  Cline's `hookName`; Antigravity's `hookEventName` and `toolCall`) and replies
  in its format with `--format codex|zcode|cline|antigravity|opencode`.
- Tool names are mapped to Claude Code's (`execute_command`, `run_command`,
  `bash` become `Bash`; `write_to_file`, `write_file`, `write` become `Write`;
  `replace_in_file`, `edit_file`, `apply_patch`, `edit` become `Edit`), so one
  spec's rules mean the same in every tool.
- The event `post_tool` becomes `write` or `read` by the tool that ran, for
  tools with one hook after every tool call.

## Changed
- A Codex patch that changes several files is checked file by file, and is
  denied if any of them is protected.
- `init` copies `config: ask:` and `deny:` rules into Codex's and OpenCode's
  own permission settings (`.codex/rules/aspc.rules`, and `permissions` in
  `opencode.json`), so those tools show their own approval prompt. aspc's
  OpenCode entries go last and are replaced on each `init`; the user's own are
  kept. `.aspc/native.json` records what was copied, and the hook lets those
  asks through to the tool's prompt.
- Where the tool can't show its own prompt (Cline, and asks that Codex's and
  OpenCode's settings can't express), an ask refuses the call with a code. The user runs `aspc approve <code>` and the
  agent's next try of that exact action goes through once, within 15 minutes.
  Agents can't run `aspc approve` or edit `.aspc/approvals` themselves.
- Cline is checked when it tries to finish a task (`attempt_completion`) and
  sent back once when rules still fail, like Stop in the other tools. `init`
  writes Cline's `PreToolUse` hook whenever `turn_end` is used.
- `init` writes `.aspc/.gitignore` so approvals stay out of git.
- `opencode.json` and `opencode.jsonc` are protected from agent edits too.
- The other tools' hook settings are protected like `.claude/`: agents can't
  edit them, Bash commands that mention them ask first, and the pre-commit
  hook blocks commits that change them. The pre-commit check now also matches
  these paths in a subfolder.
- `CLAUDE.md` gets the `@AGENTS.md` line only when Claude Code is a target.

- Review fixes: an approval code covers the exact edit text and the task, so a
  changed edit needs a new approval; `.aspc/approvals` is locked while it is
  read and rewritten, and an approval only counts once it has been removed;
  `aspc approve` is refused with extra spaces, options or a path too.
- Each file in a Codex patch is checked with its own text, so a rule about
  one file, or a new `aspc-allow` in one file, isn't hidden by another file.
- Settings folders (`.codex/`, `.clinerules/hooks/`, `opencode.json`, ...) are
  protected at any depth, for projects below the repository root, in hooks and
  in `aspc diff`.
- A timed-out `run` command is stopped with everything it started, and the
  hook replies on time even if a background program keeps its output open.
- Cline: "sent back once" is kept per task, and counts failing `run` commands.
- `init` keeps your own hooks that share a group with aspc's, won't overwrite a
  settings file it can't read, removes Cline hooks it wrote for events no
  longer used, and adds a line break before new `.gitignore` lines.
- OpenCode: notes from the check before a tool call reach the agent with the
  call's result, and a send-back that fails to reach OpenCode is tried again.

## Docs
- README: a Numbers section with measured check and hook times, the size of
  the AGENTS.md block against plain AGENTS.md rules, and the binary size.
  `bench/speed.py` and `bench/sizes.py` rerun the measurements.
- docs/GETTING_STARTED.md: install, a first spec, `aspc init` for each tool,
  turning hooks on in each tool, what runs automatically, and the CI gate.
- README visuals: a logo, badges, an animated terminal demo recorded from
  real aspc runs, an AGENTS.md vs aspc comparison, a how-it-works diagram and
  a speed chart of the measured numbers. They are SVGs in `docs/assets/`, with
  light and dark versions, made by the scripts in `docs/assets/gen/`.

## Not yet
- These tools' payloads and replies follow their hook docs and are covered by
  tests, but haven't been run inside each tool yet.
- That Cline's `PreToolUse` hook sees `attempt_completion` comes from how its
  tools work, not from its hook docs; `TaskComplete` feedback stays as a
  fallback.
- The generated `.codex/rules/aspc.rules` follows Codex's rules docs but
  hasn't been run through `codex execpolicy check`.

# aspc 0.12.1

Fixes for three problems found while writing docs/EXAMPLES.md.

- **Quote marks in an unquoted `!regex`:** a pattern like `key\s*=\s*["']`
  used to swallow the rest of its line, so the `->` fix and the `as` id were
  lost. The pattern now ends at the first ` ->`, and quotes count only after
  it. A trailing `# comment` is still stripped.
- **No empty AGENTS.md block:** a spec with nothing for the agent to read (no
  layers, rules, guides or cmds) no longer writes an empty block. `aspc init`
  removes an old block instead, and doesn't add `@AGENTS.md` to CLAUDE.md.
- **Catch-all layers and `uses`:** a layer that also holds the importing file
  (like `layer secrets **/*.ts`) no longer counts as another layer, so `uses
  none` stops flagging every import.
- docs/EXAMPLES.md: example 5 now uses `uses none` and a quoted-mark regex, and
  a new example 7 chains most of aspc in one spec.

# aspc 0.12.0

Rules can now test themselves, so a rule that quietly matches nothing is caught.

## Added
- `fails: "..."` and `passes: "..."` lines indented under an `import`,
  `!import`, `!ast` or `!regex` rule. `fails` code must break the rule;
  `passes` code must not.
- Every example runs each time the spec loads (`check`, hooks, `diff`, MCP).
  A wrong result is a spec error naming the example's line, such as
  "self-test failed: this `fails` example doesn't break `!ast <buton`, so the
  rule may match nothing".
- The file type comes from the layer's glob (`*.tsx`, `*.{tsx,ts}`), or is
  written as `fails tsx: "..."`. `\n`, `\t`, `\"`, `\'` and `\\` work inside
  the quotes.
- `aspc explain fails` (also `passes`, `examples`, `self-test`).
- docs/LANGUAGE.md section 21; the example repo.aspc has a self-test.

## Notes
- Examples stay out of the AGENTS.md block, so they add no tokens for the agent.
- `uses`, `lock`, `test` rules and `limit` lines can't take examples; aspc
  says so when the spec loads.
- An `aspc-allow` comment inside an example allows nothing.

# aspc 0.11.0

Rules can have ids, and a human can allow one break of such a rule in code,
with a reason, in a way that shows up in review.

```
layer features src/features/**:
  !ast <button -> ui/Button as raw-button

// aspc-allow raw-button: the payment embed requires a native button
export const Pay = () => <button>Pay</button>;
```

- `as <id>` at the end of a rule or limit line gives it an id. Only rules
  with an id can be allowed. Ids are unique; `test` rules can't take one.
- `aspc-allow <id>: reason` on the break's line or the line above allows
  it. Without a reason it allows nothing and the violation says so. An
  `aspc-allow` for an unknown id is itself a violation.
- Violations of rules with an id end in `(id: <id>)`.
- `aspc check` notes how many breaks are allowed; `--exceptions` lists them.
- `aspc diff` reports each exception the base didn't have and fails unless
  given `--allow-exceptions`. The CI example adds that flag when a reviewer
  sets the `aspc-exception` label.
- The `pre_tool` hook asks before an Edit or Write that adds an
  `aspc-allow` comment (keeping an existing one doesn't ask).
- Allowed breaks are never recorded in `.aspc/baseline`.
- `aspc explain id` (also `aspc-allow`, `exceptions`) explains it in 9 lines.
- docs/LANGUAGE.md: new section 20. The example spec's `!ast` rule has an id.
- 71 tests.

# aspc 0.10.0

A baseline lets a repo with existing violations use the strict checks.

```
aspc baseline           # record every current violation in .aspc/baseline
aspc baseline --prune   # drop entries that are fixed; never adds new ones
```

- `aspc check`, the `check` and `check_fail` hooks and the MCP `aspc_check`
  tool leave out recorded violations, so only new ones fail or stop the agent.
- Entries match by file, layer, rule and line text, not line number: moving
  code keeps its entry, while a second copy or a changed line is new.
- `aspc check` notes how many entries are fixed. `--prune` only shrinks the file.
- An agent running `aspc baseline` without `--prune` is asked first. `.aspc/`
  stays protected from edits, and the pre-commit hook and `aspc diff` still
  report changes to it.
- A malformed `.aspc/baseline` is an error, not an empty baseline.
- docs/LANGUAGE.md: new section 19, "Baseline".
- 70 tests.

# aspc 0.9.0

Limits can count characters, and can differ by file type.

```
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

- New measure `chars` for functions and files. It counts characters, not
  bytes, so Japanese text counts one per character. A function is counted from
  its first character to its last.
- Inside a `limit` block, `if type in <extensions>:`, `elif type in ...:`
  and `else:` (spelled as in hook conditions) give each file type its own limits. Extensions are matched
  without the dot and ignore case (`.TSX` and `tsx` are the same).
  `else` covers every type not named above it, including files with no
  extension. Branches work with `unless`, and for functions they go by the
  file the function is in.
- A block is either plain lines or branches, not both. One `if` per block;
  an empty branch, a stray `else`, `else if` instead of `elif`, or a line
  outside a branch is an error.
- The same measure may now appear more than once in a layer, as long as the
  file types don't overlap (for example `lines` under `if type in ts` and
  under `else`). Overlapping ones are still an error.
- Reports name the branch: `limit files lines 50 for other types (file is 63 lines)`.
- The AGENTS.md block keeps the branches as written, and `aspc explain limit`
  (or `chars`, `type`) covers them.
- New docs/LANGUAGE.md: a full reference for the spec language and commands.
  The example repo.aspc now shows `unless`, `chars` and file-type branches.
- 67 tests (2 new, plus new parser error cases).

## Drift and token check

- `deny` after `if check_fail` now tells the agent which rules the edited
  file breaks, with their fixes, instead of only "denied by an aspc hook".
  The agent no longer has to run `aspc check` to find out.
- Hooks send at most 20 violation lines at once, then "... and N more".
  A repo with old violations no longer fills every turn with them.
- Fixed: a pattern with an unclosed bracket, like `!ast <button, fetch( -> ui/Button`,
  swallowed the rest of the line, so `fetch(` and the `-> ui/Button` fix were lost.
- The `AGENTS.md` block's last line is shorter and says the rules are
  enforced: "aspc enforces these rules (`aspc check`, pre-commit, CI). Run
  `aspc check` before finishing; `aspc explain <keyword>` explains one keyword."
- `aspc init` prints a tip when a spec with layers has no `on write` and
  `on turn_end` hooks, since without them rules are only checked at commit.
- docs/LANGUAGE.md: new section 18, "Recommended setup".
- 69 tests.

# aspc 0.8.1

Limits can now have exceptions.

```
limit functions unless name in render*, main or path in src/features/generated/**:
  lines: 40 -> "split it into smaller functions"
limit files unless path in **/generated/**:
  lines: 300
```

- `unless name in ...` skips functions whose names match (`*` is a wildcard,
  so `render*` covers `renderRow`). Functions only.
- `unless path in ...` skips files matching the globs, relative to the repo root.
- Join both with `or`. The exception covers every line in that `limit` block.
- To except only one measure, write it in its own block:
  `limit functions unless name in main:` with `lines`, then `limit functions:` with `params`.
  Each measure may still appear only once per layer.
- Bad patterns, `unless name` on `limit files`, and unknown words after
  `unless` are errors when the spec loads.
- The AGENTS.md block keeps the `unless` clause, and `aspc explain limit`
  covers it. The entry tells the agent not to add exceptions itself.
- 65 tests (2 new, plus new parser error cases).

# aspc 0.8.0

Judgement notes and size limits can live in repo.aspc.

- `guide: "..."` holds advice that nothing checks, such as "write clear commit messages".
  - At the top level it applies to the whole repository; under a layer, to that layer's files only.
  - `aspc init` copies guides into the AGENTS.md block, so the agent reads them once per session.
- `limit` blocks inside a layer set size limits that `aspc check` enforces:
  ```
  limit functions:
    lines: 40 -> "split it into smaller functions"
    params: 4 -> "pass an options object instead"
  limit files:
    lines: 300
  ```
  - Functions are found with the parser in JS/TS/TSX, Rust and Python: declarations, methods, arrow functions and function expressions.
  - `lines` runs from a function's first line to its last, comments and blank lines included. `params` doesn't count `self`, `cls` or `this`.
  - Files without a grammar here, such as `.vue`, get the file limit only.
  - A break reads `src/f/a.ts:1 [f] limit functions lines 40 (checkout has 55 lines) -> split it into smaller functions`.
  - Errors for an unknown target or measure, a non-number, or the same limit twice in one layer.
- `aspc explain guide` and `aspc explain limit` describe both.
- The example repo.aspc has a top-level guide and a guide and function limits in the features layer.

# aspc 0.7.0

Skills are supported alongside sub-agents.

- `config:` takes `skills: a, b` (known skills) and `missing_skill: self | warn | error`, matching `agents:` and `missing_agent:`.
- New hook action `skill.<name>(args)` tells the agent to use that skill, for example `skill.release-notes(path)`. Like `agent.`, it takes `or <fallback>`.
- A skill counts as available when it is listed in `skills:` or has a `SKILL.md` in `.claude/skills/<name>/` or in `~/.claude/skills/<name>/`. When it isn't:
  - `self` (default): the agent is told to do that task itself.
  - `warn`: the action is skipped with a warning.
  - `error`: the hook blocks, and loading the spec fails.
- `aspc init` writes `.claude/skills/<name>/SKILL.md` stubs, with `name` and `description` front matter, for listed skills that have none. Existing skill files are never touched. Names must be lowercase letters, digits and hyphens (Claude Code's rule); other names, such as plugin skills, can be listed so they count as available, but get no stub.
- Hook JSON output has a `skills` list next to `agents`.
- The example repo.aspc uses a `release-notes` skill on writes in the features layer.
- Fixed a flaky test: two MCP tests shared one temp folder and could fail when run at the same time.

# aspc 0.6.1

- `aspc init` now links CLAUDE.md to AGENTS.md. Claude Code reads CLAUDE.md, not AGENTS.md, so before this it could miss the rules block entirely.
  - No CLAUDE.md: init creates one containing `@AGENTS.md`.
  - Existing CLAUDE.md: init adds `@AGENTS.md` at the end and leaves everything else as it was.
  - Already linked (`@AGENTS.md` or `@./AGENTS.md` on its own line): nothing changes, so running init again never adds a second line.
  - CLAUDE.md that is a symlink to AGENTS.md: left alone, since it already shows the same file.

# aspc 0.6.0

Agents can look up one rule keyword at a time instead of reading full documentation.

- `aspc explain <keyword>` prints a short entry (at most 14 lines) for one keyword: what it means, an example, and what to do if it is broken. `aspc explain` alone lists the keywords. Unknown keywords exit with code 2 and print the list.
- Keywords covered: `layer`, `uses`, `import`, `!import`, `!ast`, `!regex`, `lock`, `test`, `cmds`, `->`. Aliases such as `ast`, `regex`, `allowlist` and `arrow` also work.
- New MCP tool `aspc_explain` returns the same entry, for agents that use aspc through MCP.
- The AGENTS.md block written by `aspc init` now has one line pointing to `aspc explain`, so the agent knows the lookup exists without loading any docs.
- Hook violation messages end with a one-line reminder that `aspc explain <keyword>` explains a rule.
- Entries are built into the binary, so they always match the installed version and need no files or network.

# aspc 0.5.0

Layers can now say which other layers they may depend on.

## `uses`

```
layer features packages/ui/src/features/**:
  uses primitives
layer primitives packages/ui/src/primitives/**:
  uses none -> "primitives can't depend on app code"
```

- `uses a, b`: files in this layer may import files that belong to layers `a`
  and `b`, plus their own layer. An import of a file in any other layer is
  reported as `uses ../features/Card (in layer features, not in: none)`.
- `uses none`: no other layer.
- A layer without a `uses` line is unrestricted, as before.
- Files that belong to no layer are always allowed. To fence them off, put
  them in a layer.
- `-> replacement` works as on other rules. `uses` lists layer names, so they
  aren't expanded as `use ... as` aliases even when an alias has the same name.

## Checked when the spec loads

- Every name after `uses` must be a layer, with one `uses` line per layer.
- Layers can't depend on each other in a loop. `a uses b`, `b uses c`,
  `c uses a` fails with `layers depend on each other in a loop: a -> b -> c -> a`.
- In a spec pulled in with `use other.aspc as x`, its `uses` names get the same
  `x.` prefix as its layers.

## How imports are matched to files

`uses` follows imports to the file they point at. Packages and standard
libraries aren't files in the repo, so they're left to `import` and `!import`.

- **JS/TS:** relative imports, `index` files, the usual extensions, `./a.js`
  written for `a.ts`, and `compilerOptions.paths` and `baseUrl` from the nearest
  `tsconfig.json` or `jsconfig.json` (comments and trailing commas are fine).
- **Rust:** `crate::`, `self::` and `super::` paths, through `name.rs` and
  `name/mod.rs` under the crate's `src/`. Paths used inline count too, so
  `crate::core::run()` uses the layer of `src/core`.
- **Python:** relative imports, and absolute ones that exist at the repo root
  or under `src/`, including folders without `__init__.py`.

This closes a gap allowlists leave open: `import ./, ../` lets primitives
reach `../features/Card`, and `uses none` now catches that.

## Not handled yet

- tsconfig `extends`, and workspace packages imported by name
  (`@acme/ui` from another package in a monorepo).
- Rust `#[path]` attributes, files under `src/bin/`, and other crates in a
  workspace.
- These imports are skipped rather than guessed, so `uses` may miss them but
  won't report false violations.

54 tests pass and clippy is clean.

# aspc 0.4.0

Import and `!ast` rules now read a real syntax tree (tree-sitter) for JS, JSX,
TS, TSX, Rust and Python instead of matching lines of text. Nothing in
`repo.aspc` has to change.

## What the parser catches that text matching missed

- **Comments and strings never match.** `// import x from "a"`, `"<button>"` and
  `'fetch(x)'` are ignored.
- **Multi-line statements are read whole.** `import {\n  Dialog,\n} from "@kobalte/core"`,
  a `<button` whose attributes span lines, and Python's `from a import (\n b,\n)`.
- **More import forms.** `import type`, `export ... from`, TS `import x = require("x")`,
  template literals without `${}`, imports inside functions, Python's
  `importlib.import_module("x")` and `__import__("x")`, and Rust's
  `extern crate` and `use ::x`.
- **Rust `use` trees are expanded.** `use std::{fs, io::{self, Read}}` gives
  `std::fs`, `std::io` and `std::io::Read`, so `!import std::io` can't be avoided
  by grouping.
- **Rust paths used inline count for `!import`.** `std::process::Command::new("sh")`
  with no `use` breaks `!import std::process`. Allowlists ignore inline paths, so
  `Vec::new` doesn't need listing.
- **Dynamic imports can't get round an allowlist.** In a layer with `import ...`,
  an import whose module isn't a literal (`import(name)`, `` require(`./x/${y}`) ``)
  is reported as `import <dynamic>`, since aspc can't show it's on the list.
  Blocklists ignore them, since there is nothing to compare.

## `!ast` patterns

| Pattern | Matches |
|---|---|
| `<button`, `<Dialog.Root` | that JSX element, and `createElement("button")` / `h("button")` |
| `fetch(`, `document.write(`, `Command::new(` | a call to that function or method, also `new X(` and `a?.fetch(` |
| `dbg!`, `std::dbg!` | that Rust macro |
| `fetch`, `document.cookie`, `std::process` | that name or path used in code |
| anything else (`#[derive`, `=>`) | the 0.3 token-aware line match |

A pattern that ends in a path matches longer paths that end with it:
`document.cookie` also matches `window.document.cookie`.

## Fallbacks

- Other extensions (`.vue`, `.svelte`, `.astro`, `.md`, ...) keep the 0.3 text
  matching.
- A file with syntax errors is checked both ways, so a broken line can't hide an
  import or a tag.
- `!regex` stays a line regex by design, and `lock` still reads signatures by
  balancing brackets.

## Other changes

- A replacement that is a sentence prints as written: `-> ask before adding a
  dependency` instead of `-> use ask before adding a dependency`.
- Rust allowlist targets are now full paths (`crate::x::a` instead of `crate::x`).
  Prefix patterns like `crate` or `crate::x` match the same as before.

## Building

- New dependencies: `tree-sitter` 0.25 and the JavaScript, TypeScript, Rust and
  Python grammars (0.23). They compile C code, so building aspc needs a C
  compiler (`cc`), which CI runners and dev machines normally have.
- 49 tests pass and clippy is clean. A check of 2,000 TSX files took under a
  tenth of a second in a debug build.

# aspc 0.3.1

Fixes all 27 findings from the v0.3 review and adds import allowlists.
`cargo test` runs 41 tests; `cargo clippy --all-targets` is clean; no new dependencies.

## New: `import` allowlists

```
layer primitives packages/ui/src/primitives/**:
  import  solid-js, @kobalte/core, ./, ../ -> "ask before adding a dependency"
layer features packages/ui/src/features/**:
  !import @kobalte/core, motion -> primitives/*
```

- `!import` is a blocklist: a matching import is a violation (`RuleKind::Import`).
- `import` is an allowlist: an import matching none of the patterns is a violation
  (`RuleKind::AllowImport`), reported as `import <target> (not in allowlist: a, b)`.
- `->` replacements and alias expansion work the same for both. `compile` prints each
  kind back with its own keyword. The parse error lists `import`, `!import`, `!ast`,
  `!regex`, `lock` and `test`.
- **Changed from the request:** matching is not `target.contains(p)`. Both kinds use one
  matcher: a pattern matches the module itself or anything under it (`react` matches
  `react/jsx-runtime`, not `react-dom` or `@/promotion`; `std` matches `std::fs`; `os`
  matches `os.path`). A pattern ending in `/` or `::` is a plain prefix (`./`, `crate::`),
  and a pattern with `*` is a glob. With `contains`, an allowlist entry like `react` would
  also allow `not-react`, which is finding 13 again.

## New: end-of-turn gate and a CI example

- **`check` action.** Runs the whole-tree `aspc check` inside a hook and reports every
  violation. The example spec now has:

  ```
  on turn_end:
    check
  ```

  `init` wires `turn_end` to Claude Code's Stop hook, so the agent can't finish a turn
  while the tree breaks the spec. This also catches files changed through Bash (`sed`,
  `>`), which no edit hook sees. It blocks once per stop: when Claude Code reports
  `stop_hook_active`, the violations come back as a message instead, so the agent can't
  loop forever. Every violation counts, including ones that were already in the repo, so
  start from a clean `aspc check`.
- **`examples/github-actions-aspc.yml`.** A pull request job that runs
  `aspc diff --base origin/<base>` with the base branch's spec and lockfile, and passes
  `--allow-spec-change` only when a reviewer adds the label `aspc-spec-change`. Its
  comments cover the branch protection and CODEOWNERS it needs to be a real gate.
  `init` doesn't write it; copy it into `.github/workflows/` and set the install step.

## Findings

| # | Finding | Status |
|---|---------|--------|
| 1 | Didn't compile | Fixed |
| 2 | Example spec fails `check` (regex split at `,`) | Fixed: an unquoted `!regex` is one regex; quote each one to list several. `{}`/`[]` depth tracked; every regex compiled at load, with its spec line |
| 3 | Hook ignores Claude Code's payload | Fixed: reads `hook_event_name`, `tool_name`, `tool_input.*`; flat payload still works; bad JSON exits 2 |
| 4 | Hook output not understood by Claude Code | Fixed: `--format auto/claude/aspc`. PreToolUse deny/ask via `permissionDecision`; PostToolUse/Stop block via `decision`; context via `additionalContext`. `--exec-run` runs `run` commands with a timeout and feeds failures back |
| 5 | allow/ask/deny never matched | Fixed: Claude's `Tool(arg)` syntax, `:*` prefixes, `Edit` covers all edit tools, `Read` covers Grep/Glob, compound commands split |
| 6 | Trust model easy to get around | Fixed where aspc can: built-in guard denies edits to `*.aspc`, `.aspc/`, `.claude/`, `.git/hooks/` and asks before Bash that mentions them, `--no-verify` or `ASPC_ARCHITECT`; init adds `Edit(...)` denies; `diff` judges with the base spec and lockfile and reports protected-file changes; nested specs can't redefine names; paths can't climb out of the root |
| 7 | `lock` missed real changes | Fixed: lockfile v2 keyed by `layer::file::symbol` with the full signature (multi-line, type braces, return type); reports unapproved, drift (was/now) and removed |
| 8 | Nested `if` flattened | Fixed: real block tree; bad indentation is an error |
| 9 | Typos ignored | Fixed: actions, conditions and rule calls validated at load |
| 10 | `in` reversed / aliases ignored | Fixed: layer, alias, field and glob-list right sides; empty left side never matches |
| 11 | Paths not normalized | Fixed: one helper for hook, MCP, checker and `exists()` |
| 12 | `*` crossed `/`; dotfolders skipped | Fixed |
| 13 | `!import` too loose | Fixed: per-language extraction (JS/TS incl. `require`/`import()`, Rust, Python), comment lines skipped, prefix matching |
| 14 | `diff` fragile | Fixed: counts per (file, layer, rule, line text), renames followed, errors passed up, unique temp worktree with cleanup on every path, refs resolved to a commit, paths from the repo top level |
| 15 | `test` reported per file | Fixed: once per layer, at the spec line |
| 16 | `init` overwrote files | Fixed: managed blocks in AGENTS.md and pre-commit (after the shebang), merged settings.json, honours `core.hooksPath`; running it twice changes nothing |
| 17 | MCP not JSON-RPC compliant | Fixed: -32700/-32600/-32601/-32602, `isError`, batches, `ping`, spec reloaded per call |
| 18 | Nested specs only in `hook` | Fixed: one loader for every command; nested globs and test paths rebased; nested hooks scoped to their folder |
| 19 | Payload controlled `depth` etc. | Fixed: depth from `ASPC_AGENT_DEPTH`; `installed` from PATH and `node_modules/.bin`; `check_fail` computed for the written file |
| 20 | Apostrophes treated as quotes | Fixed |
| 21 | `exit` stopped every block | Fixed: ends the current block only |
| 22 | `return` of a rule call / silent cap | Fixed, with a warning at the depth cap |
| 23 | `compile` didn't parse back | Fixed: quoted where needed; a test checks the round trip |
| 24 | Repeated work | Fixed: regexes and globs compiled once; `load` on write checks only that file |
| 25 | Unused config | Fixed: `max_turns` removed (warns); `mcp` exported as `enabledMcpjsonServers`; `agents` get stub files; `run <name>` uses `cmds` |
| 26 | Reads outside the root | Fixed for `use`, `load` and `exists()` |
| 27 | No tests | 41 unit tests; an evaluator struct replaced the long argument lists |

## Left as is, or done differently

- **`!ast` is still a text match**, now token-aware (`<button` no longer matches
  `<buttonGroup`) and skipping comment lines. A real parser (tree-sitter) would add
  dependencies, so I left that for you to decide.
- **`lock` reads signatures by balancing brackets**, capped at 40 lines, not a parser.
- **`--no-verify` can't be stopped locally.** The hook asks before such commands, but CI
  running `aspc diff` (see `examples/github-actions-aspc.yml`, with CODEOWNERS on `*.aspc`, `.aspc/` and `.claude/`) is the real
  boundary. aspc can't see approvals, so `diff` reports protected-file changes until
  someone passes `--allow-spec-change`.
- **No `tempfile` crate.** The diff worktree uses an exclusively created folder plus a
  cleanup guard, to avoid a new dependency.
- **`test` still only checks that the file exists.** Tying it to `cmds.test` is a design
  choice I didn't make for you.
- **`mcp` config** goes to `enabledMcpjsonServers`; aspc doesn't write `.mcp.json` because
  the spec has no server definitions.
- **Not tried against a live Claude Code.** The hook output follows Claude Code's hooks
  docs and is covered by tests with real payload shapes.

## Worth knowing

- An old `.aspc/.lock` is reported once; run `aspc lock` (as a human, `ASPC_ARCHITECT=1`).
- Unknown actions or conditions in a spec now fail at load instead of doing nothing.
- `#` starts a comment only with whitespace on both sides.
- In Claude format the hook exits 0 and blocks through JSON; it exits 2 when the input or
  the spec is broken. aspc format still exits 1 when it blocks.
- `init` always wires `pre_tool` so the built-in guard runs, and its pre-commit block
  rejects staged `.claude/` changes too. Commit the files init writes with `ASPC_ARCHITECT=1`.
- `init` rewrites `.claude/settings.json` with its keys in sorted order (content is kept).
- A nested spec's hooks run only for paths inside its folder, so not for Bash commands.
