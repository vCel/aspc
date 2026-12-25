<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/logo-dark.svg">
    <img alt="aspc" src="docs/assets/logo-light.svg" width="620">
  </picture>
</h1>

<p align="center">
  <a href="https://github.com/vCel/aspc/actions/workflows/rust.yml"><img alt="CI" src="https://github.com/vCel/aspc/actions/workflows/rust.yml/badge.svg"></a>
  <a href="LICENSE"><img alt="Licença: MIT" src="docs/assets/badge-license.svg"></a>
  <a href="Cargo.toml"><img alt="Rust edição 2024" src="docs/assets/badge-rust.svg"></a>
  <a href="CHANGELOG.md"><img alt="Versão 0.13.0" src="docs/assets/badge-version.svg"></a>
  <a href="docs/pt-BR/GETTING_STARTED.md"><img alt="Funciona com 6 ferramentas de programação" src="docs/assets/badge-agents.svg"></a>
</p>

<p align="center"><a href="README.md">English</a> · <a href="README.zh-CN.md">简体中文</a> · <a href="README.zh-TW.md">繁體中文</a> · <a href="README.ja.md">日本語</a> · <a href="README.es.md">Español</a> · <a href="README.pt-BR.md">Português (Brasil)</a></p>

*Esta é uma tradução. A [versão em inglês](README.md) é a referência e pode ser mais recente.*

O aspc (Agent Spec) mantém os agentes de programação dentro da sua arquitetura.
Você escreve as regras uma vez em `repo.aspc`, e o aspc verifica cada arquivo
com base nelas, devolve as violações ao agente enquanto ele trabalha e bloqueia
pull requests no CI.

<p align="center">
  <img alt="Demonstração no terminal: aspc check aponta um botão cru e uma chamada fetch em uma feature, e passa depois da correção" src="docs/assets/demo.svg" width="880">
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

Com essa spec, um agente que escreve um `<button>` cru em uma feature recebe
`!ast <button -> use ui/Button` logo após a edição, e é interrompido no fim do
turno se o arquivo ainda violar a regra.

<a id="what-it-does"></a>
## O que ele faz

- **Verifica o código**: imports, tags JSX, chamadas e padrões (`import`,
  `!import`, `!ast`, `!regex`), quais camadas podem usar quais (`uses`),
  tamanho de funções e arquivos (`limit`), assinaturas travadas (`lock`) e
  testes obrigatórios (`test`). O código é analisado com tree-sitter para JS,
  TS, TSX, Rust e Python.
- **Aplica as regras enquanto o agente trabalha**: `aspc init` gera hooks para
  Claude Code, Codex, Z Code, Cline, Antigravity e OpenCode (`targets:`
  escolhe quais), então as violações são informadas após cada edição e no fim
  de cada turno. Uma única spec funciona em todos eles.
- **Mantém o contexto do agente pequeno**: `aspc init` escreve as regras uma
  única vez em um bloco no `AGENTS.md` (referenciado a partir do `CLAUDE.md`).
  Os hooks não enviam nada enquanto o código segue as regras, e
  `aspc explain <keyword>` explica uma palavra-chave por vez.
- **Bloqueia pull requests**: `aspc diff` informa apenas violações novas,
  exceções novas e mudanças na spec.
- **Se adapta a repositórios existentes**: `aspc baseline` registra as
  violações que você já tem, para que só as novas falhem.
- **Deixa as exceções visíveis**: uma regra com id pode ser liberada uma vez
  com `// aspc-allow <id>: reason`, e o CI lista cada exceção nova.
- **Testa as próprias regras**: exemplos `fails:` e `passes:` sob uma regra
  são executados toda vez que a spec é carregada.

<a id="agentsmd-vs-aspc"></a>
## AGENTS.md vs aspc

