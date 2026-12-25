<p align="center"><a href="../GETTING_STARTED.md">English</a> · <a href="../zh-CN/GETTING_STARTED.md">简体中文</a> · <a href="../zh-TW/GETTING_STARTED.md">繁體中文</a> · <a href="../ja/GETTING_STARTED.md">日本語</a> · <a href="../es/GETTING_STARTED.md">Español</a> · <a href="../pt-BR/GETTING_STARTED.md">Português (Brasil)</a></p>

*本文为译文，内容以[英文版本](../GETTING_STARTED.md)为准，英文版本可能更新。*

<a id="getting-started-with-aspc"></a>
# aspc 入门

本指南将带你从零开始，让一个智能体在工作时自动接受检查。整个过程大约需要十分钟。

设置只需手动完成一次。此后，[自动运行的内容](#6-what-runs-automatically)中列出的一切都会自动进行，无需你或智能体做任何事。

<a id="1-install-aspc"></a>
## 1. 安装 aspc

aspc 是一个 Rust 程序。你需要 Rust（`cargo`）和一个 C 编译器，代码解析器需要用到它。

```sh
cargo install --git https://github.com/vCel/aspc
# or, from a copy of the repo:
cargo install --path .
```

aspc 能解析 TypeScript、JavaScript、Python 和 Rust。要让二进制文件更小，只编译你用到的语言。如果某条规则或 `limit functions` 需要解析一个被去掉的语言的文件，`check`、`diff` 和钩子会在该文件上失败，并告诉你要加哪个 feature，所以只去掉仓库里没有的语言：

```sh
cargo install --git https://github.com/vCel/aspc --no-default-features --features lang-ts
# features: lang-ts (TypeScript 和 TSX), lang-js, lang-python, lang-rust
```

`aspc --version` 会列出它包含的语言。

确认它在你的 `PATH` 中，因为每个钩子都会调用 `aspc`：

```sh
aspc --version
```

<a id="2-write-a-first-spec"></a>
## 2. 编写第一份规范

在项目根目录创建 `repo.aspc`。从小处着手：两个层、一条规则，以及两个用于发现偏离的钩子。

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

- **`targets`**：要设置的编码工具。可以使用 `claude`、`codex`、`zcode`、`cline`、`antigravity`、`opencode` 中的任意几个，或者 `all`。不设置时，aspc 只设置 Claude Code。
- **`deny`**：一条权限规则，在每次工具调用前检查。
- **`layer`**：一组文件及其规则。这里，`ui` 不能从其他层导入任何内容，`features` 可以导入 `ui`，但不能导入 `axios`。
- **`guide`**：供智能体阅读的建议，不会被检查。
- **`on write` / `on turn_end`**：每次编辑后，智能体都会得知该文件违反了哪些规则；如果还有检查失败，它第一次尝试结束本轮时会被退回去修复。

运行一次检查，看看项目目前的状况：

```sh
aspc check
```

`aspc explain` 会列出所有关键字，[LANGUAGE.md](LANGUAGE.md) 涵盖了整个语言。[EXAMPLES.md](EXAMPLES.md) 中有更大的规范可供参考复制。

<a id="3-existing-project-record-todays-breaks"></a>
## 3. 已有项目？记录当前的违规

如果 `aspc check` 报告了你今天无法修复的违规，就把它们记录下来，这样只有新增的违规才会拦下智能体：

```sh
aspc baseline
```

已修复的条目可以通过 `aspc baseline --prune` 移除。

<a id="4-run-aspc-init"></a>
## 4. 运行 `aspc init`

```sh
aspc init
```

对于上面的规范，它会输出：

```
updated .claude/settings.json
updated .aspc/hook.sh
updated .codex/hooks.json
updated AGENTS.md
updated CLAUDE.md
updated .git/hooks/pre-commit
```

| 文件 | 用途 |
|---|---|
| `AGENTS.md` | 包含规则的区块，供智能体阅读。你在该文件中自己写的内容会被保留。 |
| `CLAUDE.md` | 一行 `@AGENTS.md`，让 Claude Code 加载该区块。 |
| `.claude/settings.json` | Claude Code 的钩子和权限。 |
| `.codex/hooks.json` | Codex 的钩子。 |
| `.zcode/config.json` | Z Code 的钩子（`targets` 中包含 `zcode` 时）。 |
| `.clinerules/hooks/` | Cline 的钩子脚本（包含 `cline` 时）。 |
| `.agents/hooks.json` | Antigravity 的钩子（包含 `antigravity` 时）。 |
| `.opencode/plugins/aspc.js` | 一个 OpenCode 插件（包含 `opencode` 时）。 |
| `.aspc/hook.sh` | 每款工具的钩子都会调用的脚本。 |
| `.git/hooks/pre-commit` | 每次提交前运行 `aspc check --no-cache`。 |

`aspc check` 还会保存 `.aspc/cache/`，即自上次运行以来没有变化的文件的结果。这个文件夹会让 git 忽略它自己，可以放心删除；`aspc check --no-cache` 不使用它。缓存看不到 git 忽略的文件，所以如果某个 import 指向的被忽略文件被你添加或删除了，请删除 `.aspc/cache/` 并重新运行 `aspc check`。单独使用 `--no-cache` 会检查所有文件，但保存的结果保持不变，因此下一次普通的 `aspc check` 仍可能复用它们。

### 已经有 AGENTS.md？

`aspc init` 只写入它自己的区块，即 `<!-- BEGIN ASPC -->` 和 `<!-- END ASPC -->` 之间的内容，文件的其余部分保持不变。区块最后一行告诉智能体：如果 `AGENTS.md` 或 `CLAUDE.md` 中的其他内容与 aspc 的规则不一致，就以 aspc 的规则为准。仓库之外的文件（例如 `~/.codex/AGENTS.md`）永远不会被修改。

如果想把所有内容集中在一处，可以把你自己写的文字移进规范：

```sh
aspc adopt          # 显示将会移动的内容；不做任何修改
aspc adopt --write  # 执行移动
```

每个段落或列表项都会变成 `repo.aspc` 末尾的一行 `guide:`，放在一条写有其标题的注释下面。代码块、表格、HTML 和 `@file` 行会原样留在 `AGENTS.md` 中。`--write` 会先把 `AGENTS.md` 复制到 `.aspc/AGENTS.md.bak`，并且只有在规范能带着新的 guide 正常加载之后，才会从 `AGENTS.md` 中移除文字。完成后请读一遍新加的行：guide 只是建议，想要检查的那条可以改写成规则。`adopt` 只读取仓库根目录下的 `AGENTS.md`。

每次修改 `repo.aspc` 后，都要重新运行 `aspc init`。不属于 aspc 的钩子设置会被保留。

请自己提交这些文件。pre-commit 钩子会阻止修改规范或钩子设置的提交，除非由人设置 `ASPC_ARCHITECT=1`：

```sh
ASPC_ARCHITECT=1 git add -A && ASPC_ARCHITECT=1 git commit -m "Set up aspc"
```

<a id="5-turn-the-hooks-on-in-each-tool"></a>
## 5. 在每款工具中启用钩子

有些工具只有在你允许一次之后才会运行项目钩子：

| 工具 | 操作 |
|---|---|
| Claude Code | 无需操作。它在启动时读取 `.claude/settings.json`。 |
| Codex | 运行 `/hooks` 并信任项目的钩子。`aspc init` 修改钩子后需要再操作一次。 |
| Z Code | 在 Z Code 询问时信任该项目。 |
| Cline | 在 Cline 的设置（Features）中启用钩子。钩子需要 `sh`，因此在没有 `sh` 的 Windows 上不会运行。 |
| Antigravity | 其文档中没有提到需要做任何操作。如果它询问，请批准这些钩子。 |
| OpenCode | 无需操作。它在启动时从 `.opencode/plugins/` 加载插件。 |

如果工具已经打开，请重启它。

<a id="6-what-runs-automatically"></a>
## 6. 自动运行的内容

设置完成后，不需要任何人手动启动 aspc：

| 时机 | 发生什么 |
|---|---|
| 智能体启动时 | 它读取 `AGENTS.md` 中的规则。 |
| 每次工具调用前 | aspc 检查权限，并保护规范和钩子设置不被编辑。`deny` 会阻止这次调用。 |
| 每次编辑后 | aspc 检查被编辑的文件。配置了 `if check_fail: deny` 时，智能体会立即收到被违反的规则及其修复方法；文件没有问题时则什么也不会收到。 |
| 一轮结束时 | 配置了 `check` 时，智能体会被退回一次，去修复仍然失败的内容。在 Cline 中，这发生在它尝试完成任务时。 |
| 执行 `git commit` 时 | pre-commit 钩子运行 `aspc check`。 |
| 在拉取请求中 | `aspc diff` 报告新增的违规、新增的例外和规范改动（见下文）。 |

`ask` 在所有工具中的效果都一样：操作会在工具自己的审批提示中等待你确认。Claude Code、Z Code 和 Antigravity 由钩子发出提示。对于 Codex 和 OpenCode，`init` 会把你的 `ask` 和 `deny` 规则复制到它们自己的权限设置中（`.codex/rules/aspc.rules` 以及 `opencode.json` 中的 `permissions` 列表），因此它们也会发出提示。Codex 在你信任项目后才会读取这些规则。如果你希望在这些工具中也由 aspc 自己询问，请在 `config` 中添加 `native_asks: off`。

Cline 没有权限设置，而且少数询问无法写入任何权限设置（参见 docs/zh-CN/LANGUAGE.md 中的“其他询问”）。对于这些情况，智能体会转而告诉你一个代码：

```
Ask the user to run `aspc approve 75d00466` in their own terminal, then try
exactly the same action again.
```

在你的终端中运行 `aspc approve 75d00466`，然后告诉智能体继续。该代码只对这一个操作有效，只能使用一次，有效期 15 分钟。

例如，如果智能体在 `src/features/cart.ts` 中写入 `import axios from "axios"`，编辑后它会立即收到：

```
aspc rules broken in `src/features/cart.ts`:
src/features/cart.ts:1 [features] !import axios -> use src/api/client instead
```

<a id="7-add-the-ci-gate"></a>
## 7. 添加 CI 门禁

智能体可以用 `git commit --no-verify` 跳过本地 pre-commit 钩子。它无法跳过的门禁是启用了分支保护的 CI 中的 `aspc diff`。

1. 把 `examples/github-actions-aspc.yml` 复制到 `.github/workflows/aspc.yml`。
2. 在仓库的分支保护设置中，把 `aspc diff` 检查设为必需。
3. 把对 `*.aspc`、`.aspc/` 和钩子设置的改动交给人工审阅者，例如使用 CODEOWNERS。

该工作流顶部的注释解释了它使用的两个审阅标签。

<a id="8-changing-the-rules"></a>
## 8. 修改规则

智能体不能编辑 `repo.aspc`、`.aspc/` 或钩子设置，修改它们的提交也会被阻止。要自己修改，请设置 `ASPC_ARCHITECT=1`：

```sh
# edit repo.aspc, then:
aspc init
ASPC_ARCHITECT=1 git add -A && ASPC_ARCHITECT=1 git commit -m "Update aspc rules"
```

`aspc init` 可能会写入新的设置文件（例如添加目标工具时写入 `.codex/hooks.json`），也会从你已从 `targets:` 中移除的工具里撤下它的钩子。`git add -A` 会把这些文件一并暂存，而 `git commit -a` 会漏掉它们；如果你还有其他正在进行的工作，请先检查 `git status`。

<a id="tools-without-hooks"></a>
## 没有钩子的工具

任何读取 `AGENTS.md` 的智能体都能获得这些规则。对于没有钩子的工具，`aspc mcp` 会启动一个提供 `aspc_check`、`aspc_rules` 和 `aspc_explain` 的 MCP 服务器，pre-commit 钩子和 CI 依然有效。
