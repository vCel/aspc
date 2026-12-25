<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/logo-dark.svg">
    <img alt="aspc" src="docs/assets/logo-light.svg" width="620">
  </picture>
</h1>

<p align="center">
  <a href="https://github.com/vCel/aspc/actions/workflows/rust.yml"><img alt="CI" src="https://github.com/vCel/aspc/actions/workflows/rust.yml/badge.svg"></a>
  <a href="LICENSE"><img alt="ライセンス: MIT" src="docs/assets/badge-license.svg"></a>
  <a href="Cargo.toml"><img alt="Rust 2024 エディション" src="docs/assets/badge-rust.svg"></a>
  <a href="CHANGELOG.md"><img alt="バージョン 0.13.0" src="docs/assets/badge-version.svg"></a>
  <a href="docs/ja/GETTING_STARTED.md"><img alt="6 つのコーディングツールに対応" src="docs/assets/badge-agents.svg"></a>
</p>

<p align="center"><a href="README.md">English</a> · <a href="README.zh-CN.md">简体中文</a> · <a href="README.zh-TW.md">繁體中文</a> · <a href="README.ja.md">日本語</a> · <a href="README.es.md">Español</a> · <a href="README.pt-BR.md">Português (Brasil)</a></p>

*これは翻訳です。基準となるのは[英語版](README.md)で、英語版のほうが新しい場合があります。*

aspc（Agent Spec）は、コーディングエージェントをあなたのアーキテクチャの内側にとどめます。ルールを `repo.aspc` に一度書くだけで、aspc はすべてのファイルをそのルールに照らしてチェックし、エージェントの作業中に違反をフィードバックし、CI でプルリクエストをゲートします。

<p align="center">
  <img alt="ターミナルのデモ：aspc check がフィーチャー内の素の button と fetch 呼び出しを報告し、修正後にはパスする様子" src="docs/assets/demo.svg" width="880">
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

このスペックでは、フィーチャー内に素の `<button>` を書いたエージェントは、編集の直後に `!ast <button -> use ui/Button` と伝えられ、ファイルがまだルールに違反していればターンの終わりに止められます。

<a id="what-it-does"></a>
## 何をするのか

- **コードをチェック**：インポート、JSX タグ、呼び出し、パターン（`import`、`!import`、`!ast`、`!regex`）、どのレイヤーがどのレイヤーを使えるか（`uses`）、関数とファイルのサイズ（`limit`）、ロックされたシグネチャ（`lock`）、必須のテスト（`test`）をチェックします。コードは JS、TS、TSX、Rust、Python について tree-sitter でパースされます。
- **エージェントの作業中に強制**：`aspc init` は Claude Code、Codex、Z Code、Cline、Antigravity、OpenCode 向けのフックを書き出します（どれを使うかは `targets:` で選びます）。そのため、違反は編集のたびに、そして各ターンの終わりに報告されます。1 つのスペックがそのすべてで動作します。
- **エージェントのコンテキストを小さく保つ**：`aspc init` はルールを `AGENTS.md` 内のブロックに一度だけ書き込みます（`CLAUDE.md` からリンクされます）。コードがルールに従っている間、フックは何も送らず、`aspc explain <keyword>` はキーワードを 1 つずつ説明します。
- **プルリクエストをゲート**：`aspc diff` は、新しい違反、新しい例外、スペックへの変更だけを報告します。
- **既存のリポジトリにもなじむ**：`aspc baseline` は既にある違反を記録するので、新しい違反だけが失敗になります。
- **例外を見える化**：id を持つルールは `// aspc-allow <id>: reason` で一度だけ許可でき、CI は新しい例外をすべて一覧表示します。
- **自分のルールを自分でテスト**：ルールの下に書いた `fails:` と `passes:` の例は、スペックが読み込まれるたびに実行されます。

<a id="agentsmd-vs-aspc"></a>
## AGENTS.md と aspc の比較

