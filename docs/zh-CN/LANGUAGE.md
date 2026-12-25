<p align="center"><a href="../LANGUAGE.md">English</a> · <a href="../zh-CN/LANGUAGE.md">简体中文</a> · <a href="../zh-TW/LANGUAGE.md">繁體中文</a> · <a href="../ja/LANGUAGE.md">日本語</a> · <a href="../es/LANGUAGE.md">Español</a> · <a href="../pt-BR/LANGUAGE.md">Português (Brasil)</a></p>

*本文为译文，内容以[英文版本](../LANGUAGE.md)为准，英文版本可能更新。*

<a id="the-aspc-language-v013"></a>
# aspc 语言（v0.13）

aspc 读取一个规范文件 `repo.aspc`，并把它转换为三样东西：

- **检查**：由 `aspc check`、`aspc diff`、git pre-commit 钩子和智能体钩子针对你的代码运行。
- **智能体上下文**：层规则和指南，写入 `AGENTS.md` 中的一个区块（并由 `CLAUDE.md` 链接）。
- **框架设置**：`.claude/settings.json` 中的权限和钩子，以及当 `targets:` 中列出时为 Codex、Z Code、Cline、Antigravity 和 OpenCode 生成的钩子（第 9 节）。

智能体永远不需要阅读 `repo.aspc`。它读取 `AGENTS.md` 中编译好的区块，遇到不理解的关键字时，可以运行 `aspc explain <keyword>` 查看简短说明。

目录：

