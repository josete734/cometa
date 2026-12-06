"""Carga y detección de copas de árbol."""

from __future__ import annotations

import json
from dataclasses import dataclass
from pathlib import Path


@dataclass
class Crown:
    """Una copa detectada, con su salud y su geometría geográfica opcional."""

    id: int
    bbox_px: tuple[float, float, float, float]
    score: float
    ndvi_mean: float | None = None
    ndvi_p25: float | None = None
    exg_mean: float | None = None
    health_score: float | None = None
    vigor: str | None = None
    polygon: list[list[float]] | None = None
    center_lon: float | None = None
    center_lat: float | None = None
    area_m2: float | None = None


def load_predictions(path: str | Path, min_score: float = 0.30) -> list[Crown]:
    """Lee un JSON de detecciones (DeepForest o formato propio)."""
    source = Path(path)
    data = json.loads(source.read_text(encoding="utf-8"))
    if isinstance(data, dict):
        detections = data.get("detections", data.get("predictions", data.get("boxes", [])))
    elif isinstance(data, list):
        detections = data
    else:
        raise ValueError(f"Formato de predicciones no reconocido: {source}")
    if not isinstance(detections, list):
        raise ValueError(f"El campo de detecciones no es una lista: {source}")

    crowns: list[Crown] = []
    for item in detections:
        if not isinstance(item, dict):
            continue
        try:
            score = float(item.get("score", item.get("confidence", 1.0)))
        except (TypeError, ValueError):
            score = 1.0
        if score < min_score:
            continue
        try:
            xmin = float(item["xmin"])
            ymin = float(item["ymin"])
            xmax = float(item["xmax"])
            ymax = float(item["ymax"])
        except (KeyError, TypeError, ValueError):
            continue
        if xmax <= xmin or ymax <= ymin:
            continue
        crowns.append(Crown(id=len(crowns) + 1, bbox_px=(xmin, ymin, xmax, ymax), score=score))
    return crowns


def detect_deepforest(
    rgb_path: str | Path,
    min_score: float = 0.30,
    model_name: str = "weecology/deepforest-tree",
    revision: str | None = None,
) -> list[Crown]:
    """Detecta copas con DeepForest si está instalado (dependencia opcional)."""
    try:
        from deepforest import main
    except ImportError as exc:
        raise RuntimeError("DeepForest no está instalado. Pasa --predicciones o instala deepforest.") from exc

    model = main.deepforest()
    model.load_model(model_name=model_name, revision=revision)
    frame = model.predict_image(path=str(rgb_path))
    if frame is None or frame.empty:
        return []

    crowns: list[Crown] = []
    for _, row in frame.iterrows():
        score = float(row.get("score", 0.0))
        if score < min_score:
            continue
        crowns.append(
            Crown(
                id=len(crowns) + 1,
                bbox_px=(
                    float(row["xmin"]),
                    float(row["ymin"]),
                    float(row["xmax"]),
                    float(row["ymax"]),
                ),
                score=score,
            )
        )
    return crowns
