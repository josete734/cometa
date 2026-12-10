# Drivers — guía de verificación por dron

Estado de los drivers de Cometa y cómo verificarlos en banco. El contrato
común es el trait `DroneDriver` (`crates/core/src/driver.rs`): modelo,
capabilities, `fly()` y sesión.

| Driver | Modelo | Capabilities | Estado |
|---|---|---|---|
| DJI Neo | `dji-neo-1` | telemetría + sticks + commands + vídeo + RTH + gimbal + REC | ✅ verificado en campo |
| Betaflight/MSP | `betaflight` | telemetría básica + sticks + land | 🧪 código completo y probado contra FC mock; **banco físico pendiente** |
| MAVLink | `mavlink-ardupilot` | telemetría + sticks + commands | 🧪 probado contra mock/SITL (ver plan §4) |
| Banca | `test-loopback` | (sesión real del Neo en seco) | ✅ para tests |

---

## Betaflight / MSP (plan sección 3)

### Qué implementa v0.3.1

- **Transporte**: USB serial (`serialport`, baud 115200) con autodetección de
  puertos por VID:PID de FCs conocidos (`betaflight_msp::FC_VID_PIDS`): STM32
  VCP (0483:5740), AT32 (2E3C), GD32 (28E9), APM32 (314B), RP2350 (2E8A),
  puentes CP210x (10C4:EA60…), FTDI (0403), CH34x (1A86), PL2303 (067B),
  MCP2221 (04D8), ESP32-S3 (303A:1001).
- **Handshake** de identificación (INAV-style): `MSP_API_VERSION` →
  `MSP_FC_VARIANT` (se exige `BTFL` para Betaflight) → `MSP_FC_VERSION`.
  Codec MSP v2 por defecto con **fallback a v1** si el firmware no responde
  en v2 (crate `msp_protocol` 0.1.2, parser streaming ambos).
- **Telemetría** (polling round-robin 20 Hz): `MSP_ATTITUDE` (roll/pitch/yaw),
  `MSP_RAW_GPS` (fix, sats, lat/lon, alt, velocidad), `MSP_ALTITUDE`,
  `MSP_ANALOG` (vbat 0.1 V, mAh, rssi, amperaje) y `MSP_STATUS` (bit ARM).
- **Sticks**: `MSP_SET_RAW_RC` a 20 Hz en µs AETR (1000–2000, centro 1500).
  El throttle NO se escala con el gain de actitud (igual que el Neo).
- **Land**: throttle sostenido a 1000 µs.
- **Watchdog**: 500 ms sin RX del FC → enlace perdido y sin autoridad de
  control (plan §3).
- **Watchdog del arm**: 300 ms sin respuesta STATUS → reintento hasta 3
  intentos (plan §3).

### Corrección al plan (importante)

