# Registro de modelos FAUNA

Los modelos de detección viven en `models/` junto al ejecutable. El modelo
propio (`poc-m640-fp16.onnx`, YOLO26m afinado en BAMBI) se distribuye con la
app; los alternativos hay que obtenerlos una vez a mano: los pesos oficiales
son PyTorch (`.pth`/`.ckpt`) y Cometa ejecuta ONNX. Este documento recoge el
proceso verificado para cada uno.

## Variantes y archivos esperados

| `fauna_model` (settings.json) | Archivo en `models/` | Fuente | Licencia | Clases |
|---|---|---|---|---|
| `Own` (por defecto) | `poc-m640-fp16.onnx` | entrenamiento propio | propia | animal (1 clase) |
| `MegaDetectorMit` | `megadetector-mit.onnx` | MDV6-mit-yolov9-c | MIT | 0: animal · 1: person · 2: vehicle |
| `DroneMegaDetector` | `rfdetr-medium.onnx` | RF-DETR Medium | MIT | 0: person · 1: animal · 2: vehicle |

Ambos alternativos comparten el post-proceso de Cometa (confianza, cooldown,
fusión GPS, fotos): solo cambia el ONNX y el mapa de clases que produce cada
modelo, ya resuelto en el encabezado `model=` del JSON de avistamiento.

## Modelos alternativos: exportado y verificado (8-dic-2026)

Los dos ONNX están **exportados, verificados y subidos** a HF privado
`joseye734/cometa-detector` (el plan decía `josete734/cometa-detector`, pero
ese namespace no existe; el token es del usuario real `joseye734`). También en
`models/` local (fuera de git: bloat). Scripts de export en `scripts/`.

| Archivo | Origen | Licencia | Params | Tamaño | SHA-256 |
|---|---|---|---|---|---|
| `megadetector-mit.onnx` | MDV6-mit-yolov9-c (Zenodo 15398270, vía PytorchWildlife) | MIT | 9.744.978 | 2,4 MB | `fa3c9d7613e13a0b8554281a9b8af185876aa08609cffede6d74741e410965fa` |
| `rfdetr-medium.onnx` | DroneMegaDetector RF-DETR Medium v1.1 (GitHub ConservationDronesAI) | MIT | 35.334.368 | 135 MB | `10cfbb117acd69dc2c2d0456836d3208f7c80e3931e2aed58e5674ed1c9f3f86` |

Clases: MDV6 0=animal/1=person/2=vehicle; RF-DETR 0=person/1=animal/2=vehicle.
Ambos [1,3,640,640] → [1,300,6] (x1,y1,x2,y2,conf,cls en px del canvas 640).

Diferencia clave de preprocesado (implementada en `detect.rs`):
- **MDV6 (YOLOv9)**: letterbox 114 como el modelo propio.
- **RF-DETR**: frame **estirado** a 640×640 sin letterbox (preproceso oficial
  `RFDETR.predict()`; normalización ImageNet DENTRO del ONNX). Con letterbox
  la confianza cae un ~30%: el checkpoint se entrenó con resize directo.

Latencia CPU M-series (4 hilos ORT): MDV6 p50 148 ms / p95 184 ms;
RF-DETR p50 346 ms / p95 528 ms (nativo 1280: 2210 ms). Paridad PyTorch↔ONNX
verificada: diff 0.0 con el mismo tensor en ambos.

## MegaDetector V6 MIT (`megadetector-mit.onnx`)