1. [文件基础](#1-file-basics)
2. [config](#2-config)
3. [cmds](#3-cmds)
4. [use 与 load](#4-use-and-load)
5. [guide](#5-guide)
6. [layer](#6-layer)
7. [层规则](#7-layer-rules)
8. [limit](#8-limit)
9. [on：钩子](#9-on-hooks)
10. [条件](#10-conditions)
11. [动作](#11-actions)
12. [rule：可复用逻辑](#12-rule-reusable-logic)
13. [智能体与技能](#13-agents-and-skills)
14. [嵌套规范](#14-nested-specs)
15. [内置保护](#15-built-in-protection)
16. [命令](#16-commands)
17. [哪些会被强制执行](#17-what-gets-enforced)
18. [推荐设置](#18-recommended-setup)
19. [基线](#19-baseline)
20. [规则 id 与例外](#20-rule-ids-and-exceptions)
21. [规则自测](#21-rule-self-tests)

---

<a id="1-file-basics"></a>
## 1. 文件基础

- 每行一条语句。以 `:` 结尾的行开启一个块，块的内容缩进写在它的下方。只能使用空格；任何一致的缩进都可以。
- `#` 开始一条注释，引号内除外。
- 列表用逗号分隔：`allow: Read, Grep, Glob`。
- 当某一项包含逗号、`#`、`:`、`->`、空格，或以 `not ` 开头时，用 `"..."` 或 `'...'` 把它括起来。
- glob 使用 `*`（一个路径段）、`**`（任意深度）和 `{a,b}`。它们相对于仓库根目录（或相对于嵌套规范所在的文件夹，见第 14 节）。
- 规则后的 `-> fix` 告诉智能体应该改用什么做法。每次违反该规则时，它都会随违规信息一起打印。

顶层语句：`config:`、`cmds:`、`use`、`load`、`guide:`、`layer`、`rule`、`on`。顶层的其他任何内容都是错误。

<a id="2-config"></a>
## 2. config

智能体框架（harness）的设置。由 `aspc init` 写入 `.claude/settings.json`（以及其他工具的钩子设置）。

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

| 键 | 含义 |
|---|---|
| `model` | 框架应使用的模型。 |
| `allow`、`ask`、`deny` | Claude Code 格式的权限规则，例如 `Bash(npm install:*)` 或 `Read(**/.env*)`。`ask` 和 `deny` 也由 aspc 自己的 `pre_tool` 钩子强制执行。 |
| `mcp` | 要启用的 `.mcp.json` 中的 MCP 服务器。 |
| `hooks` | 为哪些事件注册钩子。默认：每个有 `on` 块的事件。 |
| `agents` | 即使 `.claude/agents/` 中没有对应文件，也视为可用的子智能体。 |
| `missing_agent` | 智能体不可用时 `agent.x` 的行为：`self`（由智能体自己完成，默认）、`warn`（跳过并发出警告）或 `error`（阻止）。 |
| `skills` | 即使没有 `SKILL.md`，也视为可用的技能。 |
| `missing_skill` | 与 `missing_agent` 相同，用于 `skill.x`。 |
| `targets` | `aspc init` 为其设置钩子的编码工具：`claude`、`codex`、`zcode`、`cline`、`antigravity`、`opencode` 或 `all`。默认：`claude`。参见[编码工具](#coding-tools)。 |
| `native_asks` | `on`（默认）：Codex 和 OpenCode 用自己的提示处理 `ask` 规则。`off`：在每款工具中都由 aspc 自己通过 `aspc approve` 询问。参见[编码工具](#coding-tools)。 |

未知的键是错误。`max_turns` 会被接受但会被忽略（已在 0.3.1 中移除）。

<a id="3-cmds"></a>
## 3. cmds

命名的 shell 命令，供钩子中的 `run` 使用。

```aspc
cmds:
  test: npm test
  lint: "npx eslint --max-warnings 0 ."
```

`run test` 会运行 `npm test`。如果 `run` 后面的名称不在这里，就把这段文本当作命令运行。

<a id="4-use-and-load"></a>
## 4. use 与 load

<a id="use"></a>
### use

`use <target> as <alias>` 为某个东西取一个简短的名字。其效果取决于目标：

| 目标 | 效果 |
|---|---|
| glob，例如 `packages/ui/src/primitives/**` | 该 glob 的别名。可用于层头部和条件中（`layer primitives primitives:`、`if path in primitives:`）。 |
| `.aspc` 文件 | 导入该规范。它的层、别名和片段会被重命名为 `<alias>.<name>`；它的钩子和规则按原样加入。 |
| 其他任何文件 | 一个文本片段，供钩子中的 `inject <alias>` 使用。 |

```aspc
use packages/ui/src/primitives/** as primitives
```

<a id="load-top-level"></a>
### load（顶层）

`load <names> from <file.aspc>` 只从另一份规范中复制指定的层、别名、片段或规则，并且不重命名它们。

```text
load primitives, classify from shared/base.aspc
```

<a id="load-in-a-hook"></a>
### load（在钩子中）

在 `on` 块中使用 `load <file.aspc>` 或 `load <names> from <file.aspc>` 是惰性的：另一份规范会在加载规范时被读取，但它的规则只在该钩子运行时才会传达给智能体。参见第 11 节。

<a id="5-guide"></a>
## 5. guide

给智能体的建议。不会有任何检查。

```aspc
guide: "Write clear commit messages that say why, not just what."
layer features src/features/**:
  guide: "Keep components small and named for what they show."
```

顶层的 guide 适用于整个仓库；层内的 guide 适用于该层的文件。两者都会被复制到 `AGENTS.md` 区块中，因此智能体在每个会话开始时都会读到它们。如果某条提醒只在特定时刻才重要，请改用钩子中的 `prompt`。

`aspc adopt` 可以把 `AGENTS.md` 中已有的文字转换成 guide。

<a id="6-layer"></a>
## 6. layer

层是一组命名的文件。缩进在它下方的规则只适用于这些文件。

```aspc
use packages/ui/src/primitives/** as primitives
layer features packages/ui/src/features/**, not **/*.test.ts:
  uses primitives
layer primitives primitives, not **/*.test.ts:
  uses none
```

- 头部的格式是 `layer <name> <globs>:`。glob 可以是来自 `use` 的别名。
- `not <glob>` 用于排除文件。
- 一个文件可以属于多个层；所有匹配层的规则都会生效。

<a id="7-layer-rules"></a>
## 7. 层规则

每条规则是层内的一行，可以选择以 `-> fix` 结尾，也可以选择以 `as <id>` 结尾，以便人可以放行单次违规（参见[规则 id 与例外](#20-rule-ids-and-exceptions)）。

<a id="uses"></a>
### uses

该层的文件可以从哪些其他层导入。

```aspc
layer app src/app/**:
  uses features, ui
layer features src/features/**:
  uses ui
layer ui src/ui/**:
  uses none
```

- 一个层总是可以导入它自己的文件以及不属于任何层的文件。
- 如果某个层同时也包含发起导入的文件，那么它就是双方共有的区域，而不算“其他层”。因此，像 `layer secrets **/*.ts` 这样的兜底层永远不会让 `uses` 标记某个导入；只有该文件所在的其他层才算数。
- `uses none` 表示不允许任何其他层。
- 每个名称都必须是真实存在的层，并且层之间不能循环依赖（`a uses b`、`b uses a` 会在加载规范时报错）。
- aspc 会沿着每个导入找到它指向的文件：JS/TS 中的相对导入、`index` 文件和 tsconfig `paths`；Rust 中的 `crate::`、`self::` 和 `super::`；Python 中的相对导入和你自己的包。无法解析的导入（tsconfig `extends`、按名称引用的 workspace 包、Rust `#[path]`）会被跳过，而不是去猜测。

<a id="import-allowlist"></a>
### import（允许列表）

该层的文件唯一可以导入的模块。

```aspc
layer primitives src/primitives/**:
  import solid-js, @kobalte/core, ./, ../ -> "ask before adding a dependency"
```

- `react` 允许 `react` 及其下的任何内容（`react/jsx-runtime`），但不允许 `react-dom` 或 `not-react`。
- `./` 和 `../` 允许相对导入。
- 可以使用 glob：`@kobalte/*`。
- 名称没有直接写出的导入（`import(name)`）会被报告为 `import <dynamic>`。

<a id="import-blocklist"></a>
### !import（阻止列表）

该层的文件不能导入的模块。匹配方式与 `import` 相同。

```aspc
layer features src/features/**:
  !import @kobalte/core, motion -> primitives/*
```

<a id="ast"></a>
### !ast

该层的文件不能包含的代码。aspc 会解析 JS、TS、TSX、Rust 和 Python，因此注释和字符串永远不会被匹配。

```aspc
layer features src/features/**:
  !ast <button, <dialog -> ui/Button
  !ast fetch(, document.cookie -> api/client
layer core src/**/*.rs:
  !ast dbg! -> "use tracing"
```

| 模式 | 匹配 |
|---|---|
| `<button` | 名为 `button` 的 JSX 元素。 |
| `fetch(` | 对 `fetch` 的调用。 |
| `dbg!` | Rust 宏调用。 |
| `document.cookie` | 代码中的该名称或成员访问。 |
| 其他任何内容 | 对该行进行纯文本匹配。 |

aspc 无法解析的文件（`.vue`、`.svelte`，或存在语法错误的文件）使用纯文本匹配。

<a id="regex"></a>
### !regex

该层的文件不能包含的文本，以正则表达式逐行匹配。用于不属于代码结构的内容。

```aspc
layer features src/features/**:
  !regex "#[0-9a-fA-F]{3,8}" -> tokens.css
```

不加引号的模式是一个完整的正则表达式，可以包含引号，例如 `key\s*=\s*["']`。它的模式在第一个 ` ->` 处结束，所以包含 ` ->` 的正则表达式必须加引号。`->` 之后的引号照常使用。

<a id="lock"></a>
### lock

未经批准不得修改的签名。

```aspc
layer api src/api/**:
  lock "export function *", "export async function *"
```

`aspc lock` 把当前匹配的签名记录到 `.aspc/.lock` 中。此后，新增、修改或删除的签名都算违规，直到有人再次运行 `aspc lock`。只有人可以写入 `.aspc/`（第 15 节）。

<a id="test"></a>
### test

该层必须具有的测试文件。

```aspc
layer features src/features/**:
  test tests/features.test.ts
```

该文件必须存在。aspc 不会运行它；如需运行，请在钩子中使用 `run test`。

<a id="8-limit"></a>
## 8. limit

对层中函数或文件的大小限制。

```aspc
layer features src/features/**:
  limit functions:
    lines: 60 -> "split it into smaller functions"
    params: 5 -> "pass an options object instead"
  limit files:
    lines: 300
```

| 块 | 度量 |
|---|---|
| `limit functions:` | `lines`、`params`、`chars` |
| `limit files:` | `lines`、`chars` |

- `lines` 从第一行数到最后一行，包括注释和空行。
- `params` 不计入 `self`、`cls` 或 `this`。
- `chars` 统计的是字符而不是字节，因此每个日文字符只算一次。
- 函数包括 JS/TS、Rust 和 Python 中的方法和箭头函数。`.vue` 文件只受文件限制约束。

<a id="unless"></a>
### unless

针对整个块的例外。

```aspc
layer features src/features/**:
  limit functions unless name in render*, main or path in src/features/generated/**:
    lines: 40
  limit files unless path in **/generated/**:
    lines: 300
```

- `name in` 匹配函数名；`*` 匹配任意内容。仅适用于函数。
- `path in` 按 glob 匹配文件。
- 两者可以用 `or` 连接。

<a id="if--elif--else-by-file-type"></a>
### 按文件类型使用 if / elif / else

在一个块内为不同的文件类型设置不同的限制。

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

- `type in` 接受文件扩展名，带不带点均可，不区分大小写。
- `else` 涵盖上方未列出的所有类型，包括没有扩展名的文件。
- 对于函数，分支取决于函数所在的文件。
- 一个块要么全是普通的行，要么全是分支，不能混用。每个块只能有一个 `if`，并且每个分支至少要有一行。
- 只有当文件类型不重叠时，同一个度量才能在一个层中出现多次。在 `if type in ts` 和 `else` 下都写 `lines` 没有问题；在两个普通块中都写 `lines` 则是错误。

违规信息会注明分支：
`src/features/util.ts:1 [features] limit files lines 300 for ts (file is 412 lines)`。

<a id="9-on-hooks"></a>
## 9. on：钩子

`on <event>:` 在该事件发生时运行它的主体。主体由条件（第 10 节）和动作（第 11 节）组成。

```aspc
cmds:
  test: npm test
on write:
  if path in src/**:
    run test
on turn_end:
  check
```

| 事件 | 触发时机（Claude Code） |
|---|---|
| `pre_tool` | 任何工具运行之前（`PreToolUse`）。可以拒绝或询问。 |
| `read` | `Read` 之后（`PostToolUse`）。 |
| `write` | `Write`、`Edit`、`MultiEdit` 或 `NotebookEdit` 之后（`PostToolUse`）。 |
| `turn_end` | 智能体即将结束本轮时（`Stop`）。 |

其他任何事件名只能由你自己通过 `aspc hook <event>` 运行。

也可以使用单行形式：`on pre_tool if tool = Bash and "rm -rf" in cmd: deny`。

钩子只做你写下的事情。要在写入后检查被编辑的文件，请使用 `check_fail`、`check` 或 `load`（见下文）。

<a id="coding-tools"></a>
### 编码工具

同样的 `on` 块也会在其他编码工具中运行。`config` 中的 `targets:` 用于选择工具，`aspc init` 会写入每款工具的钩子设置：

```aspc
config:
  targets: claude, codex, zcode, cline, antigravity, opencode
```

| 工具 | `init` 写入 | `pre_tool` | `write` / `read` | `turn_end` |
|---|---|---|---|---|
| Claude Code | `.claude/settings.json` | 拒绝或询问 | 编辑后反馈 | 阻止结束本轮一次 |
| Codex | `.codex/hooks.json`、`.codex/rules/aspc.rules` | 拒绝，或用 Codex 自己的提示询问 | 编辑后反馈 | 阻止结束本轮一次 |
| Z Code | `.zcode/config.json` | 拒绝或询问 | 编辑后反馈 | 阻止结束本轮一次 |
| Cline | `.clinerules/hooks/PreToolUse`、`PostToolUse`、`TaskComplete` | 取消工具调用，或用 `aspc approve` 询问 | 在上下文中反馈 | 阻止完成任务一次 |
| Antigravity | `.agents/hooks.json`（位于 `aspc` 键下） | 拒绝或询问 | 反馈附加到工具结果中 | 让本轮继续一次 |
| OpenCode | `.opencode/plugins/aspc.js`、`opencode.json` 中的 `permissions` | 阻止工具调用，或用 OpenCode 自己的提示询问 | 反馈附加到工具输出中 | 把智能体退回一次 |

因此，每款工具的行为都相同：`deny` 阻止调用，`ask` 等待用户确认，每次编辑后反馈都会传达给智能体，而在一轮结束时，违规会让智能体被退回一次。

**Codex 和 OpenCode 中的询问。** 它们的钩子无法询问用户，因此 `init` 还会把 `config` 中的 `ask` 和 `deny` 规则复制到每款工具自己的权限设置中，由工具显示自己的审批提示：

- **Codex：** `.codex/rules/aspc.rules`，每条规则对应一个 `prefix_rule`，`ask` 对应 `prompt`，`deny` 对应 `forbidden`。Codex 规则只覆盖 shell 命令，并且只有 `Bash(<words>:*)` 规则能被精确转换。Codex 会在你信任项目后、于会话开始时加载项目规则，因此只有当会话记录创建于规则文件写入之后，钩子才会把询问交给 Codex；在 `init` 之前启动的会话、不发送会话记录的会话，或者不保存创建时间的文件系统，都会使用 `aspc approve`。规则文件还必须仍然完全是 `init` 写入的那种文件（注释行和 `prefix_rule` 块）；其中只要有其他任何内容，就会保持 `aspc approve` 这一回退方式。运行 `init` 后请重启 Codex。
- **OpenCode：** `opencode.json`（或者 `opencode.jsonc`，前提是它的内容是纯 JSON）中的 `permissions` 列表，包含 `shell`、`edit` 和 `read` 条目。aspc 的条目放在最后，因此优先于你写的宽泛 `allow`；`init` 每次都会替换自己的条目，而不是继续追加。当你对同一操作（`shell`、`edit`、`read`，或者 `sh*` 这样的通配符）拒绝了任何内容时，询问就会被省略，这样它就不会把你的 `deny` 变成一次提示；改由 aspc 的钩子处理该询问。有一个例外：如果你的某条 deny 与 aspc 写入的某条完全相同，它会被视为 aspc 的：下一次 `init` 会删除它，并且只在规范仍然包含该 deny 时才把它写回。如果规范删除了它，你的 deny 也就没了；如果规范现在改为询问它，你得到的会是一次提示而不是拒绝。为你自己的 deny 指定一个不同的资源，就能保留它。`prefix *` 形式的 shell 规则还会为不带参数的命令生成一个条目，没有文件夹的路径规则还会为根目录下的该文件生成一个条目。如果任何智能体都可能有自己的、允许该操作的规则（位于项目配置或你的全局配置中的 `agent` 或 `agents` 下，或者位于 `agent/` 或 `agents/` 文件夹或其子文件夹中、设置了权限的 Markdown 智能体），或者某个配置或智能体文件夹无法读取，钩子就会继续用 `aspc approve` 询问，因为它无法判断正在运行的是哪个智能体。只有当 OpenCode 或 Codex 的设置中仍然保留该询问，且其后没有你的任何内容时，钩子才会把询问交给它们；否则使用 `aspc approve`。init 无法读取的设置文件会保持原样，而 aspc 在其中写入过的内容仍会被记录，以便之后的 `init` 将其移除。`aspc init` 本身是需要人来执行的步骤：智能体运行它之前，钩子会先询问。路径规则只有在任意深度都能匹配时才会被转换（`Edit(**/*.lock)`、`Read(.env)`）。这是 OpenCode 当前的权限格式；旧版本使用的是 `permission` 对象。

`.aspc/native.json` 记录了哪些规则被复制过。修改 `ask` 或 `deny` 后，请重新运行 `aspc init`。

在把询问交给工具的提示之前，aspc 会检查工具的设置中是否仍然保留该规则：`.codex/rules/aspc.rules` 中仍有对应的 `prompt` 规则；在 OpenCode 中，aspc 的条目仍然存在，并且其后没有针对同类调用的 `allow`。如果有人编辑或删除了它们，aspc 会重新由自己询问。不过，aspc 无法知道正在运行的工具是否已经加载了该文件。如果希望每次都由 aspc 自己询问，请设置 `native_asks: off`：此时 `init` 只复制 `deny` 规则，每次询问都使用 `aspc approve`，与 Cline 中一样。

```aspc
config:
  targets: codex, opencode
  native_asks: off
```

**其他询问。** 有些询问无法写入设置文件：会询问的 `hook`、添加 `aspc-allow` 例外的编辑、`aspc baseline`、工具格式无法表达的规则、OpenCode 中的链式 shell 命令，以及 Cline 中的所有询问（Cline 没有权限设置）。对于这些情况，aspc 会拒绝调用，并给出一个短代码：

```
aspc needs the user's OK for this: aspc config asks before `Bash(npm install:*)`
Ask the user to run `aspc approve 75d00466` in their own terminal, then try
exactly the same action again. Don't run that command yourself.
```

用户在项目中的任意位置运行 `aspc approve 75d00466` 后，智能体在 15 分钟内对完全相同操作的下一次尝试会被放行一次。该代码与工具、命令、文件、编辑在每个文件中写入或替换的文本以及任务绑定，因此内容不同的编辑需要单独批准。智能体无法通过自己的工具批准自己：运行 `aspc ... approve` 的命令（无论空格、引号或选项如何，也包括传给 `sh -c`、`eval`、`cmd /c` 或 `pwsh -c` 的脚本，或者位于 `env`、`sudo`、`xargs` 等命令之后，或者位于 `then`、`do` 等 shell 关键字之后）以及 `.aspc/approvals` 都会被拒绝，而且 `.aspc/` 无法编辑。只有位于命令程序位置的 aspc 才算数，因此 `echo aspc approve` 不会被拒绝。如果某条命令的文本中任意位置仍能读出 `aspc approve`、`init` 或 `baseline`（不带 `--prune`），例如 `python -c` 脚本或上面那条 `echo`，即使它只是打印这些词，也会被询问。在运行时才拼出这些词的命令仍然可以隐藏它们，拥有完整 shell 访问权限的智能体也可能绕过这个文件，因此工具自己的提示是更强的检查，而 CI 中的 `aspc diff` 是最后的保障。批准记录保存在 `.aspc/approvals` 中，`init` 会将其排除在 git 之外。

**在 Cline 中完成任务。** Cline 通过 `attempt_completion` 工具完成任务，因此 aspc 会对该调用检查两次。第一次是作为工具调用：`pre_tool` 规则以及 `config` 中的询问和拒绝像对其他任何调用一样适用于它（例如 `if tool = attempt_completion: deny`，并用 `prompt` 说明原因），而且每次都有效。第二次是作为一轮的结束：aspc 运行 `turn_end`，当规则仍然失败时取消这次调用一次，就像其他工具中的 Stop 那样。`TaskComplete` 仍会向上下文添加反馈。

**移除工具。** 当你把某款工具从 `targets:` 中移除并运行 `aspc init` 时，aspc 会撤下它在该工具中设置的内容：它的钩子（保留你的）、它完整写入的文件，以及它在 Codex 和 OpenCode 权限设置中的条目。对于 Claude Code，只有钩子会从 `.claude/settings.json` 中移除；权限会保留，因为它们与你的权限合并在了一起。在 OpenCode 中，aspc 会对它添加的每个条目各移除一份，因此你自己写的相同条目会保留下来。

注意事项：

- 每款工具对 shell、读取、写入和编辑工具的命名都会映射到 Claude Code 的名称（`Bash`、`Read`、`Write`、`Edit`），因此 `tool = Bash` 以及 `deny: "Bash(rm -rf:*)"` 或 `Edit(**/*.aspc)` 这样的规则在每款工具中含义都相同。
- 一个 Codex 补丁可以修改多个文件。其中每个文件都会被检查，只要有任何一个受保护，补丁就会被拒绝。
- 每款工具的钩子都会调用 `.aspc/hook.sh <tool> <event>`，它会在项目根目录运行 `aspc hook`。设置文件从 git 根目录找到它，因此钩子在任何文件夹中都能工作。
- Codex 和 Z Code 只有在你信任项目钩子之后才会运行它们（在 Codex 中使用 `/hooks`）。Cline 在其设置中启用钩子后才会运行它们。
- 钩子需要 shell（`sh`），因此不会写入 Cline 的 Windows（PowerShell）钩子。
- 负载和响应遵循各工具的钩子文档（2026 年 12 月），并有测试覆盖，但尚未在每款工具中实际运行过。
- 没有钩子的工具仍然可以获得 `AGENTS.md` 区块、`aspc mcp`、pre-commit 钩子和 CI 中的 `aspc diff`。

<a id="10-conditions"></a>
## 10. 条件

```text
if <condition>:
  ...
elif <condition>:
  ...
else:
  ...
```

分支主体也可以写在同一行：`if not path: exit`。

<a id="values"></a>
### 值

| 值 | 含义 |
|---|---|
| `path` | 工具涉及的文件，相对于根目录。 |
| `cmd` | shell 命令，用于 Bash。 |
| `tool` | 工具名称，例如 `Write` 或 `Bash`。 |
| `file` | 仅文件名。 |
| `violations` | 此钩子中目前为止发现的违规。 |
| `name(x)` | `rule` 返回的值（第 12 节）。 |
| 其他任何内容 | 其本身，作为文本。如果包含空格，请加引号。 |

<a id="operators"></a>
### 运算符

| 形式 | 为真的条件 |
|---|---|
| `x in <layer>` | 路径属于该层。 |
| `x in <alias or globs>` | 路径匹配。`not` glob 用于排除。 |
| `"text" in cmd`（或 `path`、`tool`、`file`） | 该字段包含这段文本。 |
| `/regex/ in cmd` | 该字段匹配该正则表达式。 |
| `x not in y` | 与上述相反。 |
| `a = b`、`a != b` | 文本相等比较。 |
| `a < b`、`<=`、`>`、`>=` | 数值比较。任一方不是数字时为假。 |
| `exists(x)` | 该文件存在，相对于规范所在的文件夹。 |
| `installed` | 正在使用的工具已安装。 |
| `check_fail` | 被编辑的文件违反了某条层规则。 |
| `violations` | 此钩子中之前的某个动作发现了违规。 |
| 单独的 `x` | `x` 不为空（`if path:`）。 |

用 `and`、`or` 和 `not` 组合。`and` 的优先级高于 `or`。

<a id="11-actions"></a>
## 11. 动作

一行动作做一件事。`[a, b]` 可以做多件事。

| 动作 | 效果 |
|---|---|
| `deny` | 阻止工具调用（`pre_tool`），或报告一次阻止。 |
| `ask` | 在工具调用运行前询问用户。 |
| `allow` | 什么也不做；可用作显式分支。 |
| `exit` | 在此处停止本钩子。 |
| `check` | 运行完整的 `aspc check`。在 `turn_end` 上，只要有任何失败，它就会拦下智能体一次，之后就让本轮结束，因此不会陷入循环。 |
| `prompt "text"` 或 `"text"` | 为智能体添加一条消息。 |
| `inject layer.<name>` | 把该层编译后的规则添加到智能体的上下文中。 |
| `inject <snippet>` | 添加来自 `use <file> as <snippet>` 的文本片段。 |
| `load <file.aspc>` | 把该规范的规则添加到上下文中，为此事件运行它的钩子，并在 `write` 时对照它检查文件。 |
| `load <names> from <file.aspc>` | 只添加指定的层、别名或片段。 |
| `run <cmd>` | 运行 `cmds:` 中的命名命令或原始命令，并报告失败。 |
| `card.<name>` | 按名称向框架建议一个操作。 |
| `agent.<name>(args) [or fallback]` | 让智能体把这项工作交给子智能体（第 13 节）。 |
| `skill.<name>(args) [or fallback]` | 让智能体使用某个技能（第 13 节）。 |
| `<rule>(x)` | 调用一个 rule（第 12 节）。 |
| `return [value]` | 在 `rule` 内部返回。 |

未知的动作、rule、层和片段会在加载规范时报错。

<a id="12-rule-reusable-logic"></a>
## 12. rule：可复用逻辑

rule 是供钩子使用的小型命名函数。它最多接受一个参数，并返回一个值。

```aspc
rule classify(p) max 4:
  if p in **/*.test.ts: return test
  elif p in src-tauri/**: return native
  else: return app
on write:
  if classify(path) = native:
    prompt "Check the FFI boundary."
```

- `max N` 限制它递归调用自身的最大深度（默认 8）。
- 参数可以进行简单的算术运算：`count(n + 1)`。
- rule 也可以运行动作，这些动作随后会作用于调用它的钩子。

<a id="13-agents-and-skills"></a>
## 13. 智能体与技能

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

- `agent.reviewer(...)` 让智能体把任务交给 `reviewer` 子智能体，并把参数作为上下文。
- `skill.release-notes(...)` 会连同参数一起告诉智能体“Use the `release-notes` skill”（使用 `release-notes` 技能）。
- 如果子智能体列在 `agents:` 下，或者存在 `.claude/agents/<name>.md`、`.cursor/agents/<name>.md` 或 `.aspc/agents/<name>.aspc`，它就可用。如果技能列在 `skills:` 下，或者存在 `.claude/skills/<name>/SKILL.md` 或 `~/.claude/skills/<name>/SKILL.md`，它就可用。
- 不可用时，如果提供了 `or <fallback>`，就改为运行它；否则由 `missing_agent` / `missing_skill` 决定。
- `aspc init` 会为每个已列出但还没有文件的智能体或技能写入一个初始文件，并且从不修改已存在的文件。

<a id="14-nested-specs"></a>
## 14. 嵌套规范

根目录以下的任何 `repo.aspc` 也会被加载。

- 它的层 glob 和 `test` 路径相对于它自己所在的文件夹。以 `/` 开头的 glob 表示仓库根目录。
- 它的钩子只对其文件夹内的文件运行。
- 它可以添加层、规则、片段和钩子，但不能重新定义已经存在的任何内容。它的 `config:` 和 `cmds:` 会被忽略。

<a id="15-built-in-protection"></a>
## 15. 内置保护

以下保护无需在规范中写任何内容即可生效：

- `pre_tool` 钩子会阻止智能体编辑 `*.aspc` 文件、`.aspc/`、`.claude/`、`.git/hooks/` 以及其他工具的钩子设置（`.codex/`、`.zcode/`、`zcode.json`、`.clinerules/hooks/`、`.agents/hooks.json`、`.opencode/plugins/`）。
- 对于提及 `.aspc`、`.claude/`、`.git/hooks`、`core.hooksPath`、`--no-verify`、`ASPC_ARCHITECT` 或上述某个设置路径的 Bash 命令，它会先询问用户。
- 在添加 `aspc-allow` 注释的编辑之前，以及在不带 `--prune` 的 `aspc baseline` 之前，它都会先询问。
- pre-commit 钩子会阻止修改这些文件的提交。
- 人可以设置 `ASPC_ARCHITECT=1`，有意地进行此类修改。

<a id="16-commands"></a>
## 16. 命令

每个命令都接受 `--spec <file>`（默认 `repo.aspc`）和 `--root <dir>`（默认 `.`）。

在终端中，`check`、`diff` 及其错误信息会以彩色显示：文件和行号为粗体，层为品红色，规则为黄色，修复方法为绿色。使用默认的 `--color auto` 时，通过管道输出的是纯文本。钩子、MCP 和 AGENTS.md 区块始终是纯文本。
`--color never` 关闭颜色，`--color always` 在管道输出时也保留颜色。aspc 也遵循 `NO_COLOR` 和 `CLICOLOR_FORCE`。

| 命令 | 作用 |
|---|---|
| `aspc check` | 对照层规则检查每个文件。有违规时退出码为 1，规范出错时为 2。`--exceptions` 还会列出被 `aspc-allow` 注释放行的违规。自上次运行以来没有变化的文件会复用 `.aspc/cache/` 中的结果（该文件夹会让 git 忽略它自己）；`--no-cache` 会重新检查每个文件。缓存看不到 git 忽略的文件：添加或删除某个 import 指向的被忽略文件后，请删除 `.aspc/cache/` 并重新运行 `aspc check`（`--no-cache` 会保留已保存的结果）。pre-commit 钩子始终使用 `--no-cache`。 |
| `aspc diff --base main` | 只报告自某个 git 引用以来新增的违规；用于 CI。`--spec-from-head` 使用工作区中的规范进行判断；`--allow-spec-change` 允许修改规范文件；`--allow-exceptions` 允许新增 `aspc-allow` 注释。 |
| `aspc baseline` | 把当前所有违规记录到 `.aspc/baseline` 中，只有新增的违规才会导致失败。`--prune` 删除已修复的条目，并且从不添加新条目。参见[基线](#19-baseline)。 |
| `aspc lock` | 把当前的 `lock` 签名记录到 `.aspc/.lock` 中。 |
| `aspc compile` | 输出写入 `AGENTS.md` 的编译后规则区块。 |
| `aspc init` | 为 `targets:` 中的每款工具写入钩子设置（默认是 `.claude/settings.json`）、`AGENTS.md` 区块、`CLAUDE.md` 中的 `@AGENTS.md` 行（用于 Claude Code）、pre-commit 钩子，以及智能体和技能的初始文件。修改规范后请重新运行。 |
| `aspc adopt` | 显示根目录 `AGENTS.md` 中手写的文字将如何移进规范：每个段落或列表项成为一行 `guide:`，标题成为注释。代码块、表格、HTML 和 `@file` 行留在 `AGENTS.md` 中。`--write` 才会执行：它先把 `AGENTS.md` 复制到 `.aspc/AGENTS.md.bak`，并且只有在规范能带着新的 guide 正常加载之后才修改 `AGENTS.md`。 |
| `aspc hook <event>` | 针对 stdin 上的 JSON 事件运行 `on <event>` 块。`init` 写入的钩子会调用它。`--exec-run` 运行 `run` 命令；`--run-timeout` 以秒为单位设置它们的时限。`--format` 选择响应格式：`claude`、`codex`、`zcode`、`cline`、`antigravity`、`opencode` 或 `aspc`（默认 `auto`，根据负载判断）。事件 `post_tool` 会根据所运行的工具变为 `write` 或 `read`。 |
| `aspc mcp` | 为没有钩子的框架启动一个提供 `aspc_check`、`aspc_rules` 和 `aspc_explain` 的 MCP 服务器。 |
| `aspc explain [keyword]` | 关于某个关键字的简短说明，或关键字列表。 |
| `aspc approve <code>` | 批准 aspc 在工具无法显示自身提示时询问的某个操作（Cline，以及 Codex 和 OpenCode 的设置无法表达的询问）。智能体在 15 分钟内对它的下一次尝试会被放行一次。请自己运行；智能体无法运行。 |

`examples/github-actions-aspc.yml` 会在拉取请求上运行 `aspc diff`。

<a id="17-what-gets-enforced"></a>
## 17. 哪些会被强制执行

| 规范的组成部分 | 是否强制执行？ |
|---|---|
| `fails:` / `passes:` 示例 | 是，每次加载规范时。 |
| 层规则和限制 | 是：`check`、`diff`、pre-commit，以及使用 `check`、`check_fail` 或 `load` 的钩子。 |
| `config` 中的 `ask` / `deny` | 是，在每次工具调用前。 |
| `pre_tool` 中的 `deny` / `ask` 动作 | 是，在工具调用前。 |
| `turn_end` 上的 `check` | 只要有任何失败，就拦下智能体一次。 |
| `guide`、`prompt`、`inject`、智能体和技能移交 | 否。智能体读取它们，并自行选择是否遵守。 |
| Bash 编辑 | `write` 钩子看不到；由 `turn_end` 上的 `check`、pre-commit 和 CI 捕获。 |

智能体唯一无法绕过的关卡是启用了分支保护的 CI 中的 `aspc diff`，因为 `git commit --no-verify` 会跳过本地钩子。

<a id="18-recommended-setup"></a>
## 18. 推荐设置

要在智能体工作期间（而不仅仅在提交时）发现偏离，请添加以下两个钩子：

```aspc
on write:
  if check_fail:
    deny
on turn_end:
  check
```

- **`on write`**：每次编辑后，智能体会收到该文件违反的规则及其修复方法；文件没有问题时则什么也不会收到。
- **`on turn_end`**：如果还有任何失败，智能体第一次尝试结束本轮时会被退回去修复；之后本轮就可以结束，因此不会陷入循环。如果仓库中已经存在违规，请先运行 `aspc baseline`，否则每一轮都会被拦下。

当带有层的规范两个钩子都没有时，`aspc init` 会打印一条提示。请在 CI 中添加 `aspc diff`（参见 `examples/github-actions-aspc.yml`），作为最后的关卡。

智能体读取的内容保持精简：`AGENTS.md` 区块只把规则写一次，代码遵守规则时钩子不发送任何内容，而且钩子一次最多只发送 20 行违规信息（`aspc check` 会全部列出）。

<a id="19-baseline"></a>
## 19. 基线

对于已经违反某些规则的仓库，可以把这些违规记录一次，这样只有新增的违规才算数：

```
aspc baseline           # record every current violation
aspc baseline --prune   # after fixing some: drop their entries
```

- **会跳过什么：** `aspc check`、`check` 和 `check_fail` 钩子以及 MCP `aspc_check` 工具会忽略 `.aspc/baseline` 中列出的违规。`aspc diff` 本来就只报告新增的违规，因此不需要它。
- **条目如何匹配：** 按文件、层、规则和该行的文本匹配，而不是按行号。代码上下移动时，它的条目依然有效。同一违规的第二份副本，或对该行的任何修改，都算作新增。
- **已修复的条目：** `aspc check` 会提示有多少条目已不再出现。`--prune` 会删除它们，并且从不添加新条目，因此基线只会缩小。
- **谁可以修改它：** `.aspc/` 受到保护，因此智能体无法编辑该文件。智能体运行 `aspc baseline`（不带 `--prune`）时需要请求批准，因为它会接受当前所有的违规。除非设置了 `ASPC_ARCHITECT=1`，否则 pre-commit 钩子会阻止修改它的提交，并且 `aspc diff` 会在 CI 中报告这一改动。

<a id="20-rule-ids-and-exceptions"></a>
## 20. 规则 id 与例外

规则或限制行可以以 `as <id>` 结尾。只有带 id 的规则才能被放行，因此由规范决定哪些规则可以有例外。

```aspc
layer features src/features/**:
  !ast <button -> ui/Button as raw-button
  limit functions:
    params: 4 -> "pass an options object instead" as many-params
```

在代码中，与违规位于同一行或位于其上一行的注释可以放行这一次违规：

```
// aspc-allow raw-button: the payment embed requires a native button
export const Pay = () => <button onClick={pay}>Pay</button>;
```

- **必须写明原因。** `:` 后面什么也没有的 `aspc-allow raw-button` 不会放行任何内容，违规信息也会说明这一点。
- **违规信息会显示 id**，例如 `... -> use ui/Button (id: raw-button)`。
- **未知的 id 是错误：** 针对任何规则都没有的 id 的 `aspc-allow` 会被报告，因此拼写错误无法掩盖违规。
- **清晰可见：** `aspc check` 会提示有多少违规被放行，`aspc check --exceptions` 会逐条列出并附上原因。`aspc diff` 会报告基础分支中没有的每个例外，除非使用 `--allow-exceptions` 运行，否则会失败。CI 示例只有在审阅者添加 `aspc-exception` 标签时才会传入该标志。
- **智能体需先询问：** 对于添加 `aspc-allow` 注释的 Edit 或 Write，`pre_tool` 钩子会先询问。通过 Bash 添加此类注释的智能体，仍会被 CI 中的 `aspc diff` 发现。
- **id 在整个规范中唯一。** `test` 规则不能带 id，因为它们在代码中没有可供放行的行。包含 ` as ` 的正则表达式必须加引号，否则它的最后一个单词会被读作 id。
- **基线：** 被放行的违规永远不会写入 `.aspc/baseline`。

<a id="21-rule-self-tests"></a>
## 21. 规则自测

规则下方可以缩进写一些小示例。`fails:` 是必须违反该规则的代码，`passes:` 是必须不违反该规则的代码。

```aspc
layer features src/features/**/*.tsx:
  !ast <button -> ui/Button
    fails: "const A = () => <button>Pay</button>;"
    passes: "const A = () => <Button>Pay</Button>;"
  !import lodash
    fails: 'import _ from "lodash";'
```

- **何时运行：** 每次加载规范时，因此在 `aspc check`、每个钩子、`aspc diff` 和 MCP 中都会运行。每个示例都作为一个独立的文件，只针对其所属的规则进行检查。结果错误属于规范错误（退出码 2），并会指出该示例所在的行。
- **能发现什么：** 什么也匹配不到的规则（例如拼写错误的 `!ast <buton`）会让它的 `fails` 示例失败。匹配过多的规则会让 `passes` 示例失败。
- **适用哪些规则：** `import`、`!import`、`!ast` 和 `!regex`。`uses`、`lock` 和 `test` 依赖于其他文件，因此不能带示例。
- **文件类型：** 当层的 glob 以扩展名结尾时（例如 `*.tsx` 或 `*.{tsx,ts}`），从中获取。否则，请写在关键字后面：`fails tsx: "..."`。
- **引号：** 使用双引号或单引号。在引号内，`\n` 表示换行，`\t` 表示制表符，`\"`、`\'` 和 `\\` 表示它们本身。
- **不在 AGENTS.md 中：** 示例不会进入编译后的区块，因此不占用智能体的 token。`aspc explain fails` 会介绍它们。
- 示例中的 `aspc-allow` 注释不会放行任何内容。
