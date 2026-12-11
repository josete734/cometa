# Guía de uso de la interfaz

Esta guía recorre la pantalla de Cometa, el menú, los atajos y el mando. Para el primer vuelo, mira [primer-vuelo.md](primer-vuelo.md); para instalar, [instalar.md](instalar.md).

Cometa arranca siempre en SEGURO (la única excepción es `--demo`, que no tiene dron): no envía sticks al dron hasta que lo armas tú. El estado no se recuerda entre sesiones.

## Anatomía de la pantalla

### Barra superior

De izquierda a derecha:

- **Cometa** y la insignia del driver (DJI NEO, BETAFLIGHT, MAVLINK o SIN DRON). Una sesión ELRS muestra hoy la insignia DJI NEO.
- Chip de **enlace**, con la salud del enlace debajo.
- **VUELO mm:ss**: cronómetro de vuelo.
- Chip de **GPS** (`N sat`).
- Chip de modo **NORMAL / SPORT**. Un clic alterna; el atajo es Tab.
- Chip de **SEGURO / ARMADO / SIN ENLACE / SIMULADO**.
- **Batería** (% y voltios).
- **REGISTRO** (F3). Pasa a «N ERRORES» cuando hay errores nuevos. Al primer error nuevo Cometa abre sola la pestaña Registro.
- **MENÚ** (M). Muestra «M · NUEVA» si hay una actualización; con una disponible, el primer clic abre AJUSTES.

Por debajo de 1180 px de ancho la barra se compacta.

### Raíl izquierdo: VUELO

De arriba abajo:

| Control | Qué hace |
|---|---|
| **SEGURO / ARMADO** | Alterna el modo solo vídeo. Subtítulos: «toca para armar», «mandos activos», «sin enlace», «simulado». |
| **DESPEGAR** (Y · T) | Despega. Mientras vuelas se sustituye por el panel verde «En vuelo». |
| **VOLVER A CASA** (RTH) | Solo con botón en pantalla, sin tecla ni botón de mando. Pide confirmación («VOLVER Y ATERRIZAR»). |
| **VISIÓN** | Cubo que activa o desactiva la detección y muestra cuántos modelos hay. |
| **ATERRIZAR** (B · L) | Descenso con el acelerador al mínimo. |
| **ATERRIZAR YA** (MANTENER 1 s) | Aterrizaje forzado. Solo está activo con los motores en marcha. |

Si el alto útil del raíl baja de 520 px (ventanas de unos 600-700 px), se compacta y pierde los subtítulos.

**DESPEGAR** se niega si no hay enlace, si SEGURO está puesto, o mientras el mando espera neutro («CENTRA STICKS Y SUELTA BOTONES durante 0,25 s»). También se niega con la batería en o por debajo del umbral de aterrizaje automático, con el enlace degradado y sin mando XInput conectado (el teclado mueve los sticks, pero no permite despegar). Si lo único que falta es el GPS o el punto de casa, pide confirmación («¿DESPEGAR SIN GPS?»); esa confirmación vale solo para la sesión y no se guarda. El botón Y del mando **nunca** despega sin GPS: ahí hay que usar la pantalla.

**VOLVER A CASA** se niega con SEGURO puesto, sin enlace o sin punto de casa.

**ATERRIZAR YA** se dispara de tres formas, todas manteniendo 1 s: el botón en pantalla, la tecla F o el botón Vista del mando. Un anillo de progreso marca el avance; si sueltas el botón antes, aparece «Mantén ATERRIZAR YA 1 s · no probado en vuelo»; con la tecla F, «Mantén F 1 s para aterrizar ya»; con Vista no hay aviso en pantalla. Ni el aterrizaje forzado ni el descenso automático tienen validación en vuelo real (ver [primer-vuelo.md](primer-vuelo.md)).

### Raíl derecho: CÁMARA

