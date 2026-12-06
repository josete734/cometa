"""Dock de avistamientos: filas, detalle, GPS y carpeta (Tarea 12a de 1.7.0)."""

from __future__ import annotations

import os
import subprocess
import sys

import pytest

NO_DISPLAY = 77


def _run() -> None:
    env = {**os.environ, "PYTHONIOENCODING": "utf-8"}
    result = subprocess.run(
        [sys.executable, __file__],
        capture_output=True,
        encoding="utf-8",
        env=env,
        timeout=120,
        check=False,
    )
    if result.returncode == NO_DISPLAY:
        pytest.skip("sin pantalla para Tk")
    assert result.returncode == 0, result.stdout[-3000:] + result.stderr[-3000:]


def test_dock_rows_detail_clipboard_and_folder_error():
    _run()


if __name__ == "__main__":
    import dataclasses
    import tempfile
    import tkinter as tk
    from pathlib import Path

    from PIL import Image, ImageDraw

    from ally_neo.sightings import Sighting
    from ally_neo.ui_sightings import ROW_H, SightingsDock, gps_text

    folder = Path(tempfile.mkdtemp(prefix="cometa-dock-"))
    image = Image.new("RGB", (64, 48), (30, 30, 30))
    ImageDraw.Draw(image).rectangle([8, 8, 56, 40], outline="#ffb200", width=2)
    image.save(folder / "001.png")
    image.resize((176, 112)).save(folder / "001-mini.png")
    base = Sighting(
        id=1,
        session="2026-12-06_104218",
        ts="2026-12-06 10:42:18",
        lat=40.4168,
        lon=-3.7038,
        height_m=12.0,
        conf=0.92,
        threshold=0.25,
        source="auto",
        png=folder / "001.png",
        mini=folder / "001-mini.png",
        json=folder / "001.json",
    )
    items = [dataclasses.replace(base, id=index) for index in range(1, 101)]

    try:
        root = tk.Tk()
    except tk.TclError:
        sys.exit(NO_DISPLAY)
    root.withdraw()
    try:
        errors: list[str] = []
        backs: list[str] = []

        def boom(_path):
            raise OSError("sin explorador")

        dock = SightingsDock(
            root,
            on_back=lambda: backs.append("back"),
            on_error=errors.append,
            opener=boom,
        )
        dock.place(x=0, y=0, width=420, height=560)
        root.update()
        dock.refresh(items)
        root.update()
        assert dock.row_height == ROW_H == 84
        assert dock.selected is not None and dock.selected.id == 1
        dock.move(5)
        assert dock.selected.id == 6
        dock.scroll(1)
        dock.select(99)
        root.update()

        def texts() -> list[str]:
            return [dock.itemcget(item, "text") for item in dock.find_all() if dock.type(item) == "text"]

        assert "#100" in texts()  # la cruceta no deja la fila elegida fuera de la vista
        dock.select(0)
        assert "#001" in texts()
        dock.scroll(1000)  # la rueda llega hasta la última fila, por encima de los botones
        labels = [i for i in dock.find_all() if dock.type(i) == "text"]
        last = next(i for i in labels if dock.itemcget(i, "text") == "#100")
        assert dock.bbox(last)[3] <= dock._hit["open"][1], (dock.bbox(last), dock._hit["open"])
        dock.refresh(items)
        assert "#100" in texts()
        dock.select(99)
        dock.open_detail()
        root.update()
        assert dock.detail is True
        assert "92 % · 12 m · auto" in texts(), texts()
        text = dock.copy_gps()
        assert text == "40,416800 N · 3,703800 O", text
        try:
            assert root.clipboard_get() == text
        except tk.TclError:
            pass  # el portapapeles del runner no siempre está disponible
        dock.open_folder()
        assert errors and "explorador" in errors[0]
        dock.back()
        assert dock.detail is False
        dock.back()
        assert backs == ["back"]
        assert gps_text(None, None) == "sin GPS"
        assert gps_text(-33.123456, -70.123456) == "33,123456 S · 70,123456 O"
        dock.destroy()
    finally:
        root.destroy()
    sys.exit(0)
