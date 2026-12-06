"""Franja de avisos, parpadeo, plegado y MARCAR (Tarea 11 de 1.7.0)."""

from __future__ import annotations

import os
import subprocess
import sys

import pytest

from ally_neo import ui_alerts

NO_DISPLAY = 77


def test_pick_alert_flight_wins_and_fauna_returns():
    assert ui_alerts.pick_alert("ENLACE PERDIDO", True) == "flight"
    assert ui_alerts.pick_alert("", True) == "fauna"
    assert ui_alerts.pick_alert("", False) == "none"


def test_blink_3hz_for_two_seconds_then_solid():
    assert ui_alerts.blink_on(0.0, 0.0) is True
    assert ui_alerts.blink_on(0.0, 1 / 6) is False
    assert ui_alerts.blink_on(0.0, 2 / 6) is True
    assert ui_alerts.blink_on(0.0, 2.1) is False  # ya fijo


def test_folds_at_twelve_seconds():
    assert ui_alerts.folded(0.0, 11.9) is False
    assert ui_alerts.folded(0.0, 12.0) is True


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


def test_alert_strip_layout_texts_and_callbacks():
    _run()


if __name__ == "__main__":
    import time
    import tkinter as tk

    from ally_neo import ui_theme as th
    from ally_neo.encounters import EncounterEvent

    def event(encounter_id: int, conf: float = 0.9) -> EncounterEvent:
        return EncounterEvent(
            kind="new",
            encounter_id=encounter_id,
            seq=encounter_id,
            boxes=[(10.0, 10.0, 40.0, 40.0, conf)],
            best_conf=conf,
            pos=None,
            ts=time.monotonic(),
            rgb=b"",
            w=8,
            h=8,
        )

    try:
        root = tk.Tk()
    except tk.TclError:
        sys.exit(NO_DISPLAY)
    root.withdraw()
    try:
        calls: list[tuple] = []
        strip = ui_alerts.AlertStrip(
            root,
            on_accept=lambda: calls.append(("accept",)),
            on_mark=lambda: calls.append(("mark",)),
            on_view=lambda sid: calls.append(("view", sid)),
        )
        strip.place(x=0, y=0, width=732, height=72)
        root.update()

        def texts() -> list[str]:
            return [strip.itemcget(item, "text") for item in strip.find_all() if strip.type(item) == "text"]

        def center(name: str) -> tuple[int, int]:
            x, y, w, h = strip._hit[name]
            return (x + w // 2, y + h // 2)

        # Reposo: MARCAR siempre, deshabilitado hasta 12b.
        strip.set_idle("YOLO APAGADO · PULSA PARA BUSCAR")
        root.update()
        assert "MARCAR" in texts()
        strip._click(type("E", (), {"x": center("mark")[0], "y": center("mark")[1]})())
        assert calls == []

        # Aviso de vuelo largo: dos líneas como mucho y dentro de la franja fija.
        strip.show_flight("ENLACE PERDIDO · SIN DATOS 12 s · DRON EN FAILSAFE", th.RED_HI)
        root.update()
        assert strip.winfo_height() == 72
        for item in strip.find_all():
            if strip.type(item) == "text":
                x1, y1, x2, y2 = strip.bbox(item)
                assert x1 >= 0 and y1 >= 0 and x2 <= 732 and y2 <= 72, (strip.bbox(item), texts())
        assert any("ENLACE PERDIDO" in text for text in texts())

        # Fauna agrupada: dos ids, VER abre el detalle y ACEPTAR cierra.
        strip.show_fauna([event(4, 0.9), event(5, 0.8)], [4, 5])
        root.update()
        joined = " ".join(texts())
        assert "2 ANIMALES" in joined and "#004 y #005" in joined
        strip._click(type("E", (), {"x": center("view")[0], "y": center("view")[1]})())
        assert ("view", 4) in calls
        strip._click(type("E", (), {"x": center("accept")[0], "y": center("accept")[1]})())
        assert ("accept",) in calls

        # Con MARCAR habilitado, el toque llama.
        strip.set_mark_enabled(True)
        root.update()
        strip._click(type("E", (), {"x": center("mark")[0], "y": center("mark")[1]})())
        assert ("mark",) in calls

        # tick() llega 12 veces por segundo: sin cambio visible no se redibuja la franja.
        drawn = strip.find_all()
        strip.tick()
        strip.tick()
        assert strip.find_all() == drawn
        # Con fauna sí cambia sola: parpadea 2 s y a los 12 s se pliega a insignia.
        strip.show_fauna([event(6)], [6])
        since = strip._t_since
        drawn = strip.find_all()
        strip.tick(since + 0.2)
        assert strip.find_all() != drawn
        strip.tick(since + 13.0)
        assert "YOLO · #006" in texts()
        drawn = strip.find_all()
        strip.tick(since + 14.0)
        assert strip.find_all() == drawn
        strip.destroy()
    finally:
        root.destroy()
    sys.exit(0)
