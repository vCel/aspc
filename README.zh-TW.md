<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/logo-dark.svg">
    <img alt="aspc" src="docs/assets/logo-light.svg" width="620">
  </picture>
</h1>

<p align="center">
  <a href="https://github.com/vCel/aspc/actions/workflows/rust.yml"><img alt="CI" src="https://github.com/vCel/aspc/actions/workflows/rust.yml/badge.svg"></a>
  <a href="LICENSE"><img alt="授權條款：MIT" src="docs/assets/badge-license.svg"></a>
  <a href="Cargo.toml"><img alt="Rust 2024 版" src="docs/assets/badge-rust.svg"></a>
  <a href="CHANGELOG.md"><img alt="版本 0.13.0" src="docs/assets/badge-version.svg"></a>
  <a href="docs/zh-TW/GETTING_STARTED.md"><img alt="支援 6 種程式開發工具" src="docs/assets/badge-agents.svg"></a>
</p>

<p align="center"><a href="README.md">English</a> · <a href="README.zh-CN.md">简体中文</a> · <a href="README.zh-TW.md">繁體中文</a> · <a href="README.ja.md">日本語</a> · <a href="README.es.md">Español</a> · <a href="README.pt-BR.md">Português (Brasil)</a></p>

*本文件為翻譯版本，內容以[英文版](README.md)為準，英文版也可能較新。*

aspc（Agent Spec）讓程式開發代理守在你的架構之內。你只要在 `repo.aspc` 裡把規則寫一次，aspc 就會拿這些規則檢查每個檔案，在代理工作時把違規即時回饋給它，並在 CI 中把關 pull request。

<p align="center">
  <img alt="終端機示範：aspc check 回報某個功能中出現原生按鈕與 fetch 呼叫，修正後便通過檢查" src="docs/assets/demo.svg" width="880">
</p>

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

有了這份規格，代理只要在功能裡寫出原生的 `<button>`，編輯完成後馬上就會收到 `!ast <button -> use ui/Button`；如果到回合結束時檔案仍然違規，代理就會被擋下。

<a id="what-it-does"></a>
## 功能

- **檢查程式碼**：import、JSX 標籤、呼叫與模式（`import`、`!import`、`!ast`、`!regex`），哪些層可以使用哪些層（`uses`），函式與檔案大小（`limit`），鎖定的簽章（`lock`），以及必須存在的測試（`test`）。JS、TS、TSX、Rust 與 Python 的程式碼都以 tree-sitter 剖析。
- **在代理工作時強制執行**：`aspc init` 會為 Claude Code、Codex、Z Code、Cline、Antigravity 與 OpenCode 寫入 hook（由 `targets:` 選擇要設定哪些），因此每次編輯後與每個回合結束時都會回報違規。同一份規格在這些工具中都能使用。
- **讓代理的上下文保持精簡**：`aspc init` 會把規則一次寫進 `AGENTS.md` 中的一個區塊（並從 `CLAUDE.md` 連結過去）。只要程式碼符合規則，hook 就什麼都不送；`aspc explain <keyword>` 則一次只說明一個關鍵字。
- **把關 pull request**：`aspc diff` 只回報新的違規、新的例外，以及規格的變更。
- **適用於既有的儲存庫**：`aspc baseline` 會記錄你現有的違規，之後只有新的違規才會失敗。
- **讓例外一目了然**：有 id 的規則可以用 `// aspc-allow <id>: reason` 允許單次違規，而 CI 會列出每一個新的例外。
- **測試自己的規則**：寫在規則底下的 `fails:` 與 `passes:` 範例，每次載入規格時都會執行。

<a id="agentsmd-vs-aspc"></a>
## AGENTS.md 與 aspc 的比較

