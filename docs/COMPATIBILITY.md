# Drone compatibility

[English README](../README.md) · [Castellano](DRIVERS.md#estado-de-un-vistazo)

Cometa uses separate drivers for different flight controllers and links. The tables describe the current Windows release. Hardware, firmware and the selected connection all affect which features are available.

## Compatible and hardware-tested

| Aircraft | Connection | Checked with hardware |
|---|---|---|
| **DJI Neo (first generation)** | Bluetooth pairing with Wi-Fi and UDP for the session | Ground checks cover the connection, live HEVC video, telemetry, photos and recording. Cometa's airborne failsafes still need validation. |

Validation covers the first-generation model and the functions listed above. See the [preflight and safety guide](en/first-session.md) for test limits.

## Compatibility in development

| Ecosystem | Intended link | State |
|---|---|---|
| **Betaflight FPV**, including BETAFPV models running Betaflight | MSP over serial USB | The core driver has automated tests against a simulated flight controller. The app shows it as "próximamente" and offers no MSP connection yet. |
| **MAVLink**, targeting ArduPilot and PX4 | UDP | The core driver has automated tests against a simulated vehicle. The app shows it as "próximamente" and offers no MAVLink connection yet. |

BETAFPV is a manufacturer and Betaflight is flight-controller firmware. The [BETAFPV Air65 Racing firmware page](https://support.betafpv.com/hc/en-us/articles/32980449219865-CLI-and-Firmware-for-Air65-Racing) is one example of a model using Betaflight. Cometa has yet to validate this aircraft or other individual Betaflight models.

## Experimental links and video inputs

| Input | What's available |
|---|---|
| **ExpressLRS / CRSF** | The app can open a serial connection to a transmitter module. Tests use a simulated module. The driver has telemetry and sticks. Its safe-mode state is set when the connection opens, and changing **SEGURO** in the UI afterwards does not change it in the driver. |
| **External UVC capture** | The app can display a feed from a USB capture device. HUD overlays, Vision and stills can use that feed. In-app recording requires a supported driver stream. |
| **Demo mode** | `cometa.exe --demo` opens a simulated flight deck without an aircraft. |

[Driver internals in Spanish](DRIVERS.md) · [Simulated tests](SITL.md) · [Installation](en/install.md)
