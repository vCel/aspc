<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/logo-dark.svg">
    <img alt="aspc" src="docs/assets/logo-light.svg" width="620">
  </picture>
</h1>

<p align="center">
  <a href="https://github.com/vCel/aspc/actions/workflows/rust.yml"><img alt="CI" src="https://github.com/vCel/aspc/actions/workflows/rust.yml/badge.svg"></a>
  <a href="LICENSE"><img alt="许可证：MIT" src="docs/assets/badge-license.svg"></a>
  <a href="Cargo.toml"><img alt="Rust 2024 版本" src="docs/assets/badge-rust.svg"></a>
  <a href="CHANGELOG.md"><img alt="版本 0.13.0" src="docs/assets/badge-version.svg"></a>
  <a href="docs/zh-CN/GETTING_STARTED.md"><img alt="支持 6 款编码工具" src="docs/assets/badge-agents.svg"></a>
</p>

<p align="center"><a href="README.md">English</a> · <a href="README.zh-CN.md">简体中文</a> · <a href="README.zh-TW.md">繁體中文</a> · <a href="README.ja.md">日本語</a> · <a href="README.es.md">Español</a> · <a href="README.pt-BR.md">Português (Brasil)</a></p>

*本文为译文，内容以[英文版本](README.md)为准，英文版本可能更新。*

aspc（Agent Spec）让编码智能体始终遵守你的架构。你只需在 `repo.aspc` 中写一次规则，aspc 就会对照这些规则检查每个文件，在智能体工作时把违规反馈给它，并在 CI 中为拉取请求把关。

<p align="center">
  <img alt="终端演示：aspc check 报告某个功能中的原生 button 和 fetch 调用，修复后检查通过" src="docs/assets/demo.svg" width="880">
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

有了这份规范，智能体一旦在功能代码中写下原生 `<button>`，编辑后就会立即收到 `!ast <button -> use ui/Button`；如果该文件在本轮结束时仍然违规，智能体就会被拦下。

<a id="what-it-does"></a>
## 功能

- **检查代码**：导入、JSX 标签、调用和模式（`import`、`!import`、`!ast`、`!regex`），哪些层可以使用哪些层（`uses`），函数和文件大小（`limit`），锁定的签名（`lock`）以及必需的测试（`test`）。JS、TS、TSX、Rust 和 Python 代码由 tree-sitter 解析。
- **在智能体工作时强制执行**：`aspc init` 为 Claude Code、Codex、Z Code、Cline、Antigravity 和 OpenCode 写入钩子（由 `targets:` 选择），因此每次编辑后和每轮结束时都会报告违规。同一份规范适用于所有这些工具。
- **让智能体上下文保持精简**：`aspc init` 把规则一次性写入 `AGENTS.md` 中的一个区块（并由 `CLAUDE.md` 链接）。代码遵守规则时，钩子不发送任何内容；`aspc explain <keyword>` 每次只解释一个关键字。
- **为拉取请求把关**：`aspc diff` 只报告新增的违规、新增的例外以及对规范的改动。
- **适配现有仓库**：`aspc baseline` 记录你现有的违规，只有新增的违规才会导致失败。
- **让例外清晰可见**：带 id 的规则可以用 `// aspc-allow <id>: reason` 放行单次违规，CI 会列出每一个新增的例外。
- **测试自身的规则**：规则下的 `fails:` 和 `passes:` 示例在每次加载规范时都会运行。

<a id="agentsmd-vs-aspc"></a>
## AGENTS.md 与 aspc 对比

