<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/logo-dark.svg">
    <img alt="aspc" src="docs/assets/logo-light.svg" width="620">
  </picture>
</h1>

<p align="center">
  <a href="https://github.com/vCel/aspc/actions/workflows/rust.yml"><img alt="CI" src="https://github.com/vCel/aspc/actions/workflows/rust.yml/badge.svg"></a>
  <a href="LICENSE"><img alt="Licencia: MIT" src="docs/assets/badge-license.svg"></a>
  <a href="Cargo.toml"><img alt="Rust edición 2024" src="docs/assets/badge-rust.svg"></a>
  <a href="CHANGELOG.md"><img alt="Versión 0.13.0" src="docs/assets/badge-version.svg"></a>
  <a href="docs/es/GETTING_STARTED.md"><img alt="Funciona con 6 herramientas de programación" src="docs/assets/badge-agents.svg"></a>
</p>

<p align="center"><a href="README.md">English</a> · <a href="README.zh-CN.md">简体中文</a> · <a href="README.zh-TW.md">繁體中文</a> · <a href="README.ja.md">日本語</a> · <a href="README.es.md">Español</a> · <a href="README.pt-BR.md">Português (Brasil)</a></p>

*Esta es una traducción. La [versión en inglés](README.md) es la referencia y puede estar más actualizada.*

aspc (Agent Spec) mantiene a los agentes de programación dentro de tu
arquitectura. Escribes las reglas una sola vez en `repo.aspc`, y aspc comprueba
cada archivo contra ellas, le devuelve las infracciones al agente mientras
trabaja y controla las pull requests en CI.

<p align="center">
  <img alt="Demo en terminal: aspc check informa de un botón sin componente y una llamada a fetch en una feature, y pasa después de la corrección" src="docs/assets/demo.svg" width="880">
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

Con esta spec, a un agente que escribe un `<button>` sin componente en una
feature se le indica `!ast <button -> use ui/Button` justo después de la edición,
y se le detiene al final de su turno si el archivo sigue incumpliendo la regla.

<a id="what-it-does"></a>
## Qué hace

- **Comprueba el código**: imports, etiquetas JSX, llamadas y patrones (`import`, `!import`,
  `!ast`, `!regex`), qué capas pueden usar a cuáles (`uses`), el tamaño de
  funciones y archivos (`limit`), firmas bloqueadas (`lock`) y tests obligatorios (`test`).
  El código se analiza con tree-sitter para JS, TS, TSX, Rust y Python.
- **Hace cumplir las reglas mientras el agente trabaja**: `aspc init` escribe hooks para Claude
  Code, Codex, Z Code, Cline, Antigravity y OpenCode (`targets:` los
  elige), de modo que las infracciones se informan después de cada edición y al final de cada turno.
  Una sola spec funciona en todos ellos.
- **Mantiene pequeño el contexto del agente**: `aspc init` escribe las reglas una sola vez en un
  bloque de `AGENTS.md` (enlazado desde `CLAUDE.md`). Los hooks no envían nada mientras el
  código cumple las reglas, y `aspc explain <keyword>` explica una palabra clave
  cada vez.
- **Controla las pull requests**: `aspc diff` informa solo de las infracciones nuevas, las excepciones
  nuevas y los cambios en la spec.
- **Se adapta a repositorios existentes**: `aspc baseline` registra las infracciones que ya
  tienes, para que solo fallen las nuevas.
- **Hace visibles las excepciones**: una regla con id se puede permitir una vez con
  `// aspc-allow <id>: reason`, y CI lista cada excepción nueva.
- **Prueba sus propias reglas**: los ejemplos `fails:` y `passes:` bajo una regla se ejecutan
  cada vez que se carga la spec.

<a id="agentsmd-vs-aspc"></a>
## AGENTS.md frente a aspc

