# Arquitectura

Guía para quien quiera tocar el código de Cometa. Describe lo que hay en `crates/`. Para compilar y enviar cambios, ver [CONTRIBUTING.md](../CONTRIBUTING.md); para el uso, [README.md](../README.md).

Convenciones de nombre: el producto es **Cometa**. `cometa-rs` solo aparece en las carpetas de datos y documentos (`%LOCALAPPDATA%\cometa-rs`, `Documentos\cometa-rs`, `~/.cometa-rs`), en el `app_id` de la ventana y en un texto fijo de la salida de `--version`. Los paquetes Cargo son `cometa` y `cometa-core`.

## 1. Estructura del repositorio

```
Cargo.toml            workspace (edition 2021, GPL-3.0-only)
crates/
  core/               cometa-core (lib): protocolo + motor de sesión, sin UI
  cometa/             binario `cometa`: ventana, estado, órdenes y CLI
ui/                   la interfaz: página en Preact y TypeScript, compilada en crates/cometa/assets/ui
models/manifest.json  catálogo de modelos ONNX (los .onnx no están en el repo)
scripts/verify.sh     verificación local completa
.github/workflows/release.yml
docs/                 documentación
```

- **`crates/core`** no depende de la UI. Contiene los protocolos (BLE, Wi-Fi, SWUDP, DUML), el motor de sesión del DJI Neo, vídeo, detección, ajustes y los demás drivers.
- **`crates/cometa`** es la aplicación: la ventana nativa, el estado y las reglas de cada página, el controlador de conexión y la CLI. No dibuja nada: manda el estado a la página y recibe órdenes.
- **`ui/`** es lo que se ve. Se compila aparte y el resultado (`crates/cometa/assets/ui`) va en el repositorio y dentro del ejecutable. Cómo está hecha y cómo se cambia, en [interfaz.md](interfaz.md).
- **Origen del código.** `crates/core` nació como un port a Rust de ally-neo, la app Python anterior (1.7.2), cuyo formato de cable se verificó contra el dron y capturas reales. Aquel código Python ya no se mantiene en el repo: se retiró en la 0.11.2 y sigue disponible en el historial de Git (`git log -- port-base`). Aquí solo quedan los módulos Rust, que han evolucionado por su cuenta, y fixtures propios en `crates/core/tests/fixtures/`.
- Features de `cometa-core`: `default = ["ffmpeg"]` (FFmpeg vía `ffmpeg-next` 9.1) y `firefight` (banco de failsafes, activado siempre por el workspace). Sin la feature `ffmpeg` el decodificador es un `NullDecoder`; `scripts/verify.sh` compila ambas variantes.
- No hay `rust-version` (MSRV) declarado; `rust-toolchain.toml` fija la versión exacta de Rust que usan cargo y el CI.

## 2. Mapa de módulos

### `crates/core/src`

