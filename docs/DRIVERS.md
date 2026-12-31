# Drivers

Qué drones y enlaces maneja Cometa, qué se ha probado de cada uno y cómo encaja un driver en el controlador.

[Portada en castellano](../README.es.md) · [English compatibility guide](COMPATIBILITY.md) · [Banco USB](banco-usb.md) · [Pruebas simuladas](SITL.md) · [Arquitectura](arquitectura.md)

Las pruebas con equipos reales son comprobaciones anteriores, en tierra. **La interfaz actual no se ha volado.** MAVLink, la emisión y el banco USB solo se han probado con equipos simulados. La interfaz sí se ha comprobado en una Legion Go y en un Mac mini M1, con un DJI Neo simulado; falta hacerlo con mando físico y pantalla táctil.

## Estado de un vistazo

| Driver | Enlace | Qué se ha probado | Dónde se conecta |
|---|---|---|---|
| DJI Neo (primera generación) | Wi-Fi + UDP (BLE para emparejar) | Con el dron real, en tierra | **Conexión › DJI Neo** |
| ELRS / CRSF | Serie CRSF | Experimental. Enlace, telemetría y armado en banco sin hélices el 2026-12-18 (Micro TX 1 W y Meteor75 Pro P1). Vuelo sin validar | **Conexión › BETAFPV** |
| Capturadora HDMI | Entrada de vídeo de Windows o macOS | Conversión de imagen y negociación simuladas; pendiente de hardware | **Conexión › BETAFPV** |
| Betaflight (MSP) | USB serie | Banco probado con capturas y una placa simulada. Calibración del acelerómetro y driver de vuelo probados solo en simulación | **Conexión › Betaflight** (banco, no vuelo) |
| MAVLink (ArduPilot / PX4, DroneBridge) | UDP `udpin:` o `udpout:ip:14550` | Experimental. Volado en simulación con ArduCopter 4.7.3 y con PX4 1.17 y 1.18. Sin banco físico | **Conexión › MAVLink** |

