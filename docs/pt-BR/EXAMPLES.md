<p align="center"><a href="../EXAMPLES.md">English</a> · <a href="../zh-CN/EXAMPLES.md">简体中文</a> · <a href="../zh-TW/EXAMPLES.md">繁體中文</a> · <a href="../ja/EXAMPLES.md">日本語</a> · <a href="../es/EXAMPLES.md">Español</a> · <a href="../pt-BR/EXAMPLES.md">Português (Brasil)</a></p>

*Esta é uma tradução. A [versão em inglês](../EXAMPLES.md) é a referência e pode ser mais recente.*

<a id="aspc-examples-agentsmd-vs-aspc"></a>
# Exemplos do aspc: AGENTS.md vs aspc

Cada exemplo abaixo pega um conjunto de regras que você poderia escrever em um
`AGENTS.md` simples, escreve as mesmas regras em aspc e mostra o que muda.
Todas as specs do aspc aqui carregam no aspc 0.13.0, e as saídas mostradas são
o que o aspc imprimiu quando o executamos.

Em resumo:

- **O AGENTS.md é um conselho.** O agente o lê uma vez e o segue se lembrar.
  Nada avisa quando ele se desvia.
- **O aspc é verificado.** As regras rodam depois de cada edição, no fim de cada
  turno, no commit e no CI. O agente só fica sabendo de uma regra quando a
  viola.
- **O agente lê menos.** Regras que o aspc aplica por meio de hooks e
  configurações nunca chegam ao contexto do agente. "O agente lê" abaixo conta
  os caracteres que cada versão coloca diante do agente no início de uma sessão
  (cerca de quatro caracteres por token).

Conteúdo:

