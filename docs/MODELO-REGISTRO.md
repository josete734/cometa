# Registro de modelos

Qué modelos de detección conoce Cometa, de dónde vienen, con qué licencia y cómo añadir uno propio. La detección está en la pestaña **VISIÓN** (F2), es **experimental** y viene **apagada** por defecto.

## Lo que hay que saber antes

- **Cometa no incluye modelos.** La release publica solo `cometa.exe` y `cometa.exe.sha256`: ni los `.onnx`, ni `models/manifest.json`, ni `onnxruntime.dll` ni `DirectML.dll`. Hay que colocarlos a mano junto al ejecutable. ACTUALIZAR solo cambia el exe.
- Los modelos viven en `models/` junto al ejecutable (`COMETA_MODELS_DIR` cambia la carpeta). `models/manifest.json` está versionado; el repo no tiene ningún `.onnx` (ni las releases los incluyen).
- Si el modelo o la DLL de ONNX Runtime no cargan, la app sigue funcionando y no se dibuja ninguna caja. Con la detección activada, el chip de VISIÓN muestra «no disponible: <motivo>»; una tarjeta de modelo con fichero ausente o hash distinto aparece deshabilitada con el motivo en su subtítulo.
- El motor es ONNX Runtime: DirectML en Windows, con CPU como alternativa si falla; fuera de Windows, solo CPU.

## Catálogo (`models/manifest.json`)

El manifest (versión 1) declara seis entradas. Ninguna lleva `sha256` ni `size_bytes` rellenos (`null`), así que hoy no hay comprobación de integridad automática para ellas.

| `id` | Archivo | Tarea | Clases (orden del manifest) | Entrada | Umbral (declarativo) | Preproceso | Proveedores | Licencia declarada |
|---|---|---|---|---|---|---|---|---|
| `m1-vigilancia` | `m1-vigilancia.onnx` | detect | persona, animal, vehiculo, fuego, humo | 640 | 0.25 | `letterbox114` | directml, cpu | AGPL-3.0 (Ultralytics YOLO26: cubre también los pesos entrenados) |
| `megadetector-mit` | `megadetector-mit.onnx` | detect | animal, person, vehicle | 640 | 0.25 | `letterbox114` | directml, cpu | MIT |
| `rfdetr-medium` | `rfdetr-medium.onnx` | detect | animal, person, vehicle | 640 | 0.25 | `stretch_imagenet_in_graph` | directml, cpu | Apache-2.0 (según el manifest) |
| `m2-copas` | `m2-copas.onnx` | point-detect | copa | 1024 | 0.30 | `letterbox114` | cpu | Apache-2.0 |
| `m3-especie` | `m3-especie.onnx` | classify | pino, encina, roble, alcornoque, otra | 224 | 0.40 | `stretch_imagenet_in_graph` | cpu | Apache-2.0 |
| `m4-salud` | `m4-salud.onnx` | classify | sano, estresado, seco | 224 | 0.40 | `stretch_imagenet_in_graph` | cpu | Apache-2.0 |

La marca `default` del manifest no precarga nada al arrancar: con ajustes nuevos no se carga ningún modelo del manifest (se usa el heredado `poc-m640-fp16.onnx`) hasta que eliges uno en VISIÓN. La columna «Umbral» no se aplica hoy (ver `conf_threshold`).

Si falta `models/manifest.json`, Cometa usa un manifest embebido de respaldo con tres modelos: `yolo26m-bambi` (`poc-m640-fp16.onnx`, una sola clase «animal», AGPL-3.0), `megadetector-mit` y `rfdetr-medium`. Con ese respaldo **no existen** los ids `m1-vigilancia` ni `m2-copas`, y el cambio de modo (Censo/Incendio) no cambia de motor.

### Qué está operativo y qué no

- **Operativos como detectores de cajas** (si tienes el `.onnx`): `megadetector-mit` y `rfdetr-medium` (los dos exportados y verificados, ver abajo) y, en el respaldo, `yolo26m-bambi`.
- **M1 (`m1-vigilancia`)**: es el modelo por defecto del manifest, pero no hay ningún `.onnx` suyo en el repo ni se ha verificado su orden real de clases (ver «Limitaciones conocidas»).
- **M2, M3 y M4 están solo declarados.** Las tareas `point-detect` y `classify` no tienen implementación: el código las ejecuta igual que un detector de cajas `[1,300,6]`. Censo de copas, especie y salud del árbol **no son operativos en VISIÓN** (ONNX en vivo). El análisis forestal offline es `cometa forest analizar`, que toma predicciones en JSON, no los modelos M2-M4.

