# Guía de uso de la interfaz

Esta guía muestra la interfaz en desarrollo. En la versión 0.5.0 publicada, los ajustes están en una sola página. Consulta también las guías de [instalación](instalar.md) y [primer vuelo](primer-vuelo.md).

Cometa arranca en **SEGURO** y espera a que lo armes en cada sesión. La excepción es `--demo`, que simula una sesión sin dron.

## Anatomía de la pantalla

### Inicio

**Conectar** inicia el enlace automático por Bluetooth y Wi-Fi. Para elegir otro enlace o configurar la conexión manual, pulsa **Otros enlaces** o **F1**. Consulta los [drones probados y el estado de cada integración](COMPATIBILITY.md).

![Inicio de Cometa con las opciones Conectar y Otros enlaces](img/inicio.jpg)

### Barra superior

- Junto al nombre aparece el tipo de sesión. **DEMO** identifica la simulación.
- Pulsa el estado del enlace para abrir **Conexión**. A continuación verás el tiempo de vuelo y los satélites.
- Pulsa el modo de vuelo o usa **Tab** para alternar entre **NORMAL** y **SPORT**.
- El estado de control indica **SEGURO**, **ARMADO**, **SIN ENLACE** o **SIMULADO**. La batería muestra el porcentaje y, si hay espacio, el voltaje.
- **Registro** (F3) muestra el recuento de errores nuevos. El primer error nuevo abre el registro.
- **Menú** (M) abre y cierra las pestañas. Cuando aparece **Novedad**, púlsalo para ver la actualización en **Ajustes › Sistema**.

Por debajo de 1160 px de ancho, la barra compacta los indicadores. Esta captura usa telemetría simulada y un paisaje generado con IA.

![Cabina en modo demo con controles laterales, horizonte, rumbo y telemetría](img/hud.jpg)

### Raíl izquierdo: VUELO

En el enlace Wi-Fi verás estos controles de arriba abajo.

| Control | Qué hace |
|---|---|
| **SEGURO / ARMADO** | Alterna el modo solo vídeo. Subtítulos: «toca para armar», «mandos activos», «sin enlace», «simulado». |
| **DESPEGAR** (Y · T) | Despega. Mientras vuelas se sustituye por el panel verde «En vuelo». |
| **VOLVER A CASA** (RTH) | Solo con botón en pantalla, sin tecla ni botón de mando. Pide confirmación («VOLVER Y ATERRIZAR»). |
| **Visión** | Activa o desactiva la detección e indica si está simulada, falta un motor o hay modelos activos. |
| **ATERRIZAR** (B · L) | Descenso con el acelerador al mínimo. |
| **ATERRIZAR YA** (MANTENER 1 s) | Aterrizaje forzado. Solo está activo con los motores en marcha. |

Con poco espacio se ocultan algunos subtítulos. Si un mensaje de prevuelo ocupa varias líneas, desplaza la parte superior del raíl. Los dos botones de aterrizaje permanecen fijos abajo.

**DESPEGAR** se niega si no hay enlace, si SEGURO está puesto, o mientras el mando espera neutro («CENTRA STICKS Y SUELTA BOTONES durante 0,25 s»). También se niega con la batería en o por debajo del umbral de aterrizaje automático, con el enlace degradado y sin mando XInput conectado (el teclado mueve los sticks, pero no permite despegar). Si lo único que falta es el GPS o el punto de casa, pide confirmación («¿DESPEGAR SIN GPS?»); esa confirmación vale solo para la sesión y no se guarda. El botón Y del mando **nunca** despega sin GPS: ahí hay que usar la pantalla.

**VOLVER A CASA** se niega con SEGURO puesto, sin enlace o sin punto de casa.

