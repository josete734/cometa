# Cometa · Field preview

[Castellano](#guía-de-campo) · [User guide](en/use.md) · [Install on Windows](en/install.md) · [Mac](macos.md)

Short exercises to learn Cometa without a drone. The [user guide](en/use.md) explains every screen. On some Mac keyboards, hold **Fn** with the function keys.

## Try it without hardware

1. Press **F9**, or open **Connection › Simulator** and press **Fly**. Disconnect the drone and the capture card first.
2. With **Neo, steady** you start in the air. Fly with a gamepad or with **W**, **S**, **A**, **D** and the arrow keys. **L** (**B** on the gamepad) lands and **T** (**Y**) takes off.
3. In free flight, try **C** for a view from the ground with WebGL. Turn the drone toward you and fly back. Press **C** again to look through its camera.
4. Press **Esc** or up on the D-pad and open **Challenges**. Pick **Orbit the oak** or begin with **Quarter turn**. Fly sideways as you turn, keeping the trunk in view from 6–10 m. Return to the H and land. **Review** shows where you lost the picture. **Retry** starts the same challenge again.
5. From the pause menu choose **Workshop** to change location. Try flying through the door, then under the table. Press **F9** again to leave.

The simulator runs offline and sends nothing to any drone. What you change inside is not saved, except the language. Recording is only acted out: no file is written.

![Cockpit in flight in the simulator, with the picture, the flight buttons and the readings](img/app/cockpit-en.webp)

To practise manual throttle, choose **Meteor75, manual throttle** under **Connection › Simulator**. You start on the ground. Centre the sticks, press **Start climb** and raise the throttle slowly; releasing the stick holds the level. **L** leaves the throttle at minimum until you press **Start climb** again. Compare it with **Meteor75, Angle** to see what the vertical assistance does. The physics is approximate: do not use it to calibrate a real aircraft.

With manual throttle in the Workshop, open the pause menu and pick [Fly through and stop](en/use.md#fly-through-and-stop-in-the-workshop). Practise holding height over the H, crossing the doorway and braking on the other side.

Press **F10** for [Autopilot](autopilot.md#english). Choose **Orbit** and open **Wind and delay**. Compare the same turn with 150 and 400 ms of delay. Close the comparison, start the exercise and interrupt it halfway. Press **F4** to review. Try **Previous moment** and switch between **Map** and **Camera** at the same instant.

## Tell a guide from a detection

1. In the simulator, press **Esc** and choose **Vision examples**. There are three 10-second chapters: **Forest**, **Wildlife** and **Wildfire**. Keys **1**, **2** and **3** jump to each one and **Space** pauses.
2. The boxes labelled **Guide** are drawn by hand and timed to the video. In the third chapter the label changes from smoke to fire at second 24. No model has seen any of it.
3. Turn **Vision** on. The guide disappears and only what the model finds remains. If it finds nothing, there are no boxes.
4. **Back to simulator** returns to flying.

Cometa ships without models. Without one, **Vision › Live** offers **See the recommended model**; the download needs internet once. [Vision](vision.md) explains which model to choose and how to check it. A detection can be wrong, and this demo is not a wildfire warning system.

<a id="review-a-mission-offline"></a>

## Review a flight offline

1. Download the [simulated flight log](examples/oaks.csv?raw=true).
2. Press **F4** and choose **Open CSV…**
3. Press the clock next to the play button, type `03:14` and press **Enter**.
4. You should read a height of 26.8 m, 74% battery and 74 ms delay. This sample has no video.

[Review a recorded flight](flight-review.md) explains the rest of that page.

## Prepare maps before going out

1. With internet, press **Shift+M** and open **Download**.
2. Choose the area (**What you see**, **The route** or **Spain**), what to save and the level of detail. Press **Download**, which shows the size.
3. Turn the network off and check in **Explore** that the area still draws.
4. With the simulator closed and no equipment connected, press **Fly over**. Move above a point, choose **Orbit** and press **Play**. Then switch to **Sweep** and compare the overhead view. These are local camera movements. The flight plan stays unchanged.
5. On the orbit, choose **Practise by hand**. Bring the camera to each of the four targets and hold it steady for a second. Repeat to compare scores. To use your own route, open **Plan › Rehearse route** and choose the same exercise.

For a street scene in Spain, try **Download › Set up 3D flyover** over a small neighbourhood and select **LiDAR heights** before downloading. Back in the viewer, toggle **LiDAR** to see where survey samples fill in missing roof heights. The survey is optional and can predate the imagery. [Coverage and limits](mapas.md#lidar-heights-in-spain).

To try the comparison without downloading, go to **Explore › El Encinar, the simulator field**, open **Compare** and put **Map** **On the left** and **Aerial photo** **On the right**. Drag the curtain. The relief of this example is only good for practice. [Maps](mapas.md) covers planning, layers and forest.

![Two maps of the same place split by a curtain](img/app/compare-en.webp)

<a id="set-up-the-hud-and-record"></a>

## Record a pair

This one needs a picture from an HDMI capture card or a camera; no drone is required.

1. Open **Connection › BETAFPV › Video over HDMI**, pick the **Capture card** and press **Open the video**.
2. Press **R** (**X** on the gamepad) to start, and again to stop.
3. In the flights folder, `video-<date>-<time>/` holds `clean.mp4`, `hud.mp4` (with data and detections) and `timeline.jsonl`. There is no sound.

`clean.mp4` keeps whatever graphics the camera already puts on its signal. Cometa rejects 4K: lower the HDMI output to 1080p. Recording is capped at 30 fps. A short signal gap stays written in `timeline.jsonl`, without repeating the last picture. Cometa warns when less than 1.9 GB is free. With a drone that sends video over the network, turn on **Settings › Video › Record a pair** first.

## Two independent connections

With a BETAFPV whoop, video and control travel separately: seeing the picture does not mean you have control.

- **Video:** mini HDMI output of the video receiver, HDMI capture card, USB.
- **Control:** a CRSF serial interface. [Drivers and tested hardware](DRIVERS.md) (in Spanish) describes the BETAFPV Micro TX over direct USB.
- **Without transmitting:** open **Connection › BETAFPV › Try the controller without transmitting** with a gamepad plugged in and move the sticks. Nothing is sent.

On 2026-12-18 the radio link, telemetry and arming were bench-tested with a Micro TX 1 W and a Meteor75 Pro P1, props off. It has not been flown, link loss and video delay are unmeasured, and this version has not repeated the test. Check on the ground and [without props](https://betaflight.com/docs/wiki/app/motors-tab). Do not fly by looking at a capture card picture.

## Measure the simulator

Quit Cometa. In PowerShell, from the application folder, run `.\cometa.exe --demo-bench 30`. On a Mac, run `/Applications/Cometa.app/Contents/MacOS/Cometa --demo-bench 30`, or start the path with `~/Applications/` if you installed it for your account only. It flies a fixed 30-second route and closes.

The result is `demo-bench.json` in the settings folder (`%LOCALAPPDATA%\cometa-rs` on Windows, `~/.cometa-rs` on Mac):

| Field | Meaning |
|---|---|
| `simulated_s` | Route time. |
| `active_wall_s` | Real time between the first and last picture, pauses excluded. |
| `observed_fps` | Pictures per second received by the interface. |
| `p95_ms` | 95th percentile of the time between pictures. |
| `sample_kind` | `page_frame_interval` if the GPU drew the camera, `cpu_frame_interval` if the CPU did. |
| `dropped_time_s` | Time lost to stalls; the route advances at most 250 ms at once. |

Set `COMETA_RENDERER=cpu` to measure the CPU camera. For the frame intervals of an ordinary session, set `COMETA_BENCH_FLIGHTS=30`, run with `--demo` for at least 30 seconds and open `pipeline-p95.json`.

---

## Guía de campo

Ejercicios cortos para aprender Cometa sin dron. La [guía de uso](uso.md) explica cada pantalla. Instalación en [Windows](instalar.md) y [Mac](macos.md#instalación-en-mac). En algunos teclados de Mac hay que mantener **Fn** con las teclas de función.

### Presentación sin dron

1. Pulsa **F9**, o abre **Conexión › Simulador** y pulsa **Volar**. Antes desconecta el dron y la capturadora.
2. Con **Neo, estable** empiezas en el aire. Vuela con un mando o con **W**, **S**, **A**, **D** y las flechas. **L** (**B** en el mando) aterriza y **T** (**Y**) despega.
3. En vuelo libre, pulsa **C** para observar desde tierra con WebGL. Gira el dron hacia ti y vuelve. Pulsa **C** otra vez para mirar por su cámara.
4. Pulsa **Esc** o la cruceta hacia arriba y abre **Retos**. Elige **La vuelta a la encina** o empieza por **Un cuarto de vuelta**. Vuela de lado mientras giras y mantén el tronco a la vista a 6–10 m. Regresa a la H y aterriza. **Repasar** muestra dónde perdiste el encuadre. **Reintentar** reinicia la misma prueba.
5. Elige **Taller** en la pausa para cambiar de escenario. Prueba a cruzar la puerta y pasar bajo la mesa. Pulsa **F9** otra vez para salir.

El simulador funciona sin conexión y no envía nada a ningún dron. Lo que cambies dentro no se guarda, salvo el idioma. La grabación es simulada: no se crea ningún archivo.

![Cabina en vuelo en el simulador, con la imagen, los botones de vuelo y las lecturas](img/app/cockpit-es.webp)

Para practicar el gas manual, elige **Meteor75, gas manual** en **Conexión › Simulador**. Empiezas en tierra. Centra las palancas, pulsa **Iniciar subida** y sube el gas poco a poco; al soltar se conserva el nivel. **L** deja el gas al mínimo hasta que vuelvas a pulsar **Iniciar subida**. Compáralo con **Meteor75, Angle** para ver qué hace la ayuda vertical. La física es aproximada: no la uses para calibrar un aparato real.

Con gas manual en el Taller, abre la pausa y elige [Cruza y frena](uso.md#cruza-y-frena-en-el-taller). Practica mantener la altura sobre la H, pasar por la puerta y frenar al otro lado.

Pulsa **F10** para abrir [Autopilot](autopilot.md). Elige **Órbita** y abre **Viento y retraso**. Compara el mismo giro con 150 y 400 ms de retraso. Cierra la comparación, inicia el ejercicio e interrúmpelo a mitad de camino. Pulsa **F4** para repasar. Prueba **Momento anterior** y alterna entre **Mapa** y **Cámara** en el mismo instante.

### Comprobación de visión

1. En el simulador, pulsa **Esc** y elige **Ejemplos de visión**. Son tres capítulos de 10 segundos: **Bosque**, **Fauna** e **Incendio**. Las teclas **1**, **2** y **3** saltan a cada uno y **Espacio** lo para.
2. Los recuadros que pone **Guía** están dibujados a mano y sincronizados con el vídeo. En el tercer capítulo la etiqueta pasa de humo a fuego en el segundo 24. Ningún modelo ha mirado nada.
3. Enciende **Visión**. La guía desaparece y queda solo lo que encuentre el modelo. Si no encuentra nada, no hay cajas.
4. **Volver al simulador** te devuelve al vuelo.

Cometa viene sin modelos. Sin ninguno, **Visión › En directo** ofrece **Ver el modelo recomendado**; la descarga necesita internet una vez. [Visión](vision.md) explica qué modelo elegir y cómo comprobarlo. Una detección puede equivocarse, y esta demo no es un sistema de aviso de incendios.

<a id="misiones-y-mapas-sin-conexión"></a>

### Revisar un vuelo sin conexión

1. Descarga el [registro de vuelo simulado](examples/oaks.csv?raw=true).
2. Pulsa **F4** y elige **Abrir CSV…**
3. Pulsa el reloj junto al botón de reproducir, escribe `03:14` y pulsa **Intro**.
4. Deberías leer 26,8 m de altura, 74 % de batería y 74 ms de retraso. Este ejemplo no tiene vídeo.

[Revisar un vuelo grabado](flight-review.md#revisar-un-vuelo-grabado) explica el resto de esa página.

### Preparar mapas antes de salir

1. Con internet, pulsa **Mayús+M** y entra en **Descargar**.
2. Elige la zona (**Lo que ves**, **La ruta** o **España**), qué guardar y el nivel de detalle. Pulsa **Descargar**, que indica cuánto ocupa.
3. Corta la red y comprueba en **Explorar** que la zona se sigue viendo.
4. Con el simulador cerrado y sin equipos conectados, pulsa **Sobrevolar**. Colócate sobre un punto, elige **Órbita** y pulsa **Reproducir**. Después pasa a **Barrido** para ver la misma zona desde arriba. Solo se mueve la cámara local. El plan de vuelo queda intacto.
5. En la órbita, elige **Practicar a mano**. Lleva la cámara a cada una de las cuatro dianas y mantenla quieta un segundo. Repite el recorrido para comparar notas. Para hacerlo con tu propia ruta, abre **Plan › Ensayar ruta** y elige el mismo ejercicio.

Para recorrer una calle de España, centra el mapa en un barrio y elige **Descargar › Preparar sobrevuelo 3D**. Marca **Alturas LiDAR** antes de descargar. En el visor, pulsa **LiDAR** para ver dónde se han podido completar las alturas de las azoteas. La capa es opcional y puede ser anterior a la foto. [Cobertura y límites](mapas.md#alturas-lidar-en-españa).

Para probar la comparación sin descargar nada, ve a **Explorar › El Encinar, el campo del simulador**, entra en **Comparar** y pon **Mapa** **A la izquierda** y **Foto aérea** **A la derecha**. Arrastra la cortina. El relieve de este ejemplo solo sirve para practicar. [Mapas](mapas.md) cuenta cómo planificar, las capas y el bosque.

![Dos mapas del mismo sitio separados por una cortina](img/app/compare-es.webp)

<a id="hud-y-grabación-doble"></a>

### Grabar en pareja

Para esto hace falta imagen de una capturadora HDMI o una cámara; el dron no.

1. Abre **Conexión › BETAFPV › Vídeo por HDMI**, elige la **Capturadora** y pulsa **Abrir el vídeo**.
2. Pulsa **R** (**X** en el mando) para empezar y otra vez para parar.
3. En la carpeta de vuelos, `video-<fecha>-<hora>/` guarda `clean.mp4`, `hud.mp4` (con datos y detecciones) y `timeline.jsonl`. No llevan sonido.

`clean.mp4` conserva los rótulos que la cámara ya ponga en su señal. Cometa rechaza 4K: baja la salida HDMI a 1080p. La grabación se limita a 30 fps. Un corte breve de señal queda anotado en `timeline.jsonl`, sin repetir la última imagen. Cometa avisa si quedan menos de 1,9 GB libres. Con un dron que envía vídeo por la red, activa antes **Ajustes › Vídeo › Grabar en pareja**.

### Vídeo y mando por separado

Con un whoop de BETAFPV, el vídeo y el mando van cada uno por su lado: ver imagen no significa que tengas mando.

- **Vídeo:** salida mini HDMI del receptor de vídeo, capturadora HDMI, USB.
- **Mando:** una interfaz serie CRSF. [Controladores y equipos probados](DRIVERS.md) describe el Micro TX de BETAFPV por USB directo.
- **Sin transmitir:** abre **Conexión › BETAFPV › Probar el mando sin transmitir** con un mando conectado y mueve las palancas. No se envía nada.

El 2026-12-18 se probaron en banco, sin hélices, el enlace de radio, la telemetría y el armado con un Micro TX 1 W y un Meteor75 Pro P1. No se ha volado, faltan por medir la pérdida de enlace y el retardo del vídeo, y la prueba no se ha repetido con esta versión. Comprueba todo en tierra y [sin hélices](https://betaflight.com/docs/wiki/app/motors-tab). No vueles mirando la imagen de una capturadora.

### Medir el simulador

Cierra Cometa. En PowerShell, desde la carpeta de la aplicación, ejecuta `.\cometa.exe --demo-bench 30`. En Mac, ejecuta `/Applications/Cometa.app/Contents/MacOS/Cometa --demo-bench 30`, o empieza la ruta por `~/Applications/` si la instalaste solo para tu usuario. Vuela un recorrido fijo de 30 segundos y se cierra.

El resultado es `demo-bench.json`, en la carpeta de ajustes (`%LOCALAPPDATA%\cometa-rs` en Windows, `~/.cometa-rs` en Mac):

| Campo | Qué es |
|---|---|
| `simulated_s` | Tiempo del recorrido. |
| `active_wall_s` | Tiempo real entre la primera y la última imagen, sin pausas. |
| `observed_fps` | Imágenes por segundo que recibe la interfaz. |
| `p95_ms` | Percentil 95 del tiempo entre imágenes. |
| `sample_kind` | `page_frame_interval` si la cámara la dibujó la GPU, `cpu_frame_interval` si fue la CPU. |
| `dropped_time_s` | Tiempo perdido en bloqueos; la ruta avanza como máximo 250 ms de golpe. |

Con `COMETA_RENDERER=cpu` mides la cámara dibujada por la CPU. Para los intervalos entre imágenes de una sesión normal, define `COMETA_BENCH_FLIGHTS=30`, ejecuta con `--demo` al menos 30 segundos y abre `pipeline-p95.json`.

[Créditos del vídeo y licencias](../THIRD-PARTY.md)
