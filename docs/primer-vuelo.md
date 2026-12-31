# Primer vuelo y seguridad

Lee esto antes de conectar un dron. Ensaya primero sin él: pulsa **F9**, o elige **Simulador** en **Conexión** y pulsa **Volar**. El simulador arranca sin seguro y sirve para ensayar el despegue, el aterrizaje, la geocerca, la batería y **Volver a casa**. No prueba el vídeo real ni cómo se comporta tu dron. Cómo se maneja la cabina está en [uso.md](uso.md).

## Qué está probado y qué no

- Solo el DJI Neo (primera generación) se ha usado con el dron real para vídeo y telemetría, y siempre en tierra.
- **No hay ningún vuelo libre validado con Cometa.** Ningún failsafe (lo que hacen Cometa o el dron cuando algo falla) se ha comprobado en el aire. Los descensos automáticos solo se han probado en simulación y en pruebas locales.
- **Aterrizar ya** no se ha probado en vuelo.
- ELRS/CRSF se probó en banco, sin hélices, el 2026-12-18. No está validado en vuelo.
- MAVLink solo se ha volado en simulación, con ArduCopter y PX4. Betaflight solo se revisa por USB, sin volar.
- Lo que se ha probado con cada equipo está en [DRIVERS.md](DRIVERS.md#estado-de-un-vistazo).

Si eso no te basta, usa la aplicación o el mando oficial del fabricante.

## Antes de volar

- Cumple la normativa de tu país y de tu zona: registro, categoría, zonas restringidas, altura máxima y seguro. Cometa no lo comprueba por ti.
- Vuela con el dron a la vista, lejos de personas, tráfico, edificios y cables.
- El piloto es el único responsable. Cometa se distribuye bajo GPL-3.0, **sin garantía** ([LICENSE](../LICENSE)).
- Ten a mano el mando o la aplicación del fabricante como plan B.
- El frenado, la estabilización y el retorno propio los hace el firmware del dron, no Cometa.
- DJI Neo enlazado a un mando **RC-N3**: Cometa no podrá conectarse. Desenlaza o apaga el mando y reinicia el dron.

## El seguro

Con el seguro puesto, **Cometa no manda las palancas al dron**: ves vídeo y telemetría, pero no pilotas. El primer botón de la izquierda de la cabina dice **Seguro** o **Mandos activos**; púlsalo para cambiar.

- Cada conexión arranca con el seguro puesto. No se recuerda entre sesiones. Solo el simulador arranca sin él.
- Con el seguro puesto, **Despegar** y **Volver a casa** se rechazan. **Aterrizar** y **Aterrizar ya** se aceptan si el dron informa de motores en marcha.
- Al quitarlo, deja las palancas centradas y los botones sueltos. Los mandos pasan tras 0,25 s en neutro. Lo mismo ocurre cuando el mando se reconecta.
- Ponerlo en vuelo pide confirmación. Un aterrizaje en curso continúa.
- El seguro no detiene los descensos automáticos.
- Con ELRS no hay botón de seguro: se usa **Activar control** y **Desarmar** (más abajo).

## Lista antes de despegar

Con el dron en el suelo y el seguro puesto:

1. Baterías del dron y del mando cargadas. Hélices en buen estado.
2. Zona abierta, sin gente y permitida.
3. Revisa **Ajustes › Seguridad**: satélites, geocerca y batería. Para empezar, aplica el perfil **Primer vuelo** en **Ajustes › Vuelo**: velocidad máxima 35 %, aterrizaje al 20 % de batería y geocerca de 30 m de alto y 30 m de lejos, con descenso al salirse.
4. Vídeo en directo y telemetría reciente (arriba a la derecha, **Enlace**).
5. **GPS** con los satélites pedidos y punto de casa fijado. Sin punto de casa no hay vuelta.
6. Batería con margen sobre el límite de aterrizaje.
7. El mando o el teclado responden: mira las dos cruces de abajo a la izquierda. La fuente (**Mando** o **Teclado**) se elige en la cabina, solo en tierra y con el seguro puesto. Con **Teclado**, el mando no vuela ni sus botones despegan o aterrizan.
8. Repasa las teclas: **T** despega, **L** aterriza, **F** (mantener 1 s) es **Aterrizar ya**, **Inicio** vuelve a casa, **R** graba, **P** hace una foto, **K** recupera la imagen.

![Ajustes de seguridad con los límites de GPS, geocerca y batería](img/app/safety-es.webp)

## Despegar

Con el DJI Neo y MAVLink, **Despegar** exige: seguro quitado, mando o teclado elegido, mandos en neutro, datos del dron de hace 4 s como mucho, batería por encima del límite de aterrizaje y enlace no degradado. El botón apagado dice qué falta.

Con el DJI Neo exige además:

- punto de casa fijado;
- los satélites de **Satélites necesarios** (12 de fábrica; nunca menos de 6);
- GPS estable durante **GPS estable antes de despegar** (10 s de fábrica).

Si activas **No despegar con demasiado viento** en **Ajustes › Espacio aéreo** (apagado de fábrica, solo DJI Neo), un viento de 8 m/s o más con datos recientes bloquea el despegue.

**Con mando y GPS correcto no hay diálogo**: el botón **Despegar**, **T** o el botón **Y** del mando (DJI Neo) lanzan el despegue directamente. Con teclado, el diálogo te pide pulsar **T** para comprobar que responde. Suelta las teclas de vuelo antes de confirmar. Al aceptar se repiten las comprobaciones. **Esc** cancela.

### Despegar sin GPS

Si lo único que falta es el GPS o el punto de casa, el botón pasa a **Despegar sin GPS** y pide confirmación **en cada despegue**. El foco empieza en **Cancelar**. El botón **Y** no la acepta; con el mando hay que mover el foco con la cruceta y pulsar **A**.

- No habrá **Volver a casa**.
- La distancia máxima de la geocerca no protege.
- El permiso dura como mucho hasta cerrar Cometa. **Ajustes › Seguridad › Volver a exigir GPS** lo retira antes.

## Failsafes

Los límites se cambian en **Ajustes › Seguridad**. Estos son los del **DJI Neo**. Los descensos automáticos mantienen el **gas al mínimo**: no son una orden de aterrizaje del dron ni un retorno. Funcionan también con el seguro puesto si el dron informa de motores en marcha.

| Situación | Cuándo | Qué hace Cometa | De fábrica |
|---|---|---|---|
| Enlace sin datos | Más de 4 s | Palancas al centro y aviso «Sin datos desde hace N s». El dron aplica su propia maniobra, que no se puede comprobar | 4 s, fijo |
| Descenso por enlace | Más de 8 s con motores en marcha | Gas al mínimo | 8 s, fijo |
| Batería baja | En vuelo, igual o por debajo del límite | Aterriza solo. Avisa desde 15 puntos antes y con urgencia a 5. En el límite o por debajo no deja despegar | 12 % (de 5 a 40) |
| Geocerca | Altura o distancia por encima del límite | Avisa en la cabina y con un sonido, y dice cómo volver | 60 m y 60 m (altura 10 a 120, distancia 10 a 200) |
| **Bajar si se sale** | Con el interruptor puesto y un 20 % por encima del límite | Gas al mínimo. La distancia necesita GPS y punto de casa | Apagado. Los perfiles **Primer vuelo** y **Fauna** lo encienden |
| Mando desconectado | Al soltarse | Palancas al centro, aviso y vibración (puede no notarse). No pasa solo al teclado | Siempre |
| Dron mudo en tierra | Motores parados y 20 s sin datos | Cierra la sesión | 20 s, fijo |

Sobre los descensos:

- **Subir el gas los cancela** (sin el seguro puesto).
- Terminan tras 2 s con los motores parados. A los 15 s con los motores aún en marcha avisa **Descenso sin terminar** y sigue bajando.
- Si cancelas el de batería, vuelve a activarse cuando la carga cae 4 puntos más o llega al 6 %.

## Aterrizar y Aterrizar ya

**Aterrizar** (**L**, o **B** con el DJI Neo) baja el dron con el gas al mínimo.

**Aterrizar ya** es el último recurso. Se mantiene 1 s: el botón de la cabina, la tecla **F** o, con el DJI Neo, el botón **Vista** del mando. Si sueltas antes, no hace nada; si algo se abre encima, hay que empezar de nuevo. Envía la orden de aterrizaje forzado del dron y además baja el gas al mínimo. Solo actúa si el dron informa de motores en marcha, también con el seguro puesto. **No se ha probado en vuelo.**

En el visor (**F8**) siguen a mano el aterrizaje y **Aterrizar ya**. Con un diálogo abierto, los botones de vuelo no actúan, y con una página abierta tampoco los del mando: ciérralo con **Esc**.

## Volver a casa

Botón **Volver a casa** o tecla **Inicio** (en un Mac sin ella, **fn+←**), solo desde la cabina. Pide confirmación (**Volver y aterrizar**). No está disponible con el seguro puesto, sin enlace o sin punto de casa. No se ha probado en vuelo.

Cerrar o desconectar Cometa con el dron en vuelo también pide confirmación. **Esc** no cierra la aplicación.

## ELRS: armado y gas

Se vuela con mando. No hay despegue, aterrizaje ni vuelta automáticos, ni actúan la geocerca, el aterrizaje por batería o la comprobación de GPS.

**Comprobación sin radio en la Legion Go original con Windows.** Usa solo el mando integrado con la configuración estándar. Quita la batería del dron, desconecta la radio y abre **Ajustes › Mando › Comprobar › Probar alabeo** desde Inicio. Deja las palancas quietas 3 segundos. En modo 2 baja la izquierda del todo y suéltala sin tocar la derecha. Después sigue las indicaciones para soltar la derecha desde ambos lados y dejar que vuelva sola.

La [prueba de alabeo](uso.md#mando) avisa si el mando supera la zona muerta configurada en reposo, al bajar el gas o al rebotar al otro lado del centro. Si aparece un aviso, repite la prueba y aclara el origen antes de continuar. La prueba no aprende correcciones ni comprueba el enlace, el failsafe o la aptitud para volar.

**Antes de activar el control en ANGLE**, deja el dron quieto y nivelado. El lector estándar de la Legion añade una comprobación solo para nuevas solicitudes de armado si la controladora indica `STAB*` o `ANGL*`. Cometa exige al menos 8 observaciones de actitud durante 2 segundos o más, sin pausas superiores a 400 ms. Tanto el alabeo como el cabeceo deben estar a menos de 1° de la horizontal. En cada eje la diferencia entre el máximo y el mínimo no puede superar 0,5°.

Son límites conservadores de Cometa. Una lectura estable no verifica la horizontalidad física del plano de los motores. Si la inclinación llega a 1°, revisa el apoyo y el nivel en el [banco USB](banco-usb.md) sin hélices ni batería. Esta comprobación no corta el control activo ni vuelve a solicitar el armado automáticamente.

1. Gas abajo del todo, resto centrado y botones sueltos. Pulsa **Activar control** y confirma. Puede arrancar los motores.
2. Cuando la controladora confirme el armado, en modo Acro, Angle, Horizon o Air (solo Angle si activaste **Respuesta progresiva en ANGLE**), centra las dos palancas y pulsa **Iniciar subida**. El gas sigue al mínimo.
3. Palanca de gas arriba: sube hasta 20 puntos por segundo. Abajo: baja hasta 35. En el centro conserva el gas, **no la altura**.
4. En la Legion Go original con mando estándar y lector XInput, la bajada es progresiva incluso a fondo. Si sueltas antes de llegar al mínimo, se conserva el gas que queda. Si mantienes la palanca a fondo hasta cero, el gas se bloquea hasta que centres y pulses **Iniciar subida**. Con otros lectores, bajar a fondo sigue cortando de inmediato. El diálogo de activación identifica la bajada progresiva. El botón **Gas mínimo** (**L** o mantener **F**) solo actúa con la palanca ya abajo, lo demás centrado y sin botones pulsados. **El gas mínimo no desarma.**
5. **LB + RB durante 0,3 s desarma, también en vuelo: el dron cae.** El botón **Desarmar** pide confirmación.

**Desarma en cuanto aterrices.** Con AIRMODE la placa sigue corrigiendo con el gas al mínimo: los motores pueden empujar contra el suelo y gastar mucho. Si Cometa mide ahí 10 A o más en una batería 1S, rechaza el siguiente armado hasta que [revises los motores](uso.md#batería-consumo-y-temperatura).

**El gas no mide la altura.** En la Legion, mantener la palanca abajo a fondo puede llevar el gas del 35 % a cero en un segundo. El dron puede caer. Al soltar la palanca derecha en modo 2, ANGLE intenta nivelar el dron. No mantiene la posición y puede seguir desplazándose por inercia. **Respuesta progresiva en ANGLE** puede aumentar la respuesta cerca del tope de la palanca. No activa el autonivel.

Si se desvía solo, interrumpe las pruebas de vuelo. Con el dron desarmado y sin hélices, verifica en Betaflight los canales centrados de alabeo y cabeceo, el modo activo y la actitud en una superficie nivelada. Comprueba también el montaje de la controladora, los motores y las hélices antes de plantear otra prueba. No apliques compensación lateral sin medir el origen.

Si se pierde el mando, Cometa desarma sin preguntar: en vuelo, el dron cae. Si se pierde el enlace, avisa de que no llega telemetría: actúa el failsafe de tu receptor y controladora, que se configura en Betaflight. Si se cuelga Cometa entera con el dron armado, el corte tarda. Con los valores de fábrica de ExpressLRS 4 y Betaflight 4.5, el dron repite la última orden, gas incluido, algo más de 1 s. Después centra los ejes y baja el gas al mínimo, y a unos 2,5 s desarma y cae. Son tiempos sacados de su código, sin medir. Si solo se congela la ventana, el mando sigue llevando el dron y **LB + RB** desarma. Los botones **B**, **Y** y **Vista** del mando no hacen nada con ELRS ni con MAVLink.

## MAVLink: quién lleva el dron

ArduPilot y PX4 vuelan por su cuenta. Cometa les manda las palancas y las órdenes, y ellos deciden cómo cumplirlas. Configura en el autopiloto lo que debe hacer si pierde la señal.

- **Despegar** arranca los motores y, unos segundos después, sube a 2 m. **Aterrizar** lo cancela en cualquier momento. Un ArduPilot tiene que estar en **Loiter**: Cometa no cambia el modo de vuelo.
- Con **Mandos activos**, Cometa manda siempre las palancas, también con un menú abierto (al centro). En ArduPilot, las de tu emisora no actúan mientras tanto.
- **Poner el seguro en vuelo** suelta el dron: obedece a tu emisora o, si no hay, hace lo que tenga puesto para una pérdida de señal. De fábrica, vuelve a casa.
- **Aterrizar** centra las palancas. Suéltalas. Si después empujas una, en ArduPilot el dron se desplaza mientras baja y en PX4 deja de aterrizar.
- Si pierdes el enlace en vuelo, Cometa avisa y **Aterrizar** espera hasta 10 s a que vuelva.

Cómo ajustar cada autopiloto está en [DRIVERS.md](DRIVERS.md#mavlink-ardupilot--px4).

## Comprobar los failsafes sin dron

```
cometa.exe --firefight
```

Ejecuta 5 casos (enlace, batería, mando, vídeo y geocerca) contra el motor del DJI Neo, con batería al 12 % y geocerca de 60 m. Imprime PASS o FAIL y sale con código 0 si todo pasa, 1 si algo falla. **No es una prueba de vuelo**: no usa radio ni motores.

- Windows: la salida solo se ve redirigida, por ejemplo `Start-Process -FilePath .\cometa.exe -ArgumentList '--firefight' -Wait -RedirectStandardOutput salida.txt`.
- Mac: `/Applications/Cometa.app/Contents/MacOS/Cometa --firefight` (`~/Applications/` si la instalaste solo para tu usuario).

## Si algo va mal

1. Suelta las palancas y no pierdas de vista el dron.
2. **Aterrizar**. Si no responde, **Aterrizar ya**.
3. Si pierdes la pantalla o el enlace, usa el mando o la aplicación del fabricante.
4. Si el vídeo se para, pulsa **K**. Si no vuelve, no sigas a ciegas.
5. Al terminar, abre **Ajustes › Registro** y usa **Guardar** o **Enviar diagnóstico**. Revisa el texto antes de publicarlo.
