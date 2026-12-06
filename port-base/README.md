# ally-neo

La app se llama **Cometa** (el paquete, el `.exe` y las carpetas de datos siguen como `ally-neo`).

Controlador y visor **1080p 30 fps HEVC** para el **DJI Neo 1** desde la **Lenovo Legion Go (Windows 11)** o **macOS**, sin DJI Fly y sin Android.

## Interfaz 1.7.0

Rediseño Geist: hoja lateral de siete páginas con una columna, foco del D-pad, franja de avisos fija con **MARCAR**, avistamientos con foto y GPS, tarjeta de conexión con checklist, confirmaciones en vuelo y **ATERRIZAR YA** con 1 s en `F` o `Vista`. `--demo` sigue disponible.

**1.7.1:** la app se dibuja a la resolución real de la pantalla (antes Windows la estiraba al 150 % y se veía borrosa) y avisa cuando el mando está conectado pero sus sticks no llegan («MANDO MUDO», MENÚ → MANDO).

**1.7.2:** si el dron arranca en frío (enlace en SDR, sin vídeo ni telemetría), Cometa intenta pedirle ella misma el servicio Wi-Fi en vez de exigir pasar antes por DJI Fly. Es **experimental**: sale del análisis del SDK y aún no se ha probado con el dron; si no funciona, la guía de 5 pasos sigue valiendo. Además: el registro ya no puede volcar el número de serie, el aviso de avistamiento sale una vez y solo dice «GPS» si lo hay, y el modelo de YOLO se carga al abrir la app.

## Qué hace

1. **BLE QuickConnect (`bleak`, GATT `0xFFF0`)**: empareja el PC con identidad persistente (`"DJI FLY"`), guía la confirmación con el botón físico del Neo (`0x07/0x45` → `00 02` → `0x07/0x46` ACK), y extrae BSSID, SSID y PSK automáticamente (guardándolos en la carpeta de datos).
2. **Wi-Fi oculto en Windows 11 (`netsh wlan`)**: crea el perfil XML con `<nonBroadcast>true</nonBroadcast>`, pausa temporalmente las otras Wi-Fi automáticas para que Windows no abandone el AP del dron por «sin internet», y las restaura siempre al cerrar.
3. **SWUDP + WLM `0x51` real (`192.168.2.1:9003`)**: motor portado de la sesión verificada en vivo en tu DJI Neo 1 (`josete734/console@cab0abb`): `HELLO`, 8 tramas `INIT`, lectura del serial real de 20 B, enganche `0x51/0x02+06+08+13`, arranque de cámara (`CAM_B5` + `D8/E8/EB`, nunca `0x02/0xB3`), ACK downlink `0x04` a 30 Hz y `SO_RCVBUF = 16 MB`.
4. **Vídeo HEVC en vivo (PyAV)**: reensamblado del layout real del Neo (`body[8]` / `body[10:12]`), sincronización en primer VPS, filtro de NALs SEI (`39/40`) y decodificación `hevc` con `flags2=+showall` en hilo dedicado.
5. **Controles XInput Modo 2 + seguridad**:
   - **Stick izquierdo**: Throttle (subir/bajar) + Yaw (girar).
   - **Stick derecho**: Pitch (adelante/atrás) + Roll (izq/der).
   - **LT / RT** o **LB / RB**: inclinación de cámara (gimbal `0x04/0x01`).
   - **Y / tecla `T`**: despegue (`AUTO_FLY`, bloqueado en SEGURO y hasta confirmar
     250 ms de sticks neutros al armar).
   - **B / tecla `L`**: **aterrizaje seguro** por `throttle = 364` sostenido (cancelable al subir throttle; en Neo 1 `AUTO_LANDING` no desciende). En SEGURO solo funciona si el OSD dice motores en marcha.
   - **Vista / tecla `F` (1 s)**: force-land + descenso, **no probado en vuelo**. En SEGURO, igual que `L`.
   - **D-pad**: ↑ YOLO · → AVISTAMIENTOS · ↓ aceptar · ← MARCAR.
   - **Start / `Tab`**: alterna ganancia Normal (60 %) ↔ Sport (100 %).
   - **Teclado fallback**: `WASD` (throttle/yaw) + flechas (pitch/roll) + `Q/E` (gimbal).
   - **Interbloqueo de neutral**: al desarmar SEGURO o iniciar sesión armada, los sticks
     deben estar centrados y los botones sueltos durante 250 ms antes de aceptar mandos.
