"""Georreferenciación mínima para ortofotos con world file (.pgw/.jgw/.tfw)."""

from __future__ import annotations

import math
from dataclasses import dataclass
from pathlib import Path

WORLD_SUFFIXES = (".pgw", ".jgw", ".tfw", ".wld")


@dataclass(frozen=True)
class WorldFile:
    """Afín de un world file. Se asume WGS84 (EPSG:4326) en la salida."""

    pixel_size_x: float
    rot_x: float
    rot_y: float
    pixel_size_y: float
    origin_x: float
    origin_y: float

    @classmethod
    def from_path(cls, path: str | Path) -> WorldFile:
        source = Path(path)
        lines = [line.strip() for line in source.read_text(encoding="utf-8").splitlines()]
        values = [line for line in lines if line]
        if len(values) < 6:
            raise ValueError(f"World file incompleto: {source}")
        try:
            numbers = [float(value) for value in values[:6]]
        except ValueError as exc:
            raise ValueError(f"World file no numérico: {source}") from exc
        return cls(*numbers)

    def pixel_to_world(self, col: float, row: float) -> tuple[float, float]:
        """Convierte píxel (col, fila) a (x, y) del world file (lon, lat)."""
        x = self.origin_x + col * self.pixel_size_x + row * self.rot_x
        y = self.origin_y + col * self.rot_y + row * self.pixel_size_y
        return x, y

    def bbox_to_polygon(self, xmin: float, ymin: float, xmax: float, ymax: float) -> list[list[float]]:
        corners = ((xmin, ymin), (xmax, ymin), (xmax, ymax), (xmin, ymax), (xmin, ymin))
        return [list(self.pixel_to_world(col, row)) for col, row in corners]

    def bbox_center(self, xmin: float, ymin: float, xmax: float, ymax: float) -> tuple[float, float]:
        return self.pixel_to_world((xmin + xmax) / 2.0, (ymin + ymax) / 2.0)

    def bbox_area_m2(self, xmin: float, ymin: float, xmax: float, ymax: float) -> float:
        """Área aproximada en m²; suficiente para priorizar, no para catastro."""
        lon0, lat0 = self.pixel_to_world(xmin, ymin)
        lon1, lat1 = self.pixel_to_world(xmax, ymax)
        lat_c = math.radians((lat0 + lat1) / 2.0)
        width_m = abs(lon1 - lon0) * 111_320.0 * math.cos(lat_c)
        height_m = abs(lat1 - lat0) * 110_574.0
        return abs(width_m * height_m)


def find_world_file(image_path: str | Path) -> Path | None:
    """Busca el world file hermano de una imagen (misma raíz, sufijo conocido)."""
    image = Path(image_path)
    for suffix in WORLD_SUFFIXES:
        candidate = image.with_suffix(suffix)
        if candidate.exists():
            return candidate
    for candidate in image.parent.glob(f"{image.stem}.*"):
        if candidate.suffix.lower() in WORLD_SUFFIXES:
            return candidate
    return None


def crs_is_wgs84(image_path: str | Path) -> bool | None:
    """True/False si hay .prj; None si no se puede comprobar."""
    prj = Path(image_path).with_suffix(".prj")
    if not prj.exists():
        return None
    text = prj.read_text(encoding="utf-8", errors="ignore").upper()
    return "WGS 84" in text or "4326" in text