## Modos de VISIÓN

El modo elige el modelo por defecto y filtra qué cajas se **dibujan** (no cambia lo que se guarda como avistamiento).

| Modo | Muestra | Modelo por defecto |
|---|---|---|
| Vigilancia (por defecto) | personas, animales y vehículos | `m1-vigilancia` |
| Censo | copas de árbol y especie | `m2-copas` |
| Incendio | fuego y humo | `m1-vigilancia` |

Se pueden marcar varios motores a la vez: las cajas se suman en el mismo lienzo (con la limitación de clases de «Limitaciones conocidas»). No hay más análisis por segundo, solo menos de cada motor.

## Modelos exportados y verificados (8-dic-2026)

Los dos ONNX alternativos se exportaron desde PyTorch (los pesos oficiales son `.pth`/`.ckpt` y Cometa ejecuta ONNX). Los scripts de exportación están en `scripts/`. Las cifras de esta sección (hashes, parámetros, tamaños, paridad, latencias) las midió el autor y no tienen registro ni log en el repo: no son verificables desde aquí.

| Archivo | Origen | Licencia | Params | Tamaño | SHA-256 |
|---|---|---|---|---|---|
| `megadetector-mit.onnx` | MDV6-mit-yolov9-c (Zenodo 15398270, vía PytorchWildlife) | MIT | 9.744.978 | sin verificar | `fa3c9d7613e13a0b8554281a9b8af185876aa08609cffede6d74741e410965fa` |
| `rfdetr-medium.onnx` | DroneMegaDetector RF-DETR Medium v1.1 (GitHub ConservationDronesAI) | MIT según las notas de exportación; Apache-2.0 en el manifest (sin resolver) | 35.334.368 | 135 MB | `10cfbb117acd69dc2c2d0456836d3208f7c80e3931e2aed58e5674ed1c9f3f86` |

Los hashes y tamaños **no están** en el manifest; cópialos allí si quieres que Cometa los compruebe.

Ambos tienen entrada `[1,3,640,640]` y salida `[1,300,6]` (x1, y1, x2, y2, conf, clase, en píxeles del canvas 640). Paridad PyTorch↔ONNX verificada: diff 0.0 con el mismo tensor.

Orden de clases según las notas de exportación: MDV6 0=animal · 1=person · 2=vehicle; RF-DETR 0=person · 1=animal · 2=vehicle (el manifest lista RF-DETR como animal, person, vehicle: ver «Limitaciones conocidas»).

Latencia medida en CPU de un Mac con chip M (4 hilos de ORT): MDV6 p50 148 ms / p95 184 ms; RF-DETR p50 346 ms / p95 528 ms (a su resolución nativa de 1280: 2210 ms). No son cifras de la app en Windows ni con DirectML.

### Preproceso

- **MDV6 (YOLOv9)**: letterbox con relleno 114/255, isotrópico.
- **RF-DETR**: el frame se **estira** a 640×640 sin letterbox, con normalización ImageNet **dentro** del ONNX (el código solo divide entre 255). Es el preproceso del `predict()` oficial; con letterbox la confianza cae en torno a un 30 %.

### MegaDetector V6 MIT