6. **HUD de vuelo sobre el vídeo** (MENÚ con `M`/`F2`; HUD con `H`):
   - **Horizonte artificial** (pitch/roll), **cinta de rumbo** (N/E/S/O) y **tarjeta de batería**
     (%, voltios, barra; parpadeo rojo al bajar de 15 %).
   - **Tarjetas de telemetría**: altitud, velocidad km/h, V/S, distancia a home, tiempo de vuelo y satélites.
   - **Indicadores de sticks** (izq/der) y **chips** (enlace, GPS, modo de vuelo, ganancia
     NORMAL/SPORT y SEGURO/ARMADO).
   - **Checklist de prevuelo en vivo** cuando no hay enlace (BLE → Wi-Fi → UDP → WLM → vídeo).
   - **Avisos**: batería baja, enlace perdido, `start_fail_reason`, SEGURO con motores en marcha.
7. **Log en vivo (F1)**: BLE, netsh, UDP, WLM, vídeo, FC y heartbeat cada 5 s, con filtros por
   nivel, Copiar, Guardar (`diagnostico-*.txt`), Abrir carpeta y Limpiar. Se abre solo al primer
   error. En disco: `ally-neo.log` (fecha + ms) y `crash.log` en la carpeta de datos.
8. **Controles y robustez**: reintento de despegue, reintento de enlace (×3), socket fijado a
   `192.168.2.x`, pantalla despierta, keyframe automático, **REC en caliente** (`R`), ganancia
   con slider, **pantalla completa** (F11), **pitido + vibración** del mando al despegar/aterrizar.
9. **`--demo`**: abre el HUD con una sesión simulada para revisar la interfaz sin dron
   (ni Wi-Fi ni Bluetooth).
10. **Foto (PNG)** del frame actual, **MARCAR (←)** del avistamiento con foto, GPS y altura, **RTH con confirmación** (solo con home point), **gimbal absoluto** por slider, **telemetría CSV a 5 Hz**, **failsafe de descenso** al perder el enlace > 8 s y **render rápido** (nearest) para ahorrar CPU.
11. **Descarga de medios**: desactivada en la interfaz (el Neo 1 rechaza `0x00/0x26` con `d6`;
    hace falta una captura de DJI Fly descargando medios para implementar el protocolo correcto).
12. **Seguridad configurable**: auto-aterrizaje por batería (umbral), geocerca de
    altura/distancia con aviso y descenso opcional al 120%.
13. **Perfiles de mando persistentes** (`settings.json`): expo, Modo 1/2 e invertir
    cada eje, aplicados en caliente.
14. **Replay CSV**: gráficas de altitud, batería y enlace del vuelo grabado.

## Instalación (Windows 10/11)

1. Ejecuta `ally-neo-setup-<versión>.exe` (asistente en español, sin permisos de administrador).
2. Antes de instalar, comprueba el sha256 del **instalador** con
   `Get-FileHash .\ally-neo-setup-<versión>.exe -Algorithm SHA256` frente al anotado en
   [`docs/auditoria-y-mejoras.md`](docs/auditoria-y-mejoras.md).
3. Abre **Cometa** desde el menú Inicio o el escritorio: busca el Neo por Bluetooth
   y arranca en **SEGURO** (vídeo y telemetría, sin mandos) hasta que lo toques para armar.
   Solo se abre una Cometa a la vez; si una se cuelga, ciérrala en el Administrador de tareas
   (`ally-neo.exe`): mientras siga abierta, el instalador no continúa.
4. Las versiones nuevas se instalan encima; se desinstala desde *Configuración → Aplicaciones*.

| Qué | Dónde |
|---|---|
| Programa | `%LOCALAPPDATA%\Programs\ally-neo` |
| Log, credenciales del dron y ajustes | `%LOCALAPPDATA%\ally-neo` |
| Fotos, vídeos, CSV y diagnósticos | `Documentos\ally-neo` (menú Inicio → *Carpeta de vuelos*) |

