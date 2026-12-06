"""Migración de ~/.ally-neo (v0.x) a las carpetas de datos y de usuario."""

from __future__ import annotations

from ally_neo.cred import migrate_legacy_dir


def test_migrates_by_kind_without_overwriting(tmp_path):
    legacy, config, user = tmp_path / ".ally-neo", tmp_path / "cfg", tmp_path / "docs"
    legacy.mkdir()
    for name in ("ally-neo.log", "wifi_creds.json", "foto-1.png", "telemetria-1.csv", "diagnostico-1.txt"):
        (legacy / name).write_text(name)
    (legacy / "media").mkdir()
    (legacy / "media" / "DJI_0001.MP4").write_text("v")
    config.mkdir()
    (config / "wifi_creds.json").write_text("nuevo")  # ya existe: no se pisa

    moved = migrate_legacy_dir(legacy, config, user)

    assert (config / "ally-neo.log").read_text() == "ally-neo.log"
    assert (config / "wifi_creds.json").read_text() == "nuevo"
    assert (legacy / "wifi_creds.json").exists(), "lo que choca se queda en la carpeta vieja"
    for name in ("foto-1.png", "telemetria-1.csv", "diagnostico-1.txt"):
        assert (user / name).exists()
    assert (user / "media" / "DJI_0001.MP4").exists()
    assert "wifi_creds.json" not in moved and "media" in moved


def test_removes_empty_legacy_and_ignores_missing(tmp_path):
    legacy = tmp_path / ".ally-neo"
    legacy.mkdir()
    (legacy / "settings.json").write_text("{}")
    migrate_legacy_dir(legacy, tmp_path / "cfg", tmp_path / "docs")
    assert not legacy.exists()
    assert migrate_legacy_dir(tmp_path / "nada", tmp_path / "cfg", tmp_path / "docs") == []
