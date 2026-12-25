<p align="center"><a href="../LANGUAGE.md">English</a> · <a href="../zh-CN/LANGUAGE.md">简体中文</a> · <a href="../zh-TW/LANGUAGE.md">繁體中文</a> · <a href="../ja/LANGUAGE.md">日本語</a> · <a href="../es/LANGUAGE.md">Español</a> · <a href="../pt-BR/LANGUAGE.md">Português (Brasil)</a></p>

*これは翻訳です。基準となるのは[英語版](../LANGUAGE.md)で、英語版のほうが新しい場合があります。*

<a id="the-aspc-language-v013"></a>
# aspc 言語（v0.13）

aspc は 1 つのスペックファイル `repo.aspc` を読み込み、それを次の 3 つに変換します：

- **チェック**：`aspc check`、`aspc diff`、git の pre-commit フック、エージェントのフックが、あなたのコードに対して実行します。
- **エージェントのコンテキスト**：レイヤールールとガイドです。`AGENTS.md` 内のブロックに書き込まれます（`CLAUDE.md` からリンクされます）。
- **ハーネスの設定**：`.claude/settings.json` のパーミッションとフック、そして `targets:` で指定された場合は Codex、Z Code、Cline、Antigravity、OpenCode 向けのフックです（セクション 9）。

エージェントが `repo.aspc` を読む必要はありません。エージェントは `AGENTS.md` 内のコンパイル済みブロックを読み、理解できないキーワードがあれば `aspc explain <keyword>` を実行して短い説明を得られます。

目次：

