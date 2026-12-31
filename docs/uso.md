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
| **Betaflight** | Controladora por USB, sin hélices | El [banco USB](banco-usb.md) mide el nivel al conectar. La calibración del acelerómetro requiere una placa compatible y dos confirmaciones. |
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

**Antes de armar en ANGLE con la Legion Go original**, deja el dron quieto y nivelado. Con el lector XInput estándar de Windows, Cometa comprueba el nivel en cada nueva solicitud de armado si la controladora indica ANGLE desarmado (`STAB*` o `ANGL*`). Los límites de Cometa son conservadores.

- Al menos 8 observaciones de actitud en un periodo de 2 segundos o más, sin pausas de más de 400 ms. Las tramas recibidas en el mismo instante cuentan como una observación.
- Alabeo y cabeceo inferiores a 1° en valor absoluto. La diferencia entre el máximo y el mínimo de cada eje debe ser de 0,5° o menos.

Si aparece una inclinación de 1° o más, revisa el apoyo y comprueba el nivel en el [banco USB](banco-usb.md). Cometa no repite una solicitud rechazada ni corta el control activo por esta comprobación. Una lectura estable no confirma que el plano de los motores esté horizontal. ANGLE no mantiene la posición. **Respuesta progresiva en ANGLE** cambia la curva de la palanca y puede aumentar la respuesta cerca del tope. No activa el autonivel.

**Comprobación sin radio.** Con la radio desconectada y sin una sesión abierta, ve a **Ajustes › Mando › Comprobar**. En la Legion Go original, si el mando no se centra, verás el eje más desviado o un aviso de botón pulsado. Las palancas y los gatillos deben quedar por debajo del 6 % en valor absoluto. La prueba no cambia el centro ni la zona muerta.

Tras comprobar el gas mínimo y soltar las palancas, ensaya **LB + RB** durante 0,3 s en esa misma pantalla. Solo comprueba el gesto. No envía órdenes ni verifica el enlace. El vuelo libre del simulador sirve para ensayar el gas. **Desarmar** también está disponible en el visor y el menú cuando el control está activo. Si se pierde la telemetría mientras esperas confirmación, el estado del dron sigue sin confirmar.

**Gas suave** se activa con el lector XInput de la Legion Go original. Desde la rc.13, subir y bajar cambia el gas al mismo ritmo. A mitad del recorrido útil son 6,25 puntos por segundo en ambos sentidos. A fondo son 20. Si sueltas la palanca, el gas queda fijo. **La altura sigue siendo manual.** Al recuperar el gas puedes seguir bajando por inercia. Practica primero en vuelo libre con el Meteor y activa allí la misma opción. El taller mantiene su respuesta original.

**Ahora se tarda más en bajar a fondo.** Desde el 30 % hasta cero son 1,5 s en condiciones normales. Con Gas suave desactivado son unos 0,86 s (35 puntos por segundo de bajada y 20 de subida). Solo puedes cambiarlo desarmado en Conexión. «Gas mínimo» conserva sus requisitos y no desarma. Si el dron está atrapado en tierra, desarma con Seguro o mantén LB + RB durante 0,3 s con la asignación estándar. En vuelo el dron caería. Desconecta la batería antes de revisar hélices, protectores y motores.

**Práctica del Meteor.** Desde la rc.15, el perfil ELRS del simulador y el Meteor del mapa convierten el recorrido a CRSF y aplican el mínimo del receptor de 1050 y la tabla de gas de Betaflight 4.5.3 con punto medio 45 y exponencial 50. El porcentaje de palanca necesario para mantener la altura en el simulador puede cambiar. El Taller conserva su respuesta anterior. La altura real depende también de la batería, las hélices y el movimiento. La reproducción de caja negra conserva el gas ya procesado.

**Unidad aérea desconectada.** Si aparecen juntos los dos rótulos de desconexión en inglés del P1 en dos lecturas seguidas de la imagen a 1920 × 1080, Cometa avisa y oculta la temperatura. Puede quedar visible la última escena. La detección depende del idioma, el tamaño y la posición de los rótulos. No acredita que el vídeo esté en directo ni modifica el control.

Si Cometa recibe imágenes HDMI casi idénticas durante dos segundos, avisa en la cabina ELRS y al pedir el control. Una cámara quieta también puede disparar el aviso. Una imagen que cambia tampoco garantiza señal útil. Antes de volar comprueba que la vista sigue el movimiento real con el dron desarmado. El aviso no envía órdenes.

El porcentaje de mando máximo compara las dos curvas con la ganancia y el exponencial actuales. Mide la señal enviada. El ángulo real depende de la placa. Ambas mantienen el centro y ninguna corrige la deriva.

