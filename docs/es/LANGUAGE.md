<p align="center"><a href="../LANGUAGE.md">English</a> · <a href="../zh-CN/LANGUAGE.md">简体中文</a> · <a href="../zh-TW/LANGUAGE.md">繁體中文</a> · <a href="../ja/LANGUAGE.md">日本語</a> · <a href="../es/LANGUAGE.md">Español</a> · <a href="../pt-BR/LANGUAGE.md">Português (Brasil)</a></p>

*Esta es una traducción. La [versión en inglés](../LANGUAGE.md) es la referencia y puede estar más actualizada.*

<a id="the-aspc-language-v013"></a>
# El lenguaje aspc (v0.13)

aspc lee un único archivo de spec, `repo.aspc`, y lo convierte en tres cosas:

- **Comprobaciones** que `aspc check`, `aspc diff`, el hook pre-commit de git y los
  hooks del agente ejecutan contra tu código.
- **Contexto del agente**: las reglas de las capas y las guías, escritas en un bloque de
  `AGENTS.md` (y enlazadas desde `CLAUDE.md`).
- **Configuración del harness**: permisos y hooks en `.claude/settings.json`,
  y hooks para Codex, Z Code, Cline, Antigravity y OpenCode cuando
  `targets:` los nombra (sección 9).

El agente nunca necesita leer `repo.aspc`. Lee el bloque compilado de
`AGENTS.md`, y puede ejecutar `aspc explain <keyword>` para obtener una entrada breve sobre cualquier
palabra clave que no entienda.

Contenido:

1. [Conceptos básicos del archivo](#1-file-basics)
2. [config](#2-config)
3. [cmds](#3-cmds)
4. [use y load](#4-use-and-load)
5. [guide](#5-guide)
6. [layer](#6-layer)
7. [Reglas de capa](#7-layer-rules)
8. [limit](#8-limit)
9. [on: hooks](#9-on-hooks)
10. [Condiciones](#10-conditions)
11. [Acciones](#11-actions)
12. [rule: lógica reutilizable](#12-rule-reusable-logic)
13. [Agentes y skills](#13-agents-and-skills)
14. [Specs anidadas](#14-nested-specs)
15. [Protección integrada](#15-built-in-protection)
16. [Comandos](#16-commands)
17. [Qué se hace cumplir](#17-what-gets-enforced)
18. [Configuración recomendada](#18-recommended-setup)
19. [Línea base](#19-baseline)
20. [Ids de reglas y excepciones](#20-rule-ids-and-exceptions)
21. [Autotests de reglas](#21-rule-self-tests)

---

<a id="1-file-basics"></a>
## 1. Conceptos básicos del archivo

- Una sentencia por línea. Los bloques se abren con una línea que termina en `:` y su
  contenido va sangrado debajo. Solo espacios; sirve cualquier sangría coherente.
- `#` inicia un comentario, salvo dentro de comillas.
- Las listas se separan con comas: `allow: Read, Grep, Glob`.
- Pon un elemento entre `"..."` o `'...'` cuando contenga una coma, `#`, `:`,
  `->`, espacios, o empiece por `not `.
- Los globs usan `*` (un segmento de ruta), `**` (cualquier profundidad) y `{a,b}`. Son
  relativos a la raíz del repositorio (o a la carpeta de una spec anidada, ver sección 14).
- `-> fix` después de una regla le dice al agente qué hacer en su lugar. Se imprime con
  cada infracción de esa regla.

Sentencias de nivel superior: `config:`, `cmds:`, `use`, `load`, `guide:`, `layer`,
`rule`, `on`. Cualquier otra cosa en el nivel superior es un error.

<a id="2-config"></a>
## 2. config

Configuración del harness del agente. `aspc init` la escribe en `.claude/settings.json` (y en la
configuración de hooks de las demás herramientas).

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

| Clave | Significado |
|---|---|
| `model` | Modelo que debe usar el harness. |
| `allow`, `ask`, `deny` | Reglas de permisos en el formato de Claude Code, como `Bash(npm install:*)` o `Read(**/.env*)`. `ask` y `deny` también los hace cumplir el propio hook `pre_tool` de aspc. |
| `mcp` | Servidores MCP de `.mcp.json` que se habilitan. |
| `hooks` | Para qué eventos se registran hooks. Por defecto: todos los eventos que tienen un bloque `on`. |
| `agents` | Subagentes que cuentan como disponibles aunque no tengan archivo en `.claude/agents/`. |
| `missing_agent` | Qué hace `agent.x` cuando el agente no está disponible: `self` (el agente lo hace él mismo, por defecto), `warn` (se omite con un aviso) o `error` (bloquea). |
| `skills` | Skills que cuentan como disponibles aunque no tengan `SKILL.md`. |
| `missing_skill` | Igual que `missing_agent`, para `skill.x`. |
| `targets` | Herramientas de programación para las que `aspc init` configura hooks: `claude`, `codex`, `zcode`, `cline`, `antigravity`, `opencode`, o `all`. Por defecto: `claude`. Consulta [Herramientas de programación](#coding-tools). |
| `native_asks` | `on` (por defecto): Codex y OpenCode preguntan por las reglas `ask` con su propio diálogo. `off`: aspc pregunta por sí mismo, con `aspc approve`, en todas las herramientas. Consulta [Herramientas de programación](#coding-tools). |

Las claves desconocidas son un error. `max_turns` se acepta pero se ignora (eliminado en 0.3.1).

<a id="3-cmds"></a>
## 3. cmds

Comandos de shell con nombre, que usa `run` en los hooks.

```aspc
cmds:
  test: npm test
  lint: "npx eslint --max-warnings 0 ."
```

`run test` ejecuta `npm test`. Un `run` con un nombre que no está aquí ejecuta el texto
como comando.

<a id="4-use-and-load"></a>
## 4. use y load

<a id="use"></a>
### use

`use <target> as <alias>` le da un nombre corto a algo. Lo que hace depende
del destino:

| Destino | Efecto |
|---|---|
| Un glob, como `packages/ui/src/primitives/**` | Un alias para ese glob. Úsalo en las cabeceras de capa y en las condiciones (`layer primitives primitives:`, `if path in primitives:`). |
| Un archivo `.aspc` | Importa esa spec. Sus capas, alias y fragmentos se renombran como `<alias>.<name>`; sus hooks y reglas se añaden tal cual. |
| Cualquier otro archivo | Un fragmento de texto, para `inject <alias>` en los hooks. |

```aspc
use packages/ui/src/primitives/** as primitives
```

<a id="load-top-level"></a>
### load (nivel superior)

`load <names> from <file.aspc>` copia solo las capas, alias,
fragmentos o reglas con esos nombres desde otra spec, sin renombrarlos.

```text
load primitives, classify from shared/base.aspc
```

<a id="load-in-a-hook"></a>
### load (en un hook)

`load <file.aspc>` o `load <names> from <file.aspc>` dentro de un bloque `on` es
diferido: la otra spec se lee cuando se carga la spec, pero sus reglas solo llegan al
agente cuando se ejecuta ese hook. Consulta la sección 11.

<a id="5-guide"></a>
## 5. guide

Consejos para el agente. Nada los comprueba.

```aspc
guide: "Write clear commit messages that say why, not just what."
layer features src/features/**:
  guide: "Keep components small and named for what they show."
```

Una guía de nivel superior se aplica a todo el repositorio; una guía dentro de una capa se aplica a
los archivos de esa capa. Ambas se copian en el bloque de `AGENTS.md`, así que el agente
las lee al inicio de cada sesión. Usa `prompt` en un hook en su lugar cuando
un recordatorio solo importa en un momento concreto.

`aspc adopt` convierte en guías el texto que ya tienes en `AGENTS.md`.

<a id="6-layer"></a>
## 6. layer

Una capa es un conjunto de archivos con nombre. Las reglas sangradas debajo se aplican solo a esos
archivos.

```aspc
use packages/ui/src/primitives/** as primitives
layer features packages/ui/src/features/**, not **/*.test.ts:
  uses primitives
layer primitives primitives, not **/*.test.ts:
  uses none
```

- La cabecera es `layer <name> <globs>:`. Los globs pueden ser alias de `use`.
- `not <glob>` excluye archivos.
- Un archivo puede estar en más de una capa; se aplican las reglas de todas las capas que coinciden.

<a id="7-layer-rules"></a>
## 7. Reglas de capa

Cada regla es una línea dentro de una capa, que opcionalmente termina en `-> fix`, y
opcionalmente en `as <id>` para que una persona pueda permitir infracciones sueltas (consulta
[Ids de reglas y excepciones](#20-rule-ids-and-exceptions)).

<a id="uses"></a>
### uses

De qué otras capas pueden importar los archivos de esta capa.

```aspc
layer app src/app/**:
  uses features, ui
layer features src/features/**:
  uses ui
layer ui src/ui/**:
  uses none
```

- Una capa siempre puede importar sus propios archivos y archivos que no estén en ninguna capa.
- Una capa que también contiene el archivo que importa es terreno compartido, no otra
  capa. Así, una capa comodín como `layer secrets **/*.ts` nunca hace que `uses` marque
  un import; solo cuentan las otras capas en las que está un archivo.
- `uses none` significa ninguna otra capa.
- Cada nombre debe ser una capa real, y las capas no pueden depender unas de otras en un
  ciclo (`a uses b`, `b uses a` es un error al cargar la spec).
- aspc sigue cada import hasta el archivo al que apunta: imports relativos,
  archivos `index` y `paths` de tsconfig para JS/TS; `crate::`, `self::` y
  `super::` para Rust; imports relativos y tus propios paquetes para Python.
  Los imports que no puede resolver (`extends` de tsconfig, paquetes del workspace por nombre,
  `#[path]` de Rust) se omiten, no se adivinan.

<a id="import-allowlist"></a>
### import (lista de permitidos)

Los únicos módulos que pueden importar los archivos de esta capa.

```aspc
layer primitives src/primitives/**:
  import solid-js, @kobalte/core, ./, ../ -> "ask before adding a dependency"
```

- `react` permite `react` y todo lo que está debajo (`react/jsx-runtime`), pero no
  `react-dom` ni `not-react`.
- `./` y `../` permiten los imports relativos.
- Los globs funcionan: `@kobalte/*`.
- Un import cuyo nombre no está escrito literalmente (`import(name)`) se informa como
  `import <dynamic>`.

<a id="import-blocklist"></a>
### !import (lista de bloqueados)

Módulos que los archivos de esta capa no deben importar. La coincidencia funciona igual que en `import`.

```aspc
layer features src/features/**:
  !import @kobalte/core, motion -> primitives/*
```

<a id="ast"></a>
### !ast

Código que los archivos de esta capa no deben contener. aspc analiza JS, TS, TSX, Rust y
Python, así que los comentarios y las cadenas nunca coinciden.

```aspc
layer features src/features/**:
  !ast <button, <dialog -> ui/Button
  !ast fetch(, document.cookie -> api/client
layer core src/**/*.rs:
  !ast dbg! -> "use tracing"
```

| Patrón | Coincide con |
|---|---|
| `<button` | Un elemento JSX llamado `button`. |
| `fetch(` | Una llamada a `fetch`. |
| `dbg!` | Una llamada a una macro de Rust. |
| `document.cookie` | Ese nombre o acceso a miembro en el código. |
| cualquier otra cosa | Una coincidencia de texto simple en la línea. |

Los archivos que aspc no puede analizar (`.vue`, `.svelte`, o con errores de sintaxis) usan la
coincidencia de texto simple.

<a id="regex"></a>
### !regex

Texto que los archivos de esta capa no deben contener, como una expresión regular que se aplica
línea por línea. Úsala para cosas que no son estructura de código.

```aspc
layer features src/features/**:
  !regex "#[0-9a-fA-F]{3,8}" -> tokens.css
```

Un patrón sin comillas es una sola regex y puede contener comillas, como
`key\s*=\s*["']`. Su patrón termina en el primer ` ->`, así que una regex que
contenga ` ->` debe ir entre comillas. Las comillas después de `->` funcionan como siempre.

<a id="lock"></a>
### lock

Firmas que no deben cambiar sin aprobación.

```aspc
layer api src/api/**:
  lock "export function *", "export async function *"
```

`aspc lock` registra las firmas actuales que coinciden en `.aspc/.lock`. A partir de
ahí, una firma nueva, cambiada o eliminada es una infracción hasta que una persona vuelva a ejecutar
`aspc lock`. Solo las personas pueden escribir en `.aspc/` (sección 15).

<a id="test"></a>
### test

Un archivo de test que esta capa debe tener.

```aspc
layer features src/features/**:
  test tests/features.test.ts
```

El archivo debe existir. aspc no lo ejecuta; para eso usa `run test` en un hook.

<a id="8-limit"></a>
## 8. limit

Límites de tamaño para las funciones o los archivos de una capa.

```aspc
layer features src/features/**:
  limit functions:
    lines: 60 -> "split it into smaller functions"
    params: 5 -> "pass an options object instead"
  limit files:
    lines: 300
```

| Bloque | Mide |
|---|---|
| `limit functions:` | `lines`, `params`, `chars` |
| `limit files:` | `lines`, `chars` |

- `lines` cuenta desde la primera línea hasta la última, incluidos los comentarios y las
  líneas en blanco.
- `params` no cuenta `self`, `cls` ni `this`.
- `chars` cuenta caracteres, no bytes, así que cada carácter japonés cuenta una vez.
- Las funciones incluyen métodos y funciones flecha, en JS/TS, Rust y Python.
  Los archivos `.vue` solo tienen límites de archivo.

<a id="unless"></a>
### unless

Excepciones para un bloque entero.

```aspc
layer features src/features/**:
  limit functions unless name in render*, main or path in src/features/generated/**:
    lines: 40
  limit files unless path in **/generated/**:
    lines: 300
```

- `name in` coincide con nombres de funciones; `*` coincide con cualquier cosa. Solo para funciones.
- `path in` coincide con archivos por glob.
- Une los dos con `or`.

<a id="if--elif--else-by-file-type"></a>
### if / elif / else por tipo de archivo

Límites distintos para distintos tipos de archivo, dentro de un mismo bloque.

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

- `type in` admite extensiones de archivo, con o sin punto, en mayúsculas o minúsculas.
- `else` cubre todos los tipos que no se nombran antes, incluidos los archivos sin
  extensión.
- Para las funciones, la rama depende del archivo en el que está la función.
- Un bloque tiene o líneas simples o ramas, no ambas cosas. Un solo `if` por bloque, y
  cada rama necesita al menos una línea.
- La misma medida puede aparecer más de una vez en una capa solo cuando los tipos de
  archivo no se solapan. `lines` bajo `if type in ts` y bajo `else` está bien;
  `lines` en dos bloques simples es un error.

Las infracciones nombran la rama:
`src/features/util.ts:1 [features] limit files lines 300 for ts (file is 412 lines)`.

<a id="9-on-hooks"></a>
## 9. on: hooks

`on <event>:` ejecuta su cuerpo cuando ocurre ese evento. El cuerpo son condiciones
(sección 10) y acciones (sección 11).

```aspc
cmds:
  test: npm test
on write:
  if path in src/**:
    run test
on turn_end:
  check
```

| Evento | Cuándo (Claude Code) |
|---|---|
| `pre_tool` | Antes de que se ejecute cualquier herramienta (`PreToolUse`). Puede denegar o preguntar. |
| `read` | Después de un `Read` (`PostToolUse`). |
| `write` | Después de `Write`, `Edit`, `MultiEdit` o `NotebookEdit` (`PostToolUse`). |
| `turn_end` | Cuando el agente está a punto de terminar su turno (`Stop`). |

Cualquier otro nombre de evento solo se ejecuta si tú mismo usas `aspc hook <event>`.

También funciona una forma de una sola línea: `on pre_tool if tool = Bash and "rm -rf" in cmd: deny`.

Los hooks solo hacen lo que escribes. Para comprobar los archivos editados después de una escritura, usa
`check_fail`, `check` o `load` (ver más abajo).

<a id="coding-tools"></a>
### Herramientas de programación

Los mismos bloques `on` se ejecutan en otras herramientas de programación. `targets:` en `config` elige
las herramientas, y `aspc init` escribe la configuración de hooks de cada una:

```aspc
config:
  targets: claude, codex, zcode, cline, antigravity, opencode
```

| Herramienta | `init` escribe | `pre_tool` | `write` / `read` | `turn_end` |
|---|---|---|---|---|
| Claude Code | `.claude/settings.json` | deniega o pregunta | feedback después de la edición | detiene el turno una vez |
| Codex | `.codex/hooks.json`, `.codex/rules/aspc.rules` | deniega, o pregunta con el diálogo propio de Codex | feedback después de la edición | detiene el turno una vez |
| Z Code | `.zcode/config.json` | deniega o pregunta | feedback después de la edición | detiene el turno una vez |
| Cline | `.clinerules/hooks/PreToolUse`, `PostToolUse`, `TaskComplete` | cancela la llamada a herramienta, o pregunta con `aspc approve` | feedback en el contexto | impide terminar la tarea una vez |
| Antigravity | `.agents/hooks.json` (bajo la clave `aspc`) | deniega o pregunta | feedback añadido al resultado de la herramienta | continúa el turno una vez |
| OpenCode | `.opencode/plugins/aspc.js`, `permissions` en `opencode.json` | bloquea la llamada a herramienta, o pregunta con el diálogo propio de OpenCode | feedback añadido a la salida de la herramienta | devuelve al agente una vez |

Así, todas las herramientas se comportan igual: un `deny` detiene la llamada, un `ask` espera
al usuario, el feedback llega al agente después de cada edición, y las infracciones de reglas
lo devuelven una vez al final de un turno.

**Solicitudes en Codex y OpenCode.** Sus hooks no pueden preguntar al usuario, así que `init` también
copia las reglas `ask` y `deny` de `config` en la propia
configuración de permisos de cada herramienta, y la herramienta muestra su propio diálogo de aprobación:

- **Codex:** `.codex/rules/aspc.rules`, un `prefix_rule` por regla, con
  `prompt` para `ask` y `forbidden` para `deny`. Las reglas de Codex cubren solo comandos de
  shell, y solo las reglas `Bash(<words>:*)` se convierten de forma exacta. Codex carga
  las reglas del proyecto en cuanto confías en el proyecto, al inicio de una sesión, así que el
  hook deja una solicitud a Codex solo cuando la transcripción de la sesión se creó
  después de escribir el archivo de reglas; una sesión iniciada antes de `init`, una que
  no envía transcripción, o un sistema de archivos que no guarda la fecha de creación usa
  `aspc approve`. Además, el archivo de reglas debe seguir siendo exactamente el tipo de archivo que
  escribe `init` (líneas de comentario y bloques `prefix_rule`); cualquier otra cosa en él
  mantiene la alternativa `aspc approve`. Reinicia Codex después de `init`.
- **OpenCode:** la lista `permissions` de `opencode.json` (o
  `opencode.jsonc` si es JSON simple), con entradas `shell`, `edit` y `read`.
  Las entradas de aspc van al final, así que prevalecen sobre un `allow` amplio tuyo,
  y `init` reemplaza sus propias entradas cada vez en lugar de añadir más. Una
  solicitud se omite cuando deniegas cualquier cosa para la misma acción (`shell`,
  `edit`, `read`, o un comodín como `sh*`), para que no pueda convertir tu `deny`
  en un diálogo; en ese caso, el hook de aspc gestiona esa solicitud. Una excepción: un deny
  tuyo que sea exactamente igual a uno que escribió aspc se toma como de aspc: el
  siguiente `init` lo elimina y lo vuelve a escribir solo mientras la spec siga teniendo
  ese deny. Si la spec lo quitó, tu deny desaparece, y si ahora la spec
  pide una solicitud para eso, obtienes un diálogo en lugar de un deny. Dale al tuyo un
  recurso distinto para conservarlo. Una
  regla de shell `prefix *` también recibe una entrada para el comando sin argumentos, y una regla de ruta
  sin carpeta recibe una para el archivo en la raíz. Si algún agente pudiera
  tener sus propias reglas que permitan la acción (bajo `agent` o `agents` en la
  configuración del proyecto o en tu configuración global, o un agente en Markdown en una carpeta `agent/` o
  `agents/`, o en una carpeta dentro de ella, que defina permisos), o si una carpeta de configuración
  o de agentes no se puede leer, el hook
  mantiene la solicitud con `aspc approve`, ya que no puede saber qué agente se está
  ejecutando. El hook
  pasa una solicitud a OpenCode o a Codex solo mientras su configuración la siga conteniendo,
  sin nada tuyo después; si no, se usa `aspc approve`. Un archivo de
  configuración que init no puede leer se deja como está, y lo que aspc escribió ahí queda
  registrado para que un `init` posterior pueda quitarlo. `aspc init` en sí es un paso
  de una persona: el hook pregunta antes de que un agente lo ejecute. Las reglas de
  ruta se convierten cuando coinciden a cualquier profundidad (`Edit(**/*.lock)`,
  `Read(.env)`). Este es el formato de permisos actual de OpenCode; las versiones
  anteriores usaban un objeto `permission` en su lugar.

`.aspc/native.json` registra qué reglas se copiaron. Vuelve a ejecutar `aspc init`
después de cambiar `ask` o `deny`.

Antes de dejar pasar una solicitud al diálogo de la herramienta, aspc comprueba que la
configuración de la herramienta sigue conteniendo la regla: `.codex/rules/aspc.rules` sigue teniendo su
regla `prompt`, y en OpenCode la entrada de aspc sigue ahí sin ningún `allow`
para el mismo tipo de llamada después de ella. Si alguien las editó o las eliminó, aspc
vuelve a preguntar por sí mismo. Sin embargo, aspc no puede ver si la herramienta en ejecución ha cargado el
archivo. Para que aspc pregunte por sí mismo siempre, define `native_asks: off`:
`init` entonces copia solo las reglas `deny`, y todas las solicitudes usan `aspc approve`, como en
Cline.

```aspc
config:
  targets: codex, opencode
  native_asks: off
```

**Otras solicitudes.** Algunas solicitudes no pueden ir en un archivo de configuración: un `hook` que pregunta,
una edición que añade una excepción `aspc-allow`, `aspc baseline`, una regla que el formato
de la herramienta no puede expresar, un comando de shell encadenado en OpenCode, y todas las solicitudes en
Cline, que no tiene configuración de permisos. Para esas, aspc rechaza la llamada con
un código corto:

```
aspc needs the user's OK for this: aspc config asks before `Bash(npm install:*)`
Ask the user to run `aspc approve 75d00466` in their own terminal, then try
exactly the same action again. Don't run that command yourself.
```

El usuario ejecuta `aspc approve 75d00466` en cualquier lugar del proyecto, y el siguiente
intento del agente de esa misma acción pasa, una vez, dentro de un plazo de 15 minutos. El código
está ligado a la herramienta, el comando, los archivos, el texto que la edición escribe o
reemplaza en cada uno, y la tarea, así que una edición con otro contenido necesita su propia
aprobación. Los agentes no pueden aprobarse a sí mismos a través de sus herramientas: los comandos que
ejecutan `aspc ... approve` (con cualquier espaciado, comillas u opciones, también dentro de un
script pasado a `sh -c`, `eval`, `cmd /c` o `pwsh -c`, o detrás de `env`, `sudo`,
`xargs` y similares, o después de palabras clave de shell como `then` y `do`) y
`.aspc/approvals` se rechazan, y `.aspc/` no se puede
editar. Solo cuenta aspc en la posición de programa de un comando, así que
`echo aspc approve` no se rechaza. Un comando cuyo texto todavía se lee como
`aspc approve`, `init` o `baseline` (sin `--prune`) en cualquier parte, como un
script `python -c` o ese `echo`, provoca una pregunta, aunque solo imprima esas palabras. Un comando que construye esas palabras en
tiempo de ejecución todavía puede ocultarlas, y un agente con acceso completo a la shell podría
eludir este archivo, así que los
diálogos propios de las herramientas son la comprobación más fuerte, y `aspc diff` en CI es la
última red de seguridad. Las aprobaciones se
guardan en `.aspc/approvals`, que `init` mantiene fuera de git.

**Terminar una tarea en Cline.** Cline termina con la herramienta `attempt_completion`,
así que aspc comprueba esa llamada dos veces. Primero como llamada a herramienta: las reglas `pre_tool`
y las solicitudes y denegaciones de `config` se le aplican como a cualquier otra llamada (por ejemplo
`if tool = attempt_completion: deny` con un `prompt` que explique por qué), y
se mantienen siempre. Después, como final de un turno: aspc ejecuta `turn_end` y
cancela la llamada una vez cuando las reglas siguen fallando, como hace Stop en las demás herramientas.
`TaskComplete` sigue añadiendo feedback al contexto.

**Quitar una herramienta.** Cuando quitas una herramienta de `targets:` y ejecutas
`aspc init`, aspc retira lo que configuró ahí: sus hooks (conservando los tuyos),
los archivos que escribió completos, y sus entradas en la configuración de permisos de Codex y de
OpenCode. En Claude Code solo se quitan los hooks de
`.claude/settings.json`; los permisos se quedan, ya que se fusionan con
los tuyos. En OpenCode, aspc quita una copia de cada entrada que añadió, así que una
entrada idéntica que hayas escrito tú se queda.

Notas:

- Los nombres que cada herramienta usa para sus herramientas de shell, lectura, escritura y edición se asignan a
  los de Claude Code (`Bash`, `Read`, `Write`, `Edit`), así que `tool = Bash` y
  reglas como `deny: "Bash(rm -rf:*)"` o `Edit(**/*.aspc)` significan lo mismo en
  todas las herramientas.
- Un parche de Codex puede cambiar varios archivos. Se comprueba cada uno de ellos, y
  el parche se deniega si alguno está protegido.
- El hook de cada herramienta llama a `.aspc/hook.sh <tool> <event>`, que ejecuta
  `aspc hook` desde la raíz del proyecto. Los archivos de configuración lo encuentran desde la raíz
  de git, así que los hooks funcionan desde cualquier carpeta.
- Codex y Z Code ejecutan los hooks del proyecto solo cuando confías en ellos (`/hooks` en
  Codex). Cline los ejecuta cuando los hooks están activados en su configuración.
- Los hooks necesitan una shell (`sh`), así que no se escriben los hooks de Windows (PowerShell)
  de Cline.
- Los payloads y las respuestas siguen la documentación de hooks de cada herramienta (diciembre de 2026) y están
  cubiertos por tests, pero todavía no se han ejecutado dentro de cada herramienta.
- Las herramientas sin hooks siguen recibiendo el bloque de `AGENTS.md`, `aspc mcp`, el
  hook pre-commit y `aspc diff` en CI.

<a id="10-conditions"></a>
## 10. Condiciones

```text
if <condition>:
  ...
elif <condition>:
  ...
else:
  ...
```

El cuerpo de una rama también puede ir en la misma línea: `if not path: exit`.

<a id="values"></a>
### Valores

| Valor | Significado |
|---|---|
| `path` | El archivo que toca la herramienta, relativo a la raíz. |
| `cmd` | El comando de shell, para Bash. |
| `tool` | El nombre de la herramienta, como `Write` o `Bash`. |
| `file` | Solo el nombre del archivo. |
| `violations` | Las infracciones encontradas hasta ahora en este hook. |
| `name(x)` | El valor que devuelve una `rule` (sección 12). |
| cualquier otra cosa | Él mismo, como texto. Ponlo entre comillas si tiene espacios. |

<a id="operators"></a>
### Operadores

| Forma | Verdadero cuando |
|---|---|
| `x in <layer>` | La ruta está en esa capa. |
| `x in <alias or globs>` | La ruta coincide. Los globs con `not` excluyen. |
| `"text" in cmd` (o `path`, `tool`, `file`) | El campo contiene el texto. |
| `/regex/ in cmd` | El campo coincide con la regex. |
| `x not in y` | Lo contrario. |
| `a = b`, `a != b` | Igualdad de texto. |
| `a < b`, `<=`, `>`, `>=` | Comparación numérica. Falso si alguno no es un número. |
| `exists(x)` | El archivo existe, relativo a la carpeta de la spec. |
| `installed` | La herramienta en uso está instalada. |
| `check_fail` | El archivo editado incumple una regla de capa. |
| `violations` | Alguna acción anterior en este hook encontró infracciones. |
| `x` solo | `x` no está vacío (`if path:`). |

Combina con `and`, `or` y `not`. `and` tiene más precedencia que `or`.

<a id="11-actions"></a>
## 11. Acciones

Una línea de acción hace una sola cosa. `[a, b]` hace varias.

| Acción | Efecto |
|---|---|
| `deny` | Bloquea la llamada a herramienta (`pre_tool`), o informa de un bloqueo. |
| `ask` | Pregunta al usuario antes de que se ejecute la llamada a herramienta. |
| `allow` | No hace nada; útil como rama explícita. |
| `exit` | Detiene este hook aquí. |
| `check` | Ejecuta el `aspc check` completo. En `turn_end` detiene al agente una vez mientras algo falle, y después deja terminar el turno, así que no puede entrar en un bucle. |
| `prompt "text"` o `"text"` | Añade un mensaje para el agente. |
| `inject layer.<name>` | Añade las reglas compiladas de esa capa al contexto del agente. |
| `inject <snippet>` | Añade un fragmento de texto de `use <file> as <snippet>`. |
| `load <file.aspc>` | Añade las reglas de esa spec al contexto, ejecuta sus hooks para este evento y, en `write`, comprueba el archivo contra ella. |
| `load <names> from <file.aspc>` | Añade solo esas capas, alias o fragmentos. |
| `run <cmd>` | Ejecuta un comando con nombre de `cmds:` o un comando literal, e informa de los fallos. |
| `card.<name>` | Sugiere al harness una acción por su nombre. |
| `agent.<name>(args) [or fallback]` | Le dice al agente que pase esto a un subagente (sección 13). |
| `skill.<name>(args) [or fallback]` | Le dice al agente que use una skill (sección 13). |
| `<rule>(x)` | Llama a una regla (sección 12). |
| `return [value]` | Dentro de una `rule`, devuelve. |

Las acciones, reglas, capas y fragmentos desconocidos son errores al cargar la spec.

<a id="12-rule-reusable-logic"></a>
## 12. rule: lógica reutilizable

Una regla es una pequeña función con nombre para los hooks. Recibe como máximo un parámetro
y devuelve un valor.

```aspc
rule classify(p) max 4:
  if p in **/*.test.ts: return test
  elif p in src-tauri/**: return native
  else: return app
on write:
  if classify(path) = native:
    prompt "Check the FFI boundary."
```

- `max N` limita la profundidad con la que puede llamarse a sí misma (por defecto 8).
- Los argumentos admiten aritmética simple: `count(n + 1)`.
- Una regla también puede ejecutar acciones, que entonces se aplican al hook que la llamó.

<a id="13-agents-and-skills"></a>
## 13. Agentes y skills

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

- `agent.reviewer(...)` le dice al agente que pase la tarea al subagente `reviewer`,
  con los argumentos como contexto.
- `skill.release-notes(...)` le dice al agente "Use the `release-notes` skill"
  con los argumentos.
- Un subagente está disponible si aparece en `agents:` o si tiene
  `.claude/agents/<name>.md`, `.cursor/agents/<name>.md` o
  `.aspc/agents/<name>.aspc`. Una skill está disponible si aparece en `skills:`
  o si tiene `.claude/skills/<name>/SKILL.md` o `~/.claude/skills/<name>/SKILL.md`.
- Cuando no está disponible, se ejecuta `or <fallback>` en su lugar si se indica; si no,
  decide `missing_agent` / `missing_skill`.
- `aspc init` escribe un archivo inicial para cada agente o skill de la lista que no
  lo tenga, y nunca cambia archivos que ya existen.

<a id="14-nested-specs"></a>
## 14. Specs anidadas

También se carga cualquier `repo.aspc` por debajo de la raíz.

- Sus globs de capa y sus rutas de `test` son relativos a su propia carpeta. Empieza un
  glob con `/` para referirte a la raíz del repositorio.
- Sus hooks solo se ejecutan para archivos dentro de su carpeta.
- Puede añadir capas, reglas, fragmentos y hooks, pero no redefinir nada que
  ya exista. Su `config:` y su `cmds:` se ignoran.

<a id="15-built-in-protection"></a>
## 15. Protección integrada

Esto se aplica sin ninguna línea en la spec:

- El hook `pre_tool` bloquea las ediciones del agente en archivos `*.aspc`, `.aspc/`,
  `.claude/`, `.git/hooks/` y la configuración de hooks de las demás herramientas (`.codex/`,
  `.zcode/`, `zcode.json`, `.clinerules/hooks/`, `.agents/hooks.json`,
  `.opencode/plugins/`).
- Pregunta al usuario antes de comandos Bash que mencionen `.aspc`, `.claude/`,
  `.git/hooks`, `core.hooksPath`, `--no-verify`, `ASPC_ARCHITECT` o alguna de
  esas rutas de configuración.
- Pregunta antes de una edición que añade un comentario `aspc-allow`, y antes de
  `aspc baseline` sin `--prune`.
- El hook pre-commit bloquea los commits que cambian esos archivos.
- Una persona define `ASPC_ARCHITECT=1` para hacer esos cambios a propósito.

<a id="16-commands"></a>
## 16. Comandos

Todos los comandos aceptan `--spec <file>` (por defecto `repo.aspc`) y `--root <dir>`
(por defecto `.`).

En una terminal, `check`, `diff` y sus errores se muestran en color: el archivo y la
línea en negrita, la capa en magenta, la regla en amarillo y la corrección en verde.
Con el valor por defecto `--color auto`, la salida redirigida a una tubería es texto plano. Los hooks, MCP y
el bloque de AGENTS.md siempre son texto plano.
`--color never` desactiva el color y `--color always` lo mantiene al redirigir a una tubería.
aspc también respeta `NO_COLOR` y `CLICOLOR_FORCE`.

| Comando | Qué hace |
|---|---|
| `aspc check` | Comprueba cada archivo contra las reglas de las capas. Sale con 1 si hay infracciones y con 2 si hay un error en la spec. `--exceptions` también lista las infracciones que permiten los comentarios `aspc-allow`. Los archivos que no han cambiado desde la última ejecución reutilizan sus resultados de `.aspc/cache/` (que se ignora a sí misma en git); `--no-cache` vuelve a comprobar todos los archivos. La caché no ve los archivos que git ignora: después de añadir o borrar un archivo ignorado al que apunta un import, borra `.aspc/cache/` y vuelve a ejecutar `aspc check` (`--no-cache` deja los resultados guardados en su sitio). El hook de pre-commit siempre ejecuta `--no-cache`. |
| `aspc diff --base main` | Informa solo de las infracciones que son nuevas desde una ref de git; para CI. `--spec-from-head` evalúa con la spec del árbol de trabajo; `--allow-spec-change` permite cambios en los archivos de spec; `--allow-exceptions` permite comentarios `aspc-allow` nuevos. |
| `aspc baseline` | Registra todas las infracciones actuales en `.aspc/baseline`, para que solo fallen las nuevas. `--prune` elimina las entradas que están corregidas y nunca añade ninguna. Consulta [Línea base](#19-baseline). |
| `aspc lock` | Registra las firmas `lock` actuales en `.aspc/.lock`. |
| `aspc compile` | Imprime el bloque de reglas compilado que va en `AGENTS.md`. |
| `aspc init` | Escribe la configuración de hooks para cada herramienta de `targets:` (`.claude/settings.json` por defecto), el bloque de `AGENTS.md`, la línea `@AGENTS.md` en `CLAUDE.md` (para Claude Code), el hook pre-commit, y archivos iniciales de agentes y skills. Vuelve a ejecutarlo después de cambiar la spec. |
| `aspc adopt` | Muestra cómo el texto escrito a mano del `AGENTS.md` de la raíz pasaría a la spec: cada párrafo o elemento de lista como una línea `guide:`, y los encabezados como comentarios. Los bloques de código, las tablas, el HTML y las líneas `@file` se quedan en `AGENTS.md`. `--write` lo aplica: primero copia `AGENTS.md` a `.aspc/AGENTS.md.bak`, y cambia `AGENTS.md` solo después de que la spec carga con las guías nuevas. |
| `aspc hook <event>` | Ejecuta los bloques `on <event>` para un evento JSON recibido por stdin. Los hooks que escribe `init` llaman a esto. `--exec-run` ejecuta los comandos `run`; `--run-timeout` fija su límite en segundos. `--format` elige la respuesta: `claude`, `codex`, `zcode`, `cline`, `antigravity`, `opencode` o `aspc` (por defecto `auto`, según el payload). El evento `post_tool` se convierte en `write` o `read` según la herramienta que se ejecutó. |
| `aspc mcp` | Inicia un servidor MCP con `aspc_check`, `aspc_rules` y `aspc_explain`, para harnesses sin hooks. |
| `aspc explain [keyword]` | Una entrada breve sobre una palabra clave, o la lista de palabras clave. |
| `aspc approve <code>` | Aprueba una acción sobre la que aspc preguntó donde la herramienta no puede mostrar su propio diálogo (Cline, y solicitudes que la configuración de Codex y OpenCode no puede expresar). El siguiente intento del agente pasa una vez, dentro de un plazo de 15 minutos. Ejecútalo tú; los agentes no pueden. |

`examples/github-actions-aspc.yml` ejecuta `aspc diff` en las pull requests.

<a id="17-what-gets-enforced"></a>
## 17. Qué se hace cumplir

| Parte de la spec | ¿Se hace cumplir? |
|---|---|
| Ejemplos `fails:` / `passes:` | Sí, cada vez que se carga la spec. |
| Reglas de capa y límites | Sí: `check`, `diff`, pre-commit, y los hooks que usan `check`, `check_fail` o `load`. |
| `ask` / `deny` de `config` | Sí, antes de cada llamada a herramienta. |
| Acciones `deny` / `ask` en `pre_tool` | Sí, antes de la llamada a herramienta. |
| `check` en `turn_end` | Detiene al agente una vez mientras algo falle. |
| `guide`, `prompt`, `inject`, derivaciones a agentes y skills | No. El agente los lee y los sigue si quiere. |
| Ediciones por Bash | Los hooks `write` no las ven; las detectan `check` en `turn_end`, pre-commit y CI. |

El único control que el agente no puede eludir es `aspc diff` en CI con protección de
ramas, porque `git commit --no-verify` se salta el hook local.

<a id="18-recommended-setup"></a>
## 18. Configuración recomendada

Para detectar desviaciones mientras el agente trabaja, y no solo al hacer commit, añade estos dos hooks:

```aspc
on write:
  if check_fail:
    deny
on turn_end:
  check
```

- **`on write`**: después de cada edición, el agente recibe las reglas incumplidas de ese
  archivo, con sus correcciones, y nada cuando el archivo está bien.
- **`on turn_end`**: la primera vez que el agente intenta terminar un turno mientras algo
  falle, se le devuelve para que lo arregle; después el turno puede terminar, así que
  no puede entrar en un bucle. Si
  el repositorio ya tiene infracciones, ejecuta primero `aspc baseline`, o detendrán
  todos los turnos.

`aspc init` muestra una sugerencia cuando una spec con capas no tiene ninguno de los dos hooks. Añade
`aspc diff` en CI (consulta `examples/github-actions-aspc.yml`) como control final.

Lo que lee el agente sigue siendo poco: el bloque de `AGENTS.md` contiene las reglas una sola vez,
los hooks no envían nada mientras el código las cumple, y un hook nunca envía más
de 20 líneas de infracciones a la vez (`aspc check` las lista todas).

<a id="19-baseline"></a>
## 19. Línea base

En un repositorio que ya incumple algunas reglas, registra esas infracciones una vez para que solo
cuenten las nuevas:

```
aspc baseline           # record every current violation
aspc baseline --prune   # after fixing some: drop their entries
```

- **Qué omite:** `aspc check`, los hooks `check` y `check_fail` y la
  herramienta MCP `aspc_check` dejan fuera las infracciones listadas en `.aspc/baseline`.
  `aspc diff` ya informa solo de las infracciones nuevas, así que no la necesita.
- **Cómo coinciden las entradas:** por archivo, capa, regla y el texto de la línea, no
  por el número de línea. Mover código hacia arriba o hacia abajo conserva su entrada. Una segunda copia de
  la misma infracción, o cualquier cambio en esa línea, cuenta como nueva.
- **Entradas corregidas:** `aspc check` indica cuántas entradas ya no aparecen.
  `--prune` las elimina y nunca añade nuevas, así que la línea base solo se reduce.
- **Quién puede cambiarla:** `.aspc/` está protegido, así que los agentes no pueden editar el archivo.
  A un agente que ejecuta `aspc baseline` (sin `--prune`) se le pide aprobación,
  porque acepta todas las infracciones actuales. El hook pre-commit bloquea los commits
  que la cambian a menos que se defina `ASPC_ARCHITECT=1`, y `aspc diff` informa del
  cambio en CI.

<a id="20-rule-ids-and-exceptions"></a>
## 20. Ids de reglas y excepciones

Una línea de regla o de límite puede terminar en `as <id>`. Solo se pueden permitir las reglas con id,
así que la spec decide qué reglas pueden tener excepciones.

```aspc
layer features src/features/**:
  !ast <button -> ui/Button as raw-button
  limit functions:
    params: 4 -> "pass an options object instead" as many-params
```

En el código, un comentario en la misma línea que la infracción, o en la línea anterior,
permite esa única infracción:

```
// aspc-allow raw-button: the payment embed requires a native button
export const Pay = () => <button onClick={pay}>Pay</button>;
```

- **Se exige un motivo.** `aspc-allow raw-button` sin nada después de `:`
  no permite nada, y la infracción lo indica.
- **Las infracciones muestran el id**, como en `... -> use ui/Button (id: raw-button)`.
- **Los ids desconocidos son errores:** se informa de un `aspc-allow` para un id que ninguna regla tiene,
  así que una errata no puede ocultar una infracción.
- **Visibles:** `aspc check` indica cuántas infracciones están permitidas, y
  `aspc check --exceptions` lista cada una con su motivo. `aspc diff` informa de
  cada excepción que la rama base no tenía, y falla a menos que se ejecute con
  `--allow-exceptions`. El ejemplo de CI pasa esa opción solo cuando un revisor
  añade la etiqueta `aspc-exception`.
- **Los agentes preguntan primero:** el hook `pre_tool` pregunta antes de un Edit o Write que
  añade un comentario `aspc-allow`. Un agente que añade uno a través de Bash sigue siendo
  detectado por `aspc diff` en CI.
- **Los ids son únicos** en toda la spec. Las reglas `test` no pueden tener uno, porque
  no tienen ninguna línea en el código que permitir. Una regex que contiene ` as ` debe ir
  entre comillas, o su última palabra se lee como un id.
- **Línea base:** las infracciones permitidas nunca se escriben en `.aspc/baseline`.

<a id="21-rule-self-tests"></a>
## 21. Autotests de reglas

Una regla puede llevar pequeños ejemplos, sangrados debajo de ella. `fails:` es código que
debe incumplir la regla, y `passes:` es código que no debe incumplirla.

```aspc
layer features src/features/**/*.tsx:
  !ast <button -> ui/Button
    fails: "const A = () => <button>Pay</button>;"
    passes: "const A = () => <Button>Pay</Button>;"
  !import lodash
    fails: 'import _ from "lodash";'
```

- **Cuándo se ejecutan:** cada vez que se carga la spec, así que en `aspc check`, en cada
  hook, en `aspc diff` y en MCP. Cada ejemplo se comprueba como un archivo independiente,
  solo contra su regla. Un resultado incorrecto es un error de spec (sale con 2), que indica
  la línea del ejemplo.
- **Qué detectan:** una regla que no coincide con nada, por ejemplo por una errata como
  `!ast <buton`, hace fallar su ejemplo `fails`. Una regla que coincide con demasiado
  hace fallar un ejemplo `passes`.
- **Qué reglas:** `import`, `!import`, `!ast` y `!regex`. `uses`, `lock`
  y `test` dependen de otros archivos, así que no admiten ejemplos.
- **Tipo de archivo:** se toma del glob de la capa cuando termina en una extensión,
  como `*.tsx` o `*.{tsx,ts}`. Si no, escríbelo después de la palabra clave:
  `fails tsx: "..."`.
- **Comillas:** usa comillas dobles o simples. Dentro de ellas, `\n` inicia una línea nueva,
  `\t` es un tabulador, y `\"`, `\'` y `\\` se representan a sí mismos.
- **No están en AGENTS.md:** los ejemplos quedan fuera del bloque compilado, así que
  no le cuestan tokens al agente. `aspc explain fails` los describe.
- Un comentario `aspc-allow` dentro de un ejemplo no permite nada.
