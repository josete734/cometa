<div align="center">

<img src="docs/img/banner.jpg" alt="Cometa, open-source drone ground station" width="100%">

**Live video, flight instruments and gamepad controls in one window.**

[**Download for Windows**](https://github.com/josete734/cometa/releases/latest) · [Website](https://josete734.github.io/cometa/) · [Drone compatibility](#drone-compatibility) · [Español](README.es.md)

</div>

Cometa is an open-source drone ground station for Windows PCs and handhelds such as the Lenovo Legion Go. It brings the camera feed, telemetry, controls and flight logs together. Its Rust driver interface is designed for multiple drone ecosystems. Check the compatibility table for the status of each integration.

<img src="docs/img/demo-poster.jpg" alt="Cometa's simulated flight deck over an aerial view of a limestone ridge" width="100%">

_Flight deck, Settings and Replay in the development build. The demo uses simulated telemetry and AI-generated aerial imagery. [Watch the video](https://josete734.github.io/cometa/#flight-deck) · [Animated WebP](docs/img/demo.webp)._

## Drone compatibility

| Drone or ecosystem | Status in the Windows app | Test coverage |
|---|---|---|
| **DJI Neo (first generation)** | **Compatible and hardware-tested** | Bluetooth/Wi-Fi connection, live video, telemetry, photos and recording checked on the ground. In-flight failsafes remain unvalidated. |
| **Betaflight FPV (MSP)**, including BETAFPV models that run Betaflight | **In development** | Driver tests use a simulated flight controller. The app cannot connect through MSP yet. Individual aircraft are untested. |
| **MAVLink (ArduPilot / PX4)** | **In development** | Driver tests use a simulated vehicle. The app cannot connect through MAVLink yet. |
| **ExpressLRS (CRSF)** | **Experimental serial connection** | Tested with a simulated module. Hardware validation is pending. |

[Read the compatibility guide](docs/COMPATIBILITY.md) for model examples, video inputs and the scope of each test.

## The flight deck

- **Live video and HUD.** Read heading, attitude, altitude, speed, GPS and battery over the feed. Cometa decodes supported HEVC video on the GPU with a software fallback.
- **Camera and flight records.** Use the camera controls and save video, stills and CSV telemetry where the driver supports them. Replay graphs altitude, battery and link quality from a saved log.
- **Safe startup.** Cometa starts in **SEGURO**, the video-only mode. The `--firefight` bench exercises the failsafe logic without an aircraft. Read the [safety notes](docs/en/first-session.md) before connecting hardware.
- **Local detection.** The experimental Vision panel runs ONNX models locally and overlays detections on the video. Install models separately and enable Vision to try it.

## Install or try the demo

1. Download `cometa.exe` and `cometa.exe.sha256` from the [latest release](https://github.com/josete734/cometa/releases/latest).
2. Verify the checksum and copy the matching FFmpeg DLLs alongside the executable. The [installation guide](docs/en/install.md) explains which build to use.
3. Run `cometa.exe --demo` for a simulated session. No drone or Bluetooth connection is needed.

Open **Ajustes** (F6) to check for Windows updates under **Actualizaciones** or see version details and diagnostics under **Acerca de**. In the [redesigned interface](docs/en/use.md), both are under **Sistema**.

## Documentation

| Guide | What it covers |
|---|---|
| [Install and update](docs/en/install.md) | Windows setup, FFmpeg, checksums and updates |
| [Drone compatibility](docs/COMPATIBILITY.md) | Tested hardware, integrations in development, ELRS and video inputs |
| [First session and safety](docs/en/first-session.md) | Demo, safe mode, preflight checks and test coverage |
| [Using Cometa](docs/en/use.md) | Flight deck, keyboard shortcuts, Vision, recording and Replay |
| [Developer documentation](docs/en/README.md#development) | Build, architecture, test bench and model registry |
| [Contributing](CONTRIBUTING.md) · [Security](SECURITY.md) | Contribute code or report a security issue privately |
| [Changelog](CHANGELOG.md) · [Third-party notices](THIRD-PARTY.md) | Release history and licenses |

[Read the guides in Spanish](README.es.md#documentación).

## Build from source

Install stable Rust, the FFmpeg development libraries and Clang, then run:

```sh
cargo build --release
cargo test --workspace
./target/release/cometa --demo
```

Windows is the release platform. The demo has also been checked on macOS builds. See [platform details](docs/en/install.md#build-from-source).

Cometa is licensed under [GPL-3.0-only](LICENSE). Model weights have their own licenses. See the [model registry](docs/MODELO-REGISTRO.md) for sources.
