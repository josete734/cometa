# Using Cometa

[Documentation](README.md) · [Castellano](../uso.md)

The current app displays Spanish labels. This guide gives the label to look for next to its English description. Use the [demo](first-session.md#try-the-flight-deck) to explore without connecting hardware.

## Flight deck

The center shows the camera feed with a heading tape, artificial horizon and alerts. The bottom strip shows altitude, speed, vertical speed, distance, heading and GPS. The left rail is **Vuelo** (flight), the right rail is **Cámara** (camera). Controls and telemetry depend on the active [driver](../COMPATIBILITY.md).

| Key | Panel or action |
|---|---|
| **M** | Open the menu |
| **F1** | Connection (**Conexión**) |
| **F2** | Local detection (**Visión**) |
| **F3** | Events and errors (**Registro**) |
| **F4** | Recorded telemetry (**Replay**) |
| **F5** | Controller status and input (**Mando**) |
| **F6** | Settings (**Ajustes**) |
| **F7** | Assistant (**Asistente**) |
| **H** | Toggle heading tape and artificial horizon |
| **P** / **R** | Photo / start or stop recording when supported |
| **F11** | Toggle fullscreen |

For connection controls, gamepad mappings and flight commands, see the [detailed controls reference](../uso.md) and [safety guide](first-session.md).

## Record and review

On a driver that supports recording, **REC** saves the HEVC stream and Cometa remuxes it to MP4 when recording stops. **FOTO** saves a still. Sessions with logging enabled write CSV telemetry. **Replay** can open those CSV files and graph altitude, battery and link quality. Open the MP4 in a separate video player.

**Ajustes › Acerca de** shows the flight-data folder. Keep raw logs, diagnostic exports and flight locations private unless you have checked what they contain.

## Local Vision

**Visión** runs experimental ONNX detection on the local machine and shows boxes on the video. Enable it from **F2** after installing ONNX Runtime and the model files. On Windows, put `onnxruntime.dll` next to the executable or set `ORT_DYLIB_PATH`. Put `DirectML.dll` next to the executable for optional GPU acceleration. Place the models and their optional `manifest.json` in the `models/` directory next to the executable. See the [Vision reference](../vision.md) and [model registry](../MODELO-REGISTRO.md) for model formats and limits.

Each detection depends on the loaded model. Check detections before using them. Vision processes video locally. The separately configured **Asistente** may send text summaries to the selected provider.

## Troubleshooting

- **The app fails at launch.** Check that the FFmpeg DLLs match your [release](install.md#windows-pc-or-handheld).
- **The controller looks silent.** Check **Mando** (F5) for its XInput slot and input readings. On a Legion Go, check whether another app has taken the controller.
- **Vision says "no disponible".** Read the reason in **Visión** and check the model paths and runtime DLL.
- **A connection says "próximamente".** The driver is still in development. See the [compatibility guide](../COMPATIBILITY.md).

The [full FAQ](../FAQ.md) is available in Spanish.
