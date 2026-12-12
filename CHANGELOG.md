# Changelog

Formato [Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/) · versión 0.x
(siguiendo semver, cambios no compatibles suben el minor).

## [0.6.0] — 2026-12-12

### Cometa for Windows

The new flight deck keeps warnings visible while you use the menu. Search all six settings categories, filter logs by time or message, and compare charts along a shared Replay timeline.

To upgrade from 0.5.0, open **Ajustes › Actualizaciones**. In 0.6.0, updates and diagnostics are under **Ajustes › Sistema**. Keep your existing FFmpeg 9.1 DLLs.

### Interfaz

- Nueva pantalla de inicio con conexión automática y acceso a los demás enlaces.
- Cabina en negro y grafito con controles táctiles, unidades junto a cada cifra
  y avisos visibles al abrir el menú. La barra identifica la demo como DEMO
  y las conexiones CRSF como ELRS.
- Navegación con F1…F7 y seis categorías en Ajustes. La búsqueda funciona
  entre categorías e ignora las tildes. Las novedades están en Ajustes › Sistema.
- Registro permite buscar por hora o mensaje y combinarlo con el nivel mínimo.
  Replay muestra duración, muestras y un cursor de tiempo común a las gráficas.
- Mando refleja cómo asigna los sticks cada enlace. El Asistente distingue
  entre Ollama local y los proveedores externos antes de elegir modelo.

### Corregido

- La demo de Visión identifica las detecciones simuladas como animales
  cuando el modo elegido incluye esa categoría.
- Arranque sin conexión en compilaciones de depuración y recortes de los
  botones de recuperación en la ventana de 960 × 600.
- Los textos largos de conexión y prevuelo se desplazan sin mover las
  acciones de recuperación ni los botones de aterrizaje.
- Los avisos de GPS muestran el tiempo configurado. El aviso por falta de
  mando ya indica el requisito de XInput.
- ELRS muestra la telemetría y el estado de SEGURO fijado al conectar,
  sin proponer una recuperación por Wi-Fi. Se identifica como **Gas mínimo**
  la acción de la tecla L en ese enlace.
- La búsqueda de puertos y capturadoras se ejecuta en segundo plano y
  conserva los resultados vacíos hasta que se pulse Buscar. Cuando hay varios
  puertos serie, Cometa espera a que elijas uno.

### Actualización desde la 0.5.0

Abre **Ajustes › Actualizaciones** con el dron desconectado. Se conserva la instalación de FFmpeg 9.1. La descarga incluye el ejecutable de Windows y su suma SHA-256. Las DLL y los modelos se instalan por separado.

## [0.5.0] — 2026-12-11

### Añadido
- **AJUSTES › Acerca de**: versión y commit, ruta del programa, qué librerías
  (ONNX Runtime, DirectML, FFmpeg) y modelos encuentra, carpetas de datos,
  enlace al repositorio y nota de privacidad.
- **Novedades de cada versión** y **licencias** (incluida la OFL de Geist),
  dentro de la app y sin conexión.
- **COPIAR DIAGNÓSTICO** en Acerca de: el diagnóstico sustituye la carpeta de
  usuario por `%USERPROFILE%` para poder pegarlo sin datos personales.
- AJUSTES › Actualizar muestra las notas de la versión nueva antes de
  instalarla y deja apagar la búsqueda al arrancar («Buscar al arrancar»).
- El botón MENÚ avisa con «NUEVA» cuando hay una versión disponible.

### Cambiado
- La demo (`--demo`) arranca sin SEGURO, como un vuelo de muestra.

## [0.4.1] — 2026-12-11

### Cambiado
- **Siempre arranca en SEGURO**: ningún mando llega al dron hasta que quites
  SEGURO a mano en esa sesión. Ya no se recuerda el estado del último cierre.
- **Vuelo sin GPS, solo para la sesión**: se confirma en cada despegue sin GPS
  y deja de guardarse. Desaparecen el interruptor de AJUSTES › Seguridad y el
  botón «SIN GPS: ACTIVAR» del HUD; DESPEGAR SIN GPS lleva a la confirmación.
- Betaflight y MAVLink aparecen como «próximamente» en CONEXIÓN: los drivers
  existen pero aún no se pueden conectar desde la app.

### Arreglado
- Con «Vuelo sin GPS» activo, DESPEGAR despegaba sin GPS **sin pedir
  confirmación**. Ahora siempre la pide.
- El botón Y del mando tampoco despega sin GPS: sin GPS solo se despega desde
  la pantalla, con su confirmación.
- El modo sin ventana (`--headless`) también arranca en SEGURO; `--dry` queda
  sin efecto.
- Un 403 de GitHub (límite de consultas) se explica en vez de mostrar el código.
- `crash.log` guarda la versión y la traza, y se aparta al pasar de 1 MB.

### Interno
- La release no se publica si fallan el formato, clippy o los tests en Windows.

## [0.4.0] — 2026-12-11

### Añadido
- **Actualizaciones desde la app**: AJUSTES › Actualizaciones busca la última
  release en GitHub al arrancar, descarga `cometa.exe`, comprueba su SHA-256 y
  lo cambia por el actual; REINICIAR AHORA abre la versión nueva. Bloqueado con
  el dron enlazado o en vuelo. Solo cambia el exe: DLL y modelo se quedan.
- **Releases automáticas**: al subir un tag `vX.Y.Z`, GitHub Actions compila el
  exe de Windows y lo publica con su `.sha256` (falla si el tag no coincide con
  la versión del workspace).
