<p align="center"><a href="../GETTING_STARTED.md">English</a> · <a href="../zh-CN/GETTING_STARTED.md">简体中文</a> · <a href="../zh-TW/GETTING_STARTED.md">繁體中文</a> · <a href="../ja/GETTING_STARTED.md">日本語</a> · <a href="../es/GETTING_STARTED.md">Español</a> · <a href="../pt-BR/GETTING_STARTED.md">Português (Brasil)</a></p>

*Esta é uma tradução. A [versão em inglês](../GETTING_STARTED.md) é a referência e pode ser mais recente.*

<a id="getting-started-with-aspc"></a>
# Primeiros passos com o aspc

Este guia leva um projeto do zero até um agente que é verificado
automaticamente enquanto trabalha. Leva cerca de dez minutos.

Você faz a configuração uma vez, à mão. A partir daí, tudo o que está em
[O que roda automaticamente](#6-what-runs-automatically) acontece sem que você
ou o agente precisem fazer nada.

<a id="1-install-aspc"></a>
## 1. Instale o aspc

O aspc é um programa em Rust. Você precisa de Rust (`cargo`) e de um compilador
C, exigido pelos parsers de código.

```sh
cargo install --git https://github.com/vCel/aspc
# or, from a copy of the repo:
cargo install --path .
```

O aspc analisa TypeScript, JavaScript, Python e Rust. Para deixar o binário
menor, inclua só as linguagens que você usa. Se uma regra ou `limit functions`
precisar analisar um arquivo de uma linguagem deixada de fora, `check`, `diff` e
os hooks falham nesse arquivo e dizem qual feature adicionar, então deixe de fora
só linguagens que o seu repositório não tem:

```sh
cargo install --git https://github.com/vCel/aspc --no-default-features --features lang-ts
# features: lang-ts (TypeScript e TSX), lang-js, lang-python, lang-rust
```

`aspc --version` lista as linguagens que ele tem.

Confira se ele está no seu `PATH`, porque todo hook chama o `aspc`:

```sh
aspc --version
```

<a id="2-write-a-first-spec"></a>
## 2. Escreva uma primeira spec

Crie o `repo.aspc` na raiz do seu projeto. Comece pequeno: duas camadas, uma
regra e os dois hooks que pegam desvios.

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

O que cada parte faz:

- **`targets`**: as ferramentas de programação a configurar. Use qualquer uma
  entre `claude`, `codex`, `zcode`, `cline`, `antigravity`, `opencode`, ou
  `all`. Sem isso, o aspc configura apenas o Claude Code.
- **`deny`**: uma regra de permissão, verificada antes de cada chamada de
  ferramenta.
- **`layer`**: um grupo de arquivos e as regras para eles. Aqui, `ui` não pode
  importar nada de outras camadas, e `features` pode importar `ui`, mas não
  `axios`.
- **`guide`**: conselhos que o agente lê. Não são verificados.
- **`on write` / `on turn_end`**: após cada edição, o agente fica sabendo de
  qualquer regra que o arquivo viole, e na primeira vez que tenta encerrar o
  turno enquanto algo falhar, é mandado de volta para corrigir.

Rode uma verificação para ver em que pé o projeto está:

```sh
aspc check
```

`aspc explain` lista todas as palavras-chave, e o [LANGUAGE.md](LANGUAGE.md)
cobre a linguagem inteira. O [EXAMPLES.md](EXAMPLES.md) tem specs maiores para
você copiar.

<a id="3-existing-project-record-todays-breaks"></a>
## 3. Projeto existente? Registre as violações de hoje

Se o `aspc check` apontar violações que você não consegue corrigir hoje,
registre-as, para que só as novas parem o agente:

```sh
aspc baseline
```

Entradas corrigidas saem com `aspc baseline --prune`.

<a id="4-run-aspc-init"></a>
## 4. Rode o `aspc init`

```sh
aspc init
```

Para a spec acima, ele imprime:

```
updated .claude/settings.json
updated .aspc/hook.sh
updated .codex/hooks.json
updated AGENTS.md
updated CLAUDE.md
updated .git/hooks/pre-commit
```

| Arquivo | Para quê |
|---|---|
| `AGENTS.md` | Um bloco com as regras, que o agente lê. O seu próprio texto no arquivo é mantido. |
| `CLAUDE.md` | Uma linha `@AGENTS.md`, para que o Claude Code carregue esse bloco. |
| `.claude/settings.json` | Hooks e permissões do Claude Code. |
| `.codex/hooks.json` | Hooks do Codex. |
| `.zcode/config.json` | Hooks do Z Code (com `zcode` em `targets`). |
| `.clinerules/hooks/` | Scripts de hook do Cline (com `cline`). |
| `.agents/hooks.json` | Hooks do Antigravity (com `antigravity`). |
| `.opencode/plugins/aspc.js` | Um plugin do OpenCode (com `opencode`). |
| `.aspc/hook.sh` | O script que o hook de cada ferramenta chama. |
| `.git/hooks/pre-commit` | `aspc check --no-cache` antes de cada commit. |

O `aspc check` também mantém `.aspc/cache/`, os resultados dos arquivos que não
mudaram desde a última execução. A pasta se ignora no git e pode ser apagada sem
problema; `aspc check --no-cache` não a usa. O cache não enxerga arquivos que o
git ignora, então se um import aponta para um arquivo ignorado que você adiciona
ou apaga, apague `.aspc/cache/` e rode `aspc check` de novo. O `--no-cache`
sozinho verifica todos os arquivos mas deixa os resultados guardados como
estavam, então o próximo `aspc check` normal ainda pode reutilizá-los.

### Já tem um AGENTS.md?

O `aspc init` só escreve o próprio bloco, entre `<!-- BEGIN ASPC -->` e
`<!-- END ASPC -->`, e mantém o resto do arquivo. O bloco termina com uma
linha que diz ao agente para seguir as regras do aspc se qualquer outra coisa
no `AGENTS.md` ou no `CLAUDE.md` discordar delas. Arquivos fora do
repositório, como `~/.codex/AGENTS.md`, nunca são alterados.

Para manter tudo em um só lugar, mova o seu próprio texto para a spec:

```sh
aspc adopt          # mostra o que seria movido; não altera nada
aspc adopt --write  # faz a mudança
```

Cada parágrafo ou item de lista vira uma linha `guide:` no fim do
`repo.aspc`, sob um comentário com o título da seção. Blocos de código,
tabelas, HTML e linhas `@file` ficam no `AGENTS.md` como estão. O `--write`
primeiro copia o `AGENTS.md` para `.aspc/AGENTS.md.bak` e só tira texto do
`AGENTS.md` depois que a spec carrega com os novos guides. Leia as linhas
novas depois: um guide é um conselho, e o que você quiser verificado pode
virar uma regra. O `adopt` só lê o `AGENTS.md` da raiz.

Rode `aspc init` de novo sempre que alterar o `repo.aspc`. Configurações de
hook que não são do aspc são mantidas.

Faça o commit desses arquivos você mesmo. O hook de pre-commit bloqueia commits
que alteram a spec ou as configurações de hook, a menos que uma pessoa defina
`ASPC_ARCHITECT=1`:

```sh
ASPC_ARCHITECT=1 git add -A && ASPC_ARCHITECT=1 git commit -m "Set up aspc"
```

<a id="5-turn-the-hooks-on-in-each-tool"></a>
## 5. Ative os hooks em cada ferramenta

Algumas ferramentas só executam hooks do projeto depois que você os permite
uma vez:

| Ferramenta | O que fazer |
|---|---|
| Claude Code | Nada. Ele lê o `.claude/settings.json` ao iniciar. |
| Codex | Rode `/hooks` e confie nos hooks do projeto. Faça isso de novo depois que o `aspc init` alterá-los. |
| Z Code | Confie no projeto quando o Z Code perguntar. |
| Cline | Ative os hooks nas configurações do Cline (Features). Os hooks precisam de `sh`, então não rodam no Windows sem ele. |
| Antigravity | Nada que a documentação dele mencione. Aprove os hooks se ele pedir. |
| OpenCode | Nada. Ele carrega plugins de `.opencode/plugins/` ao iniciar. |

Reinicie a ferramenta se ela já estava aberta.

<a id="6-what-runs-automatically"></a>
## 6. O que roda automaticamente

Depois de configurado, ninguém precisa iniciar o aspc:

| Quando | O que acontece |
|---|---|
| O agente inicia | Ele lê as regras no `AGENTS.md`. |
| Antes de cada chamada de ferramenta | O aspc verifica as permissões e protege a spec e as configurações de hook contra edições. Um `deny` interrompe a chamada. |
| Depois de cada edição | O aspc verifica o arquivo editado. Com `if check_fail: deny`, o agente recebe na hora as regras violadas e suas correções, e nada quando o arquivo está ok. |
| No fim de um turno | Com `check`, o agente é mandado de volta uma vez para corrigir o que ainda falha. No Cline isso acontece quando ele tenta concluir a tarefa. |
| No `git commit` | O hook de pre-commit roda `aspc check`. |
| Em um pull request | O `aspc diff` informa violações novas, exceções novas e mudanças na spec (veja abaixo). |

Um `ask` funciona igual em todo lugar: a ação espera por você, no próprio
pedido de aprovação da ferramenta. O Claude Code, o Z Code e o Antigravity
pedem a aprovação a partir do hook. Para o Codex e o OpenCode, o `init` copia
as suas regras `ask` e `deny` para as configurações de permissão deles
(`.codex/rules/aspc.rules` e a lista `permissions` no `opencode.json`), então
eles também pedem aprovação. O Codex lê essas regras depois que você confia no
projeto. Se preferir que o próprio aspc pergunte nessas ferramentas também,
adicione `native_asks: off` em `config`.

O Cline não tem configurações de permissão, e alguns asks não podem ser
escritos em nenhuma (veja "Outros asks" em docs/LANGUAGE.md). Nesses casos, o
agente informa um código a você:

```
Ask the user to run `aspc approve 75d00466` in their own terminal, then try
exactly the same action again.
```

Rode `aspc approve 75d00466` no seu terminal e diga ao agente que pode seguir.
O código vale só para aquela ação, uma vez, por 15 minutos.

Por exemplo, se o agente escrever `import axios from "axios"` em
`src/features/cart.ts`, ele recebe isto logo após a edição:

```
aspc rules broken in `src/features/cart.ts`:
src/features/cart.ts:1 [features] !import axios -> use src/api/client instead
```

<a id="7-add-the-ci-gate"></a>
## 7. Adicione a barreira no CI

Um agente pode pular o hook local de pre-commit com `git commit --no-verify`.
A barreira que ele não consegue pular é o `aspc diff` no CI com proteção de
branch.

1. Copie `examples/github-actions-aspc.yml` para `.github/workflows/aspc.yml`.
2. Na proteção de branch do seu repositório, exija a verificação `aspc diff`.
3. Encaminhe mudanças em `*.aspc`, `.aspc/` e nas configurações de hook para
   um revisor humano, por exemplo com CODEOWNERS.

Os comentários no topo desse workflow explicam os dois labels de revisão que
ele usa.

<a id="8-changing-the-rules"></a>
## 8. Alterando as regras

Os agentes não podem editar o `repo.aspc`, o `.aspc/` nem as configurações de
hook, e commits que os alteram são bloqueados. Para alterá-los você mesmo,
defina `ASPC_ARCHITECT=1`:

```sh
# edit repo.aspc, then:
aspc init
ASPC_ARCHITECT=1 git add -A && ASPC_ARCHITECT=1 git commit -m "Update aspc rules"
```

O `aspc init` pode gerar novos arquivos de configuração (por exemplo
`.codex/hooks.json` quando você adiciona um target) e remove os seus hooks de
uma ferramenta que você tirou de `targets:`. O `git add -A` também adiciona
esses arquivos ao stage, enquanto o `git commit -a` os deixaria de fora;
confira o `git status` antes se você tiver outro trabalho em andamento.

<a id="tools-without-hooks"></a>
## Ferramentas sem hooks

Qualquer agente que lê o `AGENTS.md` recebe as regras. Para ferramentas sem
hooks, o `aspc mcp` inicia um servidor MCP com `aspc_check`, `aspc_rules` e
`aspc_explain`, e o hook de pre-commit e o CI continuam valendo.
