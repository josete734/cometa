"""Exporta DroneMegaDetector RF-DETR Medium (MIT) a ONNX para Cometa.

Entrada  "images" [1,3,640,640] float32 0..1 — el frame ESTIRADO a 640x640 sin
         letterbox (preproceso oficial de RFDETR.predict()); la normalización
         ImageNet va dentro del grafo.
Salida   "output0" [1,300,6] float32 filas x1,y1,x2,y2,conf,cls en píxeles del
         canvas 640 (cls: 0 person, 1 animal, 2 vehicle). Decode sigmoid+top-k
         300 dentro del grafo, igual que PostProcess de rfdetr.

Requisito: pesos DroneMegaDetector_RFDETRMedium_2026.10.04.pth (release v1.1 de
https://github.com/ConservationDronesAI/DroneMegaDetector) en ../models_src/.
"""

import warnings

warnings.filterwarnings("ignore")

import torch
from rfdetr import RFDETRMedium

PTH = "models_src/DroneMegaDetector_RFDETRMedium_2026.10.04.pth"
OUT = "cometa-rs/models/rfdetr-medium.onnx"
SIZE = 640


def main():
    m = RFDETRMedium.from_checkpoint(PTH, trust_checkpoint=True)
    net = m.model.model.eval()
    n_params = sum(p.numel() for p in net.parameters())
    print(
        f"params: {n_params:,} | nativo: {m.model.resolution}px | clases: {m.class_names}"
    )

    mean = torch.tensor([0.485, 0.456, 0.406]).view(1, 3, 1, 1)
    std = torch.tensor([0.229, 0.224, 0.225]).view(1, 3, 1, 1)

    class Wrap(torch.nn.Module):
        def __init__(self, net):
            super().__init__()
            self.net = net
            self.register_buffer("mean", mean, persistent=False)
            self.register_buffer("std", std, persistent=False)

        def forward(self, x):
            x = (x - self.mean) / self.std
            o = self.net(x)
            prob = o["pred_logits"].sigmoid()  # [1,300,4] (último slot fondo)
            B, Q, C = prob.shape
            s, idx = torch.topk(prob.reshape(B, -1), 300, dim=1)
            q, cls = idx // C, (idx % C).float()
            box = o["pred_boxes"].gather(1, q.unsqueeze(-1).expand(-1, -1, 4))
            cx, cy, w, h = box.unbind(-1)
            rows = torch.stack(
                [
                    cx * SIZE - w * SIZE / 2,
                    cy * SIZE - h * SIZE / 2,
                    cx * SIZE + w * SIZE / 2,
                    cy * SIZE + h * SIZE / 2,
                    s,
                    cls,
                ],
                dim=-1,
            )
            return rows

    wrap = Wrap(net)
    dummy = torch.zeros(1, 3, SIZE, SIZE)
    with torch.no_grad():
        assert tuple(wrap(dummy).shape) == (1, 300, 6)
        torch.onnx.export(
            wrap,
            (dummy,),
            OUT,
            input_names=["images"],
            output_names=["output0"],
            opset_version=17,
            dynamo=True,
            do_constant_folding=True,
        )
    print("export ok:", OUT)


if __name__ == "__main__":
    main()
