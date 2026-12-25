<p align="center"><a href="../LANGUAGE.md">English</a> · <a href="../zh-CN/LANGUAGE.md">简体中文</a> · <a href="../zh-TW/LANGUAGE.md">繁體中文</a> · <a href="../ja/LANGUAGE.md">日本語</a> · <a href="../es/LANGUAGE.md">Español</a> · <a href="../pt-BR/LANGUAGE.md">Português (Brasil)</a></p>

*本文件為翻譯版本，內容以[英文版](../LANGUAGE.md)為準，英文版也可能較新。*

<a id="the-aspc-language-v013"></a>
# aspc 語言（v0.13）

aspc 讀取一份規格檔 `repo.aspc`，並把它轉成三樣東西：

- **檢查**：由 `aspc check`、`aspc diff`、git pre-commit hook 與代理 hook 對你的程式碼執行。
- **代理上下文**：層規則與指南，寫進 `AGENTS.md` 中的一個區塊（並從 `CLAUDE.md` 連結過去）。
- **執行框架設定**：`.claude/settings.json` 中的權限與 hook，以及在 `targets:` 指定時，為 Codex、Z Code、Cline、Antigravity 與 OpenCode 寫入的 hook（第 9 節）。

代理從來不需要讀 `repo.aspc`。它讀的是 `AGENTS.md` 中編譯後的區塊；遇到不懂的關鍵字時，可以執行 `aspc explain <keyword>` 取得簡短說明。

目錄：

