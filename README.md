# Cometa RS

Clon en **Rust** de [Cometa](../drone/ally-neo/) (ally-neo 1.7.2): controlador y visor
**1080p 30 fps HEVC** para el **DJI Neo 1** desde la **Lenovo Legion Go (Windows 11)**,
**macOS** o **Linux**, sin DJI Fly y sin Android.

El original en Python no se toca: este directorio es un clon independiente.
`port-base/` guarda una copia de solo lectura del Python original (snapshot del
2026-12-07, commit base en `port-base/BASE_COMMIT.txt`) como referencia del port.

## Por qué Rust (qué mejora)

- **Binario nativo único** (~10 MB, sin runtime Python ni PyInstaller/Wine).
- **Sin GIL**: el lazo de vuelo (3 ms), el decode HEVC, la RX de UDP y la UI son
  hilos reales en paralelo; los ACK a 30 Hz nunca compiten con el decode.
- **UI GPU (egui/eframe)**: HUD a 60 fps sobre textura de vídeo, vsync, HiDPI
  nítido; el Tkinter original escalaba con PIL en el hilo de la UI (~40 ms/frame).
- **Vídeo de baja latencia**: decode HEVC (`flags=+low_delay`, `thread_type=slice`,
  `flags2=+showall`) → textura GPU; YUV→RGB + escalado en swscale dentro del hilo
  de decode, nunca en la UI; captura de foto no bloqueante en hilo de fondo.
- **Protocolo tipado**: tramas DUML inválidas no se pueden construir; CRC-8/16
  verificados en cada parse; ventanas de 16 bits seguras ante wrap por tipos.
- **Misma seguridad que el original**, portada byte a byte y con tests:
  modo SEGURO activable con `--dry` o desde el raíl izquierdo (con aviso si se
  empujan los sticks), interbloqueo de neutral 250 ms, failsafe de enlace >8 s,
  aterrizaje por throttle mínimo sostenido (cancelable), batería/geocerca
  configurables, RTH con confirmación, ATERRIZAR YA con retención de 1 s, y
  restauración automática de la Wi-Fi de casa al cerrar.

## Arquitectura

```
crates/
├── core/   cometa-core: protocolo + motor de sesión (sin UI)
│   ├── duml.rs      tramas DUML v1, CRCs, túnel 0x51/0x01, decoder incremental BLE
│   ├── swudp.rs     transporte fiable 192.168.2.1:9003 (ventana, RTX, ACK, pcap)
│   ├── flight.rs    WLM 0x51 (enganche + negociación en frío), mandos, cámaras,
│   │                gimbal y decoders OSD/batería/gimbal/home
│   ├── video.rs     reensamblado HEVC del Neo, filtro SEI, worker de decode + REC
│   ├── decode.rs    decoder HEVC FFmpeg (flags2=+showall) y remux MP4
│   ├── session.rs   motor de sesión: lazo 3 ms, seguridad, diagnóstico, CSV
│   ├── ble.rs       QuickConnect BLE GATT 0xFFF0 (btleplug)
│   ├── wifi.rs      AP oculto: netsh (Windows) / networksetup (macOS), baja latencia
│   ├── gamepad.rs   mando XInput/gilrs (Legion Go, ROG Ally, mandos USB/BT)
│   ├── sticks.rs    mapeo Modo 1/2, zona muerta, expo, inversión, gimbal por gatillos
│   ├── telemetry.rs velocidad/distancia/rumbo, etiquetas ES, CSV 5 Hz
│   ├── cred.rs      carpetas de datos, credenciales Wi-Fi, identidad BLE persistente
│   ├── settings.rs  ajustes persistentes con clamps y migración v1→v2
│   ├── logbuf.rs    ring de log + fichero rotado + crash.log
│   ├── media.rs     QuickTransfer DUML 0x00/0x26/0x27 (desactivado en UI, como el original)
│   ├── replay.rs    parser CSV para las gráficas de vuelo
│   └── demo.rs      sesión simulada para revisar la interfaz sin dron
└── cometa/ binario `cometa`: UI egui (HUD, raíles, menús, registro, replay, demo)
```