1. Pulsa **Activar control** y confirma. Pide mando, gas abajo del todo, los demás ejes centrados y telemetría. Si la placa dice por radio que no va a armar (Betaflight 2025.12 o posterior), el botón te lo explica. Si tienes los sonidos apagados, el diálogo te lo recuerda.
2. Centra las palancas y pulsa **Iniciar subida**. Arriba sube el gas, abajo lo baja y en el centro se queda como está.
3. Con la Legion Go original y el lector XInput estándar, bajar a fondo sigue reduciendo el gas de forma progresiva. Al llegar a cero a fondo, se bloquea. Con otros lectores, bajar a fondo lo corta de inmediato. **Gas mínimo** (**L**) solo actúa con la palanca ya abajo, lo demás centrado y sin botones pulsados. Ninguno desarma. **LB + RB** durante 0,3 s desarma, también en vuelo: el dron cae.

#### Nivel y avisos de alabeo

Pulsa **Ver nivel** en la barra inferior de la cabina. El punto se mueve a la derecha cuando baja el lado derecho del dron y hacia arriba cuando sube el morro. Los grados de alabeo y cabeceo vienen de la controladora. Si la última lectura tiene más de 400 ms, desaparece el punto y verás rayas en lugar de cifras. Un dron nivelado puede seguir desplazándose.

**Ocultar nivel** solo cierra el panel. Los avisos automáticos siguen disponibles, también en el visor **F8**. Requieren enlace activo, armado confirmado en ANGLE y gas por encima del mínimo. Ceden el sitio a los avisos de enlace, batería o mando. Ninguno modifica tus órdenes ni frena el dron.