同样的规则，两种写法（[完整示例](docs/zh-CN/EXAMPLES.md#1-a-layered-app)）：

<table>
<tr><th>普通 AGENTS.md</th><th>repo.aspc</th></tr>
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
<td valign="top">智能体读取规则，记得的话就会遵守。</td>
<td valign="top">智能体读取同样的规则，而且每次编辑都会被检查：违规会直接反馈给智能体，新增的违规会让 CI 失败。</td>
</tr>
</table>

<a id="how-it-works"></a>
## 工作原理

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/how-it-works-dark.svg">
    <img alt="aspc init 把 repo.aspc 转换为一个 AGENTS.md 区块、六款编码工具的钩子以及一个 pre-commit 钩子。智能体工作时，这些钩子会检查每次编辑；aspc diff 则在 CI 中检查拉取请求。" src="docs/assets/how-it-works-light.svg" width="900">
  </picture>
</p>

<a id="get-started"></a>
## 入门

[docs/zh-CN/GETTING_STARTED.md](docs/zh-CN/GETTING_STARTED.md) 依次介绍安装、编写第一份规范、为每款工具运行 `aspc init`，以及之后会自动运行的内容。

<a id="install"></a>
## 安装

aspc 是一个 Rust 程序。构建它需要 Rust 和一个 C 编译器（用于编译 tree-sitter 语法）。

```sh
cargo install --path .
```

<a id="quick-start"></a>
## 快速开始

```sh
aspc check                # check the repo against repo.aspc
aspc baseline             # in an existing repo: accept today's breaks
aspc init                 # write AGENTS.md, hook settings for each tool, pre-commit hook
aspc explain              # list keywords; `aspc explain uses` for one
aspc diff --base main     # in CI: fail on new breaks only
```

修改 `repo.aspc` 后，请重新运行 `aspc init`。如需设置 Claude Code 以外的工具，请把它们添加到 `config` 中：

```aspc
config:
  targets: claude, codex, opencode    # or: all
```
`examples/github-actions-aspc.yml` 是一个用于运行 `aspc diff` 的 GitHub Actions 工作流。

<a id="commands"></a>
## 命令

| 命令 | 作用 |
|---|---|
| `aspc check` | 对照层规则检查每个文件。 |
| `aspc diff --base <ref>` | 只报告自某个 git 引用以来新增的内容；用于 CI。 |
| `aspc baseline` | 记录当前的违规，只有新增的违规才会导致失败。`--prune` 删除已修复的条目。 |
| `aspc lock` | 批准当前的 `lock` 签名。 |
| `aspc compile` | 输出写入 `AGENTS.md` 的区块。 |
| `aspc init` | 写入智能体文件、设置、钩子和 pre-commit 钩子。 |
| `aspc adopt` | 把你自己写在 `AGENTS.md` 里的文字作为 `guide:` 行移进规范。加 `--write` 才会执行。 |
| `aspc hook <event>` | 运行 `on <event>` 块；由 `init` 写入的钩子调用。 |
| `aspc mcp` | 为没有钩子的智能体框架提供的 MCP 服务器。 |
| `aspc explain [keyword]` | 关于某个关键字的简短说明。 |

<a id="what-is-and-isnt-enforced"></a>
## 哪些会被强制执行，哪些不会

层规则、限制、权限以及 `deny`/`ask` 钩子会被强制执行。`guide`、`prompt` 和 `inject` 文本只是建议，由智能体自行选择是否遵守。本地 pre-commit 钩子可以用 `--no-verify` 跳过，因此智能体无法绕过的关卡是启用了分支保护的 CI 中的 `aspc diff`。

<a id="numbers"></a>
## 数据

测量环境：aspc 0.13.0 的 release 构建，运行在一台 4 核 2.1 GHz Intel Xeon、运行 Linux 的云主机上。脚本位于 [bench/](bench/)，你可以在自己的机器上重新运行。

**速度。** 用[示例 1](docs/zh-CN/EXAMPLES.md#1-a-layered-app) 中的规范（三个层、`uses`、一个导入允许列表、`!ast` 规则和函数限制）检查一个生成的 TypeScript 仓库，其中每 30 个 features 文件中有 1 个存在违规。每个时间都是多次运行的中位数，包含进程启动时间。

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/speed-dark.svg">
    <img alt="aspc check 在 300 个文件上耗时 31 ms，在 3,000 个文件上耗时 222 ms，在 10,000 个文件上耗时 683 ms。工具调用前的钩子分别耗时 3.5、4.5 和 7.5 ms；编辑后的钩子分别耗时 4.6、8.1 和 15.6 ms。" src="docs/assets/speed-light.svg" width="900">
  </picture>
</p>

| 仓库 | `aspc check`（整个仓库） | 工具调用前的钩子 | 编辑后的钩子 |
|---|---|---|---|
| 300 个文件，12k 行 | 31 ms | 3.5 ms | 4.6 ms |
| 3,000 个文件，123k 行 | 222 ms | 4.5 ms | 8.1 ms |
| 10,000 个文件，410k 行 | 683 ms | 7.5 ms | 15.6 ms |

`aspc check` 会把每个文件的结果记在 `.aspc/cache/` 中，所以当什么都没变或只变了一个文件时，它会读取文件，但只解析变化的部分：3,000 个文件耗时 12 ms 而不是 154 ms，10,000 个文件耗时 30 ms 而不是 490 ms。上表是使用 `--no-cache` 的结果。钩子在每次工具调用和编辑时都会运行，因此对于大多数仓库，它们的耗时保持在个位数毫秒。启动程序约需 2 ms。

**智能体始终读取的内容大小。** 把 [docs/zh-CN/EXAMPLES.md](docs/zh-CN/EXAMPLES.md) 中的规则写成普通 AGENTS.md，与 `aspc init` 写入 AGENTS.md 的区块进行对比：

| 示例 | 普通 AGENTS.md | aspc 区块 |
|---|---|---|
| 1. 分层应用 | 636 个字符，109 个单词 | 640 个字符，96 个单词 |
| 7. 桌面应用 | 1,489 个字符，242 个单词 | 1,301 个字符，174 个单词 |

因此，对于小型规范，始终加载的规则大小大致相同；对于较大的规范，则约小 13%。这些是字符数和单词数；没有运行分词器，而 token 数因模型而异。更大的节省来自智能体无需预先读取的内容：像示例 7 的 FFI 指南这样的说明，只有当智能体打开匹配的文件时才会加入；规则由钩子强制执行，而不是在文字中反复叙述。

**二进制文件。** `aspc` 的 release 构建为 8.6 MB，内置了 TypeScript、JavaScript、Python 和 Rust 的 tree-sitter 语法。它使用链接时优化构建，并去除了调试符号（见 Cargo.toml 中的 `[profile.release]`）。每种语法都是一个 Cargo feature，所以你可以去掉不用的语言：只保留 TypeScript 时为 6.7 MB，一个都不保留时为 3.7 MB。如果文件属于已去掉的语言，`check` 会失败，而不是不经检查就通过（见 [docs/zh-CN/GETTING_STARTED.md](docs/zh-CN/GETTING_STARTED.md)）。

<a id="docs"></a>
## 文档

- [docs/zh-CN/GETTING_STARTED.md](docs/zh-CN/GETTING_STARTED.md)：为你的智能体设置 aspc。
- [docs/zh-CN/LANGUAGE.md](docs/zh-CN/LANGUAGE.md)：完整的语言参考。
- [docs/zh-CN/EXAMPLES.md](docs/zh-CN/EXAMPLES.md)：完整示例，每个都与普通 AGENTS.md 进行对比。
- [CHANGELOG.md](CHANGELOG.md)：各版本的变更内容。
- [repo.aspc](repo.aspc)：一份更大的示例规范。

<a id="contributing"></a>
## 参与贡献

欢迎提交 issue 和拉取请求。关于如何构建、测试和提交改动，请参阅 [CONTRIBUTING.md](CONTRIBUTING.md)；关于我们如何协作，请参阅 [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md)。如需私下报告安全问题，请参阅 [SECURITY.md](SECURITY.md)。

<a id="license"></a>
## 许可证

aspc 基于 [MIT 许可证](LICENSE)发布。