同樣的規則，兩種寫法（[完整範例](docs/zh-TW/EXAMPLES.md#1-a-layered-app)）：

<table>
<tr><th>單純的 AGENTS.md</th><th>repo.aspc</th></tr>
<tr>
<td valign="top">

```md
- src/ui must not import from features
  or app.
- src/features may import from src/ui only.
- In features, never use a raw <button>;
  use the components in src/ui.
- In features, never call fetch() directly;
  use the api client in src/app/api.ts.
- Before finishing, make sure none of
  these rules are broken.
```

</td>
<td valign="top">

```aspc
layer ui src/ui/**:
  uses none
layer features src/features/**:
  uses ui
  !ast <button -> ui/Button
  !ast fetch( -> "use src/app/api.ts"
on write:
  if check_fail:
    deny
on turn_end:
  check
```

</td>
</tr>
<tr>
<td valign="top">代理會讀這些規則，有記得的話就會遵守。</td>
<td valign="top">代理讀的是同樣的規則，但每次編輯都會受到檢查：違規會直接回饋給代理，新的違規會讓 CI 失敗。</td>
</tr>
</table>

<a id="how-it-works"></a>
## 運作方式

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/how-it-works-dark.svg">
    <img alt="aspc init 把 repo.aspc 轉成 AGENTS.md 中的一個區塊、六種程式開發工具的 hook，以及一個 pre-commit hook。代理工作時，hook 會檢查每次編輯；在 CI 中，aspc diff 會檢查 pull request。" src="docs/assets/how-it-works-light.svg" width="900">
  </picture>
</p>

<a id="get-started"></a>
## 開始使用

[docs/zh-TW/GETTING_STARTED.md](docs/zh-TW/GETTING_STARTED.md) 會一步步帶你完成安裝、撰寫第一份規格、為每個工具執行 `aspc init`，並說明之後有哪些事會自動執行。

<a id="install"></a>
## 安裝

aspc 是一個 Rust 程式。建置時需要 Rust 與 C 編譯器（用於 tree-sitter 文法）。

```sh
cargo install --path .
```

<a id="quick-start"></a>
## 快速上手

```sh
aspc check                # check the repo against repo.aspc
aspc baseline             # in an existing repo: accept today's breaks
aspc init                 # write AGENTS.md, hook settings for each tool, pre-commit hook
aspc explain              # list keywords; `aspc explain uses` for one
aspc diff --base main     # in CI: fail on new breaks only
```

變更 `repo.aspc` 之後，請再執行一次 `aspc init`。若要設定 Claude Code 以外的工具，請把它們加到 `config`：

```aspc
config:
  targets: claude, codex, opencode    # or: all
```
`examples/github-actions-aspc.yml` 是一個用於 `aspc diff` 的 GitHub Actions 工作流程。

<a id="commands"></a>
## 指令

| 指令 | 用途 |
|---|---|
| `aspc check` | 依照各層規則檢查每個檔案。 |
| `aspc diff --base <ref>` | 只回報自某個 git ref 以來新增的問題；供 CI 使用。 |
| `aspc baseline` | 記錄目前的違規，之後只有新的違規才會失敗。`--prune` 會移除已修正的項目。 |
| `aspc lock` | 核准目前的 `lock` 簽章。 |
| `aspc compile` | 印出要寫進 `AGENTS.md` 的區塊。 |
| `aspc init` | 寫入代理檔案、設定、hook 與 pre-commit hook。 |
| `aspc adopt` | 把你自己寫在 `AGENTS.md` 的文字以 `guide:` 行移進規格。加上 `--write` 才會執行。 |
| `aspc hook <event>` | 執行 `on <event>` 區塊；由 `init` 寫入的 hook 呼叫。 |
| `aspc mcp` | 給沒有 hook 的執行框架使用的 MCP 伺服器。 |
| `aspc explain [keyword]` | 某個關鍵字的簡短說明。 |

<a id="what-is-and-isnt-enforced"></a>
## 哪些會強制執行、哪些不會

層規則、限制、權限，以及 `deny`/`ask` hook 都會強制執行。`guide`、`prompt` 與 `inject` 的文字則是建議，由代理自行選擇是否遵守。本機的 pre-commit hook 可以用 `--no-verify` 略過，所以代理無法繞過的關卡，是 CI 中搭配分支保護的 `aspc diff`。

<a id="numbers"></a>
## 數據

測量環境為 aspc 0.13.0 的 release 建置，執行於一台 4 核心、2.1 GHz Intel Xeon、執行 Linux 的雲端機器。腳本放在 [bench/](bench/)，你可以在自己的機器上重新執行。

**速度。** 以一個自動產生的 TypeScript 儲存庫，對照[範例 1](docs/zh-TW/EXAMPLES.md#1-a-layered-app) 的規格進行檢查（三個層、`uses`、一份 import 允許清單、`!ast` 規則與函式限制），每 30 個 features 檔案中有一個違規。每個時間都是多次執行的中位數，包含程序啟動時間。

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/speed-dark.svg">
    <img alt="aspc check 處理 300 個檔案需 31 ms，3,000 個需 222 ms，10,000 個需 683 ms。工具呼叫前的 hook 需 3.5、4.5 與 7.5 ms；編輯後的 hook 需 4.6、8.1 與 15.6 ms。" src="docs/assets/speed-light.svg" width="900">
  </picture>
</p>

| 儲存庫 | `aspc check`（整個儲存庫） | 工具呼叫前的 hook | 編輯後的 hook |
|---|---|---|---|
| 300 個檔案，12k 行 | 31 ms | 3.5 ms | 4.6 ms |
| 3,000 個檔案，123k 行 | 222 ms | 4.5 ms | 8.1 ms |
| 10,000 個檔案，410k 行 | 683 ms | 7.5 ms | 15.6 ms |

`aspc check` 會把每個檔案的結果記在 `.aspc/cache/` 中，所以在什麼都沒變或只變了一個檔案時，它會讀取檔案，但只解析有變的部分：3,000 個檔案只要 12 ms 而不是 154 ms，10,000 個檔案只要 30 ms 而不是 490 ms。上表是使用 `--no-cache` 的結果。hook 會在每次工具呼叫與編輯時執行，因此在大多數儲存庫中都維持在個位數毫秒。啟動程式約需 2 ms。

**代理每次都會讀到的內容大小。** 把 [docs/zh-TW/EXAMPLES.md](docs/zh-TW/EXAMPLES.md) 中的規則寫成單純的 AGENTS.md，與 `aspc init` 寫進 AGENTS.md 的區塊相比：

| 範例 | 單純的 AGENTS.md | aspc 區塊 |
|---|---|---|
| 1. 分層的應用程式 | 636 個字元，109 個詞 | 640 個字元，96 個詞 |
| 7. 桌面應用程式 | 1,489 個字元，242 個詞 | 1,301 個字元，174 個詞 |

所以，對小型規格來說，一律會載入的規則大小差不多；對較大的規格則約小 13%。這些是字元數與詞數；沒有實際跑過分詞器（tokenizer），而 token 數會因模型而異。更大的節省在於代理不必一開始就讀的內容：像範例 7 的 FFI 指南這類說明，只有在代理開啟相符的檔案時才會加入，而規則是由 hook 強制執行，不必在文字中一再重複。

**執行檔。** `aspc` 的 release 建置為 8.6 MB，內建 TypeScript、JavaScript、Python 與 Rust 的 tree-sitter 文法。它以連結時最佳化建置，並移除了除錯符號（見 Cargo.toml 中的 `[profile.release]`）。每種文法都是一個 Cargo feature，所以你可以拿掉不用的語言：只保留 TypeScript 時為 6.7 MB，全部拿掉時為 3.7 MB。如果檔案屬於已拿掉的語言，`check` 會失敗，而不是未經檢查就通過（見 [docs/zh-TW/GETTING_STARTED.md](docs/zh-TW/GETTING_STARTED.md)）。

<a id="docs"></a>
## 文件

- [docs/zh-TW/GETTING_STARTED.md](docs/zh-TW/GETTING_STARTED.md)：為你的代理設定 aspc。
- [docs/zh-TW/LANGUAGE.md](docs/zh-TW/LANGUAGE.md)：完整的語言參考。
- [docs/zh-TW/EXAMPLES.md](docs/zh-TW/EXAMPLES.md)：實作範例，每個都與單純的 AGENTS.md 做比較。
- [CHANGELOG.md](CHANGELOG.md)：各版本的變更內容。
- [repo.aspc](repo.aspc)：一份較大的範例規格。

<a id="contributing"></a>
## 參與貢獻

歡迎提出 issue 與 pull request。如何建置、測試與送出變更，請參閱 [CONTRIBUTING.md](CONTRIBUTING.md)；我們如何一起合作，請參閱 [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md)。若要私下回報安全性問題，請參閱 [SECURITY.md](SECURITY.md)。

<a id="license"></a>
## 授權條款

aspc 以 [MIT 授權條款](LICENSE)釋出。