**ATERRIZAR YA** se dispara de tres formas, todas manteniendo 1 s: el botón en pantalla, la tecla F o el botón Vista del mando. Un anillo de progreso marca el avance; si sueltas el botón antes, aparece «Mantén ATERRIZAR YA 1 s · no probado en vuelo»; con la tecla F, «Mantén F 1 s para aterrizar ya»; con Vista no hay aviso en pantalla. Ni el aterrizaje forzado ni el descenso automático tienen validación en vuelo real (ver [primer-vuelo.md](primer-vuelo.md)).

### Raíl derecho: CÁMARA

Los controles disponibles dependen del enlace activo.

- **FOTO** (A · P).
- **Grabar** (X · R). Durante la grabación cambia a **Parar** y muestra el tiempo transcurrido.
- **GIMBAL +N°**: deslizador entre -90° y +10°, y botones **0°** y **−90°**; con el dron en tierra el gimbal no se mueve.

### Telemetría inferior

Junto al indicador de los sticks aparecen altitud, velocidad, velocidad vertical, distancia, rumbo y GPS. Una raya indica que falta la lectura. El punto cardinal se muestra junto a **RUMBO** y **GPS · HOME** indica que hay un punto de origen fijado.

### HUD sobre el vídeo

- Chip superior con `{alto}p · salud del enlace`, y un chip de estado: ATERRIZANDO, ATERR. FORZADO, VOLVIENDO o DESPEGANDO.
- Chip **REC mm:ss** parpadeante mientras grabas.
- Indicador ámbar **VISIÓN · {modelo}** al activar la detección. En simulación dice **VISIÓN · DEMO**.
- Cinta de rumbo y horizonte artificial.
- Alertas de vuelo (batería, enlace, necesidad de neutro, rechazo de despegue), que se repintan incluso con el menú abierto.
- Si el vídeo se detiene más de 1,5 s, una banda roja dice «Vídeo detenido · pulsa K para recuperarlo».

La tecla **H** y el interruptor «HUD sobre el vídeo» ocultan **solo** la cinta de rumbo y el horizonte. Los chips de REC, VISIÓN y enlace, y las alertas, siguen visibles.

## El menú

Se abre con **M** o con el botón MENÚ, o directamente en una pestaña con F1…F7. Las pestañas se agrupan en tres bloques:

| Grupo | Pestaña | Tecla |
|---|---|---|
| OPERAR | Conexión | F1 |
| OPERAR | Visión | F2 |
| REVISAR | Registro | F3 |
| REVISAR | Replay | F4 |
| SISTEMA | Mando | F5 |
| SISTEMA | Ajustes | F6 |
| SISTEMA | Asistente | F7 |

La cabecera y **Cerrar** permanecen visibles mientras desplazas el contenido. Con el mando, usa la cruceta hacia arriba o abajo para cambiar de pestaña y hacia la izquierda para cerrar el menú.

### Conexión (F1)

![Pestaña Conexión](img/conexion.jpg)

El selector distingue cuatro enlaces. En la demo verás una lista de comprobación simulada. Para establecer una conexión física, arranca Cometa sin `--demo`.

- **DJI Neo (Wi-Fi)**: la única verificada en campo. Botón principal **CONECTAR POR BLUETOOTH**, más DESCONECTAR, REEMPAREJAR y una lista de comprobación. Un bloque plegado «Conexión manual (Wi-Fi)» ofrece SSID y CLAVE y los botones **WI-FI + UDP** y **SOLO UDP**.
- **ELRS (CRSF)**: **CONECTAR ELRS** sobre un puerto serie (baudios 400k o 921k, canal de armado CH5 a CH8), más la sección de capturadora HDMI. Está implementado pero no se ha probado con hardware real. Solo envía sticks y telemetría: no despega ni aterriza (se arma con el canal AUX), no tiene vídeo propio, RTH ni REC.
- **Betaflight** y **MAVLink**: marcados «En desarrollo». Los drivers existen en el código, pero no se pueden conectar desde la aplicación.

En **Ajustes › Enlaces** y en la ficha ELRS, Cometa busca puertos y capturadoras en segundo plano. Si hay varios puertos, selecciona el del módulo. Pulsa **Buscar** para actualizar la lista después de conectar un dispositivo.