- **Drivers**: ELRS/CRSF por serie (400k/921k), Betaflight/MSP y MAVLink
  (ArduPilot/PX4 por UDP, SITL), tras el trait multi-driver. Sin verificar aún
  con hardware real.
- **CONEXIÓN con selector de marca** (DJI Neo, ELRS, Betaflight, MAVLink).
- **Vídeo externo** de un VRX por capturadora HDMI-USB, con HUD, detección y
  grabación encima.
- **VISIÓN** (antes FAUNA): varios modelos a la vez, `imgsz` por modelo y
  precarga al arrancar.
- **Demo con vídeo real** elegible desde AJUSTES (`COMETA_DEMO_VIDEO`).
- **Gimbal por la rueda** trasera derecha del mando.

### Cambiado
- Revisión completa de la UI: HUD anclado al rectángulo del vídeo y sin sticks
  duplicados, menú con un solo marco y columna compacta, ATERRIZAR YA entero a
  960×600, búsqueda de AJUSTES sin acentos, CONEXIÓN con la acción principal
  primero, REGISTRO/REPLAY/MANDO/VISIÓN/ASISTENTE más densos.
- Acento blanco absoluto y logo de cometa legible a 26 px.
- La versión del binario pasa a ser la de la release (era 0.1.0 por error).

### Arreglado
- La escalera de cabeceo ya no pisa la cinta de rumbo.
- En demo, el botón de armado muestra SEGURO/ARMADO en vez de «SIMULADO».
- Locks envenenados de la UI ya no tumban la app.
- `cargo test -p cometa-core --no-default-features` vuelve a compilar.

## [0.3.0] — 2026-12-08

### Añadido
- **Rebranding "Cometa"**: el nombre corto es Cometa a secas (sin RS). El paquete,
  el binario y la carpeta de datos `cometa-rs` se mantienen como alias de
  compatibilidad para no perder datos de campo ya guardados.
- **Arquitectura multi-drone**: nuevo trait `DroneDriver` en `crates/core/src/driver.rs`
  (capacidades opcionales: telemetría, sticks, comandos, vídeo, failsafes). El driver
  DJI Neo 1 (el único verificado en campo) vive ahora en `drivers/neo.rs`; los drivers
  Betaflight/MSP y MAVLink entran como stubs tipados para v0.3.1+.

## [0.2.0] — 2026-12-08

### Añadido
- **Gate de despegue por GPS (F1.9)**: exige ≥12 sats estables 10 s (configurable
  con steppers en AJUSTES; 6-11 avisa sin bloquear, <6 bloquea como siempre).
- **Perfiles de vuelo**: presets primer-vuelo/fauna/bosque + guardar como perfil
  custom (hasta 8) con aplicación en caliente.
- **Informe de vuelo**: `.md` automático al detener la sesión (duración, batería,
  alt/dist/vel máx, avistamientos, incidencias WARN+).
- **Banco de failsafes** (`--firefight`): 5 casos simulados contra el motor real,
  31 checks PASS/FAIL sin dron.
- **Decodificación por GPU**: D3D11VA en Windows con fallback automático a
  software; `--sw-decode` y `hw=d3d11va|sw` en el heartbeat para A/B en campo.
- **Datos en unidad extraíble**: REC/CSV/fotos/pcap/informes van a la primera
  unidad removible conectada con fallback local; override en ajustes.
- **REC HUD**: indicador ● parpadeante + cronómetro; tecla `R` alterna en caliente.
- **Navegación por teclado**: F1-F6 para las pestañas; ayuda contextual en la
  barra inferior; `R`/`K`/`H`/`M` sin ratón.
- **Backend BLE WinRT** en Windows: MTU real del GattSession (btleplug hardcodea
  20 y troceaba el frame de pairing — verificado en campo hasta vídeo).
  btleplug sigue en macOS/Linux.

### Corregido
- CCCD duplicado en Windows (0x80650080 al suscribir fff4).
- DRIVE_REMOVABLE (2, no 3) y raíz de unidad Windows tratada como sistema — los
  datos de vuelo ya van a la microSD.
- Colisión de mando por id bajo en sesión activa; chequeo de batería pisado en
  el merge del GPS gate.

## [0.1.0] — 2026-12-07

### Añadido
- Port completo de Cometa (ally-neo 1.7.2, Python) a Rust sin cambios funcionales.
- Motor de sesión con protocolo DUML/SWUDP/WLM 0x51 verificado byte a byte con
  capturas reales de un DJI Neo 1.
- UI egui/eframe con renderer glow, HUD de vuelo, 6 pestañas y replay de CSV.
- BLE QuickConnect GATT 0xFFF0 (btleplug), Wi-Fi oculto por netsh, mando
  XInput/gilrs.
- FAUNA: detección en vivo con ONNX (DirectML / CPU), avistamientos con foto +
  GPS + JSON y pestaña propia.
- HID de la Legion Go: aviso MANDO MUDO por interfaz de fabricante 0xFFA0.
- `cometa --usb`: credenciales Wi-Fi del dron por USB-C (DUML bulk, nusb).
- `cometa forest analizar`: análisis forestal offline (copas, NDVI/ExG,
  world files) verificado contra el original.

### Fuera de alcance (documentado)
- Instalador Inno Setup del original (el port es un `.exe` portable).
- Pipeline de DeepForest (Python): la entrada en Rust son predicciones JSON.
- Descarga de medios por HTTP: desactivada como en el original.