| Módulo | Responsabilidad |
|---|---|
| `duml` | Tramas DUML v1: SOF `0x55`, CRC-8 y CRC-16, parser de túnel, decoder incremental |
| `swudp` | Transporte fiable sobre UDP (cabecera de 8 B, ACK, retransmisión), pcap opcional |
| `flight` | Handshake WLM `0x51`, tramas de sticks, cámara y gimbal, decoders de telemetría |
| `drivers/neo` | **Motor de sesión del DJI Neo** (hilo de sesión, failsafes, publicación de `Snapshot`) |
| `drivers/neo_firefight` | Banco `--firefight`: casos de failsafe contra el motor real |
| `drivers/neo_flight_report` | Informe de vuelo `informe-*.md` al parar la sesión |
| `drivers/crsf`, `crsf` | ELRS/CRSF por puerto serie (sticks por canales, telemetría) |
| `drivers/betaflight*`, `drivers/mavlink` | Controladoras simuladas en pruebas. El banco USB de Betaflight es independiente del driver de vuelo. MAVLink ofrece telemetría y misiones por UDP. |
| `drivers/capture` | Vídeo externo por capturadora HDMI-USB (FFmpeg) |
| `bench` | Banco USB para placas Betaflight con comprobaciones, pruebas guiadas de ejes y de failsafe, caja negra y calibración del acelerómetro con doble confirmación. |
| `drivers/test_driver` | Driver de banca sobre la sesión real con loopback UDP |
| `driver` | Traits `DroneDriver` / `DriverSession` y `Capabilities` |
| `session` | Alias de `drivers::neo` (`pub use drivers::neo::*`); el código vive en `drivers/neo.rs` |
| `ble`, `winrt_ble` | QuickConnect BLE. Windows usa WinRT directo (`winrt_ble`); macOS y Linux usan `btleplug` |
| `wifi` | Conexión al AP oculto: `netsh wlan` en Windows, `networksetup` en macOS; en Linux no hay modo automático (usar `--no-wifi`) |
| `video` | Reensamblado HEVC, hilo `cometa-hevc`, escritor de REC, foto |
| `atlas`, `atlas/cartography`, `atlas/packs` | Mapas sin conexión: proyección Web Mercator y hojas WMS 1K–8K cosidas (IGN, ICGC) con exportación PNG/JPEG y descarga cancelable; cartografía propia HiDPI hasta 4096×2560 (Natural Earth + fallback vectorial de informes); buscador de lugares sin conexión (GeoNames); extractos regionales de OpenStreetMap (Protomaps, PMTiles) hasta z15 |
| `position` | Posición del piloto (receptor GNSS NMEA por puerto serie o ubicación de Windows) y registro de la última posición del dron (`ultima-posicion.json`, `posiciones-AAAA-MM-DD.csv`) |
| `transfer` | Cliente HTTPS y descargas cancelables, con progreso; no hay tráfico hasta que el usuario inicia una tarea |
| `mp4` | Codificador H.264 (respaldo MPEG-4) con tiempos variables compartidos por ambas pistas |
| `decode` | Decodificación FFmpeg (D3D11VA en Windows y VideoToolbox en Mac, con fallback a software), escalado y remux a MP4 |
| `detect`, `detect/manifest`, `detect/modes` | Detección ONNX Runtime, catálogo de modelos, modos de visión |
| `detect/gpu` | Solo Windows: descarga de PyPI el ONNX Runtime con DirectML, comprueba su SHA-256 y lo prueba en otro proceso (`--try-gpu`) antes de usarlo. Va en la carpeta `directml` de los datos; sin el archivo `ready` no cuenta. |
| `detect/library`, `detect/library/weights` | Biblioteca local de modelos. Descarga desde Hugging Face y desde GitHub para las conversiones de MegaDetector V6 MIT y RF-DETR Medium que publica Cometa. Comprueba el tamaño y el SHA-256. |
| `encounters`, `sightings` | Confirmación de avistamientos (3 de 5) y guardado de foto + JSON |
| `forest` | Análisis forestal offline (subcomando `cometa forest`) |
| `gamepad`, `sticks` | Mando vía `gilrs` en hilo propio; máscaras de botones y `GamepadReading` |
| `legion_hid` | Lectura HID de la Legion Go (solo Windows, solo diagnóstico de «MANDO MUDO») |
| `link_health`, `telemetry`, `replay`, `logbuf` | Calidad del enlace, CSV de telemetría, lectura de ese CSV para la página Vuelos, registro |
| `mission_plan` | Plan de vuelo: límites, importación y exportación GPX/KML, comprobación contra el terreno |
| `enaire`, `traffic`, `weather` | Zonas publicadas por ENAIRE, tráfico ADS-B y tiempo. Informan; no autorizan ni vuelan |
| `voice`, `emit`, `cloud` | Voz del asistente (Whisper local), emisión por RTMP y copia en la nube |
| `settings`, `cred`, `cred_usb` | Ajustes y perfiles, rutas de datos y credenciales, lectura de credenciales por USB (Windows) |
| `update` | Actualizador desde GitHub Releases |
| `llm` | Cliente del ASISTENTE (solo texto, sin herramientas) |
| `demo`, `demo_sim`, `demo_ortho`, `demo_video` | Sesión simulada, simulador de vuelo con su cámara sobre la ortofoto PNOA incluida en el exe, y vídeo en bucle para `--demo` |
| `media`, `sensor_link` | `media`: port de la descarga de medios; el Neo 1 rechaza la lista y la app no la usa. `sensor_link`: sin uso en la UI |

### `crates/cometa/src`