1. [ファイルの基本](#1-file-basics)
2. [config](#2-config)
3. [cmds](#3-cmds)
4. [use と load](#4-use-and-load)
5. [guide](#5-guide)
6. [layer](#6-layer)
7. [レイヤールール](#7-layer-rules)
8. [limit](#8-limit)
9. [on：フック](#9-on-hooks)
10. [条件](#10-conditions)
11. [アクション](#11-actions)
12. [rule：再利用できるロジック](#12-rule-reusable-logic)
13. [エージェントとスキル](#13-agents-and-skills)
14. [ネストしたスペック](#14-nested-specs)
15. [組み込みの保護](#15-built-in-protection)
16. [コマンド](#16-commands)
17. [何が強制されるか](#17-what-gets-enforced)
18. [推奨セットアップ](#18-recommended-setup)
19. [ベースライン](#19-baseline)
20. [ルール id と例外](#20-rule-ids-and-exceptions)
21. [ルールのセルフテスト](#21-rule-self-tests)

---

<a id="1-file-basics"></a>
## 1. ファイルの基本

- 1 行に 1 つの文を書きます。ブロックは `:` で終わる行で始まり、その中身はその下にインデントして書きます。インデントにはスペースだけを使い、一貫していれば幅はいくつでも構いません。
- `#` はコメントの始まりです。ただし、引用符の中では除きます。
- リストはカンマ区切りです：`allow: Read, Grep, Glob`。
- 項目にカンマ、`#`、`:`、`->`、スペースが含まれる場合や、`not ` で始まる場合は、`"..."` または `'...'` で囲んでください。
- glob では `*`（パスの 1 セグメント）、`**`（任意の深さ）、`{a,b}` が使えます。パスはリポジトリのルートからの相対パスです（ネストしたスペックではそのフォルダーからの相対パスです。セクション 14 を参照）。
- ルールの後ろに `-> fix` を付けると、代わりに何をすべきかをエージェントに伝えられます。これはそのルールの違反が出るたびに一緒に表示されます。

トップレベルの文：`config:`、`cmds:`、`use`、`load`、`guide:`、`layer`、`rule`、`on`。トップレベルにそれ以外のものがあるとエラーになります。

<a id="2-config"></a>
## 2. config

エージェントのハーネス向けの設定です。`aspc init` によって `.claude/settings.json`（および他のツールのフック設定）に書き込まれます。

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

| キー | 意味 |
|---|---|
| `model` | ハーネスが使うべきモデルです。 |
| `allow`、`ask`、`deny` | Claude Code の形式によるパーミッションルールです。例：`Bash(npm install:*)` や `Read(**/.env*)`。`ask` と `deny` は、aspc 自身の `pre_tool` フックでも強制されます。 |
| `mcp` | 有効にする、`.mcp.json` 内の MCP サーバーです。 |
| `hooks` | フックを登録するイベントです。デフォルト：`on` ブロックを持つすべてのイベント。 |
| `agents` | `.claude/agents/` にファイルがなくても利用可能とみなすサブエージェントです。 |
| `missing_agent` | エージェントが利用できないときに `agent.x` がどうするかを決めます：`self`（エージェント自身が行う。デフォルト）、`warn`（警告を出してスキップ）、`error`（ブロック）。 |
| `skills` | `SKILL.md` がなくても利用可能とみなすスキルです。 |
| `missing_skill` | `missing_agent` と同じで、`skill.x` 向けです。 |
| `targets` | `aspc init` がフックをセットアップするコーディングツールです：`claude`、`codex`、`zcode`、`cline`、`antigravity`、`opencode`、または `all`。デフォルト：`claude`。[コーディングツール](#coding-tools)を参照してください。 |
| `native_asks` | `on`（デフォルト）：Codex と OpenCode は `ask` ルールについて独自のプロンプトで確認します。`off`：すべてのツールで、aspc 自身が `aspc approve` を使って確認します。[コーディングツール](#coding-tools)を参照してください。 |

未知のキーはエラーになります。`max_turns` は受け付けられますが無視されます（0.3.1 で削除）。

<a id="3-cmds"></a>
## 3. cmds

名前付きのシェルコマンドで、フック内の `run` で使います。

```aspc
cmds:
  test: npm test
  lint: "npx eslint --max-warnings 0 ."
```

`run test` は `npm test` を実行します。ここにない名前を指定した `run` は、そのテキストをコマンドとして実行します。

<a id="4-use-and-load"></a>
## 4. use と load

<a id="use"></a>
### use

`use <target> as <alias>` は、何かに短い名前を付けます。その効果はターゲットによって異なります：

| ターゲット | 効果 |
|---|---|
| `packages/ui/src/primitives/**` のような glob | その glob のエイリアスになります。レイヤーのヘッダーや条件で使えます（`layer primitives primitives:`、`if path in primitives:`）。 |
| `.aspc` ファイル | そのスペックをインポートします。そのレイヤー、エイリアス、スニペットは `<alias>.<name>` という名前に変わり、フックとルールはそのまま追加されます。 |
| その他のファイル | テキストのスニペットになり、フック内の `inject <alias>` で使えます。 |

```aspc
use packages/ui/src/primitives/** as primitives
```

<a id="load-top-level"></a>
### load（トップレベル）

`load <names> from <file.aspc>` は、別のスペックから名前を指定したレイヤー、エイリアス、スニペット、ルールだけを、名前を変えずにコピーします。

```text
load primitives, classify from shared/base.aspc
```

<a id="load-in-a-hook"></a>
### load（フック内）

`on` ブロック内の `load <file.aspc>` または `load <names> from <file.aspc>` は遅延読み込みです。もう一方のスペックはスペックの読み込み時に読まれますが、そのルールがエージェントに届くのは、そのフックが実行されたときだけです。セクション 11 を参照してください。

<a id="5-guide"></a>
## 5. guide

エージェント向けのアドバイスです。何もこれをチェックしません。

```aspc
guide: "Write clear commit messages that say why, not just what."
layer features src/features/**:
  guide: "Keep components small and named for what they show."
```

トップレベルの guide はリポジトリ全体に、レイヤー内の guide はそのレイヤーのファイルに適用されます。どちらも `AGENTS.md` のブロックにコピーされるので、エージェントはセッションの開始時に毎回それを読みます。リマインダーが特定のタイミングでだけ意味を持つ場合は、代わりにフック内で `prompt` を使ってください。

`aspc adopt` を使うと、`AGENTS.md` にすでにある文章を guide に変えられます。

<a id="6-layer"></a>
## 6. layer

レイヤーは名前の付いたファイルの集合です。その下にインデントして書いたルールは、それらのファイルにだけ適用されます。

```aspc
use packages/ui/src/primitives/** as primitives
layer features packages/ui/src/features/**, not **/*.test.ts:
  uses primitives
layer primitives primitives, not **/*.test.ts:
  uses none
```

- ヘッダーは `layer <name> <globs>:` です。glob には `use` で定義したエイリアスも使えます。
- `not <glob>` はファイルを除外します。
- 1 つのファイルが複数のレイヤーに属することもでき、その場合は該当するすべてのレイヤーのルールが適用されます。

<a id="7-layer-rules"></a>
## 7. レイヤールール

各ルールはレイヤー内の 1 行で、必要に応じて末尾に `-> fix` を付けられます。また、人間が個別の違反を許可できるように、末尾に `as <id>` を付けることもできます（[ルール id と例外](#20-rule-ids-and-exceptions)を参照）。

<a id="uses"></a>
### uses

このレイヤーのファイルが、他のどのレイヤーからインポートできるかを指定します。

```aspc
layer app src/app/**:
  uses features, ui
layer features src/features/**:
  uses ui
layer ui src/ui/**:
  uses none
```

- レイヤーは、自分自身のファイルと、どのレイヤーにも属さないファイルを常にインポートできます。
- インポート元のファイルも含んでいるレイヤーは共有の領域であり、別のレイヤーとはみなされません。そのため、`layer secrets **/*.ts` のような包括的なレイヤーによって `uses` がインポートを違反と判定することはありません。数に入るのは、そのファイルが属する他のレイヤーだけです。
- `uses none` は、他のどのレイヤーも使えないことを意味します。
- すべての名前は実在するレイヤーでなければならず、レイヤー同士がループして依存することはできません（`a uses b`、`b uses a` はスペックの読み込み時にエラーになります）。
- aspc は各インポートを、それが指すファイルまでたどります。JS/TS では相対インポート、`index` ファイル、tsconfig の `paths`、Rust では `crate::`、`self::`、`super::`、Python では相対インポートとあなた自身のパッケージが対象です。解決できないインポート（tsconfig の `extends`、名前で指定したワークスペースパッケージ、Rust の `#[path]`）は推測せずにスキップします。

<a id="import-allowlist"></a>
### import（許可リスト）

このレイヤーのファイルがインポートできるモジュールを、これだけに限定します。

```aspc
layer primitives src/primitives/**:
  import solid-js, @kobalte/core, ./, ../ -> "ask before adding a dependency"
```

- `react` は `react` とその配下（`react/jsx-runtime`）を許可しますが、`react-dom` や `not-react` は許可しません。
- `./` と `../` は相対インポートを許可します。
- glob も使えます：`@kobalte/*`。
- 名前が直接書かれていないインポート（`import(name)`）は `import <dynamic>` として報告されます。

<a id="import-blocklist"></a>
### !import（禁止リスト）

このレイヤーのファイルがインポートしてはいけないモジュールです。マッチングの方法は `import` と同じです。

```aspc
layer features src/features/**:
  !import @kobalte/core, motion -> primitives/*
```

<a id="ast"></a>
### !ast

このレイヤーのファイルに含まれていてはいけないコードです。aspc は JS、TS、TSX、Rust、Python をパースするので、コメントや文字列がマッチすることはありません。

```aspc
layer features src/features/**:
  !ast <button, <dialog -> ui/Button
  !ast fetch(, document.cookie -> api/client
layer core src/**/*.rs:
  !ast dbg! -> "use tracing"
```

| パターン | マッチするもの |
|---|---|
| `<button` | `button` という名前の JSX 要素。 |
| `fetch(` | `fetch` の呼び出し。 |
| `dbg!` | Rust のマクロ呼び出し。 |
| `document.cookie` | コード中のその名前、またはメンバーアクセス。 |
| それ以外 | 行に対する単純なテキストマッチ。 |

aspc がパースできないファイル（`.vue`、`.svelte`、または構文エラーのあるファイル）には、単純なテキストマッチが使われます。

<a id="regex"></a>
### !regex

このレイヤーのファイルに含まれていてはいけないテキストを、行ごとにマッチする正規表現で指定します。コードの構造ではないものに使ってください。

```aspc
layer features src/features/**:
  !regex "#[0-9a-fA-F]{3,8}" -> tokens.css
```

引用符で囲まないパターンは 1 つの正規表現として扱われ、`key\s*=\s*["']` のように引用符を含めることもできます。パターンは最初の ` ->` で終わるので、` ->` を含む正規表現は引用符で囲む必要があります。`->` より後ろの引用符は通常どおりに機能します。

<a id="lock"></a>
### lock

承認なしに変更してはいけないシグネチャです。

```aspc
layer api src/api/**:
  lock "export function *", "export async function *"
```

`aspc lock` は、現在マッチしているシグネチャを `.aspc/.lock` に記録します。それ以降は、シグネチャの追加、変更、削除は、人間がもう一度 `aspc lock` を実行するまで違反になります。`.aspc/` に書き込めるのは人間だけです（セクション 15）。

<a id="test"></a>
### test

このレイヤーが持っていなければならないテストファイルです。

```aspc
layer features src/features/**:
  test tests/features.test.ts
```

ファイルが存在している必要があります。aspc はそれを実行しません。実行するには、フック内で `run test` を使ってください。

<a id="8-limit"></a>
## 8. limit

レイヤーの関数やファイルのサイズ制限です。

```aspc
layer features src/features/**:
  limit functions:
    lines: 60 -> "split it into smaller functions"
    params: 5 -> "pass an options object instead"
  limit files:
    lines: 300
```

| ブロック | 計測するもの |
|---|---|
| `limit functions:` | `lines`、`params`、`chars` |
| `limit files:` | `lines`、`chars` |

- `lines` は最初の行から最後の行までを数え、コメントや空行も含みます。
- `params` は `self`、`cls`、`this` を数えません。
- `chars` はバイトではなく文字を数えるので、日本語の文字は 1 文字につき 1 として数えられます。
- 関数には、JS/TS、Rust、Python のメソッドとアロー関数も含まれます。`.vue` ファイルにはファイルの制限だけが適用されます。

<a id="unless"></a>
### unless

ブロック全体に対する例外です。

```aspc
layer features src/features/**:
  limit functions unless name in render*, main or path in src/features/generated/**:
    lines: 40
  limit files unless path in **/generated/**:
    lines: 300
```

- `name in` は関数名にマッチします。`*` は任意の文字列にマッチします。関数の場合のみ使えます。
- `path in` は glob でファイルにマッチします。
- 2 つは `or` でつなげます。

<a id="if--elif--else-by-file-type"></a>
### ファイルの種類による if / elif / else

1 つのブロックの中で、ファイルの種類ごとに異なる制限を設けます。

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

- `type in` はファイルの拡張子を受け取ります。ドットの有無や大文字・小文字は問いません。
- `else` は、それより上で指定されていないすべての種類を対象とし、拡張子のないファイルも含みます。
- 関数の場合、どの分岐になるかはその関数が含まれるファイルによって決まります。
- ブロックは、単純な行だけか、分岐だけかのどちらかで、両方を混ぜることはできません。1 つのブロックに `if` は 1 つだけで、どの分岐にも少なくとも 1 行が必要です。
- 同じ計測項目を 1 つのレイヤー内に複数回書けるのは、ファイルの種類が重ならない場合だけです。`if type in ts` の下と `else` の下にそれぞれ `lines` を書くのは問題ありませんが、2 つの単純なブロックに `lines` を書くとエラーになります。

違反には分岐の名前が示されます：
`src/features/util.ts:1 [features] limit files lines 300 for ts (file is 412 lines)`。

<a id="9-on-hooks"></a>
## 9. on：フック

`on <event>:` は、そのイベントが起きたときに本体を実行します。本体は条件（セクション 10）とアクション（セクション 11）で構成されます。

```aspc
cmds:
  test: npm test
on write:
  if path in src/**:
    run test
on turn_end:
  check
```

| イベント | タイミング（Claude Code） |
|---|---|
| `pre_tool` | ツールが実行される前（`PreToolUse`）。拒否や確認ができます。 |
| `read` | `Read` の後（`PostToolUse`）。 |
| `write` | `Write`、`Edit`、`MultiEdit`、`NotebookEdit` の後（`PostToolUse`）。 |
| `turn_end` | エージェントがターンを終えようとしているとき（`Stop`）。 |

それ以外のイベント名は、ご自身で `aspc hook <event>` を実行したときにだけ動作します。

1 行の形式も使えます：`on pre_tool if tool = Bash and "rm -rf" in cmd: deny`。

フックは書いたことだけを行います。書き込み後に編集されたファイルをチェックするには、`check_fail`、`check`、`load`（後述）を使ってください。

<a id="coding-tools"></a>
### コーディングツール

同じ `on` ブロックは他のコーディングツールでも動作します。`config` の `targets:` でツールを選ぶと、`aspc init` がそれぞれのフック設定を書き出します：

```aspc
config:
  targets: claude, codex, zcode, cline, antigravity, opencode
```

| ツール | `init` が書き出すもの | `pre_tool` | `write` / `read` | `turn_end` |
|---|---|---|---|---|
| Claude Code | `.claude/settings.json` | 拒否または確認 | 編集後のフィードバック | ターンを一度止める |
| Codex | `.codex/hooks.json`、`.codex/rules/aspc.rules` | 拒否、または Codex 独自のプロンプトで確認 | 編集後のフィードバック | ターンを一度止める |
| Z Code | `.zcode/config.json` | 拒否または確認 | 編集後のフィードバック | ターンを一度止める |
| Cline | `.clinerules/hooks/PreToolUse`、`PostToolUse`、`TaskComplete` | ツール呼び出しをキャンセル、または `aspc approve` で確認 | コンテキスト内のフィードバック | タスクの完了を一度止める |
| Antigravity | `.agents/hooks.json`（`aspc` キーの下） | 拒否または確認 | ツールの結果に追加されるフィードバック | ターンを一度続行させる |
| OpenCode | `.opencode/plugins/aspc.js`、`opencode.json` の `permissions` | ツール呼び出しをブロック、または OpenCode 独自のプロンプトで確認 | ツールの出力に追加されるフィードバック | エージェントを一度差し戻す |

つまり、どのツールも同じように動作します。`deny` は呼び出しを止め、`ask` はユーザーを待ち、フィードバックは各編集の後にエージェントへ届き、ルール違反があればターンの終わりにエージェントを一度差し戻します。

**Codex と OpenCode での確認。** これらのフックはユーザーに確認できないため、`init` は `config` の `ask` と `deny` のルールを各ツール自身のパーミッション設定にもコピーし、ツールが独自の承認プロンプトを表示します：

- **Codex：** `.codex/rules/aspc.rules` に、ルールごとに 1 つの `prefix_rule` を書きます。`ask` には `prompt`、`deny` には `forbidden` を使います。Codex のルールはシェルコマンドだけを対象とし、正確に変換されるのは `Bash(<words>:*)` 形式のルールだけです。Codex は、プロジェクトを信頼したときに、セッションの開始時にプロジェクトのルールを読み込みます。そのため、フックが確認を Codex に任せるのは、セッションのトランスクリプトがルールファイルの書き込み後に作成された場合だけです。`init` より前に始まったセッション、トランスクリプトを送らないセッション、作成日時を記録しないファイルシステムでは `aspc approve` を使います。また、ルールファイルは `init` が書き出す形式のファイル（コメント行と `prefix_rule` ブロック）のままでなければなりません。それ以外のものが含まれていると、`aspc approve` によるフォールバックが維持されます。`init` の後は Codex を再起動してください。
- **OpenCode：** `opencode.json`（プレーンな JSON であれば `opencode.jsonc`）の `permissions` リストに、`shell`、`edit`、`read` のエントリーを書きます。aspc のエントリーは最後に置かれるので、あなたが書いた広い `allow` よりも優先されます。また、`init` は毎回エントリーを追加するのではなく、自分のエントリーを置き換えます。同じアクション（`shell`、`edit`、`read`、または `sh*` のようなワイルドカード）に対してあなたが何かを deny している場合、確認は書き込まれません。そのため、確認があなたの `deny` をプロンプトに変えてしまうことはなく、その確認は aspc のフックが処理します。例外が 1 つあります。aspc が書いたものとまったく同じあなたの deny は、aspc のものとみなされます。次の `init` はそれを削除し、スペックにその deny が残っている間だけ書き戻します。スペックからその deny がなくなった場合は、あなたの deny も消えます。スペックが代わりにそれを確認するようになった場合は、deny ではなくプロンプトが表示されます。ご自身の deny を残したい場合は、別のリソースを指定してください。`prefix *` 形式のシェルルールには、そのコマンド単体のエントリーも作られます。また、フォルダーを含まないパスのルールには、ルートにあるそのファイルのエントリーも作られます。いずれかのエージェントが、そのアクションを許可する独自のルールを持ちうる場合（プロジェクトまたはあなたのグローバル設定の `agent` や `agents` の下、あるいは `agent/` や `agents/` フォルダー、またはその下のフォルダーにある、パーミッションを設定する Markdown のエージェント）、または設定フォルダーやエージェントのフォルダーを読み込めない場合、フックは `aspc approve` による確認を維持します。どのエージェントが実行されているかを判別できないためです。フックが確認を OpenCode や Codex に任せるのは、それらの設定がまだそのルールを保持していて、その後ろにあなたのものが何もない間だけです。それ以外の場合は `aspc approve` が使われます。init が読み込めない設定ファイルはそのままにされ、aspc がそこに書き込んだ内容は記録として残るので、後の `init` で取り除けます。`aspc init` の実行自体は人間が行う手順です。エージェントが実行しようとすると、フックが事前に確認します。パスのルールは、任意の深さでマッチする場合に変換されます（`Edit(**/*.lock)`、`Read(.env)`）。これは OpenCode の現在のパーミッション形式です。古いバージョンでは代わりに `permission` オブジェクトが使われていました。

`.aspc/native.json` には、どのルールがコピーされたかが記録されます。`ask` や `deny` を変更したら、もう一度 `aspc init` を実行してください。

確認をツールのプロンプトに任せる前に、aspc はツールの設定がまだそのルールを保持しているかをチェックします。`.codex/rules/aspc.rules` にまだその `prompt` ルールがあるか、OpenCode では aspc のエントリーがまだあり、その後ろに同じ種類の呼び出しに対する `allow` がないかを確認します。誰かがそれらを編集または削除していた場合は、aspc が再び自分で確認します。ただし、実行中のツールがそのファイルを読み込んだかどうかは、aspc からは見えません。毎回 aspc 自身に確認させるには、`native_asks: off` を設定します。すると `init` は `deny` ルールだけをコピーし、Cline と同じく、すべての確認で `aspc approve` が使われます。

```aspc
config:
  targets: codex, opencode
  native_asks: off
```

**その他の確認。** 設定ファイルに書き込めない確認もあります。確認を行う `hook`、`aspc-allow` の例外を追加する編集、`aspc baseline`、ツールの形式では表現できないルール、OpenCode での連結されたシェルコマンド、そしてパーミッション設定を持たない Cline でのすべての確認です。これらについては、aspc は短いコードを示して呼び出しを拒否します：

```
aspc needs the user's OK for this: aspc config asks before `Bash(npm install:*)`
Ask the user to run `aspc approve 75d00466` in their own terminal, then try
exactly the same action again. Don't run that command yourself.
```

ユーザーがプロジェクト内のどこかで `aspc approve 75d00466` を実行すると、エージェントがその同じアクションを次に試みたときに、15 分以内に 1 回だけ通ります。このコードは、ツール、コマンド、ファイル、編集が各ファイルに書き込む、または置き換えるテキスト、そしてタスクに結び付いているので、内容の異なる編集には別の承認が必要です。エージェントはツールを通じて自分自身を承認することはできません。`aspc ... approve` を実行するコマンド（スペースの入れ方、引用符、オプションがどうであっても、また `sh -c`、`eval`、`cmd /c`、`pwsh -c` に渡されたスクリプトの中、`env`、`sudo`、`xargs` などの後ろ、`then` や `do` といったシェルのキーワードの後ろであっても）と `.aspc/approvals` は拒否され、`.aspc/` は編集できません。カウントされるのはコマンドのプログラム位置にある aspc だけなので、`echo aspc approve` は拒否されません。`python -c` のスクリプトや先ほどの `echo` のように、テキストがどこかで `aspc approve`、`init`、`baseline`（`--prune` なし）と読めるコマンドは、それらの語を出力するだけであっても確認の対象になります。実行時にそれらの語を組み立てるコマンドであれば隠すことができてしまい、シェルへのフルアクセスを持つエージェントならこのファイルを回避できてしまうため、ツール自身のプロンプトのほうが強力なチェックであり、CI での `aspc diff` が最後の砦になります。承認は `.aspc/approvals` に保存され、`init` はこれを git の管理対象から外します。

**Cline でのタスクの完了。** Cline は `attempt_completion` ツールでタスクを完了するので、aspc はその呼び出しを 2 回チェックします。1 回目はツール呼び出しとしてです。`pre_tool` ルールと `config` の確認・拒否が、他の呼び出しと同じように適用され（たとえば、理由を伝える `prompt` を付けた `if tool = attempt_completion: deny`）、これらは毎回有効です。2 回目はターンの終わりとしてです。aspc は `turn_end` を実行し、まだルールが失敗している場合は、他のツールでの Stop と同じように呼び出しを一度キャンセルします。`TaskComplete` は引き続きコンテキストにフィードバックを追加します。

**ツールの削除。** `targets:` からツールを外して `aspc init` を実行すると、aspc はそのツールにセットアップしたものを取り除きます。フック（あなたのものは残します）、aspc が丸ごと書き出したファイル、Codex と OpenCode のパーミッション設定内のエントリーです。Claude Code の場合は、`.claude/settings.json` からフックだけが取り除かれます。パーミッションはあなたのものとマージされているため残ります。OpenCode では、aspc は自分が追加した各エントリーを 1 つずつ取り除くので、あなた自身が書いた同一のエントリーは残ります。

注意点：

- 各ツールのシェル、読み取り、書き込み、編集ツールの名前は Claude Code の名前（`Bash`、`Read`、`Write`、`Edit`）に対応付けられているので、`tool = Bash` や、`deny: "Bash(rm -rf:*)"`、`Edit(**/*.aspc)` のようなルールは、どのツールでも同じ意味になります。
- Codex のパッチは複数のファイルを変更できます。そのすべてがチェックされ、どれか 1 つでも保護されていればパッチは拒否されます。
- すべてのツールのフックは `.aspc/hook.sh <tool> <event>` を呼び出し、これがプロジェクトのルートから `aspc hook` を実行します。設定ファイルは git のルートからこのスクリプトを見つけるので、フックはどのフォルダーからでも動作します。
- Codex と Z Code は、プロジェクトのフックを信頼したあとでないと実行しません（Codex では `/hooks`）。Cline は、設定でフックを有効にしたあとで実行します。
- フックにはシェル（`sh`）が必要なので、Cline の Windows（PowerShell）向けのフックは書き出されません。
- ペイロードと応答は各ツールのフックのドキュメント（2026 年 12 月時点）に従っており、テストでカバーされていますが、まだ各ツールの中で実際に実行されてはいません。
- フックのないツールでも、`AGENTS.md` のブロック、`aspc mcp`、pre-commit フック、CI での `aspc diff` は利用できます。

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

分岐の本体は同じ行に書くこともできます：`if not path: exit`。

<a id="values"></a>
### 値

| 値 | 意味 |
|---|---|
| `path` | ツールが触れるファイルの、ルートからの相対パスです。 |
| `cmd` | Bash の場合のシェルコマンドです。 |
| `tool` | `Write` や `Bash` のようなツール名です。 |
| `file` | ファイル名だけです。 |
| `violations` | このフックでこれまでに見つかった違反です。 |
| `name(x)` | `rule` が返す値です（セクション 12）。 |
| それ以外 | そのもの自体をテキストとして扱います。スペースを含む場合は引用符で囲んでください。 |

<a id="operators"></a>
### 演算子

| 形式 | 真になる条件 |
|---|---|
| `x in <layer>` | パスがそのレイヤーに含まれる。 |
| `x in <alias or globs>` | パスがマッチする。`not` の glob は除外する。 |
| `"text" in cmd`（または `path`、`tool`、`file`） | そのフィールドがテキストを含む。 |
| `/regex/ in cmd` | そのフィールドが正規表現にマッチする。 |
| `x not in y` | その逆。 |
| `a = b`、`a != b` | テキストとして等しい／等しくない。 |
| `a < b`、`<=`、`>`、`>=` | 数値の比較。どちらかが数値でなければ偽。 |
| `exists(x)` | スペックのフォルダーからの相対パスで、そのファイルが存在する。 |
| `installed` | 使用中のツールがインストールされている。 |
| `check_fail` | 編集されたファイルがレイヤールールに違反している。 |
| `violations` | このフック内のそれまでのアクションが違反を見つけた。 |
| `x` 単体 | `x` が空でない（`if path:`）。 |

`and`、`or`、`not` で組み合わせます。`and` は `or` より強く結合します。

<a id="11-actions"></a>
## 11. アクション

アクションの行は 1 つのことを行います。`[a, b]` は複数のことを行います。

| アクション | 効果 |
|---|---|
| `deny` | ツール呼び出しをブロックする（`pre_tool`）、またはブロックを報告する。 |
| `ask` | ツール呼び出しが実行される前にユーザーに確認する。 |
| `allow` | 何もしない。明示的な分岐として便利。 |
| `exit` | このフックをここで止める。 |
| `check` | 完全な `aspc check` を実行する。`turn_end` では、何かが失敗している間はエージェントを一度止め、その後はターンを終えさせるので、ループすることはない。 |
| `prompt "text"` または `"text"` | エージェント向けのメッセージを追加する。 |
| `inject layer.<name>` | そのレイヤーのコンパイル済みルールをエージェントのコンテキストに追加する。 |
| `inject <snippet>` | `use <file> as <snippet>` で定義したテキストスニペットを追加する。 |
| `load <file.aspc>` | そのスペックのルールをコンテキストに追加し、このイベントに対するそのスペックのフックを実行し、`write` の場合はファイルをそのスペックに照らしてチェックする。 |
| `load <names> from <file.aspc>` | 指定したレイヤー、エイリアス、スニペットだけを追加する。 |
| `run <cmd>` | `cmds:` の名前付きコマンド、または生のコマンドを実行し、失敗を報告する。 |
| `card.<name>` | 名前でアクションをハーネスに提案する。 |
| `agent.<name>(args) [or fallback]` | これをサブエージェントに任せるようエージェントに伝える（セクション 13）。 |
| `skill.<name>(args) [or fallback]` | スキルを使うようエージェントに伝える（セクション 13）。 |
| `<rule>(x)` | ルールを呼び出す（セクション 12）。 |
| `return [value]` | `rule` の中で値を返す。 |

未知のアクション、ルール、レイヤー、スニペットは、スペックの読み込み時にエラーになります。

<a id="12-rule-reusable-logic"></a>
## 12. rule：再利用できるロジック

rule は、フック向けの小さな名前付き関数です。引数は最大 1 つで、値を返します。

```aspc
rule classify(p) max 4:
  if p in **/*.test.ts: return test
  elif p in src-tauri/**: return native
  else: return app
on write:
  if classify(path) = native:
    prompt "Check the FFI boundary."
```

- `max N` は、自分自身を呼び出せる深さを制限します（デフォルトは 8）。
- 引数では簡単な算術ができます：`count(n + 1)`。
- rule はアクションを実行することもでき、そのアクションは呼び出し元のフックに適用されます。

<a id="13-agents-and-skills"></a>
## 13. エージェントとスキル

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

- `agent.reviewer(...)` は、引数をコンテキストとして、タスクを `reviewer` サブエージェントに任せるようエージェントに伝えます。
- `skill.release-notes(...)` は、引数とともに「Use the `release-notes` skill」とエージェントに伝えます。
- サブエージェントは、`agents:` に列挙されているか、`.claude/agents/<name>.md`、`.cursor/agents/<name>.md`、`.aspc/agents/<name>.aspc` のいずれかがあれば利用可能です。スキルは、`skills:` に列挙されているか、`.claude/skills/<name>/SKILL.md` または `~/.claude/skills/<name>/SKILL.md` があれば利用可能です。
- 利用できない場合は、`or <fallback>` が指定されていればそれが代わりに実行され、指定されていなければ `missing_agent` / `missing_skill` に従います。
- `aspc init` は、列挙されたエージェントやスキルのうちファイルのないものに対してスターターファイルを書き出し、既存のファイルは決して変更しません。

<a id="14-nested-specs"></a>
## 14. ネストしたスペック

ルートより下にある `repo.aspc` もすべて読み込まれます。

- そのレイヤーの glob と `test` のパスは、そのスペック自身のフォルダーからの相対パスです。リポジトリのルートを指すには、glob を `/` で始めます。
- そのフックは、そのフォルダー内のファイルに対してだけ実行されます。
- レイヤー、ルール、スニペット、フックを追加できますが、既に存在するものを再定義することはできません。その `config:` と `cmds:` は無視されます。

<a id="15-built-in-protection"></a>
## 15. 組み込みの保護

以下はスペックに何も書かなくても適用されます：

- `pre_tool` フックは、`*.aspc` ファイル、`.aspc/`、`.claude/`、`.git/hooks/`、および他のツールのフック設定（`.codex/`、`.zcode/`、`zcode.json`、`.clinerules/hooks/`、`.agents/hooks.json`、`.opencode/plugins/`）へのエージェントによる編集をブロックします。
- `.aspc`、`.claude/`、`.git/hooks`、`core.hooksPath`、`--no-verify`、`ASPC_ARCHITECT`、またはそれらの設定パスのいずれかに言及する Bash コマンドの前に、ユーザーに確認します。
- `aspc-allow` コメントを追加する編集の前と、`--prune` なしの `aspc baseline` の前に確認します。
- pre-commit フックは、それらのファイルを変更するコミットをブロックします。
- 人間が意図的にそうした変更を行うときは、`ASPC_ARCHITECT=1` を設定します。

<a id="16-commands"></a>
## 16. コマンド

すべてのコマンドは `--spec <file>`（デフォルトは `repo.aspc`）と `--root <dir>`（デフォルトは `.`）を受け付けます。

ターミナルでは、`check`、`diff` とそのエラーはカラーで表示されます。ファイルと行は太字、レイヤーはマゼンタ、ルールは黄色、修正方法は緑です。デフォルトの `--color auto` では、パイプに渡した出力はプレーンテキストになります。フック、MCP、AGENTS.md のブロックは常にプレーンテキストです。`--color never` はカラーをオフにし、`--color always` はパイプに渡してもカラーを維持します。aspc は `NO_COLOR` と `CLICOLOR_FORCE` にも従います。

| コマンド | 内容 |
|---|---|
| `aspc check` | すべてのファイルをレイヤールールに照らしてチェックします。違反があれば終了コード 1、スペックのエラーなら 2 で終了します。`--exceptions` を付けると、`aspc-allow` コメントで許可された違反も一覧表示します。前回の実行から変わっていないファイルは `.aspc/cache/`（git から自分自身を除外します）の結果を再利用し、`--no-cache` を付けるとすべてのファイルをもう一度チェックします。キャッシュは git が無視するファイルを見られません。import が指す無視されたファイルを追加または削除したら、`.aspc/cache/` を削除して `aspc check` をもう一度実行してください（`--no-cache` は保存された結果を残します）。pre-commit フックは常に `--no-cache` で実行します。 |
| `aspc diff --base main` | git の ref 以降に新しく生じた違反だけを報告します。CI 向けです。`--spec-from-head` は作業ツリーのスペックで判定します。`--allow-spec-change` はスペックファイルへの変更を許可します。`--allow-exceptions` は新しい `aspc-allow` コメントを許可します。 |
| `aspc baseline` | 現在のすべての違反を `.aspc/baseline` に記録し、新しい違反だけが失敗するようにします。`--prune` は修正済みのエントリーを取り除き、新しいエントリーは決して追加しません。[ベースライン](#19-baseline)を参照してください。 |
| `aspc lock` | 現在の `lock` シグネチャを `.aspc/.lock` に記録します。 |
| `aspc compile` | `AGENTS.md` に入る、コンパイル済みのルールブロックを出力します。 |
| `aspc init` | `targets:` の各ツール向けのフック設定（デフォルトは `.claude/settings.json`）、`AGENTS.md` のブロック、`CLAUDE.md` の `@AGENTS.md` の行（Claude Code 向け）、pre-commit フック、エージェントとスキルのスタブを書き出します。スペックを変更したら、もう一度実行してください。 |
| `aspc adopt` | ルートの `AGENTS.md` にある手書きの文章が、スペックにどう移されるかを表示します。段落やリスト項目は 1 行の `guide:` に、見出しはコメントになります。コードブロック、表、HTML、`@file` の行は `AGENTS.md` に残ります。`--write` で実行します。最初に `AGENTS.md` を `.aspc/AGENTS.md.bak` にコピーし、新しい guide を含めてスペックを読み込めた後にだけ `AGENTS.md` を変更します。 |
| `aspc hook <event>` | 標準入力から受け取った JSON イベントに対して `on <event>` ブロックを実行します。`init` が書き出すフックはこれを呼び出します。`--exec-run` は `run` コマンドを実行します。`--run-timeout` はその制限時間を秒単位で設定します。`--format` は応答の形式を選びます：`claude`、`codex`、`zcode`、`cline`、`antigravity`、`opencode`、`aspc`（デフォルトは `auto` で、ペイロードから判断します）。イベント `post_tool` は、実行されたツールに応じて `write` または `read` になります。 |
| `aspc mcp` | フックのないハーネス向けに、`aspc_check`、`aspc_rules`、`aspc_explain` を備えた MCP サーバーを起動します。 |
| `aspc explain [keyword]` | 1 つのキーワードについての短い説明、またはキーワードの一覧を表示します。 |
| `aspc approve <code>` | ツールが独自のプロンプトを表示できない場面（Cline、および Codex や OpenCode の設定では表現できない確認）で aspc が確認したアクションを 1 つ承認します。エージェントがそのアクションを次に試みたとき、15 分以内に 1 回だけ通ります。ご自身で実行してください。エージェントは実行できません。 |

`examples/github-actions-aspc.yml` は、プルリクエストに対して `aspc diff` を実行します。

<a id="17-what-gets-enforced"></a>
## 17. 何が強制されるか

| スペックの部分 | 強制されるか |
|---|---|
| `fails:` / `passes:` の例 | はい。スペックが読み込まれるたびに。 |
| レイヤールールと制限 | はい：`check`、`diff`、pre-commit、そして `check`、`check_fail`、`load` を使うフックで。 |
| `config` の `ask` / `deny` | はい。各ツール呼び出しの前に。 |
| `pre_tool` 内の `deny` / `ask` アクション | はい。ツール呼び出しの前に。 |
| `turn_end` での `check` | 何かが失敗している間、エージェントを一度止めます。 |
| `guide`、`prompt`、`inject`、エージェントとスキルへの引き継ぎ | いいえ。エージェントはそれらを読み、任意で従います。 |
| Bash による編集 | `write` フックからは見えません。`turn_end` での `check`、pre-commit、CI で捕まえます。 |

`git commit --no-verify` でローカルのフックはスキップできるため、エージェントが回避できない唯一のゲートは、ブランチ保護を設定した CI での `aspc diff` です。

<a id="18-recommended-setup"></a>
## 18. 推奨セットアップ

コミット時だけでなく、エージェントの作業中に逸脱を捕まえるには、次の 2 つのフックを追加します：

```aspc
on write:
  if check_fail:
    deny
on turn_end:
  check
```

- **`on write`**：各編集の後、エージェントはそのファイルで違反したルールを修正方法とともに受け取ります。ファイルに問題がなければ何も受け取りません。
- **`on turn_end`**：何かが失敗している状態でエージェントが最初にターンを終えようとすると、修正のために差し戻されます。その後はターンを終えられるので、ループすることはありません。リポジトリに既に違反がある場合は、先に `aspc baseline` を実行してください。そうしないと、それらの違反が毎ターンを止めてしまいます。

レイヤーを持つスペックにどちらのフックもない場合、`aspc init` はヒントを表示します。最後のゲートとして、CI に `aspc diff` を追加してください（`examples/github-actions-aspc.yml` を参照）。

エージェントが読む内容は小さく保たれます。`AGENTS.md` のブロックはルールを一度だけ保持し、コードがルールに従っている間はフックは何も送らず、フックが一度に送る違反は 20 行までです（`aspc check` はすべてを一覧表示します）。

<a id="19-baseline"></a>
## 19. ベースライン

既にいくつかのルールに違反しているリポジトリでは、それらの違反を一度記録しておけば、新しい違反だけが数えられます：

```
aspc baseline           # record every current violation
aspc baseline --prune   # after fixing some: drop their entries
```

- **スキップされるもの：** `aspc check`、`check` と `check_fail` のフック、MCP の `aspc_check` ツールは、`.aspc/baseline` に記載された違反を除外します。`aspc diff` はもともと新しい違反だけを報告するので、ベースラインは必要ありません。
- **エントリーの照合方法：** 行番号ではなく、ファイル、レイヤー、ルール、行のテキストで照合します。コードを上下に移動してもエントリーは維持されます。同じ違反の 2 つ目のコピーや、その行へのあらゆる変更は、新しい違反として数えられます。
- **修正済みのエントリー：** `aspc check` は、もう発生しなくなったエントリーの数を表示します。`--prune` はそれらを取り除き、新しいエントリーは決して追加しないので、ベースラインは縮む一方です。
- **誰が変更できるか：** `.aspc/` は保護されているので、エージェントはこのファイルを編集できません。エージェントが `aspc baseline`（`--prune` なし）を実行しようとすると、現在のすべての違反を受け入れることになるため、承認を求められます。pre-commit フックは、`ASPC_ARCHITECT=1` が設定されていない限りベースラインを変更するコミットをブロックし、`aspc diff` は CI でその変更を報告します。

<a id="20-rule-ids-and-exceptions"></a>
## 20. ルール id と例外

ルールや制限の行は、末尾に `as <id>` を付けられます。許可できるのは id を持つルールだけなので、そもそもどのルールに例外を認めるかはスペックが決めます。

```aspc
layer features src/features/**:
  !ast <button -> ui/Button as raw-button
  limit functions:
    params: 4 -> "pass an options object instead" as many-params
```

コード内では、違反と同じ行か、その 1 行上に書いたコメントが、その 1 つの違反を許可します：

```
// aspc-allow raw-button: the payment embed requires a native button
export const Pay = () => <button onClick={pay}>Pay</button>;
```

- **理由は必須です。** `:` の後ろに何もない `aspc-allow raw-button` は何も許可せず、違反のメッセージでそのことが示されます。
- **違反には id が表示されます。** たとえば `... -> use ui/Button (id: raw-button)` のようになります。
- **未知の id はエラーです：** どのルールにもない id に対する `aspc-allow` は報告されるので、タイプミスで違反が隠れることはありません。
- **可視性：** `aspc check` は許可された違反の数を表示し、`aspc check --exceptions` はそれぞれを理由とともに一覧表示します。`aspc diff` はベースブランチになかったすべての例外を報告し、`--allow-exceptions` を付けて実行しない限り失敗します。CI の例では、レビュアーが `aspc-exception` ラベルを付けた場合にだけそのフラグを渡します。
- **エージェントは先に確認します：** `pre_tool` フックは、`aspc-allow` コメントを追加する Edit や Write の前に確認します。Bash を通じてコメントを追加したエージェントも、CI の `aspc diff` で捕まります。
- **id はスペック全体で一意です。** `test` ルールには id を付けられません。コード内に許可すべき行がないためです。` as ` を含む正規表現は引用符で囲む必要があります。そうしないと、最後の単語が id として読まれてしまいます。
- **ベースライン：** 許可された違反が `.aspc/baseline` に書き込まれることはありません。

<a id="21-rule-self-tests"></a>
## 21. ルールのセルフテスト

ルールには、その下にインデントして小さな例を付けられます。`fails:` はルールに違反しなければならないコード、`passes:` は違反してはならないコードです。

```aspc
layer features src/features/**/*.tsx:
  !ast <button -> ui/Button
    fails: "const A = () => <button>Pay</button>;"
    passes: "const A = () => <Button>Pay</Button>;"
  !import lodash
    fails: 'import _ from "lodash";'
```

- **実行されるタイミング：** スペックが読み込まれるたびに実行されます。つまり、`aspc check`、すべてのフック、`aspc diff`、MCP で実行されます。各例はそれぞれ独立したファイルとして、そのルールだけに照らしてチェックされます。結果が誤っていればスペックのエラー（終了コード 2）となり、その例の行が示されます。
- **捕まえられるもの：** `!ast <buton` のようなタイプミスなど、何にもマッチしないルールは、その `fails` の例を失敗させます。マッチしすぎるルールは、`passes` の例を失敗させます。
- **対象となるルール：** `import`、`!import`、`!ast`、`!regex` です。`uses`、`lock`、`test` は他のファイルに依存するので、例を付けられません。
- **ファイルの種類：** レイヤーの glob が `*.tsx` や `*.{tsx,ts}` のように拡張子で終わっていれば、そこから取得されます。そうでなければ、キーワードの後ろに書きます：`fails tsx: "..."`。
- **引用符：** ダブルクォートかシングルクォートを使います。その中では、`\n` は改行、`\t` はタブを表し、`\"`、`\'`、`\\` はそれぞれその文字自体を表します。
- **AGENTS.md には含まれません：** 例はコンパイル済みブロックに含まれないので、エージェントのトークンを消費しません。`aspc explain fails` で説明を確認できます。
- 例の中の `aspc-allow` コメントは何も許可しません。