Hilos: UI (eframe) · sesión (lazo 3 ms, dueño del Link) · decode HEVC · escritor
REC · sonda RF (5 s) · eventos gilrs · BLE/Wi-Fi (workers de conexión). La UI solo
lee el `Snapshot` publicado y empuja acciones; nunca toca el socket.

## Compilar y ejecutar

Requisitos: Rust ≥ 1.85, FFmpeg ≥ 7 con pkg-config (macOS: `brew install ffmpeg
pkg-config`; Windows: libs de desarrollo de FFmpeg; Linux: `libavcodec-dev` etc.).
Sin FFmpeg se puede compilar con `--no-default-features` (solo vídeo desactivado).

```bash
cargo build --release
cargo run -- --demo            # HUD simulado, sin dron
cargo run -- --selftest        # udp loopback + conversión de vídeo + wlan
cargo run -- --ble             # BLE QuickConnect -> Wi-Fi oculto -> UDP + HEVC
cargo run -- --ssid DJI-NEO-XXXX --psk <pass>
cargo run -- --no-wifi --dry   # ya conectado a mano, modo SEGURO
```

Datos: `%LOCALAPPDATA%\cometa-rs` / `~/.cometa-rs` (log, credenciales, ajustes);
fotos/vídeos/CSV en `Documentos\cometa-rs`. Al primer arranque importa las
credenciales Wi-Fi ya guardadas por el Cometa original (copia, nunca mueve).
`COMETA_HOME` sustituye la carpeta de datos (tests/pruebas aisladas).

## Tests

```bash
cargo test -p cometa-core --no-default-features   # protocolo + sesión (128 + 15 + 11 = 154 tests)
cargo test -p cometa-core                         # + decode HEVC real (133 + 15 + 11 = 159 tests)
cargo test --workspace                            # + UI y controlador (18) = 177 tests
./scripts/verify.sh                               # fmt, clippy -D warnings, tests ambos modos, release, selftest, demo
```

Evidencia del port (2026-12-07, macOS): `scripts/verify.sh` termina en
`VERIFICACIÓN COMPLETA` con **177/177 tests verdes**, **0 avisos de clippy**
(`-D warnings` con y sin `ffmpeg`) y **0 diffs de `rustfmt`**; binario release de
**13 MB** (el instalador PyInstaller original pesa 43 MB); `--selftest` OK (UDP
loopback, swscale 1080p→1030x579 en 5,4 ms / 1,3 ms rápido); `--demo` y vistas de
menú verificadas visualmente en [`docs/evidencia/`](docs/evidencia/) (HUD de vuelo,
tarjeta sin enlace, menú de conexión, ajustes, registro, replay y prueba de mando).

Vectores verificados contra el original: HELLO/type4/type5 exactos, INIT de 8
tramas, hashes WLM públicos, OSD/batería/home, reensamblado con wrap de seq,
puerta de neutral, máquina de aterrizaje, bloqueos de despegue/RTH.

## Portado desde el original (7-dic-2026, segunda tanda)

- **Análisis forestal** (`forest/`, `cometa forest analizar`): copas, NDVI/ExG,
  world files, CSV/GeoJSON/HTML/PNG. Verificado contra el Python original con los
  datos reales de Almoster: 24 copas, vigor 6/12/6, CSV idéntico byte a byte.
- **Pod de sensores** (`sensor_link.rs`): framing TLV del pod, decodificador de
  stream del gateway y almacén con caducidad (5 tests del original).

## Estado verificado (7-dic-2026)

