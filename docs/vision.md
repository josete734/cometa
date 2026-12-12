# Visión (FAUNA)

La pestaña **VISIÓN** (atajo **F2**) ejecuta un detector ONNX sobre el vídeo en vivo y guarda foto, posición y JSON de cada avistamiento. En el código y en documentos antiguos se sigue llamando FAUNA.

![Pestaña VISIÓN](img/vision-ajustes.jpg)

> **Estado: experimental.** Está apagada por defecto. Al activarla desde la pestaña VISIÓN, Cometa avisa «YOLO experimental: revisa cada aviso»; el cubo del raíl solo muestra «Visión encendida». Revisa cada detección a mano.

## Qué hace y qué no

- **Informa, nunca toca el vuelo.** La detección solo dibuja cajas, avisa y guarda avistamientos. No envía órdenes al dron ni cambia sticks, modos o seguridad.
- Funciona sobre el vídeo en vivo del dron y también sobre una capturadora HDMI (vídeo externo).
- Si el modelo o la biblioteca no cargan, Cometa sigue funcionando sin cajas. El motivo aparece en un chip «no disponible: …» (por ejemplo «modelo no encontrado» u «onnxruntime no carga»).
- No hay aviso sonoro. El ajuste `detect_sound` existe en `settings.json`, pero ningún código lo usa.
- El asistente (F7) no ve imágenes ni controla nada, pero si lo activas recibe en su contexto un resumen en texto de los últimos 10 avistamientos (con posición aproximada) y lo envía a tu proveedor LLM.

## Qué necesitas y dónde ponerlo

La release de Cometa publica solo `cometa.exe` y su `.sha256`. **No incluye ni modelos ni bibliotecas de inferencia.** Hay que colocarlos a mano.

| Qué | Dónde |
|---|---|
| ONNX Runtime | `onnxruntime.dll` (Windows) o `libonnxruntime.dylib` junto al exe, o la ruta indicada en la variable `ORT_DYLIB_PATH` |
| DirectML (Windows, opcional) | `DirectML.dll` junto al exe |
| Modelos `.onnx` | carpeta `models/` junto al exe (se cambia con `COMETA_MODELS_DIR`) |
| Catálogo | `models/manifest.json` (se cambia con `COMETA_MANIFEST`) |
| Modelo heredado (por defecto sin selección) | `models/poc-m640-fp16.onnx` (se cambia con `COMETA_MODEL`) |

Notas:

- **DirectML / CPU.** En Windows Cometa abre la sesión con DirectML; si no puede abrirla, recae en CPU. Un fallo durante el calentamiento no se reintenta en CPU y deja el modelo «no disponible: …». Fuera de Windows solo hay CPU. Ajustes › Sistema › Acerca de lista qué bibliotecas y modelos encuentra (solo mira junto al exe; no refleja `ORT_DYLIB_PATH`).
- **El manifest tampoco va en la release.** Sin `models/manifest.json`, Cometa usa un catálogo de respaldo con tres modelos (`yolo26m-bambi`, `megadetector-mit`, `rfdetr-medium`). Los identificadores del catálogo completo (`m1-vigilancia`, `m2-copas`…) no existen en ese caso y el cambio de modo no cambia de motor.
- **Actualizar no toca nada de esto.** ACTUALIZAR sustituye solo el exe; las bibliotecas y los modelos se reinstalan a mano.
- Cometa no descarga modelos. Los pesos se obtienen de sus proyectos de origen y se exportan a ONNX a mano (ver [MODELO-REGISTRO.md](MODELO-REGISTRO.md)).

### Formato del modelo

- ONNX con entrada llamada `images` y tensor `[1, 3, imgsz, imgsz]`.
- Salida esperada `[1, 300, 6]`: `x1, y1, x2, y2, conf, clase`, en píxeles del lienzo y **sin NMS** (el modelo debe traerlo dentro).
- Preprocesado, elegible por modelo en el manifest: `letterbox114` (letterbox con relleno 114, división /255) o `stretch_imagenet_in_graph` (estirado a `imgsz × imgsz`, con la normalización ImageNet dentro del ONNX; es el caso de RF-DETR).
- El manifest rechaza campos desconocidos. Si `manifest.json` existe pero es inválido, se ignora y el aviso «manifest ignorado: …» aparece en VISIÓN › Avanzado · umbral (plegado por defecto). Los cambios del manifest exigen reiniciar.
- Si el manifest declara `sha256` o `size_bytes`, Cometa los comprueba y marca el modelo como no disponible si no coinciden. En el manifest actual valen `null` (sin comprobación).

El esquema completo del manifest, cómo añadir un modelo y las consideraciones de licencia están en [MODELO-REGISTRO.md](MODELO-REGISTRO.md).

## Ajustes

| Ajuste | Dónde | Por defecto |
|---|---|---|
| Activar detección | VISIÓN (o el cubo VISIÓN del raíl izquierdo) | apagada |
| Umbral de confianza | VISIÓN › Avanzado · umbral (rango 0,05–0,95, paso 0,05) | 0,25 |
| Vibración del mando al avistar | VISIÓN | activada (depende de que el mando la soporte) |
| Modo de detección | VISIÓN | Vigilancia |
| Modelos activos | VISIÓN (tarjetas con ✓; se pueden marcar varios) | ninguno marcado: arranca con el modelo heredado `poc-m640-fp16.onnx` (`COMETA_MODEL`) hasta que elijas un modo o un modelo |

