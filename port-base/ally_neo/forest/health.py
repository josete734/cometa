"""Índices de salud por copa a partir de RGB e infrarrojo en falso color."""

from __future__ import annotations

import numpy as np


def _as_float_rgb(image: np.ndarray) -> np.ndarray:
    array = np.asarray(image, dtype=np.float32)
    if array.ndim != 3 or array.shape[2] < 3:
        raise ValueError("La imagen debe ser HxWx3 (RGB)")
    return array[..., :3]


def ndvi_proxy(ir_rgb: np.ndarray) -> np.ndarray:
    """NDVI aproximado de un falso color ICGC: R=NIR, G=rojo, B=verde.

    No sustituye a un NDVI radiométricamente calibrado: sobre PNG de 8 bits
    sirve para ordenar copas dentro del mismo vuelo, no como valor absoluto.
    """
    array = _as_float_rgb(ir_rgb)
    nir, red = array[..., 0], array[..., 1]
    den = nir + red
    out = np.zeros_like(nir, dtype=np.float32)
    np.divide(nir - red, den, out=out, where=den > 0)
    return out


def excess_green(rgb: np.ndarray) -> np.ndarray:
    """ExG = 2G - R - B; proxy de verdor para RGB visible."""
    array = _as_float_rgb(rgb)
    red, green, blue = array[..., 0], array[..., 1], array[..., 2]
    return 2.0 * green - red - blue


def percentile_rank(values: list[float] | np.ndarray) -> np.ndarray:
    """Rango percentil 0-100, con empates resueltos por rango medio."""
    array = np.asarray(values, dtype=np.float64)
    n = array.size
    if n == 0:
        return np.array([], dtype=np.float64)
    if n == 1:
        return np.array([100.0], dtype=np.float64)
    order = np.argsort(array, kind="mergesort")
    ranks = np.empty(n, dtype=np.float64)
    i = 0
    while i < n:
        j = i
        while j + 1 < n and array[order[j + 1]] == array[order[i]]:
            j += 1
        ranks[order[i : j + 1]] = (i + j) / 2.0
        i = j + 1
    return ranks / (n - 1) * 100.0


def crop_stats(index: np.ndarray, bbox: tuple[float, float, float, float]) -> dict[str, float | None]:
    """Media y p25 del índice dentro de una caja, recortando a la imagen."""
    xmin, ymin, xmax, ymax = (round(value) for value in bbox)
    height, width = index.shape[:2]
    x0, y0 = max(0, xmin), max(0, ymin)
    x1, y1 = min(width, xmax), min(height, ymax)
    if x1 <= x0 or y1 <= y0:
        return {"mean": None, "p25": None}
    crop = index[y0:y1, x0:x1]
    if crop.size == 0:
        return {"mean": None, "p25": None}
    return {
        "mean": float(np.nanmean(crop)),
        "p25": float(np.nanpercentile(crop, 25)),
    }


def vigor_labels(scores: list[float] | np.ndarray, low: float = 25.0, high: float = 75.0) -> list[str]:
    """Clasifica vigor relativo por percentil: bajo / medio / alto."""
    return [
        "bajo" if score <= low else "alto" if score >= high else "medio"
        for score in np.asarray(scores, dtype=np.float64)
    ]
