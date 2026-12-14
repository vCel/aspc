# aspc examples: AGENTS.md vs aspc

Each example below takes a set of rules you might write in a plain
`AGENTS.md`, then writes the same rules in aspc, and shows what changes.
Every aspc spec here loads in aspc 0.12, and the outputs shown are what aspc
printed when we ran it.

The short version:

- **AGENTS.md is advice.** The agent reads it once and follows it if it
  remembers to. Nothing tells it when it drifts.
- **aspc is checked.** Rules run after each edit, at the end of each turn, at
  commit and in CI. The agent hears about a rule only when it breaks one.
- **The agent reads less.** Rules that aspc enforces through hooks and
  settings never reach the agent's context. "Agent reads" below counts the
  characters each version puts in front of the agent at the start of a
  session (about four characters per token).

Contents:

1. [A layered app](#1-a-layered-app)
2. [Guarding commands](#2-guarding-commands)
3. [Context on demand and hand-offs](#3-context-on-demand-and-hand-offs)
4. [Plan before new code](#4-plan-before-new-code)
5. [A monorepo with shared rules](#5-a-monorepo-with-shared-rules)
6. [Adopting aspc in an existing repo](#6-adopting-aspc-in-an-existing-repo)
7. [Patterns for chaining](#7-patterns-for-chaining)

## 1. A layered app

A design system, features built on it, and an app shell on top.

**As AGENTS.md**

```md
## Architecture
- src/ui is the design system. It must not import from features or app, and
  may only import solid-js and its own files. Ask before adding a dependency.
- src/features may import from src/ui only.
- In features, never use a raw <button> or <input>; use the components in src/ui.
- In features, never call fetch() directly; use the api client in src/app/api.ts.
- Keep components under about 2000 characters and other functions under 50
  lines. render* helpers are exempt.
- src/app may import from features and ui.
- After editing a feature, run npm test.
- Before finishing, make sure none of these rules are broken.
```

**As aspc**

```aspc
cmds:
  test: npm test
use src/ui/** as ui
layer ui ui:
  uses none
  import solid-js, ./, ../ -> "ask before adding a dependency to ui"
layer features src/features/**:
  uses ui
  !ast <button, <input -> ui/* as raw-elements
    fails tsx: "export const A = () => <button>Pay</button>;"
    passes tsx: "export const A = () => <Button>Pay</Button>;"
  !ast fetch( -> "call the api client in src/app/api.ts"
  limit functions unless name in render*:
    if type in tsx:
      chars: 2000 -> "split it into smaller components"
    else:
      lines: 50 -> "split it into smaller functions"
layer app src/app/**:
  uses features, ui
on write:
  if check_fail:
    deny
  elif path in features:
    run test
on turn_end:
  check
```

**What changes**

- **The agent is told at once.** After it writes
  `<button onClick={() => fetch("/pay")}>` in a feature, the edit hook sends:

  ```
  aspc rules broken in `src/features/Pay.tsx`:
  src/features/Pay.tsx:1 [features] !ast <button -> use ui/* (id: raw-elements)
  src/features/Pay.tsx:1 [features] !ast fetch( -> call the api client in src/app/api.ts
  ```

- **Drift elsewhere is caught too.** If a ui file imports a feature, even
  through a Bash edit the write hook never sees, the end-of-turn check stops
  the agent with `src/ui/X.tsx:1 [ui] uses ../features/Pay (in layer features, not in: none)`.
- **Tests run only when they matter**: `run test` fires after edits in
  features, and only when the file is clean.
- **The rule tests itself**: if someone later breaks the `<button` pattern,
  the `fails` example stops the spec loading.
- **Agent reads:** about 640 characters for the AGENTS.md version, about 690
  for the aspc block. Here the two are close, because the agent should know
  the layer rules up front. The difference is that aspc checks them.

## 2. Guarding commands

**As AGENTS.md**

```md
- Never read .env files.
- Never run rm -rf.
- Ask me before any force push.
- Ask me before adding a dependency, and say which package and why.
```

**As aspc**

```aspc
config:
  deny: "Read(**/.env*)"
on pre_tool:
  if tool = Bash:
    if "rm -rf" in cmd: deny
    elif /git push.*(--force|-f)\b/ in cmd: ask
    elif /^(npm|pnpm|yarn) (add|install) \S/ in cmd:
      [ask, "New dependencies need the user's OK. Say which package and why."]
    else: allow
```

**What changes**

- **Blocked before it runs.** `rm -rf build` is denied, `git push --force`
  and `pnpm add lodash` wait for your OK, and plain `npm install` or `ls` go
  through silently.
- **The `.env` rule becomes a permission** in `.claude/settings.json`, so
  Claude Code refuses the read itself.
- **Agent reads:** about 150 characters for AGENTS.md. In aspc none of these
  rules reach the AGENTS.md block; the agent only sees a message when it
  tries one of these commands.

## 3. Context on demand and hand-offs

A Tauri app with Rust code behind an FFI boundary. The FFI notes matter only
when the agent works in Rust, so they shouldn't sit in every session.

**As AGENTS.md**

```md
## Rust (src-tauri)
- Never use .unwrap(); return an error instead of panicking.
- Remove dbg! before finishing.
- FFI rules: every command returns Result<T, String>; never panic across the
  boundary.
- After changing Rust code, ask the ffi-reviewer sub-agent to review it.

## Features
- Never use a raw <button>; use ui/Button.
- After adding a feature, use the release-notes skill.
```

**As aspc**

```aspc
config:
  agents: ffi-reviewer
  skills: release-notes
  missing_skill: warn
use docs/ffi.md as ffi_notes
layer native src-tauri/src/**/*.rs:
  !regex \.unwrap\(\) -> "return an error instead of panicking" as unwrap
    fails: "fn f() { x.unwrap(); }"
    passes: "fn f() -> Result<(), String> { x.map_err(|e| e.to_string())?; Ok(()) }"
  !ast dbg! -> "remove debug output"
layer features src/features/**/*.tsx:
  !ast <button -> ui/Button
rule area(p) max 2:
  if p in native: return native
  elif p in features: return features
  else: return other
on read:
  if area(path) = native:
    [inject layer.native, inject ffi_notes]
on write:
  if check_fail:
    deny
  elif area(path) = native:
    agent.ffi-reviewer("Review this FFI change", path) or "Re-read docs/ffi.md and check the boundary yourself."
  elif area(path) = features and not exists(CHANGELOG.md):
    skill.release-notes(path)
```

**What changes**

- **Notes arrive when they're needed.** When the agent reads a Rust file,
  `inject` adds the text of `docs/ffi.md` and repeats the native rules, so
  they're fresh as it starts work there. Reading a feature file adds
  nothing, and the FFI notes never sit in AGENTS.md.
- **One `rule` routes everything.** `area(path)` is written once and used by
  both hooks.
- **Hand-offs happen in order.** A clean Rust edit gets "Delegate to the
  `ffi-reviewer` sub-agent: Review this FFI change, src-tauri/src/lib.rs". A
  Rust edit that adds `.unwrap()` is blocked first, so the reviewer only sees
  code that already follows the rules.
- **Fallbacks are built in.** If the `ffi-reviewer` agent isn't installed,
  the text after `or` is sent instead.
- **Agent reads:** about 390 characters for AGENTS.md, about 400 for the aspc
  block, which holds the layer rules but not the FFI notes or the hand-offs.

## 4. Plan before new code

New feature files start from an agreed plan. This uses the grill-me skill
(an interview about the plan) as the gate.

**As AGENTS.md**

```md
- Before creating a new file in src/features, interview me about the plan
  with the grill-me skill and write it to docs/plans/current.md.
- Once a plan exists, follow it and update it if it changes.
```

**As aspc**

```aspc
config:
  skills: grill-me
layer features src/features/**:
  guide: "New features start from a plan in docs/plans/."
on pre_tool:
  if tool = Write and path in features and not exists(path):
    if not exists(docs/plans/current.md):
      [deny, skill.grill-me("Interview the user, then write the agreed plan to docs/plans/current.md", path)]
    else:
      "Follow docs/plans/current.md. Update it if the plan changes."
```

**What changes**

- **The gate is real.** Creating `src/features/Cart.ts` with no plan is
  denied, with "Use the `grill-me` skill: Interview the user, then write the
  agreed plan to docs/plans/current.md".
- **Edits to existing files pass silently**, because `not exists(path)` only
  matches new files.
- **Once the plan exists**, new files go through with a reminder to follow it.
- Keep plans outside `.aspc/`: aspc stops agents from editing that folder.
- The published grill-me can only be started by you (`/grill-me`). To let the
  agent start it, copy it into `.claude/skills/grill-me/` and remove
  `disable-model-invocation: true`.

## 5. A monorepo with shared rules

Each package has its own rules, and security rules apply everywhere.

**As AGENTS.md** (one file per package, plus one at the root)

```md
<!-- AGENTS.md -->
- Never read document.cookie or localStorage directly; use the session helper.
- Never hard-code API keys; read them from the environment.
- Before finishing, run pnpm -r test.

<!-- packages/web/AGENTS.md -->
- Pages must not import from the api package; call the api over HTTP.

<!-- packages/api/AGENTS.md -->
- The api has no UI code: never import react or solid-js.
```

**As aspc**

`specs/security.aspc`, shared:

```aspc
layer secrets **/*.ts, **/*.tsx:
  !ast document.cookie, localStorage -> "use the session helper in packages/web/src/session.ts"
  !regex (api|secret)_?key\s*=\s*\S -> "read it from the environment" as hardcoded-key
    fails ts: "const api_key = 123;"
    passes ts: "const apiKey = process.env.API_KEY;"
```

`repo.aspc` at the root:

```aspc
cmds:
  test: pnpm -r test
load secrets from specs/security.aspc
on turn_end:
  check
```

`packages/web/repo.aspc`:

```aspc
layer web-pages src/pages/**/*.tsx:
  !import **/api/src/** -> "call the api over HTTP with src/lib/client.ts"
    fails: "import { db } from \"../../../api/src/db\";"
    passes: "import { client } from \"../lib/client\";"
on write:
  if check_fail: deny
```

`packages/api/repo.aspc`:

```aspc
layer api src/**/*.ts:
  !import react, solid-js -> "the api has no UI code"
on write:
  if check_fail: deny
```

**What changes**

- **Nested specs are found automatically.** Each package's globs are relative
  to its own folder, and its hooks only run for its own files.
- **Shared rules are written once** and loaded where they're needed.
- **One check covers the repo:**

  ```
  packages/api/src/routes/r.ts:1 [api] !import react -> the api has no UI code
  packages/api/src/routes/r.ts:2 [secrets] !regex (api|secret)_?key\s*=\s*\S -> read it from the environment (id: hardcoded-key)
  packages/web/src/pages/P.tsx:1 [web-pages] !import ../../../api/src/db -> call the api over HTTP with src/lib/client.ts
  ```

- With several AGENTS.md files, the agent only sees a package's rules if its
  tool loads that file. aspc checks every file wherever the agent is working.
- A layer that covers every file, like `secrets`, also owns every file for
  `uses` rules. Use `!import` patterns, as here, to keep packages apart.

## 6. Adopting aspc in an existing repo

A repo that already breaks some rules. Plain AGENTS.md has no real
equivalent; the closest is "don't make it worse", which nothing checks.

**As aspc**

```aspc
layer features src/features/**/*.tsx:
  !ast <button -> ui/Button as raw-button
    fails: "const A = () => <button/>;"
  limit functions:
    lines: 40 -> "split it into smaller functions" as long-function
on write:
  if check_fail: deny
on turn_end:
  check
```

```sh
aspc baseline          # accept the breaks you have today
aspc check             # passes
aspc baseline --prune  # later: drop entries you've fixed
```

**What changes**

- **Only new breaks fail.** After `aspc baseline`, the old `<button>` in
  `Old.tsx` passes, and a new one fails.
- **Exceptions are deliberate.** One comment allows a single break, with a
  reason:

  ```tsx
  // aspc-allow raw-button: the payment embed needs a native button
  export const Pay = () => <button>Pay</button>;
  ```

  `aspc check --exceptions` lists it, and `aspc diff` in CI reports it as a
  new exception until a reviewer allows it:

  ```
  src/features/Pay.tsx:2 [features] new exception: !ast <button allowed with `aspc-allow raw-button`: the payment embed needs a native button (pass --allow-exceptions once reviewed)
  ```

- **Agents can't hide breaks.** They must ask you before adding an
  `aspc-allow` comment or recording a new baseline.

## 7. Patterns for chaining

Hooks run top to bottom, and each branch can do several things. These are
the patterns used above.

| Pattern | Example | Use it to |
|---|---|---|
| Check, then act | `if check_fail: deny` then `elif ...: run test` | Run slower steps only on clean code. |
| Several actions | `[deny, skill.grill-me(...)]` | Block and say what to do instead, in one step. |
| Route with a rule | `rule area(p)` then `if area(path) = native:` | Write path logic once, use it in every hook. |
| Fallback | `agent.x(...) or "do it yourself"` | Work whether or not a sub-agent is installed. |
| New files only | `not exists(path)` in `pre_tool` | Gate creation without slowing edits. |
| Load on demand | `on read:` with `inject layer.x` | Keep rarely needed rules out of every session. |
| Shared specs | `load x from specs/y.aspc`, nested `repo.aspc` | Write a rule once for many packages. |
| Self-tests | `fails:` / `passes:` under a rule | Catch a rule that stops matching. |
| Final gate | `on turn_end: check`, `aspc diff` in CI | Catch drift that hooks didn't see. |

See [LANGUAGE.md](LANGUAGE.md) for every keyword.
