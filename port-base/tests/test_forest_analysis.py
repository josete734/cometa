"""Integración: Almoster zona A -> 24 árboles, GeoJSON, CSV y HTML."""

from __future__ import annotations

import csv
import json
from pathlib import Path

from ally_neo.forest.analysis import analyze_flight
from ally_neo.forest.report import write_all

ROOT = Path(__file__).resolve().parents[2]
DATA = ROOT / "data/forestal/almoster"


def test_analyze_almoster_zone_a(tmp_path):
    analysis = analyze_flight(
        rgb_path=DATA / "prueba-a/zona-a-color.png",
        ir_path=DATA / "prueba-infrarrojo/zona-a-infrarrojo.png",
        predictions_path=DATA / "prueba-a/predicciones-x1.json",
        min_score=0.30,
        name="almoster-a",
    )

    assert analysis.stats["crowns"] == 24
    assert analysis.stats["vigor_counts"] == {"bajo": 6, "medio": 12, "alto": 6}
    assert analysis.stats["with_geo"] is True
    assert all(crown.polygon for crown in analysis.crowns)

    paths = write_all(analysis, tmp_path / "out")
    assert paths["csv"].exists()
    assert paths["geojson"].exists()
    assert paths["html"].exists()
    assert paths["vigor_png"].exists()

    with paths["csv"].open(encoding="utf-8") as handle:
        assert len(list(csv.DictReader(handle))) == 24
    payload = json.loads(paths["geojson"].read_text(encoding="utf-8"))
    assert len(payload["features"]) == 24
    assert "salud" in paths["html"].read_text(encoding="utf-8").lower()