| Módulo | Responsabilidad |
|---|---|
| `main`, `cli`, `single_instance` | Arranque, argumentos (sin `clap`), modos sin ventana e instancia única |
| `shell` | La ventana nativa (`tao` y `wry`) y el menú de macOS, en el hilo principal |
| `bridge` | Lo que une la aplicación y la página: servidor local (`server`), teclado y foco (`input`), rebanadas de estado, órdenes e imágenes (`mod`) y la prueba del contrato (`contract`) |
| `app` | El estado y el turno de 60 Hz: teclas, mando, permisos y confirmaciones |
| `app/*` | Una zona por página: `cockpit`, `connect`, `bench`, `maps`, `plan`, `airspace`, `flights`, `film`, `vision`, `models`, `training`, `lesson`, `assistant`, `broadcast`, `panel`, `settings`, `pad`, `system`, `log`, `world`. Cada una dice qué enseña y qué órdenes acepta |
| `app/control`, `app/alerts`, `app/pip`, `app/trace` | Arbitraje de mandos, sonidos, segunda cámara y resumen del vuelo en curso |
| `controller` | Hilo de conexión y acciones: BLE, Wi-Fi, UDP, CRSF, grabación, foto y paso a MP4 |
| `keys`, `pad_wizard` | Teclado de un turno y asistente que aprende un mando desconocido |
| `banco`, `devices`, `lab` | Banco USB, y puertos y capturadoras del ordenador, buscados fuera del hilo de la aplicación |
| `mission`, `missions_ui`, `player`, `recovery` | Diario de vuelos, su lista, el reloj común de vídeo, mapa y gráficas, y recuperación de vídeos interrumpidos |
| `report` | Informe PDF de un vuelo |
| `map_studio`, `atlas_ui`, `basemap`, `minimap`, `offline` | Plan de vuelo y sus cálculos, hojas guardadas, fondo de los mapas, minimapa y descargas |
| `enaire`, `traffic`, `weather` | Lo que la aplicación hace con las zonas, el tráfico y el tiempo que lee el núcleo |
| `models`, `field` | Modelos de visión: qué hay, qué está descargado y verificado, y los ejemplos |
| `autopilot`, `guide_replay` | De qué puede partir un ejercicio del simulador y su repaso |
| `chat`, `voice` | Conversación del asistente y voz con F12 |
| `stream`, `record`, `layout` | Emisión, grabación de vídeo limpio y con datos, y dónde va cada dato sobre la imagen grabada |
| `web_panel` | Panel web local de solo lectura y enlace con la nube. Tiene su propia página en `assets/web` |
| `i18n` | Los siete idiomas: un catálogo (`assets/i18n/ui.tsv`) que se traduce al enseñar el texto |
| `format`, `theme`, `menu`, `clipboard` | Textos y reglas de aviso, tonos, nombres de páginas y portapapeles |
| `forest_cli` | Subcomando `cometa forest analizar` |

## 3. Hilos y flujo de datos

```
                 ┌──────────────── hilo de la app (60 Hz) ──────────────────┐
 página (ui/) ──►│ app.rs: lee Snapshot, envía estado, encola acciones      │
 mando ─────┐    └───────┬───────────────────────▲───────────────┬──────────┘
            │            │ acciones              │ Snapshot      │ último frame RGB
            │            ▼                       │ (cada tick)   │ (slot compartido)
 ┌──────────▼──┐   ┌─────────────┐   ┌───────────┴────────┐  ┌───┴─────────────┐
 │ hilo gilrs  │   │ controller  │──►│ hilo de sesión     │  │ hilo cometa-hevc│
 │ (gamepad.rs)│   │ (conexión,  │   │ "cometa-session"   │─►│ decode FFmpeg   │
 └─────────────┘   │ REC, foto)  │   │ dueño del Link UDP │  └─────────────────┘
                   └─────────────┘   │ tick de 3 ms       │  ┌─────────────────┐
                                     │ controles bajo     │─►│ escritor REC    │
 ┌─────────────┐                     │ mutex + failsafes  │  │ (cola mpsc)     │
 │ cometa-rf   │◄── opcional ───────►│                    │  └─────────────────┘
 │ señal Wi-Fi │                     └─────────┬──────────┘
 └─────────────┘                               │ SWUDP / DUML
                                               ▼
                                     dron en 192.168.2.1:9003

 ┌──────────────────┐   fotogramas del slot    ┌─────────────────────────┐
 │ cometa-detect    │◄─────────────────────────│ último frame vigente    │
 │ ONNX, 12 Hz      │── cajas ────────────────►│ HUD + EncounterTracker  │
 └──────────────────┘                          └─────────────────────────┘
```

