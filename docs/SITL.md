# ArduPilot SITL — volar Cometa sin dron (driver MAVLink)

Con ArduPilot SITL (simulador oficial, gratis) Cometa se conecta a un
"dron" MAVLink virtual y se puede practicar el cockpit entero — telemetría,
arm/disarm, land — sin hardware y sin risk. Es el mismo driver que luego
habla con un Pixhawk real por UDP o serial.

## Cómo funciona

- Cometa abre un endpoint MAVLink configurable en `settings.json`
  (`mavlink_endpoint`, por defecto `udpin:127.0.0.1:14550`).
- El driver (crates/core/src/drivers/mavlink.rs) hace un handshake a
  HEARTBEAT: solo habilita el vuelo (`fly()=true`) si responde un
  autopiloto ArduPilot/PX4. Sin SITL arrancado, el driver aparece en la
  UI pero bloqueado.
- SITL emite HEARTBEAT, ATTITUDE, GLOBAL_POSITION_INT, SYS_STATUS,
  GPS_RAW_INT, HOME_POSITION y STATUSTEXT por telemetría UDP.

## Windows (Legion Go) — dos rutas

### Ruta A — MAVProxy por pip (la más simple, ~5 min)

MAVProxy instala pymavlink y arranca SITL de ArduPilot integrado
(`sim_vehicle.py`) si le añades los binarios de ArduPilot. Si solo
quieres UNA herramienta en Windows:

```
pip install MAVProxy
```

Y para el simulador (binarios Windows oficiales de ArduPilot):

1. Descarga el paquete **SITL Windows** de
   <https://firmware.ardupilot.org/build_bin/latest/> (carpeta
   `Copter/`, fichero `arducopter.exe`).
2. Guárdalo en una carpeta sin espacios, p. ej. `C:\APM\SITL\`.
3. Arranca el simulador (una ventana de cmd):

```
cd C:\APM\SITL
sim_vehicle.py -v ArduCopter --out=udpin:127.0.0.1:14550 --console --map
```

> `sim_vehicle.exe` viene con MAVProxy (`pip install MAVProxy` añade
> `Scripts\sim_vehicle.py` al PATH). Si no lo encuentra, usa
> `python -m MAVProxy.mavproxy` o añade
> `%APPDATA%\Python\PythonXX\Scripts` al PATH.

4. En otra ventana, abre Cometa con el endpoint MAVLink:

```
cometa.exe --mavlink udpin:127.0.0.1:14550
```

o deja el valor por defecto de settings.json (`mavlink_endpoint`).

### Ruta B — WSL2 (la "oficial" de desarrollo, ~10 min)

```
wsl --install -d Ubuntu
# dentro de WSL:
sudo apt update && sudo apt install -y git python3-pip
git clone https://github.com/ArduPilot/ardupilot.git
cd ardupilot
Tools/environment_install/install-prereqs-ubuntu.sh -y
. ~/.profile
# primer arranque: compila y lanza
sim_vehicle.py -v ArduCopter --out=udpin:127.0.0.1:14550 --console
```

WSL2 expone localhost hacia Windows: `udpin:127.0.0.1:14550` en Cometa
(Windows) recibe el telemetría de SITL (Linux) sin más ajustes.

## Comandos de vuelo en SITL

- **Arm/disarm**: botones DESPEGUE/ATERRIZAR de Cometa (envían
  `MAV_CMD_COMPONENT_ARM_DISARM` con param2 21196 — skip checks, para el
  banco; con un equipo real se respeta el chequeo de ArduPilot).
- **Land**: botón ATERRIZAR (`MAV_CMD_NAV_LAND`, posición actual).
- **Sticks**: gamepad o teclado → `MANUAL_CONTROL` a 10 Hz. En SITL usa
  modo STABILIZE o ALT_HOLD; Cometa no toca el modo (v0.3), cámbialo con
  Mission Planner o `mode` en la consola de sim_vehicle.

## Qué NO hay todavía (v0.4+)

- Misión planning/waypoints (MAVLink missions).
- Vídeo (SITL no manda vídeo por MAVLink; iría por RTSP/GStreamer).
- Batería celda a celda (SYS_STATUS da SOC total; BATTERY_STATUS viene
  en v0.4).

## Diagnóstico rápido

- «Esperando HEARTBEAT…» en el HUD: SITL no está corriendo o el puerto
  no coincide. Comprueba con MAVProxy que el telemetría sale
  (`--out=udpin:127.0.0.1:14550`) y que NINGÚN otro programa (Mission
  Planner) ya tomó el puerto.
- «ENLACE PERDIDO»: SITL se cerró; reinícialo.
- El driver aparece pero bloqueado: error de endpoint en
  settings.json — formatos válidos del crate: `udpin:ip:puerto`,
  `udpout:ip:puerto`, `serial:COM4:57600`, `tcpin:…`, `tcpout:…`.
