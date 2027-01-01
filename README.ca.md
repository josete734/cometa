<div align="center">

[English](README.md) · [Castellano](README.es.md) · **Català**

<img src="crates/cometa/assets/grafito/Icono.svg" width="72" height="72" alt="">

# Cometa

**Estació de terra de codi obert per a drons, a Windows i a Mac amb Apple Silicon.**

[**Baixa’l per a Windows**](https://github.com/josete734/cometa/releases/download/v2.4.1/Cometa-Setup-x64.exe) · [**Mac · Apple Silicon**](https://github.com/josete734/cometa/releases/download/v2.4.1/Cometa-macOS-arm64.zip) · [Manual](https://josete734.github.io/cometa/es/manual/) · [Prova’l sense dron](#proval-sense-dron) · [Compatibilitat](#compatibilitat-dels-drons)

</div>

![La cabina al simulador: accions de vol a l’esquerra, càmera a la dreta, lectures a baix i un minimapa](docs/img/app/cockpit-ca.webp)

El Cometa mostra en una pantalla el vídeo del dron i la seva telemetria (altura, velocitat, bateria i posició), grava el vol i te’l deixa repassar després. Es fa anar amb teclat, amb comandament o amb una Legion Go, fa servir l’idioma del teu equip (n’hi ha set) i no demana cap compte.

**Cometa 2.4.1.** Al DJI Neo, el teclat i el comandament tenen prioritat sobre els missatges periòdics de la càmera. Si s’omple la cua d’enviament, deixa anar les tecles de vol i torna-les a prémer quan es recuperi l’enllaç. Provat amb un receptor simulat.

**Cometa 2.4.0.** Vola en tres paisatges nous sense connexió. Obre **Autopilot** (F10), traça una ruta en un dels quatre interiors, ajusta l’altura de cada punt i repassa en 3D el pas més estret.

**Novetats de la 2.3.0.** Un simulador amb pes, vent i xocs. Prem **F9** i ets a tres metres sobre un camp amb què pots xocar: el Neo s’inclina, deriva i necessita espai per frenar, el Meteor75 porta quatre motors propis, i hi ha reptes, un taller per volar sota sostre i una vista des de terra. [Tots els canvis](CHANGELOG.md#230--2026-12-26).

## Prova’l sense dron

1. Instal·la la [versió per a Windows](https://github.com/josete734/cometa/releases/download/v2.4.1/Cometa-Setup-x64.exe) o, en un **Mac amb Apple Silicon i macOS 14 o posterior**, descomprimeix el [ZIP per a Mac](https://github.com/josete734/cometa/releases/download/v2.4.1/Cometa-macOS-arm64.zip) i arrossega `Cometa.app` a **Aplicacions**. [Guia d’instal·lació](docs/instalar.md) (en castellà).
2. Obre el Cometa. A **Connexió**, tria **Simulador** i prem **Volar**. Funciona sense Internet.
3. Pilota amb **WASD** i les fletxes, o amb un comandament. **F8** passa al visor a pantalla completa, **C** ensenya el dron des de terra, **Esc** posa la pausa i obre els reptes, i **F9** surt del simulador.

## Què hi pots fer

- **Volar** amb vídeo, telemetria, fotos i enregistrament. [Controls i ajustos](docs/uso.md).
- **Repassar vols.** Vídeo, mapa, gràfics, incidències i fotos van amb el mateix rellotge. [Revisar i exportar](docs/flight-review.md).
- **Mapes.** Explorar, descarregar per fer-los servir sense connexió, planificar una ruta, comparar dues capes i mirar el bosc. [Guia de mapes](docs/mapas.md).
- **Visió.** Models ONNX al teu equip per detectar fauna, persones o fum. És experimental. [Guia de visió](docs/vision.md).
- **Entrenar.** Practica Segueix-me, Vigilar, Cerca i el vol manual amb [Autopilot](docs/autopilot.md). La versió en desenvolupament afegeix òrbites i un laboratori per repetir ratxes, retards i pèrdues de referència. Practica amb el [Meteor75 simulat sobre carrers desats](docs/mapas.md#meteor75-en-una-calle-guardada) i [compara’n la resposta amb un registre Blackbox local](docs/banco-usb.md#comparar-registros-sin-placa).
- **Preguntar, emetre i compartir.** Assistent, veu, emissió RTMP local i un tauler web de només lectura. [Emissió](docs/EMISION.md) · [Tauler web](docs/PANEL-WEB.md).

![Un vol obert per repassar-lo, amb el recorregut al mapa, les lectures i els gràfics al mateix instant](docs/img/app/flight-ca.webp)

Per provar el repàs, [baixa el registre d’exemple](docs/examples/oaks.csv?raw=true), obre **Vols** i prem **Obre CSV…** A **Què es dibuixa**, tria **Enllaç** i busca el pic del minut 3:14.

![Foto aèria i mapa topogràfic del mateix lloc, separats per una cortina que s’arrossega](docs/img/app/compare-ca.webp)

## Pel·lícula

[![Una persona amb jaqueta vermella, dreta dalt d’una roca i amb els braços enlaire, davant d’una vall de muntanya amb boirina](docs/film/cometa-contact.webp)](docs/film/README.md)

**Contact**: 60 segons, en anglès. Un equip busca una excursionista perduda mentre un altre revisa una teulada malmesa. Les dues missions són ficció, muntada amb imatges d’arxiu. El Cometa no va fer volar els drons de la pel·lícula, i les pantalles del Cometa que s’hi veuen són de la versió 2.2.0.

[Baixa la pel·lícula](docs/film/cometa-contact.mp4?raw=true) (MP4, 18 MB) · [Què és real, crèdits i diàlegs](docs/film/README.md) (en anglès)

## Compatibilitat dels drons

La versió 2.3.0 no s’ha volat. S’ha provat en una Legion Go i en un Mac mini M1, amb un DJI Neo simulat. El simulador serveix per practicar: ningú no l’ha comparat amb un Neo o un Meteor75 de debò. El botó de la gràfica només s’ha provat amb una gràfica AMD. MAVLink, l’emissió i el banc USB només s’han comprovat amb equips simulats. Falta provar un comandament físic i la pantalla tàctil. Les proves amb equips reals de la taula són de versions anteriors.

| Equip o enllaç | Què s’ha provat |
| --- | --- |
| **DJI Neo** (primera generació) | Amb el dron real a terra: aparellament, Wi-Fi, vídeo, telemetria, fotos i enregistrament. Falta validar la resposta davant de fallades en vol. |
| **[Betaflight](https://betaflight.com/)** (MSP), incloses les controladores BETAFPV compatibles | Des de la 2.3.2, el [banc USB](docs/banco-usb.md) mesura el nivell en connectar la placa. Per calibrar calen dues confirmacions i una `BETAFPVG473` amb Betaflight 4.5.3 i MSP v2. Provat només en simulació. No es pilota per MSP. |
| **MAVLink** (ArduPilot / PX4) i DroneBridge | Telemetria, control i pujada de missió per UDP, experimentals. Volat en simulació amb ArduCopter 4.7.3 i PX4 1.17 i 1.18. La tanca no es puja. Sense validar en vol. |
| **ExpressLRS** (CRSF) | Enllaç sèrie experimental. Provat en banc sense hèlixs el 2026-12-18 amb un Micro TX 1 W de BetaFPV per USB i un Meteor75 Pro P1 (enllaç, telemetria i armat). Sense validar en vol. |

Cometa és independent de Betaflight. [Avís de marca](THIRD-PARTY.md#betaflight).

Abans de connectar un equip, llegeix l’[estat de cada connexió](docs/DRIVERS.md#estado-de-un-vistazo) i les [comprovacions prèvies](docs/primer-vuelo.md) (en castellà).

## Documentació

Les guies són en [castellà](README.es.md#documentación) i en [anglès](docs/en/README.md).

- [Instal·lació i actualitzacions](docs/instalar.md) · [Controls i ajustos](docs/uso.md) · [Preguntes freqüents](docs/FAQ.md) · [Web](https://josete734.github.io/cometa/es/)
- [Mapes](docs/mapas.md) · [Autopilot](docs/autopilot.md) · [Guia de camp](docs/field-preview.md) · [Models](docs/MODELOS.md) · [Veu](docs/VOZ.md) · [Registre](docs/LOGS.md) · [ADS-B](docs/ADSB.md) · [ENAIRE](docs/ENAIRE.md)
- [Arquitectura](docs/arquitectura.md) · [Com contribuir-hi](CONTRIBUTING.md#en-castellano) · [Seguretat](SECURITY.md#en-castellano) · [Canvis](CHANGELOG.md)

## Compilació a partir del codi font

Instal·la Rust, Clang i les biblioteques de desenvolupament de FFmpeg ([preparació](CONTRIBUTING.md#preparar-el-entorno)) i executa des de l’arrel del repositori:

```sh
cargo test --workspace --locked
cargo run --release --locked -p cometa -- --demo
```

En un Mac també pots [compilar l’aplicació](docs/macos.md#compilar-desde-el-código-fuente).

[GPL-3.0-only](LICENSE) · [Crèdits de tercers i llicències dels models](THIRD-PARTY.md)

*El simulador fa servir ortofotos PNOA i el relleu MDT05. IGN/CNIG · [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) a través de [scne.es](https://www.scne.es/).*
