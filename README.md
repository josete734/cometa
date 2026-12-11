<div align="center">

<h1>Cometa</h1>

**Pilota un Drone desde tu PC — 1080p30 HEVC, sin DJI Fly.**

Rust · egui · Windows / macOS / Linux

[![License: GPL v3](https://img.shields.io/badge/License-GPLv3-blue.svg)](LICENSE)
![Platform](https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-lightgrey)
![Tests](https://img.shields.io/badge/tests-384%20passing-brightgreen)
![Rust](https://img.shields.io/badge/rust-1.85%2B-dea584)

<br>

<img src="docs/evidencia/v3/hud-vuelo-1080p.png" width="880" alt="HUD de vuelo: horizonte artificial, rumbos, failsafes, gimbal y telemetría en vivo"/>

</div>

---

**Cometa** es un controlador y visor en vivo para **dron** escrito en
**Rust**. Empareja por BLE, entra en la Wi-Fi oculta del dron, decodifica el
vídeo HEVC 1080p30 y lo pinta con un HUD de vuelo sobre egui — todo en un solo
ejecutable de ~17 MB, sin DJI Fly, sin Android, sin Python.

- **BLE QuickConnect** con el dron (GATT 0xFFF0) → extrae SSID/PSK → entra en
  el AP oculto → sesión DUML/SWUDP → **vídeo y control en directo**. En
  Windows el BLE corre sobre [WinRT propio](crates/core/src/winrt_ble.rs)
  (btleplug negocia MTU 20 y trocea los frames del pairing; aquí la MTU real
  del GattSession, un write por frame).
- **Multi-dron**: DJI Neo (verificado en campo) y ELRS/CRSF. Los drivers
  Betaflight/MSP y MAVLink (ArduPilot/PX4) están en el núcleo, pero aún no se
  pueden conectar desde CONEXIÓN.
- **VISIÓN**: detección en vivo con uno o varios ONNX propios (DirectML en Windows, CPU si
  no), cajas sobre el vídeo con hold antiparpadeo, avistamientos con foto, GPS
  y JSON, galería y vibración del mando.
- **Análisis forestal** offline: `cometa forest analizar` genera CSV, GeoJSON,
  mapas de vigor y HTML por árbol (NDVI/ExG, world files).
- Failsafes de vuelo: enlace caído >8 s (auto-descenso cancelable con gas),
  batería baja (auto-land), geocerca configurable con aterrizaje al 120 %,
  **pérdida de mando con alarma + rumble**, interbloqueo de neutral,
  ATERRIZAR YA, y **gate de despegue por GPS** (12 sats estables, configurable).

| | |
|---|---|
| ![HUD y failsafes](docs/evidencia/v3/fauna-legion.png) | ![FAUNA en vivo](docs/evidencia/v3/hud-fauna.png) |
| Legion Go en campo — HUD + failsafes | FAUNA: detección con cajas sobre el vídeo |

---

## Por qué en Rust (qué mejora sobre el original en Python)

| | Cometa Python (1.7.2) | Cometa Rust |
|---|---|---|
| Distribución | PyInstaller 43 MB | un `.exe` de ~17 MB |
| Lazo de vuelo | 1 proceso, GIL | hilo de sesión a 3 ms, sin GIL |
| UI | Tkinter + PIL (~40 ms/frame) | egui sobre GPU (60 fps, textura de vídeo) |
| Vídeo | PyAV en hilo | FFmpeg en hilo propio + swscale; **D3D11VA por GPU en Windows** con fallback a software |
| Protocolo | dicts dinámicos | DUML tipado con CRC en cada parse |
| Extras | — | HID Legion, `--usb`, FAUNA en runtime, forest, informes, perfiles |

Los vectores de protocolo (HANDSHAKE, INIT de 8 tramas, MAC de WLM) están
**portados byte a byte** de sesiones en vivo del Neo 1 y cubiertos por tests
de regresión con capturas reales.

## Funciones destacadas

- **Perfiles de vuelo**: presets *primer-vuelo / fauna / bosque* y guarda
  como perfil custom (hasta 8) — gain, expo, deadzone, geocerca, FAUNA.
- **Banco de failsafes**: `cometa --firefight` ejecuta 5 casos simulados
  (enlace, batería, mando, vídeo, geocerca) contra el motor real — 31 checks
  PASS/FAIL sin dron.
- **Informe de vuelo**: al detener la sesión escribe un `.md` con duración,
  batería, alt/dist/vel máximas, avistamientos, incidents de enlace y stats de
  vídeo.
- **REC**: grabación continua del stream con indicador parpadeante +
  cronómetro en el HUD, tecla `R` y cierre/remux limpio del MP4.
- **Datos en unidad extraíble**: todo lo generado (REC, CSV, fotos FAUNA,
  pcap, informes) va a la primera unidad removible conectada
  (`D:\cometa\` en Windows, `/Volumes/<u>/cometa` en macOS) con fallback local
  automático.
- **Decodificación por GPU**: D3D11VA en Windows con fallback transparente a
  software (`--sw-decode` para A/B; el heartbeat muestra `hw=d3d11va|sw`).
- **Vídeo externo**: un VRX por capturadora HDMI-USB, con HUD y detección
  encima (con retardo: segunda pantalla, no para pilotar).
- **Actualizaciones**: AJUSTES › Actualizaciones instala la última release de
  GitHub (SHA-256 verificado) y reinicia; bloqueado con el dron enlazado.
- **Vuelo con teclado**: F1–F7 saltan a las pestañas; `R` REC, `K` keyframe,
  `H` HUD, `M` menú — sin tocar el ratón.
- **HID de la Legion Go**: compara XInput con el HID de fabricante (0xFFA0) y
  avisa «MANDO MUDO» si Steam/Legion Space retienen el mando.

## Arquitectura

```
crates/
├── core/     protocolo + motor de sesión (sin UI): duml, swudp, flight,
│             video, decode (sw/d3d11va), session (+failsafes, GPS gate,
│             informes), ble (WinRT propio en Windows / btleplug), wifi,
│             gamepad, sticks, detect, encounters, sightings, legion_hid,
│             cred (+flights_dir extraíble), cred_usb, settings (perfiles),
│             sensor_link, forest, telemetry, media, replay, demo, link_health,
│             drivers/ (neo, crsf, betaflight, mavlink, capture), update
└── cometa/   binario `cometa`: UI egui (HUD, raíles, 7 pestañas F1-F7,
│             replay, demo, perfiles)
```

La UI solo lee el `Snapshot` publicado por el hilo de sesión y empuja acciones;
nunca toca el socket ni compite con el decode por el lock. Cada bloque de datos
se migró de forma tipo-segura del original en Python: la misma lógica de
failsafes y de máquina de estados, portada módulo a módulo.

## Instalar

### Windows (Legion Go / PC)

**Deps**: `cargo`, las libs de FFmpeg dev (gyan/BtbN build **full-shared**) y
`libclang` para bindgen. Las DLL de FFmpeg/ONNX runtime van **junto al exe**
(avcodec-63.dll, … + onnxruntime.dll + DirectML.dll +
`models/poc-m640-fp16.onnx`).

```powershell
# portable junto al exe, sin admin
cometa.exe --selftest      # debe decir rgb 1080p->… ms y WLAN ok
cometa.exe                 # abre la app a pantalla completa
cometa.exe --demo          # sin dron, HUD simulado
cometa.exe --firefight     # banco de failsafes, 5 casos PASS/FAIL
```

**Actualizar**: desde la app, AJUSTES › Actualizaciones › ACTUALIZAR (solo el
`.exe`; las DLL y el modelo se quedan). Cada release la compila GitHub Actions al
subir un tag `vX.Y.Z` y publica `cometa.exe` + `cometa.exe.sha256`.

Sin firma de código: SmartScreen mostrará «Windows protegió tu PC — Más info →
Ejecutar igualmente». Verifica el SHA-256 del `.exe` contra el sidecar `.sha256`
de la release.

### macOS / Linux

```bash
brew install ffmpeg pkg-config     # macOS
cargo build --release
./target/release/cometa --demo
```

## Tests

```bash
./scripts/verify.sh       # fmt + clippy -D warnings (con/sin ffmpeg) + tests + release + selftest
cargo test --workspace    # 384 tests: protocolo, sesión, failsafes, decode HEVC, UI, forest
```

## El modelo (VISIÓN)

El ONNX canónico **no va en el repo** (peso y licencia AGPL del YOLO de base):
va a `models/poc-m640-fp16.onnx` junto al exe (o `COMETA_MODEL`). Métricas,
SHA-256 y procedencia en [`docs/MODELO-REGISTRO.md`](docs/MODELO-REGISTRO.md).
Pipeline: letterbox 640 → ONNX [1,300,6] → post + filtro de clase →
confirmación 3 de 5 → fusión por haversine (15 m/90 s) → foto + GPS + JSON.

## Detalles de protocolo

Documentos de diseño y de protocolo verificados en sesiones en vivo:

- [`docs/MODELO-REGISTRO.md`](docs/MODELO-REGISTRO.md) — el modelo
- [`docs/plans/2026-12-07-port-cometa-rust.md`](docs/plans/2026-12-07-port-cometa-rust.md) — guía técnica del port
- [`docs/TESTING-ARCHIVO.md`](docs/TESTING-ARCHIVO.md) — cómo se desmontó el
  testing y cómo remontarlo (runner self-hosted, flakys E2E aprendidas)

Si estás construyendo algo contra el DJI protocolo DUML/SWUDP y quieres comparar:
[`docs/protocolos/protocolos-dji-neo.md`](docs/protocolos/protocolos-dji-neo.md)
describe los bytes y el flujo de tramas tal como se confirmaron en sesiones
live con el Neo.

## Estado del vuelo

El software ha volado en banca (BLE → Wi-Fi → UDP → WLM → vídeo en vivo con el
dron en el suelo, 35 sesiones registradas). **Aún no hay vuelo libre
validado** — trata cada despegue con el checklist del
[`CHECKLIST-PRIMER-VUELO`](https://github.com/josete734/cometa) y campo
abierto. Es software de vuelo: úsalo bajo tu propio criterio.

## Licencia

GPL-3.0-only (deriva de Cometa/ally-neo, GPL-3.0). Fuentes Geist (OFL) en
`crates/cometa/assets/fonts/`. FFmpeg enlazado dinámicamente (LGPL/GPL según la
build).

## Compatibilidad de datos

La carpeta de datos sigue siendo `cometa-rs` (`%LOCALAPPDATA%\cometa-rs` /
`~/.cometa-rs`) como alias de compatibilidad: no se renombra para no perder
los datos de campo ya guardados (credenciales Wi-Fi del dron, log, informes
y avistamientos).
