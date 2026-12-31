# Preguntas frecuentes

[Instalación](instalar.md) · [Controles y ajustes](uso.md) · [Antes de volar](primer-vuelo.md)

## Drones y conexión

### ¿Qué drones son compatibles?

En **Conexión**, **Tipo de dron** ofrece DJI Neo, BETAFPV, MAVLink, Betaflight y Simulador. El DJI Neo es el único probado con el dron real y en tierra, con versiones anteriores. Los demás enlaces son experimentales. El [banco USB de Betaflight](banco-usb.md) mide el nivel al conectar y pide dos confirmaciones para calibrar el acelerómetro en la placa compatible. Consulta las [pruebas de cada enlace](DRIVERS.md).

### No encuentro mi DJI Neo

Si el mando DJI RC-N3 está enlazado al Neo, el dron usa su enlace propio y Cometa no puede verlo. Apaga o desenlaza el mando y reinicia el dron. En Mac, además, concede **Ubicación** a Cometa: [comprobar la conexión](macos.md#comprobar-la-conexión-en-tierra).

### ¿Cómo pruebo Cometa sin dron?

En **Conexión**, elige **Simulador** y pulsa **Volar**, o pulsa **F9**. Funciona sin Internet. **Esc** abre la pausa y **F9** sale.

## Volar

### ¿Por qué arranca siempre en Seguro?

Es deliberado. Con **Seguro** puesto ves vídeo y telemetría, pero las palancas no llegan al dron, y no se recuerda entre sesiones. Para volar, púlsalo en la cabina: pasa a **Mandos activos**. Los controles esperan 0,25 s con las palancas centradas y los botones sueltos. Solo el simulador arranca sin él.

### No puedo despegar

El motivo sale en la cabina. Revisa el seguro, las palancas centradas, la batería, el enlace y los satélites. **Sin punto de casa** significa que no hay un origen confirmado para volver. Si vuelas con teclado, pulsa **T** con las teclas de vuelo sueltas hasta ver **Teclado comprobado**.

### ¿Puedo volar sin GPS?

Sí, pero Cometa pide confirmación en cada despegue, también al volver a subir, y no la guarda. Sin GPS el dron no vuelve solo y no se vigila la distancia. El botón **Y** del mando no lo confirma: usa el botón de la pantalla. Por defecto espera 12 satélites durante 10 s; se cambia en **Ajustes › Seguridad**.

## Mando y teclado

### El mando no responde

Con el dron desconectado, abre **Ajustes › Mando** (**F5**) y pulsa **Comprobar**. En la Legion Go, **El mando no responde** indica que los sensores detectan movimiento mientras Cometa sigue leyendo las palancas centradas. Puede influir el modo de escritorio, Steam Input o Legion Space. Los botones traseros de la Legion no están asignados.

Si el mando funciona en Windows y falla en el simulador, cierra Cometa y ejecuta `cometa.exe --demo-xinput`. Deja conectado un solo mando XInput y suelta las palancas, los gatillos y los botones. Esta sesión usa la distribución estándar en el simulador y sus menús, sin cambiar tu perfil. Si cambias de ventana, vuelve a centrar las palancas. **F9** cierra la aplicación. Esta prueba no valida el control de un dron real.

Desde la 2.3.1, Cometa usa XInput directamente en el inicio y el simulador de Windows con el mando integrado de la Legion Go original (17EF:61EB). Deja conectado solo ese mando, usa la distribución estándar y suelta palancas, gatillos y botones al entrar o cambiar de ventana.

Desde la 2.3.2, si los sensores detectan movimiento pero XInput sigue a cero, en Inicio o en Ajustes › Mando verás la opción **Abrir Legion Space** si se encuentra la instalación de Lenovo. Al volver, suelta los controles y repite la prueba. En Legion Space puedes activar **Configuración › General › Sistema › Entrar automáticamente en Legion Space después del arranque**. El botón solo abre la aplicación de Lenovo desde Inicio. No enciende físicamente un mando apagado ni reinicia la entrada durante una sesión.

Desde la 2.3.2, la vista de vídeo y el control manual ELRS también usan XInput con ese mando. Al conectar, Cometa espera una lectura centrada con todos los botones y gatillos sueltos. Si pierde la lectura, bloquea el control hasta reconectar la radio en tierra. Los perfiles personalizados conservan su configuración.

**Prueba local sin radio.** Con el dron sin batería y la radio desconectada, abre **Inicio → F5 → Comprobar**. Busca «Mando ELRS sin radio». Suelta los controles, mueve solo la palanca indicada hasta el extremo que pide la pantalla y suéltala. El lector de ELRS verifica el mínimo de gas con los demás ejes centrados y la vuelta al centro. La prueba general de botones y ejes va por separado. Si falta el aviso de ELRS o se interrumpe la lectura, esa parte queda sin verificar.

Esta prueba no comprueba el transmisor, el receptor, la pérdida de enlace ni la respuesta del dron. No autoriza el vuelo ni guarda un permiso para armar. Consulta los límites del [banco USB](banco-usb.md) y del [control manual ELRS](primer-vuelo.md#elrs-armado-y-gas).

Si el mando se desconecta en vuelo, Cometa no cambia sola al teclado. Con ELRS solicita desarmar sin preguntar. Si el dron recibe la orden, los motores se paran y el dron cae.

### ¿Cómo salgo de Cometa?

**Esc** no la cierra: vuelve un paso. Sal con el botón de la ventana, **Cmd+Q** o **Alt+F4**, **Ajustes › Sistema › Salir de Cometa** o, en pantalla completa, el botón de arriba a la derecha. **F11** quita la pantalla completa.

### ¿Se puede agrandar la interfaz?

Sí, en **Ajustes › Sistema**, **Tamaño de la interfaz**, hasta donde quepa en la ventana. El idioma se cambia al lado.

## Vídeo

### Se ve a bloques, congelado o en negro

- Con bloques o imagen congelada, Cometa descarta las imágenes dañadas y pide una nueva. Espera a que se estabilice antes de despegar. **K** la pide a mano.
- Si nunca llega vídeo en Windows, ejecuta otra vez el [instalador](instalar.md) o extrae el ZIP entero.
- Con una capturadora, revisa el permiso de cámara y que la fuente elegida en **Conexión** sea la correcta.

### ¿Usa la tarjeta gráfica?

El vídeo del dron empieza por CPU. A la vez, Windows y Mac prueban la GPU y solo cambian si da abasto. Para forzar CPU, abre Cometa con `--sw-decode` o define `COMETA_FORCE_SW=1`.

La visión es aparte. En Mac, los modelos YOLO usan la gráfica. En Windows va por CPU hasta que [descargas la pieza de la tarjeta gráfica](instalar.md#visión-con-la-tarjeta-gráfica-en-windows).

### Visión dice que no está disponible

Los instaladores traen ONNX Runtime; los modelos se descargan aparte en **Visión › Modelos**. Si un modelo falla, ábrelo y usa **Comprobar el archivo** o **Probar con una foto**. El térmico BAMBI hay que importarlo con **Importar un modelo ONNX**. Más en [vision.md](vision.md).

## Instalar y actualizar

### SmartScreen bloquea el ejecutable

No lleva firma Authenticode. Comprueba la descarga con su [SHA-256](instalar.md#2-verificar-el-sha-256) y pulsa **Más información** y **Ejecutar de todas formas**.

### No se abre y habla de WebView2

WebView2 es la pieza de Microsoft que dibuja la interfaz. Acepta la descarga que te ofrece Cometa, instálalo y vuelve a abrirla.

### No puedo actualizar

El botón se apaga con el simulador, una grabación, un dron, un vídeo externo o el banco USB en marcha, y con una ruta sin guardar; debajo pone el motivo. En Mac la actualización es [manual](macos.md#instalación-en-mac).

### Sale «GitHub limita las consultas»

GitHub limita las consultas anónimas por dirección IP. Espera un rato. La consulta al abrir se apaga en **Ajustes › Sistema**, **Buscar al abrir Cometa**.

### Tras actualizar el dron ya no aparece

El actualizador de Windows solo cambia `cometa.exe`. Instala el Setup completo de esa versión o extrae todo el ZIP.

## Datos, privacidad y ayuda

### ¿Necesita Internet?

Para volar y para el simulador, no. La usa, si se lo pides o lo dejas activado, para:

- descargar modelos y mapas;
- buscar actualizaciones (GitHub ve tu IP);
- situarte por la IP cuando no hay GPS (**Ajustes › Espacio aéreo**, activado por defecto, con ipwho.is o ipapi.co);
- la meteorología, las zonas de [ENAIRE](ENAIRE.md) y el tráfico [ADS-B](ADSB.md);
- un asistente con un proveedor de IA en línea. Solo envía lo que marques en **Qué puede ver**. Con **Solo Cometa** no sale nada;
- la [nube](COMETAPP-CLOUD.md), si vinculas el equipo.

### ¿Dónde están mis vídeos, fotos y vuelos?

En la carpeta de vuelos: `Documentos\cometa-rs` en Windows, `~/.cometa-rs` en Mac, o una unidad extraíble si hay una conectada al abrir. **Ajustes › Sistema › Detalles** enseña la ruta. Para fijar otra, escribe `flights_dir_override` en `settings.json` con Cometa cerrada, o define `COMETA_FLIGHTS`. La lista de archivos está en [uso.md](uso.md).

Un disco de red no cuenta como unidad extraíble.

### ¿Por qué la carpeta se llama cometa-rs?

Es el nombre antiguo y se conserva para no perder datos. Los ajustes están en `%LOCALAPPDATA%\cometa-rs` o `~/.cometa-rs`.

### ¿Puedo ver mis vuelos desde el móvil?

Sí, con el [panel web](PANEL-WEB.md) en tu red o con la [nube](COMETAPP-CLOUD.md), que es opcional. Los dos son de solo lectura. Se activan en **Ajustes › Panel web y nube**. El panel en red local va sin HTTPS: úsalo en una red de confianza.

### ¿Autopilot pilota mi dron?

No. **Sígueme**, **Vigilar**, **Buscar** y **Órbita** solo mueven el dron del simulador. Si conectas un equipo, Autopilot pasa a **Solo observación**. [Guía](autopilot.md).

### ¿Puedo ensayar sobre una calle concreta?

Sí. En la versión en desarrollo, con el simulador cerrado y sin un dron conectado, abre **Mapas** y pulsa **Sobrevolar**. El visor usa mapas guardados y una cámara virtual. Las fachadas son aproximadas y pueden faltar edificios y otros obstáculos. Los controles y la física del Meteor75 se practican en el Taller de **F9**. [Guía de mapas](mapas.md#sobrevolar-una-zona-sin-dron).

### ¿Por qué la emisión no llega a mi servidor?

Cometa solo emite RTMP a un programa de este mismo equipo (`rtmp://127.0.0.1`; `localhost` no vale), como OBS, y nunca en vuelo. Para llegar a internet, que lo reenvíe ese programa. [Emisión](EMISION.md).

### ¿Por qué mis ajustes han vuelto a los de fábrica?

Cometa no pudo leer `settings.json`, casi siempre por un error al editarlo a mano. Lo avisa al abrir y guarda ese archivo como `settings.json.bak` en la misma carpeta. Para recuperarlo, cierra Cometa, corrige la copia y ponla en su sitio. Hasta entonces, revisa los límites y los ejes invertidos antes de volar.

### ¿Cómo pido ayuda?

En **Ajustes › Registro** (**F3**) tienes **Copiar**, **Guardar** y **Enviar diagnóstico**. El texto sale sin claves, redes ni números de serie, y las coordenadas van redondeadas a dos decimales (alrededor de 1 km). Enviar abre una incidencia de GitHub y la mandas tú: revísala antes. Di qué estabas haciendo y el mensaje de error.

Si Cometa se cierra de golpe, mira `crash.log` en la carpeta de ajustes, junto a `cometa.log` (**Ajustes › Sistema › Abrir la carpeta**).