- **Windows/Legion**: cargo check, clippy `-D warnings`, fmt, build release y
  **243 tests** en verde; instalado en `AppData\Local\Programs\cometa-rs` con
  FFmpeg, `onnxruntime.dll` + `DirectML.dll` y el modelo en `models\`.
  Selftest: UDP OK, vídeo 1080p→7,5 ms, WLAN OK, **DET DirectML 50 ms**,
  **HID Legion 0xFFA0 abierta**. Demo FAUNA: 12 inferencias/s, 2 avistamientos
  con GPS guardados (`docs/evidencia/v3/fauna-legion.png`). CI en GitHub verde
  en ambas plataformas.
- **macOS**: 244 tests en verde.

## Fuera de alcance del clon (v0.1)

- Instalador Windows (Inno Setup del original): el clon es un .exe portable;
  el empaquetado se portará después.
- Detección con DeepForest (Python): en Rust la entrada son predicciones JSON.

## Portado desde el original (7-dic-2026)

- **HID de la Legion** (`legion_hid.rs`): aviso de MANDO MUDO comparando XInput con la
  interfaz de fabricante 0xFFA0; mismo umbral, retención y autodiagnóstico.
- **Credenciales por USB-C** (`cred_usb.rs`): DUML bulk con `nusb`, mismo decodificado.
- **YOLO + avistamientos** (`detect.rs`, `encounters.rs`, `sightings.rs`): inferencia a
  12 Hz con `ort` (DirectML en Windows, degradación a CPU), seguidor 3 de 5 con fusión
  por distancia, y fotos/miniaturas/JSON con GPS. Pestaña FAUNA del menú, cajas sobre el
  vídeo y MARCAR manual. El modelo `poc-m640-fp16.onnx` va en `models/` junto al exe
  (o `COMETA_MODEL`); la DLL `onnxruntime.dll` junto al exe (o `ORT_DYLIB_PATH`).
  Evidencia: `docs/evidencia/v3/`.


## Testing (retirado)

La CI y el runner self-hosted se desmontaron el 7-dic-2026: sin validación en
vuelo real, era más coste que valor. Todos los tests siguen en el repo y pasan
a mano (`cargo test --workspace`: 244 en macOS, 243 en Windows). El camino
completo para volver a montarlo, con las trampas aprendidas, está en
[docs/TESTING-ARCHIVO.md](docs/TESTING-ARCHIVO.md).

## Licencia

GPL-3.0-only (derivado de Cometa/ally-neo, GPL-3.0). Fuentes Geist (OFL) en
`crates/cometa/assets/fonts/`. FFmpeg se enlaza dinámicamente (LGPL/GPL según
build del sistema).
## Instalar en Windows (Legion Go)

Requiere Rust (rustup), Visual Studio Build Tools con el SDK de Windows,
FFmpeg 9.1 *shared dev* y LLVM (libclang para bindgen).

```powershell
$env:FFMPEG_DIR = "C:\ruta\ffmpeg-n9.1-latest-win64-gpl-shared-9.1"
$env:LIBCLANG_PATH = "C:\Program Files\LLVM\bin"
$env:LIB = "<MSVC>\lib\x64;<SDK>\Lib\<ver>\um\x64;<SDK>\Lib\<ver>\ucrt\x64"
cargo build --release -p cometa
cargo test  --workspace          # 201 tests en Windows
```

Instalación sin administrador (lo que usa la Legion):

```powershell
$dest = "$env:LOCALAPPDATA\Programs\cometa-rs"
# copia cometa.exe + avcodec/avdevice/avfilter/avformat/avutil/swresample/swscale-*.dll
install-legion.ps1               # crea accesos directos en Escritorio e Inicio
```

Ojo: el binario enlaza FFmpeg **dinámicamente**. Sin las DLL junto al `.exe`
arranca, pero sin vídeo: `--selftest` lo delata con «VÍDEO: vídeo n/a».
Comprueba `cometa.exe --selftest` tras instalar (debe decir
«rgb 1080p->1030x579 … ms»).

El renderer es **glow (OpenGL)**: en la iGPU de la Legion, wgpu fallaba al crear
el staging buffer de índices con la UI completa.

## Cambios de icono no se ven (Windows)

Windows cachea los iconos por ruta. Tras reinstalar con un icono nuevo:
refresca la caché (`SHChangeNotify(0x08000000, 0)` o reinicia el explorer) y
re-aplica `IconLocation = exe,0` en los accesos directos de Escritorio e
Inicio. Los scripts usados están en la historia del repo (`fix-lnks.ps1`,
`startmenu.ps1`: re-aplican y borran el acceso directo viejo del Python).
