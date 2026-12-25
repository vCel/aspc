<p align="center"><a href="../GETTING_STARTED.md">English</a> · <a href="../zh-CN/GETTING_STARTED.md">简体中文</a> · <a href="../zh-TW/GETTING_STARTED.md">繁體中文</a> · <a href="../ja/GETTING_STARTED.md">日本語</a> · <a href="../es/GETTING_STARTED.md">Español</a> · <a href="../pt-BR/GETTING_STARTED.md">Português (Brasil)</a></p>

*本文件為翻譯版本，內容以[英文版](../GETTING_STARTED.md)為準，英文版也可能較新。*

<a id="getting-started-with-aspc"></a>
# aspc 入門

本指南會帶著一個專案從零開始，一直到代理在工作時會自動受到檢查為止。整個過程大約需要十分鐘。

設定只需要手動做一次。之後，[自動執行的項目](#6-what-runs-automatically)中列出的所有事情都會自動發生，你和代理都不需要做任何事。

<a id="1-install-aspc"></a>
## 1. 安裝 aspc

aspc 是一個 Rust 程式。你需要 Rust（`cargo`）以及 C 編譯器，程式碼剖析器需要用到它。

```sh
cargo install --git https://github.com/vCel/aspc
# or, from a copy of the repo:
cargo install --path .
```

aspc 能解析 TypeScript、JavaScript、Python 與 Rust。若要讓執行檔更小，只建置你用到的語言。如果某條規則或 `limit functions` 需要解析被拿掉的語言的檔案，`check`、`diff` 與 hook 會在該檔案上失敗，並告訴你要加哪個 feature，所以只拿掉儲存庫裡沒有的語言：

```sh
cargo install --git https://github.com/vCel/aspc --no-default-features --features lang-ts
# features: lang-ts (TypeScript 與 TSX), lang-js, lang-python, lang-rust
```

`aspc --version` 會列出它包含的語言。

確認它在你的 `PATH` 中，因為每個 hook 都會呼叫 `aspc`：

```sh
aspc --version
```

<a id="2-write-a-first-spec"></a>
## 2. 撰寫第一份規格

在專案根目錄建立 `repo.aspc`。先從小規模開始：兩個層、一條規則，以及兩個用來抓出偏離的 hook。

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

各部分的作用：

- **`targets`**：要設定的程式開發工具。可使用 `claude`、`codex`、`zcode`、`cline`、`antigravity`、`opencode` 中的任意幾個，或 `all`。若未指定，aspc 只會設定 Claude Code。
- **`deny`**：一條權限規則，每次工具呼叫前都會檢查。
- **`layer`**：一組檔案以及套用於它們的規則。在這裡，`ui` 不能從其他層 import 任何東西，而 `features` 可以 import `ui`，但不能 import `axios`。
- **`guide`**：給代理閱讀的建議，不會被檢查。
- **`on write` / `on turn_end`**：每次編輯後，代理都會得知檔案違反了哪些規則；如果還有任何檢查失敗，它第一次嘗試結束回合時會被退回去修正。

執行一次檢查，看看專案目前的狀況：

```sh
aspc check
```

`aspc explain` 會列出每個關鍵字，[LANGUAGE.md](LANGUAGE.md) 則涵蓋整個語言。[EXAMPLES.md](EXAMPLES.md) 中有較大的規格可供參考複製。

<a id="3-existing-project-record-todays-breaks"></a>
## 3. 既有專案？先記錄目前的違規

如果 `aspc check` 回報了你今天無法修正的違規，就把它們記錄下來，這樣只有新的違規才會擋下代理：

```sh
aspc baseline
```

已修正的項目可以用 `aspc baseline --prune` 移除。

<a id="4-run-aspc-init"></a>
## 4. 執行 `aspc init`

```sh
aspc init
```

以上面的規格為例，它會印出：

```
updated .claude/settings.json
updated .aspc/hook.sh
updated .codex/hooks.json
updated AGENTS.md
updated CLAUDE.md
updated .git/hooks/pre-commit
```

| 檔案 | 用途 |
|---|---|
| `AGENTS.md` | 一個包含規則的區塊，供代理閱讀。檔案中你自己寫的內容會保留。 |
| `CLAUDE.md` | 一行 `@AGENTS.md`，讓 Claude Code 載入那個區塊。 |
| `.claude/settings.json` | Claude Code 的 hook 與權限。 |
| `.codex/hooks.json` | Codex 的 hook。 |
| `.zcode/config.json` | Z Code 的 hook（`targets` 中有 `zcode` 時）。 |
| `.clinerules/hooks/` | Cline 的 hook 腳本（有 `cline` 時）。 |
| `.agents/hooks.json` | Antigravity 的 hook（有 `antigravity` 時）。 |
| `.opencode/plugins/aspc.js` | 一個 OpenCode 外掛（有 `opencode` 時）。 |
| `.aspc/hook.sh` | 每個工具的 hook 都會呼叫的腳本。 |
| `.git/hooks/pre-commit` | 每次 commit 前執行 `aspc check --no-cache`。 |

`aspc check` 也會保存 `.aspc/cache/`，也就是自上次執行以來沒有變更的檔案的結果。這個資料夾會讓 git 忽略它自己，可以放心刪除；`aspc check --no-cache` 不會使用它。快取看不到 git 忽略的檔案，所以如果某個 import 指向的被忽略檔案被你新增或刪除了，請刪除 `.aspc/cache/` 並重新執行 `aspc check`。單獨使用 `--no-cache` 會檢查所有檔案，但已保存的結果維持不變，所以下一次一般的 `aspc check` 仍可能重用它們。

### 已經有 AGENTS.md？

`aspc init` 只會寫入自己的區塊，也就是 `<!-- BEGIN ASPC -->` 與 `<!-- END ASPC -->` 之間的內容，檔案的其他部分都會保留。區塊的最後一行告訴代理：如果 `AGENTS.md` 或 `CLAUDE.md` 中的其他內容與 aspc 的規則不一致，就以 aspc 的規則為準。儲存庫以外的檔案（例如 `~/.codex/AGENTS.md`）永遠不會被更動。

如果想把所有內容集中在一處，可以把你自己寫的文字移進規格：

```sh
aspc adopt          # 顯示會移動哪些內容；不做任何變更
aspc adopt --write  # 實際移動
```

每個段落或清單項目都會變成 `repo.aspc` 結尾的一行 `guide:`，放在一行寫有其標題的註解下方。程式碼區塊、表格、HTML 與 `@file` 行會原封不動留在 `AGENTS.md` 中。`--write` 會先把 `AGENTS.md` 複製到 `.aspc/AGENTS.md.bak`，而且只有在規格能帶著新的 guide 正常載入之後，才會從 `AGENTS.md` 移除文字。完成後請讀一遍新加入的行：guide 只是建議，想要檢查的那一條可以改寫成規則。`adopt` 只會讀取根目錄的 `AGENTS.md`。

每次變更 `repo.aspc` 後，都要再執行一次 `aspc init`。不屬於 aspc 的 hook 設定會保留。

這些檔案請自己 commit。除非由人類設定 `ASPC_ARCHITECT=1`，否則 pre-commit hook 會擋下變更規格或 hook 設定的 commit：

```sh
ASPC_ARCHITECT=1 git add -A && ASPC_ARCHITECT=1 git commit -m "Set up aspc"
```

<a id="5-turn-the-hooks-on-in-each-tool"></a>
## 5. 在各個工具中啟用 hook

有些工具要你先允許一次，才會執行專案的 hook：

| 工具 | 要做的事 |
|---|---|
| Claude Code | 不需要做任何事。它啟動時會讀取 `.claude/settings.json`。 |
| Codex | 執行 `/hooks` 並信任專案的 hook。`aspc init` 變更 hook 後要再做一次。 |
| Z Code | Z Code 詢問時，選擇信任該專案。 |
| Cline | 在 Cline 的設定（Features）中啟用 hook。hook 需要 `sh`，所以在沒有 `sh` 的 Windows 上不會執行。 |
| Antigravity | 它的文件中沒有提到需要做什麼。如果它詢問，就核准這些 hook。 |
| OpenCode | 不需要做任何事。它啟動時會從 `.opencode/plugins/` 載入外掛。 |

如果工具原本就已開啟，請重新啟動它。

<a id="6-what-runs-automatically"></a>
## 6. 自動執行的項目

設定完成後，沒有人需要手動啟動 aspc：

| 時機 | 會發生什麼事 |
|---|---|
| 代理啟動時 | 它會讀取 `AGENTS.md` 中的規則。 |
| 每次工具呼叫前 | aspc 會檢查權限，並保護規格與 hook 設定不被編輯。`deny` 會擋下這次呼叫。 |
| 每次編輯後 | aspc 會檢查被編輯的檔案。有 `if check_fail: deny` 時，代理會立即收到被違反的規則及其修正方式；檔案沒問題時則什麼都不會收到。 |
| 回合結束時 | 有 `check` 時，代理會被送回去一次，修正仍然失敗的項目。在 Cline 中，這會在它嘗試完成任務時發生。 |
| 執行 `git commit` 時 | pre-commit hook 會執行 `aspc check`。 |
| 在 pull request 中 | `aspc diff` 會回報新的違規、新的例外與規格變更（見下文）。 |

`ask` 在每個工具中的運作方式都一樣：動作會等待你在工具自己的核准提示中回應。Claude Code、Z Code 與 Antigravity 由 hook 發出提示。對於 Codex 與 OpenCode，`init` 會把你的 `ask` 與 `deny` 規則複製到它們自己的權限設定中（`.codex/rules/aspc.rules` 以及 `opencode.json` 中的 `permissions` 清單），所以它們也會提示。Codex 會在你信任專案後讀取這些規則。如果你希望在這些工具中也由 aspc 自己詢問，請在 `config` 中加入 `native_asks: off`。

Cline 沒有權限設定，而且有少數詢問無法寫進權限設定（見 docs/LANGUAGE.md 中的「Other asks」〔其他詢問〕）。遇到這些情況時，代理會改為告訴你一組代碼：

```
Ask the user to run `aspc approve 75d00466` in their own terminal, then try
exactly the same action again.
```

在你的終端機中執行 `aspc approve 75d00466`，然後告訴代理可以繼續。這組代碼只適用於那一個動作、只能用一次，並在 15 分鐘內有效。

舉例來說，如果代理在 `src/features/cart.ts` 中寫了 `import axios from "axios"`，編輯後它會立刻收到：

```
aspc rules broken in `src/features/cart.ts`:
src/features/cart.ts:1 [features] !import axios -> use src/api/client instead
```

<a id="7-add-the-ci-gate"></a>
## 7. 加入 CI 關卡

代理可以用 `git commit --no-verify` 略過本機的 pre-commit hook。它無法略過的關卡，是 CI 中搭配分支保護的 `aspc diff`。

1. 把 `examples/github-actions-aspc.yml` 複製到 `.github/workflows/aspc.yml`。
2. 在儲存庫的分支保護設定中，把 `aspc diff` 檢查設為必要。
3. 把對 `*.aspc`、`.aspc/` 與 hook 設定的變更交給人類審查者，例如使用 CODEOWNERS。

該工作流程開頭的註解說明了它使用的兩個審查標籤。

<a id="8-changing-the-rules"></a>
## 8. 變更規則

代理無法編輯 `repo.aspc`、`.aspc/` 或 hook 設定，變更這些檔案的 commit 也會被擋下。若要自己變更，請設定 `ASPC_ARCHITECT=1`：

```sh
# edit repo.aspc, then:
aspc init
ASPC_ARCHITECT=1 git add -A && ASPC_ARCHITECT=1 git commit -m "Update aspc rules"
```

`aspc init` 可能會寫入新的設定檔（例如新增目標時的 `.codex/hooks.json`），也會從你已自 `targets:` 移除的工具中拿掉它的 hook。`git add -A` 也會把這些檔案加入暫存區，`git commit -a` 則會漏掉它們；如果你還有其他進行中的工作，請先檢查 `git status`。

<a id="tools-without-hooks"></a>
## 沒有 hook 的工具

任何會讀取 `AGENTS.md` 的代理都能取得這些規則。對於沒有 hook 的工具，`aspc mcp` 會啟動一個提供 `aspc_check`、`aspc_rules` 與 `aspc_explain` 的 MCP 伺服器，而 pre-commit hook 與 CI 依然適用。
