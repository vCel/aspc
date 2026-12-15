<p align="center"><a href="EXAMPLES.md">English</a> · <a href="zh-CN/EXAMPLES.md">简体中文</a> · <a href="zh-TW/EXAMPLES.md">繁體中文</a> · <a href="ja/EXAMPLES.md">日本語</a> · <a href="es/EXAMPLES.md">Español</a> · <a href="pt-BR/EXAMPLES.md">Português (Brasil)</a></p>

# aspc examples: AGENTS.md vs aspc

Each example below takes a set of rules you might write in a plain
`AGENTS.md`, then writes the same rules in aspc, and shows what changes.
Every aspc spec here loads in aspc 0.13.0, and the outputs shown are what aspc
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
7. [Putting it together: a desktop app](#7-putting-it-together-a-desktop-app)
8. [Splitting a spec across files](#8-splitting-a-spec-across-files)
9. [Patterns for chaining](#9-patterns-for-chaining)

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
    elif /git push.*(--force|\s[\x22\x27\x5c]*-[a-zA-Z]*f)/ in cmd: ask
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
  !regex (api|secret)_?key\s*=\s*["'] -> "read it from the environment" as hardcoded-key
    fails ts: "const api_key = \"abc\";"
    passes ts: "const apiKey = process.env.API_KEY;"
```

`repo.aspc` at the root:

```aspc
cmds:
  test: pnpm -r test
load secrets from specs/security.aspc
on turn_end:
  check
  run test
```

`packages/web/repo.aspc`:

```aspc
layer web-pages src/pages/**/*.tsx:
  uses none -> "call the api over HTTP with src/lib/client.ts"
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
- **The tests run at the end of each turn:** after `check`, `run test` runs
  `pnpm -r test` and tells the agent about any failure. Like `check`, it
  sends the agent back once at most, so the fix isn't tested again in that
  turn; run the tests in CI too.
- **One check covers the repo:**

  ```
  packages/api/src/routes/r.ts:1 [api] !import react -> the api has no UI code
  packages/api/src/routes/r.ts:2 [secrets] !regex (api|secret)_?key\s*=\s*["'] -> read it from the environment (id: hardcoded-key)
  packages/web/src/pages/P.tsx:2 [web-pages] uses ../../../api/src/db (in layer api, not in: none) -> call the api over HTTP with src/lib/client.ts
  ```

- With several AGENTS.md files, the agent only sees a package's rules if its
  tool loads that file. aspc checks every file wherever the agent is working.
- `uses none` keeps pages away from every other layer, the api included.
  `secrets` covers every file, but a layer that also holds the importing file
  doesn't count for `uses`, so `../lib/client` is still fine.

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

## 7. Putting it together: a desktop app

A Tauri app with a SolidJS frontend and a Rust backend. This one spec chains
most of aspc: a layer chain with `uses`, an import allowlist, a locked API
boundary, rule ids and self-tests, limits by file type, command guards, a
plan gate, context on read, a check-then-act write hook, a sub-agent hand-off
with a fallback, and a final check at the end of each turn.

The layers form a chain: `features` may use `ui` and `state`, `state` may use
`ipc`, and only `ipc` talks to the backend.

**As AGENTS.md**

```md
## Rules
- Commit messages say why, not just what.
- src/ui components must not import other layers, and may only import solid-js and their own files. Ask before adding a dependency.
- src/ipc must not import other layers. Never change an exported function's signature in src/ipc without asking the user.
- src/state may import only from src/ipc.
- src/features may import only from src/ui and src/state. Never import @tauri-apps/api in features; call the backend through src/state.
- In features, never use a raw <button> or <dialog>; use ui/Button or ui/Dialog. Never hard-code hex colours; use a token from ui/tokens.css.
- Name components for what they show. Keep components under about 1200 characters and other functions under 40 lines (render* helpers are exempt), and feature files under 300 lines.
- tests/features.test.ts must exist.
- In src-tauri, never call .unwrap(); return an error instead. Keep functions under 50 lines.
- Never run rm -rf or git push --force; ask the user to run them. Ask before pnpm add, cargo add or git push. Never read .env files.
- Before creating a new feature file, agree a plan with the user using the grill-me skill and save it to docs/plans/current.md.
- When working in src-tauri, read docs/ffi.md first. After editing Rust, run cargo test --manifest-path src-tauri/Cargo.toml and ask the ffi-reviewer sub-agent to review the change.
- After editing frontend code, run pnpm test.
- Before finishing, make sure none of these rules are broken.
```

**As aspc**

```aspc
config:
  allow: Read, Grep, Glob
  ask: "Bash(pnpm add:*)", "Bash(cargo add:*)", "Bash(git push:*)"
  deny: "Read(**/.env*)"
  agents: ffi-reviewer
  skills: grill-me
  missing_skill: warn
cmds:
  test: pnpm test
  cargo: "cargo test --manifest-path src-tauri/Cargo.toml"
use docs/ffi.md as ffi_notes
guide: "Commit messages say why, not just what."

layer ui src/ui/**/*.tsx:
  uses none
  import solid-js, ./, ../ -> "ui components only depend on solid-js"
layer state src/state/**/*.ts:
  uses ipc
layer ipc src/ipc/**/*.ts:
  uses none
  lock "export function *", "export async function *"
layer features src/features/**/*.tsx:
  uses ui, state
  guide: "Name components for what they show."
  !import @tauri-apps/api, @tauri-apps/api/** -> "call the backend through src/state" as direct-ipc
    fails: "import { invoke } from \"@tauri-apps/api/core\";"
    passes: "import { useCart } from \"../state/cart\";"
  !ast <button, <dialog -> "use ui/Button or ui/Dialog" as raw-element
    fails: "const A = () => <button>Go</button>;"
    passes: "const A = () => <Button>Go</Button>;"
  !regex "#[0-9a-fA-F]{6}\b" -> "use a colour token from ui/tokens.css" as hex-colour
    fails: "const c = \"#ff0000\";"
  limit functions unless name in render*:
    if type in tsx:
      chars: 1200 -> "move parts into child components"
    else:
      lines: 40
  limit files:
    lines: 300 -> "split the file by feature"
  test tests/features.test.ts
layer native src-tauri/src/**/*.rs:
  !regex \.unwrap\(\) -> "return an error instead of panicking" as unwrap
    fails: "fn f() { x.unwrap(); }"
    passes: "fn f() -> Result<(), E> { x?; Ok(()) }"
  limit functions:
    lines: 50 -> "split it into smaller functions"

rule area(p) max 2:
  if p in native: return native
  elif p in features or p in ui or p in state or p in ipc: return frontend
  else: return other

on pre_tool:
  if tool = Bash and /rm -rf|push --force/ in cmd:
    [deny, "Destructive command: ask the user to run it."]
  elif tool = Write and path in features and not exists(path) and not exists(docs/plans/current.md):
    [deny, skill.grill-me("Agree a plan with the user and save it to docs/plans/current.md", path)]
on read:
  if area(path) = native:
    inject ffi_notes
on write:
  if check_fail:
    deny
  elif area(path) = native:
    [run cargo, agent.ffi-reviewer("Review this change at the FFI boundary", path) or "Re-read docs/ffi.md and check the boundary yourself."]
  elif area(path) = frontend:
    run test
on turn_end:
  check
```

**What changes**

- **Every rule here is checked.** Starting from a clean repo, a few bad
  edits give this from `aspc check`:

  ```
  src-tauri/src/lib.rs:1 [native] !regex \.unwrap\(\) -> return an error instead of panicking (id: unwrap)
  src/features/Cart.tsx:1 [features] !import @tauri-apps/api/core -> call the backend through src/state (id: direct-ipc)
  src/features/Cart.tsx:2 [features] uses ../ipc/cart (in layer ipc, not in: ui, state)
  src/features/Cart.tsx:3 [features] !ast <button -> use ui/Button or ui/Dialog (id: raw-element)
  src/features/Cart.tsx:3 [features] !regex #[0-9a-fA-F]{6}\b -> use a colour token from ui/tokens.css (id: hex-colour)
  src/ipc/cart.ts:1 [ipc] lock signature drift on `getCart`: was `export async function getCart()`, now `export async function getCart(id: string)`
  ```

  In the AGENTS.md version, each of these is a sentence the agent has to
  remember.
- **The API boundary is locked.** After `aspc lock`, changing an exported
  function in `src/ipc` fails until a person runs `aspc lock` again. Agents
  can't write `.aspc/`, so they can't approve their own change.
- **Each hook does one job, in order:**
  - **`pre_tool`:** `rm -rf dist` is denied before it runs. Creating
    `src/features/Checkout.tsx` with no plan is denied with "Use the `grill-me`
    skill: Agree a plan with the user and save it to docs/plans/current.md".
    Edits to existing files aren't slowed down.
  - **`read`:** opening a Rust file adds docs/ffi.md to the agent's context.
    Frontend work never loads it.
  - **`write`:** a broken file is blocked first, with the rules it breaks.
    Only a clean Rust file goes on to `run cargo` and the `ffi-reviewer`
    hand-off. If that sub-agent isn't installed, the agent is told to re-read
    docs/ffi.md and check the boundary itself. A clean frontend file goes on
    to `run test`.
  - **`turn_end`:** the first time the agent tries to finish while any rule is
    broken anywhere, including files changed through Bash, it's sent back to
    fix it.
- **`rule area(p)`** sorts paths once, and the `read` and `write` hooks both
  use it.
- **Self-tests** guard the four rules with ids: if someone edits a pattern so
  it matches nothing, the spec stops loading.
- **Exceptions stay deliberate.** Because the rules have ids, one comment like
  `// aspc-allow raw-element: native file picker` allows a single break, and
  `aspc diff` in CI reports it for review.
- **Agent reads:** about 1,490 characters for the AGENTS.md version, plus
  docs/ffi.md if the agent is told to read it up front. The aspc block is
  about 1,340 characters. The command guards, plan gate, FFI notes, test runs
  and review hand-off never reach it; the agent hears about them only when
  they apply.

## 8. Splitting a spec across files

A platform team owns the design system's rules. Each app imports them whole,
adds its own layers on top, and pulls in shared security and database rules.

**As AGENTS.md**

```md
- src/ds is the design system. src/ds/tokens must not import from anywhere
  else in the repo. src/ds/primitives may import tokens only.
  src/ds/patterns may import primitives and tokens.
- In src/ds/patterns, never use inline style=; use tokens.
- src/features may import from src/ds/patterns only, not primitives or tokens.
- src/app may import from features and src/ds/patterns.
- Never hard-code API keys; read them from the environment.
- In db/migrations, never DROP TABLE; add a new migration that renames the
  table instead.
```

Every app that uses the design system copies the first four lines, and the
copies drift apart when the platform team changes them.

**As aspc**

`specs/design-system.aspc`, owned by the platform team:

```aspc
layer tokens src/ds/tokens/**:
  uses none
layer primitives src/ds/primitives/**:
  uses tokens
layer patterns src/ds/patterns/**:
  uses primitives, tokens
  !ast style= -> "use tokens, not inline styles"
```

`specs/security.aspc`:

```aspc
layer secrets src/**/*.ts, src/**/*.tsx:
  !regex (api|secret)_?key\s*=\s*["'] -> "read it from the environment" as hardcoded-key
```

`specs/migrations.aspc`:

```aspc
layer migrations db/migrations/**:
  !regex DROP\s+TABLE -> "add a new migration that renames the table instead"
```

`repo.aspc`:

```aspc
use specs/design-system.aspc as ds
load secrets from specs/security.aspc
layer features src/features/**:
  uses ds.patterns
layer app src/app/**:
  uses features, ds.patterns
on write:
  if path in db/migrations/**:
    load specs/migrations.aspc
  if check_fail:
    deny
on turn_end:
  check
```

The three lines that reach other files each do something different:

| Line | What it brings in | Names |
|---|---|---|
| `use specs/design-system.aspc as ds` | The whole spec: every layer, alias, snippet, rule and hook. | Layers, aliases and snippets get the `ds.` prefix: `ds.tokens`, `ds.primitives`, `ds.patterns`. Rules and hooks keep their names. |
| `load secrets from specs/security.aspc` | Only the pieces named. | Unchanged: `secrets`. |
| `load specs/migrations.aspc` inside `on write` | The whole spec, but only while that hook runs for a matching file. | Unchanged. |

**What changes**

- **The imported spec keeps its own layer chain.** Inside
  `design-system.aspc` the layers say `uses tokens`; after the import aspc
  reads that as `uses ds.tokens`, so the platform team writes plain names and
  never needs to know the prefix.
- **Local layers point across files.** `features` says `uses ds.patterns`,
  which is a layer defined in another file. A wrong name stops the spec
  loading, the same as a local one.
- **One check covers all of it:**

  ```
  src/ds/tokens/bad.ts:1 [ds.tokens] uses ../../features/Pay (in layer features, not in: none)
  src/features/Pay.tsx:1 [secrets] !regex (api|secret)_?key\s*=\s*["'] -> read it from the environment (id: hardcoded-key)
  src/features/Pay.tsx:1 [features] uses ../ds/primitives/Box (in layer ds.primitives, not in: ds.patterns)
  ```

  The `[ds.tokens]` tag shows which file a broken rule came from.
- **Migration rules load only when needed.** They stay out of the agent's
  context until it writes in `db/migrations/`. Then the write hook adds the
  migration layer to the context and checks the file:

  ```
  db/migrations/002.sql:1 [migrations] !regex DROP\s+TABLE -> add a new migration that renames the table instead
  ```

  `aspc check`, and so `turn_end` and CI, don't run rules loaded in a hook.
  Use a top-level `load migrations from specs/migrations.aspc` if CI should
  enforce them too.
- **The same spec fits each package.** Globs in an imported spec are read from
  the folder of the spec that imports it. So `packages/web/repo.aspc` can say
  `use ../../specs/design-system.aspc as ds`, and `ds.tokens` then covers
  `packages/web/src/ds/tokens/**`.
- **Agent reads:** about 540 characters for the AGENTS.md version, about 650
  for the aspc block, which lists the imported layers under their `ds.` names.
  The migration rule isn't in it; the agent sees that only when it writes a
  migration.

## 9. Patterns for chaining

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
| Import a whole spec | `use specs/y.aspc as y`, then `uses y.layer` | Reuse another team's layers under their own prefix. |
| Self-tests | `fails:` / `passes:` under a rule | Catch a rule that stops matching. |
| Layer chain | `uses` on each layer | Let dependencies flow one way only. |
| Lock a boundary | `lock "export function *"` | Make API changes need a person's approval. |
| Final gate | `on turn_end: check`, `aspc diff` in CI | Catch drift that hooks didn't see. |

See [LANGUAGE.md](LANGUAGE.md) for every keyword.
