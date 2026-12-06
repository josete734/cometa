"""Orquestador: imagen + predicciones + índices -> análisis por árbol."""

from __future__ import annotations

import math
from dataclasses import dataclass, field
from pathlib import Path

import numpy as np
from PIL import Image

from .crowns import Crown, detect_deepforest, load_predictions
from .georef import WorldFile, crs_is_wgs84, find_world_file
from .health import crop_stats, excess_green, ndvi_proxy, percentile_rank, vigor_labels


@dataclass
class FlightAnalysis:
    """Resultado completo de un vuelo/ortofoto analizado."""

    name: str
    rgb_path: Path
    ir_path: Path | None
    world_path: Path | None
    predictions_path: Path | None
    crowns: list[Crown]
    stats: dict
    warnings: list[str] = field(default_factory=list)
    world: WorldFile | None = None

    def summary(self) -> dict:
        return {
            "name": self.name,
            "rgb": str(self.rgb_path),
            "ir": str(self.ir_path) if self.ir_path else None,
            "world": str(self.world_path) if self.world_path else None,
            "predictions": str(self.predictions_path) if self.predictions_path else None,
            "stats": self.stats,
            "warnings": self.warnings,
        }


def _load_rgb(path: str | Path) -> np.ndarray:
    with Image.open(path) as image:
        return np.asarray(image.convert("RGB"))


def _nan_stats(values: list[float | None]) -> dict[str, float | None]:
    clean = [value for value in values if value is not None and not math.isnan(value)]
    if not clean:
        return {"min": None, "median": None, "max": None}
    return {
        "min": float(np.min(clean)),
        "median": float(np.median(clean)),
        "max": float(np.max(clean)),
    }


def analyze_flight(
    rgb_path: str | Path,
    ir_path: str | Path | None = None,
    world_path: str | Path | None = None,
    predictions_path: str | Path | None = None,
    min_score: float = 0.30,
    name: str | None = None,
    detector: str = "predicciones",
) -> FlightAnalysis:
    """Analiza una ortofoto y devuelve copas con salud y georreferenciación."""
    rgb_file = Path(rgb_path)
    ir_file = Path(ir_path) if ir_path else None
    world_file = Path(world_path) if world_path else find_world_file(rgb_file)
    predictions_file = Path(predictions_path) if predictions_path else None
    warnings: list[str] = []

    rgb = _load_rgb(rgb_file)
    ir = _load_rgb(ir_file) if ir_file else None
    if ir is not None and ir.shape[:2] != rgb.shape[:2]:
        raise ValueError(
            f"RGB e IR deben tener el mismo tamaño: {rgb.shape[1]}x{rgb.shape[0]} "
            f"vs {ir.shape[1]}x{ir.shape[0]}"
        )

    if predictions_file:
        crowns = load_predictions(predictions_file, min_score=min_score)
    elif detector == "deepforest":
        crowns = detect_deepforest(rgb_file, min_score=min_score)
    else:
        raise ValueError("Pasa --predicciones o usa --detector deepforest")
    if not crowns:
        raise ValueError(f"No hay copas por encima de {min_score}: {rgb_file}")

    world = WorldFile.from_path(world_file) if world_file else None
    if world is not None:
        if crs_is_wgs84(rgb_file) is False:
            warnings.append("El .prj no parece WGS84; revisa el GeoJSON antes de usarlo.")
        for crown in crowns:
            crown.polygon = world.bbox_to_polygon(*crown.bbox_px)
            crown.center_lon, crown.center_lat = world.bbox_center(*crown.bbox_px)
            crown.area_m2 = world.bbox_area_m2(*crown.bbox_px)
    else:
        warnings.append("Sin world file: no se genera georreferenciación.")

    if ir is not None:
        ndvi = ndvi_proxy(ir)
        for crown in crowns:
            stats = crop_stats(ndvi, crown.bbox_px)
            crown.ndvi_mean = stats["mean"]
            crown.ndvi_p25 = stats["p25"]
    else:
        warnings.append("Sin infrarrojo: no se calcula NDVI; se usa ExG relativo.")

    exg = excess_green(rgb)
    for crown in crowns:
        crown.exg_mean = crop_stats(exg, crown.bbox_px)["mean"]

    index_key = "ndvi_mean" if ir is not None else "exg_mean"
    scored = [(crown, getattr(crown, index_key)) for crown in crowns]
    scored = [(crown, value) for crown, value in scored if value is not None]
    if scored:
        ranks = percentile_rank([value for _, value in scored])
        labels = vigor_labels(ranks)
        for (crown, _), rank, label in zip(scored, ranks, labels, strict=False):
            crown.health_score = float(rank)
            crown.vigor = label

    vigor_counts = {"bajo": 0, "medio": 0, "alto": 0}
    for crown in crowns:
        if crown.vigor in vigor_counts:
            vigor_counts[crown.vigor] += 1

    index_values = [getattr(crown, index_key) for crown in crowns]
    areas = [crown.area_m2 for crown in crowns if crown.area_m2 is not None]
    stats = {
        "crowns": len(crowns),
        "min_score": min_score,
        "with_ir": ir is not None,
        "with_geo": world is not None,
        "health_index": "ndvi" if ir is not None else "exg",
        "index_stats": _nan_stats(index_values),
        "vigor_counts": vigor_counts,
        "area_m2_total": float(sum(areas)) if areas else None,
        "mean_detection_score": float(np.mean([crown.score for crown in crowns])),
    }

    return FlightAnalysis(
        name=name or rgb_file.stem,
        rgb_path=rgb_file,
        ir_path=ir_file,
        world_path=world_file,
        predictions_path=predictions_file,
        crowns=crowns,
        stats=stats,
        warnings=warnings,
        world=world,
    )
