<p align="center"><a href="../EXAMPLES.md">English</a> · <a href="../zh-CN/EXAMPLES.md">简体中文</a> · <a href="../zh-TW/EXAMPLES.md">繁體中文</a> · <a href="../ja/EXAMPLES.md">日本語</a> · <a href="../es/EXAMPLES.md">Español</a> · <a href="../pt-BR/EXAMPLES.md">Português (Brasil)</a></p>

*本文件為翻譯版本，內容以[英文版](../EXAMPLES.md)為準，英文版也可能較新。*

<a id="aspc-examples-agentsmd-vs-aspc"></a>
# aspc 範例：AGENTS.md 與 aspc 的比較

下面每個範例都會先列出一組你可能會寫在單純 `AGENTS.md` 中的規則，接著用 aspc 寫出同樣的規則，並說明有哪些不同。這裡的每份 aspc 規格都能在 aspc 0.13.0 中載入，所示的輸出也都是我們實際執行時 aspc 印出的內容。

重點整理：

- **AGENTS.md 只是建議。** 代理讀一次，有記得的話就會遵守。它偏離了也沒有任何東西會提醒它。
- **aspc 會實際檢查。** 規則會在每次編輯後、每個回合結束時、commit 時以及 CI 中執行。代理只有在違反規則時才會聽到那條規則。
- **代理讀得更少。** aspc 透過 hook 與設定強制執行的規則，永遠不會進入代理的上下文。下文的「代理讀取量」計算的是每個版本在工作階段開始時擺在代理面前的字元數（大約每四個字元為一個 token）。

目錄：

