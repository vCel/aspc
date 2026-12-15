<p align="center"><a href="../EXAMPLES.md">English</a> · <a href="../zh-CN/EXAMPLES.md">简体中文</a> · <a href="../zh-TW/EXAMPLES.md">繁體中文</a> · <a href="../ja/EXAMPLES.md">日本語</a> · <a href="../es/EXAMPLES.md">Español</a> · <a href="../pt-BR/EXAMPLES.md">Português (Brasil)</a></p>

*本文为译文，内容以[英文版本](../EXAMPLES.md)为准，英文版本可能更新。*

<a id="aspc-examples-agentsmd-vs-aspc"></a>
# aspc 示例：AGENTS.md 与 aspc 对比

下面的每个示例都先给出你可能会写在普通 `AGENTS.md` 中的一组规则，再用 aspc 写出同样的规则，并说明有什么变化。这里的每份 aspc 规范都能在 aspc 0.13.0 中加载，展示的输出就是我们运行时 aspc 打印的内容。

简而言之：

- **AGENTS.md 只是建议。** 智能体读一次，记得的话就会遵守。它偏离时，没有任何东西会提醒它。
- **aspc 会被检查。** 规则在每次编辑后、每轮结束时、提交时以及 CI 中运行。只有当智能体违反某条规则时，它才会听到这条规则。
- **智能体读得更少。** aspc 通过钩子和设置强制执行的规则永远不会进入智能体的上下文。下文的“智能体读取”统计的是每个版本在会话开始时呈现给智能体的字符数（约四个字符对应一个 token）。

目录：