- **FOTO** (A · P).
- **REC** (X · R). Mientras graba pasa a **STOP** con un cronómetro.
- **GIMBAL +N°**: deslizador entre -90° y +10°, y botones **0°** y **−90°**; con el dron en tierra el gimbal no se mueve.

### Telemetría inferior

Franja con ALTITUD, VELOCIDAD, VERTICAL, DISTANCIA, RUMBO y GPS, más el bloque de sticks.

### HUD sobre el vídeo

- Chip superior con `{alto}p · salud del enlace`, y un chip de estado: ATERRIZANDO, ATERR. FORZADO, VOLVIENDO o DESPEGANDO.
- Chip **REC mm:ss** parpadeante mientras grabas.
- Chip ámbar **VISIÓN · {modelo}** cuando la detección está activa.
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

El orden de las teclas sigue el de la barra lateral, no el orden interno del código. F2 es Visión, no Ajustes.

### Conexión (F1)

![Pestaña Conexión](img/conexion.jpg)

Selector de marca con cuatro opciones:

- **DJI Neo (Wi-Fi)**: la única verificada en campo. Botón principal **CONECTAR POR BLUETOOTH**, más DESCONECTAR, REEMPAREJAR y una lista de comprobación. Un bloque plegado «Conexión manual (Wi-Fi)» ofrece SSID y CLAVE y los botones **WI-FI + UDP** y **SOLO UDP**.
- **ELRS (CRSF)**: **CONECTAR ELRS** sobre un puerto serie (baudios 400k o 921k, canal de armado CH5 a CH8), más la sección de capturadora HDMI. Está implementado pero no se ha probado con hardware real. Solo envía sticks y telemetría: no despega ni aterriza (se arma con el canal AUX), no tiene vídeo propio, RTH ni REC.
- **Betaflight** y **MAVLink**: marcados «próximamente». Los drivers existen en el código, pero no se pueden conectar desde la aplicación.

Sin vídeo, una tarjeta de conexión se dibuja sobre el centro de la pantalla.

### Visión (F2)

Detección en directo sobre el vídeo. **Experimental y apagada por defecto**; informa, nunca toca el vuelo. Al activarla desde esta pestaña sale el aviso «YOLO experimental: revisa cada aviso».

- Interruptor **Activar detección**.
- Elección del modo (Vigilancia, Censo, Incendio) y de los motores. Se pueden marcar varios a la vez.
- Vibración del mando al avistar (activada por defecto).
- **MARCAR AVISTAMIENTO**: guarda una foto del fotograma con las cajas y el GPS si lo hay.
- «Avanzado · umbral»: confianza mínima (0,25 por defecto, de 0,05 a 0,95).

La release no incluye modelos ni las DLL de ONNX Runtime y DirectML: las DLL van junto al ejecutable; los modelos, en `models\` junto al ejecutable (o en `COMETA_MODELS_DIR`). Detalle en [vision.md](vision.md) y [MODELO-REGISTRO.md](MODELO-REGISTRO.md). Si algo falta, el chip indica «no disponible» con el motivo y el resto de la aplicación sigue funcionando.

### Registro (F3)

![Pestaña Registro](img/registro.jpg)

Visor del registro de la sesión con filtros **TODOS / INFO / AVISOS / ERRORES**, desplazamiento automático al final y cuatro botones:

- **COPIAR**: al portapapeles.
- **GUARDAR**: un `.txt` de diagnóstico.
- **CARPETA**: abre la carpeta de configuración.
- **LIMPIAR**: vacía solo la vista.

### Replay (F4)

![Pestaña Replay](img/replay.jpg)

Visor de la telemetría de un vuelo. **No reproduce vídeo** ni dibuja la ruta en un mapa.

- **ABRIR CSV…** carga un CSV y dibuja tres gráficas: Altitud (m), Batería (%) y Enlace (ms), con máximo y mínimo.
- **Vuelos guardados**: lista de la carpeta de vuelos (hasta 40). Los CSV tienen botón **VER**; los MP4 solo se listan. **ABRIR CARPETA** abre el explorador.
- **Avistamientos de la sesión**: una línea por avistamiento (`#NNN · hora · conf 0.xx · lat, lon (o sin GPS) · origen`). Es una lista de texto, sin miniaturas.