1. [Um app em camadas](#1-a-layered-app)
2. [Protegendo comandos](#2-guarding-commands)
3. [Contexto sob demanda e delegações](#3-context-on-demand-and-hand-offs)
4. [Planejar antes de código novo](#4-plan-before-new-code)
5. [Um monorepo com regras compartilhadas](#5-a-monorepo-with-shared-rules)
6. [Adotando o aspc em um repositório existente](#6-adopting-aspc-in-an-existing-repo)
7. [Juntando tudo: um app desktop](#7-putting-it-together-a-desktop-app)
8. [Dividindo uma spec em vários arquivos](#8-splitting-a-spec-across-files)
9. [Padrões de encadeamento](#9-patterns-for-chaining)

<a id="1-a-layered-app"></a>
## 1. Um app em camadas

Um design system, features construídas sobre ele e um shell de aplicação por
cima.

**Como AGENTS.md**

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

**Como aspc**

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

**O que muda**

- **O agente é avisado na hora.** Depois que ele escreve
  `<button onClick={() => fetch("/pay")}>` em uma feature, o hook de edição
  envia:

  ```
  aspc rules broken in `src/features/Pay.tsx`:
  src/features/Pay.tsx:1 [features] !ast <button -> use ui/* (id: raw-elements)
  src/features/Pay.tsx:1 [features] !ast fetch( -> call the api client in src/app/api.ts
  ```

- **Desvios em outros lugares também são pegos.** Se um arquivo de ui importa
  uma feature, mesmo por uma edição via Bash que o hook de write nunca vê, a
  verificação de fim de turno interrompe o agente com `src/ui/X.tsx:1 [ui] uses ../features/Pay (in layer features, not in: none)`.
- **Os testes só rodam quando importam**: `run test` dispara depois de edições
  em features, e só quando o arquivo está limpo.
- **A regra testa a si mesma**: se alguém quebrar o padrão `<button` mais
  tarde, o exemplo `fails` impede a spec de carregar.
- **O agente lê:** cerca de 640 caracteres na versão AGENTS.md, cerca de 690
  no bloco do aspc. Aqui os dois ficam próximos, porque o agente deve conhecer
  as regras de camada de antemão. A diferença é que o aspc as verifica.

<a id="2-guarding-commands"></a>
## 2. Protegendo comandos

**Como AGENTS.md**

```md
- Never read .env files.
- Never run rm -rf.
- Ask me before any force push.
- Ask me before adding a dependency, and say which package and why.
```

**Como aspc**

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

**O que muda**

- **Bloqueado antes de rodar.** `rm -rf build` é negado, `git push --force` e
  `pnpm add lodash` esperam o seu ok, e `npm install` ou `ls` puros passam em
  silêncio.
- **A regra do `.env` vira uma permissão** no `.claude/settings.json`, então o
  próprio Claude Code recusa a leitura.
- **O agente lê:** cerca de 150 caracteres no AGENTS.md. No aspc, nenhuma
  dessas regras chega ao bloco do AGENTS.md; o agente só vê uma mensagem quando
  tenta um desses comandos.

<a id="3-context-on-demand-and-hand-offs"></a>
## 3. Contexto sob demanda e delegações

Um app Tauri com código Rust por trás de uma fronteira FFI. As notas de FFI só
importam quando o agente trabalha em Rust, então não deveriam ficar em toda
sessão.

**Como AGENTS.md**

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

**Como aspc**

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

**O que muda**

- **As notas chegam quando são necessárias.** Quando o agente lê um arquivo
  Rust, o `inject` adiciona o texto de `docs/ffi.md` e repete as regras de
  native, para que estejam frescas quando ele começar a trabalhar ali. Ler um
  arquivo de feature não adiciona nada, e as notas de FFI nunca ficam no
  AGENTS.md.
- **Uma única `rule` roteia tudo.** `area(path)` é escrita uma vez e usada
  pelos dois hooks.
- **As delegações acontecem em ordem.** Uma edição limpa em Rust recebe
  "Delegate to the `ffi-reviewer` sub-agent: Review this FFI change,
  src-tauri/src/lib.rs". Uma edição em Rust que adiciona `.unwrap()` é
  bloqueada antes, então o revisor só vê código que já segue as regras.
- **Fallbacks vêm embutidos.** Se o agente `ffi-reviewer` não estiver
  instalado, o texto depois de `or` é enviado no lugar.
- **O agente lê:** cerca de 390 caracteres no AGENTS.md, cerca de 400 no bloco
  do aspc, que contém as regras de camada, mas não as notas de FFI nem as
  delegações.

<a id="4-plan-before-new-code"></a>
## 4. Planejar antes de código novo

Novos arquivos de feature começam a partir de um plano combinado. Isto usa a
skill grill-me (uma entrevista sobre o plano) como barreira.

**Como AGENTS.md**

```md
- Before creating a new file in src/features, interview me about the plan
  with the grill-me skill and write it to docs/plans/current.md.
- Once a plan exists, follow it and update it if it changes.
```

**Como aspc**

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

**O que muda**

- **A barreira é real.** Criar `src/features/Cart.ts` sem um plano é negado,
  com "Use the `grill-me` skill: Interview the user, then write the agreed plan
  to docs/plans/current.md".
- **Edições em arquivos existentes passam em silêncio**, porque
  `not exists(path)` só corresponde a arquivos novos.
- **Depois que o plano existe**, novos arquivos passam com um lembrete para
  segui-lo.
- Mantenha os planos fora de `.aspc/`: o aspc impede os agentes de editar essa
  pasta.
- A grill-me publicada só pode ser iniciada por você (`/grill-me`). Para deixar
  o agente iniciá-la, copie-a para `.claude/skills/grill-me/` e remova
  `disable-model-invocation: true`.

<a id="5-a-monorepo-with-shared-rules"></a>
## 5. Um monorepo com regras compartilhadas

Cada pacote tem as próprias regras, e as regras de segurança valem em todo
lugar.

**Como AGENTS.md** (um arquivo por pacote, mais um na raiz)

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

**Como aspc**

`specs/security.aspc`, compartilhado:

```aspc
layer secrets **/*.ts, **/*.tsx:
  !ast document.cookie, localStorage -> "use the session helper in packages/web/src/session.ts"
  !regex (api|secret)_?key\s*=\s*["'] -> "read it from the environment" as hardcoded-key
    fails ts: "const api_key = \"abc\";"
    passes ts: "const apiKey = process.env.API_KEY;"
```

`repo.aspc` na raiz:

```aspc
cmds:
  test: pnpm -r test
load secrets from specs/security.aspc
on turn_end:
  check
  run test
```

`packages/web/repo.aspc`:

```aspc
layer web-pages src/pages/**/*.tsx:
  uses none -> "call the api over HTTP with src/lib/client.ts"
on write:
  if check_fail: deny
```

`packages/api/repo.aspc`:

```aspc
layer api src/**/*.ts:
  !import react, solid-js -> "the api has no UI code"
on write:
  if check_fail: deny
```

**O que muda**

- **Specs aninhadas são encontradas automaticamente.** Os globs de cada pacote
  são relativos à própria pasta, e os hooks dele só rodam para os próprios
  arquivos.
- **Regras compartilhadas são escritas uma vez** e carregadas onde são
  necessárias.
- **Os testes rodam no fim de cada turno:** depois de `check`, `run test`
  roda `pnpm -r test` e avisa o agente de qualquer falha. Como o `check`, ele
  manda o agente de volta no máximo uma vez, então a correção não é testada de
  novo nesse turno; rode os testes no CI também.
- **Uma única verificação cobre o repositório:**

  ```
  packages/api/src/routes/r.ts:1 [api] !import react -> the api has no UI code
  packages/api/src/routes/r.ts:2 [secrets] !regex (api|secret)_?key\s*=\s*["'] -> read it from the environment (id: hardcoded-key)
  packages/web/src/pages/P.tsx:2 [web-pages] uses ../../../api/src/db (in layer api, not in: none) -> call the api over HTTP with src/lib/client.ts
  ```

- Com vários arquivos AGENTS.md, o agente só vê as regras de um pacote se a
  ferramenta dele carregar esse arquivo. O aspc verifica cada arquivo, onde quer
  que o agente esteja trabalhando.
- `uses none` mantém as páginas longe de todas as outras camadas, inclusive a
  da api. `secrets` cobre todos os arquivos, mas uma camada que também contém o
  arquivo que importa não conta para `uses`, então `../lib/client` continua
  ok.

<a id="6-adopting-aspc-in-an-existing-repo"></a>
## 6. Adotando o aspc em um repositório existente

Um repositório que já viola algumas regras. O AGENTS.md simples não tem um
equivalente real; o mais próximo é "não piore as coisas", o que nada verifica.

**Como aspc**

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

**O que muda**

- **Só violações novas falham.** Depois do `aspc baseline`, o `<button>` antigo
  em `Old.tsx` passa, e um novo falha.
- **As exceções são deliberadas.** Um comentário libera uma única violação, com
  um motivo:

  ```tsx
  // aspc-allow raw-button: the payment embed needs a native button
  export const Pay = () => <button>Pay</button>;
  ```

  O `aspc check --exceptions` a lista, e o `aspc diff` no CI a informa como uma
  nova exceção até que um revisor a libere:

  ```
  src/features/Pay.tsx:2 [features] new exception: !ast <button allowed with `aspc-allow raw-button`: the payment embed needs a native button (pass --allow-exceptions once reviewed)
  ```

- **Os agentes não conseguem esconder violações.** Eles precisam perguntar a
  você antes de adicionar um comentário `aspc-allow` ou registrar um novo
  baseline.

<a id="7-putting-it-together-a-desktop-app"></a>
## 7. Juntando tudo: um app desktop

Um app Tauri com frontend em SolidJS e backend em Rust. Esta única spec
encadeia a maior parte do aspc: uma cadeia de camadas com `uses`, uma lista de
imports permitidos, uma fronteira de API travada, ids de regra e autotestes,
limites por tipo de arquivo, proteções de comandos, uma barreira de
planejamento, contexto na leitura, um hook de write que verifica e depois age,
uma delegação a subagente com fallback e uma verificação final no fim de cada
turno.

As camadas formam uma cadeia: `features` pode usar `ui` e `state`, `state` pode
usar `ipc`, e só `ipc` fala com o backend.

**Como AGENTS.md**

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

**Como aspc**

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

**O que muda**

- **Todas as regras aqui são verificadas.** Partindo de um repositório limpo,
  algumas edições ruins geram isto no `aspc check`:

  ```
  src-tauri/src/lib.rs:1 [native] !regex \.unwrap\(\) -> return an error instead of panicking (id: unwrap)
  src/features/Cart.tsx:1 [features] !import @tauri-apps/api/core -> call the backend through src/state (id: direct-ipc)
  src/features/Cart.tsx:2 [features] uses ../ipc/cart (in layer ipc, not in: ui, state)
  src/features/Cart.tsx:3 [features] !ast <button -> use ui/Button or ui/Dialog (id: raw-element)
  src/features/Cart.tsx:3 [features] !regex #[0-9a-fA-F]{6}\b -> use a colour token from ui/tokens.css (id: hex-colour)
  src/ipc/cart.ts:1 [ipc] lock signature drift on `getCart`: was `export async function getCart()`, now `export async function getCart(id: string)`
  ```

  Na versão AGENTS.md, cada uma dessas é uma frase que o agente precisa
  lembrar.
- **A fronteira de API é travada.** Depois do `aspc lock`, alterar uma função
  exportada em `src/ipc` falha até que uma pessoa rode `aspc lock` de novo. Os
  agentes não podem escrever em `.aspc/`, então não conseguem aprovar a própria
  mudança.
- **Cada hook faz um trabalho, em ordem:**
  - **`pre_tool`:** `rm -rf dist` é negado antes de rodar. Criar
    `src/features/Checkout.tsx` sem um plano é negado com "Use the `grill-me`
    skill: Agree a plan with the user and save it to docs/plans/current.md".
    Edições em arquivos existentes não ficam mais lentas.
  - **`read`:** abrir um arquivo Rust adiciona o docs/ffi.md ao contexto do
    agente. O trabalho no frontend nunca o carrega.
  - **`write`:** um arquivo com violações é bloqueado primeiro, com as regras
    que ele viola. Só um arquivo Rust limpo segue para o `run cargo` e para a
    delegação ao `ffi-reviewer`. Se esse subagente não estiver instalado, o
    agente é orientado a reler o docs/ffi.md e verificar a fronteira ele mesmo.
    Um arquivo de frontend limpo segue para o `run test`.
  - **`turn_end`:** na primeira vez que o agente tenta terminar enquanto
    qualquer regra estiver violada em qualquer lugar, incluindo arquivos
    alterados via Bash, ele é mandado de volta para corrigir.
- **`rule area(p)`** classifica os caminhos uma vez, e os hooks `read` e
  `write` a usam.
- **Autotestes** protegem as quatro regras com id: se alguém editar um padrão
  de forma que ele não corresponda a nada, a spec para de carregar.
- **As exceções continuam deliberadas.** Como as regras têm id, um comentário
  como `// aspc-allow raw-element: native file picker` libera uma única
  violação, e o `aspc diff` no CI a informa para revisão.
- **O agente lê:** cerca de 1,490 caracteres na versão AGENTS.md, mais o
  docs/ffi.md se o agente for orientado a lê-lo de antemão. O bloco do aspc tem
  cerca de 1,340 caracteres. As proteções de comandos, a barreira de
  planejamento, as notas de FFI, as execuções de teste e a delegação de revisão
  nunca chegam a ele; o agente só fica sabendo delas quando se aplicam.

<a id="8-splitting-a-spec-across-files"></a>
## 8. Dividindo uma spec em vários arquivos

Um time de plataforma é dono das regras do design system. Cada app as importa
por inteiro, adiciona as próprias camadas por cima e traz regras compartilhadas
de segurança e de banco de dados.

**Como AGENTS.md**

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

Todo app que usa o design system copia as quatro primeiras linhas, e as cópias
divergem quando o time de plataforma as altera.

**Como aspc**

`specs/design-system.aspc`, mantido pelo time de plataforma:

```aspc
layer tokens src/ds/tokens/**:
  uses none
layer primitives src/ds/primitives/**:
  uses tokens
layer patterns src/ds/patterns/**:
  uses primitives, tokens
  !ast style= -> "use tokens, not inline styles"
```

`specs/security.aspc`:

```aspc
layer secrets src/**/*.ts, src/**/*.tsx:
  !regex (api|secret)_?key\s*=\s*["'] -> "read it from the environment" as hardcoded-key
```

`specs/migrations.aspc`:

```aspc
layer migrations db/migrations/**:
  !regex DROP\s+TABLE -> "add a new migration that renames the table instead"
```

`repo.aspc`:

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

As três linhas que alcançam outros arquivos fazem, cada uma, algo diferente:

| Linha | O que ela traz | Nomes |
|---|---|---|
| `use specs/design-system.aspc as ds` | A spec inteira: todas as camadas, aliases, snippets, rules e hooks. | Camadas, aliases e snippets ganham o prefixo `ds.`: `ds.tokens`, `ds.primitives`, `ds.patterns`. Rules e hooks mantêm os nomes. |
| `load secrets from specs/security.aspc` | Só as partes nomeadas. | Inalterados: `secrets`. |
| `load specs/migrations.aspc` dentro de `on write` | A spec inteira, mas só enquanto esse hook roda para um arquivo correspondente. | Inalterados. |

**O que muda**

- **A spec importada mantém a própria cadeia de camadas.** Dentro de
  `design-system.aspc` as camadas dizem `uses tokens`; depois do import, o aspc
  lê isso como `uses ds.tokens`, então o time de plataforma escreve nomes
  simples e nunca precisa saber do prefixo.
- **Camadas locais apontam para outros arquivos.** `features` diz
  `uses ds.patterns`, que é uma camada definida em outro arquivo. Um nome
  errado impede a spec de carregar, igual a um nome local.
- **Uma única verificação cobre tudo:**

  ```
  src/ds/tokens/bad.ts:1 [ds.tokens] uses ../../features/Pay (in layer features, not in: none)
  src/features/Pay.tsx:1 [secrets] !regex (api|secret)_?key\s*=\s*["'] -> read it from the environment (id: hardcoded-key)
  src/features/Pay.tsx:1 [features] uses ../ds/primitives/Box (in layer ds.primitives, not in: ds.patterns)
  ```

  A tag `[ds.tokens]` mostra de qual arquivo veio a regra violada.
- **As regras de migration só carregam quando necessário.** Elas ficam fora do
  contexto do agente até que ele escreva em `db/migrations/`. Aí o hook de write
  adiciona a camada de migrations ao contexto e verifica o arquivo:

  ```
  db/migrations/002.sql:1 [migrations] !regex DROP\s+TABLE -> add a new migration that renames the table instead
  ```

  O `aspc check`, e portanto o `turn_end` e o CI, não executam regras
  carregadas em um hook. Use um `load migrations from specs/migrations.aspc` de
  nível superior se o CI também precisar aplicá-las.
- **A mesma spec serve para cada pacote.** Os globs de uma spec importada são
  lidos a partir da pasta da spec que a importa. Então o
  `packages/web/repo.aspc` pode dizer
  `use ../../specs/design-system.aspc as ds`, e `ds.tokens` passa a cobrir
  `packages/web/src/ds/tokens/**`.
- **O agente lê:** cerca de 540 caracteres na versão AGENTS.md, cerca de 650 no
  bloco do aspc, que lista as camadas importadas com os nomes `ds.`. A regra de
  migration não está nele; o agente só a vê quando escreve uma migration.

<a id="9-patterns-for-chaining"></a>
## 9. Padrões de encadeamento

Os hooks rodam de cima para baixo, e cada ramo pode fazer várias coisas. Estes
são os padrões usados acima.

| Padrão | Exemplo | Use para |
|---|---|---|
| Verificar, depois agir | `if check_fail: deny` e depois `elif ...: run test` | Rodar passos mais lentos só em código limpo. |
| Várias ações | `[deny, skill.grill-me(...)]` | Bloquear e dizer o que fazer no lugar, em um único passo. |
| Rotear com uma rule | `rule area(p)` e depois `if area(path) = native:` | Escrever a lógica de caminhos uma vez e usá-la em todos os hooks. |
| Fallback | `agent.x(...) or "do it yourself"` | Funcionar com ou sem um subagente instalado. |
| Só arquivos novos | `not exists(path)` em `pre_tool` | Controlar a criação sem deixar edições mais lentas. |
| Carregar sob demanda | `on read:` com `inject layer.x` | Manter regras raramente necessárias fora de todas as sessões. |
| Specs compartilhadas | `load x from specs/y.aspc`, `repo.aspc` aninhado | Escrever uma regra uma vez para muitos pacotes. |
| Importar uma spec inteira | `use specs/y.aspc as y`, depois `uses y.layer` | Reutilizar as camadas de outro time sob o prefixo delas. |
| Autotestes | `fails:` / `passes:` sob uma regra | Pegar uma regra que deixou de corresponder. |
| Cadeia de camadas | `uses` em cada camada | Fazer as dependências fluírem em um só sentido. |
| Travar uma fronteira | `lock "export function *"` | Fazer mudanças de API exigirem a aprovação de uma pessoa. |
| Barreira final | `on turn_end: check`, `aspc diff` no CI | Pegar desvios que os hooks não viram. |

Veja o [LANGUAGE.md](LANGUAGE.md) para todas as palavras-chave.