Modos: **Vigilancia** (personas, animales, vehículos), **Censo** (copas y especie) e **Incendio** (fuego y humo). El modo elige el modelo por defecto y **filtra qué cajas se dibujan**; no filtra los avistamientos (ver «Límites»).

Con varios modelos marcados, las cajas se suman en el mismo lienzo. Cada uno recibe menos análisis por segundo, no más.

También hay un botón **MARCAR AVISTAMIENTO**, que guarda la foto del fotograma actual con las cajas vigentes (origen `manual`, confianza 1,0). Está desactivado sin vídeo.

## Pipeline

1. **Fotograma.** Se toma siempre el fotograma vigente, sin cola, a unos 12 Hz como objetivo. El chip muestra los fps reales.
2. **Letterbox.** Se reescala al `imgsz` del modelo (o se estira, según su preprocesado).
3. **ONNX.** Inferencia con DirectML o CPU. Las inferencias del proceso se serializan con un cerrojo global. Si ningún modelo carga al activar la detección, queda «no disponible: motivo». Un fallo de inferencia en marcha no se avisa: ese modelo devuelve cero cajas.
4. **Filtro.** Se descartan las cajas por debajo del umbral y se recortan al fotograma.
5. **Confirmación N de M.** Una detección se confirma cuando aparece en **3 de las últimas 5 inferencias**. Las cajas se asocian por IoU ≥ 0,3 o, si no, por distancia entre centros. Un encuentro sin verse durante 8 s se cierra, y uno confirmado que reaparece dentro de esa gracia no genera aviso nuevo.
6. **Fusión por distancia.** Un encuentro nuevo con GPS se fusiona con uno cerrado a ≤ 15 m (haversine) y ≤ 90 s. Sin posición no hay fusión por distancia.
7. **Registro.** Al confirmar, Cometa guarda foto con cajas, miniatura y JSON, muestra el aviso «VISIÓN: N avistamiento(s) · foto guardada» y hace vibrar el mando. En una fusión, solo se reemplaza la foto si la confianza nueva es mayor.

## Dónde se guarda

Todo cuelga de la carpeta de datos de vuelo. Su prioridad es: ajuste manual (`flights_dir_override`) → variable `COMETA_FLIGHTS` → primera unidad extraíble (`<unidad>\cometa`) → `Documentos\cometa-rs` (Windows) o `~/.cometa-rs` (o `COMETA_HOME` si está definida). `<unidad>\cometa` es solo Windows.

```
<carpeta de vuelo>/
└── avistamientos/
    └── <sesión AAAA-MM-DD_HHMMSS>/
        ├── 001.png        foto con las cajas pintadas (ámbar: auto, blanco: manual)
        ├── 001-mini.png   miniatura 176×112
        └── 001.json       id, session, ts, lat, lon, height_m, conf,
                           threshold, source, model, frame [w,h], boxes
```

- `lat` y `lon` solo se guardan si la telemetría trae coordenadas distintas de 0 y dentro de rango (no se comprueba el nº de satélites); si no, el JSON lleva `null` y el toast del aviso manual dice «#NNN marcado · sin GPS».
- Las escrituras son atómicas (fichero temporal y renombrado), en un hilo aparte.
- El campo `model` del JSON no es fiable con los modelos del manifest: los avistamientos automáticos toman el nombre del enumerado de respaldo y los manuales guardan siempre «YOLO».
- Dentro de la app solo hay una **lista de texto** de la sesión actual (REPLAY › Avistamientos de la sesión: `#id · fecha hora · conf · lat, lon (o sin GPS) · origen`). No hay galería con miniaturas ni histórico entre sesiones.

## Límites

- **Experimental.** El repositorio no incluye pesos ni métricas de ningún modelo; no hay validación de aciertos con el dron real. No cuentes con una tasa de aciertos concreta.
- **Filtro de clase 0.** Con modelos de varias clases, el post-proceso conserva solo la clase de índice 0. Con `megadetector-mit` (clase 0 = animal) encaja. Con un modelo multiclase como el `m1-vigilancia` del manifest (clase 0 = persona) solo se conservarían personas, lo que contradice los modos Vigilancia e Incendio. No está verificado con el modelo real.
- **Los modos solo filtran el dibujo.** El rastreo y los avistamientos reciben todas las cajas del detector, así que una clase oculta por el modo puede igualmente guardar un avistamiento.
- **Censo de copas, especie y salud (M2, M3, M4) no están implementados.** El manifest los declara, pero no hay código para puntos ni para clasificación sobre recorte: se ejecutarían como detectores de cajas. Tampoco hay ningún `.onnx` de ellos en el repositorio.
- **Calentamiento fijo a 640×640.** Un modelo con otro tamaño de entrada puede fallar en el calentamiento.
- **Sin sonido.** Solo toast y vibración.
- **Licencias de los pesos.** Cada modelo trae la suya (por ejemplo YOLO de Ultralytics es AGPL-3.0; MegaDetector, MIT). Cometa es GPL-3.0-only y no distribuye pesos. Consulta [MODELO-REGISTRO.md](MODELO-REGISTRO.md) y [THIRD-PARTY.md](../THIRD-PARTY.md) antes de redistribuir ninguno.

## Demo

Con `cometa.exe --demo` la detección usa un detector sintético (una o dos cajas animadas) que no necesita modelo ni bibliotecas. Sirve para ver la interfaz, no para evaluar un modelo.

## Más información

- [uso.md](uso.md): recorrido de la interfaz.
- [MODELO-REGISTRO.md](MODELO-REGISTRO.md): manifest, modelos y licencias.
- [instalar.md](instalar.md): qué archivos van junto al exe.
