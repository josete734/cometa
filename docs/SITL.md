# Pruebas sin dron: driver MAVLink y banco de desarrollo

> **Solo para desarrollo.** Esta página es para quien compila Cometa desde el repositorio. Un usuario de la app no puede conectar un MAVLink real ni simulado: **Betaflight y MAVLink aparecen como «En desarrollo» en CONEXIÓN** y no hay camino de conexión desde la app (ni botón, ni campo de endpoint, ni opción de línea de comandos).

## Estado real (0.5.0)

- El driver MAVLink (`crates/core/src/drivers/mavlink.rs`) existe y tiene motor propio, pero la app no lo usa. No hay ninguna opción `--mavlink`, y el ajuste `mavlink_endpoint` (por defecto `udpin:127.0.0.1:14550`) se carga y se guarda en `settings.json`, pero ningún código lo usa para abrir una conexión.
- SITL (Software In The Loop) es el simulador oficial de ArduPilot; Cometa no lo ha usado todavía.
- Lo que se prueba hoy es el driver contra un **vehículo simulado dentro del proceso de test** (un socket UDP que emite telemetría y responde `COMMAND_ACK`). No se ha ejecutado contra ArduPilot SITL ni contra un autopiloto real; no hay evidencia de eso en el repositorio.
- Lo mismo vale para Betaflight (MSP): el driver existe, se prueba con una controladora simulada, y no se puede conectar desde la app.
- ELRS/CRSF sí se conecta desde la app; el CHANGELOG indica que no se ha verificado con hardware real. Su banco simulado (`crates/core/tests/crsf_sim.rs`) solo se compila en Unix, así que no corre en Windows.

Detalle por driver: [DRIVERS.md](DRIVERS.md).

## Qué se puede ejecutar

Los tests del driver MAVLink arrancan un vehículo simulado en un puerto UDP libre y comprueban:

- recepción de telemetría;
- ida y vuelta de `COMMAND_ACK`;
- que `fly()` es falso sin vehículo detrás del endpoint;
- parada limpia mientras llega telemetría.

```
cargo test -p cometa-core mavlink
cargo test -p cometa-core betaflight
cargo test -p cometa-core --test crsf_sim    # solo macOS/Linux
```

Para el banco de failsafes del motor del DJI Neo (sin dron, sin Wi-Fi, sin ventana; no tiene relación con MAVLink):

```
cometa --firefight
```

Corre 5 casos (enlace, batería, mando, vídeo, geocerca) contra el motor real y sale con código 0 si todos pasan, 1 si alguno falla.

## Comportamiento del driver MAVLink (referencia para quien lo cablee)

Verificado leyendo el código, no ejecutando un simulador real:

- Formatos de endpoint que admite esta build: `udpin:ip:puerto` y `udpout:ip:puerto`. TCP y serie (`tcpin`, `tcpout`, `serial:`) existen en el crate pero no están activados en las features de Cometa (solo `transport-udp`).
- `fly()` hace un sondeo de hasta 2 s y solo da verdadero si ve un `HEARTBEAT` de autopiloto (ArduPilot, PX4 o genérico) que no sea una estación de tierra.
- Mientras el enlace está vivo, la sesión envía un `HEARTBEAT` de GCS a 1 Hz y `MANUAL_CONTROL` como mucho una vez por tick de 50 ms (en la práctica algo menos de 20 Hz).
- Enlace perdido tras 4 s sin telemetría. Espera de `COMMAND_ACK`: 3 s, síncrona dentro del lazo del engine: durante esos 3 s no se envían sticks ni `HEARTBEAT`.
- Armar siempre envía `param2 = 21196` (salta las comprobaciones previas), también con hardware real. Aterrizar es `MAV_CMD_NAV_LAND` en la posición actual. El sistema destino está fijado a 1.
- Cometa no cambia el modo de vuelo del autopiloto.
- `request_takeoff` sí rechaza el armado con SEGURO activo, pero el lazo de sticks no lee SEGURO una vez armado (mavlink.rs, `want_sticks`, pese a su comentario): defecto latente, hoy inalcanzable porque el driver no está conectado a la app.

## Si quieres probarlo contra ArduPilot SITL

No está soportado ni probado. Como punto de partida para quien lo cablee:

1. Lanza SITL de ArduCopter (documentación oficial de ArduPilot) con una salida UDP hacia el equipo donde corra el driver.
2. Cuida el sentido de los extremos: el driver por defecto escucha (`udpin`), así que SITL debe enviar hacia el equipo del driver (en MAVProxy, `--out udp:IP:14550`), no escuchar. Esta combinación no se ha comprobado; confirma la sintaxis en la documentación de ArduPilot.
3. Instancia `MavlinkDriver::new(endpoint)` desde código; hoy no hay otra vía.

No implementado hoy: misiones y waypoints, vídeo por MAVLink, batería por celda (`cells: 0`).
