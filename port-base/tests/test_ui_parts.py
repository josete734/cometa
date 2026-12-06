"""Primitivas de Canvas Geist (Tarea 8 de 1.7.0), con Tk real en un subproceso.

En macOS, crear y destruir varias raíces Tk en el mismo proceso revienta (segfault);
este fichero dobla como script: una sola raíz y todas las comprobaciones dentro.
"""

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


def test_ui_parts_are_geist_and_fit_their_boxes():
    _run()


if __name__ == "__main__":
    import time
    import tkinter as tk
    import tkinter.font as tkfont

    from ally_neo import ui_parts
    from ally_neo import ui_theme as th

    def texts(canvas) -> list[str]:
        return [canvas.itemcget(item, "text") for item in canvas.find_all() if canvas.type(item) == "text"]

    def colors(canvas) -> set[str]:
        found: set[str] = set()
        for item in canvas.find_all():
            for option in ("fill", "outline"):
                try:
                    found.add(canvas.itemcget(item, option))
                except tk.TclError:
                    pass
        return found

    def check_flight_button_fit(root) -> None:
        button = ui_parts.FlightButton(root, "ATERRIZAR YA", "MANTENER 1 s", width=124, height=56)
        button.place(x=0, y=0)
        root.update()
        for item in button.find_all():
            if button.type(item) == "text":
                x1, y1, x2, y2 = button.bbox(item)
                assert x1 >= 0 and y1 >= 0 and x2 <= 124 and y2 <= 56, button.bbox(item)
        rth = ui_parts.FlightButton(root, "VOLVER A CASA", width=124, height=72)
        rth.place(x=0, y=0)
        root.update()
        for item in rth.find_all():
            if rth.type(item) == "text":
                x1, y1, x2, y2 = rth.bbox(item)
                assert x2 <= 124 and y2 <= 72
        button.destroy()
        rth.destroy()

    def check_disabled_and_hold(root) -> None:
        calls: list[str] = []
        disabled = ui_parts.FlightButton(
            root,
            "ATERRIZAR YA",
            width=124,
            height=56,
            disabled_reason="SIN VÍDEO",
            on_disabled=lambda: calls.append("disabled"),
        )
        disabled.place(x=0, y=0)
        root.update()
        disabled.set_look(enabled=False)
        root.update()
        assert any("SIN VÍDEO" in text for text in texts(disabled))
        disabled._on_press(None)
        assert calls == ["disabled"]
        disabled.destroy()

        fired: list[int] = []
        held = ui_parts.FlightButton(
            root, "ATERRIZAR YA", width=124, height=56, hold_ms=1000, command=lambda: fired.append(1)
        )
        held.place(x=0, y=0)
        root.update()
        held.set_progress(0.5)
        root.update()
        assert held.progress() == 0.5 and fired == []
        drawn = held.find_all()
        held.set_progress(0.5)  # el HUD lo manda en cada tick: el mismo valor no redibuja el botón
        assert held.find_all() == drawn
        held._pressed = True
        held._t0 = time.monotonic() - 1.0
        held._hold_tick()
        assert fired == [1] and held.progress() == 0.0
        held._pressed = True
        held._t0 = time.monotonic() - 1.0
        held.enabled = False
        held._hold_tick()
        assert fired == [1]  # deshabilitado a mitad: no vuelve a disparar
        held.destroy()

    def check_arm_toggle(root) -> None:
        calls: list[str] = []
        arm = ui_parts.ArmToggle(root, lambda: calls.append("toggle"))
        arm.place(x=0, y=0)
        root.update()
        arm.set_state(True, True)
        root.update()
        assert "ARMADO" in texts(arm) and "MANDOS ACTIVOS" in texts(arm)
        assert th.AMB in colors(arm)
        arm.set_state(False, True)
        root.update()
        assert "SEGURO" in texts(arm) and "TOCA PARA ARMAR" in texts(arm)
        assert th.BLU in colors(arm)
        arm.set_state(True, False)
        root.update()
        assert "SIN ENLACE" in texts(arm) and th.AMB in colors(arm)
        drawn = arm.find_all()
        arm.set_state(True, False)  # llega 12 veces por segundo: sin cambio no se redibuja
        assert arm.find_all() == drawn
        arm._on_click(None)
        assert calls == ["toggle"]
        arm.destroy()

    def check_stepper(root) -> None:
        values: list[int] = []
        stepper = ui_parts.ThresholdStepper(root, value=25, on_change=values.append, lo=5, hi=95, step=5)
        stepper.place(x=0, y=0)
        root.update()
        stepper.increment()
        assert stepper.value == 30 and values[-1] == 30
        stepper.set(5)
        stepper.decrement()
        assert stepper.value == 5
        stepper.set(95)
        stepper.increment()
        assert stepper.value == 95
        assert all(isinstance(value, int) for value in values)
        drawn = stepper.find_all()
        stepper.set(95, notify=False)
        assert stepper.find_all() == drawn
        stepper.destroy()

    def check_fauna_chip(root) -> None:
        chip = ui_parts.FaunaChip(root)
        chip.place(x=0, y=0)
        root.update()
        cases = [
            (("off", 0, 0.0, ""), "YOLO APAGADO · PULSA PARA BUSCAR"),
            (("loading", 0, 0.0, ""), "CARGANDO MODELO… · PUEDES VOLAR"),
            (("idle", 0, 12.0, ""), "YOLO ACTIVO · SIN ANIMALES · 12/s"),
            (("active", 2, 12.0, ""), "2 ANIMALES · 12/s"),
            (("active", 1, 12.0, ""), "1 ANIMAL · 12/s"),
            (("unavailable", 0, 0.0, "SIN GPU"), "YOLO NO DISPONIBLE · SIN GPU"),
        ]
        for args, expected in cases:
            chip.set_state(*args)
            root.update()
            assert chip.text() == expected
            # El texto puede ir en dos líneas, pero ninguna puede salirse de la caja.
            room = chip.winfo_width() - 16
            for item in chip.find_all():
                if chip.type(item) != "text":
                    continue
                font = tkfont.Font(root=chip, font=chip.itemcget(item, "font"))
                assert font.measure(chip.itemcget(item, "text")) <= room, (
                    chip.itemcget(item, "text"),
                    room,
                )
        chip.set_state("idle", 0, 12.0, "")
        drawn = chip.find_all()
        chip.set_state("idle", 0, 12.3, "")  # mismo texto en pantalla: no se redibuja
        assert chip.find_all() == drawn
        chip.set_state("idle", 0, 13.0, "")
        assert chip.find_all() != drawn
        chip.destroy()

    def check_focus_ring(root) -> None:
        button = ui_parts.FlightButton(root, "FOTO", width=124, height=56)
        button.place(x=0, y=0)
        root.update()
        size_before = (button.winfo_width(), button.winfo_height())
        button.focused = True
        root.update()
        assert (button.winfo_width(), button.winfo_height()) == size_before
        assert th.BLU in colors(button)
        button.destroy()

    assert ui_parts.Counter99(0) == "0"
    assert ui_parts.Counter99(99) == "99"
    assert ui_parts.Counter99(100) == "99+"
    try:
        window = tk.Tk()
    except tk.TclError:
        sys.exit(NO_DISPLAY)
    window.withdraw()
    try:
        check_flight_button_fit(window)
        check_disabled_and_hold(window)
        check_arm_toggle(window)
        check_stepper(window)
        check_fauna_chip(window)
        check_focus_ring(window)
    finally:
        window.destroy()
    sys.exit(0)