Variante MIT del zoológico oficial: https://github.com/microsoft/MegaDetector
(model zoo: https://microsoft.github.io/MegaDetector/model_zoo/). Los pesos
`MDV6-mit-yolov9-c` (9,7M params, MIT) se descargan solos desde Zenodo
(registro 15398270) la primera vez que PytorchWildlife los carga. **Exportado
y verificado el 8-dic-2026** — proceso y resultado en la sección «Modelos
alternativos» de arriba; script regeneration:

```bash
modelenv/bin/python scripts/export_mdv6_mit.py
```

El script envuelve `Vec2Box`+sigmoid+NMS class-aware (iou 0.5, top-k 300) en
el grafo, así la salida [1,300,6] en píxeles del canvas la consume el mismo
`postprocess` de Cometa sin cambios. NO hace falta `rev_tensor`: el letterbox
de Cometa (114/255, isotrópico) coincide con el de PytorchWildlife y las
coordenadas canvas→frame se resuelven en Rust como siempre (el rev_tensor de
PW solo un-letterboxa dentro del wrapper; Cometa ya lo hace en postprocess).

Alternativa NO usada: ONNX comunitario en Zenodo (`MDV6-yolov9-c.onnx`,
CC-BY-4.0, pesos AGPL — verificar licencia antes de redistribuir).

## DroneMegaDetector / RF-DETR (`rfdetr-medium.onnx`)

Pesos oficiales (MIT): https://github.com/ConservationDronesAI/DroneMegaDetector
(descarga directa: `releases/download/v1.1/DroneMegaDetector_RFDETRMedium_2026.10.04.pth`).

**Exportado y verificado el 8-dic-2026** — proceso en «Modelos alternativos»
abajo; script:

```bash
modelenv/bin/python scripts/export_rfdetr.py
```

La export nativa `RFDETRMedium().export()` de rfdetr 1.9 deja DOS salidas
crudas (`dets` cxcywh normalizado, `labels` logits con slot de fondo) y exige
un decodificador externo; para que Cometa siga usando su postprocess de una
sola salida, el script envuelve LWDETR con normalización ImageNet + sigmoid +
top-k 300 dentro del grafo y escala a píxeles del canvas 640.

OJO: el preprocesado del checkpoint NO es letterbox sino resize directo
(estira el frame a 640×640, verificado contra el `predict()` oficial del repo
DMD y su resolución nativa leída del checkpoint, 1280). Desde el manifest se
declara como `"preprocess": "stretch_imagenet_in_graph"`; el prefijo `rfdetr`
del nombre ya solo se usa como compatibilidad cuando no hay manifest.

## Comprobación en Cometa

Tras colocar el ONNX en `models/`:

1. Abre FAUNA (F6) → el selector «Modelo de detección» muestra la variante
   con su nombre completo en vez de «onnx no descargado».
2. Selecciona la variante: recarga perezosa en segundo plano; el badge del
   HUD pasa a `FAUNA · MDV6-mit` (o `RF-DETR`).
3. Marca un avistamiento: el JSON (`000.json`) debe llevar
   `"model": "MDV6-mit-yolov9-c"` (o `"rfdetr-medium"`).

Las rutas se pueden sobreescribir con las env vars `COMETA_MODEL`
(YOLO propio), `COMETA_MODEL_MDV6_MIT_YOLOV9_C` (MegaDetector MIT) y
`COMETA_MODEL_RFDETR_MEDIUM` (RF-DETR).


---

# Añade tu modelo

Desde el 9-dic-2026 el catálogo vive en **`models/manifest.json`** (fuente de
verdad). Añadir un modelo **no requiere recompilar**: se copia el `.onnx` a
`models/`, se añade su entrada y se reinicia la app.

## Campos

| Campo | Obligatorio | Qué es |
|---|---|---|
| `id` | sí | Identificador estable. Es el que se guarda en ajustes y en el JSON del avistamiento: **no lo cambies** si ya hay datos. |
| `display_name` | sí | Lo que ve el piloto. |
| `file` | sí | Nombre del `.onnx` dentro de `models/`. |
| `sha256` | recomendado | Integridad. Si no coincide, el modelo se marca **no disponible** con motivo, no se intenta volar con él. |
| `size_bytes` | opcional | Comprobación rápida antes del hash. |
| `task` | sí | `detect` (cajas), `point-detect` (puntos), `classify` (recorte). |
| `classes` | sí en `detect` | **En el orden de salida del modelo**: el índice es el class id. Reordenarlas cambia lo que detecta. |
| `imgsz` | sí | Tamaño de entrada del ONNX. |
| `conf_threshold` | no (0.25) | Umbral por defecto del modelo. |
| `preprocess` | sí | `letterbox114` o `stretch_imagenet_in_graph`. Enum cerrado: no se adivina por el nombre. |
| `output_format` | no | Informativo para el post-proceso (`yolo-end2end`, `rfdetr`, `point`, `logits`). |
| `providers` | no | Precedencia: el primero que cargue gana. Por defecto `["directml","cpu"]`. |
| `default` | no | El que se precarga al arrancar. **Uno solo.** |
| `license` | recomendado | Licencia **de los pesos** (ver abajo). |

Un campo desconocido o mal escrito es **error al parsear**: mejor fallar que
cargar con el preproceso equivocado.

## Calcular el sha256

```bash
# macOS
shasum -a 256 models/mi-modelo.onnx | cut -d' ' -f1
# Linux
sha256sum models/mi-modelo.onnx | cut -d' ' -f1
# Windows (PowerShell)
Get-FileHash models\mi-modelo.onnx -Algorithm SHA256 | Select -Expand Hash
```

Cópialo en `"sha256"` (minúsculas; la comparación ignora mayúsculas).

## Comprobar que quedó bien

1. Abre FAUNA (F6): el modelo aparece con su `display_name`.
2. Si el fichero falta o el hash no cuadra, el selector lo marca con el motivo
   (`falta el fichero`, `sha256 no coincide…`) y **la app sigue funcionando**.
3. Con el modelo seleccionado, el badge del HUD y el JSON del avistamiento
   deben llevar el `id`.

## Licencia de los pesos — IMPORTANTE

La licencia del **código** no basta: los pesos heredan la de su origen.

| Origen | Licencia | Consecuencia |
|---|---|---|
| YOLO26 / Ultralytics | **AGPL-3.0** (Ultralytics lo dice explícitamente: cubre también los modelos producidos por su entrenamiento) | Si un peso así viaja con el repo, **todo el proyecto debe ser AGPL-3.0** |
| RF-DETR / RT-DETR / D-FINE | Apache-2.0 | Permite cerrar código |
| MegaDetector (V6 MIT) | MIT | Permite cerrar código |

El patrón que usan Frigate y Viseron para no arrastrar la AGPL: **código con
licencia permisiva y pesos descargados en runtime** (no embebidos en el repo),
cada uno con la licencia de su origen.

Decisión pendiente de José. El manifest ya lleva `license` por modelo para que
sea un cambio de dato, no de código.

## Variables de entorno

- `COMETA_MODELS_DIR` — carpeta de modelos (por defecto `models/` junto al exe).
- `COMETA_MANIFEST` — ruta alternativa del manifest.
- `COMETA_MODEL` / `COMETA_MODEL_<ID>` — compatibilidad: fuerzan el fichero de
  un modelo concreto aunque el manifest diga otra cosa.
