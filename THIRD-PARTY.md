# Licencias de terceros

Cometa se distribuye bajo **GPL-3.0-only** (ver `LICENSE`). Usa este software de terceros:

## Incluido en el ejecutable

- **Geist y Geist Mono** (fuentes de la interfaz). SIL Open Font License 1.1.
  © The Geist Project Authors, https://github.com/vercel/geist-font. El texto
  completo está en `crates/cometa/assets/fonts/OFL.txt` y se ve en AJUSTES ›
  Acerca de.
- **Crates de Rust** (egui/eframe, tokio, reqwest, rustls, serde, sha2, ort,
  btleplug, windows y el resto de `Cargo.lock`). Casi todos son MIT o
  Apache-2.0. Para listarlos con su licencia: `cargo tree` o `cargo about`.

## Al lado del ejecutable (no van dentro del exe)

- **FFmpeg 9.1**, build «win64-gpl-shared» de BtbN
  (https://github.com/BtbN/FFmpeg-Builds). Es una build **GPL**; su código
  fuente está en https://github.com/FFmpeg/FFmpeg y la build exacta que usa la
  CI está fijada en `.github/workflows/release.yml`.
- **ONNX Runtime** (`onnxruntime.dll`). MIT, © Microsoft Corporation.
- **DirectML** (`DirectML.dll`). Se redistribuye bajo la licencia de Microsoft
  que acompaña al paquete NuGet `Microsoft.AI.DirectML`.

## Modelos de detección (VISIÓN)

Cada modelo declara su licencia en `models/manifest.json` y se muestra en
VISIÓN. Los pesos YOLO de Ultralytics son AGPL-3.0; MegaDetector, MIT;
RF-DETR, Apache-2.0. Los modelos no van en el exe ni en las releases de Cometa.
