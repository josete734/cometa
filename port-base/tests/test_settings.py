"""Tests de settings.py: defaults, roundtrip, saneado y claves desconocidas."""

from __future__ import annotations

import json

from ally_neo.settings import DEFAULTS, load_settings, save_settings


def test_load_missing_file_returns_defaults(tmp_path):
    assert load_settings(tmp_path / "nope.json") == DEFAULTS


def test_roundtrip_and_clamps(tmp_path):
    path = tmp_path / "settings.json"
    save_settings(
        {
            "gain": 0.9,
            "expo": 0.3,
            "mode": 1,
            "invert_throttle": True,
            "batt_land_soc": 99,  # se recorta a 40
            "geofence_alt_m": 1,  # se recorta a 10
            "geofence_dist_m": 500,  # se recorta a 200
            "geofence_land": True,
            "fast_render": True,
        },
        path,
    )
    data = load_settings(path)
    assert data["gain"] == 0.9 and data["expo"] == 0.3 and data["mode"] == 1
    assert data["invert_throttle"] is True
    assert data["batt_land_soc"] == 40
    assert data["geofence_alt_m"] == 10.0
    assert data["geofence_dist_m"] == 200.0
    assert data["geofence_land"] is True and data["fast_render"] is True


def test_unknown_keys_ignored_and_bad_json(tmp_path):
    path = tmp_path / "settings.json"
    save_settings({"gain": 0.5, "hack": "x"}, path)
    raw = json.loads(path.read_text())
    assert "hack" not in raw and raw["gain"] == 0.5

    path.write_text("{not json", encoding="utf-8")
    assert load_settings(path) == DEFAULTS


def test_bad_values_fall_back(tmp_path):
    path = tmp_path / "settings.json"
    path.write_text('{"gain": "abc", "mode": 7, "batt_land_soc": "x"}', encoding="utf-8")
    data = load_settings(path)
    assert data["gain"] == DEFAULTS["gain"]
    assert data["mode"] == 2
    assert data["batt_land_soc"] == DEFAULTS["batt_land_soc"]


def test_deadzone_and_view_flags(tmp_path):
    path = tmp_path / "settings.json"
    save_settings({"deadzone": 0.9, "video_fill": True, "hud": False}, path)
    data = load_settings(path)
    assert data["deadzone"] == 0.25  # recortada al máximo
    assert data["video_fill"] is True and data["hud"] is False
    path.write_text('{"deadzone": 0.0}', encoding="utf-8")
    assert load_settings(path)["deadzone"] == 0.03


def test_old_default_gain_migrates_to_new_default(tmp_path):
    # Ajustes guardados con la ganancia antigua (35 %, sin expo) suben a los nuevos valores por defecto.
    path = tmp_path / "settings.json"
    path.write_text('{"gain": 0.35, "expo": 0.0, "mode": 2}', encoding="utf-8")
    data = load_settings(path)
    assert data["gain"] == DEFAULTS["gain"] == 0.6 and data["expo"] == DEFAULTS["expo"] == 0.2


def test_custom_gain_is_kept_and_not_migrated_twice(tmp_path):
    path = tmp_path / "settings.json"
    path.write_text('{"gain": 0.45, "expo": 0.1}', encoding="utf-8")
    assert load_settings(path)["gain"] == 0.45 and load_settings(path)["expo"] == 0.1
    save_settings({"gain": 0.35, "expo": 0.0}, path)  # elegido a mano tras migrar: se respeta
    data = load_settings(path)
    assert data["gain"] == 0.35 and data["expo"] == 0.0


def test_new_fauna_settings_roundtrip(tmp_path):
    from ally_neo.settings import load_settings, save_settings

    path = tmp_path / "settings.json"
    save_settings({"detect_sound": False, "detect_vibration": False}, path)
    got = load_settings(path)
    assert got["detect_sound"] is False and got["detect_vibration"] is False
    save_settings({"detect_sound": True, "detect_vibration": True}, path)
    got = load_settings(path)
    assert got["detect_sound"] is True and got["detect_vibration"] is True


def test_save_that_dies_midway_keeps_the_previous_settings(tmp_path, monkeypatch):
    import os

    from ally_neo import cred

    path = tmp_path / "settings.json"
    save_settings({**DEFAULTS, "invert_throttle": True}, path)

    def crash(src, dst):
        raise OSError("corte de luz")

    monkeypatch.setattr(os, "replace", crash)
    try:
        save_settings({**DEFAULTS, "invert_throttle": False}, path)
    except OSError:
        pass
    assert load_settings(path)["invert_throttle"] is True
    monkeypatch.undo()
    target = tmp_path / "ident.json"
    cred.atomic_write_text(target, "uno")
    cred.atomic_write_text(target, "dos")
    assert target.read_text(encoding="utf-8") == "dos"
    assert not (tmp_path / "ident.json.tmp").exists()


def test_non_finite_or_mistyped_values_fall_back_to_defaults(tmp_path):
    path = tmp_path / "settings.json"
    path.write_text('{"gain": NaN, "expo": Infinity, "settings_v": "dos", "deadzone": NaN}', encoding="utf-8")
    data = load_settings(path)
    assert data["gain"] == DEFAULTS["gain"]
    assert data["expo"] == DEFAULTS["expo"]
    assert data["deadzone"] == DEFAULTS["deadzone"]


def test_settings_summary_names_what_changes_how_the_app_looks_and_flies():
    from ally_neo.settings import settings_summary

    line = settings_summary({**DEFAULTS, "fast_render": True, "invert_yaw": True, "detect": True})
    assert "render rápido=sí" in line and "YOLO=sí" in line
    assert "ganancia=60%" in line and "modo 2" in line and "invertidos: yaw" in line
    assert "invertidos: ninguno" in settings_summary(DEFAULTS)