- **Hilo de la app** (`bridge`). Gira a 60 Hz. No toca el enlace con el dron: lee el `Snapshot` más reciente, envía a la página lo que cambió y escribe acciones y controles. La ventana vive en el hilo principal y la página, en su propio proceso: si se cuelga, el vuelo sigue. Ver [interfaz.md](interfaz.md).
- **Hilo de sesión `cometa-session`** (`drivers/neo.rs`). Es dueño del enlace UDP y del estado; hace un tick con pausa de 3 ms. Los envíos van a ritmos propios: ACK tipo 4 a ~30 Hz, HELLO a 2 Hz, presencia a 5 Hz, CAM a ~3 Hz, modo Manual a 10 Hz y sticks a 20 Hz. En cada tick publica un `Snapshot`.
- **Hilo `cometa-hevc`** (`video.rs`). Cola con `Condvar`; la cola de decodificación está acotada a 8 trozos. El resultado es el último frame, con sus planos o en RGB, en un slot compartido.
- **Escritor de REC** (hilo aparte, `mpsc`). Tope de 64 MiB pendientes: con el disco atascado se tiran trozos y se cuenta (`recdrop`).
- **Hilo `cometa-rf`** (opcional). Sondea señal y canal Wi-Fi cada 5 s.
- **Hilo de `gilrs`** (`gamepad.rs`). Normaliza ejes y botones; la UI y el motor leen su última lectura.
- **Hilo `cometa-detect`** (`detect.rs`). Infiere a 12 Hz sobre el frame vigente, sin cola. Toda inferencia del proceso se serializa con un mutex global.
- **Controlador** (`controller.rs`). Lanza hilos de corta vida (`ctrl.thread` para la conexión; hilos aparte para remux y foto) para no bloquear la UI.

## 4. Patrón Snapshot / acciones

La UI y el motor no comparten estado mutable salvo dos puntos estrechos:

1. **Snapshot (motor → UI).** `Session` publica una copia inmutable del estado (`publish_snapshot`): etapa (`Idle`, `Connecting`, `Init`, `Engaging`, `Live`, `Error`, `Disconnected`), telemetría, salud del enlace, estadísticas de vídeo, avisos de failsafe, método de conexión. La UI solo lee; los textos y reglas de aviso se derivan de él en `format.rs`.
2. **Controles y acciones (UI → motor).** Los sticks viajan en una estructura bajo mutex; las órdenes puntuales (despegar, aterrizar, aterrizar ya, volver a casa, seguro, foto, grabar) se encolan como acciones que el hilo de sesión procesa en su tick (`process_pending_actions`).

Consecuencias para quien programe:

- La puerta de despegue se evalúa **dos veces**: en la aplicación (`format::takeoff_gate`), para decir el motivo o preguntar, y en el motor (`takeoff_refusal` en `drivers/neo.rs`), que la repite con los datos de ese instante: seguro, batería, motores, viento, mando o teclado, punto de casa y GPS (umbral y racha de los ajustes). **Sin GPS hay que confirmarlo en cada despegue**, con el botón o con el mando: el permiso vale solo para ese intento, no se guarda en disco y deja de valer si algo cambia mientras se pregunta. Ante un cambio, revisa las dos.
- Los drivers implementan `DroneDriver` y `DriverSession`. La sesión del Neo sobrescribe los métodos de seguridad, vídeo, registro y perfil de mando. La sesión CRSF también implementa `set_dry` y vuelve a comprobar el mando y las condiciones de enlace antes de aceptar una activación de control.
- El controlador crea la sesión del Neo directamente (`launch_session`); `CrsfDriver` y `MavlinkDriver` se instancian desde la app; `NeoDriver`, `BetaflightDriver` y `TestDriver` existen, pero la app no vuela con ellos.

## 5. Flujo de conexión: BLE → Wi-Fi → UDP/DUML → vídeo

Camino principal del DJI Neo (Conexión › DJI Neo › Conectar):

1. **BLE** (`ble::pair_and_get_wifi`). Servicio GATT `0000fff0-…`, notificaciones en `0xFFF4`, escritura en `0xFFF5` (sin respuesta, un mínimo de 80 ms entre escrituras). Se empareja (comandos `0x07/0x45`; si el dron pide pulsar su botón 2–3 s, la UI lo muestra), se leen BSSID, SSID y clave del AP (`0x07/0x0C`, `0x07/0x07`, `0x07/0x0E`) y se desconecta siempre para no dejar el Neo retenido. En Windows va por WinRT propio porque `btleplug` fija un MTU de 20 y trocea el frame de emparejamiento de 54 B en tres escrituras que el Neo descarta.
2. **Wi-Fi** (`wifi::connect_wifi`). Unión al AP oculto. Antes de dar por buena una IP 192.168.2.x valida SSID y BSSID asociados contra las credenciales emparejadas (si falta el BSSID, pide reemparejar). En Windows crea un perfil `nonBroadcast` con `netsh`, pausa los perfiles de conexión automática y los restaura siempre al cerrar (si la app muere, `paused_profiles.json` permite restaurarlos al siguiente arranque). En macOS guarda y restaura la red anterior al cerrar y asocia con CoreWLAN pasando la clave en memoria, sin argv.
3. **UDP** (`swudp`). Socket enlazado a la IP local de la subred 192.168.2.x hacia `192.168.2.1:9003`.
4. **Sesión DUML/WLM** (`drivers/neo`, `flight`):
   1. HELLO → SYN ACK; se pide un `SO_RCVBUF` de hasta 16 MB.
   2. INIT de 8 tramas críticas.
   3. Serial real de 20 B.
   4. Enganche WLM (`0x51/02`, `0x06`, `0x08`, más `0x13`) y arranque de cámara.
   5. Lazo de sesión (ACK, HELLO, presencia, CAM, modo Manual, sticks).
