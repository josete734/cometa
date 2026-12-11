# Drivers

Qué drones y enlaces sabe manejar Cometa, en qué estado está cada uno y cómo encaja un driver en el controlador. Todo lo de aquí está comprobado contra el código de la versión 0.5.0; donde algo no se ha probado con hardware real, se dice.

[Portada en castellano](../README.es.md) · [English compatibility guide](COMPATIBILITY.md) · [Pruebas simuladas](SITL.md) · [Arquitectura](arquitectura.md)

## Estado de un vistazo

| Driver | Enlace | Estado | Conectable desde la app |
|---|---|---|---|
| DJI Neo (primera generación) | Wi-Fi + UDP (BLE para emparejar) | Compatible y probado con hardware en tierra | Sí (CONEXIÓN › DJI Neo) |
| ELRS / CRSF | Puerto serie al módulo | Probado en código y con un módulo simulado; sin hardware real | Sí (CONEXIÓN › ELRS) |
| Capturadora HDMI | Dispositivo UVC (vídeo externo) | Probado solo en formatos y constantes; sin prueba con dispositivo | Sí (dentro del panel ELRS y en AJUSTES) |
| FPV con Betaflight (MSP), incluidos modelos BETAFPV con ese firmware | USB serie | En desarrollo. Driver probado con una controladora simulada | Aún no |
| MAVLink (ArduPilot / PX4) | UDP | En desarrollo. Driver probado con un vehículo simulado en proceso | Aún no |