- **Mando centrado** se refiere a las órdenes de alabeo, cabeceo y guiñada que Cometa escribe en la radio. Tras 500 ms con los tres ejes centrados, Cometa busca al menos tres lecturas de actitud durante 350 ms o más, sin pausas de más de 400 ms. Si el alabeo o el cabeceo se mantiene a 2° o más en el mismo sentido, el aviso indica hacia dónde se inclina el dron. Con ambos por debajo de 1° aparece **Dentro de 1°**. Entre ambos umbrales sigue midiendo. Una nueva orden en cualquiera de los tres ejes reinicia la medida.
- **Orden breve a la izquierda** o **a la derecha** indica que, tras 500 ms en el centro, la orden de alabeo se desvió en un solo sentido al menos 300 unidades de canal CRSF y volvió al centro en 250 ms o menos. El aviso indica la duración en milisegundos y permanece visible hasta 2 s. Puede ser una corrección voluntaria. Si no reconoces esa orden, revisa el [mando](#mando) sin conectar la radio.

Con enlace y armado confirmados, **Gas mínimo · Dron armado** indica que Cometa ha enviado el mínimo y la placa sigue armada. El porcentaje redondeado a 0 % por sí solo no activa el aviso. Si la placa indica al menos 30° de alabeo o cabeceo en una lectura de los últimos 400 ms, se destaca la inclinación. El aviso no mide las revoluciones, no detecta un aterrizaje y no ordena un desarmado. Si desaparece, comprueba el estado de armado.

#### Batería, consumo y temperatura

Con ELRS, la barra inferior muestra el voltaje y la corriente que envía la controladora, los mAh gastados desde que conectaste la batería, la autonomía y el porcentaje. Si dejan de llegar durante 3 s, verás rayas. Arriba a la derecha, **Armado** cuenta el tiempo desde que la placa confirmó el armado: Betaflight no dice cuándo despega.

- **Batería.** El porcentaje es el que envía la placa. Si en Betaflight `bat_capacity` vale 0, sale del voltaje y baja al dar gas. Con **≈** es una estimación: Cometa resta los mAh gastados de la capacidad de la batería. Para tenerla, elige una batería 1S en **Ajustes › Seguridad › Baterías** y márcala como **Llena** al terminar la carga. La marca vale 48 h. Al armar, la batería debe dar 4,0 V o más y haber gastado como mucho un 20 %.
- **Autonomía.** Es el tiempo hasta que quede un 20 %, al ritmo de los últimos segundos. Aparece tras 8 s de vuelo, va de 10 en 10 s y se oculta con el gas al mínimo. Es orientativa: cambia con tu forma de volar.
- La estimación sigue al desarmar y volver a armar con la misma batería. Se pierde si la telemetría se interrumpe más de 2 s, si el contador retrocede o si cambias la carga anotada, y se oculta con 3,5 V o menos. El aviso **Batería al ~ %** usa siempre el porcentaje de la placa.
- **Inclinación fuerte · Dron armado** aparece en ANGLE con gas por encima del mínimo si el alabeo o el cabeceo alcanza 40° en al menos tres lecturas durante 300 ms o más, sin pausas superiores a 250 ms. Si además se miden al menos 10 A en 1S durante 300 ms o más en tres o más lecturas sin pausas superiores a 600 ms, suena el aviso de consumo y se pide revisar los motores antes del siguiente armado. Por sí sola la inclinación no demuestra un vuelco. Cometa no desarma automáticamente.
- **Consumo alto con gas mínimo** avisa si una batería 1S entrega 8 A o más durante 300 ms con el dron armado y el gas al mínimo. Tiene su propia sirena y, en Windows, el mando vibra cinco veces seguidas. Con AIRMODE la placa puede seguir corrigiendo con fuerza después de aterrizar. En tierra, desarma. En vuelo, el dron caería.
- **Revisar motores** sustituye a **Activar control** si ese consumo llega a 10 A. Cometa rechaza el siguiente armado, pero nunca corta los motores ni cambia el vuelo en curso. Desarma, quita la batería y revisa motores y hélices. Después conéctala y pulsa el botón: pide el dron desarmado y 2,5 A como mucho. El bloqueo se conserva al cerrar Cometa.
- **P1** es la temperatura **Air Unit Temp** que el receptor P1 HD escribe en la imagen. Cometa la lee del vídeo HDMI en 16:9, de 1280 a 4096 píxeles de ancho. Avisa desde 85 °C, un umbral propio y no un límite del fabricante. Quieta y sin aire la unidad se calienta deprisa: desconéctala y déjala enfriar.

Los dos avisos de consumo necesitan lecturas de batería cada 600 ms o menos. Ninguno demuestra que un motor esté dañado o que el dron esté en el suelo.

Con el control activo, **Enlace degradado** suena cuando al receptor le llega menos de la mitad de los paquetes. El dron aún obedece, pero está cerca de su failsafe: acércalo.

#### Movimiento por HDMI

Con el Meteor75 Pro P1, conecta la radio ELRS por USB y la salida HDMI del receptor de vídeo P1 HD a la capturadora. Abre **Conexión › BETAFPV › Vídeo por HDMI**. Ver la imagen no confirma que tengas control. El retardo de la capturadora puede variar. No uses esa imagen para pilotar.

Cometa observa el fondo automáticamente. En **Ver nivel**, el punto sigue mostrando la inclinación de la placa. La línea **Según el vídeo** indica si el dron podría estar desplazándose de lado. Con la cámara mirando hacia delante, si el fondo se mueve a la derecha, el dron podría estar yendo a la izquierda. La línea indica el posible sentido del dron. No mide la velocidad ni la distancia.

Para avisar, Cometa necesita mandos centrados, referencias repartidas por la imagen y lecturas de alabeo, cabeceo y guiñada de hace 220 ms o menos. Con el control activo exige primero 500 ms de órdenes centradas. Busca el mismo sentido durante al menos 400 ms. Un impulso entre imágenes o un cambio de orientación detectado en una imagen intermedia reinicia la observación. Con ANGLE armado y gas activo, el aviso puede salir con el panel cerrado y cede el sitio a los avisos de nivel y órdenes breves.

El retardo del vídeo, una pared lisa, un objeto en movimiento o los gráficos que añade el receptor pueden ocultar un desplazamiento o provocar un aviso falso. La ausencia de aviso tampoco confirma que estés quieto. **Con un dron real, Cometa nunca corrige la trayectoria ni frena por lo que ve en el vídeo.**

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
| **Autopilot** | **F10** | **Sígueme**, **Vigilar**, **Buscar**, **Órbita** y **Practicar a mano** | [Autopilot](autopilot.md) |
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

En la Legion Go original con Windows, usa solo el mando integrado con la configuración estándar. Desde Inicio, con la batería del dron quitada y la radio desconectada, abre **Ajustes › Mando › Comprobar › Probar alabeo**. El botón aparece junto al aviso **Mando ELRS sin radio**.

1. Suelta los controles y deja las dos palancas quietas durante 3 segundos.
2. En modo 2, mueve solo la palanca izquierda hasta el tope inferior (superior si tienes el gas invertido). Mantenla hasta que Cometa te pida soltarla. En modo 1 se omite este paso.
3. Lleva la palanca derecha hacia la derecha. Cuando te lo pida, suéltala y deja que vuelva sola. Repite hacia la izquierda.

La prueba exige 300 ms seguidos en cada extremo solicitado. Avisa si el alabeo sale de la **zona muerta configurada** en reposo o al mover el gas. También detecta un rebote al lado opuesto y una segunda salida por el mismo lado. Si la palanca ya está a medio camino del centro o más cerca, puede detectar el rebote incluso antes de entrar en la zona muerta. Los picos muestran la mayor desviación observada en cada sentido durante esas comprobaciones.

Al soltar, Cometa espera que la palanca vuelva al centro en 350 ms desde que baja del 80 % de recorrido y se quede quieta 900 ms. Si la acompañas con el dedo, la vuelta puede parecer lenta. Si pasan más de 40 ms entre lecturas la prueba se interrumpe. En ambos casos suelta los controles y repite. Comprobar los botones y los ejes no completa esta prueba.

La prueba usa un lector XInput independiente. No aprende correcciones ni cambia el mando. El resultado no verifica la emisora, el enlace, el receptor ni el failsafe. Tampoco acredita que se pueda volar. Consulta también [Mando](#mando-1).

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

Si el dron se sale de la geocerca, la cabina lo dice y suena un aviso. Con **Bajar si se sale**, Cometa pide aterrizar si se supera el límite en más del 20 %. La distancia necesita GPS y punto de casa. Con ELRS no actúan la geocerca, el aterrizaje por batería ni la espera del GPS. El permiso para volar sin GPS no se guarda. En **Baterías** apuntas las tuyas y sus ciclos.

Con **MAVLink**, Cometa pide como máximo 6 satélites y el autopiloto comprueba lo demás. Con el seguro puesto avisa, pero ni la batería ni la geocerca inician un aterrizaje. Si ArduCopter indica que vuelve a casa, Cometa respeta el retorno y vuelve a evaluar ambos límites si se interrumpe. Siempre puedes pedir **Aterrizar** en vuelo.

En **Baterías**, **Rellenar con LAVA II 1S · 680 mAh** prepara la ficha con un nombre libre y la química LiHV. Comprueba los datos antes de añadirla. Con **Anotar carga** indicas cómo dejaste cada batería. El recordatorio de las 48 h cuenta desde que la marcaste como llena. Cometa no mide la carga en reposo ni acciona el cargador.

Con ELRS y baterías 1S, cada vez que desarmas se guarda una sesión en la batería en uso. Pulsa **Anotar carga**, o la carga que tenga anotada, para ver la duración, los mAh, el voltaje mínimo y la corriente máxima de unas 200 sesiones.

- **Ciclos.** Se suma uno cada vez que gastas la capacidad completa, en uno o varios vuelos.
- **Resistencia.** Es la caída de voltaje por amperio, con los cables incluidos. Una subida sostenida indica desgaste. Se calcula en vuelos que varían bastante la corriente y empiezan con 4,0 V o más, porque también sube con poca carga y con frío. La ficha usa la mediana de los tres últimos y, a partir de seis, su cambio desde los tres primeros.
- **Capacidad medida.** Anota ahí lo que indique un cargador o descargador que mida mAh en un ciclo completo. Si es menor que la nominal, la estimación usa esa.

Marca **Llena** después de cada carga: al armar se borra la anotación, igual que al sumar un ciclo a mano.

El mínimo registrado en vuelo puede variar con el esfuerzo de los motores y se muestra por separado. En la Demo el registro es de solo lectura y los voltios de la cabina son simulados.

### Espacio aéreo

| Apartado | Por defecto | Qué hace |
|---|---|---|
| **Zonas de vuelo de ENAIRE** | se muestran las tres clases, cuando las descargas | [Guía de ENAIRE](ENAIRE.md). No es una autorización de vuelo |
| **Tu posición** | **Por la conexión a internet** encendido | Envía tu IP a ipwho.is o ipapi.co. Solo dice en qué ciudad estás: centra el mapa y sirve para el tiempo, pero no mide distancias. Para eso hace falta un receptor GNSS por USB o, en Windows, su ubicación |
| **Consultar el tiempo** | apagado | Envía a Open-Meteo tu posición redondeada a 1 km. Enseña el viento a 10, 80 y 120 m, y la temperatura del aire si baja de 10 °C: con frío la batería dura menos |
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

En ELRS, el registro local conserva los picos de alabeo y cabeceo escritos en la radio en cada sentido entre dos muestras. En las líneas `[crsf] sample`, `attitude_seq` cuenta las tramas de actitud válidas de la sesión, aunque repitan los mismos ángulos. `attitude_ms` indica los milisegundos desde la última recepción local de actitud (−1 si aún no llegó ninguna).

Cada línea `[crsf] roll_pulse` recoge la duración de una [orden breve de alabeo](#nivel-y-avisos-de-alabeo) en milisegundos (`duration_ms`) y el pico respecto al centro en unidades de canal CRSF (`peak_delta`, negativo a la izquierda y positivo a la derecha). Estos datos no miden la latencia de la radio ni confirman qué órdenes recibió el dron.

Si en ese mismo intervalo la palanca llega al 80 % pero la orden se queda por debajo de 300 unidades de canal, se registra `[crsf] stick_pulse` sin aviso en pantalla. Ambas líneas guardan el pico físico horizontal de la palanca derecha antes de invertir o aplicar la curva (`stick_x`), los envíos (`writes`), las consultas distintas utilizadas (`polls`) y la antigüedad máxima de la lectura al enviar (`max_age_ms`). Varias consultas pueden devolver la misma posición. En las líneas de muestreo, cada sentido tiene también su propia antigüedad máxima, por ejemplo `roll_neg_max_age_ms`.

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

**Y**, **B** para aterrizar, **Vista**, **Menú** y la cámara solo actúan con el DJI Neo y el simulador. **A** y **X** funcionan con todos. Con MAVLink, para volar solo valen las palancas. Abrir una página inhibe los botones de vuelo salvo el desarme de ELRS. **Con control ELRS activo, mantener LB + RB durante 0,3 s solicita un desarme real incluso con el menú abierto.**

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

### Revisar el movimiento en local

En una [grabación en pareja](field-preview.md#grabar-en-pareja) con ELRS e imagen HDMI, Cometa puede guardar en `timeline.jsonl` la guiñada de la placa (`attitude_yaw_deg`), la antigüedad de la lectura al recibir la imagen (`attitude_age_s`, en segundos), su número de trama (`attitude_seq`) y si se cumplían las condiciones de mando centrado (`motion_centered`). El reloj de actitud es independiente del GPS y de la batería. Permite distinguir una lectura nueva de otra repetida. El momento de recepción local puede diferir del instante en que la cámara captó la imagen.

Ejecuta el ejemplo desde la raíz del código fuente con el [entorno de compilación](../CONTRIBUTING.md#preparar-el-entorno), `ffmpeg` y `ffprobe` disponibles. Sustituye `FOLDER` por la carpeta que contiene `clean.mp4` y `timeline.jsonl`.

```sh
cargo run --quiet -p cometa-core --example visual_replay --locked -- "FOLDER" > motion.csv
```

El ejemplo comprueba que coincidan el número de imágenes y sus tiempos. Cada imagen produce una fila. Los huecos de vídeo no tienen imagen propia y reinician el análisis, igual que los cambios de fuente o los descartes.

| Columnas | Lectura |
|---|---|
| `pts_ms`, `sampled` | Instante de presentación en milisegundos. Un 1 indica que se analizó la imagen y un 0 que se omitió por el intervalo de muestreo. |
| `dx`, `dy` | Desplazamiento del fondo como fracción del ancho y del alto. Positivo hacia la derecha y hacia abajo, respectivamente. Vacío si no hay estimación. |
| `confidence`, `support` | Calidad de la coincidencia entre 0 y 1 y número de zonas que la respaldan. La calidad no es una probabilidad. |
| `candidate` | Indicio visual del sentido del dron (`left`, `right` o `none`). |
| `state` | Resultado al contrastar la imagen con orientación y mando. Solo `possible_left` y `possible_right` indican un posible desplazamiento sostenido. |
| `repeated` | Un 1 indica que la miniatura de luminancia coincide con la última distinta. Puede ocurrir con la cámara quieta o con vídeo congelado. |
| `pairs`, `poses`, `dwell_ms` | Progreso de la observación actual hasta 4 pares de imágenes, 3 lecturas de orientación y 400 ms. |

El indicador de movimiento muestra estos tres contadores mientras reúne indicios. Cuando el fondo y los objetos cercanos se desplazan a distinta velocidad, Cometa comprueba que las zonas de la imagen coincidan en el sentido lateral. Un giro, una intervención del piloto o dos orientaciones distintas con el mismo número de trama interrumpen la observación. El aviso en ELRS es informativo. Una imagen sin aviso tampoco confirma que estés quieto.

Para obtener un resumen en JSON, añade `--summary` después de la carpeta y quita la redirección al CSV. Incluye las imágenes analizadas, la repetición más larga en milisegundos, los motivos de descarte y los episodios con aviso. `repeated` cuenta todas las repeticiones, incluso si el mando o el sensor impiden analizar el movimiento. Cada imagen analizada tiene un único estado en `states`.

Las grabaciones antiguas pueden dar un `candidate` aunque falten la guiñada, el reloj de actitud o el estado del mando. En esas imágenes analizadas verás `no_attitude`. El rumbo de desplazamiento del GPS (`heading_deg`) no sirve para saber hacia dónde apunta el morro. El ejemplo analiza una copia a 320 × 180, así que los resultados pueden diferir de los avisos en directo.

## El simulador

**F9** entra directamente en vuelo libre y vuelve a salir. También puedes empezar con `--demo` o elegir dron y escenario en **Conexión › Simulador**. Desconecta antes el dron y la capturadora. Todo funciona sin Internet. Las lecturas de la cabina son simuladas y al salir recuperas tus ajustes.

Para explorar otro lugar, sal de **F9** y entra en [Mapas › Sobrevolar](mapas.md#sobrevolar-una-zona-sin-dron). Descarga una zona y ensaya un plan con la cámara libre. Si hay calles guardadas, pulsa [Meteor75](mapas.md#meteor75-en-una-calle-guardada) para practicar con gas manual en el modelo del Taller. Al salir puedes [revisar el último ensayo en Blackbox](banco-usb.md#comparar-registros-sin-placa) y compararlo con un archivo local.

Para repetir un incidente, pulsa **F10** con el simulador activo y abre el [laboratorio de incidentes](autopilot.md#laboratorio-de-incidentes). Puedes cambiar una sola condición y comparar el resultado.

En **F7 › Simulador › Escenario** puedes elegir un interior durante el vuelo libre. Cambiar de sala te lleva a la H. El minimapa indica qué obstáculos quedan a tu altura.

- En el **Loft**, atraviesa la puerta de madera. Pasa entre la mesa del comedor y la lámpara, gira a la izquierda y vuelve junto a las ventanas.
- En el **Museo**, alinea los tres marcos de bronce. Hacia 1,6 m de altura puedes pasar por el centro. Regresa por la galería lateral.
- En el **Garaje**, sigue las flechas. La barrera ocupa de 1,05 a 1,20 m de altura. Deja espacio para las protecciones al cruzar por arriba o por debajo.

Activa **Hélices y aire** para oír cómo cambia el eco y distinguir un roce en el sofá de un golpe contra metal. La cámara WebGL 2 muestra reflejos en el suelo y desenfoque según el movimiento y la distancia. La cámara por software simplifica los materiales. El contacto con las plantas y los arcos se aproxima con volúmenes sencillos. **Cruza y frena** se practica en el **Taller**.

En **Autopilot** (F10), elige **Vuelo en interiores** para diseñar una ruta en el Taller, el Loft, el Museo o el Garaje. Selecciona **Directa** o **Circuito**, elige un punto y toca el plano para moverlo. También puedes ajustar este, norte y altura con los controles. **Añadir** inserta un punto tras el seleccionado, hasta ocho. El plano destaca los obstáculos a la altura elegida.

En **Cobre** puedes seguir el cauce seco entre paredes de arenisca. En **Alba** el valle se estrecha entre abetos y cumbres nevadas. En **Salina** puedes recorrer la costa y los islotes. Tocar el mar termina el intento. Los tres terrenos se generan localmente. Los retos puntuados conservan su circuito en El Encinar.

En **F7 › Simulador › Visibilidad**, prueba **Sol**, **Nubes**, **Niebla** o **Lluvia**. En la cámara WebGL 2 puedes subir sobre la niebla y mirar de nuevo al fondo del valle. Con lluvia, las gotas se inclinan con el aire y el movimiento de la cámara. La selección dura hasta cerrar la ventana y no modifica la adherencia ni el empuje.

Activa **Viento** por separado. El aire se desvía al encontrar una ladera y puede subir, bajar o formar remolinos tras la cresta. Con el sonido de vuelo activo, escuchas desde la zona de despegue. Las paredes cercanas producen eco y el relieve atenúa los motores cuando se interponen las rocas. Son aproximaciones para practicar.

En **F7 › Simulador**, elige **4K** para dibujar hasta 3840 × 2160 en pantallas compatibles con WebGL 2. La resolución se adapta al tamaño de la vista y al rendimiento. Al pausar un ensayo en 4K, la cámara recupera la resolución que permite la pantalla. La imagen para grabación y análisis sigue a 960 × 540. Con **F10** puedes [ensayar una maniobra en 3D](autopilot.md#preparar-y-empezar).

En **El Encinar** arrancas con el Neo a tres metros sobre la H. Sigue las rodadas y suelta la palanca antes de la encina para calcular la frenada. **Esc** o la cruceta hacia arriba abren la pausa. Puedes empezar en tierra en la misma H, quitar el viento o silenciar **Hélices y aire**. Tras una pausa o un cambio de mando, suelta las teclas y centra las palancas. Si se desconecta el mando que usas, pulsa **Continuar** para retomar la partida.

Para practicar la altura, elige **Meteor75, gas manual** en **El Encinar** y abre **F7 › Batería del simulador**. Ajusta la carga inicial entre el 50 % y el 100 %. Verás el gas y la tensión que estima el modelo al comenzar en estacionario, nivelado y sin viento. Pulsa **Empezar en tierra** para practicar el despegue o **Empezar de nuevo en el aire** para empezar a tres metros. Cambiar la carga solo prepara el próximo inicio. **Volver al claro** conserva la carga que quedaba. Al cerrar F9 se olvida la selección.

Mira **Vertical** junto a la altura. Un valor negativo indica que bajas. El gas se muestra con una décima y queda fijo al soltar. Prueba el mismo movimiento con dos cargas iniciales y observa cuánto tarda en cambiar la velocidad vertical. El simulador aproxima el ralentí y la respuesta de los motores. La referencia de estacionario es exclusiva del modelo de práctica.

En **F7 › Batería del simulador › Control de deriva**, elige **Centro** para empezar sin inclinación. **Izquierda** y **Derecha** aplican 0,8° de alabeo y ponen el cabeceo a cero. Puedes ajustar ambos ejes entre −2° y +2° en pasos de 0,1°. Los valores positivos inclinan el dron hacia la derecha y levantan el morro, respectivamente. Son sesgos del ejercicio y no se guardan en la placa.

Pulsa **Empezar**. Si marcaste **Empezar en tierra**, pulsa **T** para arrancar los motores simulados y sube con gas manual. Si empiezas en el aire, mueve una palanca para iniciar el ejercicio. Mantente cinco segundos seguidos sobre la H, a un máximo de 50 cm del centro y entre 2,75 y 3,25 m de altura. El punto representa tu posición respecto a la H. La línea indica hacia dónde te mueves y hasta dónde llegarías en 0,6 s a velocidad constante, recortada al borde del indicador. Ambos giran con el rumbo. La barra de la escala vertical señala el error de altura. El triángulo indica dónde estarías en 0,6 s si mantuvieras la velocidad vertical actual.

Al salir del margen o usar el freno se reinicia la cuenta. La pausa conserva el tiempo y muestra el gas tras la curva y las rpm de cada motor. A gas bajo, el modelo ajusta el ralentí según el motor más lento. Con el chasis apoyado también limita la inclinación. **Volver al claro** reinicia la puntuación y conserva la carga restante. Cierra el ejercicio con la **×** para quitar el sesgo y seguir en vuelo libre desde el mismo lugar.

En pausa, **Comparar la deriva** reproduce el siguiente segundo en tres copias del simulador. Una suelta los mandos. Las otras aplican un 20 % de alabeo a izquierda o derecha durante 0,2, 0,4 o 0,6 s y sueltan. La referencia es el rumbo al pausar. Los valores positivos indican la derecha. Mueve el cursor para comparar el cambio de altura, el desplazamiento lateral desde la pausa, la velocidad lateral y la distancia a la H. El primer cruce por cero indica cuándo se detiene o se invierte el movimiento lateral que ya había al pausar. El contacto con el suelo interrumpe el ensayo. Volver conserva tu posición inicial. Estas curvas solo describen el modelo del simulador.

En pausa, pulsa **Comparar el gas**. Las tres curvas parten de la misma posición, velocidad, batería y régimen de motores. Una suelta los mandos. Las otras suben o bajan la palanca de gas a medio recorrido y la sueltan. Prueba **Duración** con 0,2, 0,4 y 0,6 s sin salir de la pausa. La franja sombreada indica cuándo actúa la palanca. Mueve **Tiempo** para comparar el primer segundo. La gráfica mide cuánto subes o bajas desde la pausa. La tabla añade el gas, la velocidad vertical y la distancia horizontal a la H. Si ya bajabas al pausar, **Fin del descenso** marca el primer instante en que dejas de bajar y la altura perdida hasta entonces. Tocar el suelo no cuenta como recuperación. Una curva corta termina en el primer contacto al bajar, al chocar o al salir del control manual.

Tras un segundo de ejercicio, **Retroceder** recupera hasta tres segundos en pausa o después de un choque. También recupera la batería, las rpm y la puntuación de ese instante. Suelta los mandos y pulsa **Continuar** para probar otra corrección. La memoria se vuelve a llenar al volar.

En el **Taller**, cruza la puerta y prueba a pasar bajo la mesa. Con el **Meteor75, gas manual**, pulsa **T** o **Y** para arrancar los motores y añade gas poco a poco. Al soltar conservas el gas. **Angle** ayuda a nivelar y **Acro** mantiene la inclinación. Con el teclado, en esos dos modos, un toque corrige un poco y mantener la tecla lleva la palanca al tope. El Meteor y el taller carecen de vuelta automática a casa.

**Frenar en SIM** solo aparece en vuelo libre con **Meteor75, gas manual** o **Meteor75, Angle**. Una vez en el aire, centra el alabeo y el cabeceo mientras el dron aún se desplaza a más de 0,1 m/s. Pulsa el botón de la izquierda, que muestra la velocidad horizontal sobre el suelo. El simulador inclina el dron contra el desplazamiento durante un máximo de 3 s. Deja espacio para frenar.

Conservas el control del gas y la guiñada. Para cancelar de inmediato, mueve el alabeo o el cabeceo, o pulsa **Soltar freno**. La frenada termina al bajar a 0,1 m/s o menos, al pausar o al perder el mando. El freno no mantiene la posición y el viento puede volver a desplazar el dron. No está disponible en drones reales.

En esos dos perfiles, desde la cámara de a bordo, pulsa **Ver movimiento** en la barra inferior (el ojo en ventanas pequeñas). Compara el sentido que sugiere el vídeo con **Referencia SIM**, la velocidad lateral sobre el suelo que calcula el simulador en m/s respecto al morro. Abrir el panel no activa el freno.

Ya en el aire, puedes activar **Freno visual en SIM** para una sola frenada. Centra alabeo, cabeceo y guiñada. El simulador solo frena si el vídeo y el modelo coinciden en el sentido, la velocidad lateral supera 0,15 m/s y representa al menos el 60 % de la velocidad horizontal. Tú controlas el gas. Tras la frenada tendrás que volver a activar la opción.

Cerrar el panel, pausar o usar **Frenar en SIM** desactiva la opción pendiente. Si la frenada ya ha empezado, pulsa **Soltar freno**, mueve el alabeo o el cabeceo, o pausa la simulación para interrumpirla.

Cada dron enseña su cámara. La del Neo va estabilizada y no curva las líneas. La del Meteor es un ojo de pez fijo: el horizonte se dobla hacia los bordes, la imagen se emborrona al girar deprisa y el sol la vela cuando da de frente.

Rozar las hojas frena el dron. A partir de unos 250 m de la H hay árboles que son solo decorado y se atraviesan. En Windows, el mando vibra con cada golpe. Si uno para los motores, **Intro**, **A** en el mando o **Volver al claro** (en el Taller, **Volver a la H**) te devuelven a la H con la batería que te quedaba. El Meteor solo avisa de la batería baja y de la geocerca: bajar es cosa tuya hasta que queda un 3 %.

Con **C** o **Desde tierra** en la pausa, observa desde el lugar de despegue cómo cambia el sentido de los mandos al encarar el dron hacia ti. Esta vista requiere WebGL y vuelo libre. Los retos, las prácticas guiadas y el análisis de vídeo utilizan la cámara de a bordo. **F8** despeja el visor. Al pulsar la cifra de imágenes por segundo verás las mediciones del dibujo.

Abre **Retos** desde la pausa o la selección de dron. Puedes rodear la encina, seguir al caminante o aterrizar en la H con viento lateral. Cada intento empieza cuando mueves los mandos por primera vez. **En plano** es la parte del recorrido con el motivo encuadrado, a la distancia y la altura pedidas y sin tocar nada. **Repasar** muestra tu recorrido y **Ensayar el tramo** te permite repetir una parte sin sustituir la marca de la sesión, que se conserva hasta que cierras Cometa. Más ejercicios en [Aprender sin dron](field-preview.md).

En **Repasar**, la línea discontinua verde muestra tu **Mejor intento anterior** en las mismas condiciones. Si superas la marca, puedes compararte con la que acabas de batir. Usa el interruptor para ocultar la línea sin mover el cursor. Los ensayos de un tramo quedan fuera de la comparación.

### Cruza y frena en el Taller

En **Conexión › Simulador**, elige **Meteor75, gas manual** y **Taller**. Entra en vuelo libre, abre la pausa con **Esc** o la cruceta hacia arriba y pulsa **Cruza y frena**. Empezarás en tierra sobre la H. La barra inferior muestra la altura, una pista y el avance de cada paso.

1. Pulsa **T** o **Y** y sube el gas poco a poco. Mantente sobre la H durante un segundo, entre **0,7 y 1,7 m** de altura.
2. Cruza despacio por el centro de la puerta naranja dentro de esa franja. Empieza a frenar al pasar por el marco.
3. Quédate en el aire frente a la mesa durante un segundo, entre **4,6 y 5,8 m** al norte de la H. Si te mueves demasiado, vuelve a estabilizarte para completar el segundo.

La pausa conserva el avance. Al continuar, centra las palancas y suelta las teclas. Si rozas un obstáculo, llegas hasta la mesa o aterrizas antes de terminar, verás una pista. **Reintentar** te devuelve a la H en tierra. **Vuelo libre** hace lo mismo y cierra el ejercicio.

En la pausa o al terminar, pulsa **Repasar**. El recorrido llega hasta el primer contacto si has chocado. Como el ejercicio solo mide si lo consigues, la comparación usa el **Primer intento completado** con el mismo modo de mando, Angle o Acro. Los recorridos solo se guardan mientras Cometa sigue abierta.

Solo se evalúa el movimiento del Meteor simulado. Tú llevas los mandos. Completarlo no comprueba el enlace de radio ni la respuesta del dron real.

## Dónde se guardan los datos

Los vuelos (vídeos, fotos, CSV, informes, avistamientos, posiciones y misiones) van a la carpeta de vuelos, que se elige al arrancar en este orden:

1. `flights_dir_override` en `settings.json`.
2. La variable `COMETA_FLIGHTS`.
3. Una memoria o disco extraíble, en su carpeta `cometa`.
4. `Documentos\cometa-rs` en Windows y `~/.cometa-rs` en Mac.

Los ajustes, las credenciales, los perfiles, las asignaciones de mando (`mandos.json`) y los registros están en `%LOCALAPPDATA%\cometa-rs` (Windows) o `~/.cometa-rs`. Los modelos, en `models` junto a `cometa.exe` o en `~/.cometa-rs/models`; `COMETA_MODELS_DIR` cambia la carpeta.

Mientras conoce la posición del dron, Cometa la guarda en `ultima-posicion.json` y `posiciones-AAAA-MM-DD.csv`, útiles para buscarlo. Al parar una sesión con el Neo escribe además un informe `informe-*.md`. **Ajustes › Sistema › Abrir la carpeta** te lleva a tus datos.
