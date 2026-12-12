<div align="center">

<img src="docs/img/banner-es.jpg" alt="Cometa, estación de tierra de código abierto para drones" width="100%">

**Vídeo en directo, instrumentos de vuelo y mando en una sola ventana.**

[**Descargar para Windows**](https://github.com/josete734/cometa/releases/latest) · [Web](https://josete734.github.io/cometa/es/) · [Compatibilidad](#compatibilidad-de-drones) · [English](README.md)

</div>

Cometa es una estación de tierra de código abierto para PC con Windows y consolas portátiles como la Lenovo Legion Go. Reúne vídeo, telemetría, controles y registro de vuelo. Su arquitectura de drivers en Rust está pensada para varios ecosistemas de drones. La tabla indica qué conexiones están disponibles hoy.

<img src="docs/img/demo-poster.jpg" alt="Cabina simulada de Cometa sobre una vista aérea de una cresta caliza" width="100%">

_Cabina, Ajustes y Replay en la versión en desarrollo. La demo usa telemetría simulada e imagen aérea generada con IA. [Ver el vídeo](https://josete734.github.io/cometa/es/#flight-deck) · [WebP animado](docs/img/demo.webp)._

## Compatibilidad de drones

| Dron o ecosistema | Estado en la app de Windows | Pruebas |
|---|---|---|
| **DJI Neo (primera generación)** | **Compatible y probado con hardware** | Conexión Bluetooth/Wi-Fi, vídeo en directo, telemetría, fotos y grabación comprobados en tierra. Los failsafes siguen pendientes de validar en vuelo. |
| **FPV con Betaflight (MSP)**, incluidos modelos BETAFPV con ese firmware | **En desarrollo** | Driver probado con una controladora simulada. La app aún no conecta por MSP y faltan pruebas por modelo. |
| **MAVLink (ArduPilot / PX4)** | **En desarrollo** | Driver probado con un vehículo simulado. La app aún no conecta por MAVLink. |
| **ExpressLRS (CRSF)** | **Conexión serie experimental** | Probada con un módulo simulado. Falta validar con hardware. |

[Consulta la guía de compatibilidad](docs/DRIVERS.md#estado-de-un-vistazo) para ver ejemplos de modelos, entradas de vídeo y alcance de las pruebas.

## La cabina

- **Vídeo en directo y HUD.** Rumbo, actitud, altitud, velocidad, GPS y batería sobre la imagen. Cometa decodifica vídeo HEVC compatible en la GPU y puede usar la CPU como alternativa.
- **Cámara y registro.** Guarda vídeo, fotos y telemetría CSV cuando el driver lo admite. Replay dibuja gráficas de altitud, batería y calidad del enlace.
- **Arranque en SEGURO.** Cometa se abre en modo solo vídeo. El banco `--firefight` comprueba la lógica de los failsafes sin dron. Lee la [guía de seguridad](docs/primer-vuelo.md) antes de conectar hardware.
- **Detección local.** Visión ejecuta modelos ONNX sobre el vídeo. Es experimental y se activa después de instalar los modelos por separado.

## Instalar o probar la demo

1. Descarga `cometa.exe` y `cometa.exe.sha256` de la [última versión](https://github.com/josete734/cometa/releases/latest).
2. Comprueba el SHA-256 y copia las DLL de FFmpeg junto al ejecutable. La [guía de instalación](docs/instalar.md) indica qué versión usar.
3. Ejecuta `cometa.exe --demo` para abrir una sesión simulada sin dron ni conexión Bluetooth.

En **Ajustes** (F6), abre **Actualizaciones** para buscar versiones de Windows o **Acerca de** para consultar la versión y el diagnóstico. En la [nueva interfaz](docs/uso.md), ambas opciones están en **Sistema**.

## Documentación

| Guía | Contenido |
|---|---|
| [Instalación](docs/instalar.md) | Puesta en marcha, DLL, verificación y actualizaciones |
| [Compatibilidad y drivers](docs/DRIVERS.md) | Hardware probado, integraciones y enlaces experimentales |
| [Primer vuelo y seguridad](docs/primer-vuelo.md) | SEGURO, comprobaciones y banco de failsafes |
| [Uso](docs/uso.md) | Cabina, atajos, mando y ajustes |
| [Visión](docs/vision.md) · [Registro de modelos](docs/MODELO-REGISTRO.md) | Detección, avistamientos y modelos ONNX |
| [Arquitectura](docs/arquitectura.md) · [SITL](docs/SITL.md) | Crates, drivers y pruebas simuladas |
| [Preguntas frecuentes](docs/FAQ.md) | Diagnóstico de problemas comunes |
| [Contribuir](CONTRIBUTING.md#en-castellano) · [Seguridad](SECURITY.md#en-castellano) | Aportaciones y avisos de seguridad |
| [Novedades](CHANGELOG.md) · [Licencias](THIRD-PARTY.md) | Historial de cambios y licencias de terceros |

[GPL-3.0-only](LICENSE). Los pesos de los modelos llevan su propia licencia. Consulta su origen en el [registro de modelos](docs/MODELO-REGISTRO.md).
