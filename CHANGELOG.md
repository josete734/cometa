# Changelog

Formato [Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/) · versión 2.4.1.

## [2.4.1] — 2027-01-01

### DJI Neo control and send queue recovery

[Windows x64 installer](https://github.com/josete734/cometa/releases/download/v2.4.1/Cometa-Setup-x64.exe) · [Windows portable ZIP](https://github.com/josete734/cometa/releases/download/v2.4.1/Cometa-Windows-x64.zip) · [Mac · Apple Silicon](https://github.com/josete734/cometa/releases/download/v2.4.1/Cometa-macOS-arm64.zip)

- **Keyboard and gamepad.** Flight input now goes first when camera, mode and link messages are due at the same time. Cometa spreads those messages out and reserves room for three more control samples.
- **Recovery.** When the Neo keeps reporting a missing packet, Cometa can retry it sooner. It resends a missed direction in neutral. If the send queue fills up, Cometa lets the receiver catch up without blocking landing commands. A manual video refresh can wait without holding up flight input.
- **If you see “Send queue full”.** Release the flight keys. Once the receiver confirms the pending packets, press again to give a new command. Live video alone does not confirm that the aircraft is receiving commands.
- **Testing.** Reproduced packet loss and a stalled queue with simulated UDP receivers on Windows and macOS. This fix has not been tested in flight.

### Control del DJI Neo y recuperación de la cola de envío

- **Teclado y mando.** Si coinciden varios mensajes de cámara, modo y enlace, Cometa envía primero la orden de vuelo. Reparte esos mensajes en el tiempo y reserva espacio para tres muestras de control más.
- **Recuperación.** Si el Neo sigue indicando que le falta un paquete, Cometa puede adelantar el reintento. Si era una orden de dirección, la reenvía en neutro. Cuando se llena la cola, deja que el receptor se ponga al día y mantiene el envío de órdenes de aterrizaje. Pedir una imagen nueva de vídeo ya no bloquea la lectura de los mandos.
- **Si ves «Cola de envío llena».** Suelta las teclas de vuelo. Cuando el receptor confirme los paquetes pendientes, vuelve a pulsarlas para dar una orden nueva. Que siga llegando vídeo no garantiza que el dron reciba las órdenes.
- **Pruebas.** Reprodujimos la pérdida de paquetes y el bloqueo de la cola con receptores UDP simulados en Windows y macOS. La corrección sigue pendiente de prueba en vuelo.

## [2.4.0] — 2026-12-31

### Autopilot indoors and three new landscapes

[Windows x64 installer](https://github.com/josete734/cometa/releases/download/v2.4.0/Cometa-Setup-x64.exe) · [Windows portable ZIP](https://github.com/josete734/cometa/releases/download/v2.4.0/Cometa-Windows-x64.zip) · [Mac · Apple Silicon](https://github.com/josete734/cometa/releases/download/v2.4.0/Cometa-macOS-arm64.zip)

- **Autopilot (F10)**. Plot up to eight waypoints, change speed and height, and check clearance along an assisted flight in a separate simulator. Jump to the closest pass in the 3D rehearsal. No commands go to an aircraft.
- **Indoor flight**. Fly through a furnished loft, a museum and a garage. Listen for changes in echo and impact sound. Nearby objects blur as the camera moves past them.
- **Simulator**. Fly three original offline landscapes with local charts, terrain shadows and an adaptive 4K option. Rehearse a virtual Autopilot route in 3D before starting it.
- **Weather and terrain**. Compare sun, clouds, fog and rain at the same instant in a rehearsal. Local slopes affect wind, gusts and rotor sound in the three new landscapes.
- **Focus changes**. The assistant releases the microphone on loss of focus or pointer capture. 3D rehearsals pause when you switch windows.
- **Limitations**. Simulator results are unverified in flight. The previously reported Neo “Send queue full” interruption remains under investigation.

### Autopilot en interiores y tres paisajes nuevos

- **Autopilot (F10)**. Traza hasta ocho puntos, cambia velocidad y altura y comprueba el margen durante el vuelo asistido en una copia del simulador. Salta al paso más estrecho en el ensayo 3D. No se envían órdenes a ninguna aeronave.
- **Vuelo en interiores**. Recorre un loft amueblado, un museo y un garaje. Cambian el eco de cada sala y el sonido de los golpes. Al pasar junto a un objeto, la cámara desenfoca más los detalles cercanos.
- **Simulador**. Vuela en tres escenarios originales sin conexión, con mapas locales, sombras del terreno y una opción de 4K adaptativo. Ensaya una ruta virtual de Autopilot en 3D antes de iniciarla.
- **Tiempo y relieve**. Compara sol, nubes, niebla y lluvia en el mismo instante del ensayo. Las laderas influyen en el viento, las rachas y el sonido de los motores en los tres escenarios nuevos.
- **Cambio de ventana**. El asistente suelta el micrófono si pierde el foco o la captura del puntero. Los ensayos 3D se pausan al cambiar de ventana.
- **Límites**. Sin pruebas de vuelo real. Sigue en investigación la interrupción del control del Neo con el aviso «Cola de envío llena».

## [2.3.2] — 2026-12-31

### Meteor practice, flight review and controller checks

[Windows x64 installer](https://github.com/josete734/cometa/releases/download/v2.3.2/Cometa-Setup-x64.exe) · [Windows portable ZIP](https://github.com/josete734/cometa/releases/download/v2.3.2/Cometa-Windows-x64.zip) · [Mac · Apple Silicon](https://github.com/josete734/cometa/releases/download/v2.3.2/Cometa-macOS-arm64.zip)

- **Simulator.** Practise hovering with the Meteor from the ground or in the air. Pause to compare throttle and roll inputs from the same position, see when a descent stops and rewind the exercise. The model accounts for battery charge and rotor response.
- **Legion Go and ELRS.** Check the controller offline, see which input prevents arming and choose a softer throttle profile. Reaching minimum transmitted throttle with the stick fully down locks the next climb until requested. Check your controls and settings before using the update.
- **Visual motion.** Frame pairs, fresh attitude readings and elapsed time show how the observation is progressing. Repeated images are identified separately. The ELRS alert is advisory. Visual braking is available only in the simulator. The release has not been flight-tested.
- **Betaflight and flights.** The USB bench separates the six movements by a steady return to centre. Review motor load, current and low throttle in Blackbox recordings. Replay a selected interval, compare logs and keep telemetry, height references and battery history with the correct flight.
- **Maps and MAVLink.** Review waypoints outside the geofence and practise incidents offline. Cometa respects a confirmed ArduCopter return home when the battery is low or the aircraft leaves the geofence. The checks resume if the return stops. Manual landing remains available.
- **Web.** Review flight data locally in the browser and keep storage totals consistent during concurrent uploads.

- **Known issue on Neo.** Keyboard control can stop with “Send queue full” while video continues. The cause remains unverified.

### Práctica con el Meteor, revisión de vuelos y comprobación del mando

- **Simulador.** Practica el estacionario con el Meteor desde el suelo o en el aire. En pausa puedes comparar el gas y el alabeo desde la misma posición, ver cuándo se detiene el descenso y retroceder en el ejercicio. El modelo tiene en cuenta la carga de la batería y la respuesta de los motores.
- **Legion Go y ELRS.** Comprueba el mando sin radio, identifica qué impide armar y elige un perfil de gas más suave. Al alcanzar el mínimo transmitido con la palanca a fondo hay que volver a pulsar «Iniciar subida». Revisa el mando y los ajustes antes de usar la actualización.
- **Movimiento visual.** El indicador muestra los pares de imágenes, las lecturas recientes de orientación y el tiempo observado. También identifica imágenes repetidas. En ELRS el aviso es informativo. El freno visual solo está disponible en el simulador. Esta versión no se ha probado en vuelo.
- **Betaflight y vuelos.** El banco USB espera a que vuelvas al centro entre los seis movimientos. La caja negra muestra la carga de los motores, el consumo y el gas bajo. Puedes repetir un tramo y comparar registros. La telemetría, las referencias de altura y la batería se mantienen asociadas al vuelo correspondiente.
- **Mapas y MAVLink.** Revisa los puntos fuera de la geocerca y practica incidentes sin conexión. Cometa respeta el retorno confirmado de ArduCopter ante batería baja o salida de la geocerca. Si el retorno se interrumpe, vuelve a comprobar ambos límites. El aterrizaje manual sigue disponible.
- **Web.** Revisa los datos de vuelo en el navegador. Las subidas simultáneas mantienen el recuento del espacio utilizado.

- **Incidencia conocida en Neo.** El control por teclado puede interrumpirse con «Cola de envío llena» aunque continúe el vídeo. La causa sigue sin verificarse.

## [2.3.1] — 2026-12-28

### Legion Go controller on Windows

[Windows x64 installer](https://github.com/josete734/cometa/releases/download/v2.3.1/Cometa-Setup-x64.exe) · [Windows portable ZIP](https://github.com/josete734/cometa/releases/download/v2.3.1/Cometa-Windows-x64.zip) · [Mac · Apple Silicon](https://github.com/josete734/cometa/releases/download/v2.3.1/Cometa-macOS-arm64.zip)

Cometa reads the built-in controller on the original Legion Go through XInput on the start screen and in the simulator, including menus. Open Cometa normally, release both sticks, triggers and buttons, then go to **Settings › Controller** (F5) to check the controls. This applies to one controller with the standard layout. Custom mappings and aircraft connections keep their existing input path.

### Mando de la Legion Go en Windows

En la Legion Go original, abre Cometa como siempre y suelta las palancas, los gatillos y los botones. Con un solo mando y su perfil estándar, Cometa usa XInput en Inicio, en los menús y en el simulador. Puedes comprobarlo en **Ajustes › Mando** (F5). Los perfiles personalizados y el control del dron real se mantienen sin cambios.

## [2.3.0] — 2026-12-26

### A simulator with weight, wind and crashes

[Windows x64 installer](https://github.com/josete734/cometa/releases/download/v2.3.0/Cometa-Setup-x64.exe) · [Windows portable ZIP](https://github.com/josete734/cometa/releases/download/v2.3.0/Cometa-Windows-x64.zip) · [Mac · Apple Silicon](https://github.com/josete734/cometa/releases/download/v2.3.0/Cometa-macOS-arm64.zip)

Press **F9** (**fn + F9** on some Macs) to open the flight simulator. You start with a DJI Neo, three metres above the landing H and with the motors running. It needs no drone, no internet and no extra download. **Esc**, or up on the D-pad, pauses; the challenges are there. Choose the Neo or the BETAFPV Meteor75, and the field or the workshop, in **Connection › Simulator**.

The orders sent to a real drone and its safety limits are the ones in 2.2.0.

- **A field you can crash into.** 3,035 oaks, pines and bushes stand where the aerial photo shows them. More than 250 m from the H, some 21,600 more crowns fill the hills; those are scenery and you fly through them. The grass, the tracks, the bark, the sky and the shadows are new.
- **The Neo has weight.** It leans while its camera stays level, needs a few metres to brake, drifts 20 to 30 centimetres in a gust and slows down when it brushes leaves. A hard crash stops the motors. In free flight, **Enter**, **A** on the gamepad or **Return to clearing** puts you on the H again with the battery you had left.
- **The Meteor75 is a different aircraft.** Each motor has its own speed, the battery sags when you ask for power, a knock throws it off balance, descending through its own wash shakes it and the fisheye camera tilts with the frame. Manual throttle, Angle and Acro. It starts on the ground, with the motors stopped.
- **The Workshop.** Two rooms joined by a door, with a table to fly under and shelves to fly through. What you see is what you hit.
- **Challenges, with the Neo in the field.** Orbit the oak without losing the trunk, follow the walker or land on the H with a crosswind. **Review** shows your path, and you can try again from the last checkpoint before the mistake. Your bests last until you close Cometa.
- **From the ground.** In free flight, **C** shows the drone from the take-off point, to get used to the controls when it faces you.
- **Sound.** The propellers follow the motors and the air follows the speed. Leaves, wood and ground sound different. **Propellers and air**, in the pause menu, turns it off.
- **Pause stops everything.** Position, battery, clock and sound wait while the menu is open, when the window loses focus or if the gamepad you are using disconnects. Release the controls to go on.
- **Batteries.** In Settings › Safety, one button fills in the form for the BETAFPV LAVA II 1S 680 mAh. Note by hand how you left each battery: 48 hours after you mark one as full, the list reminds you. Logging a flight clears the note of the battery in use. Cometa does not measure them.
- **F9 with a drone connected no longer wipes your trail.** The simulator still refuses to open, but the flight path and the photo and recording marks stay as they were.

#### Not verified yet

- **Nobody has compared the simulator with a real Neo or Meteor75.** Braking, wind, battery sag and response are approximations. It is for practice, not for deciding whether a flight is safe.
- **A physical gamepad and its vibration (Windows only) are untested with the new simulator.** The volume of the sound has been measured, but nobody has judged it by ear.
- **This version has not been flown with a real drone.** It has been tested with a keyboard on a Mac mini M1 and, briefly, on a Legion Go. Check the controls without propellers before the first flight.

### Un simulador con peso, viento y choques

**Windows 10/11 x64** · [Descargar instalador](https://github.com/josete734/cometa/releases/download/v2.3.0/Cometa-Setup-x64.exe) · [ZIP portátil](https://github.com/josete734/cometa/releases/download/v2.3.0/Cometa-Windows-x64.zip) · **Mac con Apple Silicon** · [Descargar Cometa](https://github.com/josete734/cometa/releases/download/v2.3.0/Cometa-macOS-arm64.zip)

Pulsa **F9** (**fn + F9** en algunos Mac) para abrir el simulador de vuelo. Empiezas con un DJI Neo, a tres metros sobre la H de aterrizaje y con los motores en marcha. No hace falta dron, Internet ni descargar nada más. **Esc**, o la cruceta hacia arriba, pone la pausa; ahí están los retos. Elige el Neo o el BETAFPV Meteor75, y el campo o el taller, en **Conexión › Simulador**.

Las órdenes que recibe un dron real y sus límites de seguridad son los de la 2.2.0.

- **Un campo con el que puedes chocar.** 3.035 encinas, pinos y matorrales están donde los enseña la foto aérea. A más de 250 m de la H, unas 21.600 copas más llenan las lomas; esas son decorado y se atraviesan. La hierba, las rodadas, la corteza, el cielo y las sombras son nuevos.
- **El Neo pesa.** Se inclina mientras su cámara sigue nivelada, necesita unos metros para frenar, una racha lo desplaza entre 20 y 30 centímetros y pierde velocidad al rozar las hojas. Con un golpe fuerte se paran los motores. En vuelo libre, **Intro**, **A** en el mando o **Volver al claro** te devuelven a la H con la batería que te quedaba.
- **El Meteor75 es otra máquina.** Cada motor gira a su velocidad, la batería cae al pedir potencia, un golpe lo desequilibra, bajar por su propio chorro de aire lo sacude y la cámara, de ojo de pez, se inclina con el dron. Gas manual, Angle y Acro. Empieza en tierra, con los motores parados.
- **El Taller.** Dos salas unidas por una puerta, con una mesa para pasar por debajo y estanterías para cruzar. Chocas con lo que ves.
- **Retos, con el Neo en el campo.** Rodea la encina sin perder el tronco, sigue al caminante o aterriza en la H con viento lateral. **Repasar** enseña tu recorrido y puedes repetir desde el último punto de control anterior al fallo. Tus marcas duran hasta que cierras Cometa.
- **Desde tierra.** En vuelo libre, con **C** ves el dron desde el punto de despegue, para acostumbrarte a los mandos cuando te mira de frente.
- **Sonido.** Las hélices siguen a los motores y el aire a la velocidad. Hojas, madera y suelo suenan distinto. **Hélices y aire**, en la pausa, lo apaga.
- **La pausa lo para todo.** Posición, batería, reloj y sonido esperan con el menú abierto, al perder el foco la ventana o si se desconecta el mando que usas. Suelta los controles para seguir.
- **Baterías.** En Ajustes › Seguridad, un botón rellena la ficha de la BETAFPV LAVA II 1S de 680 mAh. Anota a mano cómo dejaste cada batería: a las 48 horas de marcar una como llena, la lista te lo recuerda. Al registrar un vuelo se borra la anotación de la batería en uso. Cometa no las mide.
- **F9 con un dron conectado ya no borra tu recorrido.** El simulador se sigue negando a abrir, pero el recorrido y las marcas de fotos y grabación se quedan como estaban.

#### Sin comprobar todavía

- **Nadie ha comparado el simulador con un Neo o un Meteor75 de verdad.** La frenada, el viento, la caída de tensión y la respuesta son aproximaciones. Sirve para practicar, no para decidir si un vuelo es seguro.
- **No se han probado un mando físico ni su vibración (solo en Windows) con el simulador nuevo.** El volumen del sonido se ha medido, pero nadie lo ha valorado de oído.
- **No se ha volado un dron real con esta versión.** Se ha probado con teclado en un Mac mini M1 y, brevemente, en una Legion Go. Comprueba los mandos sin hélices antes del primer vuelo.

## [2.2.0] — 2026-12-24

### Vision on the graphics card, on Windows

[Windows x64 installer](https://github.com/josete734/cometa/releases/download/v2.2.0/Cometa-Setup-x64.exe) · [Windows portable ZIP](https://github.com/josete734/cometa/releases/download/v2.2.0/Cometa-Windows-x64.zip) · [Mac · Apple Silicon](https://github.com/josete734/cometa/releases/download/v2.2.0/Cometa-macOS-arm64.zip)

On Windows, vision can now use the graphics card without copying files by hand.

- **One button.** In Vision › Live, **Graphics card** downloads Microsoft's engine (25 MB, from its official package, with its checksum checked), tries it in a process of its own with the models you use and removes it if the card fails the trial. A model that cannot run on the card stays on the processor; **Models in use** says where each one runs. **Remove** goes back to the processor. If vision was already running, Cometa asks you to restart it.
- **Your computer decides.** If the trial fails or hangs, Cometa deletes the download and keeps using the processor. Connecting the drone cancels a download in progress.
- **DirectML added by hand** keeps working, and the button does not show. The installer puts the processor engine back: after running it, use the button instead of copying the files again.

#### Not verified yet

- **This version has not been flown with a real drone.** It has been tested on a Legion Go and on a Mac mini M1, with a simulated DJI Neo. Check the controls without propellers before the first flight.
- **The graphics card button has only been tried on a Legion Go (Radeon 780M).** NVIDIA and Intel graphics are untested.

### La visión en la tarjeta gráfica, en Windows

**Windows 10/11 x64** · [Descargar instalador](https://github.com/josete734/cometa/releases/download/v2.2.0/Cometa-Setup-x64.exe) · [ZIP portátil](https://github.com/josete734/cometa/releases/download/v2.2.0/Cometa-Windows-x64.zip) · **Mac con Apple Silicon** · [Descargar Cometa](https://github.com/josete734/cometa/releases/download/v2.2.0/Cometa-macOS-arm64.zip)

En Windows, la visión ya puede usar la tarjeta gráfica sin copiar archivos a mano.

- **Un botón.** En Visión › En directo, **Tarjeta gráfica** descarga la pieza de Microsoft (25 MB, de su paquete oficial y con la suma comprobada), la prueba en un proceso aparte con los modelos que usas y la borra si la tarjeta no pasa la prueba. Un modelo que no pueda con la tarjeta sigue en el procesador; **Modelos en uso** dice dónde va cada uno. **Quitar** vuelve al procesador. Si la visión ya estaba en marcha, Cometa pide reiniciar.
- **Decide tu equipo.** Si la prueba falla o se cuelga, Cometa borra la descarga y sigue en el procesador. Al conectar el dron, se cancela una descarga a medias.
- **DirectML puesto a mano** sigue funcionando y el botón no sale. El instalador vuelve a poner el motor del procesador: después de ejecutarlo, usa el botón en vez de copiar los archivos otra vez.

#### Sin comprobar todavía

- **No se ha volado un dron real con esta versión.** Se ha probado en una Legion Go y en un Mac mini M1, con un DJI Neo simulado. Comprueba los mandos sin hélices antes del primer vuelo.
- **El botón de la gráfica solo se ha probado en una Legion Go (Radeon 780M).** Faltan las gráficas NVIDIA e Intel.

## [2.1.0] — 2026-12-24

### Less power and smoother video

[Windows x64 installer](https://github.com/josete734/cometa/releases/download/v2.1.0/Cometa-Setup-x64.exe) · [Windows portable ZIP](https://github.com/josete734/cometa/releases/download/v2.1.0/Cometa-Windows-x64.zip) · [Mac · Apple Silicon](https://github.com/josete734/cometa/releases/download/v2.1.0/Cometa-macOS-arm64.zip)

Cometa does the same with less work. On a Legion Go, the map in flight and the drone video need about 40 % less power. The orders sent to the drone and its safety limits are the ones in 2.0.

- **Legion Go.** Processor and graphics together, plugged in: map in flight from 18.1 to 11.0 W, drone video from 15.3 to 9.7 W and simulator from 21.7 to 15.0 W. With the map in flight, Cometa uses about 750 MB of memory instead of 980.
- **Mac.** The whole computer, a Mac mini M1: drone video from 13.3 to 9.4 W, and from 19.9 to 10.3 W with YOLO26n looking at it.
- **Map and simulator.** The position of the drone is updated 60 times per second, instead of 38 to 48. Half a minute after you leave the simulator, its memory is given back.
- **Power mode.** In Settings › System you choose Saver, Balanced or Maximum: how many pictures vision looks at and how often the simulator is drawn. The drone video and the controls are the same in all three.
- **Video on a Mac.** The graphics card decodes it too, if it keeps up. If it fails, the processor takes over.
- **Vision on a Mac.** The YOLO models run on the graphics card: on an M1, YOLO26n takes 9 ms per picture instead of 51. RF-DETR, DeepForest and the photo classifiers stay on the processor.
- **Vision on Windows.** The download runs it on the processor, as before. If you have added DirectML by hand to use the graphics card (the installation guide says how), video and vision no longer wait for each other: on the Legion Go the video keeps its 30 pictures per second, where it used to fall to about 20, and the longest freeze goes from about 1 s to 0.08 s.
- **Flights.** With 30 flights on a Mac mini M1, going back to the list takes 8 ms instead of 571, and preparing their copy for the cloud takes 0.5 s instead of 4.5.
- **Saved maps.** A sheet of up to 4096 pixels a side opens in 2 ms instead of 264. If you export it in the format it already has, it comes out as it was, without being compressed again.

#### What changes if you come from 2.0

- **Balanced** is the mode it starts in. It counts crowns 4 times per second, where it used to be 12, and on a 144 Hz screen it draws the simulator about 70 times per second. **Maximum** leaves both as they were.
- **YOLO26 X and RF-DETR**, with DirectML, use about 2 W more on the Legion Go, because video and vision now work at the same time.

#### Fixed

- **First connection of the day, on Windows.** The video could stay on the processor for the whole session. Now Cometa tries the graphics card again, with three attempts in all.
- **Fire & Smoke, on Windows with DirectML,** still ran on the processor. On a Radeon 780M it goes from 130 to 13 ms per picture.
- **Cockpit.** The link box and the other live figures no longer change size with each digit.

#### Not verified yet

- **This version has not been flown with a real drone.** It has been tested on a Legion Go and on a Mac mini M1, with a simulated DJI Neo that repeats the video of a real flight. Check the controls without propellers before the first flight.
- **Battery life** has not been measured: all the figures are with the computer plugged in. The Mac ones were taken with the Cometa page in Chrome; the window of the app has not been measured. Nor have NVIDIA and Intel graphics, or any Mac after the M1. A physical gamepad and touch input are still untested.

### Menos consumo y vídeo más fluido

**Windows 10/11 x64** · [Descargar instalador](https://github.com/josete734/cometa/releases/download/v2.1.0/Cometa-Setup-x64.exe) · [ZIP portátil](https://github.com/josete734/cometa/releases/download/v2.1.0/Cometa-Windows-x64.zip) · **Mac con Apple Silicon** · [Descargar Cometa](https://github.com/josete734/cometa/releases/download/v2.1.0/Cometa-macOS-arm64.zip)

Cometa hace lo mismo con menos trabajo. En una Legion Go, el mapa en vuelo y el vídeo del dron gastan alrededor de un 40 % menos. Las órdenes que recibe el dron y sus límites de seguridad son los de la 2.0.

- **Legion Go.** Procesador y gráfica juntos, con el cargador puesto: mapa en vuelo de 18,1 a 11,0 W, vídeo del dron de 15,3 a 9,7 W y simulador de 21,7 a 15,0 W. Con el mapa en vuelo, Cometa ocupa unos 750 MB de memoria en vez de 980.
- **Mac.** El equipo entero, un Mac mini M1: vídeo del dron de 13,3 a 9,4 W, y de 19,9 a 10,3 W con YOLO26n mirándolo.
- **Mapa y simulador.** La posición del dron se actualiza 60 veces por segundo, en vez de entre 38 y 48. Medio minuto después de salir del simulador, se libera su memoria.
- **Modo de energía.** En Ajustes › Sistema eliges Ahorro, Equilibrado o Máximo: cuántas imágenes mira la visión y cada cuánto se dibuja el simulador. El vídeo del dron y el mando van igual en los tres.
- **Vídeo en Mac.** También lo descodifica la gráfica, si aguanta el ritmo. Si falla, sigue el procesador.
- **Visión en Mac.** Los modelos YOLO usan la gráfica: en un M1, YOLO26n tarda 9 ms por imagen en vez de 51. RF-DETR, DeepForest y los clasificadores de fotos siguen en el procesador.
- **Visión en Windows.** La descarga la hace en el procesador, como antes. Si has añadido DirectML a mano para usar la gráfica (la guía de instalación dice cómo), el vídeo y la visión ya no se esperan uno a otro: en la Legion Go el vídeo mantiene sus 30 imágenes por segundo, donde antes caía a unas 20, y el parón más largo pasa de alrededor de 1 s a 0,08 s.
- **Vuelos.** Con 30 vuelos en un Mac mini M1, volver a la lista tarda 8 ms en vez de 571, y preparar su copia para la nube, 0,5 s en vez de 4,5.
- **Mapas guardados.** Una hoja de hasta 4096 píxeles de lado se abre en 2 ms en vez de 264. Si la exportas en el formato que ya tiene, sale como estaba, sin volver a comprimirla.

#### Qué cambia si vienes de la 2.0

- **Equilibrado** es el modo con el que empieza. Cuenta copas 4 veces por segundo, cuando antes eran 12, y en una pantalla de 144 Hz dibuja el simulador unas 70 veces por segundo. **Máximo** deja las dos cosas como estaban.
- **YOLO26 X y RF-DETR**, con DirectML, gastan unos 2 W más en la Legion Go, porque ahora el vídeo y la visión trabajan a la vez.

#### Arreglado

- **Primera conexión del día, en Windows.** El vídeo podía quedarse en el procesador toda la sesión. Ahora Cometa vuelve a probar la gráfica, con tres intentos en total.
- **Fire & Smoke, en Windows con DirectML,** seguía en el procesador. En una Radeon 780M pasa de 130 a 13 ms por imagen.
- **Cabina.** La caja del enlace y las demás cifras en directo ya no cambian de tamaño con cada dígito.

#### Sin comprobar todavía

- **No se ha volado un dron real con esta versión.** Se ha probado en una Legion Go y en un Mac mini M1, con un DJI Neo simulado que repite el vídeo de un vuelo real. Comprueba los mandos sin hélices antes del primer vuelo.
- **La duración de la batería** no está medida: todas las cifras son con el equipo enchufado. Las del Mac se tomaron con la página de Cometa en Chrome; la ventana de la aplicación no está medida. Tampoco las gráficas NVIDIA e Intel ni los Mac posteriores al M1. Siguen sin probar un mando físico y la pantalla táctil.

## [2.0.0] — 2026-12-23

### A new interface from start to finish

[Windows x64 installer](https://github.com/josete734/cometa/releases/download/v2.0.0/Cometa-Setup-x64.exe) · [Windows portable ZIP](https://github.com/josete734/cometa/releases/download/v2.0.0/Cometa-Windows-x64.zip) · [Mac · Apple Silicon](https://github.com/josete734/cometa/releases/download/v2.0.0/Cometa-macOS-arm64.zip)

The cockpit, the menus, the maps and the simulator have been drawn again for small and large screens, and for mouse, touch, keyboard and gamepad. The flight code is the same one, with the fixes listed below.

- **Cockpit.** The picture takes the center. F8, or its button, leaves only the picture with the landing controls still at hand. Without a camera the map takes its place, follows the drone and draws its track. The Home key (fn + ← on a Mac laptop) asks to return home.
- **Maps.** Find a town (every one in Spain, and those above 5,000 people elsewhere) or coordinates, or tap a point to see its height, the wind and the published zones. One page downloads streets, aerial photos and terrain, with sizes, progress and a way to cancel. Cometa remembers where the drone was last seen.
- **Planner.** Tap to add points and drag to move them. The profile marks where the route flies too low. Cover an area with parallel passes, open and save GPX and KML, and check a summary before uploading over MAVLink. Cometa asks before closing with unsaved changes.
- **Flights.** Video, route, charts, events and photos share one page and one clock. The flight in progress opens too. The PDF report is new and comes out in your language (in English for Russian and Chinese).
- **Simulator.** A new 3D field with evening sky, haze and shadows. If the graphics card fails, it goes on with the processor.
- **Autopilot.** Pick an exercise, see on the map what is going to happen, start it from the cockpit and review it afterwards. It only flies in the simulator.
- **Betaflight bench.** Plug in the board and Connection becomes the bench: a drawing that leans like the real board, axes, receiver, guided failsafe test and black box. It only reads.
- **Vision.** Each model has a page with what it finds, what it needs and, if it cannot run, why. People, vehicles and 73 species are named in your language.
- **Assistant.** With AI added, it answers in the language of the question, and it can be stopped. The voice model is downloaded from the app.
- **Settings.** Eleven sections with search. The response curve moves with the stick, the gamepad is drawn on screen and the geofence is to scale. The language changes at once.
- **Accessibility.** Interface up to 200 %, as far as the window allows. Everything can be reached with the keyboard or the gamepad, screen readers get a name for each control, and motion can be reduced.

#### What changes if you come from 1.13

- **Esc no longer closes Cometa.** It goes back one step. Quit with the window button, Cmd + Q, Alt + F4 or Settings › System.
- **Without GPS** you confirm every takeoff, also when you climb again after landing.
- **Confirmations.** The focus starts on Cancel. If something interrupts **Land now**, hold it again from the beginning.
- **Gamepad.** On the USB bench, A and X no longer connect or export.
- **ELRS and MAVLink.** The cockpit only has the buttons that link can obey. Record, Photo and Vision come with the HDMI video.
- **Cloud.** The live cockpit has its own switch and starts off, also if you were already syncing.
- **Voice.** Answers are read aloud only if voice is on.
- **Updates.** A line in the sidebar replaces the dialog at startup.
- **Log.** It no longer opens by itself with the first error. Settings › Log keeps the count.
- **Data over the video.** Settings › Video shows or hides each piece. Pieces can no longer be dragged and the three styles are gone.
- **New places.** History, Map, Player and Charts are now **Flights**. The model store is **Vision › Models**. Links is **Settings › Web panel and cloud**. Laboratory is part of the bench.
- **Limits.** The geofence starts at 10 m high. Plans no longer have a return altitude, because no drone used it.
- **Screen.** It stays on while a drone, a capture card or the simulator is running.
- **Windows** needs WebView2, included in Windows 11 and in almost every Windows 10. If it is missing, Cometa opens the Microsoft download.
- **Scripts.** The environment variables that opened a page or saved a picture at startup are gone.

#### Fixed

- **Betaflight.** Pitch was read upside down. Earlier recordings keep the old sign. If the board refuses to arm, Cometa gives the real reason. The guided failsafe test checks the right throttle channel, fails after 15 s without a reaction and no longer counts a loose cable as a pass.
- **MAVLink.** A live vehicle can leave Safe. Land and disarm are sent again until the vehicle accepts them, and **Land now** is sent at last. Losing the link in flight raises the alarm; if you ask to land then, the order waits up to 10 s for the link. Cometa asks an ArduPilot that keeps quiet for its data and shows heading, speed, distance, flight time and mode. Uploaded missions keep their first point and their speed. The home point no longer disappears after 60 s.
- **MAVLink takeoff.** An ArduPilot refused to arm and a PX4 dragged itself along the ground. Now both climb to 2 m, and if the autopilot refuses, the cockpit says why. **Land** calls off a takeoff that has just been asked for. With the keyboard, Cometa asks first.
- **MAVLink sticks.** Opening a menu or another window in flight left the drone without sticks and sent it home. Now they stay centred. When landing, let go of the sticks: they come back when you push them again. Turning safe mode on in flight still lets go of the drone, and now it says so.
- **MAVLink with HDMI.** The flight is saved with its position, height and battery, also while the capture card has no signal. The horizon is drawn over the picture and Vision places what it finds.
- **MAVLink with a gamepad.** Take off was always blocked with "No gamepad". The stick mode and reversed axes changed in Settings now reach the drone when controls are enabled again.
- **ELRS.** With GPS, the cockpit shows speed and course. Losing the link sounds an alarm. A battery percentage the controller never sent no longer counts as empty.
- **Geofence.** Leaving it is said in the cockpit, with the way back, and sounds a warning. Before, with a real drone, it only went to the log.
- **Settings.** Only the limits and responses that the connected link obeys are shown. "Throttle on release" is gone because no drone used it, and so is "Flight data on the picture" when streaming, which only painted a dot.
- **DJI Neo.** A wrong Wi-Fi name no longer deletes the pairing. Disconnecting no longer freezes the window. A slow disk cannot hold up the flight.
- **Gamepad.** If the interface stops responding, the gamepad still flies and lands.
- **Your position.** The one worked out from the internet connection can be kilometers off. It still centers the map, but it is no longer drawn as you or used for distances.
- **Recording.** HDMI video and the copies with data are saved in H.264, which any browser can play. The DJI Neo video is still kept as it arrives, in HEVC. If the disk fills up, Cometa says so and keeps what was recorded. On a Mac, flights are no longer sent to a network drive.
- **Streaming.** RTMP now sends video. It only goes to a program on this computer and never during a flight.
- **Cloud.** An interrupted sync goes on where it stopped and large videos can be retried.
- **Traffic.** ADS-B measures from the drone, warns by distance when it does not know your height and forgets aircraft that stopped reporting.
- **Files.** GPX keeps waits and photos. An orthophoto in an unknown coordinate system is no longer placed on the map. A damaged battery log is copied before it is replaced.
- **Copy.** A text with accents, such as the diagnostics, is pasted as it was, on a Mac and on Windows.
- **Windows.** No black console window appears. The update replaces the program in a single operation.
- **Messages.** Errors say what to do. The technical cause goes to the log.

#### Not verified yet

- **This version has not been flown with a real drone.** MAVLink has flown in simulation with ArduCopter 4.7.3 and PX4 1.17 and 1.18. Streaming and the USB bench have only been tested with simulated equipment. Check the controls without propellers before the first flight.

### Una interfaz nueva de principio a fin

**Windows 10/11 x64** · [Descargar instalador](https://github.com/josete734/cometa/releases/download/v2.0.0/Cometa-Setup-x64.exe) · [ZIP portátil](https://github.com/josete734/cometa/releases/download/v2.0.0/Cometa-Windows-x64.zip) · **Mac con Apple Silicon** · [Descargar Cometa](https://github.com/josete734/cometa/releases/download/v2.0.0/Cometa-macOS-arm64.zip)

La cabina, los menús, los mapas y el simulador se han dibujado de nuevo para pantallas pequeñas y grandes, y para ratón, dedo, teclado y mando. El código de vuelo es el mismo, con los arreglos de más abajo.

- **Cabina.** La imagen ocupa el centro. F8, o su botón, deja solo la imagen con lo que aterriza siempre a mano. Sin cámara, el mapa ocupa su sitio, sigue al dron y dibuja su recorrido. La tecla Inicio (fn + ← en un portátil Mac) pide volver a casa.
- **Mapas.** Busca un pueblo (todos los de España y los de más de 5.000 habitantes del resto del mundo) o unas coordenadas, o toca un punto para ver su altitud, el viento y las zonas publicadas. Una sola página descarga calles, foto aérea y relieve, con tamaños, avance y botón de cancelar. Cometa recuerda dónde se vio el dron por última vez.
- **Planificador.** Toca para poner puntos y arrastra para moverlos. El perfil marca dónde la ruta pasa demasiado baja. Cubre un área con pasadas paralelas, abre y guarda GPX y KML, y revisa un resumen antes de subirlo por MAVLink. Cometa pregunta antes de cerrarse con cambios sin guardar.
- **Vuelos.** Vídeo, ruta, gráficas, sucesos y fotos comparten página y reloj. El vuelo en curso también se abre. El informe PDF es nuevo y sale en tu idioma (en ruso y chino, en inglés).
- **Simulador.** Un campo 3D nuevo con cielo de tarde, bruma y sombras. Si falla la tarjeta gráfica, sigue con el procesador.
- **Autopilot.** Elige un ejercicio, mira en el mapa lo que va a pasar, empieza desde la cabina y repásalo después. Solo vuela en el simulador.
- **Banco Betaflight.** Al enchufar la placa, Conexión se convierte en el banco: un dibujo que se inclina como la placa real, ejes, receptor, prueba guiada de failsafe y caja negra. Solo lee.
- **Visión.** Cada modelo tiene una ficha con lo que encuentra, lo que necesita y, si no puede funcionar, por qué. Las personas, los vehículos y 73 especies salen con su nombre en tu idioma.
- **Asistente.** Con una IA añadida, contesta en el idioma de la pregunta, y se puede parar. El modelo de voz se descarga desde la aplicación.
- **Ajustes.** Once secciones con buscador. La curva de respuesta se mueve con la palanca, el mando sale dibujado y la geocerca está a escala. El idioma cambia al momento.
- **Accesibilidad.** Interfaz de hasta el 200 %, lo que quepa en la ventana. A todo se llega con el teclado o con el mando, los lectores de pantalla leen el nombre de cada control y se puede reducir el movimiento.

#### Qué cambia si vienes de la 1.13

- **Esc ya no cierra Cometa.** Vuelve un paso. Se sale con el botón de la ventana, Cmd + Q, Alt + F4 o Ajustes › Sistema.
- **Sin GPS** hay que confirmar cada despegue, también al volver a subir después de aterrizar.
- **Confirmaciones.** El foco empieza en Cancelar. Si algo interrumpe **Aterrizar ya**, hay que mantenerlo de nuevo desde el principio.
- **Mando.** En el banco USB, A y X ya no conectan ni exportan.
- **ELRS y MAVLink.** La cabina solo tiene los botones que ese enlace puede cumplir. Grabar, Foto y Visión salen con el vídeo por HDMI.
- **Nube.** La cabina en directo tiene su propio interruptor y empieza apagada, también si ya sincronizabas.
- **Voz.** Las respuestas solo se leen en voz alta si la voz está encendida.
- **Actualizaciones.** Una línea en la barra lateral sustituye al diálogo del arranque.
- **Registro.** Ya no se abre solo con el primer error. Ajustes › Registro lleva la cuenta.
- **Datos sobre el vídeo.** En Ajustes › Vídeo se enseña o se oculta cada pieza. Ya no se arrastran y desaparecen los tres estilos.
- **Sitios nuevos.** Historial, Mapa, Reproductor y Gráficas son ahora **Vuelos**. La tienda de modelos es **Visión › Modelos**. Enlaces es **Ajustes › Panel web y nube**. Laboratorio forma parte del banco.
- **Límites.** La geocerca empieza en 10 m de altura. Los planes ya no llevan altura de vuelta, porque ningún dron la usaba.
- **Pantalla.** No se apaga mientras haya un dron, una capturadora o el simulador en marcha.
- **Windows** necesita WebView2, incluido en Windows 11 y en casi todos los Windows 10. Si falta, Cometa abre la descarga de Microsoft.
- **Guiones.** Desaparecen las variables de entorno que abrían una página o guardaban una imagen al arrancar.

#### Arreglado

- **Betaflight.** El cabeceo se leía al revés. Las grabaciones anteriores conservan el signo antiguo. Si la placa no deja armar, Cometa dice el motivo real. La prueba guiada de failsafe mira el canal de gas correcto, falla a los 15 s sin reacción y ya no da por buena la prueba si se suelta el cable.
- **MAVLink.** Un vehículo conectado puede salir de Seguro. Aterrizar y desarmar se reenvían hasta que el vehículo los acepta, y **Aterrizar ya** por fin se envía. Perder el enlace en vuelo da la alarma; si entonces pides aterrizar, la orden espera el enlace hasta 10 s. Cometa pide sus datos a un ArduPilot que calla y enseña rumbo, velocidad, distancia, tiempo de vuelo y modo. Las misiones subidas conservan su primer punto y su velocidad. El punto de casa ya no desaparece a los 60 s.
- **Despegar por MAVLink.** Un ArduPilot se negaba a armar y un PX4 se arrastraba por el suelo. Ahora los dos suben a 2 m y, si el autopiloto se niega, la cabina dice por qué. **Aterrizar** anula un despegue recién pedido. Con el teclado, Cometa pregunta antes.
- **Palancas por MAVLink.** Abrir un menú u otra ventana en vuelo dejaba al dron sin palancas y se iba a casa. Ahora siguen centradas. Al aterrizar, suelta las palancas: vuelven cuando empujas de nuevo. Poner el seguro en vuelo sigue soltando el dron, y ahora lo dice.
- **MAVLink con HDMI.** El vuelo se guarda con su posición, altura y batería, también mientras la capturadora no tiene señal. El horizonte sale sobre la imagen y Visión sitúa lo que encuentra.
- **MAVLink con mando.** Despegar estaba siempre bloqueado con «Sin mando». El modo de las palancas y las inversiones que cambias en Ajustes llegan al dron al volver a activar los mandos.
- **ELRS.** Con GPS, la cabina enseña la velocidad y el rumbo. Perder el enlace hace sonar la alarma. Un porcentaje de batería que la controladora no ha enviado nunca ya no cuenta como vacía.
- **Geocerca.** Salirse se dice en la cabina, con cómo volver, y suena un aviso. Antes, con un dron de verdad, solo iba al registro.
- **Ajustes.** Solo salen los límites y las respuestas que cumple el enlace conectado. Desaparece «Gas al soltar», porque ningún dron lo usaba, y «Datos del vuelo sobre la imagen» de la emisión, que solo pintaba un punto.
- **DJI Neo.** Escribir mal el nombre de la Wi-Fi ya no borra el emparejamiento. Desconectar ya no congela la ventana. Un disco lento no puede frenar el vuelo.
- **Mando.** Si la interfaz deja de responder, el mando sigue volando y aterrizando.
- **Tu posición.** La que se calcula por la conexión a internet puede fallar varios kilómetros. Sigue centrando el mapa, pero ya no te dibuja ni mide distancias.
- **Grabación.** El vídeo por HDMI y las copias con datos se guardan en H.264, que se abre en cualquier navegador. El del DJI Neo se sigue guardando como llega, en HEVC. Si el disco se llena, Cometa avisa y guarda lo grabado. En Mac, los vuelos ya no van a parar a un disco de red.
- **Emisión.** RTMP ya envía vídeo. Solo va a un programa de este equipo y nunca en vuelo.
- **Nube.** Una copia interrumpida sigue por donde iba y los vídeos grandes se pueden reintentar.
- **Tráfico.** ADS-B mide desde el dron, avisa por distancia cuando no conoce tu altura y olvida los aviones que dejan de emitir.
- **Archivos.** GPX conserva esperas y fotos. Una ortofoto con un sistema de coordenadas desconocido ya no se coloca en el mapa. Un diario de baterías dañado se copia antes de sustituirlo.
- **Copiar.** Un texto con acentos, como el diagnóstico, se pega tal cual, en Mac y en Windows.
- **Windows.** Ya no aparece una consola negra. La actualización cambia el programa en una sola operación.
- **Mensajes.** Los errores dicen qué hacer. La causa técnica va al registro.

#### Sin comprobar todavía

- **No se ha volado un dron real con esta versión.** MAVLink ha volado en simulación con ArduCopter 4.7.3 y con PX4 1.17 y 1.18. La emisión y el banco USB solo se han probado con equipos simulados. Comprueba los mandos sin hélices antes del primer vuelo.

## [1.13.4] — 2026-12-21

### Meteor practice and ELRS feedback

[Windows x64 installer](https://github.com/josete734/cometa/releases/download/v1.13.4/Cometa-Setup-x64.exe) · [Windows portable ZIP](https://github.com/josete734/cometa/releases/download/v1.13.4/Cometa-Windows-x64.zip) · [Mac · Apple Silicon](https://github.com/josete734/cometa/releases/download/v1.13.4/Cometa-macOS-arm64.zip)

- **F9 → F7 → Manual ELRS.** Practice from the ground in still air or switch on wind. Center holds throttle. Altitude and position remain manual. Assisted Angle is available separately.
- **BETAFPV.** Arming requires a recent ready report. Unknown modes, failsafe and arming restrictions block new starts. Hold LB + RB for 0.3 s to request disarm. In flight this causes a fall. Minimum throttle alone does not disarm. Check the FC acknowledgement.
- **Diagnostics.** Corrected throttle and yaw labels in the MSP bench. HDMI gaps and sampled control data are recorded independently. GPU rendering is now the simulator default with CPU fallback.
- **Flight testing pending.** Verify controls on the bench with propellers removed. This update does not calibrate the aircraft or add position hold.

### Práctica del Meteor y confirmación de ELRS

- **F9 → F7 → ELRS manual.** Empieza en tierra con la curva del mando, gas progresivo y viento opcional. Al centrar se mantiene el gas. La altura y la posición siguen siendo manuales. El perfil Angle asistido se conserva por separado.
- **Controladora.** Se exige un aviso reciente de modo listo para solicitar armado. Se distinguen STAB, ANGL, inhibiciones y fallos. El banco muestra gas y guiñada en sus ejes correctos.
- **Registro.** Los cortes HDMI se cuentan entre imágenes recibidas. El registro del enlace incluye muestras del mando y los canales enviados aun cuando se interrumpe la imagen.
- **Pendiente de validar en vuelo.** Comprueba los controles en banco sin hélices. Esta actualización conserva la calibración del aparato y no incorpora retención de posición.

- **BETAFPV.** Mantener LB + RB juntos durante 0,3 s envía gas mínimo y ARM abajo. La pantalla espera confirmación de Betaflight. Desarmar en el aire provoca una caída. El gas mínimo por sí solo no desarma.
- **Mando.** La prueba en seco muestra alabeo, cabeceo y los dos botones de corte. En la Legion, LB y RB se leen directamente aunque el asistente haya reasignado el gimbal a la cruceta. La curva ANGLE progresiva es opcional, solo para la conexión actual y sin cambios de gas ni guiñada.
- **Telemetría y vídeo.** Protección frente al falso 100 % con tensión crítica de una celda. La recuperación de la capturadora en Windows mantiene la preferencia por formatos más ligeros tras cada corte.
- **Simulador.** La práctica usa la GPU por defecto. El motor 3D se inicia al mostrar el escenario. Si la GPU falla, la práctica continúa por CPU.
- **Rendimiento.** El medidor de la interfaz guarda sus resultados sin pedir una captura de pantalla. La ruta de prueba 3D conserva su informe independiente.

## [1.13.3] — 2026-12-21

### Connections and BETAFPV throttle

[Windows x64 installer](https://github.com/josete734/cometa/releases/download/v1.13.3/Cometa-Setup-x64.exe) · [Windows portable ZIP](https://github.com/josete734/cometa/releases/download/v1.13.3/Cometa-Windows-x64.zip) · [Mac · Apple Silicon](https://github.com/josete734/cometa/releases/download/v1.13.3/Cometa-macOS-arm64.zip)

- **Connect drone** and F1 open a choice of DJI Neo, BETAFPV, Betaflight or MAVLink. Selecting an identified device starts the connection. You can retry the Micro TX without closing the video feed.
- **New ELRS controls.** Arming still requires minimum throttle. After Betaflight confirms arming, center both sticks and press **Start climb**. The button keeps throttle at minimum. Moving the stick up or down adjusts throttle. Center holds the last setting. Full down locks minimum throttle until you explicitly unlock it again.
- **Check the new controls with propellers removed before flying.** Altitude remains manual. This release has not been validated in flight. Two recent disarm reports from Betaflight return Cometa to SAFE.
- **Video and menus.** Windows waits for a disconnected USB capture device and tries lighter video modes after repeated interruptions. Alerts appear over the menu without moving its controls.

### Conexión y gas de BETAFPV

**Windows 10/11 x64** · [Descargar instalador](https://github.com/josete734/cometa/releases/download/v1.13.3/Cometa-Setup-x64.exe) · [ZIP portátil](https://github.com/josete734/cometa/releases/download/v1.13.3/Cometa-Windows-x64.zip) · **Mac con Apple Silicon** · [Descargar Cometa](https://github.com/josete734/cometa/releases/download/v1.13.3/Cometa-macOS-arm64.zip)

- **Conectar dron** y F1 permiten elegir DJI Neo, BETAFPV, Betaflight o MAVLink. La selección inicia la conexión si el equipo está identificado. Puedes reintentar el Micro TX sin cerrar el vídeo.
- **Nuevo control ELRS.** El armado sigue exigiendo gas mínimo. Cuando Betaflight confirme el armado, centra ambas palancas y pulsa **Iniciar subida**. El botón mantiene el gas al mínimo. Mueve la palanca hacia arriba o abajo para regularlo. Al centrarla se conserva el último porcentaje. Abajo del todo bloquea el mínimo hasta que vuelvas a habilitar el ajuste.
- **Comprueba el nuevo control sin hélices antes de volar.** La altura es manual. Falta validar esta versión en vuelo. Dos informes recientes de desarmado de Betaflight devuelven Cometa a SEGURO.
- **Vídeo y menús.** Windows espera a que vuelva la capturadora USB y prueba formatos más ligeros ante cortes repetidos. Los avisos se superponen al menú sin mover los controles.

## [1.13.2] — 2026-12-21

### BETAFPV and live detection

[Windows x64 installer](https://github.com/josete734/cometa/releases/download/v1.13.2/Cometa-Setup-x64.exe) · [Windows portable ZIP](https://github.com/josete734/cometa/releases/download/v1.13.2/Cometa-Windows-x64.zip) · [Mac · Apple Silicon](https://github.com/josete734/cometa/releases/download/v1.13.2/Cometa-macOS-arm64.zip)

- **BETAFPV.** The bench identifies MSP and CRSF ports on Betaflight 4.5, discards stale readings and limits reconnection attempts.
- **Radio.** Starting CRSF control requires recent telemetry and valid link statistics. A failsafe warning blocks startup. These changes have been tested on the bench. In-flight operation remains unverified.
- **Vision.** The live detector checks the selected model with one inference. If RF-DETR repeatedly takes over 500 ms, Cometa tries a different DirectML configuration, then falls back to CPU if the slowdown persists.
- **Since 1.11.1.** The update also includes the Grafito 2 interface, offline map fixes, model comparisons, simulator improvements and revised smoke alerts.

### BETAFPV y detección en directo

**Windows 10/11 x64** · [Descargar instalador](https://github.com/josete734/cometa/releases/download/v1.13.2/Cometa-Setup-x64.exe) · [ZIP portátil](https://github.com/josete734/cometa/releases/download/v1.13.2/Cometa-Windows-x64.zip) · **Mac con Apple Silicon** · [Descargar Cometa](https://github.com/josete734/cometa/releases/download/v1.13.2/Cometa-macOS-arm64.zip)

- **Banco BETAFPV.** Cometa identifica los puertos MSP y CRSF de Betaflight 4.5, descarta lecturas antiguas y limita los reintentos de conexión.
- **Radio.** Para iniciar el control por CRSF se exigen telemetría y estadísticas recientes con enlace válido. Un aviso de failsafe bloquea el inicio del control. Las pruebas se han hecho en banco. Queda pendiente la validación en vuelo.
- **Visión.** El detector en directo comprueba el modelo con una sola inferencia. Si RF-DETR supera repetidamente los 500 ms, Cometa prueba otra configuración de DirectML y, si persiste la lentitud, usa la CPU.
- **Desde la 1.11.1.** La actualización también incluye la interfaz Grafito 2, correcciones de mapas sin conexión, comparativas de modelos, mejoras del simulador y ajustes en los avisos de humo.

## [1.13.1] — 2026-12-20

### Grafito 2

- **Offline maps.** If the Protomaps index is unreachable, Cometa checks a recent daily archive directly. It validates the format and size before offering a regional download.
- **Flight.** The viewer reserves separate space for notices, battery, weather and flight data. Return to home shows why it is unavailable before the pilot tries it.
- **Model store.** Filter by task and compare examples and file sizes before choosing what to install.
- **Missions.** The practice map uses the full workspace while editing. Arrows mark the direction of each sweep.

### Grafito 2 en español

- **Mapas sin conexión.** Si el índice de Protomaps no responde, Cometa consulta directamente un archivo diario reciente. Antes de ofrecer la descarga regional comprueba el formato y el tamaño.
- **Vuelo.** El visor separa avisos, batería, tiempo y telemetría. El botón de retorno indica por qué está bloqueado.
- **Tienda de modelos.** Filtra por tarea y compara ejemplos y tamaños antes de elegir qué instalar.
- **Misiones.** La zona de práctica se amplía al editarla. Las flechas muestran el sentido de cada barrido.

## [1.13.0] — 2026-12-20

Internal Grafito 2 candidate. The flight, model store and mission changes are included in 1.13.1.

Candidata interna de Grafito 2. La 1.13.1 incluye los cambios de vuelo, tienda y misiones.

## [1.12.0] — 2026-12-20

### Flight tools, smoke alerts and cloud sync

- **Vision.** A question mark flags unconfirmed smoke. A plus sign marks a persistent track. Overlapping boxes on a single plume now share a vote. On the bundled clip, false smoke alerts across three separate model runs fell from seven to zero on a Legion Go and from six to zero on a Mac. The same clip was used to tune the filter. Review the image before acting on an alert.
- **Flying and planning.** Updated flight controls, simulator lessons, map tools and mission editing. History can match several search terms and filter flights by their contents.
- **Model store.** Installed weights from the previous pack remain recognizable. The store identifies changed exports and offers an update.
- **Optional cloud panel.** Pause and resume file uploads, compare more flights, and check each device’s last completed sync. An empty folder on one device preserves the flights uploaded by others.

### Vuelo, avisos de humo y sincronización

- **Visión.** Una interrogación indica humo sin confirmar y el signo más identifica una pista persistente. Las cajas solapadas sobre una misma columna comparten voto. En el vídeo incluido, los falsos avisos de humo de tres modelos probados por separado bajaron de siete a cero en la Legion Go y de seis a cero en el Mac. Se usó el mismo vídeo para ajustar el filtro. Revisa la imagen antes de actuar.
- **Vuelo y planificación.** Mejoras en los controles de vuelo, las lecciones del simulador, los mapas y la edición de misiones. El historial permite combinar términos de búsqueda y filtrar los vuelos por contenido.
- **Tienda de modelos.** Reconoce los pesos instalados del paquete anterior e indica qué modelos tienen una nueva versión disponible.
- **Panel opcional en la nube.** Permite pausar y reanudar las subidas, comparar más vuelos y consultar la última sincronización de cada dispositivo. Una carpeta vacía conserva los vuelos que aportaron los demás equipos.

## [1.11.1] — 2026-12-19

### RF-DETR Medium loads on DirectML

[Windows x64 installer](https://github.com/josete734/cometa/releases/download/v1.11.1/Cometa-Setup-x64.exe) · [Windows portable ZIP](https://github.com/josete734/cometa/releases/download/v1.11.1/Cometa-Windows-x64.zip) · [Mac · Apple Silicon](https://github.com/josete734/cometa/releases/download/v1.11.1/Cometa-macOS-arm64.zip)

- **New RF-DETR Medium export.** The Model store's RF-DETR Medium (DroneMegaDetector v1.1, MIT) has been re-exported with `rfdetr` 1.13.2 at 640 pixels, ONNX opset 17 and the same `[1,300,6]` output and class order. The previous export failed DirectML graph initialization on Windows and fell back to CPU; the new graph loads on DirectML. Measured on a Legion Go (Ryzen Z1 Extreme, Radeon 780M, ONNX Runtime 1.24.4, 30 runs), it takes about 145 ms per 640×640 image (p95 146 ms, ~6.9 fps) instead of the 592 ms (~1.7 fps) two-thread CPU fallback. Detections on the test image match the previous export. Integer division and modulo in the in-graph decoding were replaced with lookup tables so DirectML does not move an int64 Mod node to the CPU.
- **Model pack `models-2026.12.2`.** The store downloads the new conversion from the new model pack; MegaDetector V6 MIT is unchanged and the older `models-2026.12.1` pack stays published for earlier app versions. The published files, hashes and rebuild recipe are updated, and the export script reproduces the new graph.

### RF-DETR Medium carga en DirectML

**Windows 10/11 x64** · [Descargar instalador](https://github.com/josete734/cometa/releases/download/v1.11.1/Cometa-Setup-x64.exe) · [ZIP portátil](https://github.com/josete734/cometa/releases/download/v1.11.1/Cometa-Windows-x64.zip) · **Mac con Apple Silicon** · [Descargar Cometa](https://github.com/josete734/cometa/releases/download/v1.11.1/Cometa-macOS-arm64.zip)

- **Nueva exportación de RF-DETR Medium.** El RF-DETR Medium de la Tienda de modelos (DroneMegaDetector v1.1, MIT) se ha reexportado con `rfdetr` 1.13.2 a 640 píxeles, opset 17 de ONNX y la misma salida `[1,300,6]` y orden de clases. La exportación anterior fallaba al inicializar DirectML en Windows y caía a CPU; el grafo nuevo carga en DirectML. Medido en una Legion Go (Ryzen Z1 Extreme, Radeon 780M, ONNX Runtime 1.24.4, 30 pasadas), tarda unos 145 ms por imagen de 640×640 (p95 146 ms, ~6,9 fps) frente a los 592 ms (~1,7 fps) del respaldo de CPU con dos hilos. Las detecciones en la imagen de prueba coinciden con la exportación anterior. La división y el módulo enteros del decodificado dentro del grafo se sustituyeron por tablas de consulta para que DirectML no mueva un nodo Mod int64 a la CPU.
- **Paquete de modelos `models-2026.12.2`.** La tienda descarga la conversión nueva desde el paquete nuevo; MegaDetector V6 MIT no cambia y el paquete anterior `models-2026.12.1` sigue publicado para versiones antiguas de la app. Se actualizan los archivos publicados, los hashes y la receta de reconstrucción, y el script de exportación reproduce el grafo nuevo.

## [1.11.0] — 2026-12-19

### Clearer menus and a new Cometa OS landing and panel

[Windows x64 installer](https://github.com/josete734/cometa/releases/download/v1.11.0/Cometa-Setup-x64.exe) · [Windows portable ZIP](https://github.com/josete734/cometa/releases/download/v1.11.0/Cometa-Windows-x64.zip) · [Mac · Apple Silicon](https://github.com/josete734/cometa/releases/download/v1.11.0/Cometa-macOS-arm64.zip)

- **Assistant suggestions.** The Assistant tab gets a top panel for voice and provider, the provider setup collapsed under a clear label, the chat in a card and four clickable suggestions (time, airspace, traffic, last flight) that answer locally in all seven languages.
- **Menu polish.** The Mando/Teclado source selector no longer wraps onto two rows and the selected option stays visible when disabled. Video drops the duplicate Emisión button; demo links share one External links panel; Practice splits out a Simulator section and hides the whoop camera controls in the Assisted profile; System unifies the local web panel, About and Data folder; search retitles to Results and hides the System header; Limpiar in Record is a ghost action and the stray profile tooltip is gone. Missing strings were added in all seven languages.
- **Local voice matching.** Short Chinese, Japanese and Korean prompts match as substrings and German last-flight variants (`letzte flug`, `letzten flug`) are recognised.
- **Cometa OS landing.** cometapp.org and /es/ are rebuilt on the Cometa OS system: trust strip, flight story thread, safety cards, a scrubbable sample flight with jump-to-moment events, side-by-side panel steps, compatibility table with tested / in development / experimental chips, FAQ, language switch, full-screen screenshot viewer, new English and Spanish cloud panel images and `sitemap.xml`. The FAQ now states that at startup Cometa asks ipwho.is (fallback ipapi.co) for an approximate location from the IP.
- **Cometa OS panel (local and cloud).** The shared panel is fully bilingual English/Spanish (495 strings): flights are named by date and time of day or by CSV name, search matches dates on the server, the gallery gains a viewer, the account view is simpler, boot/empty/offline/error states are explicit, live cabin and the rebuilt device-link page (provider icons, validation, change account, recovery). New tests guard the landing version, ids and classes and the panel translation coverage.

### Menús más claros y nueva web y panel Cometa OS

**Windows 10/11 x64** · [Descargar instalador](https://github.com/josete734/cometa/releases/download/v1.11.0/Cometa-Setup-x64.exe) · [ZIP portátil](https://github.com/josete734/cometa/releases/download/v1.11.0/Cometa-Windows-x64.zip) · **Mac con Apple Silicon** · [Descargar Cometa](https://github.com/josete734/cometa/releases/download/v1.11.0/Cometa-macOS-arm64.zip)

- **Sugerencias en el Asistente.** La pestaña Asistente estrena panel superior para voz y proveedor, la configuración del proveedor plegada bajo una etiqueta clara, el chat en tarjeta y cuatro sugerencias clicables (hora, espacio aéreo, tráfico, último vuelo) que responden en local en los siete idiomas.
- **Pulido de menús.** El selector Mando/Teclado ya no se parte en dos filas y la opción elegida se ve aunque esté deshabilitada. Vídeo quita el botón Emisión duplicado; los enlaces de demo comparten un solo panel Enlaces externos; Práctica separa Simulador y oculta los controles de cámara whoop en el perfil Asistido; Sistema unifica el panel web local, Acerca de y Carpeta de datos; la búsqueda pasa a llamarse Resultados y oculta la cabecera de Sistema; Limpiar en Registro es una acción Ghost y desaparece el tooltip suelto de perfiles. Se completan las cadenas que faltaban en los siete idiomas.
- **Búsqueda de voz local.** Las frases cortas en chino, japonés y coreano se buscan como subcadena y se reconocen variantes alemanas del último vuelo (`letzte flug`, `letzten flug`).
- **Landing Cometa OS.** cometapp.org y /es/ se rehacen con el sistema Cometa OS: franja de confianza, hilo de la historia del vuelo, tarjetas de seguridad, vuelo de ejemplo arrastrable con saltos a momentos, pasos en paneles paralelos, tabla de compatibilidad con chips probado / en desarrollo / experimental, FAQ, selector de idioma, visor a pantalla completa de las capturas, imágenes nuevas del panel en inglés y español y `sitemap.xml`. La FAQ ya declara que al arrancar Cometa pide a ipwho.is (o ipapi.co si falla) una ubicación aproximada por IP.
- **Panel Cometa OS (local y nube).** El panel compartido es bilingüe completo inglés/español (495 cadenas): los vuelos se nombran por fecha y momento del día o por nombre del CSV, la búsqueda cruza fechas en el servidor, la galería estrena visor, la vista de cuenta se simplifica, los estados de arranque/vacío/sin conexión/error son explícitos, la cabina en vivo y la página de vincular equipo se rehacen (iconos de proveedor, validación, cambiar de cuenta, recuperación). Nuevos tests vigilan versión, ids y clases de la landing y la cobertura de traducciones del panel.

## [1.10.0] — 2026-12-18

### Control the Meteor75 Pro P1 from Cometa over ELRS

[Windows x64 installer](https://github.com/josete734/cometa/releases/download/v1.10.0/Cometa-Setup-x64.exe) · [Windows portable ZIP](https://github.com/josete734/cometa/releases/download/v1.10.0/Cometa-Windows-x64.zip) · [Mac · Apple Silicon](https://github.com/josete734/cometa/releases/download/v1.10.0/Cometa-macOS-arm64.zip)

- **ELRS Direct USB control.** The app drives the BetaFPV 2.4 GHz 1 W Micro TX through its CP2102 USB-serial bridge: 921 600 baud by default, a 10 s wait for the module's first frame (opening the port resets it), module frames keep the session open without counting as aircraft telemetry, and SAFE leaves every AUX channel low (ANGLE on the Meteor75; turtle and beeper off). Bench-tested on 2026-12-18 with a Meteor75 Pro P1, props off: radio link, telemetry and arming, with ExpressLRS TX 4.1.0 and RX 4.0.0 (3.x and 4.x do not bind) and Telem Ratio 1:4. Not validated in flight.
- **Released stick means hover throttle.** A spring-centred throttle stick no longer sends 50 % when you let go. Centre is hover throttle (35 % by default, 15–70 % under **F7 → Flight → Controller response → Released-stick throttle**, applied at once), fully down is 0 % and fully up is 100 %. The Betaflight USB flight driver, still simulation-only, uses the same mapping.
- **Betaflight's real arm state.** Cometa reads Betaflight's flight-mode telemetry and shows it after the link quality: “Betaflight ARMED · Angle”, “Betaflight disarmed” or “Betaflight in FAILSAFE”. If Cometa sends ARM and the flight controller is still disarmed after 1.5 s, it says so and points to “Arming disabled” in Betaflight Configurator, and the ARMED chip dims with “FC disarmed”. Status texts also say why ARM was refused and when telemetry is too slow (raise Telem Ratio to 1:4).
- **L holds minimum throttle.** L keeps the throttle at minimum until you disarm or push the throttle stick past three-quarters of its travel for 0.25 s. Letting the sticks spring back no longer cancels it, which used to send hover throttle again.
- **Steadier ELRS link.** Channels go out at a steady 100 Hz instead of about 70 Hz, a slow serial read no longer delays the send clock, the ARMED state on screen follows the driver when it drops to SAFE by itself, and an ELRS or MAVLink arm no longer carries over into the next session.
- **Controller safety.** If the Legion's built-in controller goes silent while ELRS is armed, Cometa switches to SAFE (minimum throttle, ARM low) with a warning and a rumble. A frozen or crashed controller thread stops counting as a controller after 0.5 s, unplugged controllers no longer linger, and the D-pad navigates again during ELRS and MAVLink sessions.
- **Reconnect ELRS in one tap.** After an ELRS session ends, the connection card offers **RECONNECT ELRS** with the same module and USB port instead of starting a DJI Neo search.
- **Betaflight USB flight driver (simulation only, not yet in the app).** The keyboard choice reaches the MSP engine, ARM is held on AUX1 until disarm, ANGLE stays on AUX2 in every frame, flight controllers without GPS skip the GPS takeoff gate, battery landing uses per-cell voltage, and a receiver that is not set to MSP gets a warning instead of a silent failure.
- **DJI Neo Wi-Fi (issue #7).** A clear message when the Wi-Fi radio is off, fewer repeated connection attempts, more Windows languages recognised, WPA3 tried briefly before falling back to WPA2 and non-UTF-8 network names decoded with the Windows code page.
- **HDMI capture.** The first-frame timeout counts from the start of the open, the Windows-only hint no longer appears on macOS, and an empty device list on Windows explains the camera privacy setting.
- **Cometa OS panel and public site.** Shared local and cloud panel with a pure black canvas, Flare orange and warm white, Big Shoulders Display, the Account and cloud view, the flight story timeline, type-ELIMINAR delete confirmation, local SVG icons and reduced-motion animation. Both panels and the device-link page now follow the browser language (English or Spanish, or `?lang=`) and show the real app version. On macOS and Windows the local panel no longer answers "Bad request" when a request from a phone or another computer arrives a moment late. `cometapp.org` and `/es/` use the same theme, remember the language you pick and add a sign-in link.

### Controla el Meteor75 Pro P1 desde Cometa por ELRS

**Windows 10/11 x64** · [Descargar instalador](https://github.com/josete734/cometa/releases/download/v1.10.0/Cometa-Setup-x64.exe) · [ZIP portátil](https://github.com/josete734/cometa/releases/download/v1.10.0/Cometa-Windows-x64.zip) · **Mac con Apple Silicon** · [Descargar Cometa](https://github.com/josete734/cometa/releases/download/v1.10.0/Cometa-macOS-arm64.zip)

- **Control ELRS por USB directo.** La app conduce el módulo BetaFPV Micro TX 1 W por su puente USB-serie CP2102: 921 600 baudios por defecto, 10 s de espera a la primera trama del módulo (abrir el puerto lo reinicia), las tramas propias del módulo mantienen la sesión abierta sin contar como telemetría del dron y SEGURO deja todos los auxiliares abajo (ANGLE en el Meteor75; tortuga y beeper apagados). Probado en banco el 2026-12-18 con un Meteor75 Pro P1, sin hélices: enlace de radio, telemetría y armado, con ExpressLRS TX 4.1.0 y RX 4.0.0 (3.x y 4.x no enlazan) y Telem Ratio 1:4. Sin validar en vuelo.
- **Stick suelto = gas de flotar.** El stick de gas con muelle ya no manda un 50 % al soltarlo. En el centro va el gas de flotar (35 % por defecto, 15–70 % en **F7 → Vuelo → Respuesta del mando → Gas al soltar**, se aplica al momento); abajo del todo, 0 %; arriba del todo, 100 %. El driver de vuelo de Betaflight por USB, aún solo en simulación, usa la misma curva.
- **Estado real de Betaflight.** Cometa lee la telemetría de modo de vuelo de Betaflight y la muestra tras la calidad del enlace: «Betaflight ARMADO · Angle», «Betaflight desarmado» o «Betaflight en FAILSAFE». Si Cometa manda ARM y la controladora sigue desarmada a los 1,5 s, lo avisa y remite a «Arming disabled» en Betaflight Configurator, y el chip ARMADO se atenúa con «FC desarmado». Los mensajes también dicen por qué no se armó y cuándo la telemetría va lenta (sube Telem Ratio a 1:4).
- **L mantiene el gas al mínimo.** L deja el gas al mínimo hasta desarmar o hasta subir el stick de gas por encima de tres cuartos de su recorrido 0,25 s. Soltar los sticks ya no lo cancela; antes eso volvía a mandar el gas de flotar.
- **Enlace ELRS más estable.** Los canales salen a 100 Hz constantes en vez de unos 70 Hz, una lectura lenta del puerto ya no retrasa el envío, el estado ARMADO en pantalla sigue al driver cuando este vuelve solo a SEGURO y un armado ELRS o MAVLink ya no se arrastra a la siguiente sesión.
- **Seguridad del mando.** Si el mando integrado de la Legion enmudece con ELRS armado, Cometa pasa a SEGURO (gas mínimo y ARM abajo) con aviso y vibración. Un hilo del mando congelado o caído deja de contar como mando a los 0,5 s, los mandos desenchufados ya no se quedan colgados y la cruceta vuelve a navegar en sesiones ELRS y MAVLink.
- **Reconectar ELRS con un toque.** Al terminar una sesión ELRS, la tarjeta de conexión ofrece **RECONECTAR ELRS** con el mismo módulo y puerto USB en vez de lanzar una búsqueda del DJI Neo.
- **Driver de vuelo de Betaflight por USB (solo simulación, aún no en la app).** La elección de teclado llega al motor MSP, ARM se mantiene en AUX1 hasta desarmar, ANGLE queda en AUX2 en cada trama, las controladoras sin GPS se saltan la compuerta de GPS del despegue, el aterrizaje por batería usa el voltaje por celda y un receptor que no está en MSP recibe un aviso en vez de fallar en silencio.
- **Wi-Fi del DJI Neo (issue #7).** Mensaje claro cuando la radio Wi-Fi está apagada, menos intentos de conexión repetidos, más idiomas de Windows reconocidos, WPA3 se prueba un momento antes de volver a WPA2 y los nombres de red que no son UTF-8 se leen con la página de códigos de Windows.
- **Capturadora HDMI.** El tiempo de espera del primer fotograma cuenta desde el inicio de la apertura, la pista exclusiva de Windows ya no sale en macOS y, en Windows, la lista vacía explica el permiso de cámara.
- **Panel y web Cometa OS.** Panel compartido local y nube con fondo negro puro, naranja Flare y blanco cálido, tipografía Big Shoulders Display, vista Cuenta y nube, historia del vuelo en línea temporal, confirmación de borrado escribiendo `ELIMINAR`, iconos SVG locales y animaciones con movimiento reducido. Los dos paneles y la página de vincular equipo siguen el idioma del navegador (inglés o español, o `?lang=`) y muestran la versión real de la app. En macOS y Windows el panel local ya no responde «Bad request» cuando la petición de un móvil u otro ordenador llega con un poco de retraso. `cometapp.org` y `/es/` usan el mismo tema, recuerdan el idioma elegido y añaden un acceso para entrar.

## [1.9.0] — 2026-12-18

### Cometapp Cloud and web panel 2.0

[Windows x64 installer](https://github.com/josete734/cometa/releases/download/v1.9.0/Cometa-Setup-x64.exe) · [Windows portable ZIP](https://github.com/josete734/cometa/releases/download/v1.9.0/Cometa-Windows-x64.zip) · [Mac · Apple Silicon](https://github.com/josete734/cometa/releases/download/v1.9.0/Cometa-macOS-arm64.zip)

- **Cometapp Cloud, optional and read-only.** Under **F7 → System → Cloud panel**, create an account or sign in with Google or GitHub, link this computer with an 8-character code and sync a private copy of your flights to **app.cometapp.org**. Includes history, routes, charts, downloads, gallery and live cabin; choose whether to upload MP4 videos, photos and sightings, sync manually or automatically, and unlink at any time. Each account has 1 GiB of storage, every object is isolated per account and **Delete account** in the panel removes the account, devices, sessions and synced objects. The local folder and local panel are untouched.
- **One account across providers.** Signing in with Google and GitHub using the same verified email links both identities to one account; unverified or different emails stay separate.
- **Web panel 2.0 (local and cloud).** Both panels share the new interface: account card with initials and cloud storage quota, real 14-day activity chart, filter chips with quick clear, mission sorting, progress bar, drag-to-seek charts, map coordinates tooltip, keyboard shortcuts (`/`, `1/2/3`, `g`, arrows, Space, `?`), gallery previous/next navigation, full-size download and coordinate copy, source filter on desktop, accessible dialogs, custom delete confirmation and inline retry/offline states.
- **Cloud polish in the desktop app.** Cloud status, progress and errors are translated into all seven languages; unlinking no longer blocks the UI; cancelling a link cannot save a late token; turning videos off hides unplayable video rows; auto-sync no longer fires on every startup and detects changes in nested folders.
- **Cloud hardening.** Upload quotas count real R2 bytes with multipart reservations; device tokens are minted only at poll time and stored hashed; per-IP rate limits on auth and device endpoints; HTTPS redirect, HSTS and TLS 1.2 minimum; correct image MIME for sighting thumbnails; `HEAD /api/health`; strict privacy and terms pages.

### El panel web añade Cometapp Cloud y estrena la versión 2.0

**Windows 10/11 x64** · [Descargar instalador](https://github.com/josete734/cometa/releases/download/v1.9.0/Cometa-Setup-x64.exe) · [ZIP portátil](https://github.com/josete734/cometa/releases/download/v1.9.0/Cometa-Windows-x64.zip) · **Mac con Apple Silicon** · [Descargar Cometa](https://github.com/josete734/cometa/releases/download/v1.9.0/Cometa-macOS-arm64.zip)

- **Cometapp Cloud, opcional y de solo lectura.** En **F7 → Sistema → Panel en la nube**, crea una cuenta o inicia sesión con Google o GitHub, vincula este equipo con un código de 8 caracteres y sincroniza una copia privada de tus vuelos en **app.cometapp.org**. Incluye historial, rutas, gráficas, descargas, galería y cabina en vivo; elige si subes vídeos MP4, fotos y avistamientos, sincroniza a mano o automático y desvincula cuando quieras. Cada cuenta tiene 1 GiB, cada objeto queda aislado por cuenta y **Eliminar cuenta** en el panel borra la cuenta, dispositivos, sesiones y objetos sincronizados. La carpeta local y el panel local no se tocan.
- **Una cuenta entre proveedores.** Entrar con Google y GitHub usando el mismo correo verificado vincula ambas identidades a una sola cuenta; los correos sin verificar o distintos siguen separados.
- **Panel web 2.0 (local y nube).** Los dos paneles comparten la nueva interfaz: ficha de cuenta con iniciales y cuota de almacenamiento, gráfica real de actividad de 14 días, chips de filtros con limpieza rápida, ordenación de misiones, barra de progreso, cursor arrastrable en las gráficas, coordenadas sobre el mapa, atajos de teclado (`/`, `1/2/3`, `g`, flechas, Espacio, `?`), navegación anterior/siguiente en la galería, descarga a tamaño completo y copia de coordenada, filtro de fuente en escritorio, diálogos accesibles, confirmación propia para borrar la cuenta y reintento/estado sin conexión.
- **Pulido de la nube en la app.** Los estados, progreso y errores de nube se traducen a los siete idiomas; desvincular ya no bloquea la interfaz; cancelar una vinculación no puede guardar un token tardío; desactivar vídeos oculta filas de vídeo no reproducibles; la sincronización automática ya no salta en cada arranque y detecta cambios en subcarpetas.
- **Endurecimiento de la nube.** Las cuotas cuentan bytes reales en R2 con reservas multiparte; el token de dispositivo se genera solo en el poll y se guarda cifrado como hash; límite de peticiones por IP en auth y dispositivo; redirección HTTPS, HSTS y TLS 1.2 mínimo; MIME correcto en miniaturas de avistamientos; `HEAD /api/health`; páginas estrictas de privacidad y términos.

## [1.8.0] — 2026-12-17

### Web panel gallery and live cabin

[Windows x64 installer](https://github.com/josete734/cometa/releases/download/v1.8.0/Cometa-Setup-x64.exe) · [Windows portable ZIP](https://github.com/josete734/cometa/releases/download/v1.8.0/Cometa-Windows-x64.zip) · [Mac · Apple Silicon](https://github.com/josete734/cometa/releases/download/v1.8.0/Cometa-macOS-arm64.zip)

- **Gallery, read-only.** The local web panel adds a **Galería** section with three shelves: mission videos (clean/HUD with the range player), photos (`foto-*.png`) and sighting trios (`NNN.png`, mini and JSON). Dark detail card with metadata and a link to its flight, 7 days / 30 days / All filter and the same pairing. `GET /api/media` builds the catalog inside the flights folder; every photo and sighting image is served through a canonical containment check and nothing is written to the folder.
- **History and flight like the final mockup.** The History map draws every flight's route (not only the last), the selected one in blue (`#2aa7ff`); the sidebar keeps Historial, Vuelo and Galería. The Flight view lists a pending MP4 row ("no generado · se genera en la app") when the mission has no video. On a phone there are two bottom tabs (Historial, Vuelo), a drawer with search, sources and Galería, and a filter sheet for range and source.
- **Compare two flights.** The flight charts overlay altitude and battery of a second mission on the same scale and shared cursor.
- **Live cabin card (read-only).** History shows battery, link, wind and ENAIRE while the app is open, from `GET /api/live`. No sticks, no arm, no SAFE: the browser stays read-only.
- **Autopilot BETA tag.** The Autopilot Mission page shows a small BETA chip next to its title. It does not enable real flight: automatic flight stays closed.
- **Grafito kit in the panel.** Cards and chips keep `#101317` with border `#2B3038`/trim `#414851`, buttons and inputs use `#1D2025`, radii 4/7/8/10/14, terrain surface with 1 px dots at 17 px, footer `Cometa 1.8.0 · Grafito 1.0`.
- **New sighting JSON compatibility.** `Sighting.model` is optional when reading old sighting files, so the gallery and mission journal keep showing sightings saved before multi-detection.

### El panel web añade galería y cabina en vivo

**Windows 10/11 x64** · [Descargar instalador](https://github.com/josete734/cometa/releases/download/v1.8.0/Cometa-Setup-x64.exe) · [ZIP portátil](https://github.com/josete734/cometa/releases/download/v1.8.0/Cometa-Windows-x64.zip) · **Mac con Apple Silicon** · [Descargar Cometa](https://github.com/josete734/cometa/releases/download/v1.8.0/Cometa-macOS-arm64.zip)

- **Galería, solo lectura.** El panel web local añade una sección **Galería** con tres estantes: vídeos de misión (limpio/HUD con el reproductor por rangos), fotos (`foto-*.png`) y tríos de avistamiento (`NNN.png`, miniatura y JSON). Ficha oscura con metadatos y enlace a su vuelo, filtros 7 días / 30 días / Todo y el mismo emparejamiento. `GET /api/media` construye el catálogo dentro de la carpeta de vuelos; cada imagen de foto y avistamiento sale por una comprobación canónica de contención y no se escribe nada en la carpeta.
- **Historial y vuelo como el mockup final.** El mapa del Historial pinta los recorridos de todos los vuelos (no solo el último), el elegido en azul (`#2aa7ff`); el lateral queda en Historial, Vuelo y Galería. El Vuelo lista la fila MP4 pendiente («no generado · se genera en la app») cuando la misión no tiene vídeo. En el teléfono hay dos pestañas abajo (Historial, Vuelo), un cajón con búsqueda, fuentes y Galería, y una hoja de filtros de rango y fuente.
- **Comparar dos vuelos.** Las gráficas del vuelo superponen altitud y batería de una segunda misión sobre la misma escala y con cursor común.
- **Cabina en vivo (solo lectura).** El Historial muestra batería, enlace, viento y ENAIRE mientras la app está abierta, desde `GET /api/live`. Sin sticks, sin armado y sin SEGURO: el navegador sigue siendo de solo lectura.
- **Etiqueta BETA del Autopilot.** La página Misión de Autopilot muestra un chip BETA junto al título. No habilita el vuelo real: el vuelo automático sigue cerrado.
- **Kit Grafito en el panel.** Tarjetas y chips con `#101317` y borde `#2B3038`/`#414851`, botones y campos con `#1D2025`, radios 4/7/8/10/14, superficie de mapa con puntos de 1 px a 17 px, pie `Cometa 1.8.0 · Grafito 1.0`.
- **Compatibilidad del JSON de avistamientos.** `Sighting.model` es opcional al leer avistamientos antiguos, así que la galería y el diario siguen mostrando avistamientos guardados antes de la multi-detección.

## [1.7.1] — 2026-12-17

### Flight status sits on the video

[Windows x64 installer](https://github.com/josete734/cometa/releases/download/v1.7.1/Cometa-Setup-x64.exe) · [Windows portable ZIP](https://github.com/josete734/cometa/releases/download/v1.7.1/Cometa-Windows-x64.zip) · [Mac · Apple Silicon](https://github.com/josete734/cometa/releases/download/v1.7.1/Cometa-macOS-arm64.zip)

- **Cockpit.** With live video, the zone, wind and in-flight state leave the left rail and sit in a compact card at the top right of the picture, beside the compass. The long ENAIRE notice is only on hover, so it no longer spills onto the image. Clicking the card still toggles ARMED and SAFE. The left rail keeps the flight controls.
- **No other changes.** Same web panel, links and flight behaviour as 1.7.0.

### El estado de vuelo pasa al vídeo

**Windows 10/11 x64** · [Descargar instalador](https://github.com/josete734/cometa/releases/download/v1.7.1/Cometa-Setup-x64.exe) · [ZIP portátil](https://github.com/josete734/cometa/releases/download/v1.7.1/Cometa-Windows-x64.zip) · **Mac con Apple Silicon** · [Descargar Cometa](https://github.com/josete734/cometa/releases/download/v1.7.1/Cometa-macOS-arm64.zip)

- **Cabina.** Con imagen en directo, la zona, el viento y el estado «En vuelo» salen del raíl izquierdo y quedan en una ficha compacta arriba a la derecha del vídeo, junto a la brújula. El aviso largo de ENAIRE solo aparece al pasar el cursor, así que ya no se sale sobre la imagen. Pulsar la ficha sigue alternando ARMADO y SEGURO. El raíl izquierdo conserva los controles de vuelo.
- **Sin más cambios.** El mismo panel web, los mismos enlaces y el mismo vuelo que en la 1.7.0.

## [1.7.0] — 2026-12-17

### Read-only local web panel

[Windows x64 installer](https://github.com/josete734/cometa/releases/download/v1.7.0/Cometa-Setup-x64.exe) · [Windows portable ZIP](https://github.com/josete734/cometa/releases/download/v1.7.0/Cometa-Windows-x64.zip) · [Mac · Apple Silicon](https://github.com/josete734/cometa/releases/download/v1.7.0/Cometa-macOS-arm64.zip)

- **Local panel, off by default.** Enable **Settings → System → Local web panel** to browse the mission journal from the browser on this computer or, opt-in, from a phone or another device on the local network or Tailscale. Loopback is the default; LAN and Tailscale require a 6-digit pairing code or its QR. Paired devices can be revoked and sessions last 30 days.
- **Read-only and private.** History with filters, flight detail, player with HTTP Range video (clean/HUD) or telemetry, enlarged charts and map; downloads only for existing JSON, CSV, PDF, GeoJSON and mission videos. It never flies, records, changes drone settings or writes to the flights folder. No cloud, accounts or external requests. Session cookies are `HttpOnly; SameSite=Strict`, only SHA-256 hashes are stored, pairing is limited to 5 attempts per minute, responses carry a strict CSP, nosniff, no-referrer and frame denial, and downloads are allowlisted and checked canonically under the flights folder.
- **Flight rail without scrolling.** The left rail now fits its height to the window (tested at 960×600, 1280×720, 1280×800 and 1440×900) instead of scrolling: the control source is a single Mando/Teclado toggle shown on the ground only, landing buttons appear in flight, the ENAIRE chip no longer overflows and weather stays on two ellipsised lines with a tooltip (hidden on the shortest window).
- **Limits.** The web interface is Spanish-only in 1.7.0; the desktop app keeps its seven languages. No cloud/SaaS sync and no HTTPS on LAN (use loopback or Tailscale). The panel was verified with automated server/security/browser checks, not with physical devices or a real tailnet.

### Panel web local de solo lectura

**Windows 10/11 x64** · [Descargar instalador](https://github.com/josete734/cometa/releases/download/v1.7.0/Cometa-Setup-x64.exe) · [ZIP portátil](https://github.com/josete734/cometa/releases/download/v1.7.0/Cometa-Windows-x64.zip) · **Mac con Apple Silicon** · [Descargar Cometa](https://github.com/josete734/cometa/releases/download/v1.7.0/Cometa-macOS-arm64.zip)

- **Panel local, apagado por defecto.** Actívalo en **Ajustes → Sistema → Panel web local** para consultar el diario de vuelos desde el navegador de este equipo o, de forma opt-in, desde un móvil u otro dispositivo de la red local o de Tailscale. Por defecto solo escucha en loopback; **Red local** y **Tailscale** piden un código de 6 dígitos o su QR. Los dispositivos emparejados se pueden revocar y la sesión dura 30 días.
- **Solo lectura y privado.** Historial con filtros, detalle del vuelo, reproductor con vídeo HTTP Range (limpio/HUD) o telemetría, gráficas ampliadas y mapa; descargas solo de JSON, CSV, PDF, GeoJSON y vídeos ya existentes. No vuela, no graba, no cambia ajustes del dron ni escribe en la carpeta de vuelos. Sin nube, cuentas ni peticiones externas. La cookie de sesión es `HttpOnly; SameSite=Strict`, solo se guardan hashes SHA-256, el emparejamiento admite 5 intentos por minuto, las respuestas llevan CSP estricta, nosniff, no-referrer y bloqueo de marcos, y las descargas usan lista blanca y comprobación canónica dentro de la carpeta de vuelos.
- **Raíl de vuelo sin scroll.** El raíl izquierdo adapta ahora sus alturas a la ventana (probado a 960×600, 1280×720, 1280×800 y 1440×900) en lugar de hacer scroll: la fuente de control es un único botón Mando/Teclado que solo aparece en tierra, los botones de aterrizaje aparecen en vuelo, el chip ENAIRE ya no desborda y el tiempo ocupa dos líneas con elipsis y tooltip (oculto en la ventana mínima).
- **Límites.** La interfaz web está solo en español en la 1.7.0; la app de escritorio conserva sus siete idiomas. Sin nube/SaaS y sin HTTPS en la red local (usa loopback o Tailscale). El panel se ha verificado con pruebas automáticas de servidor, seguridad y navegador, no con dispositivos físicos ni una tailnet real.

## [1.6.3] — 2026-12-17

### Cleaner Home header

[Windows x64 installer](https://github.com/josete734/cometa/releases/download/v1.6.3/Cometa-Setup-x64.exe) · [Windows portable ZIP](https://github.com/josete734/cometa/releases/download/v1.6.3/Cometa-Windows-x64.zip) · [Mac · Apple Silicon](https://github.com/josete734/cometa/releases/download/v1.6.3/Cometa-macOS-arm64.zip)

- **One entry to the menu.** The redundant **Settings** shortcut is removed from Home; the header keeps **HUD**, **Autopilot** and **Menu**. Settings remains available from the menu (F7) and the HUD link still opens Settings → Video.
- **No flight or data changes.** Only the Home header layout and its tests changed.

### Inicio más limpio

**Windows 10/11 x64** · [Descargar instalador](https://github.com/josete734/cometa/releases/download/v1.6.3/Cometa-Setup-x64.exe) · [ZIP portátil](https://github.com/josete734/cometa/releases/download/v1.6.3/Cometa-Windows-x64.zip) · **Mac con Apple Silicon** · [Descargar Cometa](https://github.com/josete734/cometa/releases/download/v1.6.3/Cometa-macOS-arm64.zip)

- **Una entrada al menú.** Se quita el atajo redundante **Ajustes** de Inicio; la cabecera conserva **HUD**, **Autopilot** y **Menú**. Ajustes sigue disponible desde el menú (F7) y el enlace HUD sigue abriendo Ajustes → Vídeo.
- **Sin cambios de vuelo ni de datos.** Solo cambian la cabecera de Inicio y sus pruebas.

## [1.6.2] — 2026-12-17

### macOS Location prompt and clipboard

[Windows x64 installer](https://github.com/josete734/cometa/releases/download/v1.6.2/Cometa-Setup-x64.exe) · [Windows portable ZIP](https://github.com/josete734/cometa/releases/download/v1.6.2/Cometa-Windows-x64.zip) · [Mac · Apple Silicon](https://github.com/josete734/cometa/releases/download/v1.6.2/Cometa-macOS-arm64.zip)

- **macOS Wi-Fi.** Cometa now requests Location authorization through `CLLocationManager` on launch and before BLE/Wi-Fi connection. Without that explicit request macOS kept the drone SSID hidden (`named=false`), and CoreWLAN rejected `associateToNetwork` with `-3900` (`kCWInvalidParameterErr`). If authorization is still missing, the connection stops with a Location hint before touching the interface. Logs record `corewlan_location_required status=…`.
- **Copy diagnostics.** F3 Copy and the minimap copy button now write through the native clipboard (`pbcopy` on macOS, `clip` on Windows, `wl-copy`/`xclip` on Linux) as well as egui, because the build omits eframe's clipboard feature. Copy reports success or failure instead of claiming success silently.
- **Limits.** Still pending: physical Wi-Fi association with a Neo on macOS, RC-N3 native support, Neo 2 and the Windows exe-only update failure on a physical Neo.

### Aviso de Ubicación en macOS y portapapeles

**Windows 10/11 x64** · [Descargar instalador](https://github.com/josete734/cometa/releases/download/v1.6.2/Cometa-Setup-x64.exe) · [ZIP portátil](https://github.com/josete734/cometa/releases/download/v1.6.2/Cometa-Windows-x64.zip) · **Mac con Apple Silicon** · [Descargar Cometa](https://github.com/josete734/cometa/releases/download/v1.6.2/Cometa-macOS-arm64.zip)

- **Wi-Fi en macOS.** Cometa solicita ahora la autorización de Ubicación mediante `CLLocationManager` al arrancar y antes de conectar por BLE/Wi-Fi. Sin esa petición explícita macOS mantenía oculto el SSID del dron (`named=false`) y CoreWLAN rechazaba `associateToNetwork` con `-3900` (`kCWInvalidParameterErr`). Si sigue sin autorización, la conexión se detiene con el aviso de Ubicación antes de tocar la interfaz. El log registra `corewlan_location_required status=…`.
- **Copiar diagnóstico.** Copiar en F3 y el botón de copiar coordenadas del minimapa escriben ahora en el portapapeles nativo (`pbcopy` en macOS, `clip` en Windows, `wl-copy`/`xclip` en Linux) además de egui, porque la compilación omite la feature de portapapeles de eframe. Copiar informa de éxito o fallo en vez de decir que copió sin hacerlo.
- **Límites.** Siguen pendientes: asociación Wi-Fi física con un Neo en macOS, soporte nativo del RC-N3, Neo 2 y el fallo de actualización solo-exe en Windows con un Neo físico.

## [1.6.1] — 2026-12-16

### macOS Wi-Fi and English diagnostics

[Windows x64 installer](https://github.com/josete734/cometa/releases/download/v1.6.1/Cometa-Setup-x64.exe) · [Windows portable ZIP](https://github.com/josete734/cometa/releases/download/v1.6.1/Cometa-Windows-x64.zip) · [Mac · Apple Silicon](https://github.com/josete734/cometa/releases/download/v1.6.1/Cometa-macOS-arm64.zip)

- **macOS Wi-Fi (CoreWLAN).** Cometa now declares Location usage in `Info.plist` and the hardened-runtime entitlement so macOS exposes the drone network name and allows CoreWLAN to join it. Association retries once and logs `corewlan_associate_failed` with the NSError code and domain (never the SSID or passphrase). Every CoreWLAN error is translated into the seven languages, and `[connect] failed` logs its reason in English.
- **Guidance.** If joining still fails, grant **Location** to Cometa under System Settings → Privacy & Security → Location Services, unlink a paired DJI RC-N3 and power-cycle the drone, and check for a VPN or Wi-Fi auto-join conflict. The app bundle still requires macOS 14 or later on Apple Silicon.
- **Limits.** This fix is verified by local tests, CI and notarization; a physical Neo association on macOS is still pending. RC-N3 native support, Neo 2 and the Windows exe-only update failure on a physical Neo remain open.

### Wi-Fi de macOS y diagnóstico en inglés

**Windows 10/11 x64** · [Descargar instalador](https://github.com/josete734/cometa/releases/download/v1.6.1/Cometa-Setup-x64.exe) · [ZIP portátil](https://github.com/josete734/cometa/releases/download/v1.6.1/Cometa-Windows-x64.zip) · **Mac con Apple Silicon** · [Descargar Cometa](https://github.com/josete734/cometa/releases/download/v1.6.1/Cometa-macOS-arm64.zip)

- **Wi-Fi de macOS (CoreWLAN).** Cometa declara ahora el uso de Ubicación en `Info.plist` y el permiso de tiempo de ejecución reforzado para que macOS exponga el nombre de la red del dron y permita a CoreWLAN unirse. La asociación reintenta una vez y registra `corewlan_associate_failed` con el código y dominio de NSError (nunca el SSID ni la clave). Todos los errores de CoreWLAN están traducidos a los siete idiomas, y `[connect] failed` registra el motivo en inglés.
- **Cómo actuar.** Si la unión sigue fallando, concede **Ubicación** a Cometa en Ajustes del Sistema → Privacidad y seguridad → Localización, desenlaza un DJI RC-N3 emparejado y reinicia el dron, y revisa si hay una VPN o un conflicto de auto-unión Wi-Fi. La app sigue requiriendo macOS 14 o posterior en Apple Silicon.
- **Límites.** Este arreglo se verifica con pruebas locales, CI y notarización; la asociación física con un Neo en macOS sigue pendiente. El soporte nativo del RC-N3, el Neo 2 y el fallo de actualización solo-exe en Windows sobre un Neo físico siguen abiertos.

## [1.6.0] — 2026-12-16

### Logs, traffic, UAS zones, loopback RTMP and the interface

[Windows x64 installer](https://github.com/josete734/cometa/releases/download/v1.6.0/Cometa-Setup-x64.exe) · [Windows portable ZIP](https://github.com/josete734/cometa/releases/download/v1.6.0/Cometa-Windows-x64.zip) · [Mac · Apple Silicon](https://github.com/josete734/cometa/releases/download/v1.6.0/Cometa-macOS-arm64.zip)

- **Structured logs.** Technical lines are English, `ts LEVEL [target] event key=value`. Redaction runs on ingest, so the ring, `cometa.log` (5 MB × 2) and the diagnostic never keep keys, tokens, PSKs, SSIDs, BSSIDs, the aircraft name, serials, home paths, URL userinfo, coordinates past two decimals, or OCR and plate text. **F3 → Copy**, **Save** and **Send** share that package. **Send** previews it and opens a GitHub issue you submit. There is no backend and no token in the binary. If the text does not fit the URL, Cometa saves `cometa-diagnostic-*.txt` to attach. [Log guide](docs/LOGS.md).
- **Interface.** Home is unchanged except for an **HUD** link beside Settings and Autopilot. It opens **Settings → Video** scrolled to the editor. **F8** still switches Viewer and Cockpit. Menus, tabs and toasts ease in (about 90–120 ms) and do not delay a safety alert. The HUD and cockpit instruments stay immediate. **Settings → System → Reduced motion**, `COMETA_REDUCED_MOTION=1` or the system preference makes those changes instant. Tests cover 200% text zoom, modal focus return and 44 px targets. A full visual pass on Legion Go, touch and a screen reader is still pending. Connection, status and error strings are in the seven languages, and Wi-Fi status omits the SSID. In the cockpit, Tab stays with the pilot.
- **Model catalogue.** **F2** lists 12 cards and 21 downloadable variants across 11 families. BAMBI remains a local import. An available card needs a recognized SPDX license and a SHA-256. `leaf-photo` and `m1`–`m4` are removed. Unknown tasks are not drawn as boxes. Segment, pose and OCR decoders exist and keep recognized text out of the log. Those weights are not in the store, and there is no biometric identification. Accuracy on Legion Go or Mac is not measured. [Model guide](docs/MODELOS.md).
- **ADS-B, opt-in.** Off by default. A local readsb-style feed is plain HTTP to loopback or the LAN only. Cloud is a separate switch for `https://api.adsb.lol` on port 443, with the key in settings and never in the binary or the URL. OpenSky, adsb.fi and airplanes.live are rejected. The overlay is informative: it is not green, not “safe”, and not a clearance. A missing receiver is “absent”. An incomparable altitude is “?” and silent. The traffic beep is a different tone and ranks below link loss. Traffic is omitted from CSV, PDF, GeoJSON and F3. No flight with a physical receiver. [ADS-B guide](docs/ADSB.md).
- **ENAIRE.** Assessment has four states — Not checked, Review, Published zone, Incomplete layer — in all seven languages. None means clear to fly. Cometa is not the official ENAIRE viewer. Original geometry, holes and multipolygons are kept. Optional Terrarium terrain (EGM96, about 19 m/px at zoom 12) warns when the box would be sent to AWS, and a missing tile stays unchecked. Mission upload asks for an explicit confirmation in every state, seals points plus layer, terrain and datum, and uses one gate: live session, disarmed, STANDBY, on the ground. It does not arm or take off. The MAVLink geofence is out of 1.6.0. [ENAIRE guide](docs/ENAIRE.md).
- **MAVLink and DroneBridge.** A lost or untrusted link returns to SAFE. Outbound messages are whitelisted. The DroneBridge preset is `udpout:<ip>:14550`; component 68 is the bridge, not the aircraft. Leaving SAFE needs that profile or SITL, live vehicle telemetry and stick capability, then 0.25 s of neutral sticks. There is no serial transport. This path is not validated in flight. ESP-NOW, ESP-FLY, E1 Mini and a Cometa ESP32 firmware are not in this version.
- **RTMP loopback.** A consented publish opens a socket only to `rtmp://127.0.0.1`. RTMPS, WHIP and SRT are refused. The key stays in memory, off argv, logs and settings, and a legacy settings key is scrubbed at startup. Phases cover idle, preparing, emitting, cut, retrying, error and finished, with metrics and retries. The publish HUD is optional and off by default. Recording stays independent. **Shift+E** remains a dummy rehearsal and does not open a socket. In-flight use waits on a Legion Go p95 run; none is recorded here. [Broadcast guide](docs/EMISION.md).
- **Dual-source PiP.** With a Neo session and an HDMI capture card, a second picture up to 426×240 can sit on the main view. **V** or a tap swaps which one is large and does not retarget recording, photo, Vision or the HUD. The inset has no horizon or altitude. The demo and a single source have no PiP. The harness can write `pipeline-p95.json` and leaves `approved_on_legion` false. PiP is not cleared for flight.
- **Field notes.** A DJI **RC-N3** linked to the Neo hides the aircraft from Bluetooth and from the drone’s Wi-Fi. Power off or unlink the controller and restart the drone. The Windows updater still replaces only `cometa.exe`. If the Neo disappears after that update, install the full Setup or extract the full ZIP. Scan and failure counts are logged. The failure is not yet reproduced on a physical Neo.
- **Hostile review.** A license must be a recognized SPDX token. Cloud ADS-B must be HTTPS on port 443. Link-local metadata hosts are rejected. Wi-Fi logs redact the aircraft name. SAFE cancels a pending arm or takeoff transaction, flight/focus/Esc cancels a pending local transcription before it can answer, and the loopback FLV reader drops tags instead of blocking shutdown. The UI SAFE switch, modal flag, stick profile, GPS gate and safety limits now reach the MAVLink engine.

### Local voice F12

- **Local voice on F12.** With **Local voice with F12** enabled under **Settings → Assistant**, holding **F12** in a focused Assistant tab records at most 8 s of audio in RAM (16 kHz mono) and transcribes it on this computer with `whisper-rs` and an optional `ggml-base-q5_1.bin` model kept outside the installer (size, `ggml` header and SHA-256 are checked; no automatic download). Esc cancels before pause/exit/dialogs, silence never loads the model, and audio or transcript never reaches disk, reports, timelines, diagnostics or F3. The sentence is shown in the chat and the reply is read with the system voice; all seven languages fall back to text. The five read-only queries (`enaire_zone`, `weather_now`, `adsb_nearby`, `last_flight`, `settings_snapshot`) work locally even with no language provider, never build a flight action, and questions with more than three decimals are not sent to a network provider. Codepaths use CPU only; macOS declares microphone usage and audio-input entitlement. **Voice is disabled in real flight** until a Legion Go p95 run is reviewed; a physical microphone and the real model remain untested. [Voice guide](docs/VOZ.md).

**Validation limits.** Local and CI tests cover the log redaction, the catalogue gate, the ADS-B and ENAIRE state machines, the MAVLink whitelist and the loopback publisher. Still pending: a Legion Go p95 with the features in use, a physical ADS-B receiver, an ENAIRE layer checked against the official viewer in the field, DroneBridge on a bench, a real HDMI signal, Windows MJPEG with hardware, the short Neo hover, real macOS Wi-Fi association, and the exe-only update failure on a physical Neo.

### Registro, tráfico, zonas UAS, RTMP local y la interfaz

**Windows 10/11 x64** · [Descargar instalador](https://github.com/josete734/cometa/releases/download/v1.6.0/Cometa-Setup-x64.exe) · [ZIP portátil](https://github.com/josete734/cometa/releases/download/v1.6.0/Cometa-Windows-x64.zip) · **Mac con Apple Silicon** · [Descargar Cometa](https://github.com/josete734/cometa/releases/download/v1.6.0/Cometa-macOS-arm64.zip)

- **Registro estructurado.** Las líneas técnicas van en inglés, `ts LEVEL [target] event key=value`. La redacción ocurre al ingerir: el anillo, `cometa.log` (5 MB × 2) y el diagnóstico no conservan claves, tokens, PSK, SSID, BSSID, el nombre del dron, seriales, rutas de inicio, usuario y contraseña en una URL, coordenadas de más de dos decimales, ni texto OCR o matrículas. **F3 → Copiar**, **Guardar** y **Enviar** comparten ese paquete. **Enviar** muestra la vista previa y abre una incidencia de GitHub que envías tú. No hay servidor propio ni token en el programa. Si el texto no cabe en la URL, Cometa guarda `cometa-diagnostic-*.txt` para adjuntarlo. [Guía del registro](docs/LOGS.md).
- **Interfaz.** Inicio se conserva y añade **HUD** junto a Ajustes y Autopilot. Abre **Ajustes → Vídeo** con el editor a la vista. **F8** sigue alternando Visor y Cabina. Menús, pestañas y avisos entran en unos 90–120 ms y no retrasan una alerta de seguridad. El HUD y los instrumentos de la cabina siguen inmediatos. **Ajustes → Sistema → Movimiento reducido**, `COMETA_REDUCED_MOTION=1` o la preferencia del sistema dejan el cambio instantáneo. Las pruebas cubren el texto al 200 %, la vuelta del foco en los diálogos y los objetivos de 44 px. Falta el repaso visual completo en Legion Go, táctil y lector de pantalla. Los mensajes de conexión, estado y error están en los siete idiomas, y el estado Wi-Fi no incluye el SSID. En la cabina, Tab queda para el piloto.
- **Catálogo de modelos.** **F2** muestra 12 fichas y 21 variantes descargables en 11 familias. BAMBI sigue siendo una importación local. Una ficha disponible exige licencia SPDX reconocida y SHA-256. Se retiran `leaf-photo` y `m1`–`m4`. Una tarea desconocida no se dibuja como cajas. Hay decodificadores de segmentación, pose y OCR, y el texto reconocido no entra en el registro. Esos pesos no están en la tienda y no hay identificación biométrica. No hay precisión medida en Legion Go ni en Mac. [Guía de modelos](docs/MODELOS.md).
- **ADS-B opt-in.** Apagado por defecto. Un receptor local tipo readsb usa HTTP solo hacia loopback o la LAN. La nube es otro interruptor, solo `https://api.adsb.lol` en el puerto 443, con la clave en ajustes y nunca en el programa ni en la URL. Se rechazan OpenSky, adsb.fi y airplanes.live. La capa es informativa: no es verde, no es «segura» y no es un permiso. Sin receptor, «ausente». Una altura que no se puede comparar se marca «?» y no pita. El pitido de tráfico es distinto y queda por debajo de la pérdida de enlace. El tráfico no entra en CSV, PDF, GeoJSON ni F3. No hay vuelo con receptor físico. [Guía ADS-B](docs/ADSB.md).
- **ENAIRE.** La evaluación tiene cuatro estados — Sin comprobar, Revisar, Zona publicada, Capa incompleta — en los siete idiomas. Ninguno significa cielo libre. Cometa no es el visor oficial de ENAIRE. Se guarda la geometría original, con agujeros y multipolígonos. El relieve Terrarium opcional (EGM96, unos 19 m/px en el zoom 12) avisa si el recuadro sale hacia AWS, y sin tesela el estado sigue sin comprobar. La subida de misión pide confirmación explícita en los cuatro estados, sella puntos, capa, relieve y datum, y usa una sola puerta: sesión viva, desarmado, STANDBY y en tierra. No arma ni despega. La valla MAVLink queda fuera de la 1.6.0. [Guía ENAIRE](docs/ENAIRE.md).
- **MAVLink y DroneBridge.** Un enlace perdido o no fiable vuelve a SEGURO. Los mensajes salientes pasan por una lista blanca. El preset DroneBridge es `udpout:<ip>:14550`; el componente 68 es el puente, no la aeronave. Salir de SEGURO exige ese perfil o SITL, telemetría de vehículo y capacidad de sticks, y después 0,25 s de neutro. No hay transporte serie. Este camino no está validado en vuelo. ESP-NOW, ESP-FLY, E1 Mini y un firmware ESP32 de Cometa no entran en esta versión.
- **RTMP en loopback.** Una publicación consentida solo abre un socket hacia `rtmp://127.0.0.1`. RTMPS, WHIP y SRT se rechazan. La clave permanece en memoria, fuera de argv, del registro y de los ajustes, y una clave antigua en `settings.json` se borra al arrancar. Los estados cubren reposo, preparación, emisión, corte, reintento, error y fin, con métricas y reintentos. El HUD de esa salida es opcional y está apagado. La grabación sigue siendo independiente. **Mayús+E** sigue siendo un ensayo ficticio y no abre un socket. Usarla en vuelo espera una medición p95 en la Legion Go; aquí no hay ninguna. [Guía de emisión](docs/EMISION.md).
- **PiP de doble fuente.** Con sesión Neo y capturadora HDMI, una segunda imagen de hasta 426×240 puede acompañar a la principal. **V** o un toque intercambian cuál se ve grande y no cambian la fuente de la grabación, la foto, Visión ni el HUD. El recuadro no lleva horizonte ni altitud. En la demo o con una sola fuente no hay PiP. El arnés puede escribir `pipeline-p95.json` y deja `approved_on_legion` en falso. El PiP no está autorizado para vuelo.
- **Hallazgos de campo.** Un **RC-N3** enlazado al Neo oculta el dron por Bluetooth y por la Wi-Fi del aparato. Apaga o desenlaza el mando y reinicia el dron. El actualizador de Windows sigue sustituyendo solo `cometa.exe`. Si tras esa actualización el Neo deja de aparecer, instala el Setup completo o extrae el ZIP entero. Los recuentos de escaneo y de fallo quedan en el registro. El fallo no se ha reproducido todavía con un Neo físico.
- **Revisión hostil.** La licencia tiene que ser un identificador SPDX reconocido. La nube ADS-B exige HTTPS en el puerto 443. Se rechazan los hosts de metadatos de enlace local. El registro Wi-Fi redacta el nombre del dron. SEGURO cancela una transacción de armado o despegue pendiente, el vuelo/foco/Esc cancelan una transcripción local pendiente antes de que pueda responder, y el lector FLV de loopback descarta etiquetas en vez de bloquear el cierre. El interruptor SEGURO de la UI, el modal, el perfil de sticks, el gate GPS y los límites de seguridad llegan ya al motor MAVLink.

### Voz local F12

- **Voz local en F12.** Con **Voz local con F12** activada en **Ajustes → Asistente**, mantener **F12** en la pestaña Asistente con foco graba como máximo 8 s de audio en RAM (16 kHz mono) y lo transcribe en este equipo con `whisper-rs` y un modelo opcional `ggml-base-q5_1.bin` fuera del instalador (se comprueban tamaño, cabecera `ggml` y SHA-256; sin descarga automática). Esc cancela antes de pausa/salida/diálogos, el silencio no carga el modelo, y el audio o la transcripción no van a disco, informes, cronología, diagnóstico ni F3. La frase se muestra en el chat y la respuesta se lee con la voz del sistema; los siete idiomas caen a texto. Las cinco consultas de solo lectura (`enaire_zone`, `weather_now`, `adsb_nearby`, `last_flight`, `settings_snapshot`) funcionan en local incluso sin proveedor de lenguaje, nunca construyen una acción de vuelo, y las preguntas con más de tres decimales no se envían a un proveedor de red. Los caminos usan solo CPU; macOS declara el uso del micrófono y el permiso de entrada de audio. **La voz está desactivada en vuelo real** hasta revisar una medición p95 en la Legion Go; el micrófono físico y el modelo real siguen sin probarse. [Guía de voz](docs/VOZ.md).

**Límites de validación.** Las pruebas locales y de CI cubren la redacción del registro, la puerta del catálogo, las máquinas de estado de ADS-B y ENAIRE, la lista blanca de MAVLink y el publicador en loopback. Siguen pendientes: un p95 en Legion Go con las funciones en uso, un receptor ADS-B físico, contrastar la capa ENAIRE con el visor oficial en campo, DroneBridge en banco, una señal HDMI real, MJPEG de Windows con hardware, el vuelo corto con Neo, la asociación Wi-Fi real en macOS y el fallo de actualización solo con el exe en un Neo físico.

## [1.5.0] — 2026-12-16

### Opt-in flight weather and HDMI capture v2 (phase A)

[Windows x64 installer](https://github.com/josete734/cometa/releases/download/v1.5.0/Cometa-Setup-x64.exe) · [Windows portable ZIP](https://github.com/josete734/cometa/releases/download/v1.5.0/Cometa-Windows-x64.zip) · [Mac · Apple Silicon](https://github.com/josete734/cometa/releases/download/v1.5.0/Cometa-macOS-arm64.zip)

- **Opt-in weather.** **Settings → Safety → Weather** queries Open-Meteo with two separate models: `icon_eu` for wind at 10/80/120 m, direction and gusts at 10 m, and `ecmwf_ifs` for visibility and sky code. `best_match` is never used. It is off by default, rounds the position to two decimals (~1 km) before sending it, caches `weather.json`, reports fresh/stale/expired/no-data/demo states and refuses data outside the ICON-EU domain instead of using a fallback. Neo warns at 5 m/s mean or 6 m/s gust and marks a limit at 8 m/s; a second opt-in switch blocks takeoff only with fresh data at the limit. Two compact lines appear in the flight rail and fresh data crossing the limit raises one in-flight notice. Weather remains informative and never sends a flight command. Demo uses the simulator wind without network. Attribution: *Weather data by Open-Meteo.com*.
- **HDMI capture v2, phase A.** The capture source tracks `Closed`, `Opening`, `Waiting`, `Live`, `Gap`, `Lost` and `NeedsChoice`, shown on a status plate over the video (also with ELRS and closed menu) and in Settings. Negotiated formats are visible; 4K is rejected, as is uncompressed 1080p YUYV422; NV12 is requested on macOS and MJPEG on Windows. Recording is capped at 30 fps, a signal gap keeps the MP4 open and writes a `gap` row to `timeline.jsonl` without repeating a stale frame, free space below 1.9 GB warns, and stop still waits at most 2 s. No picture-in-picture in this phase.
- **Diagnostics and languages.** F3/diagnostics include capture phase, negotiated format and low-space flag, plus the weather state and 10 m wind/gust summary without coordinates. New texts are translated into all seven interface languages.
- **Validation limits.** Local and CI tests cover the new logic and state machines; a real HDMI signal, Windows MJPEG with hardware, the short Neo hover and real macOS Wi-Fi association remain physical checks.

### Meteorología opt-in y Captura HDMI v2 (fase A)

**Windows 10/11 x64** · [Descargar instalador](https://github.com/josete734/cometa/releases/download/v1.5.0/Cometa-Setup-x64.exe) · [ZIP portátil](https://github.com/josete734/cometa/releases/download/v1.5.0/Cometa-Windows-x64.zip) · **Mac con Apple Silicon** · [Descargar Cometa](https://github.com/josete734/cometa/releases/download/v1.5.0/Cometa-macOS-arm64.zip)

- **Meteorología opt-in.** **Ajustes → Seguridad → Meteorología** consulta Open-Meteo con dos modelos separados: `icon_eu` para viento a 10/80/120 m, dirección y racha a 10 m, y `ecmwf_ifs` para visibilidad y código de cielo. Nunca usa `best_match`. Está apagada por defecto, redondea la posición a dos decimales (~1 km) antes de enviarla, guarda `weather.json`, distingue fresco/antiguo/caducado/sin datos/demo y no usa otro modelo fuera del dominio ICON-EU. Neo avisa a 5 m/s de media o 6 m/s de racha y marca límite a 8 m/s; un segundo interruptor opt-in bloquea el despegue solo con datos frescos en el límite. Dos líneas compactas aparecen en el raíl y un dato fresco que cruza el límite genera un aviso único en vuelo. La meteorología es informativa y nunca envía una orden de vuelo. La demo usa el viento del simulador sin red. Atribución: *Weather data by Open-Meteo.com*.
- **Captura HDMI v2, fase A.** La captura sigue los estados `Closed`, `Opening`, `Waiting`, `Live`, `Gap`, `Lost` y `NeedsChoice`, visibles en una placa sobre el vídeo (también con ELRS y menú cerrado) y en Ajustes. El formato negociado queda visible; se rechaza 4K y YUYV422 1080p sin comprimir; en macOS se pide NV12 y en Windows MJPEG. La grabación se limita a 30 fps, un hueco de señal mantiene abierto el MP4 y escribe una fila `gap` en `timeline.jsonl` sin repetir un fotograma viejo, avisa con menos de 1,9 GB libres y el cierre sigue esperando como máximo 2 s. Sin PiP en esta fase.
- **Diagnóstico e idiomas.** F3 y el diagnóstico incluyen fase de captura, formato negociado y aviso de espacio, además del estado del tiempo y el resumen de viento/racha a 10 m sin coordenadas. Los textos nuevos están traducidos a los siete idiomas de la interfaz.
- **Límites de validación.** Las pruebas locales y de CI cubren la lógica y las máquinas de estado; la señal HDMI real, MJPEG en Windows con hardware, el vuelo corto con Neo y la asociación Wi-Fi real en macOS siguen siendo comprobaciones físicas.

## [1.4.1] — 2026-12-16

### Field safety patch: explicit input source, landing/SAFE semantics and capture

[Windows x64 installer](https://github.com/josete734/cometa/releases/download/v1.4.1/Cometa-Setup-x64.exe) · [Windows portable ZIP](https://github.com/josete734/cometa/releases/download/v1.4.1/Cometa-Windows-x64.zip) · [Mac · Apple Silicon](https://github.com/josete734/cometa/releases/download/v1.4.1/Cometa-macOS-arm64.zip)

- **Explicit control source.** **Controller (F5)** and the cockpit choose **Controller** or **Keyboard**. Switching requires the ground, SAFE and 0.25 s neutral. A connected idle controller no longer inhibits selected keyboard input, a missing controller does not fall back to keyboard in flight, and with Keyboard selected pad Y/B/View do not take off or land. F3 and diagnostics include the selected source.
- **Landing and SAFE semantics by driver.** Neo and MAVLink only allow landing when the OSD reports motors or in-air; CRSF requires armed control, live link, minimum throttle and centred axes without a motor bit. SAFE no longer suppresses motor/battery/geofence/link descents; an absent OSD does not cancel an armed descent; only 2 s of positive stopped-motor OSD or pilot throttle cancels it. Takeoff ACK requires matching DUML sequence, pending AUTO_FLY, code 0 and a 150 ms window.
- **Wi-Fi and BLE identity.** Managed Wi-Fi validates associated SSID + BSSID against paired credentials before trusting 192.168.2.x; a missing MAC asks to pair again. macOS restores the previous network on close and passes the PSK through CoreWLAN in memory, never argv. Windows asks for MJPEG via `video_codec_id`; both OSes try both BLE pairing tokens.
- **Altitude datum.** Readings carry `AltitudeReference` (Neo relative-takeoff, MAVLink relative-home + AMSL, CRSF/legacy unknown). New CSV logs add `alt_ref`; older CSV and journals read as unknown.
- **Capture hotfix.** FFmpeg 9.1 is patched with upstream `a0058c20` (interrupted first-frame wait and device disconnect); macOS requests NV12 with fallback; stop waits at most 2 s and abandons a blocked driver; 1080p uncompressed YUYV422 is rejected; Windows requests MJPEG with a 2 MiB real-time buffer. Negotiated format appears in diagnostics.

### Parche de seguridad de campo: fuente explícita, aterrizaje/SEGURO y captura

**Windows 10/11 x64** · [Descargar instalador](https://github.com/josete734/cometa/releases/download/v1.4.1/Cometa-Setup-x64.exe) · [ZIP portátil](https://github.com/josete734/cometa/releases/download/v1.4.1/Cometa-Windows-x64.zip) · **Mac con Apple Silicon** · [Descargar Cometa](https://github.com/josete734/cometa/releases/download/v1.4.1/Cometa-macOS-arm64.zip)

- **Fuente de control explícita.** **Mando (F5)** y la cabina eligen **Mando** o **Teclado**. El cambio exige tierra, SEGURO y 0,25 s de neutro. Un mando conectado y quieto ya no inhibe el teclado elegido, un mando ausente no cae al teclado en vuelo y con Teclado los botones Y/B/Vista no despegan ni aterrizan. F3 y el diagnóstico incluyen la fuente elegida.
- **Aterrizaje y SEGURO por driver.** Neo y MAVLink solo permiten aterrizar con motores o en aire en el OSD; CRSF exige control armado, enlace Live, gas mínimo y ejes centrados sin bit de motor. SEGURO ya no suprime descensos por motores, batería, geocerca o enlace; un OSD ausente no cancela uno ya armado; solo lo terminan 2 s de OSD positivo con motores parados o el gas del piloto. El ACK de despegue exige secuencia DUML coincidente, AUTO_FLY pendiente, código 0 y ventana de 150 ms.
- **Identidad Wi-Fi y BLE.** El Wi-Fi gestionado valida SSID + BSSID asociados contra las credenciales emparejadas antes de confiar en 192.168.2.x; si falta la MAC, pide reemparejar. macOS restaura la red anterior al cerrar y pasa la PSK por CoreWLAN en memoria, nunca en argv. Windows pide MJPEG por `video_codec_id`; ambos sistemas prueban los dos tokens BLE.
- **Referencia de altitud.** Las lecturas llevan `AltitudeReference` (Neo relativa al despegue, MAVLink relativa a home + AMSL, CRSF/heredados desconocida). El CSV nuevo añade `alt_ref`; los CSV y diarios antiguos se leen como desconocida.
- **Hotfix de captura.** FFmpeg 9.1 se parchea con el upstream `a0058c20` (interrupción en el primer fotograma y desconexión del dispositivo); macOS pide NV12 con respaldo; `stop()` espera como máximo 2 s y abandona un driver bloqueado; se rechaza YUYV422 1080p sin comprimir; Windows pide MJPEG con búfer en tiempo real de 2 MiB. El formato negociado aparece en el diagnóstico.

## [1.4.0] — 2026-12-15

### ENAIRE UAS zones, app location and safer manual control

[Windows x64 installer](https://github.com/josete734/cometa/releases/download/v1.4.0/Cometa-Setup-x64.exe) · [Windows portable ZIP](https://github.com/josete734/cometa/releases/download/v1.4.0/Cometa-Windows-x64.zip) · [Mac · Apple Silicon](https://github.com/josete734/cometa/releases/download/v1.4.0/Cometa-macOS-arm64.zip)

- **ENAIRE UAS zones in Settings and on the map.** **F7 → UAS zones** downloads the official AIP UAS layers (aeronautical, urban and infrastructure; 15,837 zones) into a local cache. Toggle the layer and each category, update it at any time and open the official ENAIRE viewer. Zones appear on the Missions map and Map Studio with names on zoom and a card on hover showing type, limits, reason, notice and contact. The same page checks the drone and pilot positions against the loaded zones. The layer is indicative: always check the official viewer and current regulations before flying.
- **App location for all services.** Pilot position prefers the USB GNSS receiver, then Windows location, then an approximate internet (IP) fallback from two providers (about 5 km, off in demo and screenshots). Both maps gain **My location**, falling back to the drone, home point or last known position. The assistant includes the rounded position when the drone has none.
- **Manual control and local simulator.** Keyboard input now revalidates takeoff, expires stale observations and guards handover; F3 separates input, local send and sound requests. F10 rehearses Follow, Watch and Search with a virtual pilot, manual interruption and F4 replay. Search areas can be edited as 24 rectangles or polygons from 3 to 8 vertices; replay separates completed strips from transit links. Vision settings no longer alter piloting settings.
- **Vision and sessions.** Frozen frames cannot repeat sightings, overlapping subjects keep separate counts and saved photos confirm the write. MAVLink sessions are isolated per vehicle and validate UDP transfers.
- **macOS packaging.** Distribution and upgrade rehearsal share the FFmpeg 9.1 recipe pinned to macOS 14.0.

### Zonas UAS de ENAIRE, ubicación de la app y control manual más seguro

**Windows 10/11 x64** · [Descargar instalador](https://github.com/josete734/cometa/releases/download/v1.4.0/Cometa-Setup-x64.exe) · [ZIP portátil](https://github.com/josete734/cometa/releases/download/v1.4.0/Cometa-Windows-x64.zip) · **Mac con Apple Silicon** · [Descargar Cometa](https://github.com/josete734/cometa/releases/download/v1.4.0/Cometa-macOS-arm64.zip)

- **Zonas UAS de ENAIRE en Ajustes y en el mapa.** **F7 → Zonas UAS** descarga a una caché local las capas oficiales del AIP UAS (aeronáuticas, entorno urbano e infraestructuras; 15.837 zonas). Permite activar la capa y cada categoría, actualizarla y abrir el visor oficial de ENAIRE. Las zonas se superponen en el mapa de Misiones y en el Estudio de mapas, con nombre al acercarse y una tarjeta al pasar el cursor con tipo, límites, motivo, aviso y contacto. La misma página comprueba la posición del dron y del piloto frente a las zonas cargadas. La capa es orientativa: comprueba siempre el visor oficial y la normativa vigente antes de volar.
- **Ubicación de la app para todos los servicios.** La posición del piloto prefiere el receptor GNSS USB, después la ubicación de Windows y, por último, un respaldo aproximado por internet (IP) con dos proveedores (unos 5 km; desactivado en demo y capturas). Ambos mapas añaden **Mi ubicación**, que recurre al dron, al despegue o a la última posición conocida. El asistente incluye la posición redondeada si el dron no la tiene.
- **Control manual y simulador local.** El teclado revalida el despegue, caduca observaciones antiguas y protege la toma de control; F3 separa entrada, envío local y solicitudes de sonido. F10 ensaya Sígueme, Vigilar y Buscar con piloto virtual, interrupción manual y repetición en F4. Las zonas de búsqueda se editan como 24 rectángulos o polígonos de 3 a 8 vértices; la repetición separa las franjas completas de los enlaces. Los ajustes de Visión ya no cambian los de pilotaje.
- **Visión y sesiones.** Una imagen congelada no repite avistamientos, los sujetos solapados conservan su recuento y las fotos confirman la escritura. Las sesiones MAVLink están aisladas por vehículo y validan las transferencias UDP.
- **Empaquetado macOS.** La distribución y el ensayo de actualización comparten la receta de FFmpeg 9.1 fijada a macOS 14.0.

## [1.3.0] — 2026-12-15

### Pinch to zoom and a bigger model store

[Windows x64 installer](https://github.com/josete734/cometa/releases/download/v1.3.0/Cometa-Setup-x64.exe) · [Windows portable ZIP](https://github.com/josete734/cometa/releases/download/v1.3.0/Cometa-Windows-x64.zip) · [Apple Silicon Mac](https://github.com/josete734/cometa/releases/download/v1.3.0/Cometa-macOS-arm64.zip) · [Mac SHA-256](https://github.com/josete734/cometa/releases/download/v1.3.0/Cometa-macOS-arm64.zip.sha256)

- **Missions and Map Studio** share one gesture system. Pinch around the pointer on a trackpad or between your fingers on a touchscreen. Pan with two fingers. The mouse wheel zooms at the cursor. [Watch the map](https://github.com/josete734/cometa/blob/v1.3.0/docs/img/grafito/map-zoom.gif).
- **F2 → Model store** offers 23 files across 12 downloadable families. Get MegaDetector V6 MIT and RF-DETR Medium in one click. Try two wildfire smoke detectors, a thermal fire detector, North American wildlife and European birds. The original BAMBI experiment still needs a local file. [Watch the store](https://github.com/josete734/cometa/blob/v1.3.0/docs/img/grafito/model-store.gif).
- **Verify files** checks inactive weights too. Repair a damaged file without deleting your library. Windows now waits for recordings and active video sessions to end before restarting for an update.
- [Windows 10/11](https://github.com/josete734/cometa/blob/v1.3.0/docs/en/install.md) users should run Setup or extract the full ZIP. The separate cometa.exe updates an existing install. [macOS 14+](https://github.com/josete734/cometa/blob/v1.3.0/docs/macos.md) users can unzip the signed, notarized app and drag it to Applications.

### Zoom con dos dedos y más modelos

- En **Misiones y Estudio de mapas**, haz la pinza para ampliar un punto y mueve dos dedos para desplazar el mapa. Puedes acercarte a la ruta sin añadir puntos al plan.
- En **F2 → Tienda de modelos**, busca por tarea, especie o variante. Hay 23 pesos descargables. MegaDetector y RF-DETR ya se descargan directamente. Se suman dos detectores de humo, uno de fuego en imágenes térmicas, fauna norteamericana y aves europeas.
- **Verificar archivos** incluye los pesos inactivos. Si uno falla, abre **Reparar** y vuelve a descargarlo. Windows protege las sesiones de vídeo y grabación durante la actualización.
- [Instalar en Windows](https://github.com/josete734/cometa/blob/v1.3.0/docs/instalar.md) · [Instalar en Mac](https://github.com/josete734/cometa/blob/v1.3.0/docs/macos.md) · [Guía de modelos](https://github.com/josete734/cometa/blob/v1.3.0/docs/vision.md).

Model downloads are optional. Vision results are experimental. Autopilot and streaming remain local rehearsals. Los modelos son opcionales y sus resultados requieren revisión. Autopilot y emisión siguen siendo ensayos locales.

## [1.2.0] — 2026-12-15

### Cometa Grafito

The cockpit now gives the centre of the screen to the video. Flight controls stay on the left, camera controls on the right, and the compass, horizon and vertical speed share one axis. Open the clock for the log, press **F8** for the full-screen viewer or **F9** to try the simulator offline.

**Windows 10/11 x64** · [Download Setup](https://github.com/josete734/cometa/releases/download/v1.2.0/Cometa-Setup-x64.exe) or [download the portable ZIP](https://github.com/josete734/cometa/releases/download/v1.2.0/Cometa-Windows-x64.zip). Close Cometa before installing. Setup includes the matching video and inference libraries and asks before fetching a missing Microsoft runtime. Extract the entire portable ZIP before launching. The separate `cometa.exe` updates an existing installation. Windows may show an unknown publisher. The three Windows checksums carry Ed25519 signatures.

**Mac with Apple Silicon · macOS 14 or later** · [Download Cometa](https://github.com/josete734/cometa/releases/download/v1.2.0/Cometa-macOS-arm64.zip) · [SHA-256](https://github.com/josete734/cometa/releases/download/v1.2.0/Cometa-macOS-arm64.zip.sha256). Quit Cometa, unzip and replace the app in Applications. The app is signed with Developer ID and notarized by Apple. [Mac guide](https://github.com/josete734/cometa/blob/v1.2.0/docs/macos.md).

### Explore the new interface

- **F4 · Missions** keeps history, the map, playback and charts on the same timeline. Compare imagery and relief on the map, edit a plan or jump from a chart to a sample. Try [the example flight](https://raw.githubusercontent.com/josete734/cometa/v1.2.0/docs/examples/oaks.csv) with the included El Encinar terrain.
- **F2 · Vision** groups model variants by use and download size. Check the estimated fit for your device before choosing a download. Weights remain optional.
- **F7 · Settings** brings controls, camera, shortcuts and system into one workspace. Choose your language at the foot of the menu. Compact layouts support 960 × 600.
- **F10 · Autopilot** is a local walkthrough with sample observations. The DJI Neo remains manually controlled. **Stream** rehearses RTMP and RTMPS settings, interruption, reconnection and stop in the simulator. Use dummy data. No video is broadcast. Local recording remains independent.

[User guide](https://josete734.github.io/cometa/manual/) · [Manual en castellano](https://josete734.github.io/cometa/es/manual/) · [Compatibility](https://github.com/josete734/cometa/blob/v1.2.0/docs/COMPATIBILITY.md)

### En castellano

Grafito reorganiza la cabina, el visor, los ajustes y la revisión de vuelos. Prueba el simulador con **F9**, pausa con **Esc** y amplía el vídeo con **F8**. En **F4** puedes comparar capas y revisar una muestra junto al mapa. Autopilot y la emisión son ensayos locales. El piloto conserva el control y la grabación funciona por separado.

## [1.1.1] — 2026-12-15

### Install Cometa

**Windows 10/11 x64** · [Download Setup](https://github.com/josete734/cometa/releases/download/v1.1.1/Cometa-Setup-x64.exe). Close Cometa, run Setup and launch it from Start. Setup includes the matching video and inference libraries. If the Microsoft Visual C++ runtime is missing or outdated, Setup asks before downloading it from Microsoft. If an earlier download reported a missing component, install the full package. The separate `cometa.exe` is for existing installations only.

[Portable Windows ZIP](https://github.com/josete734/cometa/releases/download/v1.1.1/Cometa-Windows-x64.zip) · Extract the entire folder first. All three Windows downloads have SHA-256 checksums signed with Ed25519. Windows may show an unknown publisher.

**Mac with Apple Silicon · macOS 14 or later** · [Download Cometa for Mac](https://github.com/josete734/cometa/releases/download/v1.1.1/Cometa-macOS-arm64.zip) · [SHA-256](https://github.com/josete734/cometa/releases/download/v1.1.1/Cometa-macOS-arm64.zip.sha256). Unzip the download, quit any older copy and drag **Cometa.app** to **Applications**. The app is signed with Developer ID and notarized by Apple. FFmpeg and ONNX Runtime are included. No build tools are required. [Mac guide and source build](https://github.com/josete734/cometa/blob/main/docs/macos.md).

### Review a session

- Open **F4 → Player**. Expand the video or show the timeline, export actions and readings beside it. Smaller screens open with the video expanded. Flights without a recording play back as synchronized charts. The map shows the location selected in Player or Charts when a valid fix exists.
- The simulator now draws branching trees, uneven canopies and a more detailed forest floor.
- Follow the same time cursor through altitude, battery and telemetry age. The menu keeps language selection at the bottom. **F6** now opens Assistant and **F7** opens Settings. System is the last category.
- **F2 → Model store** offers 15 downloads and shows three models you can import. Weights remain optional. With startup checks enabled, a new version appears in a dismissible dialog while Cometa is idle.

[Cometa manual](https://josete734.github.io/cometa/manual/) · [Hardware and limits](https://github.com/josete734/cometa/blob/v1.1.1/docs/COMPATIBILITY.md)

### Cambios en la 1.1.1

Para Windows x64, usa **Cometa-Setup-x64.exe** o extrae el ZIP completo. Si necesitas Microsoft Visual C++ x64, el instalador te pedirá permiso para descargarlo. El archivo `cometa.exe` suelto necesita las bibliotecas de una instalación previa.

**Mac con Apple Silicon · macOS 14 o posterior** · [Descargar Cometa para Mac](https://github.com/josete734/cometa/releases/download/v1.1.1/Cometa-macOS-arm64.zip) · [SHA-256](https://github.com/josete734/cometa/releases/download/v1.1.1/Cometa-macOS-arm64.zip.sha256). Descomprime el ZIP, cierra la copia anterior y arrastra **Cometa.app** a **Aplicaciones**. La app está firmada con Developer ID y notarizada por Apple. Incluye FFmpeg y ONNX Runtime. No hace falta compilar.

- En **F4 → Reproductor**, amplía el vídeo o abre **Detalles** para ver la cronología, los datos del vuelo y las opciones de exportación. Si el vuelo solo tiene telemetría, puedes reproducir las tres gráficas sincronizadas. El mapa conserva la posición del instante seleccionado cuando hay GPS.
- El simulador muestra árboles con ramas y copas irregulares y más detalle en el suelo.
- Elige el idioma al pie del menú. **F6** abre Asistente y **F7** abre Ajustes. Sistema queda al final. Puedes aplazar el aviso de actualización u omitir una versión.
- En **F2 → Tienda de modelos** hay 15 pesos descargables y tres modelos de importación local.

[Manual en español](https://josete734.github.io/cometa/es/manual/) · [Instalación en Mac](https://github.com/josete734/cometa/blob/main/docs/macos.md#instalación-en-mac)

## [1.1.0] — 2026-12-15

**Windows x64** · Extract the entire `Cometa-Windows-x64.zip` to a writable folder and run `cometa.exe`. The standalone EXE updates an existing installation with matching libraries. Both downloads include signed checksums. Model weights remain optional downloads.

**Mac with Apple Silicon** · [Build and install 1.1.0 from source](https://github.com/josete734/cometa/blob/v1.1.0/docs/macos.md). The installer verifies the local build and backs up the previous app. There is no notarized Mac download.

### Review a flight and share the right details

Open **F4 → Missions → History**, choose a flight and open **Player**. Select **Timeline** to inspect a gap. Enter `00:11.125` in **Go to** and the video, map and charts move to the same instant.

- See where an image is missing, where telemetry stopped and how old the last reading was. Switch between clean video and the recorded HUD. Seeking works across keyframes in HEVC and fragmented H.264.
- Export SRT subtitles for the selected clip or save a JSON summary with optional altitude, speed and battery readings. Both omit coordinates, absolute times and images. PDF and GeoJSON reports may contain precise locations.
- Exports keep existing files intact, even if you confirm **Replace**. Choose a new name. Reopen the session if its data changed while choosing a file.
- The Mac capture picker recognizes the FFmpeg 9.1 device list. HDMI video and the journal share a clock. A late picture keeps its flight association without borrowing newer readings.
- Recover a closed Cometa HEVC recording from **Settings → Video**. Conversion keeps the original and cannot restore missing frames. The 3D demo now keeps its position if rendering falls back to the CPU.

[Flight review guide and examples](https://github.com/josete734/cometa/blob/v1.1.0/docs/flight-review.md) · [Hardware compatibility](https://github.com/josete734/cometa/blob/v1.1.0/docs/COMPATIBILITY.md)

**Validation limits** · Video recovery and timing tests used generated recordings. The original HEVC incident, a paired recording and log from a real flight, and the physical capture and controller setup remain unverified.

### Revisa el vuelo y elige qué compartir

En **F4 → Misiones → Historial**, elige un vuelo y abre **Reproductor**. Selecciona un corte en **Cronología** o escribe `00:11,125` en **Ir a** para consultar el mismo instante en el vídeo, el mapa y las gráficas.

- Distingue los cortes de imagen de los intervalos sin telemetría y consulta la antigüedad de cada lectura. Alterna entre el vídeo limpio y el HUD grabado.
- Exporta subtítulos SRT o un resumen JSON con altura, velocidad y batería opcionales. Ambos omiten coordenadas, horas absolutas e imágenes. El PDF y el GeoJSON pueden incluir ubicaciones precisas.
- Elige un nombre nuevo para guardar. Cometa conserva el archivo anterior aunque confirmes **Reemplazar**. Si cambian los datos, vuelve a abrir el vuelo.
- El selector de Mac reconoce las entradas de FFmpeg 9.1. El diario y el vídeo HDMI comparten reloj. **Ajustes → Vídeo** permite recuperar una grabación HEVC cerrada conservando el original. La conversión no reconstruye fotogramas perdidos.

En Windows x64, extrae el ZIP completo. En Mac con Apple Silicon, sigue la [guía de instalación local](https://github.com/josete734/cometa/blob/v1.1.0/docs/macos.md#instalación-en-mac). Consulta los [ejemplos de revisión](https://github.com/josete734/cometa/blob/v1.1.0/docs/flight-review.md#revisar-un-vuelo-grabado).

**Límites de las pruebas** · La recuperación y la sincronización se probaron con grabaciones generadas. Quedan pendientes el HEVC original de la incidencia, el vídeo y el diario de un mismo vuelo real y las pruebas físicas con capturadora y mando.

## [1.0.4] — 2026-12-14

**Windows x64** · Extract all of `Cometa-Windows-x64.zip` to a writable folder and start `cometa.exe`. The standalone EXE is an update for existing installations with matching libraries. Model weights are optional downloads.

**Apple Silicon Mac** · [Build and install 1.0.4 from source](https://github.com/josete734/cometa/blob/v1.0.4/docs/macos.md). The installer verifies the local build and saves the previous app. There is no notarized Mac download.

### Review a flight

- History, Charts and Player share a timeline. Open the [sample CSV](https://github.com/josete734/cometa/blob/v1.0.4/docs/examples/oaks.csv) and select 03:14 to inspect altitude, battery and the age of the last telemetry sample. Missing readings leave gaps.
- Switch between clean and HUD footage, pause or jump between clips. The player clears the image between recordings and marks approximate timing for older clips.
- Smaller windows have more room for map controls and mission details. Updated the seven interface languages and the bundled Chinese glyphs.

### Maps and field work

- Saved maps export to PNG or JPEG with georeferencing from either map view. Large previews and exports run in the background and keep the original file at full resolution.
- Reopen a plan, center the map on its points or save a separate copy. Replacing pending edits requires confirmation.
- Terrain profiles and warnings use the same samples across tile boundaries. Unknown terrain stays unknown. GPX and KML omit ambiguous elevation when the origin cannot be resolved.
- The forest panel reports green coverage using the ExG colour index, with resolution and source. Model suggestions remain separate from confirmed observations.

### Installation and scope

- Closing a CPU-based demo during startup cancels remaining imagery work. Concurrent views share the same photo until the last view closes.
- Cancelling or failing a model download keeps the previous file intact.
- Both Windows downloads have signed checksums covering file name and version. The in-app updater replaces only the executable.
- Live control and radio compatibility are unchanged. HEVC recovery was exercised with generated video. Physical flight and the original reported camera feed remain unverified.

**En español** · Historial, Gráficas y Reproductor comparten el tiempo de la sesión. Los huecos aparecen sin vídeo y el relieve sin cobertura queda indicado. Bosque separa la superficie verde de las detecciones del modelo. [Guía de instalación](https://github.com/josete734/cometa/blob/v1.0.4/docs/instalar.md).

## [1.0.3] — 2026-12-14

**Windows x64** · Download `Cometa-Windows-x64.zip` and extract the entire folder. Start `cometa.exe`. The standalone executable is for installations with the matching libraries.

**Apple Silicon Mac** · [Build and install from the 1.0.3 source](https://github.com/josete734/cometa/blob/v1.0.3/docs/macos.md). There is no notarized Mac binary. Rebuild if your local app shows 1.0.2.

### Live video

- Cometa discards damaged HEVC pictures and requests a fresh reference when decoding breaks. A recovery warning replaces misleading live status. A missing reference can still produce a “Could not find ref with POC” console message.
- A past queue overflow no longer keeps a recovered connection marked as poor. Local diagnostics retain the total number of discarded frames.

### Preflight

- On a DJI Neo without a controller, press **T** to verify keyboard input and review the separate on-screen confirmation. Check the home point and GPS warning. Without reliable positioning, do not rely on automatic return or the distance geofence.
- Preflight checks run again when you confirm. Loss of focus or stale telemetry cancels the prompt. Active video recovery takes priority over the GPS prompt.
- Keyboard takeoff was tested with simulated telemetry. HEVC recovery was tested with a generated stream and a deliberately missing reference. Physical flight and the original camera feed remain unverified.

## [1.0.2] — 2026-12-14

**Windows x64** · Download `Cometa-Windows-x64.zip`, extract all files to a writable folder and start `cometa.exe`. Includes FFmpeg and ONNX Runtime for CPU. Model weights download on request. Existing installations with the matching libraries can use the standalone executable.

**Mac with Apple Silicon** · [Build and install Cometa.app locally](https://github.com/josete734/cometa/blob/v1.0.2/docs/macos.md). There is no notarized Mac download.

### Mac and Windows

- A second click during connection keeps the pending pairing prompt open. Use Cancel to stop it. Cometa handles Bluetooth replies immediately and preserves a button confirmation arriving in the same notification. A device named only “NEO” needs additional Bluetooth evidence.
- Copied and saved diagnostics contain connection stages and counters. Raw logs remain local. Windows protects saved Wi-Fi credentials, Bluetooth identity and assistant keys with user-scoped DPAPI. macOS restricts credential files to the owner.
- The self-test distinguishes local UDP and video conversion from live hardware checks. Demo playback has a single Pause control. Connection messages and the player have updated translations.
- The macOS application bundle keeps downloaded models outside the app. A physical Neo retest on macOS is pending.

### Mac y Windows

- Un segundo clic conserva el emparejamiento en curso. Usa Cancelar para detenerlo. Cometa procesa de inmediato la respuesta Bluetooth y conserva la confirmación del botón aunque llegue en la misma notificación. El nombre «NEO» por sí solo ya no basta.
- El diagnóstico compartido solo contiene fases y contadores. Las credenciales se protegen mediante DPAPI en Windows y permisos privados en macOS.
- El autodiagnóstico distingue las pruebas locales del enlace real. La demo de vídeo tiene una sola pausa y se han revisado las traducciones del reproductor y la conexión.
- En Mac los modelos se guardan fuera de la aplicación. Queda pendiente repetir el emparejamiento con un Neo físico en macOS.

## [1.0.1] — 2026-12-14

### Fixes

- Cometa follows the system display language on startup and falls back to English for unsupported languages. Saved choices still take priority. Select **System** in **F6 → System → Language** to follow the device again.
- On macOS, Cometa now subscribes to Bluetooth notifications from the DJI Neo before pairing. The button prompt and connection messages are available in all seven interface languages.
- MAVLink safe mode blocks joystick transmission and arming while keeping telemetry available. The driver respects the autopilot’s preflight checks.

### Arreglos

- Cometa arranca en el idioma del sistema y usa inglés si ese idioma no está disponible. Conserva tu elección si ya habías guardado una. En **F6 → Sistema → Idioma**, elige **Sistema** para volver al modo automático.
- En macOS, Cometa se suscribe a las notificaciones Bluetooth del DJI Neo antes de emparejarlo. El aviso del botón y los mensajes de conexión están disponibles en los siete idiomas de la interfaz.
- En modo SEGURO, MAVLink mantiene la telemetría y bloquea el envío de los ejes del mando y las órdenes de armado. El controlador respeta las comprobaciones previas del autopiloto.

## [1.0.0] — 2026-12-14

### Cometa for Windows

Cometa 1.0.0 delivers the complete ground-station experience in one unified release: a sleek, responsive UI across all resolutions (`960×600` to 4K HiDPI) with refined control density (`34 px` secondary pills, `38 px` standard inputs, `44 px` touch targets in the flight cockpit), a compact navigation sidebar (`168–198 px`), and a 2-column **Model Store** with a clean size dropdown (`N / S / M / L / X`). The fullscreen **Map Studio** (`Shift+M`) and **F4 → Map** feature Apple Maps–style floating controls, a live 1-click **Map | Satellite | Orthophoto | Topo | Relief** switcher with contextual 4K loading, city search, 4K/8K orthophoto mosaics, offline DEM terrain relief, an A/B split-curtain comparator, a waypoint mission planner with elevation profiles, GPX/KML export and ground-only MAVLink mission upload (`MISSION_ITEM_INT`), and 1-click forest canopy vigor analysis. Missions include a synchronized video + telemetry **Player** (`F4 → Player`), live **PCM audio alerts** (`PlaySoundW`), an automatic **Battery Log**, a guided read-only USB bench **Failsafe Wizard**, full **Legion Go** gamepad navigation in Map Studio, 7-language i18n coverage, and strict **Ed25519** release signature verification (`ring`) with zero new external crates.

### Cambios

- **Sistema de diseño unificado y UX/UI refinada.** Controles secundarios a `34 px`, estándar a `38 px` y cabina táctil a `44 px`; barra lateral más fina (`168–198 px`); pantalla de espera equilibrada; tienda de modelos en 2 columnas (`ui.columns(2)`) con desplegable de tamaño (`N / S / M / L / X`) y borrado en dos pasos; historial de misiones maestro-detalle con vista previa clicable y filtro de galería preciso; y guardias automáticas de tokens, densidad táctil, estabilidad (`Mutex` multilínea / `spawn`) y cobertura i18n en los 7 idiomas.
- **Estudio de Mapas a pantalla completa (`Shift+M`) y `F4 → Mapa` estilo Apple Maps.** Lienzo 100 % viewport con caché GPU LRU (≤ 256 MB / 8 hojas) con mipmaps trilineales, píldora flotante superior en 1 fila, selector inferior en vivo en 1 clic (`Mapa | Satélite | Ortofoto | Topo | Relieve`) autoajustado a los 7 idiomas con descarga rápida en 4K, pila vertical flotante (`+`, `−`, `●`, `›/‹`), buscador de lugar (`Buscar lugar`), mosaicos 4K/8K (JPEG calidad 90 / PNG), exportación con world file (`.pgw`/`.jgw` + `.prj` EPSG:3857) y comparador A/B con cortina arrastrable.
- **Relieve DEM, Planificador de Misiones, MAVLink y Bosque en 1 clic.** Descarga y sombreado de teselas Terrarium DEM sin conexión, elevación MSL bajo el cursor (incluyendo `0 m` en costa), editor de waypoints con rejilla boustrophedon, perfil de elevación (`egui_plot`) con alertas de despeje del terreno, exportación GPX 1.1 / KML 2.2, subida MAVLink (`MISSION_COUNT → MISSION_REQUEST_INT → MISSION_ITEM_INT → MISSION_ACK`) estrictamente bloqueada en vuelo, guía pasiva en el minimapa y análisis forestal en 1 clic con PNG etiquetado (`ab_glyph`).
- **Reproductor sincronizado, Audio en vuelo, Baterías automáticas y Failsafe en banco.** Reproductor de vídeo + telemetría CSV en `F4 → Reproductor` (con control de generación y sin reintentos infinitos en error), 6 alertas sonoras sintetizadas en PCM (`PlaySoundW` en Windows / `afplay` en macOS) cableadas por flanco a despegue, aterrizaje, fauna, batería baja, pérdida de enlace y terreno, diario local de baterías (`batteries.json`) con registro automático de ciclos y mínima por celda al cerrar cada vuelo real, y asistente guiado de failsafe de 4 pasos 100 % solo lectura en el Banco USB.
- **Mando Legion Go y actualizador Ed25519 estricto.** Control completo del Estudio de Mapas con mando (`LB/RB`, sticks, `Y`, `B`) y leyenda contextual en la esquina superior derecha sin colisiones; verificación criptográfica Ed25519 estricta (`ring`) sobre `cometa.exe.sha256.sig` con fallo cerrado e instalación verificada de `cometa-runtime.tar.gz` (solo `*.dll` planas, sin traversal ni symlinks, tope 250 MB).

## [0.12.0] — 2026-12-14

### Cometa for Windows

Maps and orthophotos step up to native 4K and stitched 8K. In **F4 → Map**, you can now download 1K, 2K, 4K (default) or stitched 8K (2×2) WMS sheets in JPEG or PNG for the standard layer span or the visible area, preview the exact capture frame on the canvas, track or cancel transfers live, and reopen, export (PNG/JPEG) or delete saved sheets directly. Offline vector cartography and the HUD minimap now render at HiDPI with trilinear mipmaps, zone extracts reach **House (z15)**, and PDF reports fall back to offline vector maps when no orthophoto covers the track. Under the hood, this release removes Wi-Fi probe lock stalls during disconnect, closes WinRT BLE devices and sessions cleanly, aligns GPS takeoff and Neo landing gates, hardens the USB bench UART parser, and clears up five confusing menu states across all seven languages.

### Cambios

- **Descargador de mapas WMS en 4K y 8K cosido (`F4 → Mapa`).** Nuevo selector de resolución (**1K · 1280**, **2K · 2048**, **4K · 4096** por defecto y **8K cosido · 8192** en mosaico 2×2), formato (**JPEG** o **PNG**), cobertura (**Área estándar** o **Zona visible** con marco punteado en el mapa), lectura previa en `m/px` corregida por latitud y progreso cancelable con `Transfer`. Las texturas se suben con mipmaps y se adaptan al límite `max_texture_side` de la GPU.
- **Gestión de mapas guardados.** Las tarjetas de **Mapas guardados** muestran capa, dimensiones, formato, resolución, tamaño y antigüedad, y permiten abrir, exportar a **PNG** o **JPEG** (en `exports/`) y borrar con confirmación en dos clics.
- **Cartografía HiDPI, minimapa nítido y nivel Casa (`z15`).** La cartografía vectorial sin conexión escala con el factor de pantalla (`render_scaled` hasta `4096×2560`, minimapa hasta `2048 px`) con mipmaps trilineales, añade el nivel **Casa (`z15`)** para zona visible y evita relanzar hilos cuando una vista no es renderizable.
- **Informe PDF con respaldo vectorial sin conexión.** `report.pdf` elige la hoja WMS más nítida disponible y, si ninguna cubre la ruta, genera un fondo vectorial local con Protomaps / Natural Earth, además de plegar comillas y guiones tipográficos a WinAnsi.
- **Radio, BLE, control y banco USB.** La sonda RF y `disconnect()` ya no compiten por el mutex de Wi-Fi durante `netsh` y se enmascaran los perfiles posicionales; WinRT BLE cierra `GattSession` y `BluetoothLEDevice` al parar o reintentar y reconoce UUID `0xFFF0`; el umbral GPS muestra el mismo tope de 6 satélites que aplica; Neo unifica las precondiciones de aterrizaje; el banco USB reinicia el parser MSP antes de escribir y detecta mejor puertos ocupados en Windows.
- **Menús más claros y traducciones al día.** Perfiles de vuelo etiquetados como valores guardados, explicación del Asistente arriba sin duplicados, botones de desconectar/reemparejar coherentes sin enlace, nota de ubicación local corregida en las 7 lenguas, contador de errores `99+`, diálogo de confirmación con scroll y 19 nuevas cadenas en los 7 idiomas.

## [0.11.2] — 2026-12-13

### Cometa for Windows

A little housekeeping before the first real bench session. The USB bench no longer raises
the serial DTR line when it opens a board, because on an unknown controller a DTR pulse
can reset it and wake firmware you did not ask for. The old Python prototype is gone
(2.8 MB, nothing used it) and the bench checklist is now also in English.

### Cambios

- **El banco no toca DTR al abrir.** Antes ponía DTR a `true`; ahora a `false`, como la
  puerta de puertos. En una controladora desconocida un pulso de DTR puede reiniciarla o
  sacarla del modo en que esté. Sigue sin abrirse nada hasta pulsar **CONECTAR**: listar
  los puertos no abre ninguno.
- **Fuera el prototipo Python.** Se retira `port-base/` (ally-neo 1.7.2, 2,8 MB y 102
  ficheros) que nada usaba en tiempo de ejecución ni en el CI. El código sigue en el
  historial de Git y los comentarios que lo citaban se han reescrito.
- **Guía del banco en inglés** (`docs/en/bench.md`), enlazada desde el README y el índice
  de documentación.

### Dependencias

- Sin cambios.

## [0.11.1] — 2026-12-13

### Cometa for Windows

A blackbox download that the flight controller cuts short is now rejected instead of
being saved as if it were complete. Cometa used to break out of the read loop when the FC
stopped answering before the size it had announced, and still marked the file
`SHA-256 verified`; now it stops with «Descarga incompleta» and never writes a partial
`.bbl`.

### Correcciones

- **Descarga de la caja negra truncada.** Si la FC deja de devolver datos antes del
  tamaño que anuncia `DATAFLASH_SUMMARY`, la descarga falla con el total real y el
  fichero no se escribe en disco. Antes quedaba un `.bbl` parcial con el sello de
  verificado.
- Las rutas de ejemplo de los tests pasan a `C:\Users\Default\…`, para no llevar una
  ruta de perfil personal en el repo público.

### Dependencias

- Sin cambios.

## [0.11.0] — 2026-12-13

### Cometa for Windows

The USB bench now covers the whole checkup. Plug a Betaflight board in and Cometa reads
its state, sensors, attitude, arming flags, battery, flash usage, modes, features and
failsafe — and downloads the blackbox log with a SHA-256, without ever writing to the
flight controller. A guided axis test walks you through tilting the drone. The simulator
also gains a **Meteor75 Pro P1 / HD** profile with the real Betaflight 4.5 ACTUAL rates
(720/720/540 °/s), Angle at 60° and Acro, a fixed whoop camera with adjustable tilt and a
Practice page.

### Novedades

- **Banco USB completo (solo lectura).** Además de lo que ya mostraba, comprueba modos,
  features, puertos serie y failsafe contra el perfil del dron, avisa si el firmware está
  por detrás, reencuentra el puerto tras una reenumeración (primero por hash de serie y
  luego por VID:PID) y descarga la caja negra por MSP en bloques de 4 KiB con SHA-256 y
  troceo en registros. Nunca borra la flash, nunca entra en CLI y nunca escribe en el FC.
- **Test guiado de ejes.** Seis pasos que te piden inclinar y girar el dron y comprueban
  que cada eje responde con el signo correcto; detecta ejes invertidos o cruzados.
- **Perfil Meteor75 Pro P1 / HD en el simulador.** Tasas ACTUAL de Betaflight 4.5 tomadas
  del volcado del dron, Angle a 60° con ganancia 5 s⁻¹ y Acro, cámara fija sin cardán con
  inclinación y FOV ajustables. Se elige en **AJUSTES › Práctica**, junto con la calidad
  GPU; los cambios solo afectan a la sesión de práctica.
- **Volver al claro** tras un choque, y la ortofoto de la demo limpia de copas y sombras
  bajo los árboles 3D.
- **Guardián de coherencia de la documentación** (`docs_coherence.rs`): falla el CI si
  README, guías o web vuelven a prometer atajos o versiones que ya no existen.

### Dependencias

- Sin cambios.

## [0.10.0] — 2026-12-13

### Cometa for Windows

The demo now flies over real ground. The simulator's camera shows IGN's PNOA aerial
photo of a dehesa north of Madrid, where the demo drone now takes off: holm oaks, dirt
tracks and clearings instead of drawn fields. The photo ships inside cometa.exe and works
offline. The credit «PNOA · IGN / CNIG · CC BY 4.0 scne.es» stays on the video while the
simulator camera is on screen.

### Novedades

- **Suelo real en el vuelo simulado.** La cámara del simulador muestra la ortofoto PNOA
  del IGN en vez del paisaje dibujado, y el despegue de la demo pasa de la Puerta del Sol a
  un claro junto a un camino en una dehesa al norte de Madrid. La foto va dentro de
  cometa.exe (3,3 MB) en tres niveles de detalle: unos 520 m alrededor del despegue a
  23 cm por píxel, 1,6 km a 91 cm y 6,5 km a 3,6 m. Más allá, el terreno se funde con su
  color medio y la bruma. Encinas y caminos son reales, pero se ven planos, y al volar muy
  bajo un grano fino sustituye al detalle que la foto no tiene.
- La atribución «PNOA · IGN / CNIG · CC BY 4.0 scne.es» aparece abajo a la izquierda del
  vídeo mientras se ve la cámara del simulador. `scripts/build-demo-ortho.py` regenera las
  imágenes desde el servicio WMTS del IGN.

### Dependencias

- Sin cambios.

## [0.9.0] — 2026-12-13

### Cometa for Windows

The demo is now a flight you can fly. Take off with **Y**, fly with the sticks or the
keyboard and land with **B**: the simulated drone has inertia, wind and a draining battery,
moves on the minimap and the HUD, and its camera draws fields, roads and trees as it flies.
Cometa also works with any controller and with RC radios in joystick mode (EdgeTX,
Radiomaster): a wizard in **Mando** (F5) asks you to move each stick and press each control,
then saves the mapping for that controller.

### Novedades

- **Vuelo simulado en la demo.** Sin dron ni conexión: **Y** despega, los sticks (o
  WASD y las flechas; **T** despega y **L** aterriza en el teclado) mueven el dron, **B**
  aterriza, **Vista** mantenido 1 s fuerza el aterrizaje y **Menú** alterna SPORT. El
  simulador tiene inercia, viento con rachas y consumo de batería, y aplica las reglas de
  Ajustes: aterrizaje automático por batería (subir el gas lo cancela una vez), aterrizaje
  forzoso al 3 %, geocerca y techo de 120 m. **VOLVER A CASA** sube a 30 m (o a la altura
  de la geocerca, si es menor), vuelve al punto de despegue y aterriza; un stick a fondo
  la cancela. El minimapa y el HUD siguen al dron, y la cámara del
  simulador dibuja el campo en tiempo real. Los vídeos de bosque, fauna e incendio siguen
  en **Conexión › Modo demo** (**ORIGINAL** o **ELEGIR VÍDEO…**).
- **Cualquier mando o radio.** **Mando** (F5) lista los mandos conectados y permite elegir
  con cuál volar (**USAR ESTE**). Un mando desconocido o una radio se configuran con el
  asistente: mueves los sticks hasta los topes, marcas cada dirección y pulsas el botón o
  el interruptor de cada acción (despegar, aterrizar, aterrizar ya, sport, foto, vídeo y
  gimbal). Admite radios EdgeTX o Radiomaster en modo joystick por USB, también con el gas
  sin muelle: el centro queda a media carrera, y al conectar la radio Cometa no la usa
  hasta que ese gas se mueve, para no volar con un gas supuesto. El perfil se guarda por
  mando en `mandos.json` y **BORRAR PERFIL** recupera la asignación estándar. Con un dron
  conectado no se puede cambiar ni el perfil ni el mando activo, y el mando nuevo espera a
  que los sticks estén centrados.
- **Salir de la demo** desde **Conexión** y desde el menú lateral.

### Corregido

- Windows: descargar un modelo o un mapa ya no falla con «Acceso denegado» (error 13) al
  validar el archivo recién bajado. Una descarga interrumpida ya no bloquea las siguientes,
  y bajar otro tamaño de un modelo ya no cambia el que está en uso.
- La detección por CPU usa dos hilos y deja libres los núcleos del vídeo, la interfaz y los
  sticks. Un fallo de la GPU recarga el modelo, y parar la detección ya no congela la
  interfaz mientras se compila un modelo grande.
- Las grabaciones usan MP4 fragmentado: si se corta la batería o la app se cierra, lo
  grabado hasta ese momento se puede reproducir y aparece en la lista de vuelos.
- Si la ventana deja de dibujarse, el teclado deja de mover el dron a los 250 ms, y si la
  interfaz falla el motor envía sticks en neutro hasta cerrar.
- ELRS tolera esperas breves del puerto USB sin dar el enlace por perdido.
- Los ajustes se escriben en disco antes de sustituir el archivo, la carpeta de vuelos vuelve
  a la local si falta la tarjeta, y el exe sin consola lee bien la salida de `netsh` con
  tildes.
- Los avisos largos terminan en «Detalle en Registro» en vez de cortarse a media frase, un
  vídeo de demo 4K se reduce al ancho de la pantalla y, si la ventana no puede abrirse, el
  motivo queda en el registro.

### Dependencias

- Sin cambios.

## [0.8.0] — 2026-12-13

### Cometa for Windows

Cometa no longer ships or pre-installs vision models. The **Model store** (F2) downloads
each one only when you press it, from the latest revision its publisher has on Hugging
Face, checks the size and SHA-256 published for that file and, when its hash is not
already in the catalogue built into Cometa, runs it once on your computer before keeping
it. Choose between five YOLO26 sizes and see straight away whether a size is a good fit
for your device. Offline maps start in Spain and cover the world, a minimap shows the
drone, the pilot and the take-off point over full-screen video, and the last known drone
position is saved every second.

This release also includes the full-window menu, the editable HUD, the field demo and the
seven interface languages of the 0.7.0 preview, which was not published on its own.

### Novedades

- **Tienda de modelos sin modelos incluidos.** Cometa no trae ningún modelo. Al pulsar
  **Descargar**, consulta la última revisión publicada en Hugging Face, comprueba el tamaño
  y el SHA-256 que publica el repositorio para ese archivo. Si su hash no está ya en el
  catálogo incluido en Cometa, hace además una inferencia de prueba con ONNX Runtime antes
  de guardarlo. Si algo falla, se descarta y se conserva el modelo
  anterior. **Buscar actualización** repite la consulta y borra la revisión sustituida.
- **Cinco tamaños de YOLO26** (n 5 MB, s 38 MB, m 82 MB, l 100 MB, x 223 MB) y PlantVillage
  en FP32 o INT8. Al elegir un tamaño, Cometa calcula en segundo plano la memoria libre y
  los núcleos del equipo y muestra una recomendación: **Recomendado**, **Viable** o
  **Poca memoria libre · puedes probarlo**. Tras la descarga se mide la inferencia sobre
  la imagen de ejemplo.
- **Posición del piloto** en Ajustes › Seguridad: receptor GNSS USB con NMEA (detección
  automática de u-blox, Septentrio y NovAtel, o búsqueda en todos los puertos) con
  precisión RTK si el receptor la da, y la ubicación de Windows como alternativa opcional.
  Cometa no envía la posición a ningún sitio; la ubicación de Windows puede consultar el
  servicio de ubicación de Microsoft.
- **Minimapa** en el vídeo a pantalla completa (F8): dron, piloto, despegue, distancia y
  rumbo sobre los mapas descargados. Es un elemento más del HUD en F6 › Vídeo y no se graba
  en `hud.mp4`. Al perder el enlace marca la última posición y la franja de aviso indica
  distancia y dirección desde ti y desde el despegue.
- **Última posición del dron** cada segundo en `ultima-posicion.json` y en
  `posiciones-AAAA-MM-DD.csv` dentro de la carpeta de vuelos, para encontrarlo si se pierde.
  En la demo no se escribe.
- **Mapas sin conexión** en F4 › Mapa: el mapa abre en España, busca ciudades sin internet y
  descarga **España completa** (península, Baleares, Canarias, Ceuta y Melilla) o la **zona
  visible** en varios niveles de detalle. **Calcular tamaño** indica el espacio necesario
  antes de descargar. Datos de OpenStreetMap a través de Protomaps; vista general de
  Natural Earth incluida en el ejecutable.
- Traducciones revisadas al inglés, francés, alemán, ruso, catalán y chino simplificado,
  incluidas las pantallas nuevas.

### Corregido

- Los modelos YOLO26 de onnx-community (salida DETR con 300 consultas) se decodifican y
  ya no fallan con «Salida ONNX incompatible». Un mismo animal ya no aparece dos veces
  con dos clases distintas.
- El aviso de «Cometa ya está abierta» respeta el idioma elegido.

### Dependencias

- Nuevas: `pmtiles`, `fast-mvt`, `tiny-skia`, `fs2` y `sysinfo`. `flate2`, `tempfile` y
  `bytes` pasan a ser directas, la app usa `serde` y `serde_json` directamente y
  `serde_json` activa `float_roundtrip` para conservar exactas las coordenadas. El crate
  `windows` añade la característica `Devices_Geolocation`.
- `ab_glyph` escribe las etiquetas de las detecciones en el vídeo grabado y la característica
  `jpeg` del crate `image` lee las fotos de ejemplo de la tienda y las que analizas.

## [0.7.0] — Vista previa sin publicar, incluida en la 0.8.0

### Field preview

- Full-window menu and an optional full-screen video layout with a minimal HUD (F8).
- Offline forest, wildlife and fire footage (F9). Guide labels are separate from live ONNX results.
- A local model library (F2), verified downloads for YOLO26n RGB and a language selector.
- Separate HDMI capture and CRSF diagnostics. Physical validation with the P1 receiver and radio is pending.

### Novedades

- El menú ocupa la ventana completa. F8 amplía el vídeo y Esc recupera la vista anterior.
- F9 reproduce bosque, bisontes, humo y fuego sin conectar un dron. Los botones del vídeo permiten pausar y saltar de escena.
- F2 muestra qué modelos hay instalados, su integridad y el estado del motor de visión.
- El menú permite elegir español, inglés, francés, alemán, ruso, catalán y chino simplificado.
- En Windows se enumeran las capturadoras DirectShow. La radio arranca en SEGURO en cada conexión.
  Sigue pendiente la prueba física de la cadena de vídeo y control BETAFPV.

## [0.6.0] — 2026-12-12

### Cometa for Windows

The new flight deck keeps warnings visible while you use the menu. Search all six settings categories, filter logs by time or message, and compare charts along a shared Replay timeline.

To upgrade from 0.5.0, open **Ajustes › Actualizaciones**. In 0.6.0, updates and diagnostics are under **Ajustes › Sistema**. Keep your existing FFmpeg 9.1 DLLs.

### Interfaz

- Nueva pantalla de inicio con conexión automática y acceso a los demás enlaces.
- Cabina en negro y grafito con controles táctiles, unidades junto a cada cifra
  y avisos visibles al abrir el menú. La barra identifica la demo como DEMO
  y las conexiones CRSF como ELRS.
- Navegación con F1…F7 y seis categorías en Ajustes. La búsqueda funciona
  entre categorías e ignora las tildes. Las novedades están en Ajustes › Sistema.
- Registro permite buscar por hora o mensaje y combinarlo con el nivel mínimo.
  Replay muestra duración, muestras y un cursor de tiempo común a las gráficas.
- Mando refleja cómo asigna los sticks cada enlace. El Asistente distingue
  entre Ollama local y los proveedores externos antes de elegir modelo.

### Corregido

- La demo de Visión identifica las detecciones simuladas como animales
  cuando el modo elegido incluye esa categoría.
- Arranque sin conexión en compilaciones de depuración y recortes de los
  botones de recuperación en la ventana de 960 × 600.
- Los textos largos de conexión y prevuelo se desplazan sin mover las
  acciones de recuperación ni los botones de aterrizaje.
- Los avisos de GPS muestran el tiempo configurado. El aviso por falta de
  mando ya indica el requisito de XInput.
- ELRS muestra la telemetría y el estado de SEGURO fijado al conectar,
  sin proponer una recuperación por Wi-Fi. Se identifica como **Gas mínimo**
  la acción de la tecla L en ese enlace.
- La búsqueda de puertos y capturadoras se ejecuta en segundo plano y
  conserva los resultados vacíos hasta que se pulse Buscar. Cuando hay varios
  puertos serie, Cometa espera a que elijas uno.

### Actualización desde la 0.5.0

Abre **Ajustes › Actualizaciones** con el dron desconectado. Se conserva la instalación de FFmpeg 9.1. La descarga incluye el ejecutable de Windows y su suma SHA-256. Las DLL y los modelos se instalan por separado.

## [0.5.0] — 2026-12-11

### Añadido
- **AJUSTES › Acerca de**: versión y commit, ruta del programa, qué librerías
  (ONNX Runtime, DirectML, FFmpeg) y modelos encuentra, carpetas de datos,
  enlace al repositorio y nota de privacidad.
- **Novedades de cada versión** y **licencias** (incluida la OFL de Geist),
  dentro de la app y sin conexión.
- **COPIAR DIAGNÓSTICO** en Acerca de: el diagnóstico sustituye la carpeta de
  usuario por `%USERPROFILE%` para poder pegarlo sin datos personales.
- AJUSTES › Actualizar muestra las notas de la versión nueva antes de
  instalarla y deja apagar la búsqueda al arrancar («Buscar al arrancar»).
- El botón MENÚ avisa con «NUEVA» cuando hay una versión disponible.

### Cambiado
- La demo (`--demo`) arranca sin SEGURO, como un vuelo de muestra.

## [0.4.1] — 2026-12-11

### Cambiado
- **Siempre arranca en SEGURO**: ningún mando llega al dron hasta que quites
  SEGURO a mano en esa sesión. Ya no se recuerda el estado del último cierre.
- **Vuelo sin GPS, solo para la sesión**: se confirma en cada despegue sin GPS
  y deja de guardarse. Desaparecen el interruptor de AJUSTES › Seguridad y el
  botón «SIN GPS: ACTIVAR» del HUD; DESPEGAR SIN GPS lleva a la confirmación.
- Betaflight y MAVLink aparecen como «próximamente» en CONEXIÓN: los drivers
  existen pero aún no se pueden conectar desde la app.

### Arreglado
- Con «Vuelo sin GPS» activo, DESPEGAR despegaba sin GPS **sin pedir
  confirmación**. Ahora siempre la pide.
- El botón Y del mando tampoco despega sin GPS: sin GPS solo se despega desde
  la pantalla, con su confirmación.
- El modo sin ventana (`--headless`) también arranca en SEGURO; `--dry` queda
  sin efecto.
- Un 403 de GitHub (límite de consultas) se explica en vez de mostrar el código.
- `crash.log` guarda la versión y la traza, y se aparta al pasar de 1 MB.

### Interno
- La release no se publica si fallan el formato, clippy o los tests en Windows.

## [0.4.0] — 2026-12-11

### Añadido
- **Actualizaciones desde la app**: AJUSTES › Actualizaciones busca la última
  release en GitHub al arrancar, descarga `cometa.exe`, comprueba su SHA-256 y
  lo cambia por el actual; REINICIAR AHORA abre la versión nueva. Bloqueado con
  el dron enlazado o en vuelo. Solo cambia el exe: DLL y modelo se quedan.
- **Releases automáticas**: al subir un tag `vX.Y.Z`, GitHub Actions compila el
  exe de Windows y lo publica con su `.sha256` (falla si el tag no coincide con
  la versión del workspace).
- **Drivers**: ELRS/CRSF por serie (400k/921k), Betaflight/MSP y MAVLink
  (ArduPilot/PX4 por UDP, SITL), tras el trait multi-driver. Sin verificar aún
  con hardware real.
- **CONEXIÓN con selector de marca** (DJI Neo, ELRS, Betaflight, MAVLink).
- **Vídeo externo** de un VRX por capturadora HDMI-USB, con HUD, detección y
  grabación encima.
- **VISIÓN** (antes FAUNA): varios modelos a la vez, `imgsz` por modelo y
  precarga al arrancar.
- **Demo con vídeo real** elegible desde AJUSTES (`COMETA_DEMO_VIDEO`).
- **Gimbal por la rueda** trasera derecha del mando.

### Cambiado
- Revisión completa de la UI: HUD anclado al rectángulo del vídeo y sin sticks
  duplicados, menú con un solo marco y columna compacta, ATERRIZAR YA entero a
  960×600, búsqueda de AJUSTES sin acentos, CONEXIÓN con la acción principal
  primero, REGISTRO/REPLAY/MANDO/VISIÓN/ASISTENTE más densos.
- Acento blanco absoluto y logo de cometa legible a 26 px.
- La versión del binario pasa a ser la de la release (era 0.1.0 por error).

### Arreglado
- La escalera de cabeceo ya no pisa la cinta de rumbo.
- En demo, el botón de armado muestra SEGURO/ARMADO en vez de «SIMULADO».
- Locks envenenados de la UI ya no tumban la app.
- `cargo test -p cometa-core --no-default-features` vuelve a compilar.

## [0.3.0] — 2026-12-08

### Añadido
- **Rebranding "Cometa"**: el nombre corto es Cometa a secas (sin RS). El paquete,
  el binario y la carpeta de datos `cometa-rs` se mantienen como alias de
  compatibilidad para no perder datos de campo ya guardados.
- **Arquitectura multi-drone**: nuevo trait `DroneDriver` en `crates/core/src/driver.rs`
  (capacidades opcionales: telemetría, sticks, comandos, vídeo, failsafes). El driver
  DJI Neo 1 (el único verificado en campo) vive ahora en `drivers/neo.rs`; los drivers
  Betaflight/MSP y MAVLink entran como stubs tipados para v0.3.1+.

## [0.2.0] — 2026-12-08

### Añadido
- **Gate de despegue por GPS (F1.9)**: exige ≥12 sats estables 10 s (configurable
  con steppers en AJUSTES; 6-11 avisa sin bloquear, <6 bloquea como siempre).
- **Perfiles de vuelo**: presets primer-vuelo/fauna/bosque + guardar como perfil
  custom (hasta 8) con aplicación en caliente.
- **Informe de vuelo**: `.md` automático al detener la sesión (duración, batería,
  alt/dist/vel máx, avistamientos, incidencias WARN+).
- **Banco de failsafes** (`--firefight`): 5 casos simulados contra el motor real,
  31 checks PASS/FAIL sin dron.
- **Decodificación por GPU**: D3D11VA en Windows con fallback automático a
  software; `--sw-decode` y `hw=d3d11va|sw` en el heartbeat para A/B en campo.
- **Datos en unidad extraíble**: REC/CSV/fotos/pcap/informes van a la primera
  unidad removible conectada con fallback local; override en ajustes.
- **REC HUD**: indicador ● parpadeante + cronómetro; tecla `R` alterna en caliente.
- **Navegación por teclado**: F1-F6 para las pestañas; ayuda contextual en la
  barra inferior; `R`/`K`/`H`/`M` sin ratón.
- **Backend BLE WinRT** en Windows: MTU real del GattSession (btleplug hardcodea
  20 y troceaba el frame de pairing — verificado en campo hasta vídeo).
  btleplug sigue en macOS/Linux.

### Corregido
- CCCD duplicado en Windows (0x80650080 al suscribir fff4).
- DRIVE_REMOVABLE (2, no 3) y raíz de unidad Windows tratada como sistema — los
  datos de vuelo ya van a la microSD.
- Colisión de mando por id bajo en sesión activa; chequeo de batería pisado en
  el merge del GPS gate.

## [0.1.0] — 2026-12-07

### Añadido
- Port completo de Cometa (ally-neo 1.7.2, Python) a Rust sin cambios funcionales.
- Motor de sesión con protocolo DUML/SWUDP/WLM 0x51 verificado byte a byte con
  capturas reales de un DJI Neo 1.
- UI egui/eframe con renderer glow, HUD de vuelo, 6 pestañas y replay de CSV.
- BLE QuickConnect GATT 0xFFF0 (btleplug), Wi-Fi oculto por netsh, mando
  XInput/gilrs.
- FAUNA: detección en vivo con ONNX (DirectML / CPU), avistamientos con foto +
  GPS + JSON y pestaña propia.
- HID de la Legion Go: aviso MANDO MUDO por interfaz de fabricante 0xFFA0.
- `cometa --usb`: credenciales Wi-Fi del dron por USB-C (DUML bulk, nusb).
- `cometa forest analizar`: análisis forestal offline (copas, NDVI/ExG,
  world files) verificado contra el original.

### Fuera de alcance (documentado)
- Instalador Inno Setup del original (el port es un `.exe` portable).
- Pipeline de DeepForest (Python): la entrada en Rust son predicciones JSON.
- Descarga de medios por HTTP: desactivada como en el original.