Variante MIT del zoológico oficial (https://github.com/microsoft/MegaDetector, model zoo en https://microsoft.github.io/MegaDetector/model_zoo/). Los pesos `MDV6-mit-yolov9-c` (9,7M parámetros, MIT) se descargan de Zenodo (registro 15398270) la primera vez que PytorchWildlife los carga.

```bash
modelenv/bin/python scripts/export_mdv6_mit.py
```

El script escribe en la ruta relativa fija `cometa-rs/models/megadetector-mit.onnx` (nombre antiguo de la carpeta del repo). Si tu clon se llama `cometa`, cambia `OUT` a `models/megadetector-mit.onnx` y ejecútalo desde la raíz del repo.

El script mete `Vec2Box`, sigmoid y NMS por clase (IoU 0.5, top-k 300) dentro del grafo, de modo que la salida `[1,300,6]` en píxeles del canvas la consume el mismo post-proceso de Cometa. No hace falta deshacer el letterbox en el modelo: Cometa ya resuelve canvas→frame en Rust.

Alternativa descartada: el ONNX comunitario de Zenodo (`MDV6-yolov9-c.onnx`, CC-BY-4.0, pesos AGPL); habría que verificar la licencia antes de redistribuirlo.

### DroneMegaDetector / RF-DETR Medium

Pesos oficiales: https://github.com/ConservationDronesAI/DroneMegaDetector (release v1.1, `DroneMegaDetector_RFDETRMedium_2026.10.04.pth`).

```bash
modelenv/bin/python scripts/export_rfdetr.py
```

Sale a la ruta relativa fija `cometa-rs/models/rfdetr-medium.onnx` (nombre antiguo de la carpeta del repo) y lee el `.pth` de `models_src/` relativo al directorio de trabajo (su docstring dice `../models_src/`, que no coincide con el código). Si tu clon se llama `cometa`, ajusta `OUT` a `models/rfdetr-medium.onnx` y `PTH` según dónde dejes el `.pth`.

La exportación nativa `RFDETRMedium().export()` de rfdetr 1.9 deja dos salidas crudas (`dets` en cxcywh normalizado y `labels` como logits con hueco de fondo) y exige un decodificador externo. El script envuelve LWDETR con normalización ImageNet, sigmoid y top-k 300 dentro del grafo, y escala a píxeles del canvas 640, para que Cometa use su post-proceso de una sola salida. La resolución nativa del checkpoint es 1280.

## Cómo busca Cometa los modelos

1. `models/manifest.json` (o el de `COMETA_MANIFEST`). Si está roto, se usa el embebido y se avisa («manifest ignorado: …»).
2. Para cada entrada se comprueba que exista el fichero y, si se declaran, `size_bytes` y `sha256`. Si algo no cuadra, el modelo queda **no disponible con el motivo** («falta el fichero del modelo», «sha256 no coincide (esperado …, real …)», «tamaño no coincide …») y la app sigue funcionando.
3. Las variables de modelo solo se aplican en el camino heredado (enum `FaunaModel`), que se usa cuando no hay ningún modelo del manifest elegido y disponible, no solo cuando falta el manifest. `COMETA_MODEL` (o `ALLY_NEO_MODEL`) fija el `.onnx` de `yolo26m-bambi`; `COMETA_MODEL_MDV6_MIT_YOLOV9_C` y `COMETA_MODEL_RFDETR_MEDIUM` fijan los otros dos (el sufijo es la etiqueta interna, no el `id` del manifest). Ese camino no respeta `COMETA_MODELS_DIR`: usa `models/` junto al exe.

## Añade tu modelo

Añadir una entrada al manifest no requiere recompilar: copia el `.onnx` a `models/`, añade su entrada y reinicia Cometa.

| Campo | Obligatorio | Qué es |
|---|---|---|
| `id` | sí | Identificador estable. Se guarda en ajustes: no lo cambies si ya hay datos. |
| `display_name` | sí | Nombre visible. |
| `file` | sí | Nombre del `.onnx` dentro de `models/`. |
| `sha256` | recomendado | Integridad. Si no coincide, el modelo se marca no disponible. |
| `size_bytes` | no | Comprobación rápida antes del hash. |
| `task` | sí | `detect`, `point-detect` o `classify` (las dos últimas, sin implementación propia hoy). |
| `classes` | sí en `detect` | En el orden de salida del modelo: el índice es el id de clase. |
| `imgsz` | sí | Tamaño de entrada del ONNX (distinto de 0). |
| `conf_threshold` | no (0.25) | No se aplica hoy: el umbral lo fija el ajuste global de VISIÓN (por defecto 0,25). |
| `preprocess` | sí | `letterbox114` o `stretch_imagenet_in_graph`. Enum cerrado. |
| `output_format` | no (`yolo-end2end`) | Informativo. |
| `providers` | no (`directml`, `cpu`) | Informativo hoy: Windows intenta DirectML y luego CPU; fuera de Windows, CPU. |
| `default` | no | Informativo: no se usa al arrancar. Conviene marcar uno solo (solo lo comprueba el test del manifest incluido en el repo, no el cargador). |
| `license` | recomendado | Licencia de los pesos; se muestra bajo las tarjetas al pasar el ratón o pulsar, para modelos disponibles («sin licencia» si falta). |

Un campo desconocido es un **error de parseo** (a propósito: mejor fallar que cargar con el preproceso equivocado). También es error un manifest vacío, un `id` duplicado, `imgsz` 0 o un `detect` sin clases.

El modelo debe tener entrada llamada `images` y salida `[1,300,6]` ya con NMS aplicado: Cometa no hace NMS.

Calcular el SHA-256 (en minúsculas; la comparación ignora mayúsculas):

```bash
# macOS
shasum -a 256 models/mi-modelo.onnx | cut -d' ' -f1
# Linux
sha256sum models/mi-modelo.onnx | cut -d' ' -f1
# Windows (PowerShell)
Get-FileHash models\mi-modelo.onnx -Algorithm SHA256 | Select -Expand Hash
```

Para comprobar que quedó bien, abre VISIÓN (F2): la tarjeta aparece con su `display_name`; si el modelo está disponible, el subtítulo indica tarea, tamaño y nº de clases; si falta o el hash no cuadra, queda deshabilitada y el subtítulo da el motivo.

## Licencias

La licencia del código no basta: los pesos heredan la de su origen.

| Origen | Licencia | Consecuencia |
|---|---|---|
| YOLO26 / Ultralytics (M1, `yolo26m-bambi`) | AGPL-3.0; Ultralytics indica que cubre también los modelos que produce su entrenamiento | Incluir un peso así en un repo con otra licencia plantea un conflicto de licencias que no está resuelto aquí |
| MegaDetector V6 MIT | MIT | Sin restricciones relevantes |
| RF-DETR | Apache-2.0 en el manifest; las notas de exportación daban MIT para los pesos de DroneMegaDetector | Ver «Limitaciones conocidas» |

Cometa es GPL-3.0-only. Los modelos **no** van en el repo ni en las releases (`THIRD-PARTY.md`), cada uno conserva la licencia de su origen. Distribuir pesos AGPL (M1) junto a Cometa es una cuestión legal **sin resolver**: el patrón habitual (Frigate, Viseron) es código permisivo y pesos descargados en tiempo de ejecución, cada uno con su licencia. Más detalle en [THIRD-PARTY.md](../THIRD-PARTY.md).

## Limitaciones conocidas

- **Filtro de clase 0 en modelos multiclase.** El post-proceso de los detectores con más de una clase conserva solo la clase de índice 0, pensado para «animal». Con `megadetector-mit` (0 = animal) encaja; con `m1-vigilancia` (0 = persona en el manifest) solo se conserva la clase 0: fuego, humo, animal y vehículo se descartan antes de dibujar, así que Incendio no puede funcionar hasta cambiar el filtro (confirmado en el código, `multiclass` y `ANIMAL_CLASS`).
- **Varios motores a la vez:** las clases de todos los modelos activos se fusionan en una sola lista y la UI traduce el id de clase de cada caja con ella; con modelos de órdenes distintos, los nombres y colores pueden no corresponder al modelo que produjo la caja.
- **Orden de clases de RF-DETR sin resolver:** las notas de exportación dicen 0 = person y 1 = animal; el manifest dice 0 = animal. Como el código usa la clase 0 como «animal», verifica el orden real antes de fiarte de los avisos.
- **Licencia de RF-DETR:** MIT (notas de exportación, pesos DroneMegaDetector) frente a Apache-2.0 (manifest). Confírmala en el origen antes de redistribuir.
- **Calentamiento a 640×640** para cualquier modelo, aunque `imgsz` sea 1024 o 224: un modelo de forma fija distinta podría fallar en el calentamiento.
- **El modo solo filtra el dibujo.** El seguimiento y los avistamientos reciben todas las cajas del detector; una clase oculta por el modo puede confirmar un avistamiento y guardar foto.
- **Nombre del modelo en el JSON del avistamiento:** con modelos del manifest no es fiable (los avistamientos manuales guardan siempre «YOLO»).
- **YOLO sin validar en campo.** M1 y `yolo26m-bambi` no tienen cifras de validación publicadas aquí; la detección es experimental y cada aviso debe revisarse.
- Las latencias de arriba son de CPU de Mac, no de la app en Windows. La cadencia objetivo de inferencia es 12 Hz; el chip de VISIÓN muestra los fps reales.

## Variables de entorno

- `COMETA_MODELS_DIR`: carpeta de modelos (por defecto `models/` junto al exe).
- `COMETA_MANIFEST`: ruta alternativa del manifest.
- `COMETA_MODEL` / `ALLY_NEO_MODEL` / `COMETA_MODEL_MDV6_MIT_YOLOV9_C` / `COMETA_MODEL_RFDETR_MEDIUM`: solo en el camino heredado (enum `FaunaModel`), cuando no hay modelo del manifest elegido y disponible; ese camino ignora `COMETA_MODELS_DIR`.
- `ORT_DYLIB_PATH`: ruta de la DLL de ONNX Runtime si no está junto al exe.

Ver también [vision.md](vision.md) y [README](../README.md).
