<p align="center"><a href="../GETTING_STARTED.md">English</a> · <a href="../zh-CN/GETTING_STARTED.md">简体中文</a> · <a href="../zh-TW/GETTING_STARTED.md">繁體中文</a> · <a href="../ja/GETTING_STARTED.md">日本語</a> · <a href="../es/GETTING_STARTED.md">Español</a> · <a href="../pt-BR/GETTING_STARTED.md">Português (Brasil)</a></p>

*Esta es una traducción. La [versión en inglés](../GETTING_STARTED.md) es la referencia y puede estar más actualizada.*

<a id="getting-started-with-aspc"></a>
# Primeros pasos con aspc

Esta guía lleva un proyecto desde cero hasta tener un agente que se comprueba
automáticamente mientras trabaja. Lleva unos diez minutos.

La configuración se hace una sola vez, a mano. A partir de ahí, todo lo que aparece en
[Qué se ejecuta automáticamente](#6-what-runs-automatically) ocurre sin que ni tú ni
el agente hagan nada.

<a id="1-install-aspc"></a>
## 1. Instala aspc

aspc es un programa en Rust. Necesitas Rust (`cargo`) y un compilador de C, que
necesitan los analizadores de código.

```sh
cargo install --git https://github.com/vCel/aspc
# or, from a copy of the repo:
cargo install --path .
```

aspc analiza TypeScript, JavaScript, Python y Rust. Para que el binario ocupe
menos, incluye solo los lenguajes que uses. Si una regla o `limit functions`
necesita analizar un archivo de un lenguaje que se dejó fuera, `check`, `diff` y
los hooks fallan en ese archivo y te dicen qué feature añadir, así que deja fuera
solo los lenguajes que tu repositorio no tiene:

```sh
cargo install --git https://github.com/vCel/aspc --no-default-features --features lang-ts
# features: lang-ts (TypeScript y TSX), lang-js, lang-python, lang-rust
```

`aspc --version` lista los lenguajes que incluye.

Comprueba que está en tu `PATH`, porque todos los hooks llaman a `aspc`:

```sh
aspc --version
```

<a id="2-write-a-first-spec"></a>
## 2. Escribe una primera spec

Crea `repo.aspc` en la raíz de tu proyecto. Empieza con poco: dos capas, una
regla y los dos hooks que detectan las desviaciones.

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

Qué hace cada parte:

- **`targets`**: las herramientas de programación que se configuran. Usa cualquiera de `claude`, `codex`,
  `zcode`, `cline`, `antigravity`, `opencode`, o `all`. Sin esta clave, aspc
  configura solo Claude Code.
- **`deny`**: una regla de permisos, que se comprueba antes de cada llamada a herramienta.
- **`layer`**: un grupo de archivos y sus reglas. Aquí, `ui` no puede importar
  nada de otras capas, y `features` puede importar `ui` pero no `axios`.
- **`guide`**: un consejo que el agente lee. No se comprueba.
- **`on write` / `on turn_end`**: después de cada edición, el agente se entera de cualquier
  regla que incumpla el archivo, y la primera vez que intenta terminar su turno mientras algo falle,
  se le devuelve para que lo arregle.

Ejecuta una comprobación para ver en qué estado está el proyecto:

```sh
aspc check
```

`aspc explain` lista todas las palabras clave, y [LANGUAGE.md](LANGUAGE.md) cubre
el lenguaje completo. [EXAMPLES.md](EXAMPLES.md) tiene specs más grandes de las que copiar.

<a id="3-existing-project-record-todays-breaks"></a>
## 3. ¿Proyecto existente? Registra las infracciones actuales

Si `aspc check` informa de infracciones que no puedes corregir hoy, regístralas, para que solo las nuevas
detengan al agente:

```sh
aspc baseline
```

Las entradas corregidas se eliminan con `aspc baseline --prune`.

<a id="4-run-aspc-init"></a>
## 4. Ejecuta `aspc init`

```sh
aspc init
```

Para la spec anterior imprime:

```
updated .claude/settings.json
updated .aspc/hook.sh
updated .codex/hooks.json
updated AGENTS.md
updated CLAUDE.md
updated .git/hooks/pre-commit
```

| Archivo | Para qué sirve |
|---|---|
| `AGENTS.md` | Un bloque con las reglas, que el agente lee. Tu propio texto en el archivo se conserva. |
| `CLAUDE.md` | Una línea `@AGENTS.md`, para que Claude Code cargue ese bloque. |
| `.claude/settings.json` | Los hooks y permisos de Claude Code. |
| `.codex/hooks.json` | Los hooks de Codex. |
| `.zcode/config.json` | Los hooks de Z Code (con `zcode` en `targets`). |
| `.clinerules/hooks/` | Los scripts de hooks de Cline (con `cline`). |
| `.agents/hooks.json` | Los hooks de Antigravity (con `antigravity`). |
| `.opencode/plugins/aspc.js` | Un plugin de OpenCode (con `opencode`). |
| `.aspc/hook.sh` | El script al que llama el hook de cada herramienta. |
| `.git/hooks/pre-commit` | `aspc check --no-cache` antes de cada commit. |

`aspc check` también guarda `.aspc/cache/`, los resultados de los archivos que no
han cambiado desde su última ejecución. La carpeta se ignora a sí misma en git y
se puede borrar sin problema; `aspc check --no-cache` no la usa. La caché no ve
los archivos que git ignora, así que si un import apunta a un archivo ignorado que
añades o borras, borra `.aspc/cache/` y vuelve a ejecutar `aspc check`.
`--no-cache` por sí solo comprueba todos los archivos pero deja los resultados
guardados como estaban, así que el siguiente `aspc check` normal podría
reutilizarlos.

### ¿Ya tienes un AGENTS.md?

`aspc init` solo escribe su propio bloque, entre `<!-- BEGIN ASPC -->` y
`<!-- END ASPC -->`, y conserva el resto del archivo. El bloque termina con
una línea que le dice al agente que siga las reglas de aspc si algo más en
`AGENTS.md` o `CLAUDE.md` las contradice. Los archivos fuera del repositorio,
como `~/.codex/AGENTS.md`, nunca se tocan.

Para tenerlo todo en un solo sitio, mueve tu propio texto a la spec:

```sh
aspc adopt          # muestra qué se movería; no cambia nada
aspc adopt --write  # lo hace
```

Cada párrafo o elemento de lista se convierte en una línea `guide:` al final
de `repo.aspc`, bajo un comentario con su encabezado. Los bloques de código,
las tablas, el HTML y las líneas `@file` se quedan en `AGENTS.md` tal como
están. `--write` primero copia `AGENTS.md` a `.aspc/AGENTS.md.bak`, y quita
texto de `AGENTS.md` solo después de que la spec carga con las guías nuevas.
Revisa las líneas nuevas al terminar: una guía es un consejo, y la que quieras
que se compruebe puede convertirse en una regla. `adopt` solo lee el
`AGENTS.md` de la raíz.

Vuelve a ejecutar `aspc init` cada vez que cambies `repo.aspc`. La configuración de hooks que
no es de aspc se conserva.

Haz tú mismo el commit de estos archivos. El hook pre-commit bloquea los commits que cambian
la spec o la configuración de hooks a menos que una persona defina `ASPC_ARCHITECT=1`:

```sh
ASPC_ARCHITECT=1 git add -A && ASPC_ARCHITECT=1 git commit -m "Set up aspc"
```

<a id="5-turn-the-hooks-on-in-each-tool"></a>
## 5. Activa los hooks en cada herramienta

Algunas herramientas solo ejecutan los hooks del proyecto después de que los permitas una vez:

| Herramienta | Qué hacer |
|---|---|
| Claude Code | Nada. Lee `.claude/settings.json` al arrancar. |
| Codex | Ejecuta `/hooks` y confía en los hooks del proyecto. Vuelve a hacerlo después de que `aspc init` los cambie. |
| Z Code | Confía en el proyecto cuando Z Code te lo pregunte. |
| Cline | Activa los hooks en la configuración de Cline (Features). Los hooks necesitan `sh`, así que no se ejecutan en Windows si no lo tiene. |
| Antigravity | Nada que mencione su documentación. Aprueba los hooks si te lo pide. |
| OpenCode | Nada. Carga los plugins de `.opencode/plugins/` al arrancar. |

Reinicia la herramienta si ya estaba abierta.

<a id="6-what-runs-automatically"></a>
## 6. Qué se ejecuta automáticamente

Una vez configurado, nadie tiene que iniciar aspc:

| Cuándo | Qué ocurre |
|---|---|
| El agente arranca | Lee las reglas de `AGENTS.md`. |
| Antes de cada llamada a herramienta | aspc comprueba los permisos y protege la spec y la configuración de hooks contra ediciones. Un `deny` detiene la llamada. |
| Después de cada edición | aspc comprueba el archivo editado. Con `if check_fail: deny`, el agente recibe al instante las reglas incumplidas y sus correcciones, y nada cuando el archivo está bien. |
| Al final de un turno | Con `check`, el agente es devuelto una vez para corregir lo que siga fallando. En Cline esto ocurre cuando intenta terminar la tarea. |
| En `git commit` | El hook pre-commit ejecuta `aspc check`. |
| En una pull request | `aspc diff` informa de infracciones nuevas, excepciones nuevas y cambios en la spec (ver más abajo). |

Un `ask` funciona igual en todas partes: la acción espera por ti, en el
diálogo de aprobación propio de la herramienta. Claude Code, Z Code y Antigravity preguntan desde el hook.
Para Codex y OpenCode, `init` copia tus reglas `ask` y `deny` en su
propia configuración de permisos (`.codex/rules/aspc.rules` y la lista `permissions`
de `opencode.json`), así que también preguntan. Codex lee esas reglas en cuanto
confías en el proyecto. Si prefieres que aspc pregunte por sí mismo también ahí, añade
`native_asks: off` a `config`.

Cline no tiene configuración de permisos, y algunas solicitudes no se pueden escribir en ella
(consulta "Otras solicitudes" en docs/es/LANGUAGE.md). Para esas, el agente te da un código
en su lugar:

```
Ask the user to run `aspc approve 75d00466` in their own terminal, then try
exactly the same action again.
```

Ejecuta `aspc approve 75d00466` en tu terminal y dile al agente que continúe.
El código cubre solo esa acción, una vez, durante 15 minutos.

Por ejemplo, si el agente escribe `import axios from "axios"` en
`src/features/cart.ts`, recibe esto justo después de la edición:

```
aspc rules broken in `src/features/cart.ts`:
src/features/cart.ts:1 [features] !import axios -> use src/api/client instead
```

<a id="7-add-the-ci-gate"></a>
## 7. Añade el control en CI

Un agente puede saltarse el hook pre-commit local con `git commit --no-verify`.
El control que no puede saltarse es `aspc diff` en CI con protección de ramas.

1. Copia `examples/github-actions-aspc.yml` en `.github/workflows/aspc.yml`.
2. En la protección de ramas de tu repositorio, haz obligatoria la comprobación `aspc diff`.
3. Envía los cambios en `*.aspc`, `.aspc/` y la configuración de hooks a una persona
   que los revise, por ejemplo con CODEOWNERS.

Los comentarios al principio de ese workflow explican las dos etiquetas de revisión que
usa.

<a id="8-changing-the-rules"></a>
## 8. Cambiar las reglas

Los agentes no pueden editar `repo.aspc`, `.aspc/` ni la configuración de hooks, y los commits que
los cambian se bloquean. Para cambiarlos tú, define `ASPC_ARCHITECT=1`:

```sh
# edit repo.aspc, then:
aspc init
ASPC_ARCHITECT=1 git add -A && ASPC_ARCHITECT=1 git commit -m "Update aspc rules"
```

`aspc init` puede escribir archivos de configuración nuevos (por ejemplo `.codex/hooks.json`
cuando añades un target), y retira sus hooks de una herramienta que hayas quitado de
`targets:`. `git add -A` también los añade al stage, mientras que `git commit -a`
los dejaría fuera; revisa `git status` antes si tienes otro trabajo en
curso.

<a id="tools-without-hooks"></a>
## Herramientas sin hooks

Cualquier agente que lea `AGENTS.md` recibe las reglas. Para herramientas sin hooks,
`aspc mcp` inicia un servidor MCP con `aspc_check`, `aspc_rules` y
`aspc_explain`, y el hook pre-commit y CI siguen aplicándose.