5. **Vídeo.** El dron envía HEVC Annex-B en paquetes tipo `0x02`; ver sección 6.

Variantes:

- **Conectar a mano** (red y clave, o «Ya estoy en su red»), y `--no-wifi` para gestionar la red uno mismo.
- **Reintento en frío** (hasta 2 veces, con 2 s de espera) si el dron arranca en modo SDR sin vídeo ni telemetría. El motor intenta negociar la conmutación Wi-Fi WLM paso a paso (`0x07/0x93`, `0x51/0x1C`, `0x51/0x41`, `0x51/02→08→06`). **Experimental:** no se ha probado con el dron real.
- **ELRS/CRSF** no usa BLE ni Wi-Fi: `ConnectKind::Crsf` abre el puerto serie y crea un `CrsfDriver`. Sin reintento en frío.
- **Conexión › Betaflight** abre el [banco USB](banco-usb.md) sin pilotaje. Al conectar, Cometa mide el nivel sin escribir en la placa. La única escritura posible es la calibración del acelerómetro en la `BETAFPVG473` con Betaflight 4.5.3 y MSP v2. Requiere dos confirmaciones y un permiso de un solo uso.
- **Conexión › MAVLink** ofrece telemetría y misiones por UDP en fase experimental. Con un perfil DroneBridge o SITL y telemetría de vehículo se puede quitar el seguro. Tras 0,25 s de neutro los sticks pilotan por `MANUAL_CONTROL`, y el despegue y el aterrizaje son órdenes explícitas. Sin ese perfil, el seguro se queda puesto. No está validado en vuelo.

## 6. Ruta de decodificación

1. **Reensamblado** (`video.rs`). Cada paquete de vídeo lleva número de frame cíclico, índice de parte (u16 LE) y hasta 1452 B de datos. Un frame es completo cuando sus partes son contiguas, y la decodificación solo empieza en el primer VPS. Si la cola de decodificación (8 trozos) se llena, se descarta entera, se cuenta en `queue_drops` y se pide un keyframe (`0x18/0x47`).
2. **Decodificación** (`decode.rs`, hilo `cometa-hevc`). FFmpeg usa `flags=+low_delay`, `err_detect=explode` y `thread_type=slice`. Se eliminan los SEI 39/40. Si falta una referencia o se descarta un cuadro incompleto, el decodificador vacía las referencias y espera una imagen de acceso aleatorio. La sesión solicita imágenes clave con límite de frecuencia. El diagnóstico conserva los descartes acumulados de la cola y la evaluación del enlace olvida esa saturación tras dos segundos sin nuevos descartes. En Windows y Mac empieza por CPU. A partir de una imagen IDR o CRA con VPS, SPS y PPS completos, un hilo independiente prueba la GPU (D3D11VA o VideoToolbox) sobre las mismas unidades. La cola de prueba admite hasta 24 unidades y 8 MiB en espera. Si no alcanza el directo, deja de aceptar datos a los 3 s. Una discontinuidad invalida la prueba. El hilo entrega el contexto solo cuando ha transferido las imágenes pendientes. El decodificador activo conserva las referencias, la matriz y el rango de color. Los fotogramas de prueba nunca llegan al visor ni a los contadores. La opción `--sw-decode` o la presencia de `COMETA_FORCE_SW` fuerzan software. Si la GPU falla con una imagen sana, la sesión sigue en software. En Linux siempre es software.
3. **Planos.** Se decodifica todo para mantener las referencias, pero solo sale el frame más reciente de cada ráfaga. Hasta 1080p sale con sus planos NV12, tal como los deja el decodificador. Pasa a RGB24 la primera vez que alguien lee los píxeles: una foto, la grabación de la ventana, la emisión o la IA. Si la ventana es menos de la mitad del vídeo, o el vídeo pasa de 1080p, `swscale` lo escala y lo convierte a la vez (escala máxima 2x; «Dibujado rápido» usa bilineal).
4. **Pintado.** El puente manda a la página el último frame del slot, como mucho a 1920×1080, con su matriz y su rango de color. Ella lo pinta con WebGL y el sombreador hace el color. Lo que llega en RGB (la capturadora HDMI, por ejemplo) también viaja sin convertir. Si va lenta se saltan imágenes, no se acumulan. Los datos se dibujan encima.
5. **Detección.** `cometa-detect` toma el mismo frame vigente y publica cajas; no bloquea el vídeo.
6. **Grabación.** REC escribe el flujo HEVC crudo (`vuelo-*.hevc`) en un hilo aparte; al parar se remuxa a `.mp4` sin recodificar, con fps fijo de 30, y el `.hevc` se conserva. Si hay vuelo en curso, el remux se difiere hasta aterrizar.

