"""Tests de georreferenciación con world files de Almoster."""

from __future__ import annotations

from pathlib import Path

import pytest

from ally_neo.forest.georef import WorldFile, crs_is_wgs84, find_world_file

ROOT = Path(__file__).resolve().parents[2]
DATA = ROOT / "data/forestal/almoster"


def test_world_file_reads_almoster():
    world = WorldFile.from_path(DATA / "prueba-a/zona-a-color.pgw")
    lon, lat = world.pixel_to_world(0, 0)
    assert lon == pytest.approx(1.08752785353543)
    assert lat == pytest.approx(41.20453403225538)


def test_bbox_polygon_and_area():
    world = WorldFile.from_path(DATA / "prueba-a/zona-a-color.pgw")
    polygon = world.bbox_to_polygon(0, 0, 10, 10)
    assert len(polygon) == 5
    assert polygon[0] == polygon[-1]
    assert world.bbox_area_m2(0, 0, 10, 10) > 0


def test_find_world_file_and_crs():
    image = DATA / "prueba-a/zona-a-color.png"
    assert find_world_file(image).name == "zona-a-color.pgw"
    assert crs_is_wgs84(image) is True