同じルールを 2 通りの書き方で示します（[完全な例](docs/ja/EXAMPLES.md#1-a-layered-app)）：

<table>
<tr><th>素の AGENTS.md</th><th>repo.aspc</th></tr>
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
<td valign="top">エージェントはルールを読み、覚えていればそれに従います。</td>
<td valign="top">エージェントは同じルールを読み、さらにすべての編集がチェックされます。違反はすぐにエージェントへ返され、新しい違反は CI を失敗させます。</td>
</tr>
</table>

<a id="how-it-works"></a>
## 仕組み

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/how-it-works-dark.svg">
    <img alt="aspc init は repo.aspc を、AGENTS.md のブロック、6 つのコーディングツール向けのフック、pre-commit フックに変換します。フックはエージェントの作業中に各編集をチェックし、aspc diff は CI でプルリクエストをチェックします。" src="docs/assets/how-it-works-light.svg" width="900">
  </picture>
</p>

<a id="get-started"></a>
## はじめに

[docs/ja/GETTING_STARTED.md](docs/ja/GETTING_STARTED.md) では、インストール、最初のスペック、ツールごとの `aspc init`、そしてその後に自動で実行される内容を順に説明しています。

<a id="install"></a>
## インストール

aspc は Rust 製のプログラムです。ビルドには Rust と C コンパイラ（tree-sitter の文法のため）が必要です。

```sh
cargo install --path .
```

<a id="quick-start"></a>
## クイックスタート

```sh
aspc check                # check the repo against repo.aspc
aspc baseline             # in an existing repo: accept today's breaks
aspc init                 # write AGENTS.md, hook settings for each tool, pre-commit hook
aspc explain              # list keywords; `aspc explain uses` for one
aspc diff --base main     # in CI: fail on new breaks only
```

`repo.aspc` を変更したら、もう一度 `aspc init` を実行してください。Claude Code 以外のツールをセットアップするには、`config` にそのツールを追加します：

```aspc
config:
  targets: claude, codex, opencode    # or: all
```
`examples/github-actions-aspc.yml` は、`aspc diff` を実行する GitHub Actions のワークフローです。

<a id="commands"></a>
## コマンド

| コマンド | 内容 |
|---|---|
| `aspc check` | すべてのファイルをレイヤールールに照らしてチェックします。 |
| `aspc diff --base <ref>` | git の ref 以降に新しく生じたものだけを報告します。CI 向けです。 |
| `aspc baseline` | 現在の違反を記録し、新しい違反だけが失敗するようにします。`--prune` は修正済みのものを取り除きます。 |
| `aspc lock` | 現在の `lock` シグネチャを承認します。 |
| `aspc compile` | `AGENTS.md` に入るブロックを出力します。 |
| `aspc init` | エージェント用ファイル、設定、フック、pre-commit フックを書き出します。 |
| `aspc adopt` | `AGENTS.md` に自分で書いた文章を、`guide:` の行としてスペックに移します。`--write` で実行します。 |
| `aspc hook <event>` | `on <event>` ブロックを実行します。`init` が書き出すフックから呼び出されます。 |
| `aspc mcp` | フックのないハーネス向けの MCP サーバーです。 |
| `aspc explain [keyword]` | 1 つのキーワードについての短い説明を表示します。 |

<a id="what-is-and-isnt-enforced"></a>
## 強制されるもの・されないもの

レイヤールール、制限、パーミッション、`deny`/`ask` フックは強制されます。`guide`、`prompt`、`inject` のテキストは、エージェントが任意で従うアドバイスです。ローカルの pre-commit フックは `--no-verify` でスキップできるため、エージェントが回避できないゲートは、ブランチ保護を設定した CI での `aspc diff` です。

<a id="numbers"></a>
## 数値

aspc 0.13.0 のリリースビルドを、Linux が動作する 4 コア 2.1 GHz の Intel Xeon クラウドマシンで計測しました。スクリプトは [bench/](bench/) にあるので、ご自身のマシンで再実行できます。

**速度。** 生成した TypeScript リポジトリを、[例 1](docs/ja/EXAMPLES.md#1-a-layered-app) のスペック（3 つのレイヤー、`uses`、インポートの許可リスト、`!ast` ルール、関数の制限）に照らしてチェックしました。features のファイル 30 個のうち 1 個にルール違反を含めています。各時間は、プロセスの起動を含む複数回の実行の中央値です。

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/speed-dark.svg">
    <img alt="aspc check は 300 ファイルで 31 ms、3,000 ファイルで 222 ms、10,000 ファイルで 683 ms かかります。ツール呼び出し前のフックは 3.5、4.5、7.5 ms、編集後のフックは 4.6、8.1、15.6 ms です。" src="docs/assets/speed-light.svg" width="900">
  </picture>
</p>

| リポジトリ | `aspc check`（リポジトリ全体） | ツール呼び出し前のフック | 編集後のフック |
|---|---|---|---|
| 300 ファイル、12k 行 | 31 ms | 3.5 ms | 4.6 ms |
| 3,000 ファイル、123k 行 | 222 ms | 4.5 ms | 8.1 ms |
| 10,000 ファイル、410k 行 | 683 ms | 7.5 ms | 15.6 ms |

`aspc check` は各ファイルの結果を `.aspc/cache/` に記録するので、何も変わっていないか 1 ファイルだけ変わった実行では、ファイルを読んでも解析するのは変わったものだけです。3,000 ファイルでは 154 ms ではなく 12 ms、10,000 ファイルでは 490 ms ではなく 30 ms です。上の表は `--no-cache` での値です。フックはツール呼び出しと編集のたびに実行されるため、ほとんどのリポジトリで 1 桁ミリ秒に収まります。プログラムの起動には約 2 ms かかります。

**エージェントが常に読む内容のサイズ。** [docs/ja/EXAMPLES.md](docs/ja/EXAMPLES.md) のルールを素の AGENTS.md として書いたものと、`aspc init` が AGENTS.md に書き込むブロックとを比べました：

| 例 | 素の AGENTS.md | aspc ブロック |
|---|---|---|
| 1. レイヤー構成のアプリ | 636 文字、109 語 | 640 文字、96 語 |
| 7. デスクトップアプリ | 1,489 文字、242 語 | 1,301 文字、174 語 |

つまり、常に読み込まれるルールのサイズは、小さなスペックではほぼ同じで、大きなスペックでは約 13% 小さくなります。これらは文字数と単語数です。トークナイザーは実行しておらず、トークン数はモデルによって異なります。より大きな節約は、エージェントが最初に読まずに済む部分にあります。例 7 の FFI ガイドのようなメモは、エージェントが該当するファイルを開いたときにだけ追加され、ルールは文章で繰り返されるのではなく、フックによって強制されます。

**バイナリ。** `aspc` のリリースビルドは 8.6 MB で、TypeScript、JavaScript、Python、Rust 用の tree-sitter 文法が組み込まれています。リンク時最適化を行い、デバッグシンボルを取り除いてビルドしています（Cargo.toml の `[profile.release]` を参照）。各文法は Cargo の feature なので、使わない言語は外せます。TypeScript だけなら 6.7 MB、文法なしなら 3.7 MB です。外した言語のファイルは、チェックされないまま通るのではなく `check` で失敗します（[docs/ja/GETTING_STARTED.md](docs/ja/GETTING_STARTED.md) を参照）。

<a id="docs"></a>
## ドキュメント

- [docs/ja/GETTING_STARTED.md](docs/ja/GETTING_STARTED.md)：エージェント向けに aspc をセットアップします。
- [docs/ja/LANGUAGE.md](docs/ja/LANGUAGE.md)：言語の完全なリファレンスです。
- [docs/ja/EXAMPLES.md](docs/ja/EXAMPLES.md)：実践的な例です。それぞれ素の AGENTS.md と比較しています。
- [CHANGELOG.md](CHANGELOG.md)：各バージョンでの変更点です。
- [repo.aspc](repo.aspc)：より大きなスペックの例です。

<a id="contributing"></a>
## コントリビュート

Issue とプルリクエストを歓迎します。変更をビルド、テストして送る方法は [CONTRIBUTING.md](CONTRIBUTING.md) を、共同作業の進め方は [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md) をご覧ください。セキュリティ上の問題を非公開で報告するには、[SECURITY.md](SECURITY.md) を参照してください。

<a id="license"></a>
## ライセンス

aspc は [MIT ライセンス](LICENSE)の下で公開されています。
