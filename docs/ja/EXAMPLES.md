<p align="center"><a href="../EXAMPLES.md">English</a> · <a href="../zh-CN/EXAMPLES.md">简体中文</a> · <a href="../zh-TW/EXAMPLES.md">繁體中文</a> · <a href="../ja/EXAMPLES.md">日本語</a> · <a href="../es/EXAMPLES.md">Español</a> · <a href="../pt-BR/EXAMPLES.md">Português (Brasil)</a></p>

*これは翻訳です。基準となるのは[英語版](../EXAMPLES.md)で、英語版のほうが新しい場合があります。*

<a id="aspc-examples-agentsmd-vs-aspc"></a>
# aspc の例：AGENTS.md と aspc の比較

以下の各例では、素の `AGENTS.md` に書くようなルールのセットを取り上げ、同じルールを aspc で書き、何が変わるかを示します。ここにある aspc のスペックはすべて aspc 0.13.0 で読み込めるもので、示している出力は実際に実行したときに aspc が出力したものです。

要点をまとめると：

- **AGENTS.md はアドバイスです。** エージェントはそれを一度読み、覚えていれば従います。逸脱しても、それを知らせるものは何もありません。
- **aspc はチェックされます。** ルールは各編集の後、各ターンの終わり、コミット時、そして CI で実行されます。エージェントがルールについて知らされるのは、それに違反したときだけです。
- **エージェントが読む量が減ります。** aspc がフックや設定を通じて強制するルールは、エージェントのコンテキストに届きません。以下の「エージェントが読む量」は、セッションの開始時に各バージョンがエージェントの前に置く文字数を数えたものです（1 トークンあたり約 4 文字）。

目次：