BETAFPV es un fabricante. Betaflight es el firmware de algunos de sus modelos, como el [Air65 Racing](https://support.betafpv.com/hc/en-us/articles/32980449219865-CLI-and-Firmware-for-Air65-Racing). Cometa no ha validado ese dron ni otros modelos Betaflight.

Los límites de seguridad, los failsafes y las reglas de despegue están en [primer-vuelo.md](primer-vuelo.md).

## Cómo encaja un driver

El contrato está en `crates/core/src/driver.rs`:

- `DroneDriver` describe el aparato: modelo, nombre y `Capabilities` (telemetría, palancas, órdenes, vídeo, vuelta a casa, cámara, grabación).
- `DriverSession` es la sesión viva. La interfaz solo habla con ella mediante un `Snapshot` y los métodos del trait. Solo `request_takeoff`, `snapshot`, `shared`, `start`, `stop` e `is_running` son obligatorios.

El controlador (`crates/cometa/src/controller.rs`) elige según `ConnectKind`: BLE, Wi-Fi, UDP, CRSF o MAVLink. El DJI Neo abre directamente su motor (`drivers/neo.rs`); la aplicación no usa el tipo `NeoDriver`. El banco USB va aparte y no es una sesión de vuelo.

Para añadir un driver: implementa los dos traits, añade una variante a `ConnectKind`, una rama en el controlador y sus opciones en **Conexión** (`crates/cometa/src/app/connect.rs` y `ui/src/connect/`). Las comprobaciones de despegue (`format.rs`) no piden punto de casa ni GPS con los métodos `msp` y `mavlink`.

## DJI Neo

El único driver probado con el dron real. Declara todas las capacidades, lo que no significa que estén validadas en vuelo.

- **Emparejado por BLE**: servicio GATT `0xFFF0`, notificación `0xFFF4`, escritura `0xFFF5`. El dron devuelve SSID, clave y BSSID de su red oculta. En Windows usa WinRT; en macOS y Linux, `btleplug`.
- **Wi-Fi**: red 192.168.2.x. Antes de aceptar la IP se comprueba que SSID y BSSID sean los emparejados. Windows usa `netsh wlan` (perfil sin administrador; pausa y restaura los automáticos). macOS usa CoreWLAN, con la clave en memoria, y restaura la red anterior. En Linux no hay Wi-Fi automático (`--no-wifi`).
- **Transporte**: SWUDP hacia 192.168.2.1:9003, con retransmisión propia, y encima tramas DUML v1.
- **Sesión**: saludo e inicio, ACK a unos 30 Hz, keepalive a 2 Hz, presencia a 5 Hz y palancas a 20 Hz (11 bits, 364–1684, centro 1024).
- **Vídeo**: HEVC por UDP, decodificado con FFmpeg (D3D11VA en Windows y VideoToolbox en Mac, con caída a software).
- **Aterrizaje**: el Neo 1 no desciende con la orden de aterrizaje automático, así que Cometa mantiene el gas al mínimo hasta 2 s de motores parados o hasta que el piloto sube el gas.

**Sin probar con el dron**: el aterrizaje forzado (**Aterrizar ya**), el arranque en frío (conmutación de Wi-Fi desde modo SDR) y los failsafes, comprobados solo en `--firefight` y en pruebas locales.

## Puertos serie

Todo puerto serie se abre con `cometa_core::ports::abrir` (`crates/core/src/ports.rs`), que antes mira su VID:PID. Las dos excepciones son el banco USB (`bench/link.rs`) y el driver MSP, que la aplicación no usa; `crates/core/tests/serial_gate.rs` falla si aparece otra.

El USB de una controladora Betaflight es su puerto MSP. Un byte `R` (0x52) seguido de 100 ms de silencio la reinicia en modo DFU, y un `#` la mete en el CLI. Una trama CRSF lleva esos bytes. Por eso:

- El puerto USB propio de una controladora (STM32 `0483:5740`, AT32 `2e3c:5740`, GD32 `28e9:018a` y los demás que lista Betaflight Configurator) no se abre como radio, ni aunque lo elijas.
- Los puentes USB-serie (CP210x, CH34x, FTDI, PL2303, ESP32), que usan módulos ELRS y GPS, solo se abren si los eliges como radio. No se sondean para buscar un GPS, y un nombre guardado no vale como elección porque Windows renumera los COM.
- DTR y RTS quedan a falso: los módulos ELRS con ESP32 se reinician con esas líneas.

## ELRS / CRSF

La radio y el vídeo son dos cosas separadas en **Conexión › BETAFPV**; la aplicación no saca vídeo de la radio. Un USB de mantenimiento no garantiza una interfaz CRSF.

- Elige la **Radio**; en **Radio y armado** están el **Canal de armado** y la **Velocidad del puerto**. Pulsa **Conectar**. Si el puerto es una controladora, Cometa te manda a **Betaflight**.
- **Probar el mando sin transmitir** enseña lo que se enviaría, sin enviar nada.
- La sesión arranca sin control. Se aceptan tramas entrantes válidas de actitud, batería, GPS y enlace; el eco de los canales propios y el ruido no cuentan.
- Actitud, GPS y batería caducan por separado. La altitud del GPS se muestra como altitud, no como altura sobre el despegue. Del GPS salen también la velocidad y el rumbo de avance (a partir de 1 m/s). No dice dónde está la casa, así que no hay distancia.
- Activar el control exige confirmación, telemetría reciente, la controladora lista para armar, gas abajo del todo, el resto centrado y botones sueltos. Si cambia o desaparece el mando, hay que volver a confirmar.
- Betaflight indica el desarmado con un asterisco al final del modo de vuelo (trama `0x21`). Tras armar, dos avisos recientes de desarmado bajan el canal de armado y el gas. Si el armado inicial no llega, se espera 1,5 s. El silencio no cuenta como desarmado.
- Con el control apagado, Cometa pregunta al módulo una vez por segundo qué versión lleva (`0x28`) y, cuando lo sabe, cuántas tramas le llegan mal por USB (`0x2D`). Las respuestas van solo al registro. Con el canal de armado alto no sale ninguna pregunta. Falta probarlo con un módulo real.
- El armado, el gas progresivo, **Gas mínimo** y **LB + RB** se explican en [primer-vuelo.md](primer-vuelo.md#elrs-armado-y-gas).
- Las pruebas de `drivers/crsf.rs` y `tests/crsf_sim.rs` usan un módulo simulado.

### Micro TX 2,4 GHz 1 W por USB, sin emisora

Probado con esta unidad el 2026-12-18.

- El módulo BetaFPV trae ExpressLRS 3.3.0; se actualizó a 4.1.0 porque el receptor del Meteor75 Pro P1 lleva 4.0.0, y 3.x y 4.x no enlazan.
- Acepta CRSF por su USB-C con el DIP en posición de flasheo (1–2 ON, 3–7 OFF). En su web (`http://10.0.0.1/hardware.html`): CRSF RX = 3, TX = 1, «Enable Backpack» desmarcado y los pines RX/TX del backpack **vacíos**.
- El puerto es un CP2102 (`10c4:ea60`). Responde a 921 600 y 115 200 baudios; a 400 000 no, porque el CP2102 no genera ese valor.
- Abrir el puerto reinicia el módulo y la primera trama tarda unos 4 s. Con alimentación USB, mantén 25–50 mW.
- Para controlar hacen falta receptor enlazado y telemetría (`feature TELEMETRY`). Con TELEM RATIO 1:64 llega demasiado despacio; con 1:4 llegan actitud, batería y modo de vuelo.
- Para volver a la emisora: `http://10.0.0.1/reset?hardware` (CRSF 13/13, backpack 3/1 y activado) y DIP 3–4 ON, resto OFF.

Si el módulo muestra «10.0.0.1», está en [modo Wi-Fi](https://www.expresslrs.org/quick-start/transmitters/firmware-version/): en banco y sin hélices, reinícialo y vuelve a conectar cuando aparezca el puerto.

## Capturadora HDMI

En **Conexión › BETAFPV › Vídeo por HDMI**, elige la **Capturadora** y pulsa **Abrir el vídeo**. En Windows, si la lista está vacía puedes escribir su nombre. En macOS la lista sale del FFmpeg incluido y excluye audio y pantallas; si la fuente cambia de identidad, hay que volver a elegir.

Se intenta 1080p o 720p a 60, 59,94, 50, 30 o 29,97 fps antes que los valores propios del dispositivo. La imagen admite foto, análisis y grabación ([detalles](field-preview.md)). Las pruebas convierten fotogramas YUYV, NV12, YUV420P y BGR; falta medir la cadena completa con una capturadora y un receptor reales, incluida su latencia.

## Betaflight (MSP)

### Banco USB

`crates/core/src/bench/` y `crates/cometa/src/banco.rs`. Su uso está en [banco-usb.md](banco-usb.md).

- **Conectar** comienza a medir sin escribir en la placa. La vía genérica de `bench/link.rs` solo acepta órdenes MSP de lectura. El banco no entra en el CLI, no bloquea el armado ni envía órdenes de motores, RC, reinicio, borrado o escritura de EEPROM.
- La única vía de escritura es `MSP_ACC_CALIBRATION` (205), fuera de la lista genérica. `bench/calibration.rs` exige una `BETAFPVG473` (`SG47`) con Betaflight 4.5.3, API 1.46 y MSP v2. Comprueba que la placa esté desarmada, sin batería y con `RXLOSS`. Solo tolera además la falta de telemetría de los ESC.
- La medición requiere al menos 36 muestras estables durante dos segundos. El desvío absoluto debe ser de 1° a 3° en al menos un eje y no superar 3° en ninguno. Tras las dos confirmaciones, Cometa comprueba que los ajustes finos estén a cero y vuelve a leer la identidad de la placa, la alimentación, la actitud, la IMU y el estado de armado.
- El permiso de envío se consume una sola vez. La respuesta inmediata de la placa no confirma que haya terminado. Cometa espera dos segundos y verifica el nivel con nuevas muestras. Si no puede verificarlo en 12 segundos desde el envío, marca el resultado como desconocido. No reintenta la orden al reconectar.
- Listar puertos no abre ninguno. Del identificador de la placa y del número de serie USB solo se guardan resúmenes cortos.
- `bench/proto.rs` sigue las estructuras de Betaflight 4.5.3, con las API 1.46 y 1.49.
- Solo funciona sin sesión de vuelo ni simulador.

### Driver de vuelo (no conectado)

`crates/core/src/drivers/betaflight.rs` existe, pero la aplicación no lo usa. MSP sobre USB serie a 115 200 baudios, palancas a 20 Hz, armado por el canal AUX (índice 4) con confirmación en STATUS y vigilancia de 500 ms. Probado con una controladora simulada.

## MAVLink (ArduPilot / PX4)

- En **Conexión › MAVLink**, escribe la **Dirección** o usa **DroneBridge** (`udpout:<ip>:14550`) o **Simulador SITL** (`udpin:0.0.0.0:14550`). Con otra dirección hay telemetría, pero no control.
- Solo **MAVLink 2**. Si el vehículo habla MAVLink 1, Conexión lo dice: en ArduPilot, pon `SERIALx_PROTOCOL` en 2; en PX4, `MAV_PROTO_VER` en 2.
- Un ArduPilot recién instalado solo manda su baliza. A los 2 s Cometa pide los datos que no llegan (`MAV_CMD_SET_MESSAGE_INTERVAL`: actitud, posición, estado, GPS, aterrizado o en vuelo y punto de casa) y lo repite cada 5 s mientras falte alguno, también con el seguro puesto. No cambia parámetros ni se guarda en el dron. ArduPilot anterior a la 4.0 no lo admite.
- La sesión arranca con el seguro puesto. Para quitarlo hacen falta una de esas dos direcciones y telemetría reciente del vehículo, con su posición. Si falta la entrada fiable, vuelve al seguro.
- Con el seguro puesto no salen ejes ni armado. El desarmado nunca se bloquea y el aterrizaje solo se pide con motores en marcha: basta con que la baliza lo diga, aunque no llegue la posición. **Aterrizar ya** manda la misma orden que **Aterrizar** (`NAV_LAND`).
- Tras 0,25 s de neutro los ejes salen como `MANUAL_CONTROL`, siempre que los mandos estén activos: con un menú abierto o desde otra ventana, centrados. Un autopiloto que deja de recibirlos da la emisora por perdida: ArduPilot, en 1 s, y vuelve a casa; PX4, en 0,5 s, espera 5 s quieto y vuelve.
- **Poner el seguro en vuelo** deja de mandarlos. El dron obedece a su emisora o, sin ella, hace ese failsafe.
- Cometa no cambia el modo de vuelo: se elige en la emisora o en otra estación. ArduPilot solo despega en **Loiter** o **Guided**, y en Guided las palancas solo giran el dron.
- **Despegar** baja el gas medio segundo (ArduPilot no arma de otra forma), arma, espera 2,5 s y manda subir a 2 m. Tarda de 5 a 8 s. Hasta que se manda subir, **Aterrizar**, el seguro y cerrar la sesión lo cancelan y paran los motores; después, **Aterrizar** aterriza. Si el autopiloto se niega, la cabina enseña su motivo y Cometa desarma lo que haya armado. En vuelo también salen sus avisos, con su texto original. PX4 manda el motivo detallado por otro canal (*events*) que Cometa no lee.
- En tierra, si las comprobaciones de ArduPilot no le dejan armar (`PREARM_CHECK` de `SYS_STATUS`), la cabina dice **El autopiloto no está listo** y el último motivo que haya dado. Es un recordatorio: Cometa no bloquea nada por ello. PX4 1.14 y posteriores no dan esa comprobación por activa, así que con ellos no sale.
- PX4 y ArduPilot tienen además su propio gesto: con el dron en el suelo, gas abajo del todo y giro a la derecha arma los motores; a la izquierda, los para.
- Aterrizar o desarmar sustituye a la operación en curso y se reenvía cada segundo, hasta 5 veces, hasta que se acepta o la telemetría lo confirma. Si el enlace se corta, espera hasta 10 s; si caduca, lo dice. Perder el mando no la cancela.
- Perder el enlace en vuelo avisa con sonido, enseña la última posición y deja **Aterrizar** a mano.
- Junto al nombre sale el modo del autopiloto, con PX4 y con los multirrotores de ArduPilot. Sus aviones, vehículos de tierra y barcos numeran los modos de otra manera y salen sin nombre.
- Al aterrizar, lo pidas tú, la batería o la geocerca, los ejes se centran hasta que sueltas las palancas y empujas de nuevo. En ArduPilot desplazan el dron mientras baja y en PX4 cancelan el aterrizaje. Con la batería baja, Cometa vuelve a pedirlo cada 4 puntos que pierda. Con **Bajar si se sale**, lo pide una vez cuando supera en más del 20 % el límite y espera a que vuelva dentro antes de repetir.
- **Con el seguro puesto**, la cabina avisa al cruzar la geocerca, también durante una misión. Ni la batería ni la geocerca inician un aterrizaje. La altura necesita posición reciente y la distancia requiere además un punto de casa.
- **Retorno de ArduCopter.** Cuando la baliza del vehículo armado confirma RTL, SmartRTL o Auto RTL, Cometa descarta las peticiones automáticas de aterrizaje en espera y sus reintentos. No puede retirar una orden ya enviada. Si se interrumpe el retorno, vuelve a evaluar los dos límites con los datos disponibles y el estado del seguro. **Aterrizar** y **Aterrizar ya** siguen disponibles. Esta excepción no se aplica a PX4 ni a vehículos de tipo genérico.
- Si vuelas ArduPilot sin emisora, pon `INITIAL_MODE` en 5 para que arranque en Loiter y suma 8 a `FS_OPTIONS` para que perder a Cometa no interrumpa un aterrizaje.
- Subir una misión exige el vehículo en tierra y desarmado. Se empieza desde la emisora o desde otra estación. Se envía antes la velocidad de crucero (`DO_CHANGE_SPEED`); en ArduPilot, además, el elemento de casa. La geocerca no se sube.

El despegue, las palancas, el aterrizaje, el seguro, la batería baja, la geocerca, los cortes de enlace y las misiones se han volado con los autopilotos oficiales en simulación ([cómo repetirlo](SITL.md#con-ardupilot-y-px4-de-verdad)). Falta un autopiloto físico.
