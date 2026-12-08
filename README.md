<div align="center">

<img src="docs/evidencia/v3/hud-fauna.png" width="720" alt="Cometa RS — HUD de vuelo con detección FAUNA y cajas sobre el vídeo"/>

# Cometa RS

**Pilota un DJI Neo desde tu PC — 1080p30 HEVC **sin DJI Fly**.**

Rust · egui · Windows / macOS / Linux
[![License: GPL v3](https://img.shields.io/badge/License-GPLv3-blue.svg)](LICENSE)
![Platform](https://img.shields.io/badge/platform-Windows%20|%20macOS%20|%20Linux-lightgrey)
![Tests](https://img.shields.io/badge/tests-245%20passing-brightgreen)
![Rust](https://img.shields.io/badge/rust-1.85%2B-dea584)

</div>

---

**Cometa RS** es un controlador y visor en vivo para el **DJI Neo 1** escrito en
**Rust**. Empareja por BLE, entra en la Wi-Fi oculta del dron, decodifica el
vídeo HEVC 1080p30 y lo pinta con un HUD de vuelo sobre egui — todo en un solo
ejecutable de ~10 MB, sin DJI Fly, sin Android, sin Python.

- **BLE QuickConnect** con el dron (GATT 0xFFF0) → extrae SSID/PSK → entra en
  el AP oculto → sesión DUML/SWUDP con el dron → **vídeo y control en directo**.
- **FAUNA**: detección de fauna en vivo con un ONNX propio (DirectML en Windows,
  CPU si no), cajas sobre el vídeo, avistamientos con foto + GPS y galería.
- **Análisis forestal** offline: `cometa forest analizar` genera CSV, GeoJSON,
  mapas de vigor y HTML por árbol (NDVI/ExG, world files).
- Failsafes de vuelo: enlace caído >8 s, batería, geocerca configurable,
  **pérdida de mando con alarma**, interbloqueo de neutral, ATERRIZAR YA.

![Demo en Legion Go](docs/evidencia/v3/fauna-legion.png)

---

## Por qué en Rust (qué mejora sobre el original en Python)

| | Cometa (Python 1.7.2) | Cometa RS |
|---|---|---|
| Distribución | PyInstaller 43 MB | un `.exe` de ~10 MB |
| Lazo de vuelo | 1 proceso, GIL | hilo de sesión a 3 ms, sin GIL |
| UI | Tkinter + PIL (~40 ms/frame) | egui sobre GPU (60 fps, textura de vídeo) |
| Vídeo | PyAV en hilo | FFmpeg en hilo propio + swscale, textura GPU |
| Protocolo | dicts dinámicos | DUML tipado con CRC en cada parse |
| Extras | — | HID de la Legion, `--usb`, FAUNA en runtime, forest |

Los vectores de protocolo (HANDSHAKE, INIT de 8 tramas, MAC de WLM) están
**portados byte a byte** de sesiones en vivo del Neo 1 y cubiertos por tests
de regresión con capturas reales.

## Arquitectura

```
crates/
├── core/     protocolo + motor de sesión (sin UI): duml, swudp, flight,
│             video, decode, session, ble, wifi, gamepad, sticks, detect,
│             encounters, sightings, legion_hid, cred, cred_usb, settings,
│             sensor_link, forest, telemetry, media, replay, demo, link_health
└── cometa/   binario `cometa`: UI egui (HUD, raíles, 6 menús, replay, demo)
```

La UI solo lee el `Snapshot` publicado por el hilo de sesión y empuja acciones;
nunca toca el socket ni compite con el decode por el lock. Cada bloque de datos
migramos de forma tipo-segura del original en Python: la misma lógica de
failsafes y de machine-de-estado, portada módulo a módulo.

## Instalar

### Windows (Legion Go / PC)

**Deps**: `cargo`, las libs de FFmpeg dev (gyan/BtbN full-shared) y `libclang`
para bindgen. linked FFmpeg/ONNX runtime van **junto al exe** (avcodec-63.dll,
… y onnxruntime.dll + DirectML.dll + `models/poc-m640-fp16.onnx`).

```powershell
# junto al exe バイナリ portable, sin admin
cometa.exe --selftest      # debe decir rgb 1080p->… ms y WLAN ok
cometa.exe                 # abre la app a pantalla completa
cometa.exe --demo          # sin dron, HUD simulado
```

Sin firma de código: SmartScreen mostrará «Windows protegió tu PC — Más info →
Ejecutar igualmente». Comprueba el SHA-256 del `.exe` contra el publicado en la
release (sidecar `.sha256`).

### macOS / Linux

```bash
brew install ffmpeg pkg-config     # macOS
cargo build --release
./target/release/cometa --demo
```

## Tests

```bash
./scripts/verify.sh       # fmt + clippy -D warnings (con/sin ffmpeg) + tests + release + selftest
cargo test --workspace    # 245 tests: protocolo, sesión, decode HEVC, UI, forest
```

## El modelo (FAUNA)

El ONNX canónico **no va en el repo** (peso y licencia AGPL del YOLO de base):
va a `models/poc-m640-fp16.onnx` junto al exe (o `COMETA_MODEL`). Métricas,
SHA-256 y procedencia en [`docs/MODELO-REGISTRO.md`](docs/MODELO-REGISTRO.md).
Pipeline: letterbox 640 → ONNX [1,300,6] → post+filter class → confirmación 3
de 5 → fusión por haversine (15 m/90 s) → foto + GPS + JSON.

## Detalles de protocolo

Documentos de diseño y de protocolo verificados en sesiones en vivo:

- [`docs/MODELO-REGISTRO.md`](docs/MODELO-REGISTRO.md) — el modelo
- [`docs/plans/2026-12-07-port-cometa-rust.md`](docs/plans/2026-12-07-port-cometa-rust.md) — guía técnica del port
- [`docs/TESTING-ARCHIVO.md`](docs/TESTING-ARCHIVO.md) — cómo se desmontó el
  testing y cómo remontarlo (runner self-hosted, flakys E2E aprendidas)

Si estás construyendo algo contra el DJI Protocol DUML/SWUDP y quieres comparar:
[`../protocolos-dji-neo.md`](docs/protocolos/protocolos-dji-neo.md) describe los
bytes y el flujo de tramas tal como se confirmaron en sesiones live con el Neo.

## Licencia

GPL-3.0-only (deriva de Cometa/ally-neo, GPL-3.0). Fuentes Geist (OFL) en
`crates/cometa/assets/fonts/`. FFmpeg enlazado dinámicamente (LGPL/GPL según la
build). Es software de vuelo — **úsalo bajo tu propio criterio y en campo
abierto**: sin validación de vuelo real aún.