El plan mencionaba "MSP_ARM / codes 185 arm, 186 disarm". **Verificado en el
código fuente de Betaflight (`msp_protocol.h`)**: 185 = `MSP_SET_BEEPER_CONFIG`
y 186 = `MSP_SET_TX_INFO` — no son arm/disarm. Betaflight no tiene un comando
MSP dedicado a armar: la guía oficial
["Controlling Betaflight From a Companion Computer Over MSP"](https://betaflight.com/docs/wiki/guides/current/MSP-Companion-Computer-Control)
dice que el control companion se hace con `MSP_SET_RAW_RC` (código 200)
llevando el canal AUX mapeado a ARM arriba (>1800 µs) o abajo (≤1000 µs). Es
lo que este driver hace (AUX1 por defecto, canal 4 AETR).

### Verificación en banco (cuando llegue el FC, ~30 € Matek F411 o similar)

1. **Flashear Betaflight**: con el configurator oficial, target del FC,
   firmware estable actual (4.6.x o 2025.12+). props OFF, batería desconectada,
   solo USB.
2. **Configurar el receptor MSP** (consola CLI del configurator):
   ```
   feature RX_MSP
   save
   ```
   Esto hace que el FC toma los sticks del puerto MSP (USB VCP) y nada más.
   Y mapear el arm en el canal AUX1 (Procedures → Modes: ARM en AUX1).
3. **Conectar USB** y comprobar que el dispositivo aparece:
   - Windows: un nuevo COM en el Administrador de dispositivos
     ("STM32 Virtual COM Port" / "CP210x…").
   - macOS: `/dev/tty.usbmodem*` o `/dev/tty.usbserial*`.
   - Linux: `/dev/ttyACM0` (con las reglas udev de betaflight) o `/dev/ttyUSB0`.
4. **Prueba con Cometa**: abrir el driver "Betaflight / MSP". El badge del
   HUD en la esquina superior izquierda debe pasar de `DJI NEO` a
   `BETAFLIGHT` y la telemetría (attitude, sats si hay GPS, batería) debe
   pintarse en el HUD VUELO. El log debe mostrar:
   `[msp] FC: BTFL API 1.x … (MSP v2)`.
5. **Arming con props OFF**: pulsar DESPEGAR (o asfaltarlos con mando). El
   log debe decir `ARMADO (AUX ARM arriba, STATUS confirma bit ARM)`; los
   motores arrancan en idle. Desarmar con SEGURO/land debe cortarlos en
   <100 ms.
6. **Sticks con props OFF**: mover gamepad/teclado y oír/ver los motores
   responder (banca sin hélices). Si no responden: checkear `feature RX_MSP`
   y el mapa de canales AETR vs TAER del FC (`map TAER` es común en build
   nueva — el driver habla AETR).
7. **Rangos**: ajustar gain/deadzone en ajustes; el mapeo es [-1,1] →
   1000–2000 µs por canal.

### Failsafes NO implementados en v0.3.1 (TODO)

- Sin `MSP_SET_ARMING_DISABLED` (bloqueo total de arming por GCS).
- Sin failsafe por pérdida de RX_MSP del lado Betaflight (el FC entra solo;
  documenta el `failsafe_throttle` del FC antes de volar en campo).
- Sin geofence/alt-hold: vuela en ACRO/ANGLE según el perfil del FC.
- Sin BATTERY_STATE (soc %) ni celda a celda — solo vbat agregada.
Estos quedan para v0.4 con el FC de banco listo.

### Mock (/tests sin hardware)

`crates/core/src/drivers/betaflight_mock.rs` monta un FC virtual por UDP que
responde MSP v2 (BTFL 4.6.2, actitud, GPS Madrid, batería 11.8 V) y registra
los SET_RAW_RC recibidos. Los 11 tests del driver pasan sin hardware: handshake,
encoding de tramas, decoders, arming con AUX correcto, desarmado, watchdog de
telemetría, gates del despegue y listado de puertos.

---

## DJI Neo (sin cambios)

Driver canónico verificado en campo (v0.1–v0.3). Documentado en el README
principal. `getDeviceType` no aplica: el Neo se descubre por BLE GATT 0xFFF0
y las credenciales Wi-Fi por USB-C DUML VID 0x2CA3 (nada que ver con los
VID:PID de FC de Betaflight).

---

## MAVLink (ArduPilot/PX4)

Stub con mock por UDP en `drivers/mavlink.rs` (plan §4): telemetría,
arm/disarm con COMMAND_ACK y MAV_CMD_NAV_LAND. SITL de ArduPilot en
`udpin:127.0.0.1:14550` es el banco gratis.

## Driver CRSF / ELRS (módulo 2,4 GHz por serie)

Última actualización: 2026-12-10.

### Qué es

Un módulo ELRS externo (BETAFPV ELRS Micro TX 2,4 GHz, RadioMaster Ranger,
BetaFPV Nano TX…) es un **enlace de radio**, no un dron. Cometa habla con el
módulo por su puerto USB/serie y el módulo con el receptor del cuadricóptero,
usando el protocolo **CRSF** (Crossfire).

Verificado en la documentación del fabricante y del proyecto ExpressLRS:

- El Micro TX V2 entrega y recibe CRSF por su UART.
- ExpressLRS y Betaflight usan **420 000 baudios, 8N1, sin inversión**.
- Trama: `[sync] [len] [type] [payload] [crc8]`, CRC-8 poly `0xD5`, sync
  `0xC8` (al emitir) o `0xEE` (EdgeTX).

### Qué puede y qué no

| Función | Estado |
|---|---|
| Sticks (16 canales, 11 bits) | Sí, 100 Hz |
| Canal AUX de ARM (CH5-CH8 configurable) | Sí |
| Telemetría de vuelta (actitud, batería, GPS, estadísticas de enlace) | Sí, si el receptor la manda |
| SEGURO de Cometa (ejes al centro + ARM abajo) | Sí |
| Vídeo en directo | **No**: CRSF no transporta vídeo |
| RTH / geocerca | **No**: el enlace no puede volver a casa |
| Gimbal, REC, CSV, pcap | **No** |

### Seguridad

- Con SEGURO activo los ejes van al centro y el AUX de ARM **abajo**: el FC no
  puede armar.
- Si el módulo deja de mandar tramas durante 3 s, Cometa **deja de enviar** y
  cierra la sesión: no se sigue pilotando a ciegas. El failsafe que actúe es el
  del FC y el del módulo; aquí no se finge un aterrizaje que el enlace no puede
  ordenar.
- Al cerrar la app se manda **una** trama final con los canales al centro y el
  ARM abajo.
- Despegar no es una acción de este driver: se arma con el AUX del modelo o con
  el interruptor del mando, y Cometa lo dice en pantalla en vez de fallar en
  silencio.

### Cómo se conecta

CONEXIÓN → *Enlace ELRS (módulo CRSF)*: **BUSCAR** lista los puertos serie,
se elige el canal ARM y **CONECTAR ELRS**. También aparece en AJUSTES con la
búsqueda «elrs» o «betafpv».

### Límites honestos

- **No probado con hardware real**: no hay módulo ELRS en esta máquina. El
  protocolo está cubierto con tests de empaquetado, CRC y un **módulo simulado
  sobre socketpair** que ejercita el lazo completo (canales de ida, telemetría
  de vuelta, corte al quedarse mudo).
- La telemetría depende de lo que el receptor reenvíe; sin FC detrás, solo
  llegarán las estadísticas del enlace.
- El nombre del puerto en Windows suele ser `COMx`; si el módulo expone un
  puerto CDC y aparece y desaparece, conviene BUSCAR con el módulo conectado.

---

# Preparar el vuelo con ELRS + VRX externo (compra dic-2026)

Equipo comprado: **BETAFPV ELRS Micro TX 2.4 GHz 1 W** (mando) y **BETAFPV P1 HD
VRX Standard** (vídeo, ArtLynk). Investigado y verificado el 2026-12-10 contra
documentación oficial; lo no comprobado se marca como tal.

## Lo primero: las dos compras no vuelan solas

| Pieza | Para qué sirve | Qué falta |
|---|---|---|
| Micro TX 1 W | Enlace de mando CRSF | Un **receptor ELRS** en el dron y un FC Betaflight |
| P1 HD VRX | Recibe **vídeo digital ArtLynk** y lo saca por mini-HDMI | El **P1 Air Unit HD VTX** en el dron (no comprado) |

El **Neo no usa ninguna de las dos**: su control es Wi-Fi/SWUDP y su vídeo llega
directo a Cometa por HEVC. Sigue volando como hasta hoy, sin tocar nada.

## Cableado del Micro TX para hablar CRSF desde el PC

Conector **JST-GH 1,25 mm de 3 pines**, rotulado en el manual como
`GND, 5V, CRSF`. **Una sola línea de datos bidireccional** (half-duplex): la
misma que usa la radio.

- Adaptador USB-serie **TTL a 3,3 V** (CP210x preferido; FTDI/CH340 también),
  8N1, **sin inversión**. Une TX y RX del adaptador al pin CRSF.
- **Baudios: 400 000** (hasta 250 Hz) o **921 600** (hasta 500 Hz).
  ⚠️ **420 000 es el baud de Crossfire clásico, NO de ELRS**: el firmware ELRS
  solo acepta su tabla (400k, 921k, 1.87M, 2.25M, 3.75M…). El código de Cometa
  ya usa 400k por defecto.
- Alimentación: 5–12 V. El pin de 5 V del conector sirve; para 1 W conviene una
  fuente estable de ~2 A. **Nunca 3S o más por XT30** (el manual dice que se
  daña la alimentación de forma permanente).
- **Nunca enciendas sin la antena puesta**: se quema la etapa de potencia.
- El **USB-C** del módulo es para firmware. Puede que también exponga el UART
  (se usa así para flashear y para MAVLink), pero **no está documentado para
  CRSF de mando**: pruébalo antes de soldar nada. Puerta de entrada: el
  apartado «Enlace ELRS» de CONEXIÓN en Cometa.

## Vídeo del P1 HD VRX en Cometa

El VRX **no habla con el PC**: su salida es **mini-HDMI**. Para verlo en Cometa:

1. VRX por mini-HDMI a una **capturadora HDMI-USB** (UVC: Windows la ve como
   cámara, sin drivers). Recomendadas por latencia medida: UGREEN MS2130
   (~20–25 ms, 30–60 €) o Elgato HD60 X (~134–200 €). Evita capturadoras
   USB 2.0: caen a 1080p30.
2. En Cometa: **AJUSTES → busca «capturadora» → BUSCAR → ABRIR VÍDEO EXTERNO**.
3. La imagen entra por el mismo canal que el vídeo del Neo, así que el HUD, la
   detección FAUNA y la grabación funcionan encima.

**Sé honesto con el retardo.** El VRX declara ~60 ms de cristal a cristal
(mediciones independientes: 65–80 ms) y la capturadora añade 20–65 ms más el
render del PC. Total, **por encima de 100 ms**: vale para una segunda pantalla,
para el HUD, la detección y grabar; **no para pilotar**. Las gafas siguen siendo
el pilotaje.

**Rango:** la ficha oficial dice >400 m. El P1 Air Unit real transmite a
**200 mW** (CE: <25 mW), con 1080p60 y ~60 ms. No esperes los 5 km de la ficha
de marketing.

## Firmware, antes de volar

- **Micro TX**: ExpressLRS oficial (target `BETAFPV 2.4GHz 1W Micro TX`), por
  USB con los DIP 1-2 en ON o por WiFi. TX y receptor deben estar en la *misma*
  versión mayor o no hacen bind.
- **VRX + Air Unit**: deben coincidir; la pareja de BETAFPV pide ≥ 2.1.3 y
  **V2 no es compatible con V1**.

## FC Betaflight (cuando llegue el dron)

Cometa ya trae el driver MSP, pero **no ha visto hardware**. Lo verificado en
la documentación:

- No existe comando MSP de «despegar»: se arma poniendo el **AUX de ARM** por
  `MSP_SET_RAW_RC`, y el despegue es subir gas. No hay despegue automático.
- Si el companion deja de enviar, Betaflight hace **Stage 1** (~150 ms) y
  **Stage 2** (1,5 s): DROP (cae) o AUTO-LAND, según configuración. En modo
  «MSP override» con receptor real, según versión: 4.5.x mantiene el último
  valor indefinidamente (malo), 2026.6+ devuelve el control al receptor a los
  300 ms.
- El OSD se ve por el Air Unit con **MSP DisplayPort en modo canvas**.

## Aviso legal

AESA: nada de volar en España hasta tener el registro de operador y la
categoría abierta resueltos. Esto es hardware de banco hasta entonces.
