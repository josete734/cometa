# Using Cometa

[Documentation](README.md) · [Castellano](../uso.md)

Cometa displays its controls in Spanish. This guide uses the labels you will see on screen and shows the development build. In the published 0.5.0 build, all settings appear on one page. You can try the [demo](first-session.md#try-the-flight-deck) without connecting hardware.

## Flight deck

**Conectar** starts the Bluetooth and Wi-Fi connection. Choose **Otros enlaces** (F1) for manual setup, serial links and the status of each integration. Check [drone compatibility](../COMPATIBILITY.md) before choosing a connection.

![Cometa at startup with the two connection options and no telemetry](../img/inicio.jpg)

The top bar shows the link, flight time, GPS, mode, control state and battery. Select the link to inspect its status. The **Vuelo** and **Cámara** rails flank the camera feed. Landing controls stay in place when a message in the left rail needs scrolling. Flight alerts remain visible above the menu.

The bottom strip pairs each reading with its unit and shows a dash for missing values. **GPS · HOME** indicates that the home point is set. The example below uses simulated telemetry and an AI-generated landscape.

![Simulated camera feed, heading, artificial horizon and telemetry](../img/hud.jpg)

| Key | Panel or action |
|---|---|
| **M** | Open or close the menu |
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

## Find a setting

Open **Ajustes** (F6). Type one or more words to search all categories, in any order and with or without accents. For example, `version diagnostico` finds **Acerca de**. Select **Limpiar** to clear the search or choose a category to go there directly.

| Category | Controls |
|---|---|
| **Vuelo** | Profiles, stick response, mode and axis inversion |
| **Seguridad** | Battery, geofence, GPS and video-only mode |
| **Vídeo** | HUD, recording, CSV telemetry and the demo video source in demo mode |
| **Enlaces** | ELRS serial link and HDMI capture |
| **Sistema** | Updates, version, diagnostics, release notes and licenses |
| **Atajos** | Keyboard, D-pad and session actions |

![Settings showing flight profiles and stick response controls](../img/ajustes.jpg)

The **Enlaces** page scans for serial ports and capture devices in the background. Choose the module’s port if more than one appears. Select **Buscar** after plugging in a device to refresh the list. In an ELRS session, the flight deck displays the fixed control state and offers a shortcut to external video. See the [limits of experimental links](../COMPATIBILITY.md#experimental-links-and-video-inputs).

**Mando** (F5) shows the current stick assignments. The assignments for Mode 1 depend on the active link. Use **Atajos** for keyboard and D-pad controls.

## Record and review

Where supported, **Grabar** starts HEVC recording and **Parar** ends it. Cometa remuxes the recording to MP4. **Foto** saves a still. To capture telemetry, enable **Telemetría CSV** in **Ajustes › Vídeo**. If the flight list is empty, **Configurar CSV** in Replay takes you there.

In **Replay** (F4), select **Abrir CSV…** or **Ver** beside a saved flight. Check the duration and sample count, then move the pointer over a graph to compare altitude, battery and link age at the same time. Open the MP4 in a separate video player.

![Replay showing an example CSV with 80 seconds of simulated telemetry](../img/replay.jpg)

In **Registro** (F3), combine a minimum severity with a time or message search. **Restablecer** clears both filters. **Copiar** and **Guardar** export the full diagnostic report regardless of the visible filters. Review it for private information before sharing. **Ajustes › Sistema › Acerca de** shows your data directories.

## Local Vision

**Visión** runs experimental ONNX detection on the local machine and shows boxes on the video. Enable it from **F2** after installing ONNX Runtime and the model files. On Windows, put `onnxruntime.dll` next to the executable or set `ORT_DYLIB_PATH`. Put `DirectML.dll` next to the executable for optional GPU acceleration. Place the models and their optional `manifest.json` in the `models/` directory next to the executable. See the [Vision reference](../vision.md) and [model registry](../MODELO-REGISTRO.md) for model formats and limits.

The demo labels its simulated detections **VISIÓN · DEMO**. On a real feed, results depend on the installed model. Review detections before using them.

## Assistant

**Asistente** (F7) separates Ollama on this computer from external services. Choosing an external provider and sending a question shares session context, including approximate location and recent sightings, with that provider. The assistant can answer questions about the session. It has no flight controls.

## Troubleshooting

- **The app fails at launch.** Check that the FFmpeg DLLs match your [release](install.md#windows-pc-or-handheld).
- **The controller looks silent.** Check **Mando** (F5) for its XInput slot and input readings. On a Legion Go, check whether another app has taken the controller.
- **Vision says "no disponible".** Read the reason in **Visión** and check the model paths and runtime DLL.
- **A connection says “En desarrollo”.** The driver is still in development. See the [compatibility guide](../COMPATIBILITY.md).

The [full FAQ](../FAQ.md) is available in Spanish.