La resolución y los fps no están fijados en el código: salen del stream. El mensaje `D3D11VA OK` (`VideoToolbox OK` en Mac) se emite tras entregar una imagen transferida. El diagnóstico de red incluye `frames_gpu` y los contadores de pérdidas por etapa. Véase [Revisar un vuelo](flight-review.md#revisar-un-vuelo-grabado).

## 7. Dónde viven los failsafes

El comportamiento que protege el vuelo está en el **motor de sesión** (`crates/core/src/drivers/neo.rs`), no en la UI, para que siga funcionando aunque la ventana vaya lenta. La UI muestra el estado y decide qué avisar.

| Failsafe | Dónde | Detalle |
|---|---|---|
| Seguro puesto (solo vídeo) | `neo.rs`, `compute_controls` | Siempre activo al arrancar (`dry = !demo`); sticks sustituidos por neutro; despegue y vuelta a casa rechazados; aterrizar solo si el OSD indica motores en marcha; no suprime descensos automáticos con motores en el OSD |
| Interbloqueo de neutral | `neo.rs` | Tras armar o reconectar el mando, sticks y botones bloqueados hasta 0,25 s en neutro |
| Enlace perdido | `neo.rs` | A los 4 s sin datos, sticks a neutro; a los 8 s, con motores en el OSD y sin aterrizaje ya armado (también con el seguro puesto), descenso por throttle mínimo hasta 2 s de OSD con motores parados |
| Batería | `neo.rs` | Con `soc ≤ batt_land_soc` (12 % por defecto) aterrizaje automático; rechaza despegar |
| Geocerca | `neo.rs` | Por defecto solo registra; con el interruptor activo, desciende al superar un 20 % del límite |
| Pérdida de mando | `neo.rs`, aviso en `app.rs` | Sticks a neutro sin cambiar de fuente; Mando/Teclado se eligen explícitamente en tierra |
| Aterrizar ya | `neo.rs` | Mantener 1 s (botón, tecla `F` o Vista del mando); envía FORCE_LANDING + CONFIRM_LANDING y desciende |
| Puerta de despegue | `format.rs` (UI) y `neo.rs` (motor) | Ver sección 4 |
| Bloqueo de actualización | `app/update_prompt.rs`, `app/system.rs` | La línea de la barra lateral y los botones de Ajustes comprueban enlaces, grabación, vídeo, banco USB y demo antes de instalar o reiniciar. |

El descenso automático es un stick de throttle mínimo sostenido, no un comando de aterrizaje del dron; armado, el piloto puede cancelarlo subiendo gas. El seguro no lo cancela ni envía sticks, y un OSD ausente tampoco lo cancela; solo terminan 2 s de OSD positivo con motores parados. La altitud lleva referencia (`AltitudeReference`) y el CSV nuevo añade `alt_ref`. Ni el descenso por pérdida de enlace ni «Aterrizar ya» se han validado en vuelo: solo en el banco `--firefight` y en tests de loopback.

El banco `cometa --firefight` ejecuta 5 casos (ENLACE, BATERÍA, MANDO, VÍDEO, GEOCERCA) contra el motor real con un enlace cerrado y un mando falso; sale con código 0 si todo pasa. Los mismos casos corren en `cargo test` (`drivers/neo_firefight.rs`, bajo `cfg(test)` o con la feature `firefight`).

## 8. Resumen de protocolo

Esta sección resume solo lo que está en el código. El detalle byte a byte está en los comentarios de `duml.rs`, `swudp.rs`, `flight.rs` y `ble.rs`.

**SWUDP** (`swudp.rs`). UDP al puerto 9003 del dron. Cabecera de 8 bytes little-endian: longitud con el bit `0x8000`, id de sesión aleatorio, número de secuencia (paso +8 en los tipos `0x02`, `0x03` y `0x05`), tipo de paquete y un XOR de los 7 primeros bytes. Tipos: `0x00` SYN, `0x01` STAT/telemetría, `0x02` vídeo, `0x03` datos, `0x04` ACK, `0x05` comando, `0x06` ACK alterno. Se permite enviar si la distancia al siguiente número esperado por el dron es como máximo 48, con paso de 8 y aritmética de 16 bits. Se conservan hasta 256 entradas para retransmisión y se comprueba el progreso cada 25 ms.

**Prioridad del control del Neo.** El bucle atiende las palancas y el teclado a 20 Hz antes del mantenimiento periódico. Reserva tres huecos para las próximas muestras. Entre los mensajes de presencia, cámara, modo y autoridad, elige el más atrasado y deja al menos 8 ms hasta el siguiente. Las tres tramas de cámara rotan cada 110 ms. Tras una pausa se omiten los periodos vencidos. Las peticiones de imagen de referencia se agrupan en una sola mientras falta sitio. Los ACK de vídeo usan otra vía y continúan durante el atasco.

**Recuperación de la cola.** Solo el avance de una confirmación válida del Neo (STAT) libera espacio. Cuando quedan tres huecos o menos, o durante la recuperación, Cometa puede adelantar el primer reintento a los 50 ms si otro STAT sigue indicando el mismo paquete pendiente. Si se pierde otra vez, el bucle espera los 300 ms habituales para repetirlo. La retransmisión de una orden de dirección lleva los ejes en neutro.

Cuando la cola rechaza una muestra de control, Cometa marca el final del bloque que ya ha enviado. Mientras el receptor termina de confirmar ese bloque, el motor lee las entradas, evalúa las protecciones y mantiene el envío de órdenes de aterrizaje. Aplaza las nuevas muestras periódicas para evitar rellenar cada hueco que se libera. Si había teclas de vuelo pulsadas, hay que soltarlas antes de volver a dar la orden.

**DUML v1** (`duml.rs`). Comienza con `0x55`. Los bytes 1 y 2 llevan versión y longitud (`(versión << 10) | longitud`, con longitud = 13 + payload). Sigue un CRC-8 (polinomio reflejado `0x8C`, semilla `0x77`), emisor, receptor, secuencia, tipo de comando, `cmd_set`, `cmd_id`, payload y un CRC-16 final (polinomio reflejado `0x8408`, semilla `0x3692`). Las tablas de CRC se generan en `const fn`.

**Sticks.** Canales de 11 bits: mínimo 364, centro 1024, máximo 1684. El aterrizaje seguro usa throttle 364 sostenido porque `AUTO_LANDING (0x02)` no desciende en el Neo 1.

**BLE.** Servicio GATT `0xFFF0`, notificación `0xFFF4`, escritura `0xFFF5`, trozos de hasta 240 B. Comandos `0x07/0x45` (PIN de emparejamiento; el dron empuja `0x07/0x46` y hay que responder con la secuencia exacta), `0x07/0x93` (informe WLM), `0x07/0x0C`, `0x07/0x07` y `0x07/0x0E` (BSSID, SSID, clave) y `0x07/0x47` (ConnectToWiFi, opcional).

**CRSF/ELRS** (`crsf.rs`). Baudios 921 600 por defecto y 400 000 como opción; canales en trama `0x16` (16 canales de 11 bits, centro 992) cada 10 ms; CRC-8 con polinomio `0xD5`. Telemetría admitida: actitud (`0x1E`), batería (`0x08`), GPS (`0x02`) estadísticas de enlace (`0x14`) y modo de vuelo de Betaflight (`0x21`, con `*` final si está desarmado). Cada sensor mantiene su propia marca de tiempo y el módulo no puede prolongar la vigencia de los datos de la controladora.

Documentos relacionados: [DRIVERS.md](DRIVERS.md), [SITL.md](SITL.md) y [MODELO-REGISTRO.md](MODELO-REGISTRO.md). Pueden estar desfasados respecto al código: ante una discrepancia manda el código.

## 9. Tests

Ejecuta `cargo test --workspace --locked` para comprobar los dos paquetes. El número de pruebas depende de la plataforma y de las funciones activadas. Para probar el núcleo sin FFmpeg, usa `cargo test --locked -p cometa-core --no-default-features`.

| Ubicación | Contenido |
|---|---|
| Tests unitarios en `src/` | Concentrados en `drivers/neo.rs`, `wifi.rs`, `flight.rs`, `detect.rs`, `swudp.rs`, `ble.rs`, `encounters.rs`, `decode.rs`, `crsf.rs`, `drivers/betaflight_mock.rs` y `format.rs` en `cometa` |
| `crates/core/tests/e2e_loopback.rs` | Sesión del Neo completa contra un dron simulado por UDP local (5) |
| `crates/core/tests/real_captures.rs` | Tramas reales capturadas, desde `tests/fixtures` (15) |
| `crates/core/tests/video_reassembly.rs` | Reensamblado de vídeo (11) |
| `crates/core/tests/crsf_sim.rs` | Módulo CRSF simulado con un par de sockets en Unix y TCP local en Windows |
| `crates/core/tests/forest_almoster.rs` | Análisis forestal de extremo a extremo (1) |
| `crates/cometa/tests/cli_e2e.rs` | CLI, acceso al perfil, cierre del proceso de prueba y exclusión de la clave Wi-Fi del registro. La contención del bloqueo se prueba con dos procesos en Unix y con un mutex de prueba en Windows. |
| `crates/cometa/tests/i18n_coverage.rs`, `log_english.rs`, `docs_coherence.rs` | Los siete idiomas sin huecos ni filas muertas, el registro en inglés y la documentación al día |
| `ui/test/` | La página: textos, clases, contraste, navegación con mando y la forma de los datos que manda Rust |
| `pnpm --dir ui screens` | Cada pantalla en siete idiomas y cinco tamaños: nada cortado, tapado ni sin nombre |
| `cometa --firefight` | Banco de failsafes (5 casos), también dentro de `cargo test` |

Límites conocidos: no hay tests contra hardware real de ELRS, Betaflight ni MAVLink (solo mocks en proceso); el flujo de arranque en frío y los failsafes de vuelo no están validados en vuelo.

En Mac, `scripts/verify.sh` ejecuta formato, clippy, pruebas con dependencias bloqueadas, compilación optimizada y diagnóstico local. También abre y cierra una demo en un perfil temporal. Los errores se propagan con `pipefail`.

## 10. Cómo se construyen las releases

1. La CI de `main`, de las ramas `release/**` y de las propuestas de cambio prueba Windows y macOS. El flujo de Mac compila desde el código fuente, crea la aplicación local para Apple Silicon y comprueba la firma local, la versión y sus bibliotecas.
2. Una etiqueta `vX.Y.Z` llama al mismo [flujo de Windows](../.github/workflows/build-artifact.yml) que el ensayo manual. Descarga FFmpeg y ONNX Runtime fijados por SHA-256. El ZIP portátil incluye las bibliotecas, sus licencias y el mismo ejecutable que se ofrece por separado. El diagnóstico se ejecuta en una carpeta nueva con un PATH limitado. Los modelos se descargan desde Visión › Modelos.
3. En [el flujo de publicación](../.github/workflows/release.yml), otro trabajo comprueba que la etiqueta y Cargo coinciden, firma las tres sumas de Windows con Ed25519 y verifica las firmas. Solo el último trabajo tiene permiso de escritura. Crea un borrador de nueve archivos con las notas del registro de cambios.
4. Antes de promover el borrador se descargan y comprueban los archivos finales, el arranque en limpio y la actualización sobre las bibliotecas de la versión anterior. Consulta el [procedimiento de entrega](../CONTRIBUTING.md#proceso-de-release).

El actualizador integrado (`update.rs`) consulta `releases/latest`, verifica la firma Ed25519 de la suma, el nombre y la versión, descarga `cometa.exe` y comprueba su SHA-256 antes de sustituirlo. Conserva el anterior en `.old` hasta el siguiente inicio. En Windows, la línea de la barra lateral y los botones de instalación y reinicio en Ajustes comprueban si hay grabación, vídeo, banco USB, una conexión en curso o una simulación activa. Las bibliotecas se distribuyen en el ZIP completo.

Windows ejecuta la versión publicada como aplicación gráfica. Redirige la salida de `--version` y `--selftest` para leer el diagnóstico. En Mac con Apple Silicon se distribuye [Cometa.app](macos.md#instalación-en-mac) en un ZIP. Un Mac de distribución firma el paquete con Developer ID, lo envía a Apple por Xcode y valida la aplicación extraída. El certificado y la clave privada se gestionan en el llavero del Mac.
