# Guía de uso de Cometa

[English](en/use.md) · [Instalar](instalar.md) · [Antes de volar](primer-vuelo.md) · [Qué drones funcionan](COMPATIBILITY.md) · [Preguntas frecuentes](FAQ.md)

Cometa controla el dron, enseña su vídeo y guarda tus vuelos en tu equipo. No abre un navegador ni necesita Internet para volar. Para probarlo sin dron, pulsa **F9**.

## Abrir Cometa y conectar un dron

Sin dron, Cometa abre en **Conexión**. Abajo, en **Tipo de dron**, elige el tuyo:

| Tipo de dron | Qué necesitas | Qué hacer |
|---|---|---|
| **DJI Neo** | Bluetooth y Wi-Fi | Enciéndelo, ponlo en el suelo y pulsa **Conectar** |
| **BETAFPV** | Radio ELRS (ExpressLRS, un sistema de radiocontrol) por USB; vídeo por capturadora HDMI | Elige el puerto de la radio y pulsa **Conectar** |
| **MAVLink** | ArduPilot o PX4, con MAVLink 2 | Escribe la dirección (`udpin:` o `udpout:`) o elige una y conecta |
| **Betaflight** | Controladora por USB, sin hélices | Banco de solo lectura: [guía del banco USB](banco-usb.md) |
| **Simulador** | Nada | Elige el dron simulado |

![Pantalla de Conexión con el dibujo del dron, el botón Conectar y la fila de tipos de dron](img/app/connect-es.webp)

- La pantalla marca cada paso y, si algo falla, dice qué hacer. El Neo puede pedirte que pulses su botón.
- Si el Bluetooth del Neo falla, abre **Conectar a mano** y escribe la red y la clave que muestra la app de DJI. Ahí están **Conectar por Wi-Fi**, **Ya estoy en su red** y **Emparejar de nuevo**.
- Un mando RC-N3 enlazado al Neo lo oculta por Bluetooth y por su Wi-Fi: desenlázalo o apágalo y reinicia el dron.
- Con BETAFPV, **Probar el mando sin transmitir** enseña lo que lee del mando sin enviar nada. El vídeo se abre aparte, en **Vídeo por HDMI**.
- Antes de usar un equipo real, mira [qué se ha probado](COMPATIBILITY.md) y [los drivers](DRIVERS.md).

## La cabina

Cometa arranca en **Seguro**: ves el vídeo, pero no manda nada. Pulsa ese botón para pasar a **Mandos activos**, con las palancas centradas. En el simulador ya están activos.

![Cabina en vuelo: vídeo a toda la ventana, botones de vuelo a la izquierda, de cámara a la derecha e instrumentos abajo](img/app/cockpit-es.webp)

| Dónde | Qué hay |
|---|---|
| Arriba a la izquierda | **Menú**, el estado del enlace y **Modo normal** o **Modo Sport** |
| Arriba en el centro | Rumbo |
| Arriba a la derecha | **Solo la imagen (F8)** y GPS, enlace y tiempo en vuelo. Púlsalos para ver **Estado del enlace** |
| Izquierda | **Seguro** o **Mandos activos**, **Despegar** o **Aterrizar**, **Volver a casa**, **Aterrizar ya** y, en tierra, **Mando** o **Teclado** |
| Derecha | **Grabar**, **Foto**, **Visión** y la inclinación de la cámara |
| Abajo a la izquierda | Minimapa, viento, zona de vuelo y la segunda cámara si la hay (**V** la intercambia) |
| Abajo | Palancas que se envían, altura, velocidad, distancia y batería |

Los botones que no corresponden a tu enlace no salen. Si uno está apagado, a su lado o al pulsarlo dice por qué.

### Despegar, volver y aterrizar

- Con mando y GPS correcto, **Despegar** (**T**, o **Y** en el mando) despega sin preguntar. Con teclado o sin GPS pide confirmación: el foco empieza en **Cancelar** y ← y → cambian de botón. En el simulador, **T** despega sin preguntar también con teclado.
- Con **Teclado**, pulsa **T**; en la confirmación vuelve a pulsar **T** para comprobar que el teclado responde y confirma.
- Sin GPS hay que confirmarlo en cada despegue. Sin GPS no hay vuelta al punto de casa (donde despegó el dron) ni límite de distancia.
- **Volver a casa** (tecla **Inicio**, solo desde la cabina) pide confirmación. Necesita mandos activos, enlace y punto de casa.
- **Aterrizar** (**L**, o **B** en el mando) baja el dron. **Aterrizar ya** es un aterrizaje forzado: mantén 1 s el botón, **F** o **Vista**. Si sueltas o se abre otra cosa, empieza de nuevo. No está probado en vuelo real.