1. [分層的應用程式](#1-a-layered-app)
2. [防護指令](#2-guarding-commands)
3. [按需提供上下文與交接](#3-context-on-demand-and-hand-offs)
4. [先規劃再寫新程式碼](#4-plan-before-new-code)
5. [共用規則的 monorepo](#5-a-monorepo-with-shared-rules)
6. [在既有儲存庫中導入 aspc](#6-adopting-aspc-in-an-existing-repo)
7. [綜合運用：桌面應用程式](#7-putting-it-together-a-desktop-app)
8. [把規格拆成多個檔案](#8-splitting-a-spec-across-files)
9. [串接的模式](#9-patterns-for-chaining)

<a id="1-a-layered-app"></a>
## 1. 分層的應用程式

一套設計系統、建構在其上的功能，以及最上層的應用程式外殼。

**以 AGENTS.md 撰寫**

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

**以 aspc 撰寫**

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

**有哪些不同**

- **代理會立即得知。** 當它在某個功能中寫下 `<button onClick={() => fetch("/pay")}>` 之後，編輯 hook 會送出：

  ```
  aspc rules broken in `src/features/Pay.tsx`:
  src/features/Pay.tsx:1 [features] !ast <button -> use ui/* (id: raw-elements)
  src/features/Pay.tsx:1 [features] !ast fetch( -> call the api client in src/app/api.ts
  ```

- **其他地方的偏離也會被抓到。** 如果某個 ui 檔案 import 了某個功能，即使是透過 write hook 看不到的 Bash 編輯，回合結束時的檢查也會以 `src/ui/X.tsx:1 [ui] uses ../features/Pay (in layer features, not in: none)` 擋下代理。
- **測試只在有意義時執行**：`run test` 只會在 features 中的編輯之後觸發，而且只在檔案乾淨時才會執行。
- **規則會自我測試**：如果之後有人弄壞了 `<button` 這個模式，`fails` 範例會讓規格無法載入。
- **代理讀取量：** AGENTS.md 版本約 640 個字元，aspc 區塊約 690 個字元。這裡兩者相近，因為代理本來就應該事先知道層規則。差別在於 aspc 會檢查它們。

<a id="2-guarding-commands"></a>
## 2. 防護指令

**以 AGENTS.md 撰寫**

```md
- Never read .env files.
- Never run rm -rf.
- Ask me before any force push.
- Ask me before adding a dependency, and say which package and why.
```

**以 aspc 撰寫**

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

**有哪些不同**

- **在執行前就擋下。** `rm -rf build` 會被拒絕，`git push --force` 與 `pnpm add lodash` 會等待你同意，而單純的 `npm install` 或 `ls` 則會安靜地通過。
- **`.env` 規則變成一項權限**，寫在 `.claude/settings.json` 中，所以 Claude Code 自己就會拒絕這次讀取。
- **代理讀取量：** AGENTS.md 約 150 個字元。在 aspc 中，這些規則都不會進入 AGENTS.md 區塊；只有當代理嘗試執行其中某個指令時，才會看到一則訊息。

<a id="3-context-on-demand-and-hand-offs"></a>
## 3. 按需提供上下文與交接

一個 Tauri 應用程式，Rust 程式碼位於 FFI 邊界之後。FFI 說明只有在代理處理 Rust 時才重要，所以不應該出現在每個工作階段中。

**以 AGENTS.md 撰寫**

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

**以 aspc 撰寫**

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

**有哪些不同**

- **說明在需要時才送達。** 當代理讀取 Rust 檔案時，`inject` 會加入 `docs/ffi.md` 的內容，並重複一次 native 規則，讓代理開始在那裡工作時記憶猶新。讀取 feature 檔案則什麼都不會加入，而 FFI 說明也永遠不會出現在 AGENTS.md 中。
- **一條 `rule` 負責所有分派。** `area(path)` 只寫一次，兩個 hook 都會使用它。
- **交接依序發生。** 一次乾淨的 Rust 編輯會收到「Delegate to the `ffi-reviewer` sub-agent: Review this FFI change, src-tauri/src/lib.rs」（交給 `ffi-reviewer` 子代理）。加入 `.unwrap()` 的 Rust 編輯會先被擋下，所以審查者只會看到已經符合規則的程式碼。
- **內建備援。** 如果沒有安裝 `ffi-reviewer` 代理，就會改送出 `or` 後面的文字。
- **代理讀取量：** AGENTS.md 約 390 個字元，aspc 區塊約 400 個字元；aspc 區塊包含層規則，但不包含 FFI 說明或交接。

<a id="4-plan-before-new-code"></a>
## 4. 先規劃再寫新程式碼

新的 feature 檔案要從一份共同認可的計畫開始。這裡以 grill-me 技能（針對計畫進行訪談）作為關卡。

**以 AGENTS.md 撰寫**

```md
- Before creating a new file in src/features, interview me about the plan
  with the grill-me skill and write it to docs/plans/current.md.
- Once a plan exists, follow it and update it if it changes.
```

**以 aspc 撰寫**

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

**有哪些不同**

- **關卡是真的。** 在沒有計畫的情況下建立 `src/features/Cart.ts` 會被拒絕，並附上「Use the `grill-me` skill: Interview the user, then write the agreed plan to docs/plans/current.md」（使用 `grill-me` 技能：先訪談使用者，再把共同認可的計畫寫進 docs/plans/current.md）。
- **對既有檔案的編輯會安靜地通過**，因為 `not exists(path)` 只會比對到新檔案。
- **計畫存在之後**，新檔案會通過，並附上一則提醒要遵循計畫。
- 請把計畫放在 `.aspc/` 之外：aspc 會阻止代理編輯那個資料夾。
- 公開發佈的 grill-me 只能由你啟動（`/grill-me`）。若要讓代理也能啟動它，請把它複製到 `.claude/skills/grill-me/`，並移除 `disable-model-invocation: true`。

<a id="5-a-monorepo-with-shared-rules"></a>
## 5. 共用規則的 monorepo

每個套件都有自己的規則，而安全性規則則適用於所有地方。

**以 AGENTS.md 撰寫**（每個套件一個檔案，再加上根目錄一個）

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

**以 aspc 撰寫**

`specs/security.aspc`，共用：

```aspc
layer secrets **/*.ts, **/*.tsx:
  !ast document.cookie, localStorage -> "use the session helper in packages/web/src/session.ts"
  !regex (api|secret)_?key\s*=\s*["'] -> "read it from the environment" as hardcoded-key
    fails ts: "const api_key = \"abc\";"
    passes ts: "const apiKey = process.env.API_KEY;"
```

根目錄的 `repo.aspc`：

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

**有哪些不同**

- **巢狀規格會被自動找到。** 每個套件的 glob 都相對於它自己的資料夾，它的 hook 也只會針對它自己的檔案執行。
- **共用規則只寫一次**，並在需要的地方載入。
- **每個回合結束時執行測試：** 在 `check` 之後，`run test` 會執行 `pnpm -r test`，並把任何失敗告訴代理。和 `check` 一樣，它最多只退回代理一次，所以修正不會在這個回合再次測試；請同時在 CI 中執行測試。
- **一次檢查涵蓋整個儲存庫：**

  ```
  packages/api/src/routes/r.ts:1 [api] !import react -> the api has no UI code
  packages/api/src/routes/r.ts:2 [secrets] !regex (api|secret)_?key\s*=\s*["'] -> read it from the environment (id: hardcoded-key)
  packages/web/src/pages/P.tsx:2 [web-pages] uses ../../../api/src/db (in layer api, not in: none) -> call the api over HTTP with src/lib/client.ts
  ```

- 有多個 AGENTS.md 檔案時，只有當代理的工具載入了某個套件的檔案，代理才會看到該套件的規則。不論代理在哪裡工作，aspc 都會檢查每個檔案。
- `uses none` 讓頁面遠離所有其他層，包括 api。`secrets` 涵蓋每個檔案，但同時也包含進行 import 的檔案的層不會被 `uses` 計入，所以 `../lib/client` 仍然沒問題。

<a id="6-adopting-aspc-in-an-existing-repo"></a>
## 6. 在既有儲存庫中導入 aspc

一個已經違反部分規則的儲存庫。單純的 AGENTS.md 沒有真正對應的做法；最接近的是「不要讓情況變得更糟」，而這一點沒有任何東西會檢查。

**以 aspc 撰寫**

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

**有哪些不同**

- **只有新的違規會失敗。** 執行 `aspc baseline` 之後，`Old.tsx` 中舊的 `<button>` 會通過，而新的則會失敗。
- **例外是刻意的。** 一則註解可以允許單次違規，並附上理由：

  ```tsx
  // aspc-allow raw-button: the payment embed needs a native button
  export const Pay = () => <button>Pay</button>;
  ```

  `aspc check --exceptions` 會列出它，而 CI 中的 `aspc diff` 會把它當作新的例外回報，直到審查者允許為止：

  ```
  src/features/Pay.tsx:2 [features] new exception: !ast <button allowed with `aspc-allow raw-button`: the payment embed needs a native button (pass --allow-exceptions once reviewed)
  ```

- **代理無法隱藏違規。** 它們在加入 `aspc-allow` 註解或記錄新的基準線之前，都必須先詢問你。

<a id="7-putting-it-together-a-desktop-app"></a>
## 7. 綜合運用：桌面應用程式

一個前端使用 SolidJS、後端使用 Rust 的 Tauri 應用程式。這一份規格串接了 aspc 的大部分功能：以 `uses` 組成的層鏈、一份 import 允許清單、一個鎖定的 API 邊界、規則 id 與自我測試、依檔案類型的限制、指令防護、規劃關卡、讀取時提供上下文、先檢查再行動的 write hook、帶有備援的子代理交接，以及每個回合結束時的最終檢查。

這些層形成一條鏈：`features` 可以使用 `ui` 與 `state`，`state` 可以使用 `ipc`，而只有 `ipc` 會與後端溝通。

**以 AGENTS.md 撰寫**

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

**以 aspc 撰寫**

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

**有哪些不同**

- **這裡的每條規則都會被檢查。** 從一個乾淨的儲存庫開始，幾次不當的編輯會讓 `aspc check` 輸出：

  ```
  src-tauri/src/lib.rs:1 [native] !regex \.unwrap\(\) -> return an error instead of panicking (id: unwrap)
  src/features/Cart.tsx:1 [features] !import @tauri-apps/api/core -> call the backend through src/state (id: direct-ipc)
  src/features/Cart.tsx:2 [features] uses ../ipc/cart (in layer ipc, not in: ui, state)
  src/features/Cart.tsx:3 [features] !ast <button -> use ui/Button or ui/Dialog (id: raw-element)
  src/features/Cart.tsx:3 [features] !regex #[0-9a-fA-F]{6}\b -> use a colour token from ui/tokens.css (id: hex-colour)
  src/ipc/cart.ts:1 [ipc] lock signature drift on `getCart`: was `export async function getCart()`, now `export async function getCart(id: string)`
  ```

  在 AGENTS.md 版本中，這些每一條都是代理必須記住的一句話。
- **API 邊界被鎖定。** 執行 `aspc lock` 之後，變更 `src/ipc` 中的匯出函式就會失敗，直到有人再次執行 `aspc lock` 為止。代理無法寫入 `.aspc/`，所以無法核准自己的變更。
- **每個 hook 各司其職，依序執行：**
  - **`pre_tool`：** `rm -rf dist` 在執行前就會被拒絕。在沒有計畫的情況下建立 `src/features/Checkout.tsx` 會被拒絕，並附上「Use the `grill-me` skill: Agree a plan with the user and save it to docs/plans/current.md」（使用 `grill-me` 技能：與使用者議定計畫，並存到 docs/plans/current.md）。對既有檔案的編輯不會被拖慢。
  - **`read`：** 開啟 Rust 檔案時，會把 docs/ffi.md 加入代理的上下文。前端工作永遠不會載入它。
  - **`write`：** 有問題的檔案會先被擋下，並附上它違反的規則。只有乾淨的 Rust 檔案才會繼續進行 `run cargo` 與 `ffi-reviewer` 交接。如果沒有安裝該子代理，代理會被告知重新閱讀 docs/ffi.md 並自行檢查邊界。乾淨的前端檔案則會繼續進行 `run test`。
  - **`turn_end`：** 如果任何地方還有規則被違反（包括透過 Bash 變更的檔案），代理第一次嘗試結束時會被退回去修正。
- **`rule area(p)`** 只分類路徑一次，`read` 與 `write` hook 都會使用它。
- **自我測試**守護四條具有 id 的規則：如果有人把某個模式改成什麼都比對不到，規格就會無法載入。
- **例外依然是刻意的。** 因為這些規則有 id，像 `// aspc-allow raw-element: native file picker` 這樣的一則註解就能允許單次違規，而 CI 中的 `aspc diff` 會把它回報出來供審查。
- **代理讀取量：** AGENTS.md 版本約 1,490 個字元，如果代理被要求事先閱讀 docs/ffi.md，還要再加上它。aspc 區塊約 1,340 個字元。指令防護、規劃關卡、FFI 說明、測試執行與審查交接永遠不會進入其中；代理只有在它們適用時才會聽到。

<a id="8-splitting-a-spec-across-files"></a>
## 8. 把規格拆成多個檔案

平台團隊負責設計系統的規則。每個應用程式都會完整匯入這些規則，在其上加入自己的層，並引入共用的安全性與資料庫規則。

**以 AGENTS.md 撰寫**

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

每個使用這套設計系統的應用程式都會複製前四行，而當平台團隊變更它們時，這些複本就會各自走樣。

**以 aspc 撰寫**

`specs/design-system.aspc`，由平台團隊負責：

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

連到其他檔案的三行，各自做不同的事：

| 行 | 引入什麼 | 名稱 |
|---|---|---|
| `use specs/design-system.aspc as ds` | 整份規格：每個層、別名、片段、規則與 hook。 | 層、別名與片段會加上 `ds.` 前綴：`ds.tokens`、`ds.primitives`、`ds.patterns`。規則與 hook 保留原名。 |
| `load secrets from specs/security.aspc` | 只有指定名稱的部分。 | 不變：`secrets`。 |
| `on write` 內的 `load specs/migrations.aspc` | 整份規格，但只在該 hook 針對相符的檔案執行時才載入。 | 不變。 |

**有哪些不同**

- **被匯入的規格保有自己的層鏈。** 在 `design-system.aspc` 內，各層寫的是 `uses tokens`；匯入之後，aspc 會把它讀成 `uses ds.tokens`，所以平台團隊只要寫一般的名稱，完全不需要知道前綴。
- **本地的層可以跨檔案指向。** `features` 寫的是 `uses ds.patterns`，這是定義在另一個檔案中的層。名稱錯誤會讓規格無法載入，與本地的層一樣。
- **一次檢查涵蓋全部：**

  ```
  src/ds/tokens/bad.ts:1 [ds.tokens] uses ../../features/Pay (in layer features, not in: none)
  src/features/Pay.tsx:1 [secrets] !regex (api|secret)_?key\s*=\s*["'] -> read it from the environment (id: hardcoded-key)
  src/features/Pay.tsx:1 [features] uses ../ds/primitives/Box (in layer ds.primitives, not in: ds.patterns)
  ```

  `[ds.tokens]` 標籤顯示被違反的規則來自哪個檔案。
- **遷移規則只在需要時載入。** 在代理於 `db/migrations/` 中寫入之前，它們都不會出現在代理的上下文中。之後，write hook 會把遷移層加入上下文並檢查該檔案：

  ```
  db/migrations/002.sql:1 [migrations] !regex DROP\s+TABLE -> add a new migration that renames the table instead
  ```

  `aspc check`（因此還有 `turn_end` 與 CI）不會執行在 hook 中載入的規則。如果 CI 也應該強制執行它們，請在頂層使用 `load migrations from specs/migrations.aspc`。
- **同一份規格適用於每個套件。** 被匯入的規格中的 glob，會從匯入它的規格所在的資料夾開始解讀。所以 `packages/web/repo.aspc` 可以寫 `use ../../specs/design-system.aspc as ds`，而 `ds.tokens` 就會涵蓋 `packages/web/src/ds/tokens/**`。
- **代理讀取量：** AGENTS.md 版本約 540 個字元，aspc 區塊約 650 個字元，其中以 `ds.` 名稱列出被匯入的層。遷移規則不在其中；只有在代理寫入遷移檔時才會看到它。

<a id="9-patterns-for-chaining"></a>
## 9. 串接的模式

hook 由上而下執行，而每個分支都可以做好幾件事。以下是上面用到的模式。

| 模式 | 範例 | 用途 |
|---|---|---|
| 先檢查，再行動 | `if check_fail: deny`，接著 `elif ...: run test` | 只在程式碼乾淨時才執行較慢的步驟。 |
| 多個動作 | `[deny, skill.grill-me(...)]` | 在同一步中擋下並說明該改做什麼。 |
| 以 rule 分派 | `rule area(p)`，接著 `if area(path) = native:` | 路徑邏輯只寫一次，在每個 hook 中使用。 |
| 備援 | `agent.x(...) or "do it yourself"` | 不論是否安裝了子代理都能運作。 |
| 只限新檔案 | `pre_tool` 中的 `not exists(path)` | 為建立檔案把關，同時不拖慢編輯。 |
| 按需載入 | 搭配 `inject layer.x` 的 `on read:` | 讓很少用到的規則不出現在每個工作階段中。 |
| 共用規格 | `load x from specs/y.aspc`、巢狀 `repo.aspc` | 一條規則寫一次，供多個套件使用。 |
| 匯入整份規格 | `use specs/y.aspc as y`，接著 `uses y.layer` | 以其他團隊的前綴重複使用他們的層。 |
| 自我測試 | 規則底下的 `fails:` / `passes:` | 抓出不再比對得到的規則。 |
| 層鏈 | 每個層上的 `uses` | 讓相依關係只朝單一方向流動。 |
| 鎖定邊界 | `lock "export function *"` | 讓 API 變更需要經過人的核准。 |
| 最終關卡 | `on turn_end: check`、CI 中的 `aspc diff` | 抓出 hook 沒看到的偏離。 |

每個關鍵字請參閱 [LANGUAGE.md](LANGUAGE.md)。