BETAFPV es un fabricante. Betaflight es el firmware que usan algunos de sus modelos, como el [Air65 Racing](https://support.betafpv.com/hc/en-us/articles/32980449219865-CLI-and-Firmware-for-Air65-Racing). Cometa aún no ha validado ese dron ni otros modelos Betaflight con hardware.

Cómo leer la tabla:

- **Verificado en campo**: se ha usado con el dron real. Solo el DJI Neo, y aun así los vuelos libres siguen pendientes de validar; ver [primer-vuelo.md](primer-vuelo.md).
- **Probado en código**: hay tests automáticos, pero ninguno con el aparato real.
- **No cableado a la UI**: el driver existe en `cometa-core`, pero la aplicación no tiene camino para conectarlo.

## Cómo encaja un driver en el controlador

El contrato está en `crates/core/src/driver.rs`:

- `DroneDriver` describe el aparato: modelo, nombre visible y `Capabilities` (telemetría, sticks, comandos, vídeo, RTH, gimbal, grabación).
- `DriverSession` es la sesión viva. La UI solo habla con ella a través de un `Snapshot` y de los métodos del trait (SEGURO, ganancia, perfil de mando, límites de seguridad, despegar, aterrizar, ATERRIZAR YA, grabar, CSV, pcap, gimbal, RTH…).
- Solo `request_takeoff`, `snapshot`, `shared`, `start`, `stop` e `is_running` son obligatorios; el resto tiene valor por defecto (vacío; `set_record_path` devuelve false).

El controlador (`crates/cometa/src/controller.rs`) elige el camino según `ConnectKind`, que hoy solo tiene cuatro variantes: BLE, Wi-Fi, UDP y CRSF.

- **DJI Neo**: el controlador abre la sesión del motor del Neo directamente (`drivers/neo.rs`), con reintento en frío (2 reintentos, 2 s de pausa). El tipo `NeoDriver` existe, pero la app no pasa por él.
- **ELRS / CRSF**: `start_crsf_session` detiene la sesión anterior, construye la configuración (método `crsf`, estado de SEGURO actual, ganancia y ajustes) y arranca `CrsfDriver`. No pasa por BLE ni Wi-Fi y no tiene reintento en frío.
- **Betaflight y MAVLink**: no hay variante de `ConnectKind`, ni indicador de línea de órdenes, ni ruta en el controlador. Los ajustes `betaflight_serial` y `mavlink_endpoint` existen en `settings.json` (se cargan y se guardan en `settings.rs`), pero ningún driver ni pantalla los usa.
- La barra superior identifica la sesión activa. Muestra DEMO en sesiones simuladas, ELRS para CRSF y el driver correspondiente para BLE, Wi-Fi, UDP, MSP y MAVLink. Sin sesión muestra SIN DRON.

Para añadir un driver nuevo: implementar `DroneDriver` y `DriverSession`, añadir una variante a `ConnectKind`, una rama en el controlador y un panel en CONEXIÓN. Los gates de despegue de la UI (`format.rs`) saltan las comprobaciones de home y GPS cuando el método es `msp` o `mavlink`.

## DJI Neo

Es el único driver verificado con el dron real.

**Capacidades declaradas**: todas (telemetría, sticks, comandos, vídeo, RTH, gimbal, grabación). Declaradas no significa validadas en vuelo libre; ver [primer-vuelo.md](primer-vuelo.md).

**Protocolo**:

- **Emparejado por BLE** (QuickConnect): servicio GATT `0xFFF0`, notificación en `0xFFF4`, escritura en `0xFFF5`. El dron devuelve SSID, clave y BSSID del AP oculto. En Windows va por WinRT propio (MTU negociada hasta 510); en macOS y Linux, por `btleplug`.
- **Wi-Fi**: AP oculto de red 192.168.2.x. En Windows se gestiona con `netsh wlan` (perfil sin administrador, pausa y restaura los perfiles automáticos). En macOS, `networksetup`. En Linux no hay Wi-Fi automático: hay que usar `--no-wifi`.
- **Transporte**: SWUDP, UDP contra 192.168.2.1:9003 con cabecera de 8 bytes y retransmisión propia. Encima van tramas DUML v1 (SOF `0x55`, CRC-8 y CRC-16).
- **Sesión**: HELLO, INIT de 8 tramas, serial del dron y enganche WLM. Después, un lazo con ACK a ~30 Hz, keepalive a 2 Hz, presencia a 5 Hz y sticks a 20 Hz (canales de 11 bits, rango 364–1684, centro 1024).
- **Vídeo**: HEVC Annex-B por UDP, reensamblado y decodificado con FFmpeg (D3D11VA en Windows con caída a software).
- **Aterrizaje**: el Neo 1 no desciende con el comando de aterrizaje automático, así que Cometa mantiene throttle mínimo (hasta 15 s). No es una orden de aterrizaje del dron.

**Seguridad**: SEGURO arranca siempre activo, la interfaz bloquea el despegue por GPS, batería y enlace, y el motor aplica los failsafes (enlace, batería, geocerca), que solo se han comprobado en banco simulado, no en vuelo. Detalle y límites en [primer-vuelo.md](primer-vuelo.md).

**Sin verificar con el dron**:

- ATERRIZAR YA (FORCE_LANDING; ver también `neo.rs:716`): no se ha probado en vuelo con el dron real.
- El arranque en frío (conmutación Wi-Fi WLM desde modo SDR) está implementado pero no se ha probado con el dron real.
- Los failsafes se han comprobado solo en el banco simulado (`--firefight`) y en tests de loopback, no en vuelo.

**Tests**: 35 unitarios en `neo.rs`, 5 casos del banco `--firefight`, y tests de integración `e2e_loopback`, `real_captures` y `video_reassembly`.

## ELRS / CRSF

Se conecta hoy desde CONEXIÓN › ELRS con el botón CONECTAR ELRS, pero **no se ha probado con hardware real** (CHANGELOG 0.4.0).

**Cómo se conecta**: se elige el puerto serie (se selecciona solo si hay uno), el canal de ARM (CH5–CH8, por defecto CH5) y la velocidad (400k por defecto, 921k rápida).

**Protocolo**:

- Serie a 400 000 baudios por defecto (921 600 en modo rápido). El comentario antiguo de `crates/core/src/crsf.rs` que habla de 420 000 está desfasado.
- Trama RC de tipo `0x16`: 16 canales de 11 bits (centro 992, recorrido 820) cada 10 ms (100 Hz). Sync `0xC8` de salida; entrada `0xC8` o `0xEE`. CRC-8 con polinomio `0xD5`.
- Mapa de canales AETR: alerón y elevador en el stick derecho, gas y guiñada en el izquierdo. Expo, zona muerta, inversión y modo salen de los ajustes.
- Con SEGURO activo al abrir la sesión, los ejes van al centro y el canal de ARM baja; con SEGURO apagado, ARM sube. Cambiarlo después no se propaga al driver (ver el aviso sobre SEGURO más abajo).

**Telemetría que se lee**: actitud (`0x1E`), batería (`0x08`, solo voltaje y porcentaje), GPS (`0x02`) y estadísticas de enlace (`0x14`, mostradas como «ELRS LQ % · RSSI dBm» y usadas en la salud del enlace). La trama de modo de vuelo (`0x21`) está definida pero no se usa.

**Capacidades**: solo telemetría y sticks. No hay comandos, ni vídeo propio, ni RTH, ni gimbal, ni grabación.

**Límites**:

- ATERRIZAR sí actúa: deja el gas al mínimo (`land_hold`) hasta cerrar la sesión; no hay forma de cancelarlo sin reconectar. No es un aterrizaje del dron.
- DESPEGAR no despega: devuelve «CRSF no puede despegar: arma con el AUX del modelo o el interruptor del mando». El armado va por el canal AUX.
- No hay RTH, geocerca ni aterrizaje automático por batería.
- Si el módulo no emite durante 500 ms, la etapa pasa a «esperando tramas del módulo». A los 3 s sin tramas la sesión termina con error «El módulo CRSF no responde (¿USB desconectado?)». Al salir se escribe una última trama con ejes centrados y ARM abajo.
- REC no graba en sesiones CRSF (no implementan `set_record_path`). FOTO sí funciona sobre vídeo externo.
- El informe de vuelo `.md` solo lo escribe el motor del Neo.

**Aviso conocido sobre SEGURO**: solo la sesión del Neo implementa `set_dry`, `set_gain`, `set_control_profile` y `set_safety` a través del contrato `DriverSession`. La sesión CRSF no, así que tocar SEGURO o la ganancia después de conectar no cambia nada en el driver: La sesión CRSF toma el estado de SEGURO que tenga la app al pulsar CONECTAR ELRS y no lo vuelve a leer. Si estaba activo, quitarlo después no envía sticks. Si estaba apagado, ARM sube desde el primer tick y reactivarlo no lo baja. El indicador SEGURO de la interfaz sigue el valor de la app, no el del driver.

**Tests**: 6 unitarios en `drivers/crsf.rs`, 9 en `crsf.rs` y 4 de integración en `tests/crsf_sim.rs` (módulo simulado sobre un par de sockets Unix; solo se ejecutan en Unix). No existe prueba con un ELRS real.

## Capturadora HDMI (vídeo externo)

Para ver el vídeo de un receptor analógico o digital a través de una capturadora USB (UVC). No es un driver de vuelo: solo trae imagen.

- Se abre desde el panel ELRS de CONEXIÓN o buscando «capturadora» en AJUSTES. BUSCAR lista los dispositivos (`dshow` en Windows, `avfoundation` en macOS, `v4l2` en Linux).
- Prueba 1920×1080@60, 1920×1080@30 y 1280×720@60; si la apertura falla, reintenta cada ~2 s. Si el dispositivo desaparece con la captura ya abierta, no se reabre sola: hay que cerrar y abrir de nuevo el vídeo externo.
- Los fotogramas van al mismo hueco de vídeo que el decodificador, así que el HUD y la detección de VISIÓN funcionan encima. FOTO guarda el último fotograma mostrado, a resolución de pantalla (con aviso «resolución de pantalla»), tras esperar hasta 2 s a un fotograma nativo de la sesión, si la hay.
- REC no graba este vídeo: solo graba el flujo HEVC de una sesión del Neo.
- Necesita la característica `ffmpeg` (activa por defecto). Sin ella, la UI avisa «Esta build no incluye ffmpeg: no puede abrir una capturadora».
- Los 5 tests existentes cubren formatos y constantes; no hay prueba con un dispositivo real.

## Betaflight (MSP) — no cableado a la UI

El driver existe en `cometa-core` (`drivers/betaflight.rs`), pero en CONEXIÓN la ficha dice «próximamente» y no hay botón de conexión, puerto ni campo alguno. La app no lo instancia.

- **Enlace**: USB serie a 115 200 baudios.
- **Protocolo**: MSP. Handshake `API_VERSION` → `FC_VARIANT` → `FC_VERSION`, con v2 y caída a v1.
- **Lazo**: tick de 50 ms (sticks a 20 Hz) con sondeo de telemetría en turnos de 5, y vigilancia de 500 ms.
- **Armado**: canal AUX índice 4 a 1900 µs (1000 µs para desarmar), con espera de 300 ms por confirmación en STATUS y 3 reintentos. Método de sesión `msp`.
- **Gates de despegue**: SEGURO, telemetría fresca, batería y GPS (mínimo de satélites acotado a 6).
- **Capacidades**: telemetría, sticks y comandos.
- **Tests**: 12: 4 contra un FC simulado por UDP (`MockFc`), 7 de decoders, mapeo de sticks, capacidades y watchdog sin FC, y `never_disarms_while_flying`.

## MAVLink (ArduPilot / PX4) — no cableado a la UI

El driver existe (`drivers/mavlink.rs`), pero la ficha de CONEXIÓN dice «próximamente» y no hay camino para conectarlo: ni variante en el controlador, ni indicador de línea de órdenes. El ajuste `mavlink_endpoint` (`udpin:127.0.0.1:14550` por defecto) no lo lee nadie.

- **Enlace**: UDP, endpoint configurable en el driver.
- **Lazo**: tick de 50 ms; HEARTBEAT de la estación a 1 Hz, solo con el enlace vivo; `MANUAL_CONTROL` con intervalo mínimo de 50 ms (hasta ~20 Hz; el comentario del código dice ~10 Hz y está desfasado); enlace perdido a los 4 s sin telemetría; espera de `COMMAND_ACK` de 3 s.
- **Comandos**: ARM siempre envía `param2 = 21196` (salta las comprobaciones previas del piloto automático); aterrizar es `MAV_CMD_NAV_LAND` en la posición actual. Desarmar no es alcanzable desde las acciones de la UI.
- **Pendiente antes de exponerlo**: el motor envía `MANUAL_CONTROL` aunque SEGURO esté activo (hoy es latente porque el driver no se conecta); `target_system` está fijado a 1.
- **Capacidades**: telemetría, sticks y comandos.
- **Tests**: 5: 3 contra un vehículo simulado por UDP (telemetría, ida y vuelta de COMMAND_ACK, parada con streaming), uno sin vehículo (`fly()` es false) y uno de etiquetas de modo. No hay ejecución contra ArduPilot SITL en el repo; la guía de [SITL.md](SITL.md) describe una ruta que la app aún no puede recorrer.

## Hoja de ruta

Betaflight y MAVLink en la interfaz son una fase planificada, no una promesa de fecha. El orden previsto:

1. Pruebas en banco con hardware real (controladora de vuelo por USB con las hélices quitadas; ArduPilot SITL), antes de tocar la UI.
2. Corregir lo anotado arriba: SEGURO y ganancia en las sesiones que no son del Neo, y el comportamiento de `MANUAL_CONTROL` en SEGURO.
3. Cablear `ConnectKind`, el controlador y el panel de CONEXIÓN, y solo entonces retirar el «próximamente».
4. Verificar ELRS con un módulo real antes de llamarlo verificado.

Hasta entonces, la única vía verificada para volar es el DJI Neo. ELRS se puede conectar, pero no se ha probado con un módulo real y SEGURO no actúa en mitad de la sesión: no lo uses con un aparato armado ni con hélices montadas. El historial de cambios está en [CHANGELOG.md](../CHANGELOG.md).