Las mismas reglas, escritas de dos maneras ([ejemplo completo](docs/es/EXAMPLES.md#1-a-layered-app)):

<table>
<tr><th>AGENTS.md simple</th><th>repo.aspc</th></tr>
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
<td valign="top">El agente lee las reglas y las sigue si se acuerda.</td>
<td valign="top">El agente lee las mismas reglas, y cada edición se comprueba: una infracción vuelve directamente al agente, y las infracciones nuevas hacen fallar CI.</td>
</tr>
</table>

<a id="how-it-works"></a>
## Cómo funciona

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/how-it-works-dark.svg">
    <img alt="aspc init convierte repo.aspc en un bloque de AGENTS.md, hooks para seis herramientas de programación y un hook pre-commit. Los hooks comprueban cada edición mientras el agente trabaja, y aspc diff comprueba las pull requests en CI." src="docs/assets/how-it-works-light.svg" width="900">
  </picture>
</p>

<a id="get-started"></a>
## Primeros pasos

[docs/es/GETTING_STARTED.md](docs/es/GETTING_STARTED.md) explica paso a paso la instalación, una
primera spec, `aspc init` para cada herramienta y lo que se ejecuta automáticamente a partir de ahí.

<a id="install"></a>
## Instalación

aspc es un programa en Rust. Para compilarlo necesitas Rust y un compilador de C (para las
gramáticas de tree-sitter).

```sh
cargo install --path .
```

<a id="quick-start"></a>
## Inicio rápido

```sh
aspc check                # check the repo against repo.aspc
aspc baseline             # in an existing repo: accept today's breaks
aspc init                 # write AGENTS.md, hook settings for each tool, pre-commit hook
aspc explain              # list keywords; `aspc explain uses` for one
aspc diff --base main     # in CI: fail on new breaks only
```

Vuelve a ejecutar `aspc init` después de cambiar `repo.aspc`. Para configurar herramientas distintas
de Claude Code, añádelas a `config`:

```aspc
config:
  targets: claude, codex, opencode    # or: all
```
`examples/github-actions-aspc.yml` es un workflow de GitHub Actions para `aspc diff`.

<a id="commands"></a>
## Comandos

| Comando | Qué hace |
|---|---|
| `aspc check` | Comprueba cada archivo contra las reglas de las capas. |
| `aspc diff --base <ref>` | Informa solo de lo que es nuevo desde una ref de git; para CI. |
| `aspc baseline` | Registra las infracciones actuales para que solo fallen las nuevas. `--prune` elimina las ya corregidas. |
| `aspc lock` | Aprueba las firmas `lock` actuales. |
| `aspc compile` | Imprime el bloque que va en `AGENTS.md`. |
| `aspc init` | Escribe los archivos del agente, la configuración, los hooks y el hook pre-commit. |
| `aspc adopt` | Mueve tu propio texto de `AGENTS.md` a la spec como líneas `guide:`. `--write` lo aplica. |
| `aspc hook <event>` | Ejecuta los bloques `on <event>`; lo llaman los hooks que escribe `init`. |
| `aspc mcp` | Servidor MCP para harnesses sin hooks. |
| `aspc explain [keyword]` | Una entrada breve sobre una palabra clave. |

<a id="what-is-and-isnt-enforced"></a>
## Qué se hace cumplir y qué no

Las reglas de capa, los límites, los permisos y los hooks `deny`/`ask` se hacen cumplir.
El texto de `guide`, `prompt` e `inject` es un consejo que el agente sigue si quiere.
El hook pre-commit local se puede saltar con `--no-verify`, así que el control que un
agente no puede eludir es `aspc diff` en CI con protección de ramas.

<a id="numbers"></a>
## Cifras

Medido con aspc 0.13.0, compilación release, en una máquina en la nube Intel Xeon de 4 núcleos a 2.1 GHz
con Linux. Los scripts están en [bench/](bench/), así que puedes
volver a ejecutarlos en tu propia máquina.

**Velocidad.** Un repositorio TypeScript generado, comprobado contra la spec del
[ejemplo 1](docs/es/EXAMPLES.md#1-a-layered-app) (tres capas, `uses`, una
lista de imports permitidos, reglas `!ast` y límites de funciones), con una infracción en uno
de cada 30 archivos de features. Cada tiempo es la mediana de varias ejecuciones, incluido el
arranque del proceso.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/speed-dark.svg">
    <img alt="aspc check tarda 31 ms con 300 archivos, 222 ms con 3,000 y 683 ms con 10,000. El hook antes de una llamada a herramienta tarda 3.5, 4.5 y 7.5 ms; el hook después de una edición tarda 4.6, 8.1 y 15.6 ms." src="docs/assets/speed-light.svg" width="900">
  </picture>
</p>

| Repositorio | `aspc check` (todo el repositorio) | Hook antes de una llamada a herramienta | Hook después de una edición |
|---|---|---|---|
| 300 archivos, 12k líneas | 31 ms | 3.5 ms | 4.6 ms |
| 3,000 archivos, 123k líneas | 222 ms | 4.5 ms | 8.1 ms |
| 10,000 archivos, 410k líneas | 683 ms | 7.5 ms | 15.6 ms |

`aspc check` recuerda los resultados de cada archivo en `.aspc/cache/`, así que una
ejecución en la que no cambió nada o cambió un solo archivo lee los archivos pero
solo analiza lo que cambió: con 3,000 archivos tarda 12 ms en lugar de 154 ms, y
con 10,000 archivos, 30 ms en lugar de 490 ms. La tabla de arriba es con
`--no-cache`. Los hooks se ejecutan en cada llamada a herramienta y en cada edición, así que se mantienen por debajo
de los 10 milisegundos en la mayoría de los repositorios. Arrancar el programa tarda unos 2 ms.

**Tamaño de lo que el agente lee siempre.** Las reglas de
[docs/es/EXAMPLES.md](docs/es/EXAMPLES.md) escritas como un AGENTS.md simple, frente al
bloque que `aspc init` escribe en AGENTS.md:

| Ejemplo | AGENTS.md simple | Bloque de aspc |
|---|---|---|
| 1. Una aplicación por capas | 636 caracteres, 109 palabras | 640 caracteres, 96 palabras |
| 7. Una aplicación de escritorio | 1,489 caracteres, 242 palabras | 1,301 caracteres, 174 palabras |

Así que las reglas que siempre se cargan tienen más o menos el mismo tamaño en una spec pequeña y son
alrededor de un 13% más pequeñas en una más grande. Son recuentos de caracteres y de palabras;
no se ejecutó ningún tokenizador, y el número de tokens varía según el modelo. El mayor ahorro está en lo que
el agente no lee de entrada: notas como la guía de FFI del ejemplo 7 se añaden
solo cuando el agente abre un archivo que coincide, y las reglas las hacen cumplir los
hooks en lugar de repetirse en prosa.

**Binario.** La compilación release de `aspc` ocupa 8.6 MB, con las gramáticas de
tree-sitter para TypeScript, JavaScript, Python y Rust incluidas. Se compila con
optimización en tiempo de enlace y sin símbolos de depuración (consulta
`[profile.release]` en Cargo.toml). Cada gramática es una feature de Cargo, así que
puedes dejar fuera los lenguajes que no uses: solo con TypeScript ocupa 6.7 MB,
y sin ninguna, 3.7 MB. Un archivo de un lenguaje que se dejó fuera hace fallar
`check` en lugar de pasar sin comprobarse (consulta
[docs/es/GETTING_STARTED.md](docs/es/GETTING_STARTED.md)).

<a id="docs"></a>
## Documentación

- [docs/es/GETTING_STARTED.md](docs/es/GETTING_STARTED.md): configura aspc para tus agentes.
- [docs/es/LANGUAGE.md](docs/es/LANGUAGE.md): la referencia completa del lenguaje.
- [docs/es/EXAMPLES.md](docs/es/EXAMPLES.md): ejemplos desarrollados, cada uno comparado con un AGENTS.md simple.
- [CHANGELOG.md](CHANGELOG.md): qué cambió en cada versión.
- [repo.aspc](repo.aspc): una spec de ejemplo más grande.

<a id="contributing"></a>
## Contribuir

Los issues y las pull requests son bienvenidos. Consulta [CONTRIBUTING.md](CONTRIBUTING.md)
para saber cómo compilar, probar y enviar un cambio, y
[CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md) para saber cómo trabajamos juntos. Para informar
de un problema de seguridad de forma privada, consulta [SECURITY.md](SECURITY.md).

<a id="license"></a>
## Licencia

aspc se publica bajo la [licencia MIT](LICENSE).