Durante una sesión ELRS, la cabina muestra el estado de **SEGURO** fijado al conectar y ofrece acceso al vídeo externo por HDMI. **Gas mínimo** (L) mantiene el gas al mínimo hasta cerrar la sesión. Este enlace carece de aterrizaje automático. Consulta los [límites de ELRS](DRIVERS.md#elrs--crsf).

### Visión (F2)

![Selección de modos y motores de Visión](img/vision-ajustes.jpg)

Detección en directo sobre el vídeo. **Experimental y apagada por defecto**; informa, nunca toca el vuelo. Al activarla desde esta pestaña sale el aviso «YOLO experimental: revisa cada aviso».

- Interruptor **Activar detección**.
- Elección del modo (Vigilancia, Censo, Incendio) y de los motores. Se pueden marcar varios a la vez.
- Vibración del mando al avistar (activada por defecto).
- **MARCAR AVISTAMIENTO**: guarda una foto del fotograma con las cajas y el GPS si lo hay.
- «Avanzado · umbral»: confianza mínima (0,25 por defecto, de 0,05 a 0,95).

La release no incluye modelos ni las DLL de ONNX Runtime y DirectML: las DLL van junto al ejecutable; los modelos, en `models\` junto al ejecutable (o en `COMETA_MODELS_DIR`). Detalle en [vision.md](vision.md) y [MODELO-REGISTRO.md](MODELO-REGISTRO.md). Si algo falta, el chip indica «no disponible» con el motivo y el resto de la aplicación sigue funcionando.

### Registro (F3)

![Pestaña Registro](img/registro.jpg)

Selecciona el nivel mínimo y escribe una hora o parte del mensaje para acotar la lista. **Avisos** incluye también los errores. **Restablecer** borra la búsqueda y devuelve el filtro a **Todos**.

**Copiar** y **Guardar** incluyen el diagnóstico completo aunque hayas filtrado la vista. Revisa su contenido antes de compartirlo.

- **COPIAR**: al portapapeles.
- **GUARDAR**: un `.txt` de diagnóstico.
- **CARPETA**: abre la carpeta de configuración.
- **LIMPIAR**: vacía solo la vista.

### Replay (F4)

![Pestaña Replay](img/replay.jpg)

Visor de la telemetría de un vuelo. **No reproduce vídeo** ni dibuja la ruta en un mapa.

- **Abrir CSV…** muestra la duración, el número de muestras y las gráficas de altitud, batería y antigüedad de los datos del enlace. Mueve el cursor por una gráfica para comparar el mismo instante en las demás. La captura usa 80 segundos de telemetría simulada.
- **Vuelos guardados**: lista de la carpeta de vuelos (hasta 40). Los CSV tienen botón **VER**; los MP4 solo se listan. **ABRIR CARPETA** abre el explorador.
- **Avistamientos de la sesión**: una línea por avistamiento (`#NNN · hora · conf 0.xx · lat, lon (o sin GPS) · origen`). Es una lista de texto, sin miniaturas.

Para registrar el próximo vuelo, activa **Telemetría CSV** en **Ajustes › Vídeo**. Cuando la lista está vacía, **Configurar CSV** te lleva a esa categoría.

### Mando (F5)

![Diagnóstico del mando y asignación de los controles](img/mando.jpg)

La asignación refleja el modo elegido y el enlace activo. En modo 1, el enlace Wi-Fi intercambia ambos sticks y CRSF intercambia los ejes verticales.

Muestra «Mando conectado · XInput N» o «Sin mando», un bloque plegable de diagnóstico y la asignación de botones. Recuerda que en SEGURO los sticks no se envían. Avisa de que los botones traseros de la Legion Go (Y1 a Y3, M2, M3) y la rueda no llegan por XInput. En Windows avisa «MANDO MUDO» si los sticks se mueven por HID pero XInput llega a cero, y si Steam está abierto muestra un recuadro con **CERRAR STEAM**. Legion Space no se detecta.

### Ajustes (F6)

![Pestaña Ajustes](img/ajustes.jpg)

**Buscar en todos los ajustes** acepta varias palabras en cualquier orden e ignora las tildes. Por ejemplo, `version diagnostico` encuentra **Acerca de**. Pulsa **Limpiar** para volver a la categoría anterior o elige otra para ir directamente a ella.

| Categoría | Contenido |
|---|---|
| **Vuelo** | Perfiles, ganancia, expo, zona muerta, modo de sticks e inversión de ejes |
| **Seguridad** | Batería, geocerca, GPS y modo seguro |
| **Vídeo** | HUD, grabación, telemetría CSV y fuente de vídeo si se inició con `--demo` |
| **Enlaces** | Puerto serie ELRS/CRSF y capturadora HDMI |
| **Sistema** | Actualizaciones, Acerca de, diagnóstico, novedades y licencias |
| **Atajos** | Teclado, cruceta y controles de sesión para salir o abrir la carpeta de registros |

Valores por defecto de **Seguridad** (los rangos son los que admite el menú):

| Ajuste | Por defecto | Rango |
|---|---|---|
| Batería: aterrizaje automático | 12 % | 5 a 40 % |
| Geocerca, altura | 60 m | 10 a 120 m |
| Geocerca, distancia | 60 m | 10 a 200 m |
| Despegue GPS, satélites | 12 | 0 a 20 (con menos de 6 satélites nunca se despega, valga lo que valga este ajuste) |
| Despegue GPS, estabilidad | 10 s | 0 a 120 s |
| Descender fuera de la geocerca | desactivado | |
| Modo seguro (solo vídeo) | activado al arrancar (salvo en `--demo`) | |

La geocerca solo **registra** el aviso salvo que actives «Descender fuera de la geocerca»; entonces inicia el descenso al superar el 120 % del límite.

**Vídeo y grabación** agrupa los interruptores HUD, «Vídeo a toda la pantalla», «Render rápido», «Registro de red (pcap)», «Grabar vídeo HEVC» (R o botón X) y «Telemetría CSV» (5 registros por segundo, alimenta el Replay).

**Actualizaciones** ofrece **BUSCAR**, **ACTUALIZAR A vX** (solo Windows) y **REINICIAR AHORA**. Se bloquea mientras haya enlace con el dron o pueda estar volando. Solo se sustituye el ejecutable, no las DLL ni los modelos. El interruptor «Buscar al arrancar» está activo por defecto (GitHub ve tu IP; no se busca en `--demo`).

**Acerca de** muestra versión y entorno, y ofrece **COPIAR DIAGNÓSTICO**, **CARPETA DE DATOS**, las novedades de cada versión y las licencias, todo sin conexión.

### Asistente (F7)

![Selección de proveedor local y servicios externos del Asistente](img/asistente.jpg)

Chat de texto, «copiloto de sesión: informa, nunca vuela». **No tiene herramientas y no puede actuar sobre el vuelo.**

- Proveedores: OpenAI, Anthropic, Ollama (local, sin clave), QDivZero y NaN builders. Hasta que configures uno, la pestaña muestra el formulario de configuración. El modelo se elige de la lista que devuelve el proveedor (botón RECARGAR) o se escribe a mano; no hay modelo por defecto.
- **No es privado por defecto.** Solo Ollama (`localhost`) mantiene los datos en tu equipo. Con cualquier otro proveedor se envía a un tercero la telemetría (posición redondeada a unos 100 m), las primeras 40 líneas del último informe `informe-*.md` (incluye las incidencias del registro) y los diez últimos avistamientos con hora, confianza y GPS aproximado a 3 decimales.
- La clave se guarda en texto plano en `keys/<proveedor>.key` dentro de la carpeta de configuración (permisos 0600 en Unix). Si ese fichero existe, tiene prioridad; la variable de entorno cuyo nombre indiques en los ajustes solo se usa si no hay fichero.
- Botones **ENVIAR** (Enter), **PARAR** y **LIMPIAR CHAT**. La respuesta llega en streaming.

## Atajos de teclado

La tabla corresponde al enlace Wi-Fi. En ELRS, revisa **Ajustes › Atajos** para ver las acciones de esa sesión.

| Tecla | Acción |
|---|---|
| T | DESPEGAR |
| L | ATERRIZAR |
| F (mantener 1 s) | ATERRIZAR YA |
| R | Grabar / Parar |
| P | FOTO |
| K | Pedir un fotograma clave (recupera el vídeo detenido) |
| H | Ocultar o mostrar cinta de rumbo y horizonte |
| M | Abrir o cerrar el menú |
| Tab | Alternar NORMAL / SPORT |
| F11 | Pantalla completa (Windows arranca así) |
| F1…F7 | Abrir el menú en esa pestaña |
| Esc | Cierra el diálogo de confirmación, luego el menú; en vuelo pregunta «¿SALIR EN VUELO?»; en cualquier otro caso cierra Cometa |

Con un diálogo de confirmación abierto se ignoran T, L, R, P, K, H, M y F1…F7; F (mantener 1 s) y Tab siguen funcionando.

Sin mando, **W/S** y **A/D** actúan sobre los ejes vertical y horizontal del stick izquierdo. Las **flechas** corresponden al derecho y **Q/E** al gimbal. El prevuelo sigue bloqueando el despegue sin mando. En **Ajustes › Atajos** se distinguen los controles de teclado de la navegación con la cruceta.

## Mando

Mapa para un mando XInput (probado en la Legion Go). Sticks en Modo 2; el Modo 1 se elige en AJUSTES.

| Control | Acción |
|---|---|
| Stick izquierdo | Acelerador (arriba/abajo) y guiñada |
| Stick derecho | Cabeceo (arriba/abajo) y alabeo |
| LT / LB | Gimbal hacia abajo |
| RT / RB | Gimbal hacia arriba |
| L3 / R3 (clic de stick, «rueda» en la Legion) | Gimbal; tiene prioridad sobre los gatillos |
| Y | DESPEGAR (no despega sin GPS) |
| B | ATERRIZAR |
| Vista / Back (mantener 1 s) | ATERRIZAR YA |
| Menú / Start | Alternar SPORT |
| A | FOTO |
| X | Grabar / Parar |
| Cruceta arriba/abajo (con el menú abierto) | Cambiar de pestaña |
| Cruceta izquierda (con el menú abierto) | Cerrar el menú |

A y X se ignoran con el menú abierto. Al conectar o reconectar el mando, o tras quitar SEGURO, los controles esperan 0,25 s con los sticks centrados y sin botones pulsados antes de activarse. Si el mando se desconecta, los sticks pasan a neutro, salta el aviso «¡MANDO DESCONECTADO!» y el teclado queda como respaldo activo.

## Grabar y hacer fotos

- **REC** (botón, tecla R o botón X del mando) graba el flujo HEVC crudo del dron en `vuelo-<fecha>-<hora>.hevc`. Hace falta una sesión con el dron: sin ella sale «Conecta primero: la grabación va con la sesión».
- Al parar, el vídeo se convierte a `.mp4` sin recodificar y el `.hevc` se conserva. Si paras con los motores en marcha, la conversión se difiere hasta aterrizar o cerrar («Grabación detenida · MP4 al aterrizar»). Para el MP4 se asumen 30 fps.
- **FOTO** (botón, P o A) guarda un PNG `foto-<fecha>-<hora>-<ms>.png` (p. ej. `foto-20261211-153012-481.png`). Si no consigue el fotograma nativo, usa el de pantalla y lo avisa.
- Con el vídeo de una capturadora HDMI funciona FOTO, pero REC no.

## Perfiles de vuelo

En **Ajustes › Vuelo › Perfiles de vuelo** hay tres perfiles predefinidos (se pueden sobrescribir guardando con el mismo nombre):

| Perfil | Ganancia / expo | Batería | Geocerca | Aterrizaje por geocerca |
|---|---|---|---|---|
| primer-vuelo | 0,35 / 0,2 | 20 % | 30 m de altura y 30 m de distancia | sí |
| fauna | 0,5 / 0,3 | 20 % | 60 m / 60 m | sí |
| bosque | 0,5 / 0,3 | 25 % | 100 m / 100 m | no |

Puedes guardar los ajustes actuales como perfil propio (hasta 8; al pasar de 8 se descarta el más antiguo, y uno con el mismo nombre lo reemplaza). Un perfil propio con el nombre de uno predefinido lo sobrescribe (sigue apareciendo con ese nombre). `fauna` activa la detección (Visión); los otros dos la dejan apagada. Los perfiles también cambian la zona muerta (primer-vuelo 12 %, fauna y bosque 10 %). Se guardan en `perfiles.json`.

## Modo demo

Se activa solo desde la línea de comandos, con `cometa.exe --demo`; no hay forma de llegar desde la interfaz. Simula una sesión sin dron: telemetría sintética, un patrón de vídeo animado y una detección falsa. Arranca **sin** SEGURO (no hay dron que proteger), con **DEMO** junto al nombre de la app y **Sesión simulada** en ámbar.

En **Ajustes › Vídeo** aparece el grupo **Modo demo** con **ELEGIR VÍDEO…** (mp4, mkv, mov, hevc, webm) para reproducir un archivo en bucle, y **QUITAR** para volver al patrón. En la demo, el indicador REC es simulado y no se guarda un vídeo. No sirve para validar la ruta de vídeo real del dron.

## Informe de vuelo

Al detener cada sesión con el Neo, Cometa escribe `informe-<fecha>-<hora>.md` en la carpeta de vuelos. Contiene fecha, duración de la sesión, vuelos, tiempo en el aire, altitud y distancia máximas, velocidad máxima, batería final, estadísticas de enlace y de vídeo, e incidencias (líneas de aviso o error del registro). La fecha es la del final de la sesión. El último informe se pasa al Asistente como contexto.

## Datos en una unidad extraíble

Los vídeos, fotos, CSV, capturas de red, informes y avistamientos van a la **carpeta de vuelos**, elegida **una sola vez** al arrancar con esta prioridad:

1. La clave `flights_dir_override` de settings.json (no hay control en la interfaz).
2. La variable de entorno `COMETA_FLIGHTS`.
3. La primera unidad extraíble detectada (`<unidad>\cometa` en Windows).
4. `Documentos\cometa-rs` en Windows (`~/.cometa-rs` en el resto). En macOS la unidad extraíble se usa como `/Volumes/<unidad>/cometa`.

En Windows solo cuentan las unidades que el sistema marca como extraíbles: un disco USB marcado como fijo cae en la carpeta local. Al arrancar, el registro anota dónde guarda los datos. Los avistamientos van a `avistamientos/<fecha_hora>/`. Se guardan solos con la detección activa o a mano con MARCAR AVISTAMIENTO (que funciona con la detección apagada). La carpeta de la sesión se crea al arrancar y se borra al cerrar si no tiene ninguno.

La configuración (ajustes, credenciales, registros) vive aparte, en `%LOCALAPPDATA%\cometa-rs` (`~/.cometa-rs` fuera de Windows).

## Más información

- [primer-vuelo.md](primer-vuelo.md): checklist y procedimiento del primer vuelo.
- [vision.md](vision.md): detección y modelos.
- [DRIVERS.md](DRIVERS.md): ELRS y el resto de drivers.
- [FAQ.md](FAQ.md): preguntas frecuentes.
- [CHANGELOG.md](../CHANGELOG.md): novedades de cada versión.
