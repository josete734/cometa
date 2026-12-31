# Cometa on Mac · Apple Silicon

[Español](#instalación-en-mac) · [Windows](en/install.md) · [Manual](https://josete734.github.io/cometa/manual/#install) · [Release notes](../CHANGELOG.md)

## Install the Mac app

Cometa requires **Apple Silicon and macOS 14 or later** (see **Apple menu › About This Mac**). It does not run on Intel Macs. The app is signed with Developer ID, notarized by Apple and includes FFmpeg and ONNX Runtime. You don’t need Rust, Homebrew or Xcode.

1. Download [Cometa-macOS-arm64.zip](https://github.com/josete734/cometa/releases/download/v2.3.2/Cometa-macOS-arm64.zip) and double-click it if it hasn’t expanded.
2. Drag `Cometa.app` to **Applications**, or to `~/Applications` for your account only.
3. Open it from there. To try it without a drone, pick **Simulator** in **Connection** and press **Fly**. **F9** leaves the simulator. You may need to hold **fn** for the F keys.

**Optional download check.** Save the [SHA-256 file](https://github.com/josete734/cometa/releases/download/v2.3.2/Cometa-macOS-arm64.zip.sha256) next to the ZIP and run `shasum -a 256 -c Cometa-macOS-arm64.zip.sha256` there. Keep Gatekeeper enabled.

**Updating.** Updates on Mac are manual. Disconnect, quit Cometa, download the new ZIP from [Releases](https://github.com/josete734/cometa/releases) and replace `Cometa.app` in the same folder. Settings and models stay in `~/.cometa-rs`. The version is shown in **Settings › System**.

## Install from source

You need a native arm64 Terminal, Xcode Command Line Tools, [Homebrew](https://brew.sh/), stable Rust, Python 3.9 or later and FFmpeg 9.1. The installer needs internet and produces an app signed for this Mac only. The interface is already built in the repository, so you don’t need Node.

1. Run `xcode-select --install` if needed and finish Apple’s installer.
2. Install what is missing. If you manage Rust with rustup, leave `rust` out.

   ```sh
   brew install rust ffmpeg pkg-config python
   ```

3. In a folder where you can create a checkout, paste the commands together. If one fails, the rest stop.

   ```sh
   git clone --depth 1 --branch v2.3.2 https://github.com/josete734/cometa.git cometa-2.3.2 &&
   cd cometa-2.3.2 &&
   bash scripts/install-macos.sh &&
   open "$HOME/Applications/Cometa.app"
   ```

   With the [source ZIP](https://github.com/josete734/cometa/archive/refs/tags/v2.3.2.zip), extract it, open Terminal in that folder and run the last two commands.

**Finder shortcut.** After steps 1 and 2, open **Install Cometa.command** in the extracted source folder. It checks the tools, builds and shows the app in Finder. If macOS blocks it, use the commands above.

The installer builds with locked dependencies, bundles your FFmpeg libraries, checks the SHA-256 of ONNX Runtime and tests the new app before replacing an earlier one. The previous app is kept in a `Cometa-backup.*` folder in `~/Applications`.

## Update or roll back

These steps are for builds from source. Quit Cometa and use a fresh checkout of the version you want: each tag has its own script. The script reinstalls or upgrades. To go back to an earlier version, run `bash scripts/install-macos.sh --allow-downgrade` from that checkout; old tags may not have this protection, which you can check with `grep -F -- --allow-downgrade scripts/install-macos.sh`. Unknown versions, other apps and linked bundles are always rejected.

To keep the current app, install a second copy with `COMETA_INSTALL_DIR="$HOME/Applications/Cometa-test" bash scripts/install-macos.sh`. Both use the same data. A backup folder restores only the app, so back up your data separately.

## Check the connection on the ground

- Leave the simulator before connecting. Allow Bluetooth, local network or camera when macOS asks.
- If the Neo needs confirmation, follow the prompt and wait. Bluetooth, button confirmation, Wi-Fi, telemetry and video are separate steps.
- **Wi-Fi:** allow **Location** for Cometa (System Settings › Privacy & Security › Location Services). macOS needs it to see the drone’s network name and join it. A linked DJI RC-N3 hides the Neo: unlink it and restart the drone. If joining fails, turn off a VPN or a Wi-Fi auto-join conflict.
- A Neo retest on a Mac is still pending. To report a problem, use **Settings › Log** and give the last step and the exact message, without personal data.

## Instalación en Mac

Cometa requiere **Apple Silicon y macOS 14 o posterior** (míralo en **Menú Apple › Acerca de este Mac**). No funciona en Mac con Intel. La aplicación está firmada con Developer ID, notarizada por Apple e incluye FFmpeg y ONNX Runtime. No necesitas Rust, Homebrew ni Xcode.

1. Descarga [Cometa-macOS-arm64.zip](https://github.com/josete734/cometa/releases/download/v2.3.2/Cometa-macOS-arm64.zip) y haz doble clic si no se descomprime solo.
2. Arrastra `Cometa.app` a **Aplicaciones**, o a `~/Applications` para instalarla solo en tu usuario.
3. Ábrela desde allí. Para probarla sin dron, elige **Simulador** en **Conexión** y pulsa **Volar**. **F9** sale del simulador. Puede que las teclas F pidan mantener **fn**.

**Comprobación opcional.** Guarda el [archivo SHA-256](https://github.com/josete734/cometa/releases/download/v2.3.2/Cometa-macOS-arm64.zip.sha256) junto al ZIP y ejecuta allí `shasum -a 256 -c Cometa-macOS-arm64.zip.sha256`. Mantén Gatekeeper activado.

**Actualizar.** En Mac es manual. Desconecta, cierra Cometa, descarga el ZIP nuevo de [GitHub](https://github.com/josete734/cometa/releases) y sustituye `Cometa.app` en la misma carpeta. Los ajustes y modelos se quedan en `~/.cometa-rs`. La versión se ve en **Ajustes › Sistema**.

### Compilar desde el código fuente

Necesitas un Terminal arm64 nativo, las herramientas de línea de órdenes de Xcode, [Homebrew](https://brew.sh/), Rust estable, Python 3.9 o posterior y FFmpeg 9.1. El instalador necesita Internet y genera una aplicación firmada solo para este Mac. La interfaz ya va compilada en el repositorio: no necesitas Node.

Sigue los tres pasos de [Install from source](#install-from-source): las órdenes son las mismas. Con el [código fuente en ZIP](https://github.com/josete734/cometa/archive/refs/tags/v2.3.2.zip), descomprímelo, abre Terminal en esa carpeta y ejecuta las dos últimas. También puedes abrir **Install Cometa.command** desde Finder; si macOS lo bloquea, usa las órdenes.

El instalador compila con las dependencias fijadas, incluye tus bibliotecas de FFmpeg, comprueba el SHA-256 de ONNX Runtime y prueba la aplicación nueva antes de sustituir la anterior, que guarda en una carpeta `Cometa-backup.*` de `~/Applications`.

### Actualizar o volver a una versión anterior

Para las compilaciones propias. Cierra Cometa y usa una copia nueva del código de la versión que quieras: cada etiqueta trae su instalador. El instalador reinstala o actualiza. Para volver a una anterior, ejecuta `bash scripts/install-macos.sh --allow-downgrade` desde esa copia; las etiquetas antiguas pueden no tener esta protección, y lo compruebas con `grep -F -- --allow-downgrade scripts/install-macos.sh`. Siempre rechaza versiones desconocidas, otras aplicaciones y paquetes enlazados.

Para conservar la actual, instala una segunda copia con `COMETA_INSTALL_DIR="$HOME/Applications/Cometa-test" bash scripts/install-macos.sh`. Las dos usan los mismos datos. La carpeta de respaldo solo recupera la aplicación: guarda tus datos por separado.

### Comprobar la conexión en tierra

- Sal del simulador antes de conectar. Permite Bluetooth, red local o cámara cuando macOS lo pida.
- Si el Neo pide confirmación, sigue el aviso y espera. Bluetooth, botón, Wi-Fi, telemetría y vídeo son pasos distintos.
- **Wi-Fi:** concede **Ubicación** a Cometa (Ajustes del Sistema › Privacidad y seguridad › Localización). macOS lo necesita para ver el nombre de la red del dron y unirse. Un RC-N3 enlazado oculta el Neo: desenlázalo y reinicia el dron. Si no se une, desactiva una VPN o un conflicto de autoconexión Wi-Fi.
- Falta repetir la prueba con un Neo en Mac. Si algo falla, usa **Ajustes › Registro** e indica el último paso y el mensaje exacto, sin datos personales.
