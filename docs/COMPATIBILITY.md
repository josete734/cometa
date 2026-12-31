# Drone compatibility

[English README](../README.md) · [Castellano](DRIVERS.md#estado-de-un-vistazo)

Choose your aircraft under **Type of drone** on the **Connection** page. What works depends on the hardware, the firmware and the link. See the [Mac guide](macos.md) for the checks still pending on macOS.

The hardware checks below are earlier ground tests. **The current interface has not been flown.** MAVLink, streaming and the USB bench have only been tried against simulated equipment. The interface has been checked on a Legion Go and on a Mac mini M1, with a simulated DJI Neo; a physical controller and a touchscreen are still missing.

## Compatible and hardware-tested

| Aircraft | Connection | Checked with hardware |
|---|---|---|
| **DJI Neo (first generation)** | Bluetooth pairing, then Wi-Fi and UDP | Ground checks of the connection, live HEVC video, telemetry, photos and recording. Airborne failsafes still need validation. |

Validation covers only this model and these functions. See [first session and safety](en/first-session.md). A Neo linked to a DJI **RC-N3** controller cannot be reached by Cometa: disconnect the RC-N3 and power-cycle the drone.

## Compatibility in development

| Ecosystem | Intended link | State |
|---|---|---|
| **Betaflight**, including BETAFPV models that run it | MSP over USB | **Connection › Betaflight** opens the [USB bench](en/bench.md) without writing to the board. Only the `BETAFPVG473` (`SG47`) with Betaflight 4.5.3, API 1.46 and MSP v2 supports calibration, with two confirmations. Tested in simulation only. No flight control over MSP. |
| **MAVLink 2** (ArduPilot, PX4, DroneBridge) | UDP | Experimental telemetry, control and mission upload. Control needs a DroneBridge address (`udpout:<ip>:14550`) or SITL (`udpin:…`) and live vehicle telemetry. Flown in simulation with ArduCopter 4.7.3 and PX4 1.17 and 1.18, never with a real autopilot. The geofence is not uploaded. |

BETAFPV is a manufacturer and Betaflight is flight-controller firmware. The [Air65 Racing](https://support.betafpv.com/hc/en-us/articles/32980449219865-CLI-and-Firmware-for-Air65-Racing) is one example of a model using it. Cometa has not validated that aircraft or other individual Betaflight models.

## Experimental links and video inputs

The [field guide](field-preview.md) describes a **Meteor75 Pro P1** setup with the P1 HD VRX, an HDMI capture card and a separate CRSF radio. All of it is under **Connection › BETAFPV**.

| Input | What is available |
|---|---|
| **ExpressLRS / CRSF** | Bench-tested with props off on 2026-12-18 with a Micro TX 1 W, ExpressLRS 4.x and a Meteor75 Pro P1 (link, telemetry, arming). Not validated in flight. Control is off until you confirm it. There is no automatic take-off, landing or return home. |
| **HDMI capture card** | Picture in the cockpit, photos, Vision and recording. Individual adapters and end-to-end delay are unverified. Fly with the goggles, not with this picture. |
| **Simulator** | **Connection › Simulator › Fly**, or **F9**. No aircraft needed. |

[Driver internals in Spanish](DRIVERS.md) · [Simulated tests](SITL.md) · [Installation](en/install.md)