As mesmas regras, escritas de duas formas ([exemplo completo](docs/pt-BR/EXAMPLES.md#1-a-layered-app)):

<table>
<tr><th>AGENTS.md simples</th><th>repo.aspc</th></tr>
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
<td valign="top">O agente lê as regras e as segue se lembrar.</td>
<td valign="top">O agente lê as mesmas regras, e cada edição é verificada: uma violação volta direto para o agente, e violações novas fazem o CI falhar.</td>
</tr>
</table>

<a id="how-it-works"></a>
## Como funciona

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/how-it-works-dark.svg">
    <img alt="aspc init transforma o repo.aspc em um bloco no AGENTS.md, hooks para seis ferramentas de programação e um hook de pre-commit. Os hooks verificam cada edição enquanto o agente trabalha, e o aspc diff verifica pull requests no CI." src="docs/assets/how-it-works-light.svg" width="900">
  </picture>
</p>

<a id="get-started"></a>
## Primeiros passos

[docs/pt-BR/GETTING_STARTED.md](docs/pt-BR/GETTING_STARTED.md) mostra a
instalação, uma primeira spec, o `aspc init` para cada ferramenta e o que passa
a rodar automaticamente.

<a id="install"></a>
## Instalação

O aspc é um programa em Rust. Para compilá-lo, você precisa de Rust e de um
compilador C (para as gramáticas do tree-sitter).

```sh
cargo install --path .
```

<a id="quick-start"></a>
## Início rápido

```sh
aspc check                # check the repo against repo.aspc
aspc baseline             # in an existing repo: accept today's breaks
aspc init                 # write AGENTS.md, hook settings for each tool, pre-commit hook
aspc explain              # list keywords; `aspc explain uses` for one
aspc diff --base main     # in CI: fail on new breaks only
```

Rode `aspc init` de novo depois de alterar o `repo.aspc`. Para configurar
outras ferramentas além do Claude Code, adicione-as em `config`:

```aspc
config:
  targets: claude, codex, opencode    # or: all
```
`examples/github-actions-aspc.yml` é um workflow do GitHub Actions para o `aspc diff`.

<a id="commands"></a>
## Comandos

| Comando | O que faz |
|---|---|
| `aspc check` | Verifica cada arquivo com base nas regras das camadas. |
| `aspc diff --base <ref>` | Informa apenas o que é novo desde uma ref do git; para o CI. |
| `aspc baseline` | Registra as violações atuais para que só as novas falhem. `--prune` remove as já corrigidas. |
| `aspc lock` | Aprova as assinaturas `lock` atuais. |
| `aspc compile` | Imprime o bloco que vai para o `AGENTS.md`. |
| `aspc init` | Gera os arquivos do agente, as configurações, os hooks e o hook de pre-commit. |
| `aspc adopt` | Move o seu próprio texto do `AGENTS.md` para a spec como linhas `guide:`. `--write` aplica. |
| `aspc hook <event>` | Executa os blocos `on <event>`; chamado pelos hooks que o `init` gera. |
| `aspc mcp` | Servidor MCP para harnesses sem hooks. |
| `aspc explain [keyword]` | Uma entrada curta sobre uma palavra-chave. |

<a id="what-is-and-isnt-enforced"></a>
## O que é e o que não é aplicado

Regras de camada, limites, permissões e hooks `deny`/`ask` são aplicados.
Os textos de `guide`, `prompt` e `inject` são conselhos que o agente segue se
quiser. O hook local de pre-commit pode ser pulado com `--no-verify`, então a
barreira que um agente não consegue contornar é o `aspc diff` no CI com
proteção de branch.

<a id="numbers"></a>
## Números

Medido no aspc 0.13.0, em build de release, numa máquina em nuvem Intel Xeon de
4 núcleos a 2.1 GHz rodando Linux. Os scripts estão em [bench/](bench/), então
você pode executá-los de novo na sua própria máquina.

**Velocidade.** Um repositório TypeScript gerado, verificado com a spec do
[exemplo 1](docs/pt-BR/EXAMPLES.md#1-a-layered-app) (três camadas, `uses`, uma
lista de imports permitidos, regras `!ast` e limites de função), com uma
violação de regra em um a cada 30 arquivos de features. Cada tempo é a mediana
de várias execuções, incluindo a inicialização do processo.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/speed-dark.svg">
    <img alt="aspc check leva 31 ms com 300 arquivos, 222 ms com 3,000 e 683 ms com 10,000. O hook antes de uma chamada de ferramenta leva 3.5, 4.5 e 7.5 ms; o hook depois de uma edição leva 4.6, 8.1 e 15.6 ms." src="docs/assets/speed-light.svg" width="900">
  </picture>
</p>

| Repositório | `aspc check` (repositório inteiro) | Hook antes de uma chamada de ferramenta | Hook depois de uma edição |
|---|---|---|---|
| 300 arquivos, 12k linhas | 31 ms | 3.5 ms | 4.6 ms |
| 3,000 arquivos, 123k linhas | 222 ms | 4.5 ms | 8.1 ms |
| 10,000 arquivos, 410k linhas | 683 ms | 7.5 ms | 15.6 ms |

O `aspc check` guarda os resultados de cada arquivo em `.aspc/cache/`, então uma
execução em que nada ou só um arquivo mudou lê os arquivos, mas só analisa o que
mudou: com 3,000 arquivos leva 12 ms em vez de 154 ms, e com 10,000 arquivos,
30 ms em vez de 490 ms. A tabela acima é com `--no-cache`. Os hooks rodam a
cada chamada de ferramenta e a cada edição, então ficam na casa
de poucos milissegundos para a maioria dos repositórios. Iniciar o programa leva
cerca de 2 ms.

**Tamanho do que o agente sempre lê.** As regras de
[docs/pt-BR/EXAMPLES.md](docs/pt-BR/EXAMPLES.md) escritas como um AGENTS.md
simples, comparadas com o bloco que o `aspc init` escreve no AGENTS.md:

| Exemplo | AGENTS.md simples | Bloco do aspc |
|---|---|---|
| 1. Um app em camadas | 636 caracteres, 109 palavras | 640 caracteres, 96 palavras |
| 7. Um app desktop | 1,489 caracteres, 242 palavras | 1,301 caracteres, 174 palavras |

Ou seja, as regras sempre carregadas têm quase o mesmo tamanho para uma spec
pequena e ficam cerca de 13% menores para uma maior. São contagens de
caracteres e palavras; nenhum tokenizador foi usado, e a contagem de tokens
varia conforme o modelo. A economia maior está no que o agente não lê de
antemão: notas como o guia de FFI do exemplo 7 só são adicionadas quando o
agente abre um arquivo correspondente, e as regras são aplicadas pelos hooks em
vez de repetidas em texto.

**Binário.** O build de release do `aspc` tem 8.6 MB, com as gramáticas do
tree-sitter para TypeScript, JavaScript, Python e Rust embutidas. Ele é
compilado com otimização em tempo de link e sem símbolos de depuração (veja
`[profile.release]` no Cargo.toml). Cada gramática é uma feature do Cargo, então
você pode deixar de fora as linguagens que não usa: só com TypeScript ele tem
6.7 MB, e sem nenhuma, 3.7 MB. Um arquivo de uma linguagem deixada de fora faz
o `check` falhar em vez de passar sem verificação (veja
[docs/pt-BR/GETTING_STARTED.md](docs/pt-BR/GETTING_STARTED.md)).

<a id="docs"></a>
## Documentação

- [docs/pt-BR/GETTING_STARTED.md](docs/pt-BR/GETTING_STARTED.md): configure o aspc para os seus agentes.
- [docs/pt-BR/LANGUAGE.md](docs/pt-BR/LANGUAGE.md): a referência completa da linguagem.
- [docs/pt-BR/EXAMPLES.md](docs/pt-BR/EXAMPLES.md): exemplos práticos, cada um comparado com um AGENTS.md simples.
- [CHANGELOG.md](CHANGELOG.md): o que mudou em cada versão.
- [repo.aspc](repo.aspc): uma spec de exemplo maior.

<a id="contributing"></a>
## Como contribuir

Issues e pull requests são bem-vindos. Veja o [CONTRIBUTING.md](CONTRIBUTING.md)
para saber como compilar, testar e enviar uma mudança, e o
[CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md) para saber como trabalhamos juntos.
Para relatar um problema de segurança de forma privada, veja o
[SECURITY.md](SECURITY.md).

<a id="license"></a>
## Licença

O aspc é distribuído sob a [Licença MIT](LICENSE).
