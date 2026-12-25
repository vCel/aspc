<p align="center"><a href="../LANGUAGE.md">English</a> · <a href="../zh-CN/LANGUAGE.md">简体中文</a> · <a href="../zh-TW/LANGUAGE.md">繁體中文</a> · <a href="../ja/LANGUAGE.md">日本語</a> · <a href="../es/LANGUAGE.md">Español</a> · <a href="../pt-BR/LANGUAGE.md">Português (Brasil)</a></p>

*Esta é uma tradução. A [versão em inglês](../LANGUAGE.md) é a referência e pode ser mais recente.*

<a id="the-aspc-language-v013"></a>
# A linguagem do aspc (v0.13)

O aspc lê um único arquivo de spec, o `repo.aspc`, e o transforma em três
coisas:

- **Verificações** que o `aspc check`, o `aspc diff`, o hook de pre-commit do
  git e os hooks do agente executam sobre o seu código.
- **Contexto do agente**: as regras e os guias das camadas, escritos em um
  bloco no `AGENTS.md` (e referenciados a partir do `CLAUDE.md`).
- **Configurações do harness**: permissões e hooks no `.claude/settings.json`,
  e hooks para Codex, Z Code, Cline, Antigravity e OpenCode quando
  `targets:` os menciona (seção 9).

O agente nunca precisa ler o `repo.aspc`. Ele lê o bloco compilado no
`AGENTS.md` e pode rodar `aspc explain <keyword>` para ver uma entrada curta
sobre qualquer palavra-chave que não entenda.

Conteúdo:

1. [Noções básicas do arquivo](#1-file-basics)
2. [config](#2-config)
3. [cmds](#3-cmds)
4. [use e load](#4-use-and-load)
5. [guide](#5-guide)
6. [layer](#6-layer)
7. [Regras de camada](#7-layer-rules)
8. [limit](#8-limit)
9. [on: hooks](#9-on-hooks)
10. [Condições](#10-conditions)
11. [Ações](#11-actions)
12. [rule: lógica reutilizável](#12-rule-reusable-logic)
13. [Agentes e skills](#13-agents-and-skills)
14. [Specs aninhadas](#14-nested-specs)
15. [Proteção embutida](#15-built-in-protection)
16. [Comandos](#16-commands)
17. [O que é aplicado](#17-what-gets-enforced)
18. [Configuração recomendada](#18-recommended-setup)
19. [Baseline](#19-baseline)
20. [Ids de regra e exceções](#20-rule-ids-and-exceptions)
21. [Autotestes de regras](#21-rule-self-tests)

---

<a id="1-file-basics"></a>
## 1. Noções básicas do arquivo

- Uma instrução por linha. Blocos são abertos por uma linha terminada em `:`, e
  o conteúdo deles fica indentado abaixo. Só espaços; qualquer indentação
  consistente funciona.
- `#` inicia um comentário, exceto dentro de aspas.
- Listas são separadas por vírgula: `allow: Read, Grep, Glob`.
- Coloque um item entre `"..."` ou `'...'` quando ele contiver vírgula, `#`,
  `:`, `->`, espaços, ou começar com `not `.
- Globs usam `*` (um segmento de caminho), `**` (qualquer profundidade) e
  `{a,b}`. Eles são relativos à raiz do repositório (ou à pasta de uma spec
  aninhada, veja a seção 14).
- `-> fix` depois de uma regra diz ao agente o que fazer no lugar. Isso é
  impresso em cada violação dessa regra.

Instruções de nível superior: `config:`, `cmds:`, `use`, `load`, `guide:`,
`layer`, `rule`, `on`. Qualquer outra coisa no nível superior é um erro.

<a id="2-config"></a>
## 2. config

Configurações para o harness do agente. Escritas no `.claude/settings.json` (e
nas configurações de hook das outras ferramentas) pelo `aspc init`.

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

| Chave | Significado |
|---|---|
| `model` | Modelo que o harness deve usar. |
| `allow`, `ask`, `deny` | Regras de permissão no formato do Claude Code, como `Bash(npm install:*)` ou `Read(**/.env*)`. `ask` e `deny` também são aplicados pelo próprio hook `pre_tool` do aspc. |
| `mcp` | Servidores MCP do `.mcp.json` a habilitar. |
| `hooks` | Para quais eventos registrar hooks. Padrão: todo evento que tem um bloco `on`. |
| `agents` | Subagentes que contam como disponíveis mesmo sem um arquivo em `.claude/agents/`. |
| `missing_agent` | O que `agent.x` faz quando o agente não está disponível: `self` (o próprio agente faz a tarefa, padrão), `warn` (pula com um aviso) ou `error` (bloqueia). |
| `skills` | Skills que contam como disponíveis mesmo sem um `SKILL.md`. |
| `missing_skill` | Igual a `missing_agent`, para `skill.x`. |
| `targets` | Ferramentas de programação para as quais o `aspc init` configura hooks: `claude`, `codex`, `zcode`, `cline`, `antigravity`, `opencode`, ou `all`. Padrão: `claude`. Veja [Ferramentas de programação](#coding-tools). |
| `native_asks` | `on` (padrão): o Codex e o OpenCode pedem aprovação para regras `ask` com o próprio prompt. `off`: o próprio aspc pergunta, com `aspc approve`, em todas as ferramentas. Veja [Ferramentas de programação](#coding-tools). |

Chaves desconhecidas são um erro. `max_turns` é aceito, mas ignorado (removido
na 0.3.1).

<a id="3-cmds"></a>
## 3. cmds

Comandos de shell com nome, usados por `run` nos hooks.

```aspc
cmds:
  test: npm test
  lint: "npx eslint --max-warnings 0 ."
```

`run test` executa `npm test`. Um `run` com um nome que não está aqui executa o
texto como comando.

<a id="4-use-and-load"></a>
## 4. use e load

<a id="use"></a>
### use

`use <target> as <alias>` dá um nome curto a algo. O efeito depende do alvo:

| Alvo | Efeito |
|---|---|
| Um glob, como `packages/ui/src/primitives/**` | Um alias para esse glob. Use-o em cabeçalhos de camada e em condições (`layer primitives primitives:`, `if path in primitives:`). |
| Um arquivo `.aspc` | Importa essa spec. As camadas, aliases e snippets dela são renomeados para `<alias>.<name>`; os hooks e as regras dela são adicionados como estão. |
| Qualquer outro arquivo | Um trecho de texto (snippet), para `inject <alias>` nos hooks. |

```aspc
use packages/ui/src/primitives/** as primitives
```

<a id="load-top-level"></a>
### load (nível superior)

`load <names> from <file.aspc>` copia só as camadas, aliases, snippets ou
regras nomeados de outra spec, sem renomeá-los.

```text
load primitives, classify from shared/base.aspc
```

<a id="load-in-a-hook"></a>
### load (em um hook)

`load <file.aspc>` ou `load <names> from <file.aspc>` dentro de um bloco `on` é
preguiçoso (lazy): a outra spec é lida quando a spec carrega, mas as regras
dela só chegam ao agente quando esse hook roda. Veja a seção 11.

<a id="5-guide"></a>
## 5. guide

Conselhos para o agente. Nada os verifica.

```aspc
guide: "Write clear commit messages that say why, not just what."
layer features src/features/**:
  guide: "Keep components small and named for what they show."
```

Um guide de nível superior vale para o repositório inteiro; um guide dentro de
uma camada vale para os arquivos dessa camada. Ambos são copiados para o bloco
do `AGENTS.md`, então o agente os lê no início de cada sessão. Use `prompt` em
um hook quando um lembrete só importa em um momento específico.

O `aspc adopt` transforma em guides o texto que você já tem no `AGENTS.md`.

<a id="6-layer"></a>
## 6. layer

Uma camada é um conjunto nomeado de arquivos. As regras indentadas abaixo dela
valem só para esses arquivos.

```aspc
use packages/ui/src/primitives/** as primitives
layer features packages/ui/src/features/**, not **/*.test.ts:
  uses primitives
layer primitives primitives, not **/*.test.ts:
  uses none
```

- O cabeçalho é `layer <name> <globs>:`. Os globs podem ser aliases de `use`.
- `not <glob>` exclui arquivos.
- Um arquivo pode estar em mais de uma camada; as regras de todas as camadas
  correspondentes se aplicam.

<a id="7-layer-rules"></a>
## 7. Regras de camada

Cada regra é uma linha dentro de uma camada, opcionalmente terminando em
`-> fix`, e opcionalmente em `as <id>` para que uma pessoa possa liberar
violações pontuais (veja
[Ids de regra e exceções](#20-rule-ids-and-exceptions)).

<a id="uses"></a>
### uses

De quais outras camadas os arquivos desta camada podem importar.

```aspc
layer app src/app/**:
  uses features, ui
layer features src/features/**:
  uses ui
layer ui src/ui/**:
  uses none
```

- Uma camada sempre pode importar os próprios arquivos e arquivos que não
  estão em nenhuma camada.
- Uma camada que também contém o arquivo que importa é terreno comum, não outra
  camada. Então uma camada genérica como `layer secrets **/*.ts` nunca faz o
  `uses` apontar um import; só contam as outras camadas em que o arquivo está.
- `uses none` significa nenhuma outra camada.
- Todo nome precisa ser uma camada real, e as camadas não podem depender umas
  das outras em ciclo (`a uses b`, `b uses a` é um erro quando a spec carrega).
- O aspc segue cada import até o arquivo para o qual ele aponta: imports
  relativos, arquivos `index` e `paths` do tsconfig para JS/TS; `crate::`,
  `self::` e `super::` para Rust; imports relativos e os seus próprios pacotes
  para Python. Imports que ele não consegue resolver (`extends` do tsconfig,
  pacotes de workspace pelo nome, `#[path]` do Rust) são ignorados, não
  adivinhados.

<a id="import-allowlist"></a>
### import (lista de permissões)

Os únicos módulos que os arquivos desta camada podem importar.

```aspc
layer primitives src/primitives/**:
  import solid-js, @kobalte/core, ./, ../ -> "ask before adding a dependency"
```

- `react` permite `react` e qualquer coisa abaixo dele (`react/jsx-runtime`),
  mas não `react-dom` nem `not-react`.
- `./` e `../` permitem imports relativos.
- Globs funcionam: `@kobalte/*`.
- Um import cujo nome não está escrito literalmente (`import(name)`) é
  informado como `import <dynamic>`.

<a id="import-blocklist"></a>
### !import (lista de bloqueio)

Módulos que os arquivos desta camada não podem importar. A correspondência é a
mesma de `import`.

```aspc
layer features src/features/**:
  !import @kobalte/core, motion -> primitives/*
```

<a id="ast"></a>
### !ast

Código que os arquivos desta camada não podem conter. O aspc analisa JS, TS,
TSX, Rust e Python, então comentários e strings nunca dão correspondência.

```aspc
layer features src/features/**:
  !ast <button, <dialog -> ui/Button
  !ast fetch(, document.cookie -> api/client
layer core src/**/*.rs:
  !ast dbg! -> "use tracing"
```

| Padrão | Corresponde a |
|---|---|
| `<button` | Um elemento JSX chamado `button`. |
| `fetch(` | Uma chamada a `fetch`. |
| `dbg!` | Uma chamada de macro do Rust. |
| `document.cookie` | Esse nome ou acesso a membro no código. |
| qualquer outra coisa | Uma busca de texto simples na linha. |

Arquivos que o aspc não consegue analisar (`.vue`, `.svelte`, ou com erros de
sintaxe) recebem a busca de texto simples.

<a id="regex"></a>
### !regex

Texto que os arquivos desta camada não podem conter, como uma expressão regular
aplicada linha a linha. Use para coisas que não são estrutura de código.

```aspc
layer features src/features/**:
  !regex "#[0-9a-fA-F]{3,8}" -> tokens.css
```

Um padrão sem aspas é uma única regex e pode conter aspas, como
`key\s*=\s*["']`. O padrão termina no primeiro ` ->`, então uma regex que
contém ` ->` precisa estar entre aspas. Aspas depois do `->` funcionam
normalmente.

<a id="lock"></a>
### lock

Assinaturas que não podem mudar sem aprovação.

```aspc
layer api src/api/**:
  lock "export function *", "export async function *"
```

O `aspc lock` registra as assinaturas correspondentes atuais em `.aspc/.lock`.
Depois disso, uma assinatura nova, alterada ou removida é uma violação até que
uma pessoa rode `aspc lock` de novo. Só pessoas podem escrever em `.aspc/`
(seção 15).

<a id="test"></a>
### test

Um arquivo de teste que esta camada precisa ter.

```aspc
layer features src/features/**:
  test tests/features.test.ts
```

O arquivo precisa existir. O aspc não o executa; use `run test` em um hook para
isso.

<a id="8-limit"></a>
## 8. limit

Limites de tamanho para as funções ou os arquivos de uma camada.

```aspc
layer features src/features/**:
  limit functions:
    lines: 60 -> "split it into smaller functions"
    params: 5 -> "pass an options object instead"
  limit files:
    lines: 300
```

| Bloco | Mede |
|---|---|
| `limit functions:` | `lines`, `params`, `chars` |
| `limit files:` | `lines`, `chars` |

- `lines` conta da primeira à última linha, incluindo comentários e linhas em
  branco.
- `params` não conta `self`, `cls` nem `this`.
- `chars` conta caracteres, não bytes, então cada caractere japonês conta uma
  vez.
- Funções incluem métodos e arrow functions, em JS/TS, Rust e Python.
  Arquivos `.vue` só recebem limites de arquivo.

<a id="unless"></a>
### unless

Exceções para um bloco inteiro.

```aspc
layer features src/features/**:
  limit functions unless name in render*, main or path in src/features/generated/**:
    lines: 40
  limit files unless path in **/generated/**:
    lines: 300
```

- `name in` corresponde a nomes de funções; `*` corresponde a qualquer coisa.
  Só para funções.
- `path in` corresponde a arquivos por glob.
- Junte os dois com `or`.

<a id="if--elif--else-by-file-type"></a>
### if / elif / else por tipo de arquivo

Limites diferentes para tipos de arquivo diferentes, dentro de um único bloco.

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

- `type in` recebe extensões de arquivo, com ou sem o ponto, em qualquer caixa.
- `else` cobre todo tipo não nomeado acima dele, incluindo arquivos sem
  extensão.
- Para funções, o ramo é escolhido pelo arquivo em que a função está.
- Um bloco tem ou linhas simples ou ramos, não ambos. Um `if` por bloco, e todo
  ramo precisa de pelo menos uma linha.
- A mesma medida só pode aparecer mais de uma vez em uma camada quando os tipos
  de arquivo não se sobrepõem. `lines` sob `if type in ts` e sob `else` é ok;
  `lines` em dois blocos simples é um erro.

As violações informam o ramo:
`src/features/util.ts:1 [features] limit files lines 300 for ts (file is 412 lines)`.

<a id="9-on-hooks"></a>
## 9. on: hooks

`on <event>:` executa o seu corpo quando esse evento acontece. O corpo é feito
de condições (seção 10) e ações (seção 11).

```aspc
cmds:
  test: npm test
on write:
  if path in src/**:
    run test
on turn_end:
  check
```

| Evento | Quando (Claude Code) |
|---|---|
| `pre_tool` | Antes de qualquer ferramenta rodar (`PreToolUse`). Pode negar ou perguntar. |
| `read` | Depois de um `Read` (`PostToolUse`). |
| `write` | Depois de `Write`, `Edit`, `MultiEdit` ou `NotebookEdit` (`PostToolUse`). |
| `turn_end` | Quando o agente está prestes a encerrar o turno (`Stop`). |

Qualquer outro nome de evento só roda se você mesmo chamar `aspc hook <event>`.

Uma forma de uma linha também funciona: `on pre_tool if tool = Bash and "rm -rf" in cmd: deny`.

Os hooks só fazem o que você escreve. Para verificar os arquivos editados
depois de um write, use `check_fail`, `check` ou `load` (abaixo).

<a id="coding-tools"></a>
### Ferramentas de programação

Os mesmos blocos `on` rodam em outras ferramentas de programação. `targets:` em
`config` escolhe as ferramentas, e o `aspc init` gera as configurações de hook
de cada uma:

```aspc
config:
  targets: claude, codex, zcode, cline, antigravity, opencode
```

| Ferramenta | O `init` gera | `pre_tool` | `write` / `read` | `turn_end` |
|---|---|---|---|---|
| Claude Code | `.claude/settings.json` | nega ou pergunta | feedback depois da edição | interrompe o turno uma vez |
| Codex | `.codex/hooks.json`, `.codex/rules/aspc.rules` | nega, ou pergunta com o próprio prompt do Codex | feedback depois da edição | interrompe o turno uma vez |
| Z Code | `.zcode/config.json` | nega ou pergunta | feedback depois da edição | interrompe o turno uma vez |
| Cline | `.clinerules/hooks/PreToolUse`, `PostToolUse`, `TaskComplete` | cancela a chamada de ferramenta, ou pergunta com `aspc approve` | feedback no contexto | impede a conclusão da tarefa uma vez |
| Antigravity | `.agents/hooks.json` (sob a chave `aspc`) | nega ou pergunta | feedback adicionado ao resultado da ferramenta | continua o turno uma vez |
| OpenCode | `.opencode/plugins/aspc.js`, `permissions` no `opencode.json` | bloqueia a chamada de ferramenta, ou pergunta com o próprio prompt do OpenCode | feedback adicionado à saída da ferramenta | manda o agente de volta uma vez |

Assim, toda ferramenta se comporta do mesmo jeito: um `deny` interrompe a
chamada, um `ask` espera pelo usuário, o feedback chega ao agente depois de
cada edição, e as violações de regra o mandam de volta uma vez no fim de um
turno.

**Asks no Codex e no OpenCode.** Os hooks deles não conseguem perguntar ao
usuário, então o `init` também copia as regras `ask` e `deny` de `config` para
as configurações de permissão de cada ferramenta, e a ferramenta mostra o
próprio pedido de aprovação:

- **Codex:** `.codex/rules/aspc.rules`, um `prefix_rule` por regra, com
  `prompt` para `ask` e `forbidden` para `deny`. As regras do Codex cobrem só
  comandos de shell, e só regras `Bash(<words>:*)` são convertidas com
  exatidão. O Codex carrega as regras do projeto depois que você confia no
  projeto, no início de uma sessão, então o hook só deixa um ask para o Codex
  quando o transcript da sessão foi criado depois que o arquivo de regras foi
  escrito; uma sessão iniciada antes do `init`, uma que não envia transcript,
  ou um sistema de arquivos que não guarda a data de criação usa
  `aspc approve`. O arquivo de regras também precisa continuar sendo
  exatamente o tipo de arquivo que o `init` gera (linhas de comentário e blocos
  `prefix_rule`); qualquer outra coisa nele mantém o fallback para
  `aspc approve`. Reinicie o Codex depois do `init`.
- **OpenCode:** a lista `permissions` no `opencode.json` (ou no
  `opencode.jsonc`, se ele for JSON puro), com entradas `shell`, `edit` e
  `read`. As entradas do aspc vão por último, então prevalecem sobre um `allow`
  amplo seu, e o `init` substitui as próprias entradas a cada vez em vez de
  adicionar mais. Um ask fica de fora quando você nega qualquer coisa para a
  mesma ação (`shell`, `edit`, `read`, ou um curinga como `sh*`), para que ele
  não transforme o seu `deny` em um pedido de aprovação; nesse caso, o hook do
  aspc cuida desse ask. Uma exceção: um deny seu que seja exatamente igual a um
  que o aspc escreveu é tratado como do aspc: o próximo `init` o remove e só o
  escreve de volta enquanto a spec ainda tiver esse deny. Se a spec o removeu,
  o seu deny some, e se agora a spec pede um ask para ele, você recebe um
  pedido de aprovação em vez de um deny. Use um recurso diferente no seu para
  mantê-lo. Uma
  regra de shell `prefix *` também ganha uma entrada para o comando sozinho, e
  uma regra de caminho sem pasta ganha uma para o arquivo na raiz. Se algum
  agente puder ter regras próprias que permitem a ação (em `agent` ou `agents`
  na configuração do projeto ou na sua configuração global, ou um agente em
  Markdown numa pasta `agent/` ou `agents/`, ou numa pasta abaixo delas, que
  define permissões), ou se uma pasta de configuração ou de agentes não puder
  ser lida, o hook
  mantém o ask com `aspc approve`, já que não consegue saber qual agente está
  rodando. O hook
  só repassa um ask para o OpenCode ou para o Codex enquanto as configurações
  deles ainda o contiverem, sem nada seu depois dele; caso contrário, usa-se
  `aspc approve`. Um arquivo de configuração que o init não consegue ler é
  deixado como está, e o que o aspc escreveu ali continua registrado para que
  um `init` posterior possa removê-lo. O `aspc init` em si é um passo humano:
  o hook pergunta antes de um agente executá-lo. Regras
  de caminho são convertidas quando valem em qualquer profundidade
  (`Edit(**/*.lock)`, `Read(.env)`). Este é o formato de permissões atual do
  OpenCode; versões mais antigas usavam um objeto `permission`.

O `.aspc/native.json` registra quais regras foram copiadas. Rode `aspc init` de
novo depois de alterar `ask` ou `deny`.

Antes de deixar um ask seguir para o pedido de aprovação da ferramenta, o aspc
confere se as configurações da ferramenta ainda contêm a regra: o
`.codex/rules/aspc.rules` ainda tem a sua regra `prompt`, e no OpenCode a
entrada do aspc ainda está lá, sem nenhum `allow` para o mesmo tipo de chamada
depois dela. Se alguém as editou ou removeu, o próprio aspc volta a perguntar.
Mas o aspc não consegue ver se a ferramenta em execução carregou o arquivo.
Para que o próprio aspc pergunte sempre, defina `native_asks: off`: o `init`
passa a copiar só as regras `deny`, e todo ask usa `aspc approve`, como no
Cline.

```aspc
config:
  targets: codex, opencode
  native_asks: off
```

**Outros asks.** Alguns asks não cabem em um arquivo de configuração: um
`hook` que pergunta, uma edição que adiciona uma exceção `aspc-allow`, o
`aspc baseline`, uma regra que o formato da ferramenta não consegue expressar,
um comando de shell encadeado no OpenCode, e todo ask no Cline, que não tem
configurações de permissão. Nesses casos, o aspc recusa a chamada com um código
curto:

```
aspc needs the user's OK for this: aspc config asks before `Bash(npm install:*)`
Ask the user to run `aspc approve 75d00466` in their own terminal, then try
exactly the same action again. Don't run that command yourself.
```

O usuário roda `aspc approve 75d00466` em qualquer lugar do projeto, e a
próxima tentativa do agente dessa mesma ação passa, uma vez, dentro de 15
minutos. O código fica vinculado à ferramenta, ao comando, aos arquivos, ao
texto que a edição escreve ou substitui em cada um e à tarefa, então uma edição
com outro conteúdo precisa de uma aprovação própria. Os agentes não conseguem
se autoaprovar pelas suas ferramentas: comandos que
executam `aspc ... approve` (com qualquer espaçamento, aspas ou opções, também
dentro de um script passado para `sh -c`, `eval`, `cmd /c` ou `pwsh -c`, ou por
trás de `env`, `sudo`, `xargs` e similares, ou depois de palavras-chave do
shell como `then` e `do`) e o `.aspc/approvals` são recusados, e o `.aspc/` não
pode ser editado. Só conta o aspc na posição de programa de um comando, então
`echo aspc approve` não é recusado. Um comando cujo texto ainda contenha
`aspc approve`, `init` ou `baseline` (sem `--prune`) em qualquer lugar, como um
script `python -c` ou aquele `echo`, gera uma pergunta, mesmo que só imprima
essas palavras. Um comando que monta essas palavras em tempo de execução ainda
consegue escondê-las, e um agente com acesso total ao shell poderia contornar
este arquivo, então os
próprios pedidos de aprovação das ferramentas são a verificação mais forte, e o
`aspc diff` no CI é a última linha de defesa. As aprovações
ficam em `.aspc/approvals`, que o `init` mantém fora do git.

**Concluindo uma tarefa no Cline.** O Cline conclui com a ferramenta
`attempt_completion`, então o aspc verifica essa chamada duas vezes. Primeiro
como uma chamada de ferramenta: regras de `pre_tool` e asks e denies de
`config` se aplicam a ela como a qualquer outra chamada (por exemplo,
`if tool = attempt_completion: deny` com um `prompt` explicando o motivo), e
valem todas as vezes. Depois como o fim de um turno: o aspc roda `turn_end` e
cancela a chamada uma vez quando ainda há regras falhando, como o Stop faz nas
outras ferramentas. O `TaskComplete` continua adicionando feedback ao contexto.

**Removendo uma ferramenta.** Quando você tira uma ferramenta de `targets:` e
roda `aspc init`, o aspc remove o que configurou nela: os hooks dele (mantendo
os seus), os arquivos que ele escreveu por inteiro e as entradas dele nas
configurações de permissão do Codex e do OpenCode. No Claude Code, só os hooks
saem do `.claude/settings.json`; as permissões ficam, já que são mescladas com
as suas. No OpenCode, o aspc remove uma cópia de cada entrada que adicionou,
então uma entrada idêntica que você mesmo escreveu continua lá.

Observações:

- Os nomes que cada ferramenta usa para as ferramentas de shell, leitura,
  escrita e edição são mapeados para os do Claude Code (`Bash`, `Read`,
  `Write`, `Edit`), então `tool = Bash` e regras como `deny: "Bash(rm -rf:*)"`
  ou `Edit(**/*.aspc)` significam o mesmo em todas as ferramentas.
- Um patch do Codex pode alterar vários arquivos. Todos eles são verificados, e
  o patch é negado se algum for protegido.
- O hook de cada ferramenta chama `.aspc/hook.sh <tool> <event>`, que roda
  `aspc hook` a partir da raiz do projeto. Os arquivos de configuração o
  encontram a partir da raiz do git, então os hooks funcionam a partir de
  qualquer pasta.
- O Codex e o Z Code só executam hooks do projeto depois que você confia neles
  (`/hooks` no Codex). O Cline os executa depois que os hooks são ativados nas
  configurações dele.
- Os hooks precisam de um shell (`sh`), então os hooks do Cline para Windows
  (PowerShell) não são gerados.
- Payloads e respostas seguem a documentação de hooks de cada ferramenta
  (dezembro de 2026) e são cobertos por testes, mas ainda não foram executados
  dentro de cada ferramenta.
- Ferramentas sem hooks continuam recebendo o bloco do `AGENTS.md`, o
  `aspc mcp`, o hook de pre-commit e o `aspc diff` no CI.

<a id="10-conditions"></a>
## 10. Condições

```text
if <condition>:
  ...
elif <condition>:
  ...
else:
  ...
```

O corpo de um ramo também pode ficar na mesma linha: `if not path: exit`.

<a id="values"></a>
### Valores

| Valor | Significado |
|---|---|
| `path` | O arquivo que a ferramenta toca, relativo à raiz. |
| `cmd` | O comando de shell, para Bash. |
| `tool` | O nome da ferramenta, como `Write` ou `Bash`. |
| `file` | Só o nome do arquivo. |
| `violations` | As violações encontradas até agora neste hook. |
| `name(x)` | O valor que uma `rule` retorna (seção 12). |
| qualquer outra coisa | Ela mesma, como texto. Coloque entre aspas se tiver espaços. |

<a id="operators"></a>
### Operadores

| Forma | Verdadeiro quando |
|---|---|
| `x in <layer>` | O caminho está nessa camada. |
| `x in <alias or globs>` | O caminho corresponde. Globs com `not` excluem. |
| `"text" in cmd` (ou `path`, `tool`, `file`) | O campo contém o texto. |
| `/regex/ in cmd` | O campo corresponde à regex. |
| `x not in y` | O contrário. |
| `a = b`, `a != b` | Igualdade de texto. |
| `a < b`, `<=`, `>`, `>=` | Comparação numérica. Falso se algum dos dois não for número. |
| `exists(x)` | O arquivo existe, relativo à pasta da spec. |
| `installed` | A ferramenta em uso está instalada. |
| `check_fail` | O arquivo editado viola uma regra de camada. |
| `violations` | Alguma ação anterior neste hook encontrou violações. |
| `x` sozinho | `x` não está vazio (`if path:`). |

Combine com `and`, `or` e `not`. `and` tem precedência maior que `or`.

<a id="11-actions"></a>
## 11. Ações

Uma linha de ação faz uma coisa. `[a, b]` faz várias.

| Ação | Efeito |
|---|---|
| `deny` | Bloqueia a chamada de ferramenta (`pre_tool`), ou informa um bloqueio. |
| `ask` | Pergunta ao usuário antes de a chamada de ferramenta rodar. |
| `allow` | Não faz nada; útil como ramo explícito. |
| `exit` | Encerra este hook aqui. |
| `check` | Roda o `aspc check` completo. No `turn_end`, interrompe o agente uma vez enquanto algo falhar e depois deixa o turno terminar, para não entrar em loop. |
| `prompt "text"` ou `"text"` | Adiciona uma mensagem para o agente. |
| `inject layer.<name>` | Adiciona as regras compiladas dessa camada ao contexto do agente. |
| `inject <snippet>` | Adiciona um snippet de texto de `use <file> as <snippet>`. |
| `load <file.aspc>` | Adiciona as regras dessa spec ao contexto, roda os hooks dela para este evento e, no `write`, verifica o arquivo com base nela. |
| `load <names> from <file.aspc>` | Adiciona só essas camadas, aliases ou snippets. |
| `run <cmd>` | Roda um comando nomeado de `cmds:` ou um comando literal, e informa falhas. |
| `card.<name>` | Sugere ao harness uma ação pelo nome. |
| `agent.<name>(args) [or fallback]` | Diz ao agente para delegar isto a um subagente (seção 13). |
| `skill.<name>(args) [or fallback]` | Diz ao agente para usar uma skill (seção 13). |
| `<rule>(x)` | Chama uma rule (seção 12). |
| `return [value]` | Dentro de uma `rule`, retorna. |

Ações, rules, camadas e snippets desconhecidos são erros quando a spec carrega.

<a id="12-rule-reusable-logic"></a>
## 12. rule: lógica reutilizável

Uma rule é uma pequena função nomeada para hooks. Ela recebe no máximo um
parâmetro e retorna um valor.

```aspc
rule classify(p) max 4:
  if p in **/*.test.ts: return test
  elif p in src-tauri/**: return native
  else: return app
on write:
  if classify(path) = native:
    prompt "Check the FFI boundary."
```

- `max N` limita a profundidade com que ela pode chamar a si mesma (padrão 8).
- Os argumentos aceitam aritmética simples: `count(n + 1)`.
- Uma rule também pode executar ações, que então se aplicam ao hook que a
  chamou.

<a id="13-agents-and-skills"></a>
## 13. Agentes e skills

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

- `agent.reviewer(...)` diz ao agente para delegar a tarefa ao subagente
  `reviewer`, com os argumentos como contexto.
- `skill.release-notes(...)` diz ao agente "Use the `release-notes` skill" com
  os argumentos.
- Um subagente está disponível se estiver listado em `agents:` ou se tiver
  `.claude/agents/<name>.md`, `.cursor/agents/<name>.md` ou
  `.aspc/agents/<name>.aspc`. Uma skill está disponível se estiver listada em
  `skills:` ou se tiver `.claude/skills/<name>/SKILL.md` ou
  `~/.claude/skills/<name>/SKILL.md`.
- Quando não está disponível, `or <fallback>` roda no lugar, se informado; caso
  contrário, `missing_agent` / `missing_skill` decide.
- O `aspc init` gera um arquivo inicial para cada agente ou skill listado que
  não tenha um, e nunca altera arquivos que já existem.

<a id="14-nested-specs"></a>
## 14. Specs aninhadas

Qualquer `repo.aspc` abaixo da raiz também é carregado.

- Os globs de camada e os caminhos de `test` dele são relativos à própria
  pasta. Comece um glob com `/` para indicar a raiz do repositório.
- Os hooks dele só rodam para arquivos dentro da pasta dele.
- Ele pode adicionar camadas, rules, snippets e hooks, mas não redefinir nada
  que já exista. O `config:` e o `cmds:` dele são ignorados.

<a id="15-built-in-protection"></a>
## 15. Proteção embutida

Estas proteções valem sem nenhuma linha na spec:

- O hook `pre_tool` bloqueia edições do agente em arquivos `*.aspc`, `.aspc/`,
  `.claude/`, `.git/hooks/` e nas configurações de hook das outras ferramentas
  (`.codex/`, `.zcode/`, `zcode.json`, `.clinerules/hooks/`,
  `.agents/hooks.json`, `.opencode/plugins/`).
- Ele pergunta ao usuário antes de comandos Bash que mencionam `.aspc`,
  `.claude/`, `.git/hooks`, `core.hooksPath`, `--no-verify`, `ASPC_ARCHITECT`
  ou um desses caminhos de configuração.
- Ele pergunta antes de uma edição que adiciona um comentário `aspc-allow`, e
  antes de `aspc baseline` sem `--prune`.
- O hook de pre-commit bloqueia commits que alteram esses arquivos.
- Uma pessoa define `ASPC_ARCHITECT=1` para fazer essas alterações de
  propósito.

<a id="16-commands"></a>
## 16. Comandos

Todo comando aceita `--spec <file>` (padrão `repo.aspc`) e `--root <dir>`
(padrão `.`).

Em um terminal, o `check`, o `diff` e os erros deles saem coloridos: o arquivo
e a linha em negrito, a camada em magenta, a regra em amarelo e a correção em
verde. Com o padrão `--color auto`, a saída redirecionada por pipe é texto
simples. Hooks, MCP e o bloco do AGENTS.md são sempre texto simples.
`--color never` desliga as cores e `--color always` as mantém mesmo com pipe.
O aspc também respeita `NO_COLOR` e `CLICOLOR_FORCE`.

| Comando | O que faz |
|---|---|
| `aspc check` | Verifica cada arquivo com base nas regras das camadas. Sai com 1 em caso de violações e 2 em caso de erro na spec. `--exceptions` também lista as violações que comentários `aspc-allow` liberam. Arquivos que não mudaram desde a última execução reutilizam os resultados de `.aspc/cache/` (que se ignora no git); `--no-cache` verifica todos os arquivos de novo. O cache não enxerga arquivos que o git ignora: depois de adicionar ou apagar um arquivo ignorado para o qual um import aponta, apague `.aspc/cache/` e rode `aspc check` de novo (`--no-cache` deixa os resultados guardados no lugar). O hook de pre-commit sempre roda `--no-cache`. |
| `aspc diff --base main` | Informa só as violações novas desde uma ref do git; para o CI. `--spec-from-head` julga com a spec da working tree; `--allow-spec-change` permite mudanças nos arquivos de spec; `--allow-exceptions` permite novos comentários `aspc-allow`. |
| `aspc baseline` | Registra cada violação atual em `.aspc/baseline`, para que só as novas falhem. `--prune` remove as entradas corrigidas e nunca adiciona nenhuma. Veja [Baseline](#19-baseline). |
| `aspc lock` | Registra as assinaturas `lock` atuais em `.aspc/.lock`. |
| `aspc compile` | Imprime o bloco de regras compilado que vai para o `AGENTS.md`. |
| `aspc init` | Gera as configurações de hook de cada ferramenta em `targets:` (`.claude/settings.json` por padrão), o bloco do `AGENTS.md`, a linha `@AGENTS.md` no `CLAUDE.md` (para o Claude Code), o hook de pre-commit e os esboços de agentes e skills. Rode de novo depois de alterar a spec. |
| `aspc adopt` | Mostra como o texto escrito à mão do `AGENTS.md` da raiz passaria para a spec: cada parágrafo ou item de lista como uma linha `guide:`, e os títulos como comentários. Blocos de código, tabelas, HTML e linhas `@file` ficam no `AGENTS.md`. `--write` aplica: primeiro copia o `AGENTS.md` para `.aspc/AGENTS.md.bak` e só altera o `AGENTS.md` depois que a spec carrega com os novos guides. |
| `aspc hook <event>` | Executa os blocos `on <event>` para um evento JSON recebido no stdin. Os hooks que o `init` gera chamam este comando. `--exec-run` executa os comandos `run`; `--run-timeout` define o limite deles em segundos. `--format` escolhe a resposta: `claude`, `codex`, `zcode`, `cline`, `antigravity`, `opencode` ou `aspc` (padrão `auto`, a partir do payload). O evento `post_tool` vira `write` ou `read` conforme a ferramenta que rodou. |
| `aspc mcp` | Inicia um servidor MCP com `aspc_check`, `aspc_rules` e `aspc_explain`, para harnesses sem hooks. |
| `aspc explain [keyword]` | Uma entrada curta sobre uma palavra-chave, ou a lista de palavras-chave. |
| `aspc approve <code>` | Aprova uma ação sobre a qual o aspc perguntou onde a ferramenta não consegue mostrar o próprio pedido de aprovação (Cline, e asks que as configurações do Codex e do OpenCode não conseguem expressar). A próxima tentativa do agente passa uma vez, dentro de 15 minutos. Rode você mesmo; os agentes não podem. |

`examples/github-actions-aspc.yml` roda o `aspc diff` em pull requests.

<a id="17-what-gets-enforced"></a>
## 17. O que é aplicado

| Parte da spec | Aplicado? |
|---|---|
| Exemplos `fails:` / `passes:` | Sim, toda vez que a spec carrega. |
| Regras de camada e limites | Sim: `check`, `diff`, pre-commit e hooks que usam `check`, `check_fail` ou `load`. |
| `ask` / `deny` de `config` | Sim, antes de cada chamada de ferramenta. |
| Ações `deny` / `ask` em `pre_tool` | Sim, antes da chamada de ferramenta. |
| `check` no `turn_end` | Interrompe o agente uma vez enquanto algo falhar. |
| `guide`, `prompt`, `inject`, delegações para agentes e skills | Não. O agente os lê e os segue se quiser. |
| Edições via Bash | Não são vistas pelos hooks `write`; são pegas pelo `check` no `turn_end`, pelo pre-commit e pelo CI. |

A única barreira que o agente não consegue contornar é o `aspc diff` no CI com
proteção de branch, porque `git commit --no-verify` pula o hook local.

<a id="18-recommended-setup"></a>
## 18. Configuração recomendada

Para pegar desvios enquanto o agente trabalha, e não só no commit, adicione
estes dois hooks:

```aspc
on write:
  if check_fail:
    deny
on turn_end:
  check
```

- **`on write`**: depois de cada edição, o agente recebe as regras violadas
  naquele arquivo, com as correções, e nada quando o arquivo está ok.
- **`on turn_end`**: na primeira vez que o agente tenta encerrar um turno
  enquanto algo falhar, ele é mandado de volta para corrigir; depois disso o
  turno pode terminar, então não entra em loop. Se o repositório já tiver violações, rode `aspc baseline` primeiro,
  senão elas vão interromper todo turno.

O `aspc init` imprime uma dica quando uma spec com camadas não tem nenhum dos
dois hooks. Adicione o `aspc diff` no CI (veja
`examples/github-actions-aspc.yml`) como barreira final.

O que o agente lê continua pequeno: o bloco do `AGENTS.md` contém as regras uma
única vez, os hooks não enviam nada enquanto o código as segue, e um hook nunca
envia mais de 20 linhas de violação de uma vez (o `aspc check` lista todas).

<a id="19-baseline"></a>
## 19. Baseline

Para um repositório que já viola algumas regras, registre essas violações uma
vez para que só as novas contem:

```
aspc baseline           # record every current violation
aspc baseline --prune   # after fixing some: drop their entries
```

- **O que ele ignora:** o `aspc check`, os hooks `check` e `check_fail` e a
  ferramenta MCP `aspc_check` deixam de fora as violações listadas em
  `.aspc/baseline`. O `aspc diff` já informa só violações novas, então não
  precisa dele.
- **Como as entradas correspondem:** por arquivo, camada, regra e o texto da
  linha, não pelo número da linha. Mover código para cima ou para baixo mantém
  a entrada. Uma segunda cópia da mesma violação, ou qualquer mudança nessa
  linha, conta como nova.
- **Entradas corrigidas:** o `aspc check` informa quantas entradas não ocorrem
  mais. `--prune` as remove e nunca adiciona novas, então o baseline só
  diminui.
- **Quem pode alterá-lo:** o `.aspc/` é protegido, então os agentes não
  conseguem editar o arquivo. Um agente que roda `aspc baseline` (sem
  `--prune`) precisa pedir aprovação, porque isso aceita todas as violações
  atuais. O hook de pre-commit bloqueia commits que o alteram, a menos que
  `ASPC_ARCHITECT=1` esteja definido, e o `aspc diff` informa a mudança no CI.

<a id="20-rule-ids-and-exceptions"></a>
## 20. Ids de regra e exceções

Uma linha de regra ou de limite pode terminar em `as <id>`. Só regras com id
podem ser liberadas, então a spec decide quais regras podem ter exceções.

```aspc
layer features src/features/**:
  !ast <button -> ui/Button as raw-button
  limit functions:
    params: 4 -> "pass an options object instead" as many-params
```

No código, um comentário na mesma linha da violação, ou na linha acima dela,
libera aquela única violação:

```
// aspc-allow raw-button: the payment embed requires a native button
export const Pay = () => <button onClick={pay}>Pay</button>;
```

- **Um motivo é obrigatório.** `aspc-allow raw-button` sem nada depois de `:`
  não libera nada, e a violação informa isso.
- **As violações mostram o id**, como em `... -> use ui/Button (id: raw-button)`.
- **Ids desconhecidos são erros:** um `aspc-allow` para um id que nenhuma regra
  tem é informado, para que um erro de digitação não esconda uma violação.
- **Visível:** o `aspc check` informa quantas violações estão liberadas, e o
  `aspc check --exceptions` lista cada uma com o motivo. O `aspc diff` informa
  cada exceção que o branch base não tinha, e falha a menos que seja executado
  com `--allow-exceptions`. O exemplo de CI só passa essa flag quando um
  revisor adiciona o label `aspc-exception`.
- **Os agentes perguntam antes:** o hook `pre_tool` pergunta antes de um Edit
  ou Write que adiciona um comentário `aspc-allow`. Um agente que adiciona um
  via Bash ainda é pego pelo `aspc diff` no CI.
- **Os ids são únicos** em toda a spec. Regras `test` não podem ter um, porque
  não têm uma linha no código a liberar. Uma regex que contém ` as ` precisa
  estar entre aspas, senão a última palavra dela é lida como id.
- **Baseline:** violações liberadas nunca são escritas no `.aspc/baseline`.

<a id="21-rule-self-tests"></a>
## 21. Autotestes de regras

Uma regra pode ter pequenos exemplos, indentados abaixo dela. `fails:` é código
que precisa violar a regra, e `passes:` é código que não pode violá-la.

```aspc
layer features src/features/**/*.tsx:
  !ast <button -> ui/Button
    fails: "const A = () => <button>Pay</button>;"
    passes: "const A = () => <Button>Pay</Button>;"
  !import lodash
    fails: 'import _ from "lodash";'
```

- **Quando rodam:** toda vez que a spec carrega, ou seja, no `aspc check`, em
  todo hook, no `aspc diff` e no MCP. Cada exemplo é verificado como um arquivo
  separado, só com a sua regra. Um resultado errado é um erro na spec (saída
  2), indicando a linha do exemplo.
- **O que eles pegam:** uma regra que não corresponde a nada, como um erro de
  digitação do tipo `!ast <buton`, faz o exemplo `fails` dela falhar. Uma regra
  que corresponde a coisas demais faz um exemplo `passes` falhar.
- **Quais regras:** `import`, `!import`, `!ast` e `!regex`. `uses`, `lock` e
  `test` dependem de outros arquivos, então não aceitam exemplos.
- **Tipo de arquivo:** vem do glob da camada quando ele termina em uma
  extensão, como `*.tsx` ou `*.{tsx,ts}`. Caso contrário, escreva-o depois da
  palavra-chave: `fails tsx: "..."`.
- **Aspas:** use aspas duplas ou simples. Dentro delas, `\n` inicia uma nova
  linha, `\t` é um tab, e `\"`, `\'` e `\\` representam a si mesmos.
- **Fora do AGENTS.md:** os exemplos ficam fora do bloco compilado, então não
  custam tokens ao agente. O `aspc explain fails` os descreve.
- Um comentário `aspc-allow` dentro de um exemplo não libera nada.