1. [檔案基礎](#1-file-basics)
2. [config](#2-config)
3. [cmds](#3-cmds)
4. [use 與 load](#4-use-and-load)
5. [guide](#5-guide)
6. [layer](#6-layer)
7. [層規則](#7-layer-rules)
8. [limit](#8-limit)
9. [on：hook](#9-on-hooks)
10. [條件](#10-conditions)
11. [動作](#11-actions)
12. [rule：可重複使用的邏輯](#12-rule-reusable-logic)
13. [代理與技能](#13-agents-and-skills)
14. [巢狀規格](#14-nested-specs)
15. [內建保護](#15-built-in-protection)
16. [指令](#16-commands)
17. [哪些會強制執行](#17-what-gets-enforced)
18. [建議設定](#18-recommended-setup)
19. [基準線（Baseline）](#19-baseline)
20. [規則 id 與例外](#20-rule-ids-and-exceptions)
21. [規則自我測試](#21-rule-self-tests)

---

<a id="1-file-basics"></a>
## 1. 檔案基礎

- 每行一個陳述式。區塊由以 `:` 結尾的一行開啟，內容縮排在它底下。只能用空格；任何一致的縮排都可以。
- `#` 開始一段註解，但在引號內除外。
- 清單以逗號分隔：`allow: Read, Grep, Glob`。
- 項目中含有逗號、`#`、`:`、`->`、空格，或以 `not ` 開頭時，請用 `"..."` 或 `'...'` 加上引號。
- Glob 使用 `*`（單一路徑區段）、`**`（任意深度）與 `{a,b}`。它們相對於儲存庫根目錄（或巢狀規格所在的資料夾，見第 14 節）。
- 規則後面的 `-> fix` 告訴代理應該改做什麼。每次違反該規則時都會印出這段文字。

頂層陳述式有：`config:`、`cmds:`、`use`、`load`、`guide:`、`layer`、`rule`、`on`。頂層出現其他任何東西都是錯誤。

<a id="2-config"></a>
## 2. config

代理執行框架的設定。由 `aspc init` 寫進 `.claude/settings.json`（以及其他工具的 hook 設定）。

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

| 鍵 | 意義 |
|---|---|
| `model` | 執行框架應使用的模型。 |
| `allow`、`ask`、`deny` | Claude Code 格式的權限規則，例如 `Bash(npm install:*)` 或 `Read(**/.env*)`。`ask` 與 `deny` 也會由 aspc 自己的 `pre_tool` hook 強制執行。 |
| `mcp` | 要啟用的 `.mcp.json` 中的 MCP 伺服器。 |
| `hooks` | 要為哪些事件註冊 hook。預設：每個有 `on` 區塊的事件。 |
| `agents` | 即使 `.claude/agents/` 中沒有檔案，也視為可用的子代理。 |
| `missing_agent` | 代理不可用時 `agent.x` 的行為：`self`（由代理自己處理，預設）、`warn`（略過並發出警告）或 `error`（擋下）。 |
| `skills` | 即使沒有 `SKILL.md`，也視為可用的技能。 |
| `missing_skill` | 與 `missing_agent` 相同，適用於 `skill.x`。 |
| `targets` | `aspc init` 要為其設定 hook 的程式開發工具：`claude`、`codex`、`zcode`、`cline`、`antigravity`、`opencode` 或 `all`。預設：`claude`。見[程式開發工具](#coding-tools)。 |
| `native_asks` | `on`（預設）：Codex 與 OpenCode 以它們自己的提示詢問 `ask` 規則。`off`：在每個工具中都由 aspc 自己以 `aspc approve` 詢問。見[程式開發工具](#coding-tools)。 |

未知的鍵是錯誤。`max_turns` 仍可接受但會被忽略（已於 0.3.1 移除）。

<a id="3-cmds"></a>
## 3. cmds

具名的 shell 指令，供 hook 中的 `run` 使用。

```aspc
cmds:
  test: npm test
  lint: "npx eslint --max-warnings 0 ."
```

`run test` 會執行 `npm test`。如果 `run` 後面的名稱不在這裡，就會把那段文字當成指令執行。

<a id="4-use-and-load"></a>
## 4. use 與 load

<a id="use"></a>
### use

`use <target> as <alias>` 為某個東西取一個短名稱。它的作用取決於目標：

| 目標 | 效果 |
|---|---|
| 一個 glob，例如 `packages/ui/src/primitives/**` | 該 glob 的別名。可用在層標頭與條件中（`layer primitives primitives:`、`if path in primitives:`）。 |
| 一個 `.aspc` 檔案 | 匯入該規格。它的層、別名與片段會改名為 `<alias>.<name>`；它的 hook 與規則則原樣加入。 |
| 其他任何檔案 | 一段文字片段，供 hook 中的 `inject <alias>` 使用。 |

```aspc
use packages/ui/src/primitives/** as primitives
```

<a id="load-top-level"></a>
### load（頂層）

`load <names> from <file.aspc>` 只從另一份規格複製指定名稱的層、別名、片段或規則，而且不會改名。

```text
load primitives, classify from shared/base.aspc
```

<a id="load-in-a-hook"></a>
### load（在 hook 中）

在 `on` 區塊內使用 `load <file.aspc>` 或 `load <names> from <file.aspc>` 是延遲載入：另一份規格會在規格載入時讀取，但它的規則只有在該 hook 執行時才會送到代理那裡。見第 11 節。

<a id="5-guide"></a>
## 5. guide

給代理的建議。沒有任何東西會檢查它。

```aspc
guide: "Write clear commit messages that say why, not just what."
layer features src/features/**:
  guide: "Keep components small and named for what they show."
```

頂層的 guide 適用於整個儲存庫；層內的 guide 則適用於該層的檔案。兩者都會被複製到 `AGENTS.md` 區塊中，所以代理在每個工作階段開始時都會讀到。如果某個提醒只在特定時刻才重要，請改在 hook 中使用 `prompt`。

`aspc adopt` 可以把 `AGENTS.md` 中原有的文字轉成 guide。

<a id="6-layer"></a>
## 6. layer

層是一組具名的檔案。縮排在它底下的規則只適用於這些檔案。

```aspc
use packages/ui/src/primitives/** as primitives
layer features packages/ui/src/features/**, not **/*.test.ts:
  uses primitives
layer primitives primitives, not **/*.test.ts:
  uses none
```

- 標頭為 `layer <name> <globs>:`。Glob 可以是來自 `use` 的別名。
- `not <glob>` 用來排除檔案。
- 一個檔案可以屬於多個層；所有相符的層的規則都會套用。

<a id="7-layer-rules"></a>
## 7. 層規則

每條規則是層內的一行，可以選擇以 `-> fix` 結尾，也可以選擇以 `as <id>` 結尾，讓人類能允許單次違規（見[規則 id 與例外](#20-rule-ids-and-exceptions)）。

<a id="uses"></a>
### uses

這一層的檔案可以從哪些其他層 import。

```aspc
layer app src/app/**:
  uses features, ui
layer features src/features/**:
  uses ui
layer ui src/ui/**:
  uses none
```

- 一個層永遠可以 import 自己的檔案，以及不屬於任何層的檔案。
- 若某個層同時也包含進行 import 的檔案，它就是共用的範圍，而不算是另一個層。所以像 `layer secrets **/*.ts` 這樣的全包式層永遠不會讓 `uses` 標記某個 import；只有該檔案所屬的其他層才算數。
- `uses none` 表示不能使用其他任何層。
- 每個名稱都必須是實際存在的層，而且層之間不能形成循環相依（`a uses b`、`b uses a` 在規格載入時就是錯誤）。
- aspc 會追蹤每個 import 到它所指向的檔案：JS/TS 的相對 import、`index` 檔案與 tsconfig `paths`；Rust 的 `crate::`、`self::` 與 `super::`；Python 的相對 import 與你自己的套件。無法解析的 import（tsconfig `extends`、以名稱引用的 workspace 套件、Rust `#[path]`）會被略過，而不是用猜的。

<a id="import-allowlist"></a>
### import（允許清單）

這一層的檔案唯一可以 import 的模組。

```aspc
layer primitives src/primitives/**:
  import solid-js, @kobalte/core, ./, ../ -> "ask before adding a dependency"
```

- `react` 允許 `react` 以及其底下的任何東西（`react/jsx-runtime`），但不允許 `react-dom` 或 `not-react`。
- `./` 與 `../` 允許相對 import。
- 可以使用 glob：`@kobalte/*`。
- 名稱沒有直接寫出來的 import（`import(name)`）會被回報為 `import <dynamic>`。

<a id="import-blocklist"></a>
### !import（封鎖清單）

這一層的檔案不得 import 的模組。比對方式與 `import` 相同。

```aspc
layer features src/features/**:
  !import @kobalte/core, motion -> primitives/*
```

<a id="ast"></a>
### !ast

這一層的檔案中不得出現的程式碼。aspc 會剖析 JS、TS、TSX、Rust 與 Python，所以註解與字串永遠不會被比對到。

```aspc
layer features src/features/**:
  !ast <button, <dialog -> ui/Button
  !ast fetch(, document.cookie -> api/client
layer core src/**/*.rs:
  !ast dbg! -> "use tracing"
```

| 模式 | 比對對象 |
|---|---|
| `<button` | 名為 `button` 的 JSX 元素。 |
| `fetch(` | 對 `fetch` 的呼叫。 |
| `dbg!` | Rust 巨集呼叫。 |
| `document.cookie` | 程式碼中的該名稱或成員存取。 |
| 其他任何內容 | 對該行進行純文字比對。 |

aspc 無法剖析的檔案（`.vue`、`.svelte`，或含有語法錯誤的檔案）會改用純文字比對。

<a id="regex"></a>
### !regex

這一層的檔案中不得出現的文字，以正規表示式逐行比對。用於不屬於程式碼結構的東西。

```aspc
layer features src/features/**:
  !regex "#[0-9a-fA-F]{3,8}" -> tokens.css
```

沒有加引號的模式是一整個 regex，其中可以包含引號，例如 `key\s*=\s*["']`。它的模式在第一個 ` ->` 處結束，所以含有 ` ->` 的 regex 必須加上引號。`->` 之後的引號照常運作。

<a id="lock"></a>
### lock

未經核准不得變更的簽章。

```aspc
layer api src/api/**:
  lock "export function *", "export async function *"
```

`aspc lock` 會把目前相符的簽章記錄到 `.aspc/.lock`。之後，新增、變更或移除的簽章都算違規，直到人類再次執行 `aspc lock` 為止。只有人類可以寫入 `.aspc/`（第 15 節）。

<a id="test"></a>
### test

這一層必須具備的測試檔案。

```aspc
layer features src/features/**:
  test tests/features.test.ts
```

該檔案必須存在。aspc 不會執行它；若要執行，請在 hook 中使用 `run test`。

<a id="8-limit"></a>
## 8. limit

對一個層的函式或檔案設下的大小限制。

```aspc
layer features src/features/**:
  limit functions:
    lines: 60 -> "split it into smaller functions"
    params: 5 -> "pass an options object instead"
  limit files:
    lines: 300
```

| 區塊 | 量測項目 |
|---|---|
| `limit functions:` | `lines`、`params`、`chars` |
| `limit files:` | `lines`、`chars` |

- `lines` 從第一行算到最後一行，包含註解與空白行。
- `params` 不計入 `self`、`cls` 或 `this`。
- `chars` 計算的是字元而不是位元組，所以每個日文字元只算一次。
- 函式包含 JS/TS、Rust 與 Python 中的方法與箭頭函式。`.vue` 檔案只適用檔案限制。

<a id="unless"></a>
### unless

整個區塊的例外。

```aspc
layer features src/features/**:
  limit functions unless name in render*, main or path in src/features/generated/**:
    lines: 40
  limit files unless path in **/generated/**:
    lines: 300
```

- `name in` 比對函式名稱；`*` 可比對任何內容。僅適用於函式。
- `path in` 以 glob 比對檔案。
- 兩者可用 `or` 連接。

<a id="if--elif--else-by-file-type"></a>
### 依檔案類型的 if / elif / else

在同一個區塊內，為不同的檔案類型設定不同的限制。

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

- `type in` 接受副檔名，可加或不加點，不分大小寫。
- `else` 涵蓋上面沒有列出的所有類型，包括沒有副檔名的檔案。
- 對函式而言，分支是依照函式所在的檔案來決定。
- 一個區塊要嘛全是一般的行，要嘛全是分支，不能混用。每個區塊只能有一個 `if`，而且每個分支至少要有一行。
- 同一個量測項目只有在檔案類型不重疊時，才能在同一層中出現多次。`lines` 同時出現在 `if type in ts` 與 `else` 底下沒問題；出現在兩個一般區塊中則是錯誤。

違規訊息會標明是哪個分支：
`src/features/util.ts:1 [features] limit files lines 300 for ts (file is 412 lines)`。

<a id="9-on-hooks"></a>
## 9. on：hook

`on <event>:` 會在該事件發生時執行它的內容。內容由條件（第 10 節）與動作（第 11 節）組成。

```aspc
cmds:
  test: npm test
on write:
  if path in src/**:
    run test
on turn_end:
  check
```

| 事件 | 時機（Claude Code） |
|---|---|
| `pre_tool` | 任何工具執行之前（`PreToolUse`）。可以拒絕或詢問。 |
| `read` | `Read` 之後（`PostToolUse`）。 |
| `write` | `Write`、`Edit`、`MultiEdit` 或 `NotebookEdit` 之後（`PostToolUse`）。 |
| `turn_end` | 代理即將結束回合時（`Stop`）。 |

其他任何事件名稱只能由你自己透過 `aspc hook <event>` 執行。

也可以使用單行形式：`on pre_tool if tool = Bash and "rm -rf" in cmd: deny`。

hook 只會做你寫下的事。若要在寫入後檢查被編輯的檔案，請使用 `check_fail`、`check` 或 `load`（見下文）。

<a id="coding-tools"></a>
### 程式開發工具

同樣的 `on` 區塊也能在其他程式開發工具中執行。`config` 中的 `targets:` 用來選擇工具，`aspc init` 會寫入每個工具的 hook 設定：

```aspc
config:
  targets: claude, codex, zcode, cline, antigravity, opencode
```

| 工具 | `init` 寫入 | `pre_tool` | `write` / `read` | `turn_end` |
|---|---|---|---|---|
| Claude Code | `.claude/settings.json` | 拒絕或詢問 | 編輯後回饋 | 擋下回合一次 |
| Codex | `.codex/hooks.json`、`.codex/rules/aspc.rules` | 拒絕，或以 Codex 自己的提示詢問 | 編輯後回饋 | 擋下回合一次 |
| Z Code | `.zcode/config.json` | 拒絕或詢問 | 編輯後回饋 | 擋下回合一次 |
| Cline | `.clinerules/hooks/PreToolUse`、`PostToolUse`、`TaskComplete` | 取消工具呼叫，或以 `aspc approve` 詢問 | 回饋寫入上下文 | 擋下完成任務一次 |
| Antigravity | `.agents/hooks.json`（位於 `aspc` 鍵底下） | 拒絕或詢問 | 回饋附加到工具結果 | 讓回合繼續一次 |
| OpenCode | `.opencode/plugins/aspc.js`、`opencode.json` 中的 `permissions` | 擋下工具呼叫，或以 OpenCode 自己的提示詢問 | 回饋附加到工具輸出 | 把代理送回去一次 |

因此每個工具的行為都相同：`deny` 會擋下呼叫，`ask` 會等待使用者，每次編輯後回饋都會送到代理那裡，而違反規則時，代理會在回合結束時被送回去一次。

**Codex 與 OpenCode 中的詢問。** 它們的 hook 無法詢問使用者，所以 `init` 也會把 `config` 中的 `ask` 與 `deny` 規則複製到各工具自己的權限設定中，由工具顯示它自己的核准提示：

- **Codex：** `.codex/rules/aspc.rules`，每條規則對應一個 `prefix_rule`，`ask` 使用 `prompt`，`deny` 使用 `forbidden`。Codex 規則只涵蓋 shell 指令，而且只有 `Bash(<words>:*)` 規則能精確轉換。Codex 會在你信任專案後、於工作階段開始時載入專案規則，所以只有當工作階段的對話紀錄是在規則檔寫入之後才建立時，hook 才會把詢問交給 Codex；在 `init` 之前就已開始的工作階段、不送出對話紀錄的工作階段，或不保留建立時間的檔案系統，都會使用 `aspc approve`。規則檔也必須仍然完全是 `init` 所寫的那種檔案（註解行與 `prefix_rule` 區塊）；其中只要有其他內容，就會維持 `aspc approve` 的備援方式。`init` 之後請重新啟動 Codex。
- **OpenCode：** `opencode.json`（若 `opencode.jsonc` 是純 JSON，則為該檔）中的 `permissions` 清單，含 `shell`、`edit` 與 `read` 項目。aspc 的項目會放在最後，因此會優先於你所寫的廣泛 `allow`；`init` 每次都會取代它自己的項目，而不是一直新增。如果你對同一個動作（`shell`、`edit`、`read`，或像 `sh*` 這樣的萬用字元）設了任何 deny，該詢問就會被省略，以免把你的 `deny` 變成提示；這個詢問改由 aspc 的 hook 處理。有一個例外：如果你的某個 deny 與 aspc 寫入的完全相同，就會被視為 aspc 的：下一次 `init` 會移除它，並且只有在規格仍有那個 deny 時才會寫回去。如果規格拿掉了它，你的 deny 就會消失；如果規格改為對它詢問，你得到的會是提示而不是拒絕。若要保留你自己的 deny，請給它不同的資源。`prefix *` 形式的 shell 規則也會為不帶參數的指令本身產生一個項目，而沒有資料夾的路徑規則也會為根目錄下的該檔案產生一個項目。如果有任何代理可能擁有允許該動作的自有規則（位於專案或你的全域設定中的 `agent` 或 `agents` 底下，或是位於 `agent/` 或 `agents/` 資料夾、或其子資料夾中、有設定權限的 Markdown 代理），或者某個設定或代理資料夾無法讀取，hook 就會以 `aspc approve` 保留該詢問，因為它無法判斷正在執行的是哪個代理。只有在 OpenCode 或 Codex 的設定仍保有該規則、而且後面沒有你自己的設定時，hook 才會把詢問交給它們；否則就使用 `aspc approve`。init 無法讀取的設定檔會保持原樣，而 aspc 在那裡寫過的內容會一直記錄著，以便之後的 `init` 能把它移除。`aspc init` 本身是人類的步驟：代理執行它之前，hook 會先詢問。路徑規則在可比對任意深度時才會轉換（`Edit(**/*.lock)`、`Read(.env)`）。這是 OpenCode 目前的權限格式；較舊的版本使用的是 `permission` 物件。

`.aspc/native.json` 會記錄哪些規則已被複製。變更 `ask` 或 `deny` 之後，請再執行一次 `aspc init`。

在讓詢問交由工具的提示處理之前，aspc 會檢查工具的設定是否仍保有該規則：`.codex/rules/aspc.rules` 仍有它的 `prompt` 規則，而在 OpenCode 中，aspc 的項目仍然存在，且其後沒有針對同類呼叫的 `allow`。如果有人編輯或移除了它們，aspc 就會再次自己詢問。不過，aspc 無法看到執行中的工具是否已載入該檔案。若要讓 aspc 每次都自己詢問，請設定 `native_asks: off`：這樣 `init` 只會複製 `deny` 規則，而每個詢問都會像在 Cline 中一樣使用 `aspc approve`。

```aspc
config:
  targets: codex, opencode
  native_asks: off
```

**其他詢問。** 有些詢問無法寫進設定檔：會詢問的 `hook`、加入 `aspc-allow` 例外的編輯、`aspc baseline`、工具格式無法表達的規則、OpenCode 中串接的 shell 指令，以及 Cline 中的每個詢問（因為 Cline 沒有權限設定）。遇到這些情況時，aspc 會拒絕這次呼叫，並附上一組簡短的代碼：

```
aspc needs the user's OK for this: aspc config asks before `Bash(npm install:*)`
Ask the user to run `aspc approve 75d00466` in their own terminal, then try
exactly the same action again. Don't run that command yourself.
```

使用者在專案中的任何位置執行 `aspc approve 75d00466` 後，代理下一次嘗試完全相同的動作時就會通過，只限一次，且須在 15 分鐘內。這組代碼綁定工具、指令、檔案、編輯在每個檔案中寫入或取代的文字，以及該任務，所以內容不同的編輯需要另外核准。代理無法透過它們的工具核准自己：執行 `aspc ... approve` 的指令（不論空白、引號或選項如何，也包括傳給 `sh -c`、`eval`、`cmd /c` 或 `pwsh -c` 的腳本內，或是在 `env`、`sudo`、`xargs` 之類的指令後面，或在 `then` 與 `do` 這類 shell 關鍵字之後）以及 `.aspc/approvals` 都會被拒絕，而且 `.aspc/` 無法被編輯。只有位於指令程式位置的 aspc 才算數，所以 `echo aspc approve` 不會被拒絕。任何指令的文字中只要在任何地方仍讀得出 `aspc approve`、`init` 或 `baseline`（不含 `--prune`），例如 `python -c` 腳本或剛才那個 `echo`，就會被詢問，即使它只是印出這些字。在執行時才組出這些字的指令仍可能把它們藏起來，而且擁有完整 shell 存取權的代理也可能繞過這個檔案，所以工具自己的提示是更強的檢查，而 CI 中的 `aspc diff` 則是最後防線。核准紀錄保存在 `.aspc/approvals` 中，`init` 會把它排除在 git 之外。

**在 Cline 中完成任務。** Cline 以 `attempt_completion` 工具完成任務，所以 aspc 會檢查這個呼叫兩次。第一次是當作工具呼叫：`pre_tool` 規則以及 `config` 中的 ask 與 deny 會像對其他呼叫一樣套用在它身上（例如 `if tool = attempt_completion: deny` 搭配說明原因的 `prompt`），而且每次都會生效。第二次是當作回合結束：aspc 會執行 `turn_end`，並在規則仍然失敗時取消這次呼叫一次，就像其他工具中的 Stop 一樣。`TaskComplete` 仍會把回饋加入上下文。

**移除工具。** 當你把某個工具從 `targets:` 中拿掉並執行 `aspc init` 時，aspc 會移除它在那裡設定的東西：它的 hook（保留你的）、它完整寫入的檔案，以及它在 Codex 與 OpenCode 權限設定中的項目。對 Claude Code 而言，只有 hook 會從 `.claude/settings.json` 中移除；權限則會保留，因為它們已經和你的設定合併在一起。在 OpenCode 中，aspc 會移除它新增的每個項目各一份，所以你自己寫的相同項目會保留下來。

注意事項：

- 每個工具對其 shell、讀取、寫入與編輯工具的名稱，都會對應到 Claude Code 的名稱（`Bash`、`Read`、`Write`、`Edit`），所以 `tool = Bash`，以及像 `deny: "Bash(rm -rf:*)"` 或 `Edit(**/*.aspc)` 這樣的規則，在每個工具中意義都相同。
- 一個 Codex patch 可以變更多個檔案。其中每個檔案都會被檢查，只要有任何一個受到保護，該 patch 就會被拒絕。
- 每個工具的 hook 都會呼叫 `.aspc/hook.sh <tool> <event>`，由它從專案根目錄執行 `aspc hook`。設定檔會從 git 根目錄找到它，所以 hook 在任何資料夾中都能運作。
- Codex 與 Z Code 只有在你信任專案 hook 後才會執行它們（在 Codex 中使用 `/hooks`）。Cline 則是在其設定中啟用 hook 後才會執行。
- hook 需要 shell（`sh`），所以不會寫入 Cline 的 Windows（PowerShell）hook。
- 酬載（payload）與回應遵循各工具的 hook 文件（2026 年 12 月），並有測試涵蓋，但尚未在每個工具內實際執行過。
- 沒有 hook 的工具仍然可以使用 `AGENTS.md` 區塊、`aspc mcp`、pre-commit hook，以及 CI 中的 `aspc diff`。

<a id="10-conditions"></a>
## 10. 條件

```text
if <condition>:
  ...
elif <condition>:
  ...
else:
  ...
```

分支的內容也可以寫在同一行：`if not path: exit`。

<a id="values"></a>
### 值

| 值 | 意義 |
|---|---|
| `path` | 工具所處理的檔案，相對於根目錄。 |
| `cmd` | shell 指令，適用於 Bash。 |
| `tool` | 工具名稱，例如 `Write` 或 `Bash`。 |
| `file` | 只有檔名。 |
| `violations` | 這個 hook 到目前為止找到的違規。 |
| `name(x)` | `rule` 回傳的值（第 12 節）。 |
| 其他任何內容 | 它本身，當作文字。若含有空格請加上引號。 |

<a id="operators"></a>
### 運算子

| 形式 | 何時為真 |
|---|---|
| `x in <layer>` | 該路徑在那個層中。 |
| `x in <alias or globs>` | 該路徑相符。`not` glob 用於排除。 |
| `"text" in cmd`（或 `path`、`tool`、`file`） | 該欄位包含這段文字。 |
| `/regex/ in cmd` | 該欄位符合這個 regex。 |
| `x not in y` | 相反的情況。 |
| `a = b`、`a != b` | 文字相等比較。 |
| `a < b`、`<=`、`>`、`>=` | 數字比較。任一方不是數字時為假。 |
| `exists(x)` | 該檔案存在，相對於規格所在的資料夾。 |
| `installed` | 目前使用的工具已安裝。 |
| `check_fail` | 被編輯的檔案違反某條層規則。 |
| `violations` | 這個 hook 中先前的某個動作找到了違規。 |
| 單獨的 `x` | `x` 不是空的（`if path:`）。 |

可用 `and`、`or` 與 `not` 組合。`and` 的優先順序高於 `or`。

<a id="11-actions"></a>
## 11. 動作

一行動作只做一件事。`[a, b]` 可以做好幾件事。

| 動作 | 效果 |
|---|---|
| `deny` | 擋下工具呼叫（`pre_tool`），或回報一次阻擋。 |
| `ask` | 在工具呼叫執行前詢問使用者。 |
| `allow` | 什麼都不做；適合當作明確的分支。 |
| `exit` | 在這裡停止這個 hook。 |
| `check` | 執行完整的 `aspc check`。在 `turn_end` 時，只要還有任何失敗，它就會擋下代理一次，之後就讓回合結束，所以不會造成無限循環。 |
| `prompt "text"` 或 `"text"` | 為代理加入一則訊息。 |
| `inject layer.<name>` | 把該層編譯後的規則加入代理的上下文。 |
| `inject <snippet>` | 加入來自 `use <file> as <snippet>` 的文字片段。 |
| `load <file.aspc>` | 把該規格的規則加入上下文，執行它針對此事件的 hook，並在 `write` 時以它檢查檔案。 |
| `load <names> from <file.aspc>` | 只加入指定的層、別名或片段。 |
| `run <cmd>` | 執行 `cmds:` 中的具名指令或原始指令，並回報失敗。 |
| `card.<name>` | 以名稱向執行框架建議一個動作。 |
| `agent.<name>(args) [or fallback]` | 告訴代理把這件事交給子代理（第 13 節）。 |
| `skill.<name>(args) [or fallback]` | 告訴代理使用某個技能（第 13 節）。 |
| `<rule>(x)` | 呼叫一條規則（第 12 節）。 |
| `return [value]` | 在 `rule` 內回傳。 |

未知的動作、規則、層與片段，在規格載入時都是錯誤。

<a id="12-rule-reusable-logic"></a>
## 12. rule：可重複使用的邏輯

rule 是給 hook 使用的小型具名函式。它最多接受一個參數，並回傳一個值。

```aspc
rule classify(p) max 4:
  if p in **/*.test.ts: return test
  elif p in src-tauri/**: return native
  else: return app
on write:
  if classify(path) = native:
    prompt "Check the FFI boundary."
```

- `max N` 限制它能遞迴呼叫自己的深度（預設 8）。
- 引數可以做簡單的算術：`count(n + 1)`。
- rule 也可以執行動作，這些動作會套用到呼叫它的 hook。

<a id="13-agents-and-skills"></a>
## 13. 代理與技能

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

- `agent.reviewer(...)` 告訴代理把任務交給 `reviewer` 子代理，並以引數作為上下文。
- `skill.release-notes(...)` 會帶著引數告訴代理「Use the `release-notes` skill」（使用 `release-notes` 技能）。
- 子代理若列在 `agents:` 底下，或具有 `.claude/agents/<name>.md`、`.cursor/agents/<name>.md` 或 `.aspc/agents/<name>.aspc`，就視為可用。技能若列在 `skills:` 底下，或具有 `.claude/skills/<name>/SKILL.md` 或 `~/.claude/skills/<name>/SKILL.md`，就視為可用。
- 不可用時，若有提供 `or <fallback>`，就改為執行它；否則由 `missing_agent` / `missing_skill` 決定。
- `aspc init` 會為每個列出、但還沒有檔案的代理或技能寫入一個起始檔案，而且絕不會變更已存在的檔案。

<a id="14-nested-specs"></a>
## 14. 巢狀規格

根目錄以下的任何 `repo.aspc` 也都會被載入。

- 它的層 glob 與 `test` 路徑相對於它自己的資料夾。以 `/` 開頭的 glob 表示儲存庫根目錄。
- 它的 hook 只會針對其資料夾內的檔案執行。
- 它可以新增層、規則、片段與 hook，但不能重新定義已經存在的東西。它的 `config:` 與 `cmds:` 會被忽略。

<a id="15-built-in-protection"></a>
## 15. 內建保護

以下保護不需要任何規格內容就會生效：

- `pre_tool` hook 會擋下代理對 `*.aspc` 檔案、`.aspc/`、`.claude/`、`.git/hooks/`，以及其他工具 hook 設定（`.codex/`、`.zcode/`、`zcode.json`、`.clinerules/hooks/`、`.agents/hooks.json`、`.opencode/plugins/`）的編輯。
- 對於提到 `.aspc`、`.claude/`、`.git/hooks`、`core.hooksPath`、`--no-verify`、`ASPC_ARCHITECT` 或上述任一設定路徑的 Bash 指令，它會先詢問使用者。
- 對於加入 `aspc-allow` 註解的編輯，以及不含 `--prune` 的 `aspc baseline`，它都會先詢問。
- pre-commit hook 會擋下變更這些檔案的 commit。
- 人類可以設定 `ASPC_ARCHITECT=1`，刻意進行這類變更。

<a id="16-commands"></a>
## 16. 指令

每個指令都接受 `--spec <file>`（預設 `repo.aspc`）與 `--root <dir>`（預設 `.`）。

在終端機中，`check`、`diff` 以及它們的錯誤會以彩色顯示：檔案與行號為粗體、層為洋紅色、規則為黃色、修正方式為綠色。在預設的 `--color auto` 下，透過管線輸出時為純文字。hook、MCP 與 AGENTS.md 區塊永遠是純文字。`--color never` 會關閉色彩，`--color always` 則在透過管線輸出時仍保留色彩。aspc 也會遵循 `NO_COLOR` 與 `CLICOLOR_FORCE`。

| 指令 | 用途 |
|---|---|
| `aspc check` | 依照層規則檢查每個檔案。有違規時以 1 結束，規格錯誤時以 2 結束。`--exceptions` 也會列出被 `aspc-allow` 註解允許的違規。自上次執行以來沒有變更的檔案會重用 `.aspc/cache/` 中的結果（該資料夾會讓 git 忽略它自己）；`--no-cache` 會重新檢查每個檔案。快取看不到 git 忽略的檔案：新增或刪除某個 import 指向的被忽略檔案後，請刪除 `.aspc/cache/` 並重新執行 `aspc check`（`--no-cache` 會保留已保存的結果）。pre-commit hook 一律使用 `--no-cache`。 |
| `aspc diff --base main` | 只回報自某個 git ref 以來新增的違規；供 CI 使用。`--spec-from-head` 以工作目錄中的規格來判斷；`--allow-spec-change` 允許規格檔案的變更；`--allow-exceptions` 允許新的 `aspc-allow` 註解。 |
| `aspc baseline` | 把目前所有違規記錄到 `.aspc/baseline`，之後只有新的違規才會失敗。`--prune` 會移除已修正的項目，而且絕不新增任何項目。見[基準線](#19-baseline)。 |
| `aspc lock` | 把目前的 `lock` 簽章記錄到 `.aspc/.lock`。 |
| `aspc compile` | 印出要寫進 `AGENTS.md` 的編譯後規則區塊。 |
| `aspc init` | 為 `targets:` 中的每個工具寫入 hook 設定（預設為 `.claude/settings.json`）、`AGENTS.md` 區塊、`CLAUDE.md` 中的 `@AGENTS.md` 那一行（供 Claude Code 使用）、pre-commit hook，以及代理與技能的起始檔案。變更規格後請再執行一次。 |
| `aspc adopt` | 顯示根目錄 `AGENTS.md` 中手寫的文字會如何移進規格：每個段落或清單項目成為一行 `guide:`，標題成為註解。程式碼區塊、表格、HTML 與 `@file` 行留在 `AGENTS.md`。`--write` 才會執行：它會先把 `AGENTS.md` 複製到 `.aspc/AGENTS.md.bak`，並且只有在規格能帶著新的 guide 正常載入後才變更 `AGENTS.md`。 |
| `aspc hook <event>` | 針對 stdin 上的 JSON 事件執行 `on <event>` 區塊。`init` 寫入的 hook 會呼叫它。`--exec-run` 會執行 `run` 指令；`--run-timeout` 以秒為單位設定它們的時間上限。`--format` 選擇回應格式：`claude`、`codex`、`zcode`、`cline`、`antigravity`、`opencode` 或 `aspc`（預設 `auto`，依酬載判斷）。事件 `post_tool` 會依執行的工具變成 `write` 或 `read`。 |
| `aspc mcp` | 啟動一個提供 `aspc_check`、`aspc_rules` 與 `aspc_explain` 的 MCP 伺服器，供沒有 hook 的執行框架使用。 |
| `aspc explain [keyword]` | 某個關鍵字的簡短說明，或關鍵字清單。 |
| `aspc approve <code>` | 核准一個 aspc 在工具無法顯示自己的提示時所詢問的動作（Cline，以及 Codex 與 OpenCode 的設定無法表達的詢問）。代理下一次嘗試該動作時會通過一次，須在 15 分鐘內。請自己執行；代理無法執行。 |

`examples/github-actions-aspc.yml` 會在 pull request 上執行 `aspc diff`。

<a id="17-what-gets-enforced"></a>
## 17. 哪些會強制執行

| 規格的部分 | 是否強制執行？ |
|---|---|
| `fails:` / `passes:` 範例 | 是，每次載入規格時。 |
| 層規則與限制 | 是：`check`、`diff`、pre-commit，以及使用 `check`、`check_fail` 或 `load` 的 hook。 |
| `config` 的 `ask` / `deny` | 是，每次工具呼叫前。 |
| `pre_tool` 中的 `deny` / `ask` 動作 | 是，在工具呼叫前。 |
| `turn_end` 上的 `check` | 只要還有任何失敗，就擋下代理一次。 |
| `guide`、`prompt`、`inject`、交接給代理與技能 | 否。代理會讀取它們，並自行選擇是否遵守。 |
| Bash 編輯 | `write` hook 看不到；會由 `turn_end` 上的 `check`、pre-commit 與 CI 抓到。 |

代理唯一無法繞過的關卡，是 CI 中搭配分支保護的 `aspc diff`，因為 `git commit --no-verify` 會略過本機 hook。

<a id="18-recommended-setup"></a>
## 18. 建議設定

若要在代理工作時就抓出偏離，而不只是在 commit 時，請加入這兩個 hook：

```aspc
on write:
  if check_fail:
    deny
on turn_end:
  check
```

- **`on write`**：每次編輯後，代理會收到該檔案違反的規則及其修正方式；檔案沒問題時則什麼都不會收到。
- **`on turn_end`**：如果還有任何失敗，代理第一次嘗試結束回合時會被退回去修正；之後回合就可以結束，所以不會陷入迴圈。如果儲存庫中已經有違規，請先執行 `aspc baseline`，否則它們會擋下每個回合。

當一份有層的規格兩個 hook 都沒有時，`aspc init` 會印出提示。請在 CI 中加入 `aspc diff`（見 `examples/github-actions-aspc.yml`）作為最後一道關卡。

代理讀到的內容會維持精簡：`AGENTS.md` 區塊只寫一次規則，程式碼符合規則時 hook 什麼都不送，而且 hook 一次絕不會送出超過 20 行違規（`aspc check` 會全部列出）。

<a id="19-baseline"></a>
## 19. 基準線（Baseline）

對於已經違反部分規則的儲存庫，把這些違規記錄一次，之後只有新的違規才算數：

```
aspc baseline           # record every current violation
aspc baseline --prune   # after fixing some: drop their entries
```

- **它略過什麼：** `aspc check`、`check` 與 `check_fail` hook，以及 MCP 的 `aspc_check` 工具，都會略過列在 `.aspc/baseline` 中的違規。`aspc diff` 本來就只回報新的違規，所以不需要它。
- **項目如何比對：** 依照檔案、層、規則以及該行的文字，而不是行號。把程式碼往上或往下移動時，它的項目仍然有效。同一個違規的第二份複本，或對該行的任何變更，都算是新的違規。
- **已修正的項目：** `aspc check` 會註明有多少項目已不再出現。`--prune` 會移除它們，而且絕不新增項目，所以基準線只會縮小。
- **誰可以變更它：** `.aspc/` 受到保護，所以代理無法編輯這個檔案。代理執行 `aspc baseline`（不含 `--prune`）時會被要求取得核准，因為它會接受目前所有的違規。除非設定了 `ASPC_ARCHITECT=1`，否則 pre-commit hook 會擋下變更它的 commit，而 `aspc diff` 會在 CI 中回報這項變更。

<a id="20-rule-ids-and-exceptions"></a>
## 20. 規則 id 與例外

規則或限制那一行可以用 `as <id>` 結尾。只有具有 id 的規則才能被允許例外，所以由規格決定哪些規則可以有例外。

```aspc
layer features src/features/**:
  !ast <button -> ui/Button as raw-button
  limit functions:
    params: 4 -> "pass an options object instead" as many-params
```

在程式碼中，與違規同一行或在其上一行的註解，可以允許那一次違規：

```
// aspc-allow raw-button: the payment embed requires a native button
export const Pay = () => <button onClick={pay}>Pay</button>;
```

- **必須提供理由。** `:` 後面什麼都沒寫的 `aspc-allow raw-button` 不會允許任何東西，違規訊息也會這樣說明。
- **違規訊息會顯示 id**，例如 `... -> use ui/Button (id: raw-button)`。
- **未知的 id 是錯誤：** 針對沒有任何規則使用的 id 所寫的 `aspc-allow` 會被回報，因此打錯字也藏不住違規。
- **一目了然：** `aspc check` 會註明有多少違規被允許，`aspc check --exceptions` 會列出每一個及其理由。`aspc diff` 會回報每個基礎分支沒有的例外，除非以 `--allow-exceptions` 執行，否則會失敗。CI 範例只有在審查者加上 `aspc-exception` 標籤時才會傳入這個旗標。
- **代理要先詢問：** 對於加入 `aspc-allow` 註解的 Edit 或 Write，`pre_tool` hook 會先詢問。透過 Bash 加入註解的代理，仍會被 CI 中的 `aspc diff` 抓到。
- **id 在整份規格中是唯一的。** `test` 規則不能有 id，因為它們在程式碼中沒有可以允許的那一行。含有 ` as ` 的 regex 必須加上引號，否則它的最後一個字會被讀成 id。
- **基準線：** 被允許的違規永遠不會寫進 `.aspc/baseline`。

<a id="21-rule-self-tests"></a>
## 21. 規則自我測試

規則底下可以縮排附上小範例。`fails:` 是必須違反該規則的程式碼，`passes:` 則是不得違反的程式碼。

```aspc
layer features src/features/**/*.tsx:
  !ast <button -> ui/Button
    fails: "const A = () => <button>Pay</button>;"
    passes: "const A = () => <Button>Pay</Button>;"
  !import lodash
    fails: 'import _ from "lodash";'
```

- **何時執行：** 每次載入規格時，所以在 `aspc check`、每個 hook、`aspc diff` 與 MCP 中都會執行。每個範例都會被當成獨立的檔案，只針對它所屬的規則檢查。結果不符就是規格錯誤（以 2 結束），並指出該範例所在的行。
- **能抓到什麼：** 什麼都比對不到的規則（例如打錯字的 `!ast <buton`）會讓它的 `fails` 範例失敗。比對範圍過廣的規則會讓 `passes` 範例失敗。
- **哪些規則：** `import`、`!import`、`!ast` 與 `!regex`。`uses`、`lock` 與 `test` 取決於其他檔案，所以不能附範例。
- **檔案類型：** 當層的 glob 以副檔名結尾時（例如 `*.tsx` 或 `*.{tsx,ts}`），就從那裡取得。否則請寫在關鍵字後面：`fails tsx: "..."`。
- **引號：** 使用雙引號或單引號。在引號內，`\n` 表示換行，`\t` 表示 tab，而 `\"`、`\'` 與 `\\` 代表它們自身。
- **不在 AGENTS.md 中：** 範例不會出現在編譯後的區塊中，所以不會讓代理多花任何 token。`aspc explain fails` 會說明它們。
- 範例中的 `aspc-allow` 註解不會允許任何東西。
