# Autopilot

[English](#english)

**Autopilot** incluye un planificador de interiores y cinco ejercicios en el simulador. Ninguno mueve un dron real: con un equipo conectado, solo observa. No necesitas dron, Internet ni modelos. Ábrelo desde la barra lateral o con **F10**.

![Autopilot con Sígueme elegido y el recorrido previsto sobre la foto del claro](img/app/autopilot-es.webp)

## Ensayar en interiores

En **Autopilot** (F10), elige **Vuelo en interiores** para diseñar una ruta en el Taller, el Loft, el Museo o el Garaje. Selecciona **Directa** o **Circuito**, elige un punto y toca el plano para moverlo. También puedes ajustar este, norte y altura con los controles. **Añadir** inserta un punto tras el seleccionado, hasta ocho. El plano destaca los obstáculos a la altura elegida.

Cada cambio recalcula el vuelo asistido desde H a 1,20 m de altura, en una copia independiente. Puedes ajustar la velocidad entre 0,50 y 1,60 m/s. La línea discontinua une los objetivos y la continua muestra la trayectoria calculada. El círculo señala el margen mínimo entre la envolvente del dron y los objetos, el suelo o el techo. El ensayo se corta al detectar un margen de 9 cm o menos o al llegar a 90 s. Modifica el punto anterior si necesitas subir antes de un obstáculo.

Con WebGL disponible, abre **Ensayo 3D** y pulsa **Margen mínimo** para pausar en ese instante. **Mapa** devuelve el plano. **Exteriores** abre los demás ejercicios. El cálculo no cambia el vuelo actual ni prepara una misión para un dron real.

## Qué hace cada ejercicio

| Ejercicio | Qué pasa | Dura |
|---|---|---|
| **Sígueme** | El dron sigue a un piloto virtual que camina por el claro. Conoce su posición: no reconoce personas | 45 s |
| **Vigilar** | El dron se queda quieto mirando un punto y un excursionista lo cruza a los 5 s. El cruce está programado: no prueba ningún detector | 45 s |
| **Buscar** | El dron recorre una zona en pasadas separadas 4 m. Se miden las pasadas, no lo que ve la cámara | hasta 45 s |
| **Órbita** | El dron da una vuelta a 4 m de altura alrededor de un punto virtual, sin dejar de mirarlo | de 16 a 27 s |
| **Practicar a mano** | Vuelas tú: quédate en el sitio, avanza 4 m al norte y vuelve, manteniendo cada posición 3 segundos | 60 s |

La duración de la órbita se mide desde el claro y en reposo. Si llegas en movimiento o a otra altura, el dron se estabiliza antes de contar la vuelta. Una pasada por el centro no cuenta como media vuelta.

## Preparar y empezar

Sin un equipo conectado, elige **El Encinar**, **Cobre**, **Alba** o **Salina** en el panel de preparación. El relieve, el recorrido del piloto y la vista de la cámara corresponden al escenario elegido. Cambiarlo reinicia el vuelo libre en la H.

En Cobre, Alba y Salina, amplía el ensayo y páusalo antes de una curva. Alterna entre sol, nubes, niebla y lluvia para comparar la visibilidad desde el mismo punto. La elección se limita al ensayo. En la esquina inferior izquierda, la flecha azul indica **hacia dónde sopla** el viento local, con el norte arriba. Una segunda flecha ↑ o ↓ indica la componente vertical cuando supera el umbral de visualización. Para cambiar el viento y recalcular la ruta vuelve a la preparación.

**Ensayo 3D** calcula el recorrido de Sígueme, Vigilar, Buscar u Órbita sobre una copia de la simulación. Puedes pausar, arrastrar la barra y alternar entre 1×, 2× y 0,5×. Puedes ampliar la cámara a toda la ventana. Si activas la pérdida de referencia en Sígueme, el ensayo también se interrumpe a los 12 s. Pulsa **Mapa** para volver al plan. El ensayo no inicia un vuelo ni controla un equipo. Una ruta terminada en la simulación no demuestra que sea viable en el mundo real.

1. Elige el ejercicio. El mapa enseña lo que se va a volar.
2. Pulsa **Preparar simulación**. Si no había simulador abierto, se abre.
3. En la cabina, deja teclas y palancas en reposo y pulsa **Iniciar simulación** (o **Intro**, o **A** en el mando). Con **Cancelar** no empieza.

Hace falta volar en el simulador con el perfil asistido y con su cámara. Si no, Autopilot lo dice y ofrece el botón que lo arregla: **Usar el perfil asistido**, **Volver a la cámara del simulador** o **Empezar de nuevo en el aire**.

El recorrido, el tiempo y los avisos salen de volar antes una copia del simulador, desde donde está el dron y con tu viento, el **Modo Sport**, la **Geocerca** y **Aterrizar con batería baja** como los tengas. Si algo de eso cambia, se calculan otra vez. Son una previsión del simulador, no de un dron real, y la maniobra puede variar un poco: el viento sigue soplando mientras decides cuándo empezar.

Al terminar un ejercicio, el dron y el piloto virtual se quedan donde estaban y el siguiente empieza desde ahí. Si desde ese punto la maniobra no puede llegar al final, el botón principal pasa a ser **Volver al claro**.

**Practicar a mano** empieza directamente con **Empezar a practicar** y vale cualquier perfil. La cabina te dice hacia dónde moverte. Puntúa hasta 100 y resta 5 por cada vez que te sales de una posición o chocas. Solo cuenta lo que vuelas tú: si el dron aterriza, se estrella, vuelve solo o vuelve al claro, el ejercicio acaba sin nota. **Última vez** guarda la nota mientras Cometa está abierto.

## Viento y retraso

Antes de preparar cualquiera de los cuatro ejercicios guiados, pulsa **Viento y retraso** en la cabecera. Cometa ensaya cuatro veces desde el mismo estado del simulador. Los resultados se calculan juntos. Cambia de comparación sin mover el dron virtual ni alterar los ajustes de tu partida.

En **Viento**, el círculo blanco representa la copia sin viento y el rombo azul, la copia con viento. En **Retraso**, los dos vuelos reciben las mismas rachas. El círculo blanco responde al momento. El rombo azul aplica cada movimiento de los mandos **150 o 400 ms después**. Hasta la primera respuesta, las palancas se mantienen en el centro. El reloj, la posición del objetivo y la observación siguen al día. Puedes comparar cuánto se abre la órbita o si el barrido termina a tiempo. El retraso solo se aplica a estos ensayos.

La gráfica mide la distancia horizontal entre las dos posiciones en cada instante. Arrastra el cursor o usa las flechas para ver ambas alturas. El primer botón **Máximo** salta al instante en que las dos copias están más separadas. El plano de la derecha tiene el norte arriba. Pulsa ese plano para ampliar la separación y vuelve a pulsar para ver el recorrido entero.

**Distancia al trazado sin viento** mide otra cosa. Para cada posición de la copia con viento, busca el punto más cercano del recorrido sin viento durante el intervalo común. Si una copia pasa por la misma recta medio segundo más tarde, puede haber separación entre las dos y ningún desvío. El segundo **Máximo** te lleva al mayor de esos desvíos.

Si una copia se detiene antes, las curvas solo abarcan el tiempo que comparten. La tabla resume cada intento completo, por eso las duraciones pueden diferir. El viento es sintético. Las cifras no pronostican qué hará un dron real.

## Ensayar una pérdida de referencia

En **Sígueme**, activa **Simular la pérdida de referencia a los 12 s** y prepara la simulación. Comprueba el aviso **Pérdida a los 12 s** antes de iniciar. El mapa previo y la comparación de viento siguen mostrando la maniobra sin este incidente.

Si el ejercicio llega a los 12 s, el simulador retira la referencia al piloto virtual. En **Repasar**, una pregunta ayuda a distinguir entre recuperar la referencia y reiniciar el seguimiento. Si tomas el mando antes, verás tu intervención y no se anotará una pérdida programada. **Repetir la maniobra** conserva la elección y vuelve a pedir confirmación.

## Laboratorio de incidentes

Aquí ves qué pasa cuando algo falla a mitad de una maniobra. Antes de preparar cualquiera de los cuatro ejercicios guiados, pulsa **Laboratorio de incidentes** en la cabecera. Dos copias del simulador salen del mismo punto y con el mismo reloj: la **Base** (círculo blanco) y el **Ensayo** (rombo azul). Solo cambia lo que falla en cada una. El dron virtual de la cabina no se mueve.

| Incidente | Qué hace | Qué eliges |
|---|---|---|
| **Racha de viento** | Empuja de golpe hacia donde sopla el viento. El control la nota un poco después | Cuándo empieza, cuánto dura y su fuerza, de 1 a 10 m/s |
| **Retraso de los mandos** | Cada orden llega tarde. Mientras tanto, el dron sigue con la última que recibió. Al acabar vale la más reciente | Cuándo empieza, cuánto dura y el retraso, de 50 a 1000 ms |
| **Pérdida de la referencia** | Solo en **Sígueme**. El ejercicio termina en ese instante y el dron frena. Recuperarla no lo reanuda | El instante |

1. Activa uno o varios incidentes y pulsa **Ensayar**. La primera base no tiene ninguno.
2. Mira qué ha cambiado y cómo acabó cada copia.
3. Si cambian varias cosas, pulsa **Aislar** junto a una de ellas. Cometa mantiene el ensayo completo y repite la comparación con una base que solo difiere en ese ajuste. Por ejemplo, al aislar el retraso, ambas copias sufren la misma racha y pierden la referencia a la vez. Solo una recibe las órdenes tarde. Pulsa **Comparar todos los cambios** para recuperar la base inicial. Los efectos pueden interactuar y no tienen por qué sumar el efecto conjunto.
4. También puedes pulsar **Usar como base**, cambiar una sola cosa y volver a ensayar.

La línea ámbar es la **Separación en el mismo instante**: lo lejos que están los dos drones a la vez. La azul discontinua es la **Distancia al trazado de la base**: lo que se aparta el ensayo del camino de la base, sin mirar el reloj. Un dron que va por el mismo camino con medio segundo de retraso tiene separación, pero no se ha salido.

Debajo, con la misma escala de tiempo, están los incidentes de cada copia y hasta dónde llegó cada una. Arrastra el cursor o usa las flechas; con **Mayús** saltan un segundo. **Qué pasó** ordena los incidentes, la mayor separación tras empezar cada uno y el final de cada copia: toca un momento para ir a él. Si el ejercicio acaba antes de un incidente, dice que no llegó a ocurrir. Tras perder la referencia, cuenta cuánto tardó el dron en quedarse quieto o si chocó al frenar.

La comparación termina al cesar la guía. Si la referencia se pierde, la simulación sigue hasta seis segundos para observar la frenada. **Qué pasó** indica cuánto duró cada racha o retraso durante ese tramo, aunque empezara después de perder la referencia. Para un ajuste que sobrepasa el segundo 45, el resumen muestra inicio + duración programada.

Si la separación horizontal supera los 10 cm, **Qué pasó** también permite saltar al momento en que vuelven a quedar a 10 cm o menos. Se cuenta desde el final de la última racha o demora que empezó durante el tramo común. Se exige al menos un segundo seguido dentro de ese margen y que se mantenga hasta el final del tramo. Si las dos copias no comparten un segundo entero tras el incidente, no hay medida de recuperación. Es un criterio de este ejercicio.

En **Órbita**, el contador empieza al entrar en el círculo. Si el dron retrocede, tiene que recuperar el ángulo perdido antes de completar el siguiente cuarto. La desviación se muestra como «—» hasta entrar. Si el dron se acerca al centro a menos de la mitad del radio elegido, el giro deja de contar. **Qué pasó** señala el primer cruce. Para completar la vuelta debe volver al arco que quedó pendiente. Los cuartos conservan su posición en el mapa.

**Repetir el ensayo** vuela lo mismo otra vez y comprueba que cada muestra es idéntica. Si entretanto cambian la maniobra, el viento, los ajustes o la posición del dron, lo avisa y vuelve a volar las dos copias desde ahí. Nunca compara vuelos que salen de sitios distintos. **Guardar** aparta hasta seis configuraciones mientras Cometa está abierto y no escribe nada en el disco.

La idea viene de PX4, que sabe [provocar fallos en simulación](https://docs.px4.io/main/en/debug/failure_injection), como cortar una señal o entregarla tarde, y cuyo simulador Gazebo Classic admite [rachas con hora de inicio y duración](https://docs.px4.io/main/en/sim_gazebo_classic/#change-wind-speed). Aquí todo es más simple. La racha empieza y acaba de golpe y siempre en la misma dirección, el retraso es fijo y la pérdida es inmediata. Las cifras sirven para comparar ensayos entre sí. No dicen qué hará un dron real.

## Interrumpir

- **Tomar el mando**, **Espacio** o cualquier orden de las palancas devuelven el control.
- **Perder la referencia** ensaya qué pasa si el dron deja de ver a quién sigue o el punto que mira.
- Abrir el menú o la Pausa, o que la ventana pierda el foco, detiene la maniobra.

Una maniobra detenida no se reanuda: prepara otra. **F9** sale del simulador.

## Repasar

Al terminar, pulsa **Repasar** en la cabina o **Repasar la última maniobra** en Autopilot. **F4** hace lo mismo al acabar y, durante la maniobra, la detiene y abre el repaso. Verás el recorrido sobre el mapa, las cifras (distancia al piloto, cuánto se movió o se desvió, o pasadas completas) y una lista de momentos, como **Cruce simulado**: tócalo para ir a ese instante. **Repetir la maniobra** prepara otra igual y, en Buscar, **Ajustar la zona** recupera la forma.

En **Buscar** y **Órbita**, la lista tiene cada pasada o cuarto de vuelta con el instante en que el dron entró. En el mapa y en la barra de tiempo, la que está en curso sale en azul y las completas, en verde; las que faltan, en el mapa, con guiones. Si la maniobra se cortó a mitad de una, esa queda como **Incompleto**.

La barra inferior reproduce la maniobra a 0,5×, 1×, 2× o 4×. **Momento anterior** y **Momento siguiente** saltan al principio o al final de cada pasada. El dron del mapa apunta hacia donde miraba en ese instante, que no siempre es hacia donde iba.

Pulsa **Cámara** para ver el ejercicio desde el dron virtual. Cometa vuelve a dibujar el escenario elegido con la posición y la orientación guardadas en cada muestra. El rombo señala la referencia cuando entra en el encuadre. Es una reconstrucción aproximada, sin grabar vídeo. Al cambiar entre **Mapa** y **Cámara** se conserva el instante del repaso. Si la escena está ocupada por la visión, la grabación o la emisión, puedes continuar en el mapa.

El recorrido se guarda solo en memoria. Se pierde al hacer otro ejercicio, borrarlo con **Borrar el recorrido**, reiniciar el simulador o salir de él. No crea un vuelo en **Vuelos**.

![Repaso de un ejercicio con el recorrido y la lista de momentos](img/app/review-es.webp)

## Dibujar la zona de búsqueda

Con **Buscar** elegido:

- Rectángulo: 6 × 12, 8 × 16 o 9 × 20 m, o ajusta **Ancho** (4 a 9 m) y **Largo** (8 a 20 m, de 4 en 4). También puedes arrastrar sus tiradores en el mapa.
- Otra forma: pulsa **Dibujar otra forma** y marca de tres a ocho vértices tocando el mapa. Con teclado: flechas, **Intro** para poner uno y Retroceso para quitar el último. Con mando: **A** coge la cuadrícula, la cruceta mueve, **A** pone un vértice y **B** sale. Termina con **Usar esta forma**.

Si los lados se cruzan, hay vértices repetidos o la zona es demasiado estrecha, lo dice y no deja usarla. Si la zona no se puede recorrer en 45 s, avisa de cuántas pasadas dará tiempo a hacer. La zona no se guarda en ningún mapa ni se envía a ningún equipo.

## Elegir la órbita

Con **Órbita** elegido, pon la **Distancia al centro** (3, 4 o 5 m) y el **Sentido de giro** visto desde arriba: **Horario** o **Antihorario**. El mapa enseña el círculo, las flechas y el centro, que queda delante del dron. No pasa de 5 m para no rozar la encina de la izquierda del claro. Si el dron está mucho más alto o más bajo, primero va a su altura sin moverse del sitio.

## Con un equipo conectado

La página pasa a **Solo observación**: muestra la imagen, si hay **Vídeo**, **GPS** y **Visión**, y las detecciones confirmadas. **Abrir Visión** lleva a [Visión](vision.md); si falta un modelo, **Elegir un modelo** abre el catálogo. Autopilot no envía órdenes: el control es tuyo. Para volver a ensayar, desconecta antes el equipo.

**Si se interrumpe el enlace en vuelo.** Si confirmas que quieres desconectar, reconectar o volver a emparejar cuando Cometa aún considera posible un vuelo, seguirá bloqueando el simulador, los ensayos de mapas y la simulación de Blackbox durante esta sesión. Cancelar otro intento o recibir un error no levanta el bloqueo. Para volver a practicar, Cometa necesita una desconexión normal con datos recientes del enlace anterior que indiquen que el dron está en tierra y con los motores parados. En ELRS exige el estado seguro y confirmación de desarmado de la controladora. Es una protección de la aplicación. La telemetría puede ser incompleta y no todos los enlaces identifican la aeronave de forma única. En el Neo, cambiar entre Bluetooth, Wi-Fi y UDP requiere que coincida el número de serie. Cometa usa los indicadores recientes de motores y vuelo que comprueba el controlador. Una lectura antigua no sirve.

Si hay varios cortes pendientes, Cometa comprueba cada uno por separado. Una lectura de tierra solo resuelve un corte. Si el mismo Neo se identifica de nuevo por su número de serie, basta una confirmación para ese dron. Si falta el identificador, cada corte queda pendiente por separado y requiere una lectura del mismo tipo de enlace.

Cometa conserva en memoria el identificador del enlace durante la conexión aunque MAVLink deje de mostrarlo al perder la señal. Un identificador de sistema puede repetirse en otro equipo. Si Cometa llegó a ver un estado de armado en ELRS, perder la radio no equivale a recibir un desarmado. Si apagas un Neo después de volar y la última lectura queda desactualizada antes de desconectar, las prácticas siguen bloqueadas aunque la pantalla hubiera mostrado los motores parados.

## English

**Autopilot** includes an indoor planner and five exercises in the simulator. None of them moves a real drone: with a device connected it only watches. You need no drone, internet or models. Open it from the sidebar or with **F10**.

![Autopilot with Follow me chosen and the planned path on the photo of the clearing](img/app/autopilot-en.webp)

## Indoor rehearsal

In **Autopilot** (F10), open **Indoor flight** to plan a route in the Workshop, Loft, Museum or Garage. Choose **Direct** or **Circuit**, select a point and tap the plan to move it. You can also adjust east, north and height with the sliders. **Add** inserts a point after the selected one, up to eight. The plan highlights obstacles at the selected height.

Each edit recalculates an assisted flight from H at 1.20 m in a separate simulator. Set speed from 0.50 to 1.60 m/s. The dashed line joins the targets. The solid line shows the simulated path. A circle marks the smallest gap between the drone hull and an object, the floor or the ceiling. The rehearsal stops at a measured gap of 9 cm or less or after 90 seconds. Raise the previous point to climb before an obstacle.

With WebGL, open **3D rehearsal** and press **Closest pass** to pause there. **Map** returns to the plan. **Outdoors** opens the other exercises. The calculation leaves the current flight untouched and cannot prepare a real mission.

## What each exercise does

| Exercise | What happens | Lasts |
|---|---|---|
| **Follow me** | The drone follows a virtual pilot walking through the clearing. It knows their position: it does not recognise people | 45 s |
| **Watch** | The drone holds still looking at a point and a hiker crosses it at 5 s. The crossing is scripted: it tests no detector | 45 s |
| **Search** | The drone covers an area in passes 4 m apart. Passes are measured, not what the camera sees | up to 45 s |
| **Orbit** | The drone flies once around a virtual point, 4 m up, always facing it | 16 to 27 s |
| **Practise by hand** | You fly: hold your place, move 4 m north and come back, holding each position for 3 seconds | 60 s |

Orbit times are measured from a hover in the clearing. If you arrive moving or at a different height, the drone settles before counting the turn. Passing through the centre does not count as a half turn.

## Prepare and start

With no aircraft connected, select **El Encinar**, **Cobre**, **Alba** or **Salina** during setup. The terrain, walker path and camera match the chosen field. Changing the field resets free flight at the H.

In Cobre, Alba and Salina, expand the rehearsal and pause before a bend. Switch between sun, clouds, fog and rain to compare visibility from the same point. This choice applies only to the rehearsal. The blue arrow at the bottom left points **downwind**, with north up. A second arrow ↑ or ↓ shows vertical flow when it reaches the display threshold. To change the wind and calculate a new route, return to setup.

**3D rehearsal** runs Follow, Watch, Search or Orbit on a copy of the simulation. Pause, scrub through the route or cycle through 1×, 2× and 0.5×. Expand the camera to fill the window. If you enable reference loss in Follow, the rehearsal stops at 12 seconds too. Choose **Map** to return to the plan. Rehearsal never starts a flight or controls a device. Completing a simulated route does not establish that it is safe to fly in the real world.

1. Choose the exercise. The map shows what will be flown.
2. Press **Prepare simulation**. If the simulator was not open, it opens.
3. In the cockpit, leave keys and sticks at rest and press **Start simulation** (or **Enter**, or **A** on the controller). **Cancel** does not start it.

You need to be flying in the simulator, with the assisted profile and its own camera. Otherwise Autopilot says so and offers the button that fixes it: **Use the assisted profile**, **Back to the simulator camera** or **Start again in the air**.

The path, the time and the warnings come from flying a copy of the simulator first, from where the drone is and with your own wind, **Sport mode**, **Geofence** and **Land on low battery**. If any of that changes, they are worked out again. They are a forecast of the simulator, not of a real drone, and the manoeuvre can differ a little: the wind keeps blowing while you decide when to start.

When an exercise ends, the drone and the virtual pilot stay where they were and the next one starts from there. If the manoeuvre cannot reach the end from that point, the main button becomes **Return to clearing**.

**Practise by hand** starts straight away with **Start practising** and works with any profile. The cockpit tells you which way to move. It scores up to 100 and takes off 5 each time you drift out of a position or hit something. Only your own flying counts: if the drone lands, crashes, comes back by itself or returns to the clearing, the exercise ends without a score. **Last time** keeps the score while Cometa is open.

## Wind and delay

Before preparing any of the four guided exercises, press **Wind and delay** in the header. Cometa runs four copies of the same initial simulator state. Switch between the results without advancing the exercise or changing your settings.

In **Wind**, the white circle marks the run without wind and the blue diamond marks the run with wind. In **Delay**, both runs have the same gusts. The white circle responds immediately. The blue diamond applies each stick movement **150 or 400 ms later**. Its sticks stay centred until the first response. The clock, target and observations remain current. Check how wide an orbit becomes or whether a sweep still finishes in time. The delay applies only to these rehearsals.

The graph shows the horizontal gap between the two positions at each instant. Drag the cursor or use the arrow keys to see both heights. The first **Maximum** button jumps to the widest gap at the same instant. On the overhead view, north is up. Press the view to zoom in on the gap and again to see the whole track.

**Distance to the calm path** measures how far the wind-affected position is from the nearest point of the calm track during the shared interval. An aircraft that follows the same line half a second later can show a gap at the same instant and zero distance from that line. The second **Maximum** button jumps to the largest such distance.

If one run stops earlier, the plots cover only the time they share. The table summarises each full run, so the durations can differ. The wind is synthetic. These numbers cannot predict the behaviour of a real aircraft.

## Rehearse a lost reference

Under **Follow me**, turn on **Simulate reference loss after 12 s** and prepare the exercise. Check for **Loss after 12 s** before starting. The preview map and wind comparison still show the manoeuvre without this interruption.

If the exercise reaches 12 s, the simulator removes the virtual pilot reference. A question in **Review** explains what happens if the reference returns. Taking over earlier records your intervention and leaves out the scheduled loss. **Fly it again** keeps your choice and asks for confirmation again.

## Incident lab

This shows what happens when something goes wrong halfway through a manoeuvre. Before preparing any of the four guided exercises, press **Incident lab** in the header. Two copies of the simulator start from the same point on the same clock: the **Baseline** (white circle) and the **Rehearsal** (blue diamond). All that differs is what goes wrong in each. The virtual drone in the cockpit does not move.

| Incident | What it does | What you choose |
|---|---|---|
| **Wind gust** | It pushes suddenly, the way the wind blows. The controller notices it a little later | When it starts, how long it lasts and its strength, from 1 to 10 m/s |
| **Control delay** | Every command arrives late. Meanwhile the drone goes on with the last one it received. When it ends, the latest one applies | When it starts, how long it lasts and the delay, from 50 to 1000 ms |
| **Loss of the reference** | Only in **Follow me**. The exercise ends at that moment and the drone brakes. Regaining it does not restart it | The moment |

1. Turn on one or more incidents and press **Rehearse**. The first baseline has none.
2. See what changed and how each copy ended.
3. If several things differ, press **Isolate** next to one of them. Cometa keeps the full trial and runs it against a baseline that differs in that setting alone. For example, isolate the delay so that both copies experience the same gust and lose the target at the same time. Only one receives late commands. Choose **Compare all changes** to restore the original baseline. The effects can interact and need not add up to the combined result.
4. You can also choose **Use as baseline**, change one thing and rehearse again.

The amber line is the **Gap at the same instant**: how far apart the two drones are at the same time. The dashed blue one is the **Distance to the baseline path**: how far the rehearsal strays from the way the baseline went, whatever the clock says. A drone that follows the same path half a second late has a gap, but has not strayed.

Below, on the same time scale, are the incidents of each copy and how far each one got. Drag the cursor or use the arrow keys; with **Shift** they jump one second. **Events** lists the incidents, the greatest gap after each one begins and the end of each copy, in order: press one to go to it. If the exercise ends before an incident, it says that it never happened. After losing the reference, it tells how long the drone took to stop, or whether it hit something while braking.

The comparison ends when guidance stops. When the reference is lost, the simulation continues for up to six seconds to observe braking. **Events** reports how long each gust or delay affected braking, even when it started after the loss. For a setting that extends past the 45 second mark, the summary shows start + planned duration.

If the horizontal separation exceeds 10 cm, the event list also lets you jump to the point where it returns to 10 cm or less. The timer starts when the last gust or delay that began in the shared interval ends. Both runs must remain within that margin for at least one full second and through the end of their common interval. There is no recovery measurement if they share less than one second after the disturbance. This threshold is specific to the exercise.

In **Orbit**, progress starts on entering the circle. An aircraft that drifts backwards has to regain the lost angle before completing its next quarter. Deviation reads “—” until entry. When the drone comes within half the selected radius of the centre, turning stops counting. **Events** marks the first crossing. The drone must rejoin the missed arc to complete the lap. The quarter markers stay fixed on the map.

**Repeat the rehearsal** flies the same thing again and checks that every sample is identical. If the manoeuvre, the wind, the settings or the position of the drone have changed meanwhile, it says so and flies both copies again from there. It never compares flights that start from different places. **Save** puts aside up to six setups while Cometa is open and writes nothing to disk.

The idea comes from PX4, which can [cause failures in simulation](https://docs.px4.io/main/en/debug/failure_injection), such as cutting a signal or delivering it late, and whose Gazebo Classic simulator takes [gusts with a start time and a duration](https://docs.px4.io/main/en/sim_gazebo_classic/#change-wind-speed). Everything is simpler here. The gust starts and ends abruptly and always in the same direction, the delay is constant and the loss is immediate. The figures are for comparing rehearsals with each other. They do not tell what a real drone will do.

## Interrupt

- **Take control**, **Space** or any stick input give you back control.
- **Lose the reference** rehearses what happens if the drone loses whoever it follows or the point it faces.
- Opening the menu or Pause, or the window losing focus, stops the manoeuvre.

A stopped manoeuvre does not resume: prepare another. **F9** leaves the simulator.

## Review

When it ends, press **Review** in the cockpit or **Review the last manoeuvre** in Autopilot. **F4** does the same once it ends and, during the manoeuvre, stops it and opens the review. You see the path on the map, the figures (distance to the pilot, how far it moved or strayed, or complete passes) and a list of moments, such as **Simulated crossing**: press one to jump to it. **Fly it again** prepares the same one and, in Search, **Adjust the area** brings the shape back.

In **Search** and **Orbit**, the list has every pass or quarter turn with the instant the drone entered it. On the map and on the time bar, the one in progress is blue and the completed ones are green; those still to come are dashed on the map. If the manoeuvre was cut short in the middle of one, that one is marked **Incomplete**.

The bar below plays the manoeuvre at 0.5×, 1×, 2× or 4×. **Previous moment** and **Next moment** jump to the start or the end of each pass. The drone on the map points where it was facing at that instant, which is not always where it was going.

Select **Camera** for the virtual aircraft's view. Cometa draws the selected field again using the position and orientation recorded at each sample. A diamond marks the reference when it comes into view. This is an approximate reconstruction. It records no video. Changing between **Map** and **Camera** keeps your place in the replay. If vision, recording or streaming needs the scene, you can continue on the map.

The path is kept in memory only. It is lost when you fly another exercise, delete it with **Delete the recorded path**, restart the simulator or leave it. It creates no flight in **Flights**.

![Review of an exercise with the path and the list of moments](img/app/review-en.webp)

## Draw the search area

With **Search** chosen:

- Rectangle: 6 × 12, 8 × 16 or 9 × 20 m, or set **Width** (4 to 9 m) and **Length** (8 to 20 m, in steps of 4). You can also drag its handles on the map.
- Another shape: press **Draw another shape** and set three to eight corners by tapping the map. With the keyboard: arrows, **Enter** to add one and Backspace to remove the last. With the controller: **A** takes hold of the grid, the D-pad moves, **A** adds a corner and **B** leaves. Finish with **Use this shape**.

If sides cross, corners repeat or the area is too narrow, it says so and will not use it. If the area cannot be covered in 45 s, it warns how many passes there is time for. The area is not saved on any map or sent to any device.

## Choose the orbit

With **Orbit** chosen, set the **Distance to the centre** (3, 4 or 5 m) and the **Direction of turn** seen from above: **Clockwise** or **Anticlockwise**. The map shows the circle, the arrows and the centre, which is ahead of the drone. It stops at 5 m so as not to brush the oak on the left of the clearing. If the drone is much higher or lower, it first goes to its height without leaving the spot.

## With a device connected

The page turns to **Observation only**: it shows the picture, whether there is video, GPS and vision, and the confirmed detections. **Open Vision** goes to [Vision](vision.md); if a model is missing, **Choose a model** opens the catalogue. Autopilot sends no commands: control is yours. To rehearse again, disconnect the device first.

**After an in-flight interruption.** If you confirm a disconnect, reconnect or new pairing while Cometa still considers a flight possible, the simulator, map rehearsals and Blackbox simulations stay locked in this session. Cancelling a retry or getting an error does not unlock them. Cometa needs a normal disconnect with fresh data from the previous link showing the aircraft on the ground with its motors stopped. ELRS requires safe mode and confirmation from the flight controller that it is disarmed. This is an application guard. Telemetry may be incomplete and some links cannot identify an aircraft uniquely. For a Neo, changing between Bluetooth, Wi-Fi and UDP requires a matching serial number. Cometa checks the same recent motor and in-air flags as the driver. A stale reading is insufficient.

Cometa tracks outstanding interruptions separately. One ground report can clear only one interruption. If the same Neo returns with the same serial number, one confirmation is enough for that aircraft. Without an identifier, each interruption stays pending separately and requires a report over the original type of link.

Cometa remembers the identifier seen before signal loss even if MAVLink stops displaying it. System identifiers can be reused by other devices. If Cometa saw the flight controller armed over ELRS, losing the radio cannot confirm disarming. If you switch off a Neo after a flight and its last reading expires before you disconnect, practice stays locked even if the screen previously showed the motors stopped.
