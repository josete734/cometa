<div align="center">

[English](README.md) · **Castellano** · [Català](README.ca.md)

<img src="crates/cometa/assets/grafito/Icono.svg" width="72" height="72" alt="">

# Cometa

**Estación de tierra de código abierto para drones, en Windows y Mac con Apple Silicon.**

[**Descargar para Windows**](https://github.com/josete734/cometa/releases/download/v2.4.1/Cometa-Setup-x64.exe) · [**Mac · Apple Silicon**](https://github.com/josete734/cometa/releases/download/v2.4.1/Cometa-macOS-arm64.zip) · [Manual](https://josete734.github.io/cometa/es/manual/) · [Pruébala sin dron](#pruébala-sin-dron) · [Compatibilidad](#compatibilidad-de-drones)

</div>

![La cabina en el simulador: acciones de vuelo a la izquierda, cámara a la derecha, lecturas abajo y un minimapa](docs/img/app/cockpit-es.webp)

Cometa enseña en una pantalla el vídeo del dron y su telemetría (altura, velocidad, batería y posición), graba el vuelo y te deja repasarlo después. Se maneja con teclado, con mando o con una Legion Go, usa el idioma de tu equipo (hay siete) y no pide cuenta.

**Cometa 2.4.1.** En el DJI Neo, el teclado y el mando tienen prioridad sobre los mensajes periódicos de la cámara. Si se llena la cola de envío, suelta las teclas de vuelo y vuelve a pulsarlas cuando se recupere el enlace. Probado con un receptor simulado.

**Cometa 2.4.0.** Vuela en tres paisajes nuevos sin conexión. Abre **Autopilot** (F10), traza una ruta en uno de los cuatro interiores, ajusta la altura de cada punto y repasa en 3D el paso más estrecho.

**Novedades de la 2.3.0.** Un simulador con peso, viento y choques. Pulsa **F9** y estás a tres metros sobre un campo con el que puedes chocar: el Neo se inclina, deriva y necesita sitio para frenar, el Meteor75 lleva cuatro motores propios, y hay retos, un taller para volar bajo techo y una vista desde tierra. [Todos los cambios](CHANGELOG.md#230--2026-12-26).

## Pruébala sin dron

1. Instala la [versión para Windows](https://github.com/josete734/cometa/releases/download/v2.4.1/Cometa-Setup-x64.exe) o, en un **Mac con Apple Silicon y macOS 14 o posterior**, descomprime el [ZIP para Mac](https://github.com/josete734/cometa/releases/download/v2.4.1/Cometa-macOS-arm64.zip) y arrastra `Cometa.app` a **Aplicaciones**. [Guía de instalación](docs/instalar.md).
2. Abre Cometa. En **Conexión**, elige **Simulador** y pulsa **Volar**. Funciona sin Internet.
3. Pilota con **WASD** y las flechas, o con un mando. **F8** pasa al visor a pantalla completa, **C** enseña el dron desde tierra, **Esc** pone la pausa y abre los retos, y **F9** sale del simulador.

## Qué puedes hacer

- **Volar** con vídeo, telemetría, fotos y grabación. [Controles y ajustes](docs/uso.md).
- **Repasar vuelos.** Vídeo, mapa, gráficas, sucesos y fotos van con el mismo reloj. [Revisar y exportar](docs/flight-review.md).
- **Mapas.** Explorar, descargar para usar sin conexión, planificar una ruta, comparar dos capas y mirar el bosque. [Guía de mapas](docs/mapas.md).
- **Visión.** Modelos ONNX en tu equipo para detectar fauna, personas o humo. Es experimental. [Guía de visión](docs/vision.md).
- **Entrenar.** Practica Sígueme, Vigilar, Buscar y el vuelo manual en [Autopilot](docs/autopilot.md). La versión en desarrollo añade órbitas y un laboratorio para repetir rachas, retrasos y pérdidas de referencia. Ensaya con el [Meteor75 simulado sobre calles guardadas](docs/mapas.md#meteor75-en-una-calle-guardada) y [compara su respuesta con un registro Blackbox local](docs/banco-usb.md#comparar-registros-sin-placa).
- **Preguntar, emitir y compartir.** Asistente, voz, emisión RTMP local y un panel web de solo lectura. [Emisión](docs/EMISION.md) · [Panel web](docs/PANEL-WEB.md).

![Un vuelo abierto para repasarlo, con su recorrido en el mapa, sus lecturas y sus gráficas en el mismo instante](docs/img/app/flight-es.webp)

Para probar el repaso, [descarga el registro de ejemplo](docs/examples/oaks.csv?raw=true), abre **Vuelos** y pulsa **Abrir CSV…** En **Qué se dibuja**, elige **Enlace** y busca el pico del minuto 3:14.

![Foto aérea y topográfico del mismo sitio, separados por una cortina que se arrastra](docs/img/app/compare-es.webp)

## Película

[![Una persona con chaqueta roja, de pie sobre una roca y con los brazos en alto, ante un valle de montaña con bruma](docs/film/cometa-contact.webp)](docs/film/README.md)

**Contact**: 60 segundos, en inglés. Un equipo busca a una senderista perdida mientras otro revisa un tejado dañado. Las dos misiones son ficción, montada con imágenes de archivo. Cometa no voló los drones de la película, y las pantallas de Cometa que se ven son de la versión 2.2.0.

[Descargar la película](docs/film/cometa-contact.mp4?raw=true) (MP4, 18 MB) · [Qué es real, créditos y diálogos](docs/film/README.md) (en inglés)

## Compatibilidad de drones

La versión 2.3.0 no se ha volado. Se ha probado en una Legion Go y en un Mac mini M1, con un DJI Neo simulado. El simulador sirve para practicar: nadie lo ha comparado con un Neo o un Meteor75 de verdad. El botón de la gráfica solo se ha probado con una gráfica AMD. MAVLink, la emisión y el banco USB solo se han comprobado con equipos simulados. Faltan por probar un mando físico y la pantalla táctil. Las pruebas con equipos reales de la tabla son de versiones anteriores.

| Equipo o enlace | Qué se ha probado |
| --- | --- |
| **DJI Neo** (primera generación) | Con el dron real en tierra: emparejamiento, Wi-Fi, vídeo, telemetría, fotos y grabación. Falta validar la respuesta ante fallos en vuelo. |
| **[Betaflight](https://betaflight.com/)** (MSP), incluidas las controladoras BETAFPV compatibles | Desde la 2.3.2, el [banco USB](docs/banco-usb.md) mide el nivel al conectar. Calibrar requiere dos confirmaciones y una `BETAFPVG473` con Betaflight 4.5.3 y MSP v2. Probado solo en simulación. No se pilota por MSP. |
| **MAVLink** (ArduPilot / PX4) y DroneBridge | Telemetría, control y subida de misión por UDP, experimentales. Volado en simulación con ArduCopter 4.7.3 y con PX4 1.17 y 1.18. La valla no se sube. Sin validar en vuelo. |
| **ExpressLRS** (CRSF) | Enlace serie experimental. Probado en banco sin hélices el 2026-12-18 con un Micro TX 1 W de BetaFPV por USB y un Meteor75 Pro P1 (enlace, telemetría y armado). Sin validar en vuelo. |

Cometa es independiente de Betaflight. [Aviso de marca](THIRD-PARTY.md#betaflight).

Antes de conectar un equipo, lee el [estado de cada conexión](docs/DRIVERS.md#estado-de-un-vistazo) y las [comprobaciones previas](docs/primer-vuelo.md).

## Documentación

- [Instalación y actualizaciones](docs/instalar.md) · [Controles y ajustes](docs/uso.md) · [Preguntas frecuentes](docs/FAQ.md) · [Web](https://josete734.github.io/cometa/es/)
- [Mapas](docs/mapas.md) · [Autopilot](docs/autopilot.md) · [Guía de campo](docs/field-preview.md) · [Modelos](docs/MODELOS.md) · [Voz](docs/VOZ.md) · [Registro](docs/LOGS.md) · [ADS-B](docs/ADSB.md) · [ENAIRE](docs/ENAIRE.md)
- [Arquitectura](docs/arquitectura.md) · [Contribuir](CONTRIBUTING.md#en-castellano) · [Seguridad](SECURITY.md#en-castellano) · [Cambios](CHANGELOG.md)

## Compilar desde el código fuente

Instala Rust, Clang y las bibliotecas de desarrollo de FFmpeg ([preparación](CONTRIBUTING.md#preparar-el-entorno)) y ejecuta desde la raíz del repositorio:

```sh
cargo test --workspace --locked
cargo run --release --locked -p cometa -- --demo
```

En un Mac también puedes [compilar la aplicación](docs/macos.md#compilar-desde-el-código-fuente).

[GPL-3.0-only](LICENSE) · [Créditos de terceros y licencias de los modelos](THIRD-PARTY.md)

*El simulador usa ortofotos PNOA y el relieve MDT05. IGN/CNIG · [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) a través de [scne.es](https://www.scne.es/).*