Los datos de la v0.x (`%USERPROFILE%\.ally-neo`) se migran solos al primer arranque.
Desinstalar no borra tus datos. Opciones de línea de comandos: `ally-neo.exe --help`.

## Conexión y estados (v1.5.0)

La pantalla principal tiene una sola acción: **CONECTAR** (BLE automático). Las rutas
manuales (Wi-Fi + UDP, Solo UDP) están en **AVANZADO** / MENÚ → CONEXIÓN.

| Estado | Significado |
|---|---|
| SIN ENLACE | Sin sesión. Pulsa CONECTAR. |
| CONECTANDO | BLE / Wi-Fi / UDP en curso. |
| DRON NO LISTO | Hay transporte pero faltan el modo de enlace Wi-Fi o el OSD. A los 6 s ofrece recuperación. |
| CONTROL LISTO | Telemetría recibida; esperando vídeo. |
| EN VIVO | Vídeo + telemetría activos. |
| ENLACE PERDIDO | >4 s sin datos; sticks a neutro. |

**Arranque en frío:** si el Neo recién encendido no entrega datos, Cometa muestra a los
6 s una guía de recuperación (DJI Fly en el móvil → salir → apagar Wi-Fi/BT del móvil →
REINTENTAR BLUETOOTH en la Legion). Si el fallo es `No se obtuvo IP`, la receta es otra
(SOLO UDP). Ver [`docs/checklist-campo.md`](docs/checklist-campo.md) §1 bis.

**Interbloqueo de neutral:** al desarmar SEGURO, y desde la 1.5.1 también cuando el mando
reaparece, o entra otro mando XInput, con Cometa armada, los sticks deben estar centrados y los botones sueltos durante
250 ms antes de aceptar mandos; hasta entonces salen sticks a neutro. Mientras tanto, el HUD dice qué
soltar o centrar (por ejemplo, «SUELTA A — 0,25 s en neutro para activar los controles»).

## Compilar el instalador (desde el Mac)

```bash
packaging/build.sh   # ruff + pytest -> PyInstaller (Wine) -> selftest -> Inno Setup
# -> dist/ally-neo-setup-<versión>.exe
```

Usa el entorno Wine de `../.build-win` (Python 3.13 + PyInstaller + Inno Setup 6.7.4).
La versión sale de `src/ally_neo/__init__.py`. Bajo Wine, el instalador de Python 3.13 se cuelga
al instalar `core.msi`; `C:\Python313` se monta extrayendo `core`, `exe`, `lib` y `tcltk.msi`
(caché del instalador) con `msiexec /a … TARGETDIR=C:\Python313 /qn`, después
`python -m ensurepip` y las versiones exactas de
[`packaging/requirements-win.txt`](packaging/requirements-win.txt) con `pip install --no-index`. `build-legion-go.ps1` está obsoleto: a la Legion
se lleva el instalador.

## Protocolo y auditoría

Referencia técnica completa (BLE, Wi-Fi, SWUDP, DUML, WLM `0x51`, HEVC, QuickTransfer HTTP, USB-C, RC-N3/O4 y seguridad): [`docs/protocolos-dji-neo.md`](docs/protocolos-dji-neo.md).

- **Checklist de campo (paso a paso y tabla de errores):** [`docs/checklist-campo.md`](docs/checklist-campo.md).
- **Investigación externa (repos, foros, CVE) y qué se adoptó:** [`docs/investigacion-dji-neo.md`](docs/investigacion-dji-neo.md).

## Tests

```bash
cd ally-neo
.venv/bin/python -m pytest -v
```

> **⚠️ Firmware:** no actualices el DJI Neo por encima de `01.00.0400` sin OK de José (CVE-2026-77812 /
> CVE-2026-78306: la vía BLE que usa Cometa). En esas versiones también está CVE-2026-78251, un FTP del
> dron con credenciales fijas: no se usa. Detalle en [`docs/protocolos-dji-neo.md`](docs/protocolos-dji-neo.md) §1.
