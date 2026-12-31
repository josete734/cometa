# Contributing to Cometa

[En castellano](#en-castellano)

`crates/core` holds the drivers, flight engine, video and detection. `crates/cometa` is the app: window, state and every decision. `ui` is the page that window shows (Preact, TypeScript, Tailwind). See [architecture](docs/arquitectura.md) and [the interface](docs/interfaz.md) (in Spanish). The release process is described [in Spanish below](#proceso-de-release).

## Set up and check a change

Rust is pinned in `rust-toolchain.toml`; [rustup](https://rustup.rs) installs it with rustfmt and Clippy. You also need the FFmpeg 9.1 development libraries and libclang.

- **Windows** (the release platform): the `win64-gpl-shared` FFmpeg build pinned in the [build workflow](.github/workflows/build-artifact.yml) and LLVM. Set `FFMPEG_DIR` and `LIBCLANG_PATH`, add FFmpeg’s `bin` to `PATH` and keep its DLLs next to the executable.
- **macOS**: `brew install ffmpeg pkg-config`.
- **Linux**: untested; install your distribution’s FFmpeg, pkg-config, libclang and WebKitGTK development packages. There is no automatic drone Wi-Fi (`--no-wifi`).

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
python3 -X utf8 -B scripts/verify_flight_review.py
cargo run -p cometa --release -- --demo
```

The built page is committed, so you only need Node 24 and pnpm to change `ui/`. Commit `crates/cometa/assets/ui` with your change:

```sh
cd ui
pnpm install --frozen-lockfile
pnpm check && pnpm test && pnpm build
pnpm screens      # every screen in seven languages; needs Chrome
node scripts/rehearsal.mjs  # offline map controls, interruptions and command isolation
node scripts/bench-test.mjs # USB bench fixtures and permitted UI commands, no serial connection
node scripts/lab-test.mjs   # Incident lab, map practice and local Blackbox comparison
```

On a Mac, `scripts/verify.sh` runs everything above plus the FFmpeg-free core, a release build, the self-test and the demo window. The [flight review check](docs/flight-review.md) needs FFprobe and FFmpeg with libx264 and libx265; on Windows use `py -3`.

For an optional live map check, set `COMETA_FLYBY_TEST` to an empty temporary directory named `flyby-test` and `COMETA_LANDMARK` to a JSON array with the latitude and longitude of a public landmark in Spain. The providers receive the selected area. Add `COMETA_FLYBY_LIDAR=1` to include the IGN surface models. From the repository root, run `cargo test --locked -p cometa real_flyby_extract -- --ignored`. Keep the coordinates, logs and resulting maps out of Git.

## Pull requests

- Keep changes small and focused. Code, comments and commits in English, as `type(scope): description`.
- User-facing text is plain Spanish inside `t('…')`, with the other six languages in `crates/cometa/assets/i18n/ui.tsv`.
- Discuss new dependencies first, and add their licence to [THIRD-PARTY.md](THIRD-PARTY.md). Don’t commit model weights.
- No personal data: user paths, network names, keys, real coordinates, or captures showing them.
- Update the documentation and [CHANGELOG.md](CHANGELOG.md) for anything users see. The code wins over the documents.
- Say what you tested (simulator, bench, drone on the ground) and what you could not. Report security problems [privately](SECURITY.md).

## Safety-critical code

Drivers, takeoff gates, the gamepad interlocks, the updater and anything that decides what is sent to the drone.

- Don’t weaken a failsafe or add a way around a gate (Safe mode, neutral sticks, GPS, battery, link). When in doubt, refuse to act.
- Cometa always starts in Safe mode and never remembers it. Flying without GPS is confirmed every time.
- Every change in flight logic comes with tests; for a Neo failsafe, update `neo_firefight.rs` and check `cometa --firefight`.
- Never say something was tested in flight if it was not, and never promise a guaranteed landing.
- Don’t block the session loop on disk, network or the interface. Optional parts degrade, they don’t take the flight down.
- Vision and the assistant inform; they never fly.

A new driver implements `DroneDriver` and `DriverSession` (`crates/core/src/driver.rs`), including `set_dry`, `set_gain` and `set_safety`, declares its capabilities honestly and is tested against a simulator or mock, lost link and Safe mode included. Open an issue first with the hardware, the link and who can test it.

Versioning follows SemVer. Keep work under `Unreleased`, and never move or reuse a published tag. Contributions are under GPL-3.0-only.

## En castellano

`crates/core` tiene los drivers, el motor de vuelo, el vídeo y la detección. `crates/cometa` es la aplicación: ventana, estado y todas las decisiones. `ui` es la página que enseña esa ventana (Preact, TypeScript, Tailwind). Mira la [arquitectura](docs/arquitectura.md) y [la interfaz](docs/interfaz.md).

## Preparar el entorno

La versión de Rust está en `rust-toolchain.toml`; [rustup](https://rustup.rs) la instala con rustfmt y Clippy. Necesitas además las bibliotecas de desarrollo de FFmpeg 9.1 y libclang.

- **Windows** (la plataforma de las releases): la compilación `win64-gpl-shared` de FFmpeg fijada en el [flujo de compilación](.github/workflows/build-artifact.yml) y LLVM. Define `FFMPEG_DIR` y `LIBCLANG_PATH`, añade el `bin` de FFmpeg al `PATH` y deja sus DLL junto al ejecutable.
- **macOS**: `brew install ffmpeg pkg-config`.
- **Linux**: sin probar; instala FFmpeg, pkg-config, libclang y los paquetes de desarrollo de WebKitGTK de tu distribución. No hay Wi-Fi automática del dron (`--no-wifi`).

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
python3 -X utf8 -B scripts/verify_flight_review.py
cargo run -p cometa --release -- --demo
```

La página compilada va en el repositorio: solo necesitas Node 24 y pnpm si cambias `ui/`. Incluye `crates/cometa/assets/ui` en el mismo cambio:

```sh
cd ui
pnpm install --frozen-lockfile
pnpm check && pnpm test && pnpm build
pnpm screens      # todas las pantallas en siete idiomas; necesita Chrome
node scripts/rehearsal.mjs  # controles del mapa local, interrupciones y aislamiento de órdenes
node scripts/bench-test.mjs # banco USB simulado y órdenes permitidas, sin conexión serie
node scripts/lab-test.mjs   # incidentes, ensayo en el mapa y comparación local con Blackbox
```

En Mac, `scripts/verify.sh` hace todo lo anterior y además prueba el núcleo sin FFmpeg, compila en release, pasa el autodiagnóstico y abre la demo. La [prueba de revisión de vuelos](docs/flight-review.md) necesita FFprobe y FFmpeg con libx264 y libx265; en Windows usa `py -3`.

Para comprobar la descarga con los servicios reales, indica en `COMETA_FLYBY_TEST` una carpeta temporal vacía llamada `flyby-test` y en `COMETA_LANDMARK` un array JSON con la latitud y la longitud de un monumento público de España. Los proveedores reciben la zona elegida. Añade `COMETA_FLYBY_LIDAR=1` para incluir los modelos de superficie del IGN. Desde la raíz del repositorio ejecuta `cargo test --locked -p cometa real_flyby_extract -- --ignored`. Las coordenadas, los registros y los mapas resultantes quedan fuera de Git.

## Enviar cambios

- Cambios pequeños y de una sola cosa. Código, comentarios y commits en inglés, con la forma `tipo(ámbito): descripción`.
- El texto que ve el usuario, en español llano dentro de `t('…')`, con los otros seis idiomas en `crates/cometa/assets/i18n/ui.tsv`.
- Las dependencias nuevas se hablan antes y su licencia va a [THIRD-PARTY.md](THIRD-PARTY.md). No subas pesos de modelos.
- Nada de datos personales: rutas de usuario, nombres de red, claves, coordenadas reales ni capturas con ellos.
- Actualiza la documentación y el [CHANGELOG.md](CHANGELOG.md) si se ve. Si un documento y el código no coinciden, manda el código.
- Di qué has probado (simulador, banco, dron en tierra) y qué no. Los problemas de seguridad, [en privado](SECURITY.md#en-castellano).

## Código crítico de seguridad

Los drivers, las puertas de despegue, los bloqueos del mando, el actualizador y todo lo que decide qué se envía al dron.

- No debilites un failsafe ni añadas atajos a una puerta (Seguro, palancas en neutro, GPS, batería, enlace). En la duda, no actuar.
- Cometa arranca siempre en **Seguro** y no lo recuerda. Volar sin GPS se confirma cada vez.
- Todo cambio en la lógica de vuelo lleva pruebas; si toca un failsafe del Neo, actualiza `neo_firefight.rs` y comprueba `cometa --firefight`.
- No digas que algo está probado en vuelo si no lo está, ni prometas un aterrizaje.
- El bucle de sesión no se bloquea por disco, red ni interfaz. Lo opcional se degrada, no tumba el vuelo.
- Visión y el asistente informan; nunca vuelan.

Un driver nuevo implementa `DroneDriver` y `DriverSession` (`crates/core/src/driver.rs`), con `set_dry`, `set_gain` y `set_safety`, declara sus capacidades con honestidad y se prueba contra un simulador o un doble, incluidos el enlace perdido y Seguro. Abre antes una incidencia con el equipo, el enlace y quién puede probarlo.

## Numeración de versiones

SemVer. Acumula el trabajo en `Unreleased` y nunca muevas ni reutilices una etiqueta publicada.

## Proceso de release

1. Actualiza la versión del workspace en `Cargo.toml`, las dos entradas de Cometa en `Cargo.lock`, las instrucciones para Mac y la sección `## [X.Y.Z]` de [CHANGELOG.md](CHANGELOG.md). De esa sección salen las notas de GitHub.
2. Prueba la rama `release/X.Y.Z` con `scripts/verify.sh` y la CI de Windows y Mac. Ejecuta `python3 scripts/verify_release.py --check-branch release/X.Y.Z` para comprobar que la versión de la rama coincide con Cargo, las notas y la guía de Mac. El flujo manual `build-artifact` permite ensayar el instalador, el ZIP y el EXE de Windows sin usar la clave. En Mac prueba una instalación limpia y la actualización sobre una copia de la versión anterior.
3. Etiqueta el commit verificado como `vX.Y.Z`. El flujo `release.yml` comprueba la compilación de ambas plataformas, la versión, el contenido del ZIP y el arranque en un perfil limpio. En Windows instala, repara y desinstala Cometa en una máquina temporal. Después, un trabajo separado firma las tres sumas con Ed25519 y verifica las firmas. El último trabajo crea un borrador en GitHub. Las etiquetas de prueba con sufijos no son versiones estables.
4. Descarga los nueve archivos del borrador a una carpeta vacía y ejecuta `python3 scripts/verify_release.py dist` en el checkout de esa etiqueta con OpenSSL 3 o posterior. Ensaya `COMETA_UPDATE_PROBE="$PWD/dist" cargo test --locked -p cometa-core --lib verify_release_and_rehearse_swap -- --ignored`. Prueba el instalador con una cuenta estándar de Windows, el ZIP en una carpeta nueva y el EXE con las bibliotecas de la versión anterior. Comprueba los datos del perfil y la recuperación antes de publicar.
5. Tras validar el borrador, publícalo como última versión, actualiza la rama principal y comprueba la web, la descarga pública y el canal de actualizaciones. Conserva los archivos y etiquetas publicados. Si hay una regresión, restaura la distribución anterior y corrige con una versión superior.

El ZIP y el instalador de Windows contienen FFmpeg y ONNX Runtime para CPU. Los modelos se descargan a petición. El actualizador integrado solo sustituye `cometa.exe` y está bloqueado mientras el dron está conectado. Si las bibliotecas anteriores no sirven, detén la publicación hasta ofrecer una migración compatible.

### Distribución para Mac

Usa un Mac con Apple Silicon, Xcode completo con la cuenta del equipo iniciada, una identidad **Developer ID Application** válida y las herramientas de [compilación local](docs/macos.md#compilar-desde-el-código-fuente). Revisa la etiqueta antes de compilar. Selecciona la huella de 40 caracteres de la identidad en `security find-identity -v -p codesigning` y asígnala a `COMETA_SIGN_IDENTITY` en la sesión local. Mantén las claves privadas en el llavero.

1. Ejecuta `bash scripts/macos/distribute.sh archive vX.Y.Z`. El proceso compila la etiqueta con FFmpeg 9.1 para macOS 14, añade sus fuentes y licencias, firma los componentes y prueba la app en un perfil temporal.
2. Revisa `target/distribution/vX.Y.Z/Cometa.xcarchive`. Ejecuta `bash scripts/macos/distribute.sh submit vX.Y.Z` para enviarlo a notarización mediante Xcode.
3. Ejecuta `bash scripts/macos/distribute.sh package vX.Y.Z`. Si Apple sigue procesando el envío, conserva el archivo y repite solo este paso cuando termine. El script comprueba el justificante de Apple, Gatekeeper y el autodiagnóstico de la copia extraída.
4. Añade únicamente `Cometa-macOS-arm64.zip` y su `.sha256` al borrador, fuera de la carpeta de verificación de Windows. Comprueba la descarga, sustituye los enlaces de Mac en los README, las guías y la web, y actualiza las notas del lanzamiento.

### Paquete de Windows

Para generar `Cometa-Setup-x64.exe` tras preparar el ZIP, ejecuta `python scripts/windows-portable.py --build-installer "RUTA\ISCC.exe"` en Windows. El flujo fija la descarga y el SHA-256 de [Inno Setup 7.1.1 x64](https://github.com/microsoft/winget-pkgs/blob/master/manifests/j/JRSoftware/InnoSetup/7/7.1.1/JRSoftware.InnoSetup.7.installer.yaml). El instalador usa `%LOCALAPPDATA%\Programs\Cometa` y crea el acceso en Inicio para el usuario actual. Reserva `--test-installer` para el ejecutor desechable de Actions, donde se comprueban también el registro y la conservación de archivos de usuario. Las firmas Ed25519 de las sumas son independientes de Authenticode.

### Ensayar una actualización antes de firmarla

En Windows, prepara el ZIP con `python scripts/windows-portable.py`. En el mismo checkout ejecuta `python scripts/windows-portable.py --check-upgrade-from RUTA_AL_ZIP_ESTABLE`. El ensayo comprueba la huella del ZIP oficial antes de extraerlo, inicia la estable, cambia solo el EXE por el de `dist` y restaura la estable en una carpeta temporal. Verifica los tres arranques, las bibliotecas, los ajustes de prueba y la integridad de la carpeta restaurada. El flujo `build-artifact` lo ejecuta antes de subir el paquete.

Al cambiar la estable de referencia, comprueba todos los archivos desde su etiqueta. Son nueve. Actualiza `BASE_VERSION` en `scripts/verify_release.py` y `BASE_SHA256` en `scripts/windows-portable.py` con la versión y el SHA-256 verificado del ZIP. Cambia también la URL de `build-artifact.yml`.

Para comprobar la recuperación con archivos firmados de la estable anterior, deja todos sus archivos en una misma carpeta. Desde la candidata, en una terminal compatible con Bash, ejecuta lo siguiente.

```sh
COMETA_BASELINE_DIR="$PWD/previous" COMETA_BASELINE_VERSION=X.Y.Z \
  cargo test --locked -p cometa-core --lib -- --ignored --exact update::tests::verify_signed_baseline_and_rehearse_rollback
```

La prueba usa una copia temporal del EXE anterior y rechaza una descarga cortada y una firma ajena. Queda por validar el paquete firmado del borrador según el paso 4. Antes de etiquetar, ejecuta `python3 scripts/verify_release.py --check-tag vX.Y.Z`. Este paso comprueba también la rama, la carpeta y los enlaces de código fuente de la guía de Mac.

## Licencia

Cometa es GPL-3.0-only. Al contribuir aceptas que tu aportación se distribuya con esa licencia.