1. [分层应用](#1-a-layered-app)
2. [管控命令](#2-guarding-commands)
3. [按需提供上下文与移交](#3-context-on-demand-and-hand-offs)
4. [先规划再写新代码](#4-plan-before-new-code)
5. [共享规则的 monorepo](#5-a-monorepo-with-shared-rules)
6. [在现有仓库中采用 aspc](#6-adopting-aspc-in-an-existing-repo)
7. [综合运用：桌面应用](#7-putting-it-together-a-desktop-app)
8. [把规范拆分到多个文件](#8-splitting-a-spec-across-files)
9. [串联模式](#9-patterns-for-chaining)

<a id="1-a-layered-app"></a>
## 1. 分层应用

一个设计系统、构建在它之上的功能，以及位于最上层的应用外壳。

**写成 AGENTS.md**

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

**写成 aspc**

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

**有什么变化**

- **智能体会立即得知。** 当它在某个功能中写下 `<button onClick={() => fetch("/pay")}>` 后，编辑钩子会发送：

  ```
  aspc rules broken in `src/features/Pay.tsx`:
  src/features/Pay.tsx:1 [features] !ast <button -> use ui/* (id: raw-elements)
  src/features/Pay.tsx:1 [features] !ast fetch( -> call the api client in src/app/api.ts
  ```

- **其他地方的偏离也会被发现。** 如果某个 ui 文件导入了一个功能，即使是通过写入钩子看不到的 Bash 编辑完成的，轮次结束时的检查也会以 `src/ui/X.tsx:1 [ui] uses ../features/Pay (in layer features, not in: none)` 拦下智能体。
- **测试只在需要时运行**：`run test` 在 features 中的编辑之后触发，并且只在文件没有违规时触发。
- **规则会自我测试**：如果之后有人改坏了 `<button` 模式，`fails` 示例会让规范无法加载。
- **智能体读取：** AGENTS.md 版本约 640 个字符，aspc 区块约 690 个字符。这里两者相近，因为智能体本来就应该预先了解层规则。区别在于 aspc 会检查它们。

<a id="2-guarding-commands"></a>
## 2. 管控命令

**写成 AGENTS.md**

```md
- Never read .env files.
- Never run rm -rf.
- Ask me before any force push.
- Ask me before adding a dependency, and say which package and why.
```

**写成 aspc**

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

**有什么变化**

- **在运行前拦截。** `rm -rf build` 会被拒绝，`git push --force` 和 `pnpm add lodash` 会等待你确认，而普通的 `npm install` 或 `ls` 会静默通过。
- **`.env` 规则变成了一条权限**，写入 `.claude/settings.json`，因此 Claude Code 自己就会拒绝读取。
- **智能体读取：** AGENTS.md 约 150 个字符。在 aspc 中，这些规则都不会进入 AGENTS.md 区块；只有当智能体尝试这些命令之一时，它才会看到一条消息。

<a id="3-context-on-demand-and-hand-offs"></a>
## 3. 按需提供上下文与移交

一个 Tauri 应用，其 Rust 代码位于 FFI 边界之后。FFI 说明只在智能体处理 Rust 时才重要，所以不应该出现在每个会话中。

**写成 AGENTS.md**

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

**写成 aspc**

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

**有什么变化**

- **说明在需要时才到达。** 当智能体读取 Rust 文件时，`inject` 会添加 `docs/ffi.md` 的文本并重复 native 规则，这样它开始在那里工作时，这些内容都是新鲜的。读取功能文件则不会添加任何内容，FFI 说明也永远不会出现在 AGENTS.md 中。
- **一个 `rule` 负责所有路由。** `area(path)` 只写一次，两个钩子都会使用它。
- **移交按顺序进行。** 一次没有违规的 Rust 编辑会收到“Delegate to the `ffi-reviewer` sub-agent: Review this FFI change, src-tauri/src/lib.rs”。添加了 `.unwrap()` 的 Rust 编辑会先被阻止，因此审阅者只会看到已经遵守规则的代码。
- **内置回退。** 如果没有安装 `ffi-reviewer` 智能体，就改为发送 `or` 后面的文本。
- **智能体读取：** AGENTS.md 约 390 个字符，aspc 区块约 400 个字符，其中包含层规则，但不包含 FFI 说明或移交。

<a id="4-plan-before-new-code"></a>
## 4. 先规划再写新代码

新的功能文件要从商定好的计划开始。这里使用 grill-me 技能（一次围绕计划的访谈）作为关卡。

**写成 AGENTS.md**

```md
- Before creating a new file in src/features, interview me about the plan
  with the grill-me skill and write it to docs/plans/current.md.
- Once a plan exists, follow it and update it if it changes.
```

**写成 aspc**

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

**有什么变化**

- **关卡是真实有效的。** 在没有计划的情况下创建 `src/features/Cart.ts` 会被拒绝，并提示“Use the `grill-me` skill: Interview the user, then write the agreed plan to docs/plans/current.md”。
- **对现有文件的编辑会静默通过**，因为 `not exists(path)` 只匹配新文件。
- **计划存在之后**，新文件会通过，并附带一条遵循计划的提醒。
- 请把计划放在 `.aspc/` 之外：aspc 会阻止智能体编辑该文件夹。
- 公开发布的 grill-me 只能由你启动（`/grill-me`）。要让智能体也能启动它，请把它复制到 `.claude/skills/grill-me/` 中，并删除 `disable-model-invocation: true`。

<a id="5-a-monorepo-with-shared-rules"></a>
## 5. 共享规则的 monorepo

每个包都有自己的规则，而安全规则适用于所有地方。

**写成 AGENTS.md**（每个包一个文件，另加根目录的一个文件）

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

**写成 aspc**

`specs/security.aspc`，共享：

```aspc
layer secrets **/*.ts, **/*.tsx:
  !ast document.cookie, localStorage -> "use the session helper in packages/web/src/session.ts"
  !regex (api|secret)_?key\s*=\s*["'] -> "read it from the environment" as hardcoded-key
    fails ts: "const api_key = \"abc\";"
    passes ts: "const apiKey = process.env.API_KEY;"
```

根目录下的 `repo.aspc`：

```aspc
cmds:
  test: pnpm -r test
load secrets from specs/security.aspc
on turn_end:
  check
  run test
```

`packages/web/repo.aspc`：

```aspc
layer web-pages src/pages/**/*.tsx:
  uses none -> "call the api over HTTP with src/lib/client.ts"
on write:
  if check_fail: deny
```

`packages/api/repo.aspc`：

```aspc
layer api src/**/*.ts:
  !import react, solid-js -> "the api has no UI code"
on write:
  if check_fail: deny
```

**有什么变化**

- **嵌套规范会被自动发现。** 每个包的 glob 相对于它自己的文件夹，它的钩子只对它自己的文件运行。
- **共享规则只写一次**，并在需要的地方加载。
- **每轮结束时运行测试：** 在 `check` 之后，`run test` 运行 `pnpm -r test`，并把任何失败告诉智能体。和 `check` 一样，它最多只退回智能体一次，所以修复不会在这一轮再次测试；请同时在 CI 中运行测试。
- **一次检查覆盖整个仓库：**

  ```
  packages/api/src/routes/r.ts:1 [api] !import react -> the api has no UI code
  packages/api/src/routes/r.ts:2 [secrets] !regex (api|secret)_?key\s*=\s*["'] -> read it from the environment (id: hardcoded-key)
  packages/web/src/pages/P.tsx:2 [web-pages] uses ../../../api/src/db (in layer api, not in: none) -> call the api over HTTP with src/lib/client.ts
  ```

- 有多个 AGENTS.md 文件时，只有当智能体的工具加载了某个包的文件，智能体才能看到该包的规则。而无论智能体在哪里工作，aspc 都会检查每个文件。
- `uses none` 让页面远离其他所有层，包括 api。`secrets` 覆盖所有文件，但同时包含发起导入的文件的层不计入 `uses`，因此 `../lib/client` 仍然没有问题。

<a id="6-adopting-aspc-in-an-existing-repo"></a>
## 6. 在现有仓库中采用 aspc

一个已经违反某些规则的仓库。普通 AGENTS.md 没有真正对应的写法；最接近的是“不要让情况变得更糟”，而这一点没有任何东西去检查。

**写成 aspc**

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

**有什么变化**

- **只有新增的违规才会失败。** 运行 `aspc baseline` 后，`Old.tsx` 中原有的 `<button>` 会通过，而新增的会失败。
- **例外是有意为之的。** 一条注释可以放行单次违规，并附上原因：

  ```tsx
  // aspc-allow raw-button: the payment embed needs a native button
  export const Pay = () => <button>Pay</button>;
  ```

  `aspc check --exceptions` 会列出它，CI 中的 `aspc diff` 会把它报告为新增的例外，直到审阅者放行：

  ```
  src/features/Pay.tsx:2 [features] new exception: !ast <button allowed with `aspc-allow raw-button`: the payment embed needs a native button (pass --allow-exceptions once reviewed)
  ```

- **智能体无法隐藏违规。** 在添加 `aspc-allow` 注释或记录新的基线之前，它们必须先询问你。

<a id="7-putting-it-together-a-desktop-app"></a>
## 7. 综合运用：桌面应用

一个使用 SolidJS 前端和 Rust 后端的 Tauri 应用。这一份规范串联了 aspc 的大部分功能：使用 `uses` 的层链、导入允许列表、锁定的 API 边界、规则 id 和自测、按文件类型的限制、命令守卫、计划关卡、读取时提供上下文、先检查后执行的写入钩子、带回退的子智能体移交，以及每轮结束时的最终检查。

这些层构成一条链：`features` 可以使用 `ui` 和 `state`，`state` 可以使用 `ipc`，而只有 `ipc` 与后端通信。

**写成 AGENTS.md**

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

**写成 aspc**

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

**有什么变化**

- **这里的每条规则都会被检查。** 从一个干净的仓库开始，几次错误的编辑会让 `aspc check` 给出：

  ```
  src-tauri/src/lib.rs:1 [native] !regex \.unwrap\(\) -> return an error instead of panicking (id: unwrap)
  src/features/Cart.tsx:1 [features] !import @tauri-apps/api/core -> call the backend through src/state (id: direct-ipc)
  src/features/Cart.tsx:2 [features] uses ../ipc/cart (in layer ipc, not in: ui, state)
  src/features/Cart.tsx:3 [features] !ast <button -> use ui/Button or ui/Dialog (id: raw-element)
  src/features/Cart.tsx:3 [features] !regex #[0-9a-fA-F]{6}\b -> use a colour token from ui/tokens.css (id: hex-colour)
  src/ipc/cart.ts:1 [ipc] lock signature drift on `getCart`: was `export async function getCart()`, now `export async function getCart(id: string)`
  ```

  在 AGENTS.md 版本中，这些都只是智能体必须记住的句子。
- **API 边界被锁定。** 运行 `aspc lock` 后，修改 `src/ipc` 中导出的函数会导致失败，直到有人再次运行 `aspc lock`。智能体无法写入 `.aspc/`，因此无法批准自己的改动。
- **每个钩子按顺序各司其职：**
  - **`pre_tool`：** `rm -rf dist` 在运行前就被拒绝。在没有计划的情况下创建 `src/features/Checkout.tsx` 会被拒绝，并提示“Use the `grill-me` skill: Agree a plan with the user and save it to docs/plans/current.md”。对现有文件的编辑不会被拖慢。
  - **`read`：** 打开 Rust 文件会把 docs/ffi.md 添加到智能体的上下文中。前端工作永远不会加载它。
  - **`write`：** 有问题的文件会先被阻止，并附上它违反的规则。只有没有违规的 Rust 文件才会继续执行 `run cargo` 和 `ffi-reviewer` 移交。如果没有安装该子智能体，智能体会被告知重新阅读 docs/ffi.md 并自行检查边界。没有违规的前端文件会继续执行 `run test`。
  - **`turn_end`：** 如果任何地方还有规则被违反（包括通过 Bash 修改的文件），智能体第一次尝试结束时会被退回去修复。
- **`rule area(p)`** 只对路径分类一次，`read` 和 `write` 钩子都会使用它。
- **自测**守护着四条带 id 的规则：如果有人修改了某个模式，导致它什么也匹配不到，规范就会停止加载。
- **例外始终是有意为之的。** 由于规则带有 id，像 `// aspc-allow raw-element: native file picker` 这样的一条注释就可以放行单次违规，CI 中的 `aspc diff` 会报告它以供审阅。
- **智能体读取：** AGENTS.md 版本约 1,490 个字符，如果智能体被要求预先阅读 docs/ffi.md，还要再加上这份文件。aspc 区块约 1,340 个字符。命令守卫、计划关卡、FFI 说明、测试运行和审阅移交永远不会进入其中；只有在它们适用时，智能体才会得知。

<a id="8-splitting-a-spec-across-files"></a>
## 8. 把规范拆分到多个文件

平台团队负责设计系统的规则。每个应用都完整导入这些规则，在其上添加自己的层，并引入共享的安全规则和数据库规则。

**写成 AGENTS.md**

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

每个使用该设计系统的应用都要复制前四行，而当平台团队修改这些规则时，各处的副本就会逐渐出现差异。

**写成 aspc**

`specs/design-system.aspc`，由平台团队负责：

```aspc
layer tokens src/ds/tokens/**:
  uses none
layer primitives src/ds/primitives/**:
  uses tokens
layer patterns src/ds/patterns/**:
  uses primitives, tokens
  !ast style= -> "use tokens, not inline styles"
```

`specs/security.aspc`：

```aspc
layer secrets src/**/*.ts, src/**/*.tsx:
  !regex (api|secret)_?key\s*=\s*["'] -> "read it from the environment" as hardcoded-key
```

`specs/migrations.aspc`：

```aspc
layer migrations db/migrations/**:
  !regex DROP\s+TABLE -> "add a new migration that renames the table instead"
```

`repo.aspc`：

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

引用其他文件的三行各自起着不同的作用：

| 行 | 引入的内容 | 名称 |
|---|---|---|
| `use specs/design-system.aspc as ds` | 整份规范：每个层、别名、片段、规则和钩子。 | 层、别名和片段会加上 `ds.` 前缀：`ds.tokens`、`ds.primitives`、`ds.patterns`。规则和钩子保留原名。 |
| `load secrets from specs/security.aspc` | 只引入指定的部分。 | 不变：`secrets`。 |
| `on write` 中的 `load specs/migrations.aspc` | 整份规范，但只在该钩子针对匹配的文件运行时生效。 | 不变。 |

**有什么变化**

- **被导入的规范保留自己的层链。** 在 `design-system.aspc` 中，层写的是 `uses tokens`；导入后，aspc 会把它读作 `uses ds.tokens`，因此平台团队只需写普通的名称，永远不需要知道前缀。
- **本地层可以跨文件引用。** `features` 写的是 `uses ds.patterns`，而这是在另一个文件中定义的层。名称写错会让规范无法加载，与本地名称写错时一样。
- **一次检查覆盖全部内容：**

  ```
  src/ds/tokens/bad.ts:1 [ds.tokens] uses ../../features/Pay (in layer features, not in: none)
  src/features/Pay.tsx:1 [secrets] !regex (api|secret)_?key\s*=\s*["'] -> read it from the environment (id: hardcoded-key)
  src/features/Pay.tsx:1 [features] uses ../ds/primitives/Box (in layer ds.primitives, not in: ds.patterns)
  ```

  `[ds.tokens]` 标签显示了违反的规则来自哪个文件。
- **迁移规则只在需要时加载。** 在智能体写入 `db/migrations/` 之前，它们不会进入智能体的上下文。写入时，写入钩子会把迁移层添加到上下文中，并检查该文件：

  ```
  db/migrations/002.sql:1 [migrations] !regex DROP\s+TABLE -> add a new migration that renames the table instead
  ```

  `aspc check`（因而还有 `turn_end` 和 CI）不会运行在钩子中加载的规则。如果希望 CI 也强制执行它们，请使用顶层的 `load migrations from specs/migrations.aspc`。
- **同一份规范适用于每个包。** 被导入规范中的 glob 是从导入它的那份规范所在的文件夹开始解析的。因此，`packages/web/repo.aspc` 可以写 `use ../../specs/design-system.aspc as ds`，此时 `ds.tokens` 覆盖的是 `packages/web/src/ds/tokens/**`。
- **智能体读取：** AGENTS.md 版本约 540 个字符，aspc 区块约 650 个字符，其中以 `ds.` 名称列出了导入的层。迁移规则不在其中；只有当智能体写入迁移文件时，它才会看到这条规则。

<a id="9-patterns-for-chaining"></a>
## 9. 串联模式

钩子从上到下运行，每个分支都可以做多件事。以下是上文用到的模式。

| 模式 | 示例 | 用途 |
|---|---|---|
| 先检查，后执行 | `if check_fail: deny`，然后 `elif ...: run test` | 只对没有违规的代码运行较慢的步骤。 |
| 多个动作 | `[deny, skill.grill-me(...)]` | 在一步之内阻止操作并说明应该改做什么。 |
| 用 rule 路由 | `rule area(p)`，然后 `if area(path) = native:` | 路径逻辑只写一次，在每个钩子中使用。 |
| 回退 | `agent.x(...) or "do it yourself"` | 无论是否安装了子智能体都能工作。 |
| 仅限新文件 | `pre_tool` 中的 `not exists(path)` | 对新建文件设卡，而不拖慢编辑。 |
| 按需加载 | 带 `inject layer.x` 的 `on read:` | 让很少用到的规则不出现在每个会话中。 |
| 共享规范 | `load x from specs/y.aspc`、嵌套的 `repo.aspc` | 一条规则只写一次，供多个包使用。 |
| 导入整份规范 | `use specs/y.aspc as y`，然后 `uses y.layer` | 以对方自己的前缀复用另一个团队的层。 |
| 自测 | 规则下的 `fails:` / `passes:` | 发现不再匹配的规则。 |
| 层链 | 每个层上的 `uses` | 让依赖只朝一个方向流动。 |
| 锁定边界 | `lock "export function *"` | 让 API 修改需要人的批准。 |
| 最终关卡 | `on turn_end: check`、CI 中的 `aspc diff` | 发现钩子没有看到的偏离。 |

所有关键字请参见 [LANGUAGE.md](LANGUAGE.md)。
