"""Exporta MDV6-mit-yolov9-c (MegaDetector V6 MIT, MIT) a ONNX para Cometa.

Entrada  "images" [1,3,640,640] float32 0..1 (letterbox 114/255, CHW) igual que
         el modelo propio.
Salida   "output0" [1,300,6] float32 filas x1,y1,x2,y2,conf,cls en píxeles del
         canvas 640 (cls: 0 animal, 1 person, 2 vehicle). NMS class-aware
         (iou 0.5) y top-k 300 dentro del grafo: el post-proceso de Cometa no cambia.

Requisito: la primera carga de PytorchWildlife descarga los pesos desde Zenodo
(registro 15398270) a ~/.cache/torch/hub/checkpoints/.
"""

import warnings

warnings.filterwarnings("ignore")

import torch
from PytorchWildlife.models.detection.yolo_mit.megadetectorv6_mit import (
    MegaDetectorV6MIT,
)

OUT = "cometa-rs/models/megadetector-mit.onnx"
TOP_K = 300
NMS_IOU = 0.5
CLASS_OFFSET = 1000.0  # > diagonal del canvas: clases distintas nunca solapan


def iou_matrix(a: torch.Tensor, b: torch.Tensor) -> torch.Tensor:
    lt = torch.maximum(a[:, None, :2], b[None, :, :2])
    rb = torch.minimum(a[:, None, 2:], b[None, :, 2:])
    wh = (rb - lt).clamp(min=0)
    inter = wh[..., 0] * wh[..., 1]
    area_a = (a[:, 2] - a[:, 0]).clamp(min=0) * (a[:, 3] - a[:, 1]).clamp(min=0)
    area_b = (b[:, 2] - b[:, 0]).clamp(min=0) * (b[:, 3] - b[:, 1]).clamp(min=0)
    union = (area_a[:, None] + area_b[None, :] - inter).clamp(min=1e-9)
    return inter / union


class ExportWrapper(torch.nn.Module):
    def __init__(self, model, converter):
        super().__init__()
        self.model = model
        self.converter = converter

    def forward(self, images: torch.Tensor) -> torch.Tensor:
        predict = self.model(images)
        pred_cls, _anc, pred_box = self.converter(predict["Main"])[:3]
        # Vec2Box: pred_cls logits [B,N,3]; pred_box xyxy en px del canvas [B,N,4]
        scores = pred_cls.sigmoid()[0]  # [N,3]
        cls_conf, cls_idx = scores.max(dim=-1)  # [N]
        conf, order = cls_conf.topk(TOP_K)  # [K] desc
        boxes = pred_box[0][order]  # [K,4]
        cls = cls_idx[order].float()  # [K]
        # offset por clase: cajas de clases distintas no solapan
        off = cls * CLASS_OFFSET
        boxes_off = boxes + off[:, None]
        ov = iou_matrix(boxes_off, boxes_off)  # [K,K]
        idx = torch.arange(TOP_K)
        # j suprime a i si solapa (misma clase, implicito en el offset) y gana en score
        better = (conf[None, :] > conf[:, None]) | (
            (conf[None, :] == conf[:, None]) & (idx[None, :] > idx[:, None])
        )
        suppressed = ((ov > NMS_IOU) & better).any(dim=1)
        conf = conf.masked_fill(suppressed, 0.0)
        return torch.cat([boxes, conf[:, None], cls[:, None]], dim=-1).unsqueeze(0)


def main():
    det = MegaDetectorV6MIT(device="cpu", pretrained=True, version="MDV6-mit-yolov9-c")
    det._load_model(weights=det.weights, device=det.device, url=det.url)
    n_params = sum(p.numel() for p in det.model.parameters())
    print(f"params: {n_params:,}")

    wrapper = ExportWrapper(det.model.eval().cpu(), det.converter).eval()
    dummy = torch.zeros(1, 3, 640, 640)
    with torch.no_grad():
        rows = wrapper(dummy)
        assert tuple(rows.shape) == (1, TOP_K, 6)
        torch.onnx.export(
            wrapper,
            (dummy,),
            OUT,
            input_names=["images"],
            output_names=["output0"],
            opset_version=17,
            do_constant_folding=True,
        )
    print("export ok:", OUT)


if __name__ == "__main__":
    main()
