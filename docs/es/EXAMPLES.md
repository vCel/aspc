<p align="center"><a href="../EXAMPLES.md">English</a> · <a href="../zh-CN/EXAMPLES.md">简体中文</a> · <a href="../zh-TW/EXAMPLES.md">繁體中文</a> · <a href="../ja/EXAMPLES.md">日本語</a> · <a href="../es/EXAMPLES.md">Español</a> · <a href="../pt-BR/EXAMPLES.md">Português (Brasil)</a></p>

*Esta es una traducción. La [versión en inglés](../EXAMPLES.md) es la referencia y puede estar más actualizada.*

<a id="aspc-examples-agentsmd-vs-aspc"></a>
# Ejemplos de aspc: AGENTS.md frente a aspc

Cada ejemplo de abajo toma un conjunto de reglas que podrías escribir en un
`AGENTS.md` simple, escribe esas mismas reglas en aspc y muestra qué cambia.
Todas las specs de aspc de esta página se cargan en aspc 0.13.0, y las salidas que se muestran son las que aspc
imprimió cuando lo ejecutamos.

La versión corta:

- **AGENTS.md es un consejo.** El agente lo lee una vez y lo sigue si se
  acuerda. Nada le avisa cuando se desvía.
- **aspc se comprueba.** Las reglas se ejecutan después de cada edición, al final de cada turno, al
  hacer commit y en CI. El agente solo se entera de una regla cuando la incumple.
- **El agente lee menos.** Las reglas que aspc hace cumplir mediante hooks y
  configuración nunca llegan al contexto del agente. "El agente lee" más abajo cuenta los
  caracteres que cada versión pone delante del agente al inicio de una
  sesión (unos cuatro caracteres por token).

Contenido:

1. [Una aplicación por capas](#1-a-layered-app)
2. [Proteger comandos](#2-guarding-commands)
3. [Contexto bajo demanda y derivaciones](#3-context-on-demand-and-hand-offs)
4. [Planificar antes de escribir código nuevo](#4-plan-before-new-code)
5. [Un monorepo con reglas compartidas](#5-a-monorepo-with-shared-rules)
6. [Adoptar aspc en un repositorio existente](#6-adopting-aspc-in-an-existing-repo)
7. [Todo junto: una aplicación de escritorio](#7-putting-it-together-a-desktop-app)
8. [Dividir una spec en varios archivos](#8-splitting-a-spec-across-files)
9. [Patrones para encadenar](#9-patterns-for-chaining)

<a id="1-a-layered-app"></a>
## 1. Una aplicación por capas

Un sistema de diseño, features construidas sobre él y un shell de aplicación encima.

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

**Qué cambia**

- **Al agente se le avisa al instante.** Después de que escribe
  `<button onClick={() => fetch("/pay")}>` en una feature, el hook de edición envía:

  ```
  aspc rules broken in `src/features/Pay.tsx`:
  src/features/Pay.tsx:1 [features] !ast <button -> use ui/* (id: raw-elements)
  src/features/Pay.tsx:1 [features] !ast fetch( -> call the api client in src/app/api.ts
  ```

- **También se detectan las desviaciones en otras partes.** Si un archivo de ui importa una feature, incluso
  mediante una edición por Bash que el hook de escritura nunca ve, la comprobación de fin de turno detiene
  al agente con `src/ui/X.tsx:1 [ui] uses ../features/Pay (in layer features, not in: none)`.
- **Los tests se ejecutan solo cuando importan**: `run test` se dispara después de ediciones en
  features, y solo cuando el archivo está limpio.
- **La regla se prueba a sí misma**: si alguien rompe más adelante el patrón `<button`,
  el ejemplo `fails` impide que la spec se cargue.
- **El agente lee:** unos 640 caracteres en la versión de AGENTS.md, unos 690
  en el bloque de aspc. Aquí las dos están cerca, porque el agente debería conocer
  las reglas de las capas desde el principio. La diferencia es que aspc las comprueba.

<a id="2-guarding-commands"></a>
## 2. Proteger comandos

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

**Qué cambia**

- **Se bloquea antes de ejecutarse.** `rm -rf build` se deniega, `git push --force`
  y `pnpm add lodash` esperan tu visto bueno, y un simple `npm install` o `ls` pasan
  sin decir nada.
- **La regla de `.env` se convierte en un permiso** en `.claude/settings.json`, así que
  Claude Code rechaza la lectura por sí mismo.
- **El agente lee:** unos 150 caracteres en AGENTS.md. En aspc ninguna de estas
  reglas llega al bloque de AGENTS.md; el agente solo ve un mensaje cuando
  intenta uno de estos comandos.

<a id="3-context-on-demand-and-hand-offs"></a>
## 3. Contexto bajo demanda y derivaciones

Una aplicación Tauri con código Rust detrás de una frontera FFI. Las notas de FFI solo importan
cuando el agente trabaja en Rust, así que no deberían estar presentes en todas las sesiones.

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

**Qué cambia**

- **Las notas llegan cuando hacen falta.** Cuando el agente lee un archivo Rust,
  `inject` añade el texto de `docs/ffi.md` y repite las reglas de native, para que
  estén frescas cuando empieza a trabajar ahí. Leer un archivo de features no añade
  nada, y las notas de FFI nunca están en AGENTS.md.
- **Una sola `rule` lo enruta todo.** `area(path)` se escribe una vez y la usan
  los dos hooks.
- **Las derivaciones ocurren en orden.** Una edición limpia de Rust recibe "Delegate to the
  `ffi-reviewer` sub-agent: Review this FFI change, src-tauri/src/lib.rs". Una
  edición de Rust que añade `.unwrap()` se bloquea primero, así que el revisor solo ve
  código que ya cumple las reglas.
- **Las alternativas vienen incluidas.** Si el agente `ffi-reviewer` no está instalado,
  se envía en su lugar el texto que va después de `or`.
- **El agente lee:** unos 390 caracteres en AGENTS.md, unos 400 en el bloque de
  aspc, que contiene las reglas de las capas pero no las notas de FFI ni las derivaciones.

<a id="4-plan-before-new-code"></a>
## 4. Planificar antes de escribir código nuevo

Los archivos de features nuevos parten de un plan acordado. Aquí se usa la skill grill-me
(una entrevista sobre el plan) como control.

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

**Qué cambia**

- **El control es real.** Crear `src/features/Cart.ts` sin un plan se
  deniega, con "Use the `grill-me` skill: Interview the user, then write the
  agreed plan to docs/plans/current.md".
- **Las ediciones de archivos existentes pasan sin decir nada**, porque `not exists(path)` solo
  coincide con archivos nuevos.
- **Una vez que existe el plan**, los archivos nuevos pasan con un recordatorio para seguirlo.
- Guarda los planes fuera de `.aspc/`: aspc impide que los agentes editen esa carpeta.
- La grill-me publicada solo la puedes iniciar tú (`/grill-me`). Para que el
  agente pueda iniciarla, cópiala en `.claude/skills/grill-me/` y quita
  `disable-model-invocation: true`.

<a id="5-a-monorepo-with-shared-rules"></a>
## 5. Un monorepo con reglas compartidas

Cada paquete tiene sus propias reglas, y las reglas de seguridad se aplican en todas partes.

**Como AGENTS.md** (un archivo por paquete, más uno en la raíz)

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

`specs/security.aspc`, compartido:

```aspc
layer secrets **/*.ts, **/*.tsx:
  !ast document.cookie, localStorage -> "use the session helper in packages/web/src/session.ts"
  !regex (api|secret)_?key\s*=\s*["'] -> "read it from the environment" as hardcoded-key
    fails ts: "const api_key = \"abc\";"
    passes ts: "const apiKey = process.env.API_KEY;"
```

`repo.aspc` en la raíz:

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

**Qué cambia**

- **Las specs anidadas se encuentran automáticamente.** Los globs de cada paquete son relativos
  a su propia carpeta, y sus hooks solo se ejecutan para sus propios archivos.
- **Las reglas compartidas se escriben una vez** y se cargan donde hacen falta.
- **Las pruebas se ejecutan al final de cada turno:** después de `check`, `run test` ejecuta
  `pnpm -r test` e informa al agente de cualquier fallo. Como `check`, devuelve al
  agente una vez como mucho, así que el arreglo no se vuelve a probar en ese turno;
  ejecuta también las pruebas en CI.
- **Una sola comprobación cubre el repositorio:**

  ```
  packages/api/src/routes/r.ts:1 [api] !import react -> the api has no UI code
  packages/api/src/routes/r.ts:2 [secrets] !regex (api|secret)_?key\s*=\s*["'] -> read it from the environment (id: hardcoded-key)
  packages/web/src/pages/P.tsx:2 [web-pages] uses ../../../api/src/db (in layer api, not in: none) -> call the api over HTTP with src/lib/client.ts
  ```

- Con varios archivos AGENTS.md, el agente solo ve las reglas de un paquete si su
  herramienta carga ese archivo. aspc comprueba todos los archivos, trabaje donde trabaje el agente.
- `uses none` mantiene las páginas alejadas de todas las demás capas, incluida la de api.
  `secrets` cubre todos los archivos, pero una capa que también contiene el archivo que importa
  no cuenta para `uses`, así que `../lib/client` sigue estando permitido.

<a id="6-adopting-aspc-in-an-existing-repo"></a>
## 6. Adoptar aspc en un repositorio existente

Un repositorio que ya incumple algunas reglas. Un AGENTS.md simple no tiene un
equivalente real; lo más parecido es "no lo empeores", que nada comprueba.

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

**Qué cambia**

- **Solo fallan las infracciones nuevas.** Después de `aspc baseline`, el `<button>` antiguo de
  `Old.tsx` pasa, y uno nuevo falla.
- **Las excepciones son deliberadas.** Un comentario permite una única infracción, con un
  motivo:

  ```tsx
  // aspc-allow raw-button: the payment embed needs a native button
  export const Pay = () => <button>Pay</button>;
  ```

  `aspc check --exceptions` la lista, y `aspc diff` en CI la informa como
  excepción nueva hasta que un revisor la permita:

  ```
  src/features/Pay.tsx:2 [features] new exception: !ast <button allowed with `aspc-allow raw-button`: the payment embed needs a native button (pass --allow-exceptions once reviewed)
  ```

- **Los agentes no pueden ocultar infracciones.** Tienen que preguntarte antes de añadir un
  comentario `aspc-allow` o de registrar una nueva línea base.

<a id="7-putting-it-together-a-desktop-app"></a>
## 7. Todo junto: una aplicación de escritorio

Una aplicación Tauri con un frontend en SolidJS y un backend en Rust. Esta única spec encadena
casi todo aspc: una cadena de capas con `uses`, una lista de imports permitidos, una frontera
de API bloqueada, ids de reglas y autotests, límites por tipo de archivo, protección de comandos, un
control de planificación, contexto al leer, un hook de escritura que comprueba y luego actúa, una derivación a un subagente
con alternativa, y una comprobación final al terminar cada turno.

Las capas forman una cadena: `features` puede usar `ui` y `state`, `state` puede usar
`ipc`, y solo `ipc` habla con el backend.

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

**Qué cambia**

- **Todas las reglas de aquí se comprueban.** Partiendo de un repositorio limpio, unas cuantas ediciones
  incorrectas producen esto en `aspc check`:

  ```
  src-tauri/src/lib.rs:1 [native] !regex \.unwrap\(\) -> return an error instead of panicking (id: unwrap)
  src/features/Cart.tsx:1 [features] !import @tauri-apps/api/core -> call the backend through src/state (id: direct-ipc)
  src/features/Cart.tsx:2 [features] uses ../ipc/cart (in layer ipc, not in: ui, state)
  src/features/Cart.tsx:3 [features] !ast <button -> use ui/Button or ui/Dialog (id: raw-element)
  src/features/Cart.tsx:3 [features] !regex #[0-9a-fA-F]{6}\b -> use a colour token from ui/tokens.css (id: hex-colour)
  src/ipc/cart.ts:1 [ipc] lock signature drift on `getCart`: was `export async function getCart()`, now `export async function getCart(id: string)`
  ```

  En la versión de AGENTS.md, cada una de estas es una frase que el agente tiene que
  recordar.
- **La frontera de la API está bloqueada.** Después de `aspc lock`, cambiar una función
  exportada en `src/ipc` falla hasta que una persona vuelva a ejecutar `aspc lock`. Los agentes
  no pueden escribir en `.aspc/`, así que no pueden aprobar su propio cambio.
- **Cada hook hace una sola tarea, en orden:**
  - **`pre_tool`:** `rm -rf dist` se deniega antes de ejecutarse. Crear
    `src/features/Checkout.tsx` sin un plan se deniega con "Use the `grill-me`
    skill: Agree a plan with the user and save it to docs/plans/current.md".
    Las ediciones de archivos existentes no se ralentizan.
  - **`read`:** abrir un archivo Rust añade docs/ffi.md al contexto del agente.
    El trabajo de frontend nunca lo carga.
  - **`write`:** un archivo con infracciones se bloquea primero, con las reglas que incumple.
    Solo un archivo Rust limpio sigue adelante con `run cargo` y la derivación a
    `ffi-reviewer`. Si ese subagente no está instalado, se le dice al agente que vuelva a leer
    docs/ffi.md y revise la frontera por sí mismo. Un archivo de frontend limpio sigue adelante
    con `run test`.
  - **`turn_end`:** la primera vez que el agente intenta terminar mientras alguna regla esté incumplida
    en cualquier parte, incluidos los archivos cambiados mediante Bash, se le devuelve para que lo arregle.
- **`rule area(p)`** clasifica las rutas una vez, y la usan tanto el hook `read` como el
  `write`.
- **Los autotests** protegen las cuatro reglas con id: si alguien edita un patrón de modo que
  no coincida con nada, la spec deja de cargarse.
- **Las excepciones siguen siendo deliberadas.** Como las reglas tienen id, un comentario como
  `// aspc-allow raw-element: native file picker` permite una única infracción, y
  `aspc diff` en CI la informa para su revisión.
- **El agente lee:** unos 1,490 caracteres en la versión de AGENTS.md, más
  docs/ffi.md si se le dice al agente que lo lea desde el principio. El bloque de aspc tiene
  unos 1,340 caracteres. La protección de comandos, el control de planificación, las notas de FFI, las ejecuciones de tests
  y la derivación a revisión nunca llegan a él; el agente solo se entera de ellos cuando
  se aplican.

<a id="8-splitting-a-spec-across-files"></a>
## 8. Dividir una spec en varios archivos

Un equipo de plataforma es responsable de las reglas del sistema de diseño. Cada aplicación las importa completas,
añade sus propias capas encima e incorpora reglas compartidas de seguridad y de base de datos.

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

Cada aplicación que usa el sistema de diseño copia las cuatro primeras líneas, y las
copias se van distanciando cuando el equipo de plataforma las cambia.

**Como aspc**

`specs/design-system.aspc`, a cargo del equipo de plataforma:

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

Las tres líneas que llegan a otros archivos hacen cada una algo distinto:

| Línea | Qué incorpora | Nombres |
|---|---|---|
| `use specs/design-system.aspc as ds` | La spec completa: cada capa, alias, fragmento, regla y hook. | Las capas, los alias y los fragmentos reciben el prefijo `ds.`: `ds.tokens`, `ds.primitives`, `ds.patterns`. Las reglas y los hooks conservan sus nombres. |
| `load secrets from specs/security.aspc` | Solo las piezas nombradas. | Sin cambios: `secrets`. |
| `load specs/migrations.aspc` dentro de `on write` | La spec completa, pero solo mientras ese hook se ejecuta para un archivo que coincide. | Sin cambios. |

**Qué cambia**

- **La spec importada conserva su propia cadena de capas.** Dentro de
  `design-system.aspc` las capas dicen `uses tokens`; después de la importación, aspc
  lo lee como `uses ds.tokens`, así que el equipo de plataforma escribe nombres simples y
  nunca necesita conocer el prefijo.
- **Las capas locales apuntan a otros archivos.** `features` dice `uses ds.patterns`,
  que es una capa definida en otro archivo. Un nombre incorrecto impide que la spec
  se cargue, igual que con uno local.
- **Una sola comprobación lo cubre todo:**

  ```
  src/ds/tokens/bad.ts:1 [ds.tokens] uses ../../features/Pay (in layer features, not in: none)
  src/features/Pay.tsx:1 [secrets] !regex (api|secret)_?key\s*=\s*["'] -> read it from the environment (id: hardcoded-key)
  src/features/Pay.tsx:1 [features] uses ../ds/primitives/Box (in layer ds.primitives, not in: ds.patterns)
  ```

  La etiqueta `[ds.tokens]` muestra de qué archivo vino una regla incumplida.
- **Las reglas de migraciones se cargan solo cuando hacen falta.** Se quedan fuera del
  contexto del agente hasta que escribe en `db/migrations/`. Entonces el hook de escritura añade la
  capa de migraciones al contexto y comprueba el archivo:

  ```
  db/migrations/002.sql:1 [migrations] !regex DROP\s+TABLE -> add a new migration that renames the table instead
  ```

  `aspc check`, y por tanto `turn_end` y CI, no ejecutan las reglas cargadas en un hook.
  Usa un `load migrations from specs/migrations.aspc` de nivel superior si CI también debe
  hacerlas cumplir.
- **La misma spec sirve para cada paquete.** Los globs de una spec importada se leen desde
  la carpeta de la spec que la importa. Así, `packages/web/repo.aspc` puede decir
  `use ../../specs/design-system.aspc as ds`, y entonces `ds.tokens` cubre
  `packages/web/src/ds/tokens/**`.
- **El agente lee:** unos 540 caracteres en la versión de AGENTS.md, unos 650
  en el bloque de aspc, que lista las capas importadas con sus nombres `ds.`.
  La regla de migraciones no está en él; el agente solo la ve cuando escribe una
  migración.

<a id="9-patterns-for-chaining"></a>
## 9. Patrones para encadenar

Los hooks se ejecutan de arriba abajo, y cada rama puede hacer varias cosas. Estos son
los patrones usados arriba.

| Patrón | Ejemplo | Úsalo para |
|---|---|---|
| Comprobar y luego actuar | `if check_fail: deny` y después `elif ...: run test` | Ejecutar los pasos más lentos solo con código limpio. |
| Varias acciones | `[deny, skill.grill-me(...)]` | Bloquear y decir qué hacer en su lugar, en un solo paso. |
| Enrutar con una regla | `rule area(p)` y después `if area(path) = native:` | Escribir la lógica de rutas una vez y usarla en todos los hooks. |
| Alternativa | `agent.x(...) or "do it yourself"` | Funcionar tanto si hay un subagente instalado como si no. |
| Solo archivos nuevos | `not exists(path)` en `pre_tool` | Controlar la creación sin ralentizar las ediciones. |
| Carga bajo demanda | `on read:` con `inject layer.x` | Mantener las reglas que rara vez hacen falta fuera de todas las sesiones. |
| Specs compartidas | `load x from specs/y.aspc`, `repo.aspc` anidados | Escribir una regla una vez para muchos paquetes. |
| Importar una spec completa | `use specs/y.aspc as y`, y después `uses y.layer` | Reutilizar las capas de otro equipo con su propio prefijo. |
| Autotests | `fails:` / `passes:` bajo una regla | Detectar una regla que deja de coincidir. |
| Cadena de capas | `uses` en cada capa | Hacer que las dependencias fluyan en un solo sentido. |
| Bloquear una frontera | `lock "export function *"` | Hacer que los cambios de la API necesiten la aprobación de una persona. |
| Control final | `on turn_end: check`, `aspc diff` en CI | Detectar las desviaciones que los hooks no vieron. |

Consulta [LANGUAGE.md](LANGUAGE.md) para ver todas las palabras clave.