Para que haya datos que revisar, activa **Telemetría CSV** en AJUSTES (ver más abajo).

### Mando (F5)

Muestra «Mando conectado · XInput N» o «Sin mando», un bloque plegable de diagnóstico y la asignación de botones. Recuerda que en SEGURO los sticks no se envían. Avisa de que los botones traseros de la Legion Go (Y1 a Y3, M2, M3) y la rueda no llegan por XInput. En Windows avisa «MANDO MUDO» si los sticks se mueven por HID pero XInput llega a cero, y si Steam está abierto muestra un recuadro con **CERRAR STEAM**. Legion Space no se detecta.

### Ajustes (F6)

![Pestaña Ajustes](img/ajustes.jpg)

Tiene un buscador («Buscar: ganancia, batería, geocerca…») que ignora acentos y exige que coincidan todas las palabras; el botón **LIMPIAR** vuelve a mostrar todo. Grupos, en orden:

1. **Perfiles de vuelo**.
2. **Respuesta de los sticks**: ganancia, expo, zona muerta, modo 1 o 2, inversión de ejes.
3. **Seguridad**.
4. **Vídeo y grabación**.
5. **ELRS/CRSF**.
6. **Vídeo externo (capturadora)**.
7. **Actualizaciones**.
8. **Acerca de**.
9. **Atajos de teclado**, con **Sesión** (**SALIR DE COMETA**, **CARPETA DE LOGS**).
10. **Modo demo**: solo aparece si arrancas con `--demo`.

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

Chat de texto, «copiloto de sesión: informa, nunca vuela». **No tiene herramientas y no puede actuar sobre el vuelo.**

- Proveedores: OpenAI, Anthropic, Ollama (local, sin clave), QDivZero y NaN builders. Hasta que configures uno, la pestaña muestra el formulario de configuración. El modelo se elige de la lista que devuelve el proveedor (botón RECARGAR) o se escribe a mano; no hay modelo por defecto.
- **No es privado por defecto.** Solo Ollama (`localhost`) mantiene los datos en tu equipo. Con cualquier otro proveedor se envía a un tercero la telemetría (posición redondeada a unos 100 m), las primeras 40 líneas del último informe `informe-*.md` (incluye las incidencias del registro) y los diez últimos avistamientos con hora, confianza y GPS aproximado a 3 decimales.
- La clave se guarda en texto plano en `keys/<proveedor>.key` dentro de la carpeta de configuración (permisos 0600 en Unix). Si ese fichero existe, tiene prioridad; la variable de entorno cuyo nombre indiques en los ajustes solo se usa si no hay fichero.
- Botones **ENVIAR** (Enter), **PARAR** y **LIMPIAR CHAT**. La respuesta llega en streaming.

## Atajos de teclado

| Tecla | Acción |
|---|---|
| T | DESPEGAR |
| L | ATERRIZAR |
| F (mantener 1 s) | ATERRIZAR YA |
| R | REC / STOP |
| P | FOTO |
| K | Pedir un fotograma clave (recupera el vídeo detenido) |
| H | Ocultar o mostrar cinta de rumbo y horizonte |
| M | Abrir o cerrar el menú |
| Tab | Alternar NORMAL / SPORT |
| F11 | Pantalla completa (Windows arranca así) |
| F1…F7 | Abrir el menú en esa pestaña |
| Esc | Cierra el diálogo de confirmación, luego el menú; en vuelo pregunta «¿SALIR EN VUELO?»; en cualquier otro caso cierra Cometa |

