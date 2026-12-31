# Review a recorded flight

[Español](#revisar-un-vuelo-grabado) · [User guide](en/use.md)

**Flights** (**F4**) lists every flight on this computer. Open one and you get a single page with video, map, charts, events and photos, all on the same clock.

## Open a flight

- With the flight log on, each session with a real drone appears in the list by itself, with height, battery, position and link, about one reading a second. The simulator is not logged.
- Filter with **All**, **Video**, **Sightings** or **GPS**, or search by date or name.
- **Open CSV…** opens a telemetry file from any folder. Keep its `video-*` folders next to it so the video shows up.
- While a flight is being logged, **See the flight so far** opens what there is.
- The log is switched on and off under **Log and recovery** (the three dots).

If the same CSV is in two folders, both appear, each with its folder name.

![Page of the sample flight at 03:14, with the map of the track, the readings and the charts](img/app/flight-en.webp)

## One clock for everything

Play with the button or **Space**. **←** and **→** move one second, or ten with **Shift**. Use **,** and **.** to step by a tenth of a second. Choose a speed from 0.25× to 4×. Dragging the bar or pressing a chart or an event seeks to that moment and pauses.

Press **A–B** at the start of a passage. Move forward at least one second and press **B**. The shaded interval repeats. Charts zoom to that interval and **Data** lists its extremes above the whole flight. The interval includes A and excludes B. In a reduced journal only displayed samples count toward the interval. Press its times to pause at A. Press **×** to leave the loop or seek outside it. The loop button beside an event plays up to two seconds on either side of the inspection time.

To go to an exact time, press the clock, type seconds (`11`), `00:11.125` or `1:02:03.004` and press **Enter**. Comma and point both work. **Esc** leaves you where you were. Time counts from the start of the flight, not from the start of each video.

**Esc** on the page returns to the list.

## Video and map

- If there are both versions, choose **Clean** or **With data**.
- In a stretch without video you read **There is no video at this moment**. With the drone in the air, video does not play.
- The map draws the track and marks take-off, the drone and the photos. It has **Show height in 3D**, **Centre on the drone** and **Show the whole track**.
- A flight without GPS has no map, and one without video leaves that space to the map.

## Readings, charts and gaps

If one log mixes altitude references, the values table identifies the reference for each height. Cometa omits the combined height chart, 3D curtain and maximum. It keeps the original readings and does not interpolate between different references.

For new MAVLink recordings, a gap in position does not age an independent battery reading. Older recordings may combine the age of the position and the link.

Above the bar are the readings at that instant. The charts below show up to two recorded signals, or one in a small window. Voltage comes from the journal or from the readings saved alongside a recording. Cometa displays it separately from the battery percentage. **Show the values** lists the samples. Select a row to jump to it.

Open **Data** and select an extreme, such as the lowest voltage or the longest time since a telemetry update, to inspect its first occurrence. Long journals display a selection of up to 20,000 rows, including these extremes and the last reading.

A break in a line or in the track means there are no readings. When data is more than one second old, only its age is kept for diagnosis. A gap alone does not prove a radio failure or measure camera delay.

## Events, photos and data

- **Events:** **No video in this interval**, **Telemetry gap**, **Telemetry over 1 s old** and **The recorder reported dropped frames**. Press one to jump to it.
- **Photos:** photos and sightings of the flight. When you open one you can **Go to this moment** or **Open the file**.
- **Data:** duration, distance, maximum height and speed, lowest battery and what each video covers. **Estimated time** means the video was placed by the file's clock; **Incomplete**, that part is missing.

## Export the flight

Press **Export the flight**.

| What | What it carries |
|---|---|
| **PDF report and GeoJSON track** | Date and **positions**. Press **Make the report**; it is saved in `reports/` in the flights folder. It is also made by itself when a logged session ends. The PDF uses the language of the app (English in Russian and Chinese). GeoJSON stores longitude first. |
| **JSON summary** | Relative times, up to 10,000 events and, with **With the readings**, height, speed and battery once a second. No positions, date or names. It cannot be opened again as a flight. |
| **SRT subtitles** | Height, speed, battery and delay over one video, **Clean** or **With data**, on that video's clock. No positions. |
| **The files** | The original videos and their folder. |

### Save a new JSON or SRT file

**Save as…** and the SRT buttons always make a new file. Cometa never overwrites one, even if the dialog asks you to replace it: choose another name. It adds `.json` or `.srt` if it is missing.

If you read **Flight data changed. Reopen the session.**, wait for the copy or recording to finish and open the flight again. No file has been made.

Review anything before you share it: videos, photos, the PDF and the GeoJSON can reveal where you were. A folder that syncs to the cloud uploads what you save in it.

## Recover an interrupted video

For an original `.hevc` recording that was cut off:

1. Disconnect the drone and the capture card.
2. In **Flights**, open **Log and recovery** and press **Recover a video…**
3. Choose the `.hevc` file. Cometa writes `name.recovered.mp4` next to it, at 30 fps, and leaves the original alone.

It does not restore lost frames, telemetry or damaged pictures. If a recovered copy already exists it is kept: copy the HEVC under another name to make a new one.

## Older recordings

A video is attached to a flight only when its identifiers or its time match a single one. If it could belong to two, it is listed on its own, and a photo in that position is left out of both. In older CSV files the altitude reference is unknown; newer ones add `osd_age_ms` and `alt_ref` at the end. With a capture card, position, attitude and battery come only from an ELRS or MAVLink link, and each expires on its own; a Neo connected at the same time counts as another aircraft. Times are those of reception on this computer: the delay inside camera or capture card is not measured.

If Cometa closes while replacing a report or a photo record, open **Flights** again: it finishes or restores what was pending. Keep the whole folder, hidden files included, if it cannot.

## Why can a recording skip frames with zero MP4 drops?

The MP4 count only covers frames the recorder threw away. Lost packets or an interrupted decode can also leave gaps. With video over the network, a recorded pair recovers up to seven recent pictures the screen skipped (24 MiB at most); in `timeline.jsonl` they carry `recovered_without_snapshot` and no readings or detections.

The loss counters of a network video session are in the diagnostic text. Before disconnecting, open **Settings › Log** (**F3**), press **Copy** or **Save** and look for the `hevc_session` line:

| Field | What it counts |
|---|---|
| `original_rec_drops` | HEVC chunks lost because the original file's write queue filled up. |
| `queue_drops` | Chunks thrown away because the decoder queue filled up. |
| `skipped_until_irap` | Pictures skipped while waiting for a keyframe. |
| `replaced_before_ui` | Decoded pictures replaced before the screen read them. |
| `corrupt` | Damaged pictures. |
| `frames_gpu` | Pictures brought back from the GPU. |

These are session totals. Do not add them up: one chunk can hold several pictures. In the JSON summary, `review.dropped_pairs` is the minimum known MP4 drops; `null` means no video had a counter.

## Try it without hardware

Download [oaks.csv](examples/oaks.csv?raw=true), choose **Open CSV…** and go to `03:14`: 26.8 m, 74% battery, 74 ms delay. It is a simulated flight with telemetry only.

For a sample with video, run the [generator](../scripts/replay-fixture.py) from the repository root. It needs Python 3, FFmpeg with `libx264` (the copy inside `Cometa.app` does not have that encoder) and a new folder. On Windows use `py -3`.

```sh
python3 scripts/replay-fixture.py review-demo
```

Open `review-demo/test flight.csv`. It lasts 25 seconds and has no GPS.

| Action | Expected result |
|---|---|
| At 5 s, switch from **Clean** to **With data**. | Red top stripe. The second adds a white bottom stripe. |
| In **Events**, press **No video in this interval**. | The cursor goes to the middle of the gap, 12.5 s. Telemetry continues. |
| Turn **With the readings** off and save the JSON. | One `no_video` event from 10 to 15 s and no `readings` field. |
| Go to 18 s and save the SRT of **Video 2**. | Blue stripe. Second 18 of the flight is second 3 of that video. |
| Save again with the same name, then with another. | The first stays intact; the new name makes a second file. |

### Run the automated check

After `cargo test --workspace --locked`, run `python3 -X utf8 -B scripts/verify_flight_review.py`. It needs FFmpeg with libx264 and libx265, plus FFprobe. It builds a temporary flight, checks both video tracks, the gap, the private exports and the recovery of the HEVC, and deletes the files. `--seconds 300` runs a longer playback.

---

# Revisar un vuelo grabado

[English](#review-a-recorded-flight) · [Guía de uso](uso.md)

**Vuelos** (**F4**) reúne todos los vuelos de este equipo. Al abrir uno tienes una sola página con vídeo, mapa, gráficas, sucesos y fotos, todos con el mismo reloj.

## Abrir un vuelo

- Con el registro encendido, cada sesión con un dron real aparece sola en la lista, con altura, batería, posición y enlace, una lectura por segundo más o menos. El simulador no se registra.
- Filtra con **Todos**, **Vídeo**, **Avistamientos** o **GPS**, o busca por fecha o nombre.
- **Abrir CSV…** abre una telemetría de cualquier carpeta. Deja sus carpetas `video-*` al lado para ver el vídeo.
- Mientras se registra un vuelo, **Ver el vuelo hasta ahora** abre lo que haya.
- El registro se enciende y se apaga en **Registro y recuperación** (los tres puntos).

Si el mismo CSV está en dos carpetas, salen los dos, cada uno con el nombre de su carpeta.

![Página del vuelo de ejemplo en 03:14, con el mapa del recorrido, las lecturas y las gráficas](img/app/flight-es.webp)

## Un reloj para todo

Reproduce con el botón o con **Espacio**. **←** y **→** mueven un segundo, o diez con **Mayús**. Usa **,** y **.** para retroceder y avanzar una décima de segundo. Puedes elegir entre 0,25× y 4×. Arrastrar la barra o pulsar una gráfica o un suceso lleva el vídeo, el mapa y las lecturas a ese momento y pausa.

Pulsa **A–B** al principio del tramo. Avanza al menos un segundo y pulsa **B**. Se repetirá el tramo sombreado. Las gráficas amplían ese tramo y **Datos** muestra sus extremos encima de los del vuelo completo. El tramo incluye A y excluye B. Si se ha reducido el registro, el cálculo del tramo solo tiene en cuenta las lecturas visibles. Pulsa los tiempos del tramo para pausar en A. Para salir del bucle pulsa **×** o salta fuera del tramo. El botón de repetición junto a cada suceso reproduce hasta dos segundos antes y después del instante que se inspecciona.

Para ir a un instante exacto, pulsa el reloj, escribe segundos (`11`), `00:11,125` o `1:02:03,004` y pulsa **Intro**. Vale coma o punto. **Esc** te deja donde estabas. El tiempo cuenta desde el inicio del vuelo, no de cada vídeo.

**Esc** en la página vuelve a la lista.

## Vídeo y mapa

- Si están las dos versiones, elige **Limpia** o **Con datos**.
- En un tramo sin vídeo leerás **En este momento no hay vídeo**. Con el dron en el aire no se reproduce vídeo.
- El mapa dibuja el recorrido y marca el despegue, el dron y las fotos. Tiene **Ver la altura en 3D**, **Centrar en el dron** y **Ver todo el recorrido**.
- Un vuelo sin GPS no tiene mapa, y uno sin vídeo deja ese sitio al mapa.

## Lecturas, gráficas y huecos

Si un registro mezcla referencias de altura, la tabla indica la de cada lectura. Cometa conserva las medidas originales y deja sin calcular el máximo, la gráfica de altura y el relieve del recorrido en 3D. Entre referencias distintas no calcula alturas intermedias.

En las nuevas grabaciones MAVLink, si deja de llegar la posición se conserva la batería mientras su lectura siga vigente. En registros anteriores el retraso puede combinar el de la posición y el del enlace.

Encima de la barra ves las lecturas de ese instante. Las gráficas de debajo muestran hasta dos señales disponibles, o una en una ventana pequeña. La tensión en voltios procede del registro de vuelo o de las lecturas guardadas junto al vídeo. Se muestra por separado del porcentaje de batería. Pulsa **Ver los valores** para consultar las muestras y elige una fila para ir a ese momento.

Abre **Datos** y pulsa un extremo, como la tensión mínima o el mayor tiempo desde la última actualización del enlace, para ver cuándo se alcanzó por primera vez. En registros largos se muestran hasta 20 000 filas, incluidos estos extremos y la última lectura.

Un corte en una línea o en el recorrido significa que no hay lecturas. De los datos con más de un segundo de antigüedad solo se conserva el retraso para el diagnóstico. Un hueco por sí solo no demuestra un fallo de radio ni mide el retardo de la cámara.

## Sucesos, fotos y datos

- **Qué pasó:** **Sin vídeo en este intervalo**, **Intervalo sin telemetría**, **Telemetría con más de 1 s de antigüedad** y **El grabador notificó fotogramas descartados**. Pulsa uno para ir allí.
- **Fotos:** las fotos y avistamientos del vuelo. Al abrir una puedes **Ir a este momento** o **Abrir el archivo**.
- **Datos:** duración, distancia, altura y velocidad máximas, batería mínima y qué tramo cubre cada vídeo. **Hora estimada** significa que el vídeo se colocó con el reloj del archivo; **Incompleto**, que le falta una parte.

## Llevarse el vuelo

Pulsa **Llevarse el vuelo**.

| Qué | Qué lleva |
|---|---|
| **Informe PDF y recorrido GeoJSON** | Fecha y **posiciones**. Pulsa **Crear el informe**; se guarda en `reports/`, en la carpeta de vuelos. También se crea solo al terminar una sesión registrada. El PDF sale en el idioma de la aplicación (en ruso y chino, en inglés). El GeoJSON guarda primero la longitud. |
| **Resumen JSON** | Tiempos relativos, hasta 10 000 sucesos y, **Con las lecturas**, altura, velocidad y batería una vez por segundo. Sin posiciones, fecha ni nombres. No se puede volver a abrir como vuelo. |
| **Subtítulos SRT** | Altura, velocidad, batería y retraso sobre un vídeo, **Limpia** o **Con datos**, con el reloj de ese vídeo. Sin posiciones. |
| **Los archivos** | Los vídeos originales y su carpeta. |

### Guardar un JSON o SRT nuevo

**Guardar como…** y los botones de SRT crean siempre un archivo nuevo. Cometa no sobrescribe ninguno, aunque el diálogo te pregunte si quieres reemplazarlo: elige otro nombre. Añade `.json` o `.srt` si falta.

Si lees **Los datos del vuelo han cambiado. Vuelve a abrir la sesión.**, espera a que termine la copia o la grabación y abre el vuelo otra vez. No se ha creado ningún archivo.

Revisa lo que compartas: los vídeos, las fotos, el PDF y el GeoJSON pueden revelar dónde estabas. Si la carpeta se sincroniza con la nube, lo que guardes en ella se sube.

## Recuperar un vídeo interrumpido

Para una grabación original `.hevc` que se cortó:

1. Desconecta el dron y la capturadora.
2. En **Vuelos**, abre **Registro y recuperación** y pulsa **Recuperar un vídeo…**
3. Elige el `.hevc`. Cometa crea `nombre.recovered.mp4` al lado, a 30 fps, y no toca el original.

No repone fotogramas perdidos, telemetría ni imágenes dañadas. Si ya hay una copia recuperada, se conserva: copia el HEVC con otro nombre para hacer otra.

## Grabaciones antiguas

Un vídeo se une a un vuelo solo si sus identificadores o su hora coinciden con uno. Si podría ser de dos, aparece por separado, y una foto en ese caso queda fuera de ambos. En los CSV antiguos la referencia de altitud es desconocida; los nuevos añaden `osd_age_ms` y `alt_ref` al final. Con capturadora, la posición, la actitud y la batería solo salen de un enlace ELRS o MAVLink, y cada una caduca por su cuenta; un Neo conectado a la vez cuenta como otro dron. Las horas son las de recepción en este equipo: el retraso dentro de la cámara o la capturadora no se mide.

Si Cometa se cierra mientras sustituye un informe o la ficha de una foto, vuelve a entrar en **Vuelos**: termina o restaura lo pendiente. Si no puede, conserva la carpeta entera, con los archivos ocultos.

## ¿Por qué puede haber saltos si el grabador MP4 marca cero descartes?

El recuento del MP4 solo cubre los fotogramas que tiró el grabador. Los paquetes perdidos o una decodificación interrumpida también dejan huecos. Con vídeo por red, una grabación en pareja recupera hasta siete imágenes recientes que la pantalla se saltó (24 MiB como máximo); en `timeline.jsonl` llevan `recovered_without_snapshot` y ni lecturas ni detecciones.

Los contadores de pérdidas de una sesión de vídeo por red están en el texto de diagnóstico. Antes de desconectar, abre **Ajustes › Registro** (**F3**), pulsa **Copiar** o **Guardar** y busca la línea `hevc_session`:

| Campo | Qué cuenta |
|---|---|
| `original_rec_drops` | Bloques HEVC perdidos al llenarse la cola de escritura del archivo original. |
| `queue_drops` | Bloques descartados al llenarse la cola del decodificador. |
| `skipped_until_irap` | Imágenes omitidas esperando una referencia. |
| `replaced_before_ui` | Imágenes decodificadas sustituidas antes de que la pantalla las leyera. |
| `corrupt` | Imágenes dañadas. |
| `frames_gpu` | Imágenes traídas desde la GPU. |

Son totales de la sesión. No los sumes: un bloque puede contener varias imágenes. En el resumen JSON, `review.dropped_pairs` es el mínimo conocido de descartes del MP4; `null` indica que ningún vídeo tenía contador.

## Prueba sin hardware

Descarga [oaks.csv](examples/oaks.csv?raw=true), elige **Abrir CSV…** y ve a `03:14`: 26,8 m, 74 % de batería, 74 ms de retraso. Es un vuelo simulado, solo con telemetría.

Para un ejemplo con vídeo, ejecuta el [generador](../scripts/replay-fixture.py) desde la raíz del repositorio. Necesita Python 3, FFmpeg con `libx264` (la copia incluida en `Cometa.app` no tiene ese codificador) y una carpeta nueva. En Windows usa `py -3`.

```sh
python3 scripts/replay-fixture.py review-demo
```

Abre `review-demo/test flight.csv`. Dura 25 segundos y no tiene GPS.

| Acción | Resultado esperado |
|---|---|
| En el segundo 5, cambia de **Limpia** a **Con datos**. | Franja roja arriba. La segunda añade una franja blanca abajo. |
| En **Qué pasó**, pulsa **Sin vídeo en este intervalo**. | El cursor va al centro del corte, 12,5 s. La telemetría sigue. |
| Apaga **Con las lecturas** y guarda el JSON. | Un evento `no_video` entre 10 y 15 s, sin el campo `readings`. |
| Ve al segundo 18 y guarda el SRT de **Vídeo 2**. | Franja azul. El segundo 18 del vuelo es el segundo 3 de ese vídeo. |
| Guarda otra vez con el mismo nombre y luego con otro. | El primero queda intacto; con el nombre nuevo se crea un segundo archivo. |

### Ejecutar la prueba automática

Después de `cargo test --workspace --locked`, ejecuta `python3 -X utf8 -B scripts/verify_flight_review.py`. Necesita FFmpeg con libx264 y libx265, además de FFprobe. Genera un vuelo temporal, comprueba las dos pistas de vídeo, el corte, la privacidad de lo exportado y la recuperación del HEVC, y borra los archivos. `--seconds 300` alarga la reproducción.
