# First session and safety

[Documentation](README.md) · [Castellano](../primer-vuelo.md)

## Try the flight deck

Run `cometa.exe --demo`. Cometa simulates telemetry and controls without opening a connection to a drone. Open the menu with **M**, try the input panel with **F5**, and review the log with **F3**. Press **F11** to switch fullscreen.

## Check the connection on the ground

Use the [compatibility guide](../COMPATIBILITY.md) to check your model, the connection method and the test coverage. On a hardware-tested connection, start with the aircraft on the ground and the app in **SEGURO**, the video-only mode. Check that the video is live, telemetry is fresh and the controller reports centered sticks and released buttons. Verify the battery, GPS and home point. Check the manufacturer's flight requirements and the local flying area before you fly.

The first-generation hardware-tested driver starts live sessions in **SEGURO** and neutralizes stick input there. After the controller reconnects or control is enabled, the engine waits for centered sticks and released buttons before accepting input. The experimental ELRS driver reads safe mode when opening its connection. The new interface displays **SEGURO** as read-only while connected. In 0.5.0, changing the switch during an ELRS session does not update the driver. Treat ELRS as a bench integration until it is validated with hardware.

## Understand the test coverage

Ground tests cover the connection, video and telemetry on the aircraft listed as hardware-tested. Airborne failsafes and forced landing remain unvalidated. Keep the manufacturer's documented flight and recovery procedures available.

```text
cometa.exe --firefight
```

This command runs the engine in a simulated bench without a drone. It covers link loss, low battery, gamepad loss, video and geofence scenarios. It verifies software behavior under simulated inputs. The [detailed safety reference](../primer-vuelo.md) describes the exact triggers, actions and driver-specific limits.