### Con BETAFPV (ELRS)

No hay vuelta a casa ni control de altura. Armar es permitir que giren los motores; desarmar los para. Haz la primera prueba sin hélices: pueden arrancar al armar. Detalle y riesgos en [Antes de volar](primer-vuelo.md#elrs-armado-y-gas).

1. Pulsa **Activar control** y confirma. Pide mando, gas abajo del todo, los demás ejes centrados y telemetría.
2. Centra las palancas y pulsa **Iniciar subida**. Arriba sube el gas, abajo lo baja y en el centro se queda como está.
3. Para dejar el gas al mínimo, baja la palanca del todo. **Gas mínimo** (**L**) solo actúa con la palanca ya abajo, lo demás centrado y sin botones pulsados. Ninguno desarma. **LB + RB** durante 0,3 s desarma, también en vuelo: el dron cae.

### Visor y avisos

**F8** deja la imagen y las piezas que elijas en **Ajustes › Vídeo**. Siguen a mano **Aterrizar** (o **Gas mínimo**), **Desarmar** y **Aterrizar ya**, y se sale con **Salir del visor**.

![Visor con la imagen sola, rumbo, altura, velocidad, distancia, batería y minimapa](img/app/viewer-es.webp)

- Los avisos salen arriba, en el centro: rojo es peligro y ámbar precaución.
- Si el vídeo se detiene, **K** pide una imagen completa.
- Sin cámara y con GPS (MAVLink o ELRS), el mapa ocupa el sitio de la imagen, sigue al dron y dibuja su recorrido. El botón **HDMI** abre el vídeo de una capturadora; con él salen **Grabar**, **Foto** y **Visión**.
- Con un dron, una capturadora o el simulador en marcha, la pantalla no se apaga.

**Esc** vuelve un paso: cierra un diálogo, un menú o el visor. En tierra con enlace abre el menú, en el simulador la pausa y en vuelo pregunta. No cierra Cometa. Para salir usa el botón de la ventana, **Cmd+Q** o **Alt+F4**, o **Ajustes › Sistema › Salir de Cometa**. A pantalla completa, las páginas (no la cabina) tienen además un botón arriba a la derecha. Si tienes una ruta sin guardar, pregunta antes de salir.

## La barra lateral

**Menú** (o **M**) la abre sin cortar el enlace. Abajo quedan la imagen en pequeño, la batería y, en vuelo, **Aterrizar**.

| Página | Tecla | Para qué | Guía |
|---|---|---|---|
| **Conexión** | **F1** | Conectar o desconectar | esta guía |
| **Mapas** | **Mayús+M** | **Explorar**, **Descargar** para usar sin Internet, **Planificar** rutas, **Comparar** y **Bosque** | [Mapas](mapas.md) |
| **Vuelos** | **F4** | La lista de tus vuelos; cada uno se abre con vídeo, mapa, gráficas, sucesos y fotos al mismo reloj | [Revisar un vuelo](flight-review.md) |
| **Visión** | **F2** | **En directo** y **Modelos** | [Visión](vision.md), [catálogo](MODELOS.md) |
| **Autopilot** | **F10** | **Sígueme**, **Vigilar**, **Buscar** y **Practicar a mano** | [Autopilot](autopilot.md) |
| **Asistente** | **F6** | Preguntas sobre el vuelo | [Voz](VOZ.md) |
| **Ajustes** | **F7** | Todo lo demás | abajo |

Si hay una versión nueva, sale **Actualizar a …** al pie de la barra. No aparece con un dron o el simulador en marcha.

![Lista de vuelos con fecha, altura, duración y distancia](img/app/flights-es.webp)

### Vuelos

**Abrir CSV…** abre un registro de fuera; prueba con [oaks.csv](examples/oaks.csv?raw=true). Dentro de un vuelo, **Llevarse el vuelo** crea el informe PDF y el GeoJSON, un resumen JSON o subtítulos SRT.

### Visión

La detección está apagada al empezar, se calcula en tu equipo y puede equivocarse. No mueve el dron. En **Modelos** descargas los que quieras; luego enciéndela en **En directo**. **Marcar avistamiento** guarda el fotograma.

### Autopilot

Son ensayos en el simulador: con un dron conectado, el control sigue siendo tuyo.

![Autopilot con Sígueme elegido y su recorrido sobre el mapa](img/app/autopilot-es.webp)

### Asistente

Cometa contesta aquí mismo lo del tiempo, el espacio aéreo, el tráfico y tus vuelos, sin enviar nada. Con **Añadir IA** eliges OpenAI, Anthropic, Ollama (en tu equipo), QDivZero o NaN builders, y ves qué datos se envían; la IA contesta en el idioma de la pregunta. No puede actuar sobre el vuelo. Para preguntar hablando, mantén **F12**.

## Ajustes

**Buscar un ajuste** encuentra cualquiera. Lo que cambies en el simulador dura hasta que salgas, salvo el idioma.

![Ajustes de vuelo con la curva de respuesta de la palanca](img/app/settings-es.webp)

### Vuelo

| Ajuste | Por defecto | Rango |
|---|---|---|
| **Velocidad máxima** | 60 % | 10 a 100 % |
| **Suavidad en el centro** | 20 % | 0 a 60 % |
| **Zona muerta** | 8 % | 3 a 25 % |
| **Modo de las palancas** | **Modo 2** (gas a la izquierda) | **Modo 1** o **Modo 2** |
| Invertir gas, giro, adelante y atrás, de lado | apagado | |

Con MAVLink no salen velocidad ni suavidad: las decide el autopiloto. Con ELRS y MAVLink, el modo y las inversiones se aplican al volver a activar los mandos.

**Perfiles** guarda velocidad, suavidad, zona muerta y límites de seguridad. Puedes tener 8 propios.

| Perfil | Velocidad / suavidad / zona muerta | Aterriza al | Geocerca (alto y lejos) | **Bajar si se sale** |
|---|---|---|---|---|
| **Primer vuelo** | 35 % / 20 % / 12 % | 20 % | 30 m y 30 m | sí |
| **Fauna** (enciende Visión) | 50 % / 30 % / 10 % | 20 % | 60 m y 60 m | sí |
| **Bosque** | 50 % / 30 % / 10 % | 25 % | 100 m y 100 m | no |

### Mando

Ver [Mando](#mando-1).

### Seguridad

| Ajuste | Por defecto | Rango |
|---|---|---|
| **Satélites necesarios** | 12 | 0 a 20 |
| **GPS estable antes de despegar** | 10 s | 0 a 120 s |
| **Altura máxima** | 60 m | 10 a 120 m |
| **Distancia máxima** | 60 m | 10 a 200 m |
| **Bajar si se sale** | apagado | |
| **Aterrizar al llegar a** (batería) | 12 % | 5 a 40 % |
| **Sonidos de vuelo y avisos** | encendido | |
| **Volumen** | 70 % | 0 a 100 % |

Si el dron se sale de la geocerca, la cabina lo dice y suena un aviso. Con **Bajar si se sale**, baja cuando pasa un 20 % del límite. La distancia necesita GPS y punto de casa; la altura, no. Con ELRS nada de esto actúa: ni geocerca, ni aterrizaje por batería, ni espera del GPS. Con MAVLink se piden 6 satélites como mucho, y lo demás lo comprueba el autopiloto. El permiso para volar sin GPS no se guarda. En **Baterías** apuntas las tuyas y sus ciclos.

En **Baterías**, **Rellenar con LAVA II 1S · 680 mAh** prepara la ficha con un nombre libre y la química LiHV. Comprueba los datos antes de añadirla. Con **Anotar carga** indicas cómo dejaste cada batería. El recordatorio de las 48 h cuenta desde que la marcaste como llena. Cometa no mide la carga en reposo ni acciona el cargador.

El mínimo registrado en vuelo puede variar con el esfuerzo de los motores y se muestra por separado. Sumar un ciclo borra la anotación de carga anterior. En la Demo el registro es de solo lectura y los voltios de la cabina son simulados.

### Espacio aéreo

| Apartado | Por defecto | Qué hace |
|---|---|---|
| **Zonas de vuelo de ENAIRE** | se muestran las tres clases, cuando las descargas | [Guía de ENAIRE](ENAIRE.md). No es una autorización de vuelo |
| **Tu posición** | **Por la conexión a internet** encendido | Envía tu IP a ipwho.is o ipapi.co. Solo dice en qué ciudad estás: centra el mapa y sirve para el tiempo, pero no mide distancias. Para eso hace falta un receptor GNSS por USB o, en Windows, su ubicación |
| **Consultar el tiempo** | apagado | Envía a Open-Meteo tu posición redondeada a 1 km. Enseña el viento a 10, 80 y 120 m |
| **No despegar con demasiado viento** | apagado | Solo DJI Neo, con datos recientes de 8 m/s o más. Avisa desde 5 m/s, o rachas de 6 |
| **Mostrar otros aviones** | apagado | [Guía de ADS-B](ADSB.md) |

El viento es orientativo, no un permiso para volar. Datos: *Weather data by Open-Meteo.com*, de uso gratuito solo no comercial. Para uso comercial, pon tu clave en `weather.key`, en la carpeta de ajustes.

### Vídeo

En el dibujo del visor, toca una pieza para quitarla o ponerla.

| Ajuste | Por defecto |
|---|---|
| **Datos sobre el vídeo** (**H**) | encendido |
| **Vídeo a toda la pantalla** | apagado |
| **Dibujado rápido** | apagado |
| **Grabar en pareja** (un MP4 limpio y otro con los datos) | apagado; con HDMI se hace siempre |

En **Más opciones** están **Registrar el tráfico de red** (apagado) y **Telemetría en CSV**; ninguna sirve con ELRS ni con MAVLink.

### Simulador

Elige dron, escenario, viento y sonido de hélices. Con el Meteor puedes ajustar la inclinación de la cámara (0 a 50°), el campo de visión (95 a 130°) y la respuesta en ANGLE. También puedes cambiar la calidad y abrir un vídeo de fondo. Ver [El simulador](#el-simulador).

### Panel web y nube

Los dos están apagados. El panel web es de solo lectura, por el puerto 8090: [Panel web](PANEL-WEB.md). La copia en la nube no sale de tu equipo hasta que lo vinculas, y **Tarjeta en directo** tiene su propio interruptor, apagado: [Cometapp Cloud](COMETAPP-CLOUD.md).

### Emisión

Envía el vídeo a un programa de este mismo equipo, como OBS, nunca en vuelo. Se puede ensayar en el simulador: [Emisión](EMISION.md). Tecla **Mayús+E**.

### Sistema

**Modo de energía** decide cuánto trabajan la visión y el simulador:

| Modo | Imágenes que mira la visión | Simulador en una pantalla de 144 Hz |
|---|---|---|
| **Ahorro** | 4 por segundo: avisa hasta medio segundo más tarde | Unas 50 por segundo |
| **Equilibrado** (por defecto) | 12 por segundo, o 4 si cuenta copas | Unas 70 por segundo |
| **Máximo** | 12 por segundo | Hasta 144 por segundo |

El vídeo del dron y el mando van igual en los tres.

También están aquí las actualizaciones (**Buscar al abrir Cometa** está encendido y GitHub ve tu IP), idioma, **Tamaño de la interfaz** (100 a 200 %, hasta lo que quepa en la ventana), **Reducir el movimiento**, novedades, licencias, este manual y **Datos de Cometa**. El idioma es el del equipo; si Cometa no lo tiene, inglés. Para actualizar, mira [Instalar](instalar.md) o, en Mac, [macOS](macos.md).

### Teclas y Registro

**Teclas** repite la tabla de abajo. **Registro** (**F3**) enseña lo que hace Cometa, y en **Control y avisos**, quién ha mandado y qué ha sonado. **Enviar diagnóstico** te deja revisarlo antes de abrir una incidencia en GitHub, que envías tú: [Registro](LOGS.md).

## Teclas

En algunos Mac hay que mantener **fn** con las teclas F.

| Tecla | Qué hace |
|---|---|
| **T** | Despegar |
| **L** | Aterrizar (con ELRS, gas al mínimo) |
| **F** (mantener 1 s) | Aterrizar ya |
| **Inicio** (en un Mac sin esa tecla, **fn+←**) | Volver a casa, solo desde la cabina |
| **W S A D** / **↑ ↓ ← →** | Palanca izquierda y derecha, si vuelas con teclado |
| **Q** / **E** | Bajar y subir la cámara |
| **Tab** | Modo sport |
| **R** / **P** | Grabar o parar / Foto |
| **K** | Pedir una imagen completa del vídeo |
| **H** | Quitar o poner los datos sobre el vídeo: el horizonte, el minimapa y las piezas del visor |
| **V** | Cambiar el vídeo grande por el pequeño |
| F8 | Visor / Cabina |
| **F11** | Pantalla completa (Windows arranca así) |
| **F12** (mantener) | Hablar con el asistente |
| **M** | Abrir o cerrar el menú |
| **Esc** | Cerrar lo que está abierto |
| **F1** a **F7**, **F10** | Conexión, Visión, Registro, Vuelos, Mando, Asistente, Ajustes, Autopilot. En el simulador, durante o tras una maniobra, **F4** abre su revisión |
| **Mayús+M** / **Mayús+E** | Mapas / Emisión |
| **F9** | Entrar o salir del simulador (modo demo) |
| **C** | Alternar entre la cámara del dron y la vista desde tierra en vuelo libre con WebGL |
| **Espacio** | En el simulador, parar o seguir el vídeo de fondo |
| **1** / **2** / **3** | En el simulador, bosque, fauna o incendio en el vídeo de fondo |
| **Intro** | En el simulador, empezar la práctica preparada o, tras un choque, volver a la H |

Con una confirmación abierta no actúan las teclas de vuelo ni las de las páginas.

## Mando

| Control | Qué hace |
|---|---|
| Palancas | En modo 2: izquierda, gas y giro; derecha, adelante y atrás y de lado |
| **Y** | Despegar |
| **B** | En la cabina, aterrizar. En menús, pausa y preguntas, volver |
| **A** | Foto en la cabina; en menús, elegir |
| **X** | Grabar o parar |
| **Vista** (mantener 1 s) | Aterrizar ya |
| **Menú** | Modo sport |
| **LB** / **RB** (también los gatillos o el clic de las palancas) | Bajar y subir la cámara |
| Cruceta | Mover el foco por la pantalla. En el simulador, ↑ en la cabina abre la pausa |

**Y**, **B** para aterrizar, **Vista**, **Menú** y la cámara solo actúan con el DJI Neo y el simulador; **A** y **X**, con todos. Con ELRS, **LB + RB** durante 0,3 s desarma; con MAVLink, para volar solo valen las palancas. Con una página abierta, los botones de vuelo no actúan.

![Ajustes del mando con el dibujo y lo que hace cada control](img/app/pad-es.webp)

En **Ajustes › Mando** (**F5**):

- **Mando o teclado**: con cuál vuelas. Se cambia en tierra y con el seguro puesto.
- **Comprobar**: cada control se enciende al verlo. Para salir, pulsa **B** dos veces.
- **Qué mando**: elige uno si hay varios.

Si el mando se desconecta, Cometa avisa; con ELRS además desarma sin preguntar y, en vuelo, el dron cae. En Windows, Steam o Legion Space pueden quedarse con el mando: ciérralos.

### Otros mandos y radios

Para un mando que Cometa no reconoce, o una radio EdgeTX o Radiomaster en modo joystick USB, pulsa **Enseñarle mi mando**. Mueve las palancas a sus topes, haz lo que vaya pidiendo (lo que no tenga tu mando, **Omitir**), pruébalo y pulsa **Guardar asignación**. No se puede con un dron conectado.

Si el gas de tu radio no tiene muelle, Cometa no sabe dónde está hasta que lo muevas.

## Grabar y hacer fotos

- **Grabar** (**R** o **X**) guarda el vídeo original en `.hevc` y al parar lo pasa a `.mp4` sin recodificar. Si paras con los motores en marcha, el MP4 se hace al aterrizar o al cerrar.
- **Foto** (**P** o **A**) guarda un PNG.
- Con capturadora HDMI se graban dos MP4, limpio y con datos: [detalles](field-preview.md).
- En el simulador no se guardan fotos ni vídeos.

## El simulador

**F9** entra directamente en vuelo libre y vuelve a salir. También puedes empezar con `--demo` o elegir dron y escenario en **Conexión › Simulador**. Desconecta antes el dron y la capturadora. Todo funciona sin Internet. Las lecturas de la cabina son simuladas y al salir recuperas tus ajustes.

En **El Encinar** arrancas con el Neo a tres metros sobre la H. Sigue las rodadas y suelta la palanca antes de la encina para calcular la frenada. **Esc** o la cruceta hacia arriba abren la pausa. Puedes empezar en tierra en la misma H, quitar el viento o silenciar **Hélices y aire**. Tras una pausa o un cambio de mando, suelta las teclas y centra las palancas. Si se desconecta el mando que usas, pulsa **Continuar** para retomar la partida.

En el **Taller**, cruza la puerta y prueba a pasar bajo la mesa. Con el **Meteor75, gas manual**, pulsa **T** o **Y** para arrancar los motores y añade gas poco a poco. Al soltar conservas el gas. **Angle** ayuda a nivelar y **Acro** mantiene la inclinación. Con el teclado, en esos dos modos, un toque corrige un poco y mantener la tecla lleva la palanca al tope. El Meteor y el taller carecen de vuelta automática a casa.

Cada dron enseña su cámara. La del Neo va estabilizada y no curva las líneas. La del Meteor es un ojo de pez fijo: el horizonte se dobla hacia los bordes, la imagen se emborrona al girar deprisa y el sol la vela cuando da de frente.

Rozar las hojas frena el dron. A partir de unos 250 m de la H hay árboles que son solo decorado y se atraviesan. En Windows, el mando vibra con cada golpe. Si uno para los motores, **Intro**, **A** en el mando o **Volver al claro** (en el Taller, **Volver a la H**) te devuelven a la H con la batería que te quedaba. El Meteor solo avisa de la batería baja y de la geocerca: bajar es cosa tuya hasta que queda un 3 %.

Con **C** o **Desde tierra** en la pausa, observa desde el lugar de despegue cómo cambia el sentido de los mandos al encarar el dron hacia ti. Esta vista requiere WebGL y vuelo libre. Los retos, las prácticas guiadas y el análisis de vídeo utilizan la cámara de a bordo. **F8** despeja el visor. Al pulsar la cifra de imágenes por segundo verás las mediciones del dibujo.

Abre **Retos** desde la pausa o la selección de dron. Puedes rodear la encina, seguir al caminante o aterrizar en la H con viento lateral. Cada intento empieza cuando mueves los mandos por primera vez. **En plano** es la parte del recorrido con el motivo encuadrado, a la distancia y la altura pedidas y sin tocar nada. **Repasar** muestra tu recorrido y **Ensayar el tramo** te permite repetir una parte sin sustituir la marca de la sesión, que se conserva hasta que cierras Cometa. Más ejercicios en [Aprender sin dron](field-preview.md).

## Dónde se guardan los datos

Los vuelos (vídeos, fotos, CSV, informes, avistamientos, posiciones y misiones) van a la carpeta de vuelos, que se elige al arrancar en este orden:

1. `flights_dir_override` en `settings.json`.
2. La variable `COMETA_FLIGHTS`.
3. Una memoria o disco extraíble, en su carpeta `cometa`.
4. `Documentos\cometa-rs` en Windows y `~/.cometa-rs` en Mac.

Los ajustes, las credenciales, los perfiles, las asignaciones de mando (`mandos.json`) y los registros están en `%LOCALAPPDATA%\cometa-rs` (Windows) o `~/.cometa-rs`. Los modelos, en `models` junto a `cometa.exe` o en `~/.cometa-rs/models`; `COMETA_MODELS_DIR` cambia la carpeta.

Mientras conoce la posición del dron, Cometa la guarda en `ultima-posicion.json` y `posiciones-AAAA-MM-DD.csv`, útiles para buscarlo. Al parar una sesión con el Neo escribe además un informe `informe-*.md`. **Ajustes › Sistema › Abrir la carpeta** te lleva a tus datos.
