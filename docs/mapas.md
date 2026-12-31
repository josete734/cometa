# Mapas

[English](#english)

En **Mapas** buscas un sitio, guardas la zona para verla sin conexión, preparas una ruta, comparas dos mapas y calculas cuánto verde tiene una foto. Ábrelo desde la barra lateral o con **Mayús+M**. **Volver a la cabina** te devuelve al vuelo y **Ocultar el panel** deja más sitio al mapa.

Los mapas solo dibujan lo que hay en este equipo. Internet se usa al descargar.

![Mapas en Explorar, centrado en El Encinar, con los mapas guardados en el panel](img/app/map-es.webp)

## Moverse por el mapa

| Con | Acercar y alejar | Desplazar |
|---|---|---|
| Trackpad de Mac | Dos dedos arriba o abajo | Haz clic y arrastra |
| Dedo | Pellizca con dos dedos | Arrastra |
| Ratón | Rueda | Arrastra |
| Teclado (con el mapa enfocado) | **+** y **−** | Flechas |
| Mando | Botones **Acercar** y **Alejar** | Con el mapa enfocado, **A** lo coge, la cruceta lo mueve y **B** lo suelta |

Si el mapa queda girado, **Norte arriba** lo endereza. La cruceta también mueve el foco entre botones; **A** pulsa y **B** vuelve.

El botón **Capas** cambia el fondo (**Mapa**, **Foto aérea**, **Topográfico**, según lo que tengas descargado) y enciende el **Relieve**, las **Zonas de ENAIRE** y el **Tráfico aéreo**. **3D** (**Ver en 3D**) inclina el mapa; la forma del terreno sale del relieve guardado. Las zonas y el tráfico se preparan en [ENAIRE](ENAIRE.md) y [ADS-B](ADSB.md).

## Explorar

- **Buscar un lugar**: escribe un pueblo, un país o unas coordenadas, como `40.4168, -3.7038`, y pulsa **Intro**. Funciona sin conexión. Están todos los pueblos de España y, del resto del mundo, los de más de 5.000 habitantes; valen también sus nombres en los idiomas de Cometa. Si uno no sale, usa sus coordenadas.
- **Ir a**: **Dron**, **Tú**, **Despegue** y **El Encinar, el campo del simulador**. Si un sitio no tiene posición, debajo dice qué falta. Sin posición en vivo aparece **Última posición del dron**, con la hora y la altura de la última vez.
- **Aquí**: toca un punto (un toque corto, sin arrastrar) o pulsa **Marcar el centro del mapa**. Verás las coordenadas (puedes copiarlas), a qué distancia está de ti, la **Altitud del terreno** (si tienes relieve), el **Viento** (si has activado el tiempo) y las zonas de ENAIRE de ese punto. No tener zonas en los datos no significa que se pueda volar.
- En **Mapas guardados**, pulsa una capa para ir a su zona. **Cerca de** indica la localidad más poblada del catálogo local en un radio de 3 km alrededor del punto de la capa. Si no hay ninguna, la etiqueta se omite. Es una referencia aproximada y funciona sin Internet. **Borrar el mapa** pide confirmación.

### Exportar una foto como imagen

En las fotos aéreas y los topográficos guardados, **Exportar como imagen** pide una carpeta y escribe una imagen (JPG o PNG) por cada hoja. Junto a cada una van `.pgw`, `.jgw` y `.prj` (EPSG:3857) para abrirla georreferenciada en un programa como QGIS.

## Descargar

1. Elige **Qué zona**: **Lo que ves** (mueve el mapa; se guarda lo que quede en el marco), **La ruta** (300 m a cada lado de la ruta del plan) o **España** (solo calles y caminos).
2. Marca **Qué guardar**: **Calles y caminos**, **Foto aérea**, **Topográfico** y **Relieve**. Cada uno dice cuánto ocupa. **Ya lo tienes** significa que no hace falta bajarlo.
3. Elige el **Nivel de detalle**: **Básico**, **Normal** o **Máximo**. En **Más opciones** puedes fijar el tamaño y el formato de las fotos y el detalle de calles y relieve.
4. Pulsa **Descargar**. Puedes parar con **Cancelar la descarga**; lo que ya ha llegado se queda.

Si una parte falla, las demás siguen y al final se dice cuál y por qué. Si la zona es demasiado grande o no cabe en el disco, acércate o baja el detalle.

## Sobrevolar una zona sin dron

1. Con el simulador cerrado y sin un equipo conectado, abre **Mapas › Explorar**. También puedes entrar por **Conexión › Simulador › Sobrevolar un mapa**.
2. Marca un punto y pulsa **Sobrevolar**. Sin marca, la cámara parte del centro del mapa. Para probarlo sin descargar nada, elige **El Encinar** en **Ir a**.
3. Si falta el mapa, pulsa **Preparar descarga**. Cometa selecciona calles al nivel 15, foto aérea y relieve. La línea blanca abarca una hoja centrada en el punto. El panel indica la anchura aproximada en el terreno. Mover el mapa mantiene esa selección hasta que pulses **Usar el marco del mapa**.
4. Revisa el espacio y pulsa **Descargar**. La selección por sí sola no usa Internet. Cuando tengas la foto o las calles, pulsa **Sobrevolar**. En **Mapas guardados**, el icono del dron junto a una foto aérea o una zona de calles abre el visor directamente, sin mover tu marca.

La cámara arranca a 35 m. Las flechas avanzan, retroceden y giran. **Re Pág** y **Av Pág** cambian la altura entre 2 y 180 m. Los botones inferiores también permiten desplazarse de lado. Arriba puedes alternar entre la foto y las calles, ocultar los edificios y mirar hacia delante o hacia abajo. **Esc** o **B** cierra el visor.

Para mirar a pie de calle, baja a **2 m** en un espacio abierto y pulsa el ojo hasta ver **7°**. Prueba también a ocultar la foto aérea. En el mapa de calles detallado, la anchura de las calzadas se estima por el tipo de vía y se ocultan los tramos marcados como túneles. La textura del suelo al mirar de cerca es decorativa. Las órbitas y los barridos de la cámara mantienen esa altura. Al ensayar un plan se conserva el mínimo visual de 6 m.

Pulsa **12 m/s** para pasar al **modo de precisión**. La cámara acelera y frena con suavidad, avanza hasta 3 m/s y permite afinar el giro junto a una fachada o una diana. Pulsa **3 m/s** para volver. El cambio detiene la cámara. Si usas un mando físico, vuelve a activarlo y centra las palancas. Este ajuste dura hasta que cierres el visor.

En una pantalla táctil, pulsa el icono de la mano para activar **Palancas táctiles**. En **Modo 2**, la izquierda gira y cambia la altura. La derecha avanza, retrocede y se desplaza de lado. En **Modo 1** se intercambian solo los movimientos verticales. Mueve los dos pulgares a la vez y suelta para frenar. El visor empieza con el modo de tus ajustes. Cambiarlo aquí solo afecta a esta cámara.

Cuando Cometa detecte el mando, pulsa **Mando de la cámara** y centra las dos palancas hasta que el botón se ilumine en azul. Funciona incluso si elegiste **Teclado** en **Mando o teclado** y conserva esa selección para el vuelo. El mando físico respeta el modo y las cuatro inversiones de **Ajustes › Vuelo › Palancas**. En **Modo 2** la izquierda controla el giro y la altura, y la derecha el avance y el desplazamiento lateral. En **Modo 1** se intercambian las dos palancas completas. El selector del visor solo cambia las palancas táctiles. Si cambias de mando, la ventana pierde el foco o dejan de llegar datos, vuelve a pulsar el botón y centra las palancas.

Abre el **Plano de orientación** abajo a la izquierda. El norte está arriba, la flecha blanca marca el rumbo y el círculo tiene 50 m de radio. En cámara libre, la marca azul indica el origen o su dirección si queda lejos. En una ruta verás los puntos próximos y el punto activo en ámbar.

Si la vista va a tirones, apaga **Relieve en 3D**. El suelo se dibuja plano y los edificios siguen en pie. El margen sigue saliendo del perfil del terreno. En el modo de ahorro de energía el visor empieza con el terreno plano.

Si se pierde la imagen por un fallo gráfico, el visor detiene el recorrido. Pulsa **Reintentar** para volver a cargar el mapa en la última posición. La reproducción y el circuito esperan a que los reanudes.

Con la foto aérea de detalle y la cámara inclinada, **Árboles simulados** dibuja vegetación a partir del color y la textura de la imagen guardada. Puedes desactivarla con el botón del árbol. Empieza apagada en ahorro de energía y al ensayar un plan. Las copas son decorativas. El color de una cubierta puede parecer follaje y una sombra puede ocultar un árbol. Sus alturas se simulan donde faltan datos LiDAR. Las copas nunca intervienen en el frenado ni en el cálculo de rutas.

Las fachadas usan contornos del mapa y ventanas decorativas. Si falta la altura del tejado o es igual o inferior a la base, Cometa estima que está a 7 m del suelo o 3 m sobre la base, lo que sea mayor. Al acercarte con el detalle activado, verás estos volúmenes en gris, con juntas que ayudan a percibir el movimiento y sin ventanas. La textura es decorativa. El dibujo y el cálculo de proximidad respetan el hueco inferior de las partes elevadas. Cometa lee también los contornos guardados bajo la cámara y detrás de ella, aunque no estén a la vista. Durante la lectura se detiene el avance. **Vista parcial** indica que pueden faltar contornos cercanos. La cámara libre intenta guardar 1 m de separación respecto a los edificios cargados y permite salir si alguno aparece a su alrededor. Pueden faltar edificios y no hay detección de cables, árboles, vehículos u otros obstáculos. La cámara libre se detiene al soltar los mandos. Para practicar con inercia y gas manual, elige **Meteor75** o entra en el [Taller de F9](uso.md#el-simulador).

### Meteor75 en una calle guardada

En la versión en desarrollo puedes ensayar con la física del Meteor75 Pro de F9 sobre calles descargadas. Cierra F9 y desconecta el equipo. La sesión utiliza una copia del modelo en el ordenador, sin enlace con una aeronave. Si se cortó un enlace en vuelo, consulta [cuándo se desbloquean las prácticas](autopilot.md#con-un-equipo-conectado).

1. En **Mapas guardados**, abre el sobrevuelo de una zona con calles de nivel 15. Si solo tienes una foto aérea, prepara una zona con **Descargar › Preparar sobrevuelo 3D**. Elige un espacio abierto y orienta la cámara libre hacia la calle.
2. Pulsa **Meteor75** junto a **Barrido**. El visor muestra los edificios y espera a que se dibuje el mapa. Empiezas en el aire, con gas de estacionario y una batería virtual llena. Se conserva el rumbo de la cámara y la altura inicial se limita a 3–78 m para dejar margen.
3. Elige **Angle** para que se nivele al soltar o **Acro** para practicar el control de giro. Pulsa **Empezar**. En ambos modos tú mantienes la altura. Prueba pulsaciones cortas. El gas se queda donde lo dejas y el punto de estacionario cambia al descargarse la batería.

| Mando | Modo 2 | Modo 1 |
|---|---|---|
| Gas | W / S | ↑ / ↓ |
| Avanzar y retroceder | ↑ / ↓ | W / S |
| Giro | A / D | A / D |
| Alabeo | ← / → | ← / → |

**Gas suave** empieza activado. Puedes cambiarlo antes de empezar o en pausa. Con la palanca a fondo el gas varía 20 puntos por segundo en ambos sentidos. Si lo desactivas, baja a 35 puntos por segundo y sigue subiendo a 20. Esta selección pertenece al mapa. Los ajustes del mando real y de F9 se mantienen.

Puedes usar **Palancas táctiles** o activar un mando y centrarlo. Pulsa **Pausar**, **Esc** o **B** para detener el reloj. Un segundo **Esc** devuelve la cámara al punto de partida. Si la ventana pierde el foco o el mando deja de responder, vuelve a pulsar **Reanudar** cuando estés listo. **Repetir** prepara otra salida desde el mismo sitio.

Antes de empezar o en pausa, elige **FPV** para mirar al frente o **Terreno** para ver la calle bajo el dron. FPV suma los 25° de la cámara del Taller a la inclinación del morro. Terreno apunta 14° hacia abajo con el dron nivelado. El visor cartográfico necesita mantener el suelo a la vista. Limita la inclinación de la cámara a 85° desde la vertical, incluso si el dron mira hacia arriba. El indicador central conserva el alabeo y el cabeceo del modelo.

**Reto de estacionario.** Intenta mantener la posición inicial 10 segundos seguidos. El margen horizontal es de 1 m y el vertical de 0,5 m sobre o bajo la altitud de partida. Para que cuente, la velocidad horizontal debe ser como máximo 1 m/s y la vertical 0,5 m/s en valor absoluto. Bajo el contador, ↔ mide la distancia al centro y ↕ la diferencia de altura con el inicio. Si te pasas, una pista en ámbar te indica qué corregir. El reloj se detiene en pausa y vuelve a cero si sales del margen. La mejor marca de ese intento aparece al pausar o terminar. Puedes alejarte para seguir practicando libremente.

A 80 m del origen verás en ámbar la distancia en línea recta al inicio. El ensayo se detiene si sales del radio de 100 m, bajas de 2 m o superas 80 m sobre el terreno, faltan datos del mapa o te acercas a menos de 1 m de un edificio modelado. Si la causa es un edificio, el aviso indica la altura de su tejado respecto al suelo y señala las estimaciones. Arriba a la izquierda se muestra la altura del dron sobre el terreno que tiene debajo, también en las pendientes. La tensión se marca en ámbar cuando la lectura filtrada baja a 3,45 V. El ensayo termina al 3 % de la batería virtual.

Si falla una lectura local, el visor la intenta de nuevo. Pulsa **Repetir** para reintentar las que se hayan agotado. Si el relieve no llega a cargarse, **Probar sin relieve** inicia una práctica sobre un plano. Si faltan calles detalladas, elige otro punto o descarga de nuevo la zona.

Los árboles dibujados, los cables, las personas y los vehículos de la foto no forman parte del cálculo. Las alturas y los contornos pueden estar incompletos. El ensayo no confirma que se pueda volar por un hueco real.

Tras un cuarto de segundo de práctica, pausa y pulsa **Terminar y revisar en Blackbox** para abrir los mandos y sensores de ese intento. También puedes salir y usar **Último ensayo** en [Conexión › Simulador › Blackbox](banco-usb.md#comparar-registros-sin-placa). Los datos se conservan en memoria hasta sustituirlos, olvidarlos o cerrar la interfaz. No se guarda la posición.

### Alturas LiDAR en España

Para comparar la misma calle con dos fuentes de altura, abre **Descargar › Preparar sobrevuelo 3D** sobre una zona pequeña de España, sin equipo ni simulador conectado. En **Qué guardar**, marca **Alturas LiDAR**. Es opcional y viene desmarcado. Se ofrece para una hoja centrada de 250 a 1000 m en la proyección del mapa. El panel indica la distancia sobre el terreno. No se ofrece para rutas, marcos móviles ni para todo el país.

- Al pulsar **Descargar**, el servicio del IGN recibe los límites de la hoja para consultar dos capas del [modelo digital de superficie normalizado](https://pnoa.ign.es/pnoa-lidar/modelo-digital-de-superficie-normalizado), edificación y vegetación. Si solo te faltan estas alturas, desmarca las otras capas. Cambiar de recuadro requiere volver a elegirlas.
- Mientras se descarga la zona, puedes desmarcar **Alturas LiDAR**. Cometa omite esa parte si aún está en espera e interrumpe la descarga si ya ha empezado. Las otras capas siguen. El IGN puede haber recibido ya el recuadro. Para volver a pedir las alturas, inicia otra descarga.
- Con la zona guardada, entra en **Sobrevolar**. Pulsa **LiDAR** para comparar la vista. Se detiene la reproducción o el circuito mientras cambian los edificios. Para ver fachadas hacen falta calles de nivel 15. Para ver árboles usa la foto de detalle, inclina la cámara y activa el árbol.
- El visor intenta completar las alturas que faltan en los edificios y ajustar las copas simuladas. El [servicio del IGN](https://wcs-mds.idee.es/mds?SERVICE=WCS&VERSION=2.0.1&REQUEST=GetCapabilities) utiliza la primera cobertura LiDAR. La foto puede ser más reciente. Si faltan muestras o discrepan las alturas bajo una copa, el árbol conserva su altura simulada. La capa no interviene en la altitud del terreno, el margen del plan ni los mandos de vuelo.
- En **Explorar › Mapas guardados**, puedes borrar **Alturas LiDAR** por separado. La foto, las calles y el relieve se conservan.

### Órbita y barrido sobre el mapa

En cámara libre, sitúate **encima** del lugar que te interesa. Si miras hacia delante, pulsa el botón del ojo hasta ver **90°** para comprobar qué tienes debajo. Al mirar la foto desde arriba se ven los tejados originales y, si están activados, los contornos de los edificios.

- **Órbita** mantiene la vista hacia el centro mientras da una vuelta. Pulsa **Radio** para cambiar entre 20, 40 y 80 m.
- **Barrido** mira hacia abajo y recorre cinco pasadas. Pulsa **Ancho** para elegir 40, 80 o 160 m. Los giros de cada extremo necesitan otros 5, 10 o 20 m, respectivamente.

Pulsa **Reproducir** para empezar. Puedes invertir el sentido, cambiar la velocidad o avanzar y retroceder 5 segundos. El botón de cuatro flechas recupera la posición de la cámara libre. Estos movimientos no crean puntos en el plan, no hacen fotos y no calculan la cobertura de una cámara real.

Para entrenar sin preparar un plan, pulsa **Practicar a mano** si todo el recorrido cabe en el mapa guardado. En la órbita hay cuatro dianas, una por cuarto de vuelta. En el barrido hay nueve, en los extremos de las pasadas después de salir. Se puntúa la parada en cada diana. Puedes elegir cómo llegar. Al salir del circuito recuperas la posición de la cámara libre y el instante de la reproducción.

### Ensayar una ruta

En **Planificar**, añade al menos dos puntos separados y pulsa **Ensayar ruta**. La cámara sigue el trazado a la velocidad del plan, incluidas las esperas. El icono de cámara indica una marca de foto. No se hace ninguna captura. Puedes pausar, arrastrar la barra, saltar de punto y cambiar entre 1×, 2×, 4× y 8×.

Las franjas ámbar indican tramos sin cobertura conocida de calles o foto. La reproducción se detiene al llegar a uno. El botón ámbar salta al tramo siguiente con mapa si lo hay. **Preparar descarga** selecciona el corredor de la ruta.

La cámara también se detiene al entrar en un edificio dibujado. Puedes retroceder para ver por dónde llega, saltar al punto siguiente u ocultar los edificios para continuar. El plan queda intacto.

**Altura del plan** se mide desde el despegue. **Margen sobre el terreno** se toma del perfil calculado para ese plan. Un guion indica que falta información. La cámara se mantiene al menos a 6 m sobre la representación del terreno incluso si el margen de la ruta es inferior o negativo. Este ensayo local no certifica que se pueda volar ni envía una misión.

### Circuito de precisión

En **Ensayar ruta**, pulsa la diana **Practicar a mano** y elige **Empezar a practicar**. Recorre los puntos con las flechas, las palancas táctiles o un mando. La diana azul indica el próximo destino, incluso a través de un edificio. La flecha inferior señala la dirección. El segundo número indica cuánto subir o bajar. El anillo se vuelve verde al frenar en la zona.

- Mantente **1 segundo** a 3 m o menos en horizontal, a 2 m o menos de la altura indicada y a un máximo de 1,5 m/s. La precisión horizontal aporta hasta 50 puntos y la vertical, otros 50. Puedes tomarte tu tiempo.
- La cámara parte del primer punto. Se descartan las paradas a menos de 4 m de la anterior. La práctica usa el margen del perfil cuando existe y, en su defecto, toma la altura del punto como altura sobre el suelo dibujado. Se limita a 6–180 m. Las esperas y las fotos pertenecen a la reproducción.
- Pulsa **Pausa**, **Esc** o **B** para interrumpir. Perder el foco o el mando activo también pone el circuito en pausa. Hay que mantener el segundo completo al reanudar. Al repetir, verás tu mejor nota anterior en este circuito. **Ensayar ruta** te devuelve al instante de la reproducción que habías dejado.

El botón aparece si el recorrido tiene cobertura de mapa continua y hay al menos un destino válido para la cámara. El circuito se cierra al salir del visor. No modifica ni envía el plan, ni guarda las puntuaciones en disco.

## Planificar

Toca el mapa para poner el primer punto. Los puntos se vuelan en el orden en que los pones y se arrastran para moverlos. Sin puntero, usa **Poner un punto en el centro del mapa**. **Ver toda la ruta** encuadra el plan. El panel muestra puntos, kilómetros de ruta y minutos de vuelo. Con un dron en el aire, la ruta sale en naranja y lo ya volado, en blanco encima.

![Planificar con una ruta numerada y el perfil del terreno debajo](img/app/plan-es.webp)

- **Un punto**: tócalo en la lista o en el mapa. Puedes cambiar la **Altura sobre el despegue** (de 5 a 120 m), la **Espera en el punto** (de 0 a 600 s), **Marcar para foto** (el dron no dispara solo), la **Latitud y longitud**, **Traer al centro** o **Quitar el punto**.
- **Ajustes del vuelo**: **Nombre del plan**, **Altura de los puntos** para los que pongas después (o **Poner todos a** esa altura), **Velocidad** (de 1 a 15 m/s) y **Margen sobre el terreno** (de 2 a 50 m).
- **Cubrir una zona**: mueve el mapa hasta que el recuadro cubra la zona, ajusta la **Separación entre pasadas** y el **Giro de las pasadas** y pulsa **Rellenar el recuadro**. Si ya había puntos, pide confirmación.

### Perfil y tramos bajos

Debajo del mapa, el perfil compara el terreno con la ruta. Los tramos que pasan más cerca del suelo que el margen se marcan; **Ver el siguiente** salta de uno a otro. Sin relieve en la zona no se comprueba nada: pulsa **Descargar relieve**. El terreno del simulador es de ejemplo y no sirve para comprobar alturas. El perfil es una ayuda: no ve árboles, cables ni edificios.

### Guardar y exportar

**Guardar el plan** lo deja en la carpeta de vuelos. Pulsa el nombre del plan para abrir otro, crear un **Plan nuevo**, borrarlo o **Importar GPX**. El menú **Copiar, exportar o vaciar** tiene **Guardar una copia**, **Exportar GPX**, **Exportar KML** y **Quitar todos los puntos**. Si hay **Cambios sin guardar**, Cometa pregunta antes de descartarlos, también al salir.

GPX y KML llevan altura sobre el mar solo si el dron ha fijado su punto de casa y hay relieve; si no, salen en dos dimensiones. El GPX conserva la altura sobre el despegue. Al importar, Cometa solo admite GPX de hasta 4 MB con esa altura en cada punto, como los que exporta, y 5000 puntos como máximo.

### Subir al dron

Solo con un autopiloto MAVLink (ArduPilot o PX4) conectado, desarmado, en espera y en tierra.

1. Pulsa **Subir al dron**.
2. Lee el resumen: puntos, recorrido, altura máxima, tramos cerca del suelo, puntos fuera de la geocerca y el [estado de las zonas de ENAIRE](ENAIRE.md).
3. Confirma con **Subir al dron**.

La geocerca de **Ajustes › Seguridad** avisa también durante una misión y con el seguro puesto. Sin punto de casa solo se comprueba la altura. Con el seguro quitado y **Bajar si se sale**, Cometa pide aterrizar si se supera el límite en más del 20 %. Si ArduCopter ya indica que vuelve a casa, Cometa respeta el retorno y vuelve a comprobar los límites si se interrumpe.

Sustituye la misión que tenga el dron y no la inicia: no arma, no despega ni cambia el modo de vuelo. Si cambias el plan o los datos de zonas después de leer el resumen, hay que volver a empezar. Se empieza desde la emisora o desde otra estación. En esta versión solo se han volado planes en simulación, con ArduCopter y PX4.

## Comparar

Elige qué va **A la izquierda** y **A la derecha** y arrastra la cortina. Con la cortina enfocada, las flechas la mueven un 1 %, con **Mayús** un 10 % e **Intro** la centra. **Ir a la hoja** lleva a una foto concreta. Si solo tienes el mapa, descarga antes la foto aérea o el topográfico con **Descargar una zona**.

![Dos mapas del mismo sitio separados por la cortina](img/app/compare-es.webp)

## Bosque

Elige una **Foto aérea** guardada y pulsa **Analizar la foto**. Verás qué porcentaje de la foto se ve verde y cuántas hectáreas son. **Marcar lo verde** lo tiñe en el mapa y **Abrir la imagen** abre el resultado.

Es una estimación por color, no un inventario. No cuenta árboles, no distingue árboles de matorral o hierba, y la sombra o el agua pueden confundirla. El resultado depende de la época en que se hizo la foto.

## De dónde salen los datos

| Datos | Fuente y licencia |
|---|---|
| Calles y caminos | © OpenStreetMap contributors (ODbL), extractos de Protomaps |
| Foto aérea | PNOA, IGN / CNIG, CC BY 4.0, scne.es. Solo España |
| Alturas LiDAR | MDSn de edificación y vegetación, PNOA-LiDAR, IGN / CNIG, CC BY 4.0, scne.es. Solo España |
| Topográfico | MTN, IGN / CNIG, CC BY 4.0, scne.es. Solo España |
| Relieve | Terrarium de Mapzen en AWS: EU-DEM (Copernicus) y SRTM |
| Simulador | PNOA y MDT, IGN / CNIG, CC BY 4.0, scne.es; vienen con la aplicación |
| Mapa general, buscador y localidades de los mapas guardados | Natural Earth y GeoNames (CC BY 4.0); vienen con la aplicación |

El mapa muestra el crédito de lo que dibuja. Si publicas una imagen exportada, cita la fuente.

## English

In **Maps** you find a place, save an area to see it offline, prepare a route, compare two maps and estimate how much of a photo is green. Open it from the sidebar or with **Shift+M**. **Return to cockpit** takes you back to flying and **Hide the panel** gives the map more room.

The maps only draw what is on this computer. The internet is used when you download.

![Maps in Explore, centred on El Encinar, with the saved maps in the panel](img/app/map-en.webp)

## Moving around the map

| With | Zoom | Pan |
|---|---|---|
| Mac trackpad | Two fingers up or down | Click and drag |
| Finger | Pinch with two fingers | Drag |
| Mouse | Wheel | Drag |
| Keyboard (map focused) | **+** and **−** | Arrows |
| Controller | **Zoom in** and **Zoom out** buttons | With the map focused, **A** takes hold, the D-pad moves it and **B** lets go |

If the map is turned, **North up** straightens it. The D-pad also moves the focus between buttons; **A** presses and **B** goes back.

The **Layers** button changes the ground (**Map**, **Aerial photo**, **Topographic**, depending on what you have saved) and turns on **Relief**, **ENAIRE zones** and **Air traffic**. **3D** (**View in 3D**) tilts the map; the shape of the ground comes from the saved relief. Zones and traffic are set up in [ENAIRE](ENAIRE.md#english) and [ADS-B](ADSB.md#english).

## Explore

- **Find a place**: type a town, a country or coordinates, such as `40.4168, -3.7038`, and press **Enter**. It works offline. It has every village in Spain and, elsewhere, those above 5,000 people, also by their names in the languages of Cometa. If one does not come up, use its coordinates.
- **Go to**: **Drone**, **You**, **Take-off** and **El Encinar, the simulator field**. A place with no position says what is missing. Without a live position you get **Drone’s last position**, with the time and height last seen.
- **Here**: tap a point (a short tap, without dragging) or press **Mark the centre of the map**. You see the coordinates (you can copy them), how far it is from you, the **Ground elevation** (with relief saved), the **Wind** (if you turned weather on) and the ENAIRE zones at that point. No zones in the data does not mean you may fly there.
- In **Saved maps**, press a layer to show its area. **Near** names the most populous town in the offline catalogue within 3 km of the layer’s anchor. If there is none, the label is omitted. This is an approximate landmark and works offline. **Delete the map** asks first.

### Export a photo as an image

For saved aerial and topographic maps, **Export as image** asks for a folder and writes one image (JPG or PNG) per sheet. Each comes with `.pgw`, `.jgw` and `.prj` files (EPSG:3857) so that it opens georeferenced in a program such as QGIS.

## Download

1. Choose **Which area**: **What you see** (move the map; what is inside the frame is saved), **The route** (300 m on each side of the plan’s route) or **Spain** (streets and paths only).
2. Tick **What to save**: **Streets and paths**, **Aerial photo**, **Topographic** and **Relief**. Each shows its size. **Already saved** means there is nothing to fetch.
3. Choose the **Level of detail**: **Basic**, **Normal** or **Maximum**. **More options** sets the size and format of the photos and the detail of streets and relief.
4. Press **Download**. **Cancel the download** stops it; what has already arrived stays.

If one part fails the others go on, and at the end you are told which one and why. If the area is too large or does not fit on the disk, zoom in or lower the detail.

## Fly over an area without a drone

1. Close the simulator and disconnect any equipment before opening **Maps › Explore**. You can also use **Connection › Simulator › Fly over a map**.
2. Mark a point and press **Fly over**. With no pin, the camera starts at the map centre. To try it without a download, choose **El Encinar** under **Go to**.
3. If there is no map at that point, press **Set up download**. Cometa selects streets at zoom 15, aerial imagery and relief. The white outline marks one sheet centred on your point. The panel gives the approximate ground width. Moving the map leaves the selection in place until you switch back to the map frame.
4. Check the disk space and press **Download**. Selecting the area alone uses no network. Once you have imagery or streets, press **Fly over**. In **Saved maps**, press the drone icon next to an aerial photo or a street area to open the viewer directly without moving your pin.

The camera starts at 35 m. Use the arrows to move and turn, **Page Up** and **Page Down** to change height between 2 and 180 m, and the on-screen controls to move sideways. The top bar switches between imagery and streets, toggles buildings and tilts the camera. **Esc** or **B** closes the viewer.

For a street-level view, descend to **2 m** in an open space and press the eye button until it reads **7°**. Try switching off aerial imagery. The detailed street view estimates widths from road classes and hides sections marked as tunnels. Close ground textures are decorative. Camera orbits and sweeps retain this height. Plan rehearsals keep their 6 m visual minimum.

Press **12 m/s** to switch to **precision mode**. The camera accelerates and brakes gently, travels at up to 3 m/s and turns more slowly near a façade or a target. Press **3 m/s** to switch back. Changing speeds stops the camera. If you use a controller, enable it again and centre both sticks. This setting lasts until you close the viewer.

On a touchscreen, press the hand icon to turn on **Touch sticks**. In **Mode 2** the left stick turns and changes height. The right moves forward, back and sideways. **Mode 1** swaps just the two vertical axes. Use both thumbs together and release to brake. The viewer starts in the mode from your settings. Switching modes here changes only this camera.

When Cometa detects the controller, press **Camera controller** and centre both sticks until the button lights up in blue. This works even if you selected **Keyboard** under **Controller or keyboard** and leaves your flight input unchanged. The physical controller follows the mode and all four axis reversals in **Settings › Flight › Sticks**. In **Mode 2** the left stick turns and changes height, and the right moves forward, back and sideways. **Mode 1** swaps the two sticks entirely. The viewer’s mode selector affects only the touch sticks. If the controller changes, the window loses focus or readings stop arriving, press the button and centre both sticks again.

Open the **Orientation map** at the bottom left. North is up, the white arrow shows your heading and the circle has a 50 m radius. In free camera mode the blue mark shows the starting point or its direction if it is far away. On a route you see nearby waypoints and the active point in amber.

If the graphics context is lost, the viewer stops the camera. Press **Retry** to reload the map at your last position. Playback and the precision course wait for you to resume.

If motion stutters, turn off **3D terrain**. The ground flattens while buildings remain visible. The terrain profile still supplies the margin. The viewer starts with flat terrain in power saver mode.

With detailed aerial imagery and a tilted camera, **Simulated trees** draws foliage from the colour and texture of the stored photo. Use the tree button to hide it. It starts off in power saver mode and when rehearsing a plan. Green roofs can look like foliage, and shadows can conceal trees. Tree heights are simulated where LiDAR samples are unavailable. This scenery never affects camera braking or route calculations.

The façades use map footprints and decorative windows. When roof height is missing or does not exceed the base, Cometa places the roof 7 m above ground or 3 m above the base, whichever is higher. Up close with detail on, these estimated volumes appear grey and windowless. Decorative joints help you judge motion along the wall. The view and proximity checks both preserve the opening under raised parts. Cometa also reads stored outlines below and behind the camera, even when they are out of view. Motion pauses during the read. **Partial view** means nearby outlines may be missing. The free camera tries to stay 1 m away from loaded buildings and can move out if one loads around it. Buildings may be missing. There is no detection of wires, trees, vehicles or other obstacles. The free camera stops when you release the controls. For momentum and manual throttle, select **Meteor75** or enter the [F9 workshop](en/use.md).

### Meteor75 on a saved street

The development build lets you fly the F9 Meteor75 Pro model over downloaded streets. Leave F9 and disconnect any equipment. The exercise runs on a separate local model with no aircraft link. If a link was interrupted in flight, see [when practice becomes available again](autopilot.md#with-a-device-connected).

1. In **Saved maps**, open a flyover of an area with level 15 streets. If all you have is an aerial photo, use **Download › Set up 3D flyover**. Move the free camera to an open space and face down the street.
2. Select **Meteor75** beside **Sweep**. The viewer shows buildings and waits for the map to draw. You start airborne at hover throttle with a full virtual battery. The exercise keeps the camera heading and limits the starting height to 3–78 m to allow some margin.
3. Choose **Angle** for self-levelling or **Acro** for rate control, then **Start**. Manage height yourself in both modes. Try short taps. Throttle stays where you leave it and the hover point changes as the pack discharges.

| Input | Mode 2 | Mode 1 |
|---|---|---|
| Throttle | W / S | ↑ / ↓ |
| Forward and back | ↑ / ↓ | W / S |
| Yaw | A / D | A / D |
| Roll | ← / → | ← / → |

**Soft throttle** starts enabled. Toggle it before starting or while paused. At full stick travel, throttle changes by 20 percentage points per second in either direction. Turn it off to lower throttle at 35 points per second and raise it at 20. The setting is local to the map. F9 and real controller settings remain unchanged.

Use **Touch sticks** or enable a controller and centre its sticks. Choose **Pause**, **Esc** or **B** to stop the clock. A second **Esc** takes the camera back to its starting point. If the window loses focus or the controller stops responding, choose **Resume** when ready. **Replay** sets up a fresh run at the same spot.

Before starting or while paused, choose **FPV** to look ahead or **Terrain** to see more of the street below. FPV adds the workshop camera's 25° tilt to the pitch of the aircraft. Terrain points 14° down in level flight. The map renderer needs to keep the ground in sight. It limits the camera to 85° from vertical even when the aircraft points up. The centre instrument keeps the actual roll and pitch of the model.

**Hover challenge.** Hold the starting position for 10 consecutive seconds. Stay within 1 m horizontally and 0.5 m above or below the initial altitude. Horizontal speed must be at most 1 m/s and vertical speed at most 0.5 m/s in either direction. Below the timer, ↔ shows the distance from the centre and ↕ the change in height since the start. An amber hint tells you what to correct if you exceed a limit. The timer freezes when paused and resets when you leave the limits. Pause or finish to see the best time for this run. Fly away from the start to practise freely.

At 80 m from the start, the straight-line distance appears in amber. The exercise stops outside a radius of 100 m, below 2 m or above 80 m over the ground, at gaps in the required map data or within 1 m of a modelled building. When a building stops a run, the message gives its roof height above ground and flags estimates. The top left shows the drone’s height above the terrain directly below it, including on slopes. Voltage turns amber when the filtered reading falls to 3.45 V. The run ends when the virtual battery reaches 3%.

If a local read fails, the viewer retries. Choose **Replay** to try failed reads again. If relief cannot load, **Try on flat terrain** starts a run over a plane. If detailed streets are missing, try another location or download the area again.

The geometry excludes drawn trees, wires, people and vehicles in the photo. Building heights and outlines may be incomplete. A practice run cannot tell you if a real gap is passable.

After a quarter second of practice, pause and select **End and review in Blackbox** to open that run’s inputs and instruments. You can also leave and select **Last practice run** in [Connection › Simulator › Blackbox](en/bench.md#compare-logs-without-a-board). The data stay in memory until replaced, forgotten or the interface closes. No position is saved.

### LiDAR heights in Spain

With the simulator closed and no equipment connected, choose **Download › Set up 3D flyover** over a small area in Spain. Select **LiDAR heights** under **What to save**. This optional layer starts unchecked. It is offered for a single pinned square of 250 to 1000 projected metres. The panel shows its width on the ground. It is unavailable for routes, moving frames and the whole country.

- Pressing **Download** sends the selected bounds to Spain’s IGN to request two [normalised surface models](https://pnoa.ign.es/pnoa-lidar/modelo-digital-de-superficie-normalizado), one for buildings and one for vegetation. Deselect the other layers if you only need heights. Select the option again after changing the square.
- Unchecking **LiDAR heights** during a download skips queued heights or stops a transfer already in progress. Other layers continue. The IGN may already have received the bounds. Start a new download to request heights again.
- Open **Fly over** and press **LiDAR** to compare the same view. Playback or practice pauses when switching heights. Buildings need zoom 15 street data. For trees, tilt the camera over detailed aerial imagery and turn on the tree button.
- The viewer uses local samples to fill missing building heights and adjust simulated crowns. The [IGN service](https://wcs-mds.idee.es/mds?SERVICE=WCS&VERSION=2.0.1&REQUEST=GetCapabilities) uses the first LiDAR survey. The photo may be newer. If too few samples are available or the heights under a crown disagree, the tree keeps its simulated height. Terrain elevation, route clearance and flight controls never use this layer.
- Delete **LiDAR heights** separately under **Explore › Saved maps**. Imagery, streets and relief remain on disk.

### Orbit and sweep over the map

Move the free camera **directly above** the place you want to explore. Press the eye button until it reads **90°** to check what is below. Looking straight down at the aerial photo shows the original rooftops with building outlines if enabled.

- **Orbit** keeps looking towards the centre while circling it once. Press **Radius** to switch between 20, 40 and 80 m.
- **Sweep** looks straight down and follows five passes. Press **Width** to select 40, 80 or 160 m. The turns at each end extend an extra 5, 10 or 20 m respectively.

Press **Play** to begin. Reverse the path, change the speed or jump 5 seconds either way. The four-arrow button returns to the free camera position. These movements do not create plan points, take pictures or calculate real camera coverage.

For practice without a plan, press **Practise by hand** if the whole path fits on the saved map. An orbit has four targets, one per quarter turn. A sweep has nine targets, one at each end of a pass after the start. Choose how to reach each target. Only the stop counts towards the score. Leaving the course restores the free camera position and the playback time.

### Rehearse a route

In **Plan**, place at least two distinct points and press **Rehearse route**. The camera follows the line at the planned speed, including waits. A camera symbol marks a photo point. No picture is taken. Pause, scrub, step through the points or switch between 1×, 2×, 4× and 8×.

Amber strips mark gaps in known street or aerial coverage. Playback stops at a gap. The amber button skips to the next mapped section if one exists. **Set up download** selects the route corridor.

The camera also stops on entering a drawn building. Rewind to see the approach, skip to the next waypoint or hide the buildings to continue. The plan stays unchanged.

**Planned height** is relative to takeoff. **Margin above the ground** comes from the terrain profile for this plan. A dash means information is missing. The camera stays at least 6 m above the drawn terrain even if the actual planned margin is smaller or negative. This local preview does not establish flight safety or send a mission.

### Precision course

In the route preview, select the **Practise by hand** target and start practising. Use the arrow keys, touch sticks or a controller to reach each point. The blue target marks the next destination, even through buildings. The arrow below shows the direction. The second number tells you how far to climb or descend. The ring turns green when you slow down within the target.

- Hold for **1 second** within a 3 m horizontal radius and 2 m of the target height, at 1.5 m/s or less. Horizontal and vertical accuracy each contribute up to 50 points. Take your time.
- Start at the first point. The exercise skips stops less than 4 m from the previous one. It uses clearance from the profile if present, otherwise the point's height above the drawn ground. Practice heights stay between 6 and 180 m. Waits and photo marks remain in playback.
- Press **Pause**, **Esc** or **B** to pause. Losing focus or the active controller also pauses the course. Hold for the full second again when resuming. Try again to compare with your previous best for this course. Returning to the preview restores the playback position.

This option appears on routes with continuous map coverage and at least one reachable camera target. Closing the viewer discards the exercise. It never writes scores to disk, edits the plan or uploads it.

## Plan

Tap the map to add the first point. Points are flown in the order you add them and can be dragged. Without a pointer, use **Add a point at the centre of the map**. **Show the whole route** frames the plan. The panel shows points, kilometres of route and minutes of flight. With a drone in the air, the route is orange and what has been flown goes over it in white.

![Plan with a numbered route and the terrain profile below](img/app/plan-en.webp)

- **A point**: press it in the list or on the map. You can change the **Height above take-off** (5 to 120 m), the **Wait at the point** (0 to 600 s), **Mark for a photo** (the drone does not shoot by itself), **Latitude and longitude**, **Move to centre** or **Remove the point**.
- **Flight settings**: **Plan name**, **Height of the points** for those you add afterwards (or **Set all to** that height), **Speed** (1 to 15 m/s) and **Margin above the ground** (2 to 50 m).
- **Cover an area**: move the map until the box covers the area, set **Space between passes** and **Pass angle** and press **Fill the box**. If there were points already, it asks first.

### Profile and low legs

Below the map, the profile compares the ground with the route. Legs that come closer to the ground than the margin are marked; **Show the next one** jumps between them. Without relief for the area nothing is checked: press **Download relief**. The simulator’s terrain is an example and cannot check heights. The profile is a help: it does not see trees, wires or buildings.

### Save and export

**Save the plan** keeps it in the flights folder. Press the plan’s name to open another one, start a **New plan**, delete one or **Import GPX**. The **Copy, export or clear** menu has **Save a copy**, **Export GPX**, **Export KML** and **Remove all points**. With **Unsaved changes**, Cometa asks before discarding them, also on quit.

GPX and KML carry height above sea level only if the drone has set its home point and there is relief; otherwise they are two-dimensional. GPX keeps the height above take-off. Import only accepts GPX files up to 4 MB with that height on every point, such as the ones Cometa exports, and at most 5000 points.

### Upload to the drone

Only with a MAVLink autopilot (ArduPilot or PX4) connected, disarmed, in standby and on the ground.

1. Press **Upload to drone**.
2. Read the summary: points, distance, highest point, legs close to the ground, points outside the geofence and the [state of the ENAIRE zones](ENAIRE.md#english).
3. Confirm with **Upload to drone**.

The geofence in **Settings › Safety** also warns during a mission and in safe mode. Without a home point only the height is checked. With safe mode off and **Descend if it leaves** on, Cometa requests a landing more than 20% beyond the limit. If ArduCopter reports a return home, Cometa lets it continue and checks the limits again if the return stops.

It replaces the mission on the drone and does not start it: it does not arm, take off or change the flight mode. If the plan or the zone data change after you read the summary, you start again. It is started from the radio or from another ground station. In this version plans have only been flown in simulation, with ArduCopter and PX4.

## Compare

Choose what goes **On the left** and **On the right** and drag the curtain. With the curtain focused, the arrows move it 1 %, with **Shift** 10 %, and **Enter** centres it. **Go to the sheet** takes you to one photo. If you only have the map, first get the aerial or topographic one with **Download an area**.

![Two maps of the same place split by the curtain](img/app/compare-en.webp)

## Forest

Pick a saved **Aerial photo** and press **Analyse the photo**. You get the share of the photo that looks green and how many hectares that is. **Mark the green** tints it on the map and **Open the image** opens the result.

It is an estimate by colour, not an inventory. It does not count trees, it cannot tell trees from scrub or grass, and shadow or water may mislead it. The result depends on the season the photo was taken.

## Where the data come from

| Data | Source and licence |
|---|---|
| Streets and paths | © OpenStreetMap contributors (ODbL), Protomaps extracts |
| Aerial photo | PNOA, IGN / CNIG, CC BY 4.0, scne.es. Spain only |
| LiDAR heights | Normalised building and vegetation heights, PNOA-LiDAR, IGN / CNIG, CC BY 4.0, scne.es. Spain only |
| Topographic | MTN, IGN / CNIG, CC BY 4.0, scne.es. Spain only |
| Relief | Mapzen Terrarium on AWS: EU-DEM (Copernicus) and SRTM |
| Simulator | PNOA and MDT, IGN / CNIG, CC BY 4.0, scne.es; bundled |
| Overview map, search and nearby towns on saved maps | Natural Earth and GeoNames (CC BY 4.0); bundled |

The map shows the credit of what it draws. If you publish an exported image, credit the source.
