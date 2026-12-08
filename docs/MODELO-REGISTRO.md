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

## MegaDetector V6 MIT (`megadetector-mit.onnx`)

Variante MIT del zoológico oficial: https://github.com/microsoft/MegaDetector
(model zoo: https://microsoft.github.io/MegaDetector/model_zoo/). Los pesos
`MDV6-mit-yolov9-c` (9.7M params) se descargan solos desde Zenodo la primera
vez que PytorchWildlife los carga.

1. Preparar el entorno (Python 3.10+):

   ```bash
   pip install PytorchWildlife onnx onnxruntime pillow
   ```

2. Exportar con el wrapper de PytorchWildlife. El modelo MIT	YOLOv9 necesita
   el `rev_tensor` de su transform, así que se envuelve el forward:

   ```python
   import torch
   from PIL import Image
   from PytorchWildlife.models.detection.yolo_mit.megadetectorv6_mit import MegaDetectorV6MIT

   detector = MegaDetectorV6MIT(device="cpu", pretrained=True, version="MDV6-mit-yolov9-c")
   detector._load_model(weights=detector.weights, device=detector.device, url=detector.url)

   class ExportWrapper(torch.nn.Module):
       """Expone (clase, caja) en el orden que espera el post-proceso de Cometa."""
       def __init__(self, model, converter):
           super().__init__()
           self.model = model
           self.converter = converter

       def forward(self, images, rev_tensor):
           predict = self.model(images)
           prediction = self.converter(predict["Main"])
           pred_class, _anchor, pred_bbox = prediction[:3]
           if rev_tensor is not None:
               scale = rev_tensor[:, 0:1, None]
               offset = rev_tensor[:, None, 1:]
               pred_bbox = (pred_bbox - offset) / scale
           return pred_class, pred_bbox

   model = ExportWrapper(detector.model, detector.converter).eval().cpu()

   image = Image.new("RGB", (640, 640))
   image_tensor, _, rev_tensor = detector.transform(image)

   with torch.no_grad():
       torch.onnx.export(
           model,
           (image_tensor.unsqueeze(0), rev_tensor.unsqueeze(0)),
           "megadetector-mit.onnx",
           input_names=["images", "rev_tensor"],
           output_names=["scores", "boxes"],
           dynamic_axes={
               "images": {0: "batch"},
               "rev_tensor": {0: "batch"},
               "scores": {0: "batch", 1: "candidates"},
               "boxes": {0: "batch", 1: "candidates"},
           },
           opset_version=17,
           do_constant_folding=True,
       )
   ```

3. Validar la salida contra PyTorch (mismas cajas ±1 px en una foto de prueba)
   y copiar el ONNX a `models/megadetector-mit.onnx` junto al exe (o al HF
   privado para repartirlo).

Alternativa sin exportar a mano: hay ONNX comunitario de la variante
YOLOv9 compacta en Zenodo (`MDV6-yolov9-c.onnx`, CC-BY-4.0, pesos AGPL —
verificar la licencia antes de redistribuir; la variante MIT es la del
wrapper de arriba).

## DroneMegaDetector / RF-DETR (`rfdetr-medium.onnx`)

Pesos oficiales (MIT): https://github.com/ConservationDronesAI/DroneMegaDetector
(descarga directa: `releases/download/v1.1/DroneMegaDetector_RFDETRMedium_2026.10.04.pth`).
RF-DETR trae exportación ONNX nativa en su paquete:

1. Preparar e importar:

   ```bash
   pip install rfdetr onnx onnxruntime pillow
   curl -LO https://github.com/ConservationDronesAI/DroneMegaDetector/releases/download/v1.1/DroneMegaDetector_RFDETRMedium_2026.10.04.pth
   ```

2. Cargar el checkpoint y exportar (RF-DETR reescribe el head para ONNX):

   ```python
   from rfdetr import RFDETRMedium

   model = RFDETRMedium()
   model.load("DroneMegaDetector_RFDETRMedium_2026.10.04.pth")
   model.export(format="onnx")  # → output/inference_model.onnx
   ```

3. Renombrar `output/inference_model.onnx` a `rfdetr-medium.onnx` y colocarlo
   en `models/`. Ojo: el grafo devuelve tensores crudos (`dets` =
   pred_boxes normalizados `cxcywh`, `labels` = logits sin activar y con
   slot de fondo; con 3 clases hay 4 slots). El post-proceso de Cometa para
   esta variante decodifica por nombre de salida y aplica sigmoid; la
   implementación de referencia está en
   https://rfdetr.roboflow.com/latest/exports/onnx/.

4. Validar con `inference-demo.py` del repo oficial y una imagen aérea de
   50-120 m (rango de entrenamiento); luego validar el ONNX contra el .pth.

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