1. [レイヤー構成のアプリ](#1-a-layered-app)
2. [コマンドのガード](#2-guarding-commands)
3. [必要なときだけのコンテキストと引き継ぎ](#3-context-on-demand-and-hand-offs)
4. [新しいコードの前に計画を立てる](#4-plan-before-new-code)
5. [共有ルールを持つモノレポ](#5-a-monorepo-with-shared-rules)
6. [既存のリポジトリに aspc を導入する](#6-adopting-aspc-in-an-existing-repo)
7. [組み合わせる：デスクトップアプリ](#7-putting-it-together-a-desktop-app)
8. [スペックを複数のファイルに分割する](#8-splitting-a-spec-across-files)
9. [連携のパターン](#9-patterns-for-chaining)

<a id="1-a-layered-app"></a>
## 1. レイヤー構成のアプリ

デザインシステムと、その上に構築されたフィーチャー、さらにその上のアプリシェルです。

**AGENTS.md の場合**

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

**aspc の場合**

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

**何が変わるか**

- **エージェントはすぐに知らされます。** エージェントがフィーチャー内に `<button onClick={() => fetch("/pay")}>` と書くと、編集フックが次の内容を送ります：

  ```
  aspc rules broken in `src/features/Pay.tsx`:
  src/features/Pay.tsx:1 [features] !ast <button -> use ui/* (id: raw-elements)
  src/features/Pay.tsx:1 [features] !ast fetch( -> call the api client in src/app/api.ts
  ```

- **他の場所での逸脱も捕まえます。** ui のファイルがフィーチャーをインポートした場合、それが書き込みフックからは見えない Bash による編集であっても、ターン終了時のチェックが `src/ui/X.tsx:1 [ui] uses ../features/Pay (in layer features, not in: none)` でエージェントを止めます。
- **テストは意味があるときだけ実行されます**：`run test` は features での編集の後に、しかもファイルに問題がないときだけ実行されます。
- **ルールが自分自身をテストします**：後で誰かが `<button` のパターンを壊してしまった場合、`fails` の例によってスペックの読み込みが止まります。
- **エージェントが読む量：** AGENTS.md 版は約 640 文字、aspc のブロックは約 690 文字です。ここでは両者はほぼ同じです。エージェントはレイヤールールを最初から知っておくべきだからです。違いは、aspc がそれをチェックすることです。

<a id="2-guarding-commands"></a>
## 2. コマンドのガード

**AGENTS.md の場合**

```md
- Never read .env files.
- Never run rm -rf.
- Ask me before any force push.
- Ask me before adding a dependency, and say which package and why.
```

**aspc の場合**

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

**何が変わるか**

- **実行前にブロックされます。** `rm -rf build` は拒否され、`git push --force` と `pnpm add lodash` はあなたの OK を待ちます。素の `npm install` や `ls` は何も言われずに通ります。
- **`.env` のルールはパーミッションになります。** `.claude/settings.json` に書き込まれるので、Claude Code 自身が読み取りを拒否します。
- **エージェントが読む量：** AGENTS.md では約 150 文字です。aspc では、これらのルールはどれも AGENTS.md のブロックに入りません。エージェントがメッセージを目にするのは、これらのコマンドのいずれかを試みたときだけです。

<a id="3-context-on-demand-and-hand-offs"></a>
## 3. 必要なときだけのコンテキストと引き継ぎ

FFI 境界の向こう側に Rust のコードを持つ Tauri アプリです。FFI に関するメモはエージェントが Rust で作業するときにだけ意味があるので、すべてのセッションに置いておくべきではありません。

**AGENTS.md の場合**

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

**aspc の場合**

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

**何が変わるか**

- **メモは必要なときに届きます。** エージェントが Rust のファイルを読むと、`inject` が `docs/ffi.md` のテキストを追加し、native のルールを再度示すので、そこで作業を始めるときに内容が新鮮な状態になります。フィーチャーのファイルを読んでも何も追加されず、FFI のメモが AGENTS.md に置かれることはありません。
- **1 つの `rule` がすべてを振り分けます。** `area(path)` は一度だけ書かれ、両方のフックで使われます。
- **引き継ぎは順番どおりに行われます。** 問題のない Rust の編集には「Delegate to the `ffi-reviewer` sub-agent: Review this FFI change, src-tauri/src/lib.rs」が送られます。`.unwrap()` を追加する Rust の編集は先にブロックされるので、レビュアーが目にするのは、既にルールに従っているコードだけです。
- **フォールバックが組み込まれています。** `ffi-reviewer` エージェントがインストールされていなければ、代わりに `or` の後ろのテキストが送られます。
- **エージェントが読む量：** AGENTS.md では約 390 文字、aspc のブロックでは約 400 文字です。aspc のブロックはレイヤールールを含みますが、FFI のメモや引き継ぎは含みません。

<a id="4-plan-before-new-code"></a>
## 4. 新しいコードの前に計画を立てる

新しいフィーチャーのファイルは、合意した計画から始めます。ここでは grill-me スキル（計画についてのインタビュー）をゲートとして使います。

**AGENTS.md の場合**

```md
- Before creating a new file in src/features, interview me about the plan
  with the grill-me skill and write it to docs/plans/current.md.
- Once a plan exists, follow it and update it if it changes.
```

**aspc の場合**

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

**何が変わるか**

- **ゲートが実際に機能します。** 計画がない状態で `src/features/Cart.ts` を作成しようとすると、「Use the `grill-me` skill: Interview the user, then write the agreed plan to docs/plans/current.md」とともに拒否されます。
- **既存のファイルの編集は何も言われずに通ります。** `not exists(path)` は新しいファイルにだけマッチするからです。
- **計画ができたら**、新しいファイルは、計画に従うようにというリマインダーとともに通ります。
- 計画は `.aspc/` の外に置いてください。aspc はエージェントがそのフォルダーを編集するのを止めます。
- 公開されている grill-me は、あなたしか起動できません（`/grill-me`）。エージェントが起動できるようにするには、それを `.claude/skills/grill-me/` にコピーし、`disable-model-invocation: true` を削除してください。

<a id="5-a-monorepo-with-shared-rules"></a>
## 5. 共有ルールを持つモノレポ

各パッケージは独自のルールを持ち、セキュリティのルールはすべての場所に適用されます。

**AGENTS.md の場合**（パッケージごとに 1 ファイル、加えてルートに 1 ファイル）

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

**aspc の場合**

`specs/security.aspc`（共有）：

```aspc
layer secrets **/*.ts, **/*.tsx:
  !ast document.cookie, localStorage -> "use the session helper in packages/web/src/session.ts"
  !regex (api|secret)_?key\s*=\s*["'] -> "read it from the environment" as hardcoded-key
    fails ts: "const api_key = \"abc\";"
    passes ts: "const apiKey = process.env.API_KEY;"
```

ルートの `repo.aspc`：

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

**何が変わるか**

- **ネストしたスペックは自動的に見つかります。** 各パッケージの glob はそのパッケージ自身のフォルダーからの相対パスで、そのフックはそのパッケージ自身のファイルに対してだけ実行されます。
- **共有ルールは一度だけ書き**、必要な場所で読み込みます。
- **テストは各ターンの終わりに実行されます：** `check` の後、`run test` が `pnpm -r test` を実行し、失敗があればエージェントに伝えます。`check` と同じく差し戻すのは多くても 1 回なので、そのターンで修正が再テストされることはありません。CI でもテストを実行してください。
- **1 回のチェックでリポジトリ全体をカバーします：**

  ```
  packages/api/src/routes/r.ts:1 [api] !import react -> the api has no UI code
  packages/api/src/routes/r.ts:2 [secrets] !regex (api|secret)_?key\s*=\s*["'] -> read it from the environment (id: hardcoded-key)
  packages/web/src/pages/P.tsx:2 [web-pages] uses ../../../api/src/db (in layer api, not in: none) -> call the api over HTTP with src/lib/client.ts
  ```

- AGENTS.md が複数ある場合、エージェントがパッケージのルールを目にするのは、使っているツールがそのファイルを読み込んだときだけです。aspc は、エージェントがどこで作業していても、すべてのファイルをチェックします。
- `uses none` は、pages を api を含む他のすべてのレイヤーから切り離します。`secrets` はすべてのファイルを対象にしますが、インポート元のファイルも含んでいるレイヤーは `uses` では数に入らないので、`../lib/client` は引き続き問題ありません。

<a id="6-adopting-aspc-in-an-existing-repo"></a>
## 6. 既存のリポジトリに aspc を導入する

既にいくつかのルールに違反しているリポジトリです。素の AGENTS.md には実質的に同等のものがありません。いちばん近いのは「これ以上悪くしない」ですが、それをチェックするものは何もありません。

**aspc の場合**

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

**何が変わるか**

- **新しい違反だけが失敗します。** `aspc baseline` の後は、`Old.tsx` にある古い `<button>` はパスし、新しく書いたものは失敗します。
- **例外は意図的なものになります。** 1 つのコメントで、理由を添えて 1 つの違反を許可します：

  ```tsx
  // aspc-allow raw-button: the payment embed needs a native button
  export const Pay = () => <button>Pay</button>;
  ```

  `aspc check --exceptions` はそれを一覧表示し、CI の `aspc diff` は、レビュアーが許可するまでそれを新しい例外として報告します：

  ```
  src/features/Pay.tsx:2 [features] new exception: !ast <button allowed with `aspc-allow raw-button`: the payment embed needs a native button (pass --allow-exceptions once reviewed)
  ```

- **エージェントは違反を隠せません。** `aspc-allow` コメントを追加したり、新しいベースラインを記録したりする前に、エージェントはあなたに確認しなければなりません。

<a id="7-putting-it-together-a-desktop-app"></a>
## 7. 組み合わせる：デスクトップアプリ

SolidJS のフロントエンドと Rust のバックエンドを持つ Tauri アプリです。この 1 つのスペックで、aspc の機能の大半を連携させています。`uses` によるレイヤーの連鎖、インポートの許可リスト、ロックされた API 境界、ルール id とセルフテスト、ファイルの種類ごとの制限、コマンドのガード、計画のゲート、読み取り時のコンテキスト、チェックしてから動く書き込みフック、フォールバック付きのサブエージェントへの引き継ぎ、そして各ターンの終わりの最終チェックです。

レイヤーは連鎖を形作ります。`features` は `ui` と `state` を使え、`state` は `ipc` を使え、バックエンドとやり取りするのは `ipc` だけです。

**AGENTS.md の場合**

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

**aspc の場合**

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

**何が変わるか**

- **ここにあるルールはすべてチェックされます。** クリーンなリポジトリから始めて、いくつか悪い編集をすると、`aspc check` は次のように出力します：

  ```
  src-tauri/src/lib.rs:1 [native] !regex \.unwrap\(\) -> return an error instead of panicking (id: unwrap)
  src/features/Cart.tsx:1 [features] !import @tauri-apps/api/core -> call the backend through src/state (id: direct-ipc)
  src/features/Cart.tsx:2 [features] uses ../ipc/cart (in layer ipc, not in: ui, state)
  src/features/Cart.tsx:3 [features] !ast <button -> use ui/Button or ui/Dialog (id: raw-element)
  src/features/Cart.tsx:3 [features] !regex #[0-9a-fA-F]{6}\b -> use a colour token from ui/tokens.css (id: hex-colour)
  src/ipc/cart.ts:1 [ipc] lock signature drift on `getCart`: was `export async function getCart()`, now `export async function getCart(id: string)`
  ```

  AGENTS.md 版では、これらの一つひとつが、エージェントが覚えておかなければならない文です。
- **API 境界はロックされます。** `aspc lock` の後は、`src/ipc` のエクスポートされた関数を変更すると、人がもう一度 `aspc lock` を実行するまで失敗します。エージェントは `.aspc/` に書き込めないので、自分の変更を自分で承認することはできません。
- **各フックは 1 つの役割を、順番どおりに果たします：**
  - **`pre_tool`：** `rm -rf dist` は実行前に拒否されます。計画がない状態で `src/features/Checkout.tsx` を作成しようとすると、「Use the `grill-me` skill: Agree a plan with the user and save it to docs/plans/current.md」とともに拒否されます。既存のファイルの編集が遅くなることはありません。
  - **`read`：** Rust のファイルを開くと、docs/ffi.md がエージェントのコンテキストに追加されます。フロントエンドの作業でそれが読み込まれることはありません。
  - **`write`：** 壊れたファイルは、違反しているルールとともに最初にブロックされます。`run cargo` と `ffi-reviewer` への引き継ぎに進むのは、問題のない Rust のファイルだけです。そのサブエージェントがインストールされていなければ、エージェントは docs/ffi.md を読み直して自分で境界をチェックするよう伝えられます。問題のないフロントエンドのファイルは `run test` に進みます。
  - **`turn_end`：** Bash で変更されたファイルも含め、どこかでルールが破られている状態でエージェントが最初に作業を終えようとすると、修正のために差し戻されます。
- **`rule area(p)`** はパスを一度で振り分け、`read` と `write` の両方のフックがそれを使います。
- **セルフテスト**が id を持つ 4 つのルールを守ります。誰かがパターンを編集して何にもマッチしなくなると、スペックの読み込みが止まります。
- **例外は意図的なままです。** ルールに id があるので、`// aspc-allow raw-element: native file picker` のような 1 つのコメントで 1 つの違反を許可でき、CI の `aspc diff` がそれをレビューのために報告します。
- **エージェントが読む量：** AGENTS.md 版は約 1,490 文字で、さらに最初に読むよう指示されていれば docs/ffi.md が加わります。aspc のブロックは約 1,340 文字です。コマンドのガード、計画のゲート、FFI のメモ、テストの実行、レビューの引き継ぎはそこに入りません。エージェントがそれらについて知らされるのは、それらが該当するときだけです。

<a id="8-splitting-a-spec-across-files"></a>
## 8. スペックを複数のファイルに分割する

プラットフォームチームがデザインシステムのルールを管理しています。各アプリはそれをまるごとインポートし、その上に独自のレイヤーを追加し、共有のセキュリティとデータベースのルールを取り込みます。

**AGENTS.md の場合**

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

デザインシステムを使うアプリはどれも最初の 4 行をコピーし、プラットフォームチームが内容を変更すると、それらのコピーは少しずつ食い違っていきます。

**aspc の場合**

`specs/design-system.aspc`（プラットフォームチームが管理）：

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

他のファイルを参照する 3 つの行は、それぞれ異なることを行います：

| 行 | 取り込むもの | 名前 |
|---|---|---|
| `use specs/design-system.aspc as ds` | スペック全体：すべてのレイヤー、エイリアス、スニペット、ルール、フック。 | レイヤー、エイリアス、スニペットには `ds.` という接頭辞が付きます：`ds.tokens`、`ds.primitives`、`ds.patterns`。ルールとフックは名前がそのまま維持されます。 |
| `load secrets from specs/security.aspc` | 名前を指定した部分だけ。 | 変わりません：`secrets`。 |
| `on write` 内の `load specs/migrations.aspc` | スペック全体。ただし、マッチするファイルに対してそのフックが実行されている間だけ。 | 変わりません。 |

**何が変わるか**

- **インポートされたスペックは自分のレイヤーの連鎖を保ちます。** `design-system.aspc` の中ではレイヤーは `uses tokens` と書かれていますが、インポート後の aspc はそれを `uses ds.tokens` として読みます。そのため、プラットフォームチームはそのままの名前で書けばよく、接頭辞を意識する必要はありません。
- **ローカルのレイヤーがファイルをまたいで参照します。** `features` は `uses ds.patterns` と書いており、これは別のファイルで定義されたレイヤーです。名前が間違っていれば、ローカルのレイヤーの場合と同じく、スペックの読み込みが止まります。
- **1 回のチェックですべてをカバーします：**

  ```
  src/ds/tokens/bad.ts:1 [ds.tokens] uses ../../features/Pay (in layer features, not in: none)
  src/features/Pay.tsx:1 [secrets] !regex (api|secret)_?key\s*=\s*["'] -> read it from the environment (id: hardcoded-key)
  src/features/Pay.tsx:1 [features] uses ../ds/primitives/Box (in layer ds.primitives, not in: ds.patterns)
  ```

  `[ds.tokens]` タグは、違反したルールがどのファイルから来たかを示します。
- **マイグレーションのルールは必要なときにだけ読み込まれます。** エージェントが `db/migrations/` に書き込むまでは、それらのルールはエージェントのコンテキストに入りません。書き込むと、書き込みフックがマイグレーションのレイヤーをコンテキストに追加し、ファイルをチェックします：

  ```
  db/migrations/002.sql:1 [migrations] !regex DROP\s+TABLE -> add a new migration that renames the table instead
  ```

  `aspc check`、ひいては `turn_end` と CI は、フック内で読み込まれたルールを実行しません。CI でもそれらを強制したい場合は、トップレベルで `load migrations from specs/migrations.aspc` を使ってください。
- **同じスペックが各パッケージに合います。** インポートされたスペックの glob は、それをインポートしたスペックのフォルダーを基準に読まれます。そのため、`packages/web/repo.aspc` で `use ../../specs/design-system.aspc as ds` と書けば、`ds.tokens` は `packages/web/src/ds/tokens/**` を対象にします。
- **エージェントが読む量：** AGENTS.md 版は約 540 文字、aspc のブロックは約 650 文字で、aspc のブロックはインポートしたレイヤーを `ds.` 付きの名前で列挙します。マイグレーションのルールはそこには含まれず、エージェントがそれを目にするのはマイグレーションを書くときだけです。

<a id="9-patterns-for-chaining"></a>
## 9. 連携のパターン

フックは上から下へ実行され、各分岐は複数のことを行えます。これらは上の例で使われているパターンです。

| パターン | 例 | 用途 |
|---|---|---|
| チェックしてから動く | `if check_fail: deny` の後に `elif ...: run test` | 時間のかかる手順は、問題のないコードに対してだけ実行する。 |
| 複数のアクション | `[deny, skill.grill-me(...)]` | ブロックすると同時に、代わりに何をすべきかを伝える。 |
| rule で振り分ける | `rule area(p)` の後に `if area(path) = native:` | パスのロジックを一度だけ書き、すべてのフックで使う。 |
| フォールバック | `agent.x(...) or "do it yourself"` | サブエージェントがインストールされているかどうかに関係なく動作させる。 |
| 新しいファイルだけ | `pre_tool` での `not exists(path)` | 編集を遅くせずに、ファイルの作成をゲートする。 |
| 必要なときに読み込む | `inject layer.x` を使った `on read:` | めったに必要にならないルールを、すべてのセッションから締め出す。 |
| 共有スペック | `load x from specs/y.aspc`、ネストした `repo.aspc` | 1 つのルールを一度書いて、多くのパッケージで使う。 |
| スペック全体をインポート | `use specs/y.aspc as y` の後に `uses y.layer` | 他のチームのレイヤーを、そのチームの接頭辞付きで再利用する。 |
| セルフテスト | ルールの下の `fails:` / `passes:` | マッチしなくなったルールを捕まえる。 |
| レイヤーの連鎖 | 各レイヤーの `uses` | 依存関係を一方向にだけ流す。 |
| 境界をロック | `lock "export function *"` | API の変更に人の承認を必要とする。 |
| 最終ゲート | `on turn_end: check`、CI での `aspc diff` | フックが見逃した逸脱を捕まえる。 |

すべてのキーワードについては [LANGUAGE.md](LANGUAGE.md) を参照してください。
