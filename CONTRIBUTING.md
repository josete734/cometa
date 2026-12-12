# Contributing to Cometa

[En castellano](#en-castellano)

Cometa has two Rust crates. `crates/cometa` contains the desktop UI, and `crates/core` contains the drivers, flight engine, video and detection code. `port-base/` preserves the old Python reference.

## Set up and check a change

Install stable Rust, rustfmt, Clippy, the FFmpeg development libraries and Clang. Use the shared FFmpeg build pinned in the [release workflow](.github/workflows/release.yml) on Windows. Set `FFMPEG_DIR` and `LIBCLANG_PATH` to your local installations. On macOS, install FFmpeg and pkg-config with Homebrew.

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo run -p cometa --release -- --demo
```

In the PR, explain the behavior that changes and how you tested it. If you change a driver or flight logic, describe the simulated or bench tests and the affected models. Keep real credentials, flight positions and device identifiers out of public logs and captures. Send flight-safety and security reports through the [private reporting channel](SECURITY.md).

Use English for code and commit messages. Put English first in public docs, with links to their Spanish counterparts. Keep in-app labels in Spanish until the interface supports language selection.

## En castellano

Gracias por querer mejorar Cometa. Esta guía explica cómo preparar el entorno, qué comprobaciones debe pasar un cambio, qué reglas aplican al código de vuelo y cómo se publica una versión.

Cometa controla un dron real. Un fallo en el código de vuelo no es solo un fallo de software: puede estrellar un aparato. Por eso las reglas de seguridad de este documento tienen prioridad sobre cualquier otra consideración (plazos, comodidad, estilo).

## Estructura del proyecto

Workspace de Rust con dos crates:

- `crates/core` (`cometa-core`): protocolo, motor de sesión, drivers, vídeo y detección. Sin interfaz.
- `crates/cometa`: el binario `cometa`, con la interfaz egui/eframe.

El motor del DJI Neo vive en `crates/core/src/drivers/neo.rs`; su banco de failsafes, en `drivers/neo_firefight.rs`. La carpeta `port-base/` es una copia de solo lectura del código Python original: no forma parte del workspace y no se edita. Más detalle en [docs/arquitectura.md](docs/arquitectura.md).

## Preparar el entorno

No hay versión mínima de Rust declarada (`rust-version`); el CI usa la toolchain `stable`. Instala Rust con [rustup](https://rustup.rs) y los componentes `rustfmt` y `clippy`.

La compilación por defecto enlaza FFmpeg (feature `ffmpeg`, crate `ffmpeg-next` 9.1), que necesita las cabeceras de FFmpeg y `libclang` (bindgen).

### Windows

Es la plataforma de destino y la única de la que salen binarios de release.

1. Descarga la build FFmpeg 9.1 `win64-gpl-shared` de BtbN y descomprímela.
2. Instala LLVM (para `libclang`).
3. Define las variables de entorno y añade el `bin` de FFmpeg al `PATH`:
   - `FFMPEG_DIR`: carpeta de FFmpeg.
   - `LIBCLANG_PATH`: p. ej. `C:\Program Files\LLVM\bin`.
4. Para ejecutar, las DLL de FFmpeg deben estar junto al `.exe`.

La versión exacta y el SHA-256 que usa el CI están en `.github/workflows/release.yml`.

### macOS

```sh
brew install ffmpeg pkg-config
cargo build --release
./target/release/cometa --demo
```

### Linux

Instala los paquetes de desarrollo de FFmpeg, `pkg-config` y `libclang` de tu distribución. Linux no se ha probado: puede requerir paquetes adicionales (p. ej. D-Bus para BLE) y las features x11/wayland de eframe. El Wi-Fi automático hacia el dron no está soportado (hay que usar `--no-wifi` y conectar a mano), y varias piezas son solo de Windows: BLE por WinRT, HID de la Legion Go, lectura de credenciales por USB y decodificación D3D11VA.

### Sin FFmpeg

Para tocar partes que no dependen del vídeo compila sin FFmpeg con `-p cometa-core --no-default-features` (el binario `cometa` siempre arrastra la feature por defecto de core). El decodificador pasa a ser `NullDecoder`. Solo el paso 3 de `scripts/verify.sh` es una variante real sin FFmpeg.

### Probar sin dron

`cometa --demo` arranca una sesión simulada (telemetría sintética, patrón de vídeo o un fichero en bucle con `COMETA_DEMO_VIDEO`). Es la forma normal de revisar la interfaz sin hardware. La demo no valida el decodificador HEVC real.

En builds de release de Windows el exe es de subsistema GUI: ninguna salida por consola (`--version`, `--selftest`, `--firefight`, `--help`, `--usb`, `--headless`) aparece si no se redirige.

## Comprobaciones antes de abrir un PR

Antes de abrir un PR ejecuta en local las mismas comprobaciones que el CI de release (que solo corre al subir una etiqueta, no en los PR); un PR con alguna en rojo no se fusionará:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

Sin warnings de clippy: se corrigen, no se silencian con `#[allow]` salvo con una razón escrita en el código.

`scripts/verify.sh` (zsh, desde la raíz del repo) automatiza una pasada más amplia: fmt y clippy con y sin FFmpeg, `cargo check`, tests de `core` con y sin FFmpeg, tests del workspace, build de release, `cometa --selftest` y una captura de la demo. Está escrito para macOS/Linux; en Windows ejecuta los tres comandos de arriba.

Notas:

- No fijes en la documentación un número exacto de tests: cambia con cada versión y con los `cfg`. La [guía de arquitectura](docs/arquitectura.md) recoge los comandos para obtener el recuento en cada plataforma.
- Algunos tests dependen de la plataforma (`crsf_sim.rs` solo corre en Unix; otros requieren FFmpeg o Windows). Si tu cambio toca código bajo `cfg`, comprueba que compila en las variantes afectadas.
- El banco de failsafes también corre como test: `cometa --firefight` ejecuta 5 casos (enlace, batería, mando, vídeo, geocerca) contra el motor real del Neo, sin dron ni Wi-Fi, y sale con 0 si todo pasa y con 1 si algo falla.

## Código y estilo

- Código, identificadores, comentarios técnicos y mensajes de commit, en inglés.
- Texto que ve el usuario (interfaz, avisos, toasts, mensajes de error de cara al piloto), en español, con acentos correctos y el tono sobrio del resto de la app.
- El producto se llama **Cometa**. `cometa-rs` solo aparece donde ya es un identificador (la carpeta de datos `%LOCALAPPDATA%\cometa-rs` o `~/.cometa-rs`, también `Documentos\cometa-rs`, y el `app_id`). No lo uses en prosa ni en la interfaz.
- Formato: `cargo fmt`. Sin dependencias nuevas sin discutirlo antes en el PR: cada una amplía la superficie de licencias (ver [THIRD-PARTY.md](THIRD-PARTY.md)).
- Prefiere cambios pequeños y enfocados. Un PR que mezcla refactor y cambio de comportamiento en el motor de vuelo es difícil de revisar y se pedirá que se divida.
- Nada de datos personales en el repositorio: rutas de usuario, nombres de red Wi-Fi, claves, coordenadas reales ni capturas con ellos. El repo es público.

### Commits

Formato `tipo(ámbito): descripción`, en inglés, en imperativo y sin punto final:

```
fix(neo): clear land_hold when the link is lost
feat(ui): show model count on the vision rail
docs(contributing): describe the release process
test(firefight): cover geofence cancel by throttle
```

Tipos habituales: `feat`, `fix`, `docs`, `test`, `refactor`, `perf`, `build`, `ci`, `chore`. El ámbito es el módulo o área (`neo`, `crsf`, `ui`, `video`, `detect`, `update`…).

## Reglas para código crítico de seguridad

Se consideran críticos: el motor de sesión del Neo y los demás drivers (`crates/core/src/drivers/`), la lógica de puertas de despegue (`crates/cometa/src/format.rs` y `crates/core/src/drivers/neo.rs`), el mando y sus interbloqueos, el actualizador y todo lo que decide qué se envía al dron.

1. **No debilites un failsafe.** No se relajan umbrales, no se quitan comprobaciones y no se añaden atajos que salten una puerta (SEGURO, neutral de sticks, GPS, batería, enlace) sin una justificación técnica en el PR y la aprobación explícita del mantenedor. Si dudas, el comportamiento seguro es negarse a actuar.
2. **SEGURO sigue siendo el estado de arranque.** Cometa siempre arranca sin enviar sticks al dron, en cualquier modo de conexión, y el estado no se recuerda entre sesiones. La única excepción es `--demo`, que no tiene dron. El flag `--dry` no tiene efecto y no debe pasar a tenerlo como forma de saltarse SEGURO. Tampoco se persisten ajustes que permitan despegar en condiciones degradadas (el vuelo sin GPS es solo de sesión y exige confirmación cada vez).
3. **Todo cambio en lógica de vuelo lleva tests.** Eso incluye: cálculo de sticks, puertas de despegue, aterrizaje automático, enlace perdido, batería, geocerca, interbloqueo de neutral y gestión del mando. Si el cambio altera un comportamiento de failsafe, añade o actualiza el caso correspondiente de `neo_firefight.rs` y comprueba que `cometa --firefight` sigue pasando.
4. **Distingue lo verificado de lo que no.** Según el mantenedor (ver [docs/primer-vuelo.md](docs/primer-vuelo.md)), hoy solo el DJI Neo está verificado en banca con el dron en el suelo; el descenso automático y ATERRIZAR YA solo se han probado en el banco simulado y en tests de loopback, no en vuelo. ELRS/CRSF no se ha probado con hardware real. No escribas en código, interfaz ni documentación que algo está "probado en vuelo" si no lo está. Los textos de la interfaz deben seguir siendo honestos (por ejemplo, el aviso de que el dron "aplicará su propia acción (sin verificar)" en pérdida de enlace).
5. **No prometas aterrizajes garantizados.** El descenso automático es un stick de gas mínimo sostenido (máximo 15 s), cancelable por el piloto, no una orden de aterrizaje del dron.
6. **Hilos y bloqueos.** El lazo de sesión no debe bloquearse en E/S de disco, red ni UI. Las escrituras lentas van en hilos aparte.
7. **Los fallos de un componente opcional degradan, no tumban.** La detección, el asistente, el actualizador o la grabación no pueden interrumpir el vuelo ni el enlace.
8. **La detección y el asistente informan, nunca vuelan.** No añadas rutas por las que la visión o el LLM puedan enviar órdenes al dron.
9. **Pruebas en el mundo real.** Si tu cambio afecta a qué se envía por el aire, indica en el PR cómo lo has probado (banco, simulador, dron en el suelo) y qué no has podido probar. Nadie debería depender de un cambio de vuelo que solo se ha compilado.

## Proponer un driver nuevo

Los drivers viven en `crates/core/src/drivers/` y implementan los rasgos `DroneDriver` y `DriverSession` de `crates/core/src/driver.rs`, con sus `Capabilities` declaradas con honestidad (telemetría, sticks, comandos, vídeo, RTH, gimbal, grabación).

Estado actual, para que sepas de dónde partes:

- **DJI Neo**: el único en el camino real de vuelo. El controlador crea su sesión directamente.
- **ELRS/CRSF**: conectable desde CONEXIÓN, sin verificar con hardware real, sin despegue/aterrizaje por comando, sin vídeo ni RTH.
- **Betaflight (MSP)** y **MAVLink**: existen en `core`, con tests contra simuladores en proceso, pero la interfaz los muestra como “En desarrollo” y no hay ruta para conectarlos. Terminar de integrarlos es una contribución bienvenida.

Para proponer un driver, abre primero un issue con:

1. Qué aparato o protocolo cubre y cómo se conecta (USB serie, UDP, Wi-Fi…).
2. Qué capacidades tendría y cuáles no.
3. Cómo lo vas a probar: simulador, banco o hardware real, y quién lo tiene.
4. Cómo respeta SEGURO, el interbloqueo de neutral y los failsafes del resto de drivers.

Requisitos mínimos para aceptar un driver:

- Que respete SEGURO: en SEGURO, los ejes van al centro y no se arma ni se despega.
- Que implemente `set_dry`, `set_gain` y `set_safety` del rasgo `DriverSession`. Hoy solo la sesión del Neo los sobrescribe en el rasgo (`CrsfSession` tiene un `set_dry` propio fuera del rasgo); en los demás, los valores por defecto del rasgo no hacen nada, y eso no es aceptable para un driver que se conecte a la interfaz.
- Tests contra un simulador o un mock, incluido el caso de módulo mudo o enlace perdido y el de SEGURO.
- Documentar en [docs/DRIVERS.md](docs/DRIVERS.md) qué está verificado y qué no. Las pruebas con hardware real se indican como tales; sin ellas, el driver se publica marcado como "sin verificar".
- La entrada de CONEXIÓN no se activa hasta que haya una prueba en banco descrita en el PR.

## Visión y modelos

Los pesos de modelos no se suben al repositorio (solo se versiona `models/manifest.json`; comprueba con `git status` que no añades ficheros `.onnx`). Las licencias de los pesos son independientes de la de Cometa: indica la licencia de cualquier modelo que propongas y actualiza [THIRD-PARTY.md](THIRD-PARTY.md). Hay más contexto en [docs/vision.md](docs/vision.md) y [docs/MODELO-REGISTRO.md](docs/MODELO-REGISTRO.md).

## Documentación

- El código manda. Si un documento contradice al código, se corrige el documento.
- Si cambias algo visible para el usuario, actualiza la documentación afectada y la sección de la versión en curso de [CHANGELOG.md](CHANGELOG.md) (la primera debe coincidir con la versión de `Cargo.toml`; un test lo comprueba). El CHANGELOG se incrusta en el ejecutable y se muestra en **Ajustes › Sistema › Acerca de**.
- Las capturas van en `docs/img/`.

## Proceso de release

Una release la genera el CI al subir una etiqueta. Solo los mantenedores publican.

1. Sube la versión en `[workspace.package]` de `Cargo.toml` y actualiza las entradas de `cometa` y `cometa-core` en `Cargo.lock`. La versión del workspace y la etiqueta deben coincidir exactamente.
2. Añade en [CHANGELOG.md](CHANGELOG.md) una sección `## [X.Y.Z]` con las novedades. **Es obligatoria**: el job de publicación saca de ahí las notas de la release y falla si la sección falta o no tiene contenido (solo comprueba que el fichero de notas no esté vacío).
3. Ejecuta `scripts/verify.sh` (o, como mínimo, fmt, clippy y tests) y fusiona en `main`.
4. Crea y sube la etiqueta `vX.Y.Z`:

   ```sh
   git tag vX.Y.Z
   git push origin vX.Y.Z
   ```

   La etiqueta debe ser `vX.Y.Z` (el workflow solo dispara con `v*`). Las etiquetas con sufijos (`-rc1`) o cuatro componentes las rechaza el actualizador integrado.

5. El workflow `.github/workflows/release.yml` (en `windows-latest`) comprueba, por este orden: etiqueta igual a la versión de `Cargo.toml`, `cargo fmt --check`, `clippy -D warnings`, `cargo test --workspace --locked`, build de release, y un smoke test con `--version` y `--selftest`. Luego un job aparte publica en GitHub la release "Cometa vX.Y.Z" con `cometa.exe` y `cometa.exe.sha256`.
6. Verifica la release publicada: que el hash coincide y que las notas son las del CHANGELOG.

Qué hay que saber:

- La release trae solo el exe de Windows. Las DLL de FFmpeg, ONNX Runtime y DirectML y los modelos no se publican ni se actualizan: el actualizador integrado (**Ajustes › Sistema › Actualizaciones**) sustituye únicamente `cometa.exe`. Si una versión necesita DLL nuevas, hay que indicarlo en el CHANGELOG.
- El SHA-256 va en la misma release, así que protege la descarga pero no una cuenta comprometida; el exe no está firmado.
- No se reetiqueta una versión ya publicada: si hay un error, se publica la siguiente.
- El actualizador está bloqueado mientras el dron está conectado; no cambies esa regla.

## Licencia

Cometa es GPL-3.0-only. Al contribuir aceptas que tu aportación se distribuya bajo esa licencia. Si tu cambio añade código de terceros o una dependencia, indica su licencia y comprueba que es compatible. Las vulnerabilidades se comunican según [SECURITY.md](SECURITY.md), no en un issue público.