Con un diálogo de confirmación abierto se ignoran T, L, R, P, K, H, M y F1…F7; F (mantener 1 s) y Tab siguen funcionando.

Si no hay mando, el teclado sustituye a los sticks: **W/S** acelerador, **A/D** guiñada, **flechas** cabeceo y alabeo, **Q/E** gimbal. Las teclas siguen el Modo 2 aunque elijas Modo 1, y sin mando conectado DESPEGAR sigue bloqueado por el prevuelo. Esta asignación no aparece en la hoja de atajos de AJUSTES. Esa hoja lista ↑ ↓ y ← como navegación del menú, pero son eventos de la cruceta del mando, no teclas.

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
| X | REC / STOP |
| Cruceta arriba/abajo (con el menú abierto) | Cambiar de pestaña |
| Cruceta izquierda (con el menú abierto) | Cerrar el menú |

A y X se ignoran con el menú abierto. Al conectar o reconectar el mando, o tras quitar SEGURO, los controles esperan 0,25 s con los sticks centrados y sin botones pulsados antes de activarse. Si el mando se desconecta, los sticks pasan a neutro, salta el aviso «¡MANDO DESCONECTADO!» y el teclado queda como respaldo activo.

## Grabar y hacer fotos

- **REC** (botón, tecla R o botón X del mando) graba el flujo HEVC crudo del dron en `vuelo-<fecha>-<hora>.hevc`. Hace falta una sesión con el dron: sin ella sale «Conecta primero: la grabación va con la sesión».
- Al parar, el vídeo se convierte a `.mp4` sin recodificar y el `.hevc` se conserva. Si paras con los motores en marcha, la conversión se difiere hasta aterrizar o cerrar («Grabación detenida · MP4 al aterrizar»). Para el MP4 se asumen 30 fps.
- **FOTO** (botón, P o A) guarda un PNG `foto-<fecha>-<hora>-<ms>.png` (p. ej. `foto-20261211-153012-481.png`). Si no consigue el fotograma nativo, usa el de pantalla y lo avisa.
- Con el vídeo de una capturadora HDMI funciona FOTO, pero REC no.

## Perfiles de vuelo

En AJUSTES › **Perfiles de vuelo** hay tres perfiles predefinidos (se pueden sobrescribir guardando con el mismo nombre):

| Perfil | Ganancia / expo | Batería | Geocerca | Aterrizaje por geocerca |
|---|---|---|---|---|
| primer-vuelo | 0,35 / 0,2 | 20 % | 30 m de altura y 30 m de distancia | sí |
| fauna | 0,5 / 0,3 | 20 % | 60 m / 60 m | sí |
| bosque | 0,5 / 0,3 | 25 % | 100 m / 100 m | no |

Puedes guardar los ajustes actuales como perfil propio (hasta 8; al pasar de 8 se descarta el más antiguo, y uno con el mismo nombre lo reemplaza). Un perfil propio con el nombre de uno predefinido lo sobrescribe (sigue apareciendo con ese nombre). `fauna` activa la detección (Visión); los otros dos la dejan apagada. Los perfiles también cambian la zona muerta (primer-vuelo 12 %, fauna y bosque 10 %). Se guardan en `perfiles.json`.

## Modo demo

Se activa solo desde la línea de comandos, con `cometa.exe --demo`; no hay forma de llegar desde la interfaz. Simula una sesión sin dron: telemetría sintética, un patrón de vídeo animado y una detección falsa. Arranca **sin** SEGURO (no hay dron que proteger), con el aviso «DEMO: sesión simulada (sin dron)» y el chip de enlace en ámbar.

En AJUSTES aparece el grupo **Modo demo** con **ELEGIR VÍDEO…** (mp4, mkv, mov, hevc, webm) para reproducir un archivo en bucle, y **QUITAR** para volver al patrón. En demo, REC no graba nada aunque el chip aparezca. No sirve para validar la ruta de vídeo real del dron.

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
