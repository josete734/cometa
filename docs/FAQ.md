# Preguntas frecuentes y solución de problemas

Respuestas basadas en el código de Cometa 0.6.0. Para el primer vuelo, ve a [primer-vuelo.md](primer-vuelo.md); para instalar, a [instalar.md](instalar.md); para el detalle de pantallas y teclas, a [uso.md](uso.md).

## Índice

1. [¿Qué drones son compatibles?](#1-qué-drones-son-compatibles)
2. [¿Necesita internet?](#2-necesita-internet)
3. [Windows SmartScreen bloquea el ejecutable](#3-windows-smartscreen-bloquea-el-ejecutable)
4. [¿Por qué arranca siempre en SEGURO?](#4-por-qué-arranca-siempre-en-seguro)
5. [Aviso «MANDO MUDO»: los sticks no responden](#5-aviso-mando-mudo-los-sticks-no-responden)
6. [No hay vídeo o la pantalla está en negro](#6-no-hay-vídeo-o-la-pantalla-está-en-negro)
7. [¿D3D11VA o software? ¿Cómo lo fuerzo?](#7-d3d11va-o-software-cómo-lo-fuerzo)
8. [¿Puedo volar sin GPS?](#8-puedo-volar-sin-gps)
9. [El botón DESPEGAR no hace nada](#9-el-botón-despegar-no-hace-nada)
10. [Al buscar actualizaciones sale «GitHub limita las consultas»](#10-al-buscar-actualizaciones-sale-github-limita-las-consultas)
11. [No puedo actualizar con el dron conectado](#11-no-puedo-actualizar-con-el-dron-conectado)
12. [¿Por qué la carpeta de datos se llama «cometa-rs»?](#12-por-qué-la-carpeta-de-datos-se-llama-cometa-rs)
13. [¿Dónde están los logs y el crash.log?](#13-dónde-están-los-logs-y-el-crashlog)
14. [¿Cómo copio un diagnóstico para pedir ayuda?](#14-cómo-copio-un-diagnóstico-para-pedir-ayuda)
15. [¿Dónde se guardan vídeos, fotos y telemetría?](#15-dónde-se-guardan-vídeos-fotos-y-telemetría)
16. [La pestaña VISIÓN dice «no disponible»](#16-la-pestaña-visión-dice-no-disponible)
17. [¿Cómo pruebo Cometa sin dron?](#17-cómo-pruebo-cometa-sin-dron)

---

## 1. ¿Qué drones son compatibles?

- **DJI Neo (Wi-Fi):** el único verificado en campo, con el dron en el suelo según el autor. El vuelo libre no está validado.
- **ELRS / CRSF (por serie):** se puede conectar desde CONEXIÓN, pero **no se ha probado con hardware real**. Solo envía sticks y recibe telemetría: no despega ni aterriza por comando (se arma con el AUX del mando), ni tiene vídeo propio, RTH, geocerca o aterrizaje por batería.
- **Betaflight y MAVLink:** los drivers existen en el código, pero la app los muestra como «En desarrollo» y no se pueden conectar.

Más detalle en [DRIVERS.md](DRIVERS.md).

## 2. ¿Necesita internet?

Para volar, no. El enlace con el Neo es Bluetooth más Wi-Fi directo con el dron. Internet solo se usa en:

- **Buscar actualizaciones** (al arrancar, desactivable en Ajustes › Sistema › Actualizaciones › «Buscar al arrancar»). GitHub ve tu IP.
- **ASISTENTE** con OpenAI, Anthropic, QDivZero o NaN builders: envía telemetría, la posición redondeada a ~100 m, el último informe de vuelo y los últimos avistamientos. Con Ollama (local) no sale nada del equipo.

Las novedades y las licencias de Ajustes › Sistema › Acerca de van dentro del ejecutable y se leen sin conexión.

## 3. Windows SmartScreen bloquea el ejecutable

`cometa.exe` **no está firmado**, así que SmartScreen puede avisar. Comprueba que lo descargaste de la página de releases del repositorio y compara su SHA-256 con el fichero `cometa.exe.sha256` de la misma release. Ese hash protege la descarga, pero no sustituye una firma: si la cuenta de GitHub estuviera comprometida, ambos ficheros lo estarían. Si confías en el origen, «Más información» › «Ejecutar de todas formas».

## 4. ¿Por qué arranca siempre en SEGURO?

Es deliberado: SEGURO significa solo vídeo y telemetría, sin enviar sticks al dron, y **no se recuerda entre sesiones**. Solo `--demo` arranca sin él, porque no hay dron. La opción `--dry` ya no hace nada.

Para armar, toca el botón SEGURO del raíl izquierdo o desactiva «Modo seguro (solo vídeo)» en AJUSTES › Seguridad. Tras armar, los controles esperan 0,25 s con sticks centrados y botones sueltos. Poner SEGURO en vuelo pide confirmación; un aterrizaje en curso continúa.

## 5. Aviso «MANDO MUDO»: los sticks no responden

Significa que el mando se mueve (Cometa lo ve por HID en la Legion Go) pero XInput llega a cero. La causa habitual es que **Steam o Legion Space** retienen el mando. Cometa solo detecta Steam; si es Legion Space (o su modo escritorio), ciérralo a mano.

1. Abre MENÚ › MANDO (F5).
2. Si detecta Steam, pulsa **CERRAR STEAM**.
3. Comprueba que en MANDO aparece «Mando conectado · XInput N».

Otros puntos: los botones traseros de la Legion (Y1–Y3, M2, M3) no llegan por XInput y no están mapeados. Si el mando se desconecta, los sticks pasan a neutro y el teclado queda como respaldo.

## 6. No hay vídeo o la pantalla está en negro

- **Vídeo detenido tras unos segundos:** pulsa **K** para pedir un fotograma clave. El HUD avisa «Vídeo detenido · pulsa K para recuperarlo» pasados 1,5 s sin frames.
- **Nunca llega vídeo:** comprueba que la release incluye solo `cometa.exe`. Las DLL de FFmpeg (build `win64-gpl-shared`) deben estar **junto al ejecutable**. En Ajustes › Sistema › Acerca de aparece qué librerías encuentra. Sin la feature de FFmpeg el decodificador es nulo.
- **Enlace degradado:** el chip del HUD muestra latencia, Hz y fps. Con calidad MALO se bloquea el despegue.
- **Arranque en frío** (dron en modo SDR, sin vídeo ni telemetría): la conmutación Wi-Fi está implementada pero **no se ha probado con el dron real**.

## 7. ¿D3D11VA o software? ¿Cómo lo fuerzo?

En Windows, Cometa decodifica HEVC con D3D11VA y, si no llega un frame GPU en 3 s, cae a software sin perder la sesión. Para forzar software:

- Lanza `cometa.exe --sw-decode`, o
- define la variable de entorno `COMETA_FORCE_SW` (basta con que exista).

No hay forma fiable de ver en el registro qué ruta se usa: el mensaje de D3D11VA va a stderr y el latido `[hb]` no incluye el modo. Se deduce por el rendimiento. En macOS y Linux siempre es software.

## 8. ¿Puedo volar sin GPS?

Cometa lo permite con confirmación, pero no hay vuelo libre validado y no tienes red de seguridad. Si lo único que bloquea el despegue es el GPS o el punto de casa, DESPEGAR pide confirmar («¿ACTIVAR VUELO SIN GPS Y DESPEGAR?» la primera vez, «¿DESPEGAR SIN GPS?» en los despegues siguientes de la misma sesión). Debes saber que:

- Sin GPS no hay RTH y la geocerca de distancia no te protege.
- La confirmación vale **solo para esa sesión** y se pide cada vez.
- El botón **Y del mando nunca despega sin GPS**: dice «sin GPS se despega desde la pantalla».

Por defecto el despegue exige 12 satélites estables durante 10 s (ajustable en AJUSTES › Seguridad) y nunca menos de 6.

## 9. El botón DESPEGAR no hace nada

Se rechaza, con un aviso, por alguno de estos motivos:

sin enlace o sin OSD reciente, mando esperando neutral, SEGURO activo, sin conectar con el dron, batería en el límite, sin punto de casa, pocos satélites o GPS inestable, enlace degradado, o sin mando XInput. El teclado permite mover los ejes, pero el prevuelo de la interfaz sigue exigiendo mando.

## 10. Al buscar actualizaciones sale «GitHub limita las consultas»

GitHub responde 403 o 429 cuando una IP hace demasiadas consultas anónimas (en torno a 60 por hora). Espera un rato y vuelve a pulsar BUSCAR en Ajustes › Sistema › Actualizaciones. Si no tienes red, el mensaje es «sin conexión con GitHub». Puedes evitar la consulta automática desactivando «Buscar al arrancar».

## 11. No puedo actualizar con el dron conectado

Es intencionado: el reinicio cortaría el enlace. El botón «ACTUALIZAR A X.Y.Z» (solo Windows) queda desactivado mientras haya conexión o el dron pueda estar volando; BUSCAR sigue funcionando. Desconecta y actualiza.

Actualizar cambia **solo el exe** (verifica su SHA-256 contra la release). Las DLL y los modelos no se actualizan: si una versión necesita DLL nuevas, hay que reponerlas a mano. En macOS y Linux no hay instalador integrado; se compila desde el repositorio.

## 12. ¿Por qué la carpeta de datos se llama «cometa-rs»?

Por compatibilidad con las primeras versiones (0.1/0.2, cuando la app se llamaba Cometa RS), para no perder los datos ya guardados. El producto es **Cometa**, pero la configuración vive en `%LOCALAPPDATA%\cometa-rs` (Windows) o `~/.cometa-rs` (resto). Allí están `settings.json`, `perfiles.json`, las credenciales Wi-Fi del dron, `cometa.log` y `crash.log`. El mismo nombre aparece como `app_id` de la ventana.

Hay una segunda carpeta, la de **datos de vuelo** (ver pregunta 15). No son la misma.

## 13. ¿Dónde están los logs y el crash.log?

En la carpeta de configuración (pregunta 12):

- `cometa.log`: se rota a `cometa.log.1` al pasar de 5 MB.
- `crash.log`: lo escribe el gestor de pánicos (versión, hilo y backtrace). Pasa a `crash.log.1` a partir de 1 MB.

Ajustes › Atajos › Sesión › CARPETA DE LOGS la abre directamente. Cometa evita escribir la clave Wi-Fi en el log (sí aparecen el SSID y la MAC del dron).

## 14. ¿Cómo copio un diagnóstico para pedir ayuda?

- Ajustes › Sistema › Acerca de › **COPIAR DIAGNÓSTICO**: versión, entorno y librerías, estado de la sesión, ajustes y las últimas 800 líneas del registro. Solo se sustituye tu carpeta de usuario; el resto (SSID del dron, MAC, estado de vuelo) va tal cual: revísalo antes de publicarlo.
- REGISTRO (F3): **COPIAR** al portapapeles o **GUARDAR** un `.txt`. La búsqueda y los filtros solo afectan a la vista. Copiar y Guardar incluyen el diagnóstico completo.

Adjúntalo al abrir una incidencia, junto con el `crash.log` si existe. Revisa el texto antes de publicarlo.

## 15. ¿Dónde se guardan vídeos, fotos y telemetría?

En la carpeta de datos de vuelo, elegida **una vez por proceso** con esta prioridad:

1. La clave `flights_dir_override` de `settings.json` (no hay control en la interfaz).
2. Variable `COMETA_FLIGHTS`.
3. Primera unidad extraíble detectada (`<unidad>\cometa` en Windows; en Windows cuentan solo las que Windows marca como extraíbles).
4. `Documentos\cometa-rs` (o `~/.cometa-rs`).

Contenido: `vuelo-*.hevc` (REC), `.mp4` (copia sin recodificar que se crea al parar; con el dron en vuelo se difiere hasta aterrizar), `foto-*.png`, `telemetria-*.csv`, `informe-*.md` y `avistamientos/`. El `.hevc` siempre se conserva. REC no funciona con una capturadora HDMI.

REPLAY (F4) no reproduce vídeo: dibuja altitud, batería y enlace desde un CSV de telemetría y lista los vuelos guardados y los avistamientos.

## 16. La pestaña VISIÓN dice «no disponible»

La detección es **experimental** y está desactivada por defecto. La release solo trae `cometa.exe`: ni ONNX Runtime, ni DirectML, ni modelos. Para usarla debes colocar junto al ejecutable `onnxruntime.dll` (o definir `ORT_DYLIB_PATH`) y una carpeta `models/` con los `.onnx` (y, si quieres el catálogo completo, su `manifest.json`). Actívala en VISIÓN: el chip pasa de «apagada» a «no disponible» y muestra el motivo exacto («modelo no encontrado», «onnxruntime no carga»). Sin ellos, el resto de la app funciona con normalidad.

Los modelos M2 (copas), M3 (especie) y M4 (salud del árbol) están declarados en el manifest, pero no hay código para puntos ni clasificación; el modo Censo aparece en la interfaz, pero no hace un censo real. Vigilancia e Incendio usan el detector de cajas, pero con modelos multiclase solo se conserva la clase 0 (ver «Límites» en [vision.md](vision.md)).

## 17. ¿Cómo pruebo Cometa sin dron?

Lanza `cometa.exe --demo`. Es una sesión simulada con vídeo sintético o un archivo en bucle, y arranca sin SEGURO. No está en la interfaz, solo por línea de comandos. Sirve para ver la interfaz, no para validar el decodificador HEVC real. Para comprobar el motor de failsafes sin dron existe `cometa.exe --firefight` (5 casos, salida 0 si todos pasan).

En la release de Windows el ejecutable es de subsistema GUI: `--version`, `--selftest` y `--firefight` solo muestran salida si la rediriges, por ejemplo con `Start-Process -Wait -RedirectStandardOutput`.

---

¿No encuentras tu caso? Revisa [uso.md](uso.md), el [CHANGELOG](../CHANGELOG.md) o abre una incidencia en el repositorio con el diagnóstico copiado.
