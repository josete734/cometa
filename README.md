<div align="center">

<img src="docs/img/banner.jpg" alt="Cometa: pilota un DJI Neo desde tu PC, con vídeo 1080p30, HUD de vuelo y failsafes" width="100%">

<br>

**Vídeo, mando y telemetría en una sola ventana. Arranca siempre en SEGURO (salvo `--demo`).**

[![Licencia GPL-3.0](https://img.shields.io/badge/licencia-GPL--3.0-blue)](LICENSE)
[![Última release](https://img.shields.io/github/v/release/josete734/cometa?color=4ade80)](https://github.com/josete734/cometa/releases/latest)
![Plataforma](https://img.shields.io/badge/plataforma-Windows-0078D6)
![Tests](https://img.shields.io/badge/tests-380%2B-brightgreen)
![Rust](https://img.shields.io/badge/Rust-stable-orange)

[**Descargar**](https://github.com/josete734/cometa/releases/latest) · [Web](https://josete734.github.io/cometa/) · [Primer vuelo](docs/primer-vuelo.md) · [Novedades](CHANGELOG.md)

<br>

<img src="docs/img/demo.webp" alt="Demo de Cometa: HUD de vuelo sobre vídeo aéreo, con cinta de rumbo, horizonte y telemetría en directo" width="100%">

<sub>Modo <code>--demo</code> con un vídeo aéreo de ejemplo generado con IA. Sin dron, la app simula la telemetría.</sub>

</div>

## Qué es

Cometa es una aplicación de escritorio escrita en Rust (interfaz egui) que une en una pantalla el vídeo HEVC del dron, el mando XInput, la telemetría y el registro del vuelo. Está pensada para una consola portátil como la Legion Go: arranca a pantalla completa en Windows, con raíles de vuelo y cámara a los lados del vídeo y una barra de estado arriba.

Hoy se conecta a un **DJI Neo** por Bluetooth y Wi-Fi (vídeo, telemetría, REC y FOTO verificados con el dron en el suelo; el vuelo libre aún no está validado). Graba el flujo HEVC y lo remuxa a MP4 al parar, hace fotos, guarda telemetría en CSV y escribe un informe de vuelo. Incluye un banco de failsafes (`--firefight`) que ejecuta el motor real sin dron. Es un port a Rust de la app Python original, con licencia GPL-3.0.

## Qué trae

<table>
<tr>
<td width="50%" valign="top">
<img src="docs/img/hud.jpg" alt="Pantalla de vuelo con vídeo, cinta de rumbo, horizonte y franja de telemetría" width="100%"><br>
<b>HUD de vuelo.</b> Cinta de rumbo, horizonte, altitud, velocidad, distancia, GPS y batería. Raíl izquierdo VUELO, raíl derecho CÁMARA (FOTO, REC, gimbal).
</td>
<td width="50%" valign="top">
<img src="docs/img/vision.jpg" alt="VISIÓN marcando dos ciervos con cajas sobre el vídeo aéreo" width="100%"><br>
<b>VISIÓN (experimental).</b> Detección ONNX apagada por defecto. Informa, nunca toca el vuelo. Los modelos no vienen en la release. <i>Captura: demo con detector simulado sobre una imagen generada con IA.</i>
</td>
</tr>
<tr>
<td valign="top">
<img src="docs/img/conexion.jpg" alt="Pestaña CONEXIÓN con selector de marca y botón de conexión por Bluetooth" width="100%"><br>
<b>CONEXIÓN.</b> Bluetooth en un toque para el DJI Neo, conexión manual por Wi-Fi y UDP, y enlace ELRS (CRSF) por puerto serie.
</td>
<td valign="top">
<img src="docs/img/ajustes.jpg" alt="Pestaña AJUSTES con buscador y grupos de seguridad, sticks y vídeo" width="100%"><br>
<b>AJUSTES.</b> Buscador, perfiles de vuelo, curva de sticks, geocerca, batería, GPS de despegue y grabación.
</td>
</tr>
<tr>
<td valign="top">
<img src="docs/img/registro.jpg" alt="Pestaña REGISTRO con los eventos del vuelo" width="100%"><br>
<b>REGISTRO.</b> Eventos del vuelo en pantalla.
</td>
<td valign="top">
<img src="docs/img/replay.jpg" alt="Pestaña REPLAY con gráficas de altitud, batería y enlace" width="100%"><br>
<b>REPLAY.</b> Gráficas de altitud, batería y enlace desde el CSV de telemetría, más la lista de vuelos guardados. No reproduce vídeo.
</td>
</tr>
</table>

Teclas: **F1** Conexión, **F2** Visión, **F3** Registro, **F4** Replay, **F5** Mando, **F6** Ajustes, **F7** Asistente. **T** despega, **L** aterriza, **F** (1 s) aterriza ya, **R** graba, **P** foto, **K** pide keyframe, **Tab** alterna SPORT/NORMAL, **F11** pantalla completa, **H** oculta o muestra el HUD, **M** abre el menú. Detalle en [docs/uso.md](docs/uso.md).

## Descargar

1. Baja `cometa.exe` y `cometa.exe.sha256` de la [última release](https://github.com/josete734/cometa/releases/latest).
2. Coloca el exe junto a las DLL de FFmpeg (y, si quieres VISIÓN, `onnxruntime.dll`, `DirectML.dll` y los modelos). La release solo contiene el exe: las DLL y los modelos no van incluidos. Guía en [docs/instalar.md](docs/instalar.md).
3. Ejecútalo. Sin dron, `cometa.exe --demo` abre una sesión simulada.

El exe no está firmado: Windows SmartScreen avisará. Desde AJUSTES, BUSCAR y ACTUALIZAR descargan la versión nueva y comprueban su SHA-256; solo cambia el exe, no las DLL.

## Seguridad primero

- **Cometa siempre arranca en SEGURO**: no se envían sticks al dron y DESPEGAR se rechaza. No se recuerda entre sesiones. Solo `--demo` arranca sin SEGURO.
- Al quitar SEGURO o conectar un mando, los controles esperan 0,25 s con botones sueltos y sticks centrados antes de activarse.
- El despegue exige enlace, batería sobre el límite, GPS estable (por defecto 12 satélites durante 10 s). Sin GPS, la pantalla pide confirmación en cada despegue; el botón Y del mando nunca despega sin GPS.
- Con el enlace caído más de 4 s los sticks van a neutro; pasados 8 s sin datos se intenta un descenso automático por gas mínimo (DJI Neo, con motores en marcha; probado solo en banco simulado), cancelable subiendo el gas. El HUD avisa de que el dron aplicará su propia acción (sin verificar).
- Los failsafes se han probado en el banco simulado, no en vuelo libre.

Lee [docs/primer-vuelo.md](docs/primer-vuelo.md) antes de despegar.

## Estado honesto

| Capacidad | Estado |
|---|---|
| DJI Neo: conexión, vídeo, telemetría, REC, FOTO, CSV, informe | Verificado en campo con el dron en el suelo |
| Vuelo libre | **Aún no validado** |
| Failsafes (enlace, batería, geocerca, mando) | Probados solo en banco simulado (`--firefight`) |
| ATERRIZAR YA (mantener 1 s) | Implementado, **no probado en vuelo** |
| Arranque en frío con conmutación Wi-Fi | Implementado, sin probar con el dron |
| ELRS / CRSF | Implementado, **sin verificar con hardware real**; el botón SEGURO no actúa sobre una sesión ELRS ya abierta |
| VISIÓN (ONNX) | Experimental, apagada por defecto; los modelos no se distribuyen |
| Capturadora HDMI (vídeo externo) | Funciona con HUD, VISIÓN y FOTO; REC no graba ese vídeo |
| ASISTENTE (chat LLM) | Solo informa, no vuela. Con OpenAI, Anthropic, QDiv0 o NaN envía telemetría a un tercero; solo Ollama es local (por defecto) |
| Betaflight (MSP) y MAVLink | Drivers en el código, **no conectables desde la app** ("próximamente") |
| macOS y Linux | Se compila y abre en modo demo en macOS; Linux sin verificar; sin releases. Wi-Fi automático solo en Windows (parcial en macOS) |

## Documentación

| Documento | Contenido |
|---|---|
| [docs/instalar.md](docs/instalar.md) | Instalación, DLL y actualización |
| [docs/primer-vuelo.md](docs/primer-vuelo.md) | Lista de comprobación antes de volar |
| [docs/uso.md](docs/uso.md) | Pestañas, atajos, mando y ajustes |
| [docs/vision.md](docs/vision.md) | Detección, modos y avistamientos |
| [docs/MODELO-REGISTRO.md](docs/MODELO-REGISTRO.md) | Registro de modelos |
| [docs/DRIVERS.md](docs/DRIVERS.md) | Drivers: Neo, ELRS, Betaflight, MAVLink |
| [docs/SITL.md](docs/SITL.md) | Pruebas con simulador |
| [docs/arquitectura.md](docs/arquitectura.md) | Crates, hilos y protocolos |
| [docs/FAQ.md](docs/FAQ.md) | Preguntas frecuentes |
| [CONTRIBUTING.md](CONTRIBUTING.md) · [SECURITY.md](SECURITY.md) | Contribuir y reportar fallos de seguridad |
| [CHANGELOG.md](CHANGELOG.md) · [THIRD-PARTY.md](THIRD-PARTY.md) | Novedades y licencias de terceros |

Algunos de estos documentos pueden ir por detrás del código; si algo no cuadra, manda el código y el [CHANGELOG](CHANGELOG.md).

## Compilar

Necesitas Rust estable y las librerías de desarrollo de FFmpeg (en Windows, la build `win64-gpl-shared` de BtbN y LLVM para `bindgen`).

```sh
cargo build --release          # con FFmpeg
cargo test --workspace
./target/release/cometa --demo # sesión simulada, sin dron
```

`scripts/verify.sh` encadena formato, clippy, tests, build y selftest. El exe de release es de subsistema GUI: `--version` y `--selftest` solo escriben en consola si rediriges la salida.

Configuración y claves viven en `%LOCALAPPDATA%\cometa-rs` (`~/.cometa-rs` en macOS y Linux). Los vuelos (vídeo, fotos, CSV, informes) van a `Documentos\cometa-rs`, o a `<unidad extraíble>\cometa` si hay una conectada. Ese nombre es heredado; el producto se llama Cometa.

## Licencia

[GPL-3.0-only](LICENSE). Fuentes Geist bajo OFL 1.1. Los pesos de los modelos llevan su propia licencia y no se incluyen. Detalle en [THIRD-PARTY.md](THIRD-PARTY.md).

## In English

Cometa is a Rust desktop ground-control app (egui) that puts live HEVC video, gamepad control, telemetry and flight logging in one window, aimed at handhelds such as the Legion Go. It flies the DJI Neo over Bluetooth and Wi-Fi, always starts in SEGURO (safe mode: no sticks sent), and ships a failsafe bench (`--firefight`). Free flight is not yet validated; ELRS/CRSF is untested on real hardware; Betaflight and MAVLink drivers exist but are not connectable from the UI. Windows is the only released platform; `cometa.exe --demo` runs a simulated session. See the [latest release](https://github.com/josete734/cometa/releases/latest). GPL-3.0.
