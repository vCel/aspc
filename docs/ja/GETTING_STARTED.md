<p align="center"><a href="../GETTING_STARTED.md">English</a> · <a href="../zh-CN/GETTING_STARTED.md">简体中文</a> · <a href="../zh-TW/GETTING_STARTED.md">繁體中文</a> · <a href="../ja/GETTING_STARTED.md">日本語</a> · <a href="../es/GETTING_STARTED.md">Español</a> · <a href="../pt-BR/GETTING_STARTED.md">Português (Brasil)</a></p>

*これは翻訳です。基準となるのは[英語版](../GETTING_STARTED.md)で、英語版のほうが新しい場合があります。*

<a id="getting-started-with-aspc"></a>
# aspc をはじめる

このガイドでは、何もない状態のプロジェクトを、作業中のエージェントが自動的にチェックされる状態まで進めます。所要時間は約 10 分です。

セットアップは一度だけ、手作業で行います。それ以降は、[自動で実行されるもの](#6-what-runs-automatically)に書かれていることのすべてが、あなたやエージェントが何もしなくても行われます。

<a id="1-install-aspc"></a>
## 1. aspc をインストールする

aspc は Rust 製のプログラムです。Rust（`cargo`）と、コードパーサーが必要とする C コンパイラが必要です。

```sh
cargo install --git https://github.com/vCel/aspc
# or, from a copy of the repo:
cargo install --path .
```

aspc は TypeScript、JavaScript、Python、Rust を解析します。バイナリを小さくするには、使う言語だけを組み込んでビルドしてください。外した言語のファイルをルールや `limit functions` が解析する必要がある場合、`check`、`diff`、フックはそのファイルで失敗し、追加すべき feature を教えてくれます。なので、外すのはリポジトリにない言語だけにしてください：

```sh
cargo install --git https://github.com/vCel/aspc --no-default-features --features lang-ts
# features: lang-ts (TypeScript と TSX), lang-js, lang-python, lang-rust
```

`aspc --version` で組み込まれている言語を確認できます。

すべてのフックが `aspc` を呼び出すので、`PATH` に入っていることを確認してください：

```sh
aspc --version
```

<a id="2-write-a-first-spec"></a>
## 2. 最初のスペックを書く

プロジェクトのルートに `repo.aspc` を作成します。まずは小さく始めましょう。2 つのレイヤー、1 つのルール、そして逸脱を捕まえる 2 つのフックです。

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

各部分の役割：

- **`targets`**：セットアップするコーディングツールです。`claude`、`codex`、`zcode`、`cline`、`antigravity`、`opencode` のいずれか、または `all` を使います。指定しない場合、aspc は Claude Code だけをセットアップします。
- **`deny`**：パーミッションルールです。ツール呼び出しのたびに、その前にチェックされます。
- **`layer`**：ファイルのグループと、それに対するルールです。ここでは、`ui` は他のレイヤーから何もインポートできず、`features` は `ui` をインポートできますが `axios` はインポートできません。
- **`guide`**：エージェントが読むアドバイスです。チェックはされません。
- **`on write` / `on turn_end`**：エージェントは編集のたびに、そのファイルが違反しているルールについて知らされ、何かが失敗している状態で最初にターンを終えようとすると、修正のために差し戻されます。

チェックを実行して、プロジェクトの現状を確認します：

```sh
aspc check
```

`aspc explain` はすべてのキーワードを一覧表示し、[LANGUAGE.md](LANGUAGE.md) は言語全体を説明しています。[EXAMPLES.md](EXAMPLES.md) には、コピーして使える、より大きなスペックがあります。

<a id="3-existing-project-record-todays-breaks"></a>
## 3. 既存のプロジェクトの場合は、現在の違反を記録する

`aspc check` が今日中には直せない違反を報告した場合は、それを記録しておきます。こうすると、新しい違反だけがエージェントを止めます：

```sh
aspc baseline
```

修正済みのエントリーは `aspc baseline --prune` で取り除かれます。

<a id="4-run-aspc-init"></a>
## 4. `aspc init` を実行する

```sh
aspc init
```

上のスペックの場合、次のように出力されます：

```
updated .claude/settings.json
updated .aspc/hook.sh
updated .codex/hooks.json
updated AGENTS.md
updated CLAUDE.md
updated .git/hooks/pre-commit
```

| ファイル | 用途 |
|---|---|
| `AGENTS.md` | ルールを記したブロックで、エージェントが読みます。ファイル内のあなた自身のテキストはそのまま残ります。 |
| `CLAUDE.md` | `@AGENTS.md` の行です。これにより Claude Code がそのブロックを読み込みます。 |
| `.claude/settings.json` | Claude Code のフックとパーミッションです。 |
| `.codex/hooks.json` | Codex のフックです。 |
| `.zcode/config.json` | Z Code のフックです（`targets` に `zcode` がある場合）。 |
| `.clinerules/hooks/` | Cline のフックスクリプトです（`cline` がある場合）。 |
| `.agents/hooks.json` | Antigravity のフックです（`antigravity` がある場合）。 |
| `.opencode/plugins/aspc.js` | OpenCode のプラグインです（`opencode` がある場合）。 |
| `.aspc/hook.sh` | すべてのツールのフックが呼び出すスクリプトです。 |
| `.git/hooks/pre-commit` | 各コミットの前に `aspc check --no-cache` を実行します。 |

`aspc check` は `.aspc/cache/` に、前回の実行から変わっていないファイルの結果も保存します。このフォルダーは自分自身を git から除外し、削除しても問題ありません。`aspc check --no-cache` はキャッシュを使いません。キャッシュは git が無視するファイルを見られないので、import が指す無視されたファイルを追加または削除したときは、`.aspc/cache/` を削除して `aspc check` をもう一度実行してください。`--no-cache` だけでは全ファイルをチェックしても保存された結果はそのまま残るため、次の通常の `aspc check` がそれを再利用することがあります。

### すでに AGENTS.md がある場合

`aspc init` が書き込むのは、`<!-- BEGIN ASPC -->` と `<!-- END ASPC -->` の間にある自分のブロックだけで、ファイルの残りの部分はそのまま残ります。ブロックの最後の行は、`AGENTS.md` や `CLAUDE.md` の他の内容が aspc のルールと食い違う場合は aspc のルールに従うよう、エージェントに伝えます。リポジトリの外にあるファイル（`~/.codex/AGENTS.md` など）には一切触れません。

すべてを 1 か所にまとめたい場合は、自分で書いた文章をスペックに移せます：

```sh
aspc adopt          # 何が移動するかを表示するだけで、何も変更しません
aspc adopt --write  # 実際に移動します
```

段落やリスト項目はそれぞれ、`repo.aspc` の末尾にある 1 行の `guide:` になり、その見出しはコメントとして上に置かれます。コードブロック、表、HTML、`@file` の行は、そのまま `AGENTS.md` に残ります。`--write` は最初に `AGENTS.md` を `.aspc/AGENTS.md.bak` にコピーし、新しい guide を含めてスペックを読み込めた後にだけ、`AGENTS.md` から文章を取り除きます。終わったら新しい行に目を通してください。guide は助言なので、チェックさせたいものはルールに書き換えられます。`adopt` が読むのはルートの `AGENTS.md` だけです。

`repo.aspc` を変更したら、そのたびに `aspc init` をもう一度実行してください。aspc のものではないフック設定はそのまま残ります。

これらのファイルはご自身でコミットしてください。pre-commit フックは、人間が `ASPC_ARCHITECT=1` を設定しない限り、スペックやフック設定を変更するコミットをブロックします：

```sh
ASPC_ARCHITECT=1 git add -A && ASPC_ARCHITECT=1 git commit -m "Set up aspc"
```

<a id="5-turn-the-hooks-on-in-each-tool"></a>
## 5. 各ツールでフックを有効にする

一部のツールは、一度許可したあとでないとプロジェクトのフックを実行しません：

| ツール | やること |
|---|---|
| Claude Code | 何もしなくて構いません。起動時に `.claude/settings.json` を読み込みます。 |
| Codex | `/hooks` を実行して、プロジェクトのフックを信頼します。`aspc init` がフックを変更したあとは、もう一度行ってください。 |
| Z Code | Z Code に尋ねられたら、プロジェクトを信頼します。 |
| Cline | Cline の設定（Features）でフックを有効にします。フックには `sh` が必要なので、`sh` のない Windows では実行されません。 |
| Antigravity | ドキュメントに記載されている手順はありません。フックの承認を求められたら承認してください。 |
| OpenCode | 何もしなくて構いません。起動時に `.opencode/plugins/` からプラグインを読み込みます。 |

ツールがすでに開いていた場合は、再起動してください。

<a id="6-what-runs-automatically"></a>
## 6. 自動で実行されるもの

セットアップが済めば、誰も aspc を起動する必要はありません：

| タイミング | 起こること |
|---|---|
| エージェントの起動時 | `AGENTS.md` のルールを読みます。 |
| 各ツール呼び出しの前 | aspc がパーミッションをチェックし、スペックとフック設定を編集から保護します。`deny` があれば呼び出しは止められます。 |
| 各編集の後 | aspc が編集されたファイルをチェックします。`if check_fail: deny` があれば、エージェントは違反したルールとその修正方法をすぐに受け取り、ファイルに問題がなければ何も受け取りません。 |
| ターンの終わり | `check` があれば、まだ失敗しているものを直すために、エージェントは一度だけ差し戻されます。Cline では、タスクを完了しようとしたときにこれが起こります。 |
| `git commit` 時 | pre-commit フックが `aspc check` を実行します。 |
| プルリクエスト | `aspc diff` が新しい違反、新しい例外、スペックの変更を報告します（後述）。 |

`ask` はどのツールでも同じように動作します。アクションは、ツール自身の承認プロンプトであなたの判断を待ちます。Claude Code、Z Code、Antigravity はフックからプロンプトを表示します。Codex と OpenCode の場合は、`init` があなたの `ask` と `deny` のルールをそれぞれのパーミッション設定（`.codex/rules/aspc.rules` と、`opencode.json` の `permissions` リスト）にコピーするので、これらもプロンプトを表示します。Codex は、プロジェクトを信頼するとそれらのルールを読み込みます。これらのツールでも aspc 自身に確認させたい場合は、`config` に `native_asks: off` を追加してください。

Cline にはパーミッション設定がなく、また一部の ask はパーミッション設定に書き込めません（docs/LANGUAGE.md の「その他の確認」（Other asks）を参照）。その場合、エージェントは代わりにコードを伝えてきます：

```
Ask the user to run `aspc approve 75d00466` in their own terminal, then try
exactly the same action again.
```

ご自身のターミナルで `aspc approve 75d00466` を実行し、エージェントに続行するよう伝えてください。このコードが有効なのは、その 1 つのアクションに対して、1 回だけ、15 分間です。

たとえば、エージェントが `src/features/cart.ts` に `import axios from "axios"` と書くと、編集の直後に次の内容を受け取ります：

```
aspc rules broken in `src/features/cart.ts`:
src/features/cart.ts:1 [features] !import axios -> use src/api/client instead
```

<a id="7-add-the-ci-gate"></a>
## 7. CI のゲートを追加する

エージェントは `git commit --no-verify` でローカルの pre-commit フックをスキップできます。エージェントがスキップできないゲートは、ブランチ保護を設定した CI での `aspc diff` です。

1. `examples/github-actions-aspc.yml` を `.github/workflows/aspc.yml` にコピーします。
2. リポジトリのブランチ保護で、`aspc diff` のチェックを必須にします。
3. `*.aspc`、`.aspc/`、フック設定への変更は、CODEOWNERS などを使って人間のレビュアーに回します。

そのワークフローの先頭にあるコメントで、ワークフローが使う 2 つのレビューラベルについて説明しています。

<a id="8-changing-the-rules"></a>
## 8. ルールを変更する

エージェントは `repo.aspc`、`.aspc/`、フック設定を編集できず、それらを変更するコミットはブロックされます。ご自身で変更するには、`ASPC_ARCHITECT=1` を設定します：

```sh
# edit repo.aspc, then:
aspc init
ASPC_ARCHITECT=1 git add -A && ASPC_ARCHITECT=1 git commit -m "Update aspc rules"
```

`aspc init` は新しい設定ファイル（たとえば、ターゲットを追加したときの `.codex/hooks.json`）を書き出すことがあり、`targets:` から外したツールからは自分のフックを取り除きます。`git add -A` はそれらもステージしますが、`git commit -a` ではそれらが漏れてしまいます。他に進行中の作業がある場合は、先に `git status` を確認してください。

<a id="tools-without-hooks"></a>
## フックのないツール

`AGENTS.md` を読むエージェントであれば、どれでもルールを受け取れます。フックのないツール向けには、`aspc mcp` が `aspc_check`、`aspc_rules`、`aspc_explain` を備えた MCP サーバーを起動します。pre-commit フックと CI も引き続き適用されます。
