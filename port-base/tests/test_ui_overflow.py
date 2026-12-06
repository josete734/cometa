"""Desbordes y solapes de la interfaz en los seis tamaños de referencia (Tarea 15).

Cada tamaño corre en su propio proceso (macOS revienta con varias raíces Tk).
Sin pantalla el script sale con 77; el padre lo convierte en skip, o en fallo
si `ALLY_NEO_REQUIRE_TK=1`. Antes de medir se exige que la ventana tenga
exactamente el tamaño pedido: un WM que la recorte no puede dar un verde falso.
"""

from __future__ import annotations

import os
import subprocess
import sys

import pytest

NO_DISPLAY = 77
SIZES = ("1280x800", "1280x720", "1366x768", "1600x900", "1920x1080", "1024x768")
# Con la escala de Windows (125/150 %): la ventana es la real y las medidas de diseño se multiplican.
SCALED = ("1920x1080@1.5", "1600x900@1.25", "1920x1080@1.25")


def _check_result(returncode: int, output: str, *, require_tk: bool) -> None:
    if returncode == NO_DISPLAY:
        message = output.strip() or "sin pantalla para Tk"
        if require_tk:
            pytest.fail(f"ALLY_NEO_REQUIRE_TK=1 y no hay pantalla: {message}")
        pytest.skip(message)
    assert returncode == 0, output[-3000:]


def _run(size: str) -> None:
    size, _, scale = size.partition("@")
    env = {**os.environ, "PYTHONIOENCODING": "utf-8", "ALLY_NEO_UI_SCALE": scale or "1"}
    result = subprocess.run(
        [sys.executable, __file__, size],
        capture_output=True,
        encoding="utf-8",
        env=env,
        timeout=180,
        check=False,
    )
    output = result.stdout + result.stderr
    if result.returncode == NO_DISPLAY:
        message = output.strip() or "sin pantalla para Tk"
        if os.environ.get("ALLY_NEO_REQUIRE_TK") == "1":
            pytest.fail(f"ALLY_NEO_REQUIRE_TK=1 [{size}]: {message}")
        pytest.skip(f"{size}: {message}")
    assert result.returncode == 0, f"[{size}] " + output[-3000:]


@pytest.mark.parametrize("size", SIZES + SCALED)
def test_overflow_and_overlap_at_every_reference_size(size):
    _run(size)


def test_a_run_without_display_is_never_a_silent_green():
    with pytest.raises(pytest.skip.Exception):
        _check_result(NO_DISPLAY, "sin display", require_tk=False)
    with pytest.raises(pytest.fail.Exception):
        _check_result(NO_DISPLAY, "sin display", require_tk=True)
    with pytest.raises(AssertionError):
        _check_result(1, "fallo real", require_tk=False)


if __name__ == "__main__":
    import tempfile
    import tkinter as tk
    import tkinter.font as tkfont
    from dataclasses import replace
    from pathlib import Path
    from types import SimpleNamespace

    size = sys.argv[1]
    os.environ["ALLY_NEO_HOME"] = tempfile.mkdtemp(prefix="cometa-overflow-")

    from ally_neo import ui_boxes
    from ally_neo import ui_theme as th
    from ally_neo.demo import demo_snapshot
    from ally_neo.display import VideoWindow, warning_message
    from ally_neo.logbuf import BufferHandler, LogBuffer
    from ally_neo.sightings import Sighting

    VideoWindow.set_fullscreen = lambda self, on: setattr(self, "_fullscreen", bool(on))
    try:
        win = VideoWindow(log_buffer=LogBuffer(), snapshot_provider=demo_snapshot)
    except tk.TclError as exc:
        print(f"sin pantalla para Tk: {exc}", file=sys.stderr)
        sys.exit(NO_DISPLAY)
    win.root.overrideredirect(True)
    win.root.minsize(1, 1)
    win.root.maxsize(1920, 1080)
    w, h = map(int, size.split("x"))
    win.root.geometry(f"{w}x{h}+0+0")
    win.root.update()
    win._relayout()
    win.root.update()
    if (win.root.winfo_width(), win.root.winfo_height()) != (w, h):
        print(
            f"ventana {win.root.winfo_width()}x{win.root.winfo_height()} en vez de {w}x{h}",
            file=sys.stderr,
        )
        sys.exit(NO_DISPLAY)

    logger = __import__("logging").getLogger("ally_neo")
    logger.setLevel(20)
    handler = BufferHandler(win.log_buffer)
    handler.setFormatter(__import__("logging").Formatter("%(message)s"))
    logger.addHandler(handler)

    def walk(widget):
        for child in widget.winfo_children():
            yield child
            yield from walk(child)

    def rect(widget) -> tuple[int, int, int, int]:
        return (
            widget.winfo_rootx() - win.root.winfo_rootx(),
            widget.winfo_rooty() - win.root.winfo_rooty(),
            widget.winfo_width(),
            widget.winfo_height(),
        )

    def inside(inner, outer, tolerance: int = 1) -> bool:
        return (
            inner[0] >= outer[0] - tolerance
            and inner[1] >= outer[1] - tolerance
            and inner[0] + inner[2] <= outer[0] + outer[2] + tolerance
            and inner[1] + inner[3] <= outer[1] + outer[3] + tolerance
        )

    def labels_fit(widget, root) -> None:
        for child in [widget, *walk(widget)]:
            if not isinstance(child, tk.Label) or not child.winfo_ismapped():
                continue
            text = child.cget("text")
            if text and child.winfo_reqwidth() > child.winfo_width() + 2:
                raise AssertionError((text[:40], child.winfo_reqwidth(), child.winfo_width()))

    def canvas_texts(canvas, *, exclude=()) -> list[tuple[str, str]]:
        return [
            (canvas.itemcget(item, "text"), canvas.itemcget(item, "font"))
            for item in canvas.find_all()
            if canvas.type(item) == "text" and canvas.itemcget(item, "text") not in exclude
        ]

    def lines_fit(canvas, room: int, *, exclude=()) -> None:
        for text, font in canvas_texts(canvas, exclude=exclude):
            if not text:
                continue
            if tkfont.Font(root=canvas, font=font).measure(text) > room + 1:
                raise AssertionError((text[:50], room))

    def chrome_visible() -> None:
        layout = win._layout
        for widget, cell in (
            (win._topbar, layout.bar),
            (win._left_rail, layout.rail_l),
            (win._right_rail, layout.rail_r),
            (win._alert_zone, layout.alert),
            (win._tele_strip, layout.tele),
        ):
            assert widget.winfo_manager() == "place", widget
            assert inside(rect(widget), cell), (widget, rect(widget), cell)
        assert win._center.winfo_width() > 0 and win._center.winfo_height() > 0

    # 1. Rejilla y botones de vuelo.
    chrome_visible()
    assert win._btn_rth.winfo_height() >= 72
    assert win._btn_takeoff.winfo_height() >= 72
    assert win._btn_land.winfo_height() >= 72
    assert win._btn_force.winfo_height() >= 72

    # 2. Menú y dock abiertos: barra, raíles, telemetría y franja siguen dentro.
    win.open_menu("conexion")
    win.root.update()
    for tab in ("conexion", "vuelo", "mando", "seguridad", "camara", "registro", "sistema"):
        win.menu.show(tab)
        win.root.update()
        chrome_visible()
        sheet = win._layout.panel_rect
        assert rect(win.menu) == sheet
        assert win.menu.close_btn.winfo_height() == th.S(48)
        assert all(th.S(24) <= button.winfo_height() <= th.S(46) for button in win.menu._tab_btns.values())
        for page in (win.menu.pages[tab],):
            for child in walk(page):
                if child.winfo_ismapped() and not inside(rect(child), sheet):
                    # Solo el scroll vertical puede salirse; en horizontal, nunca.
                    assert rect(child)[0] >= sheet[0] - 1
                    assert rect(child)[0] + rect(child)[2] <= sheet[0] + sheet[2] + 1, child
    win.close_menu()
    win.root.update()

    sightings = [
        Sighting(
            id=i,
            session="2026-12-06_120000",
            ts=f"12:00:{i % 60:02d}",
            lat=40.4168,
            lon=-3.7038,
            height_m=12.4,
            conf=0.9,
            threshold=0.25,
            source="auto",
            png=Path(f"/tmp/{i}.png"),
            mini=Path(f"/tmp/{i}-mini.png"),
            json=Path(f"/tmp/{i}.json"),
        )
        for i in range(1, 101)
    ]
    win.sightings = SimpleNamespace(list=lambda: sightings)
    win.open_sightings()
    win.root.update()
    chrome_visible()
    assert rect(win._sightings_panel) == win._layout.panel_rect
    assert len(win._sightings_dock.items) == 100
    win.close_sightings()
    win.root.update()

    # 3. Los avisos de vuelo, en dos líneas dentro de la franja.
    strip = win.alert_strip
    base = demo_snapshot()
    osd = dict(base.osd or {})
    cases = (
        replace(base, link_age_s=12.0),
        replace(base, osd={**osd, "start_fail_reason": 1, "start_fail_text": "IMU"}),
        replace(base, landing_active=True),
        replace(base, osd={**osd, "flyc_state_name": "FORCE_LANDING"}),
        replace(base, batt={"soc": 17}),
        replace(base, batt={"soc": 27}),
        replace(base, osd={**osd, "sats": 2}),
    )
    seen = 0
    for snap in cases:
        msg, color, _lost = warning_message(snap, 12)
        if not msg:
            continue
        seen += 1
        strip.show_flight(msg, color)
        strip.tick()
        win.root.update()
        assert strip.winfo_height() == win._layout.alert[3]
        texts = canvas_texts(strip, exclude=("MARCAR",))
        assert 1 <= len(texts) <= 2, (msg, texts)
        room = strip._text_room(strip.winfo_width())
        lines_fit(strip, max(80, room), exclude=("MARCAR",))
    assert seen >= 4
    strip.clear_flight()

    # 4. Tarjeta de conexión: textos y acciones dentro del vídeo.
    long_error = (
        "No se pudo conectar: cierra DJI Fly, revisa que el Wi-Fi del dron esté libre y vuelve "
        "a intentarlo. Si sigue igual, reempareja el Neo y espera a que parpadeen sus LED."
    )
    for stage, text in (
        ("retry", "Reintentando Bluetooth"),
        ("ble_button", "PULSA EL BOTÓN DEL NEO"),
        ("error", long_error),
    ):
        win._update_chrome(None, stage, text, False, 0.0)
        win.root.update()
        assert rect(win._cp) == win._layout.connect_card
        assert inside(rect(win._cp), win._layout.video)
        labels_fit(win._cp, win.root)
        for frame in win._cp_sets.values():
            if frame.winfo_ismapped():
                for button in frame.winfo_children():
                    assert button.winfo_ismapped()
                    assert inside(rect(button), rect(win._cp))

    # 9. Toast de 110 caracteres: dos líneas, 15 px y dentro de la franja.
    toast = (
        "El vídeo se ha congelado y el dron sigue en el aire: pide un keyframe desde la cámara "
        "o aterriza antes de seguir, y revisa el registro completo para ver la causa exacta."
    )
    win.toast(toast)
    win._hud_next = 0.0
    win._refresh_ui()
    win.root.update()
    toast_lines = canvas_texts(strip, exclude=("MARCAR",))
    assert 1 <= len(toast_lines) <= 2, toast_lines
    assert all(f"-{th.S(15)}" in font for _text, font in toast_lines)
    lines_fit(strip, max(80, strip._text_room(strip.winfo_width())), exclude=("MARCAR",))

    # 10. Confirmación dentro del vídeo, con sus botones.
    win.confirm("¿VOLVER A CASA?", long_error, "VOLVER Y ATERRIZAR", lambda: None)
    win.root.update()
    frame = win._confirm_frame
    assert rect(frame) == win._layout.confirm
    assert inside(rect(frame), win._layout.video)
    buttons = [child for child in walk(frame) if isinstance(child, th.TouchButton)]
    assert len(buttons) == 2 and all(button.winfo_ismapped() for button in buttons)
    win._cancel_confirm()

    # 11. FAUNA en sus cinco estados: el chip no recorta.
    for state, n, detail in (
        ("off", 0, ""),
        ("loading", 0, ""),
        ("idle", 0, ""),
        ("active", 100, ""),
        ("unavailable", 0, "SIN GPU"),
    ):
        win._fauna_chip.set_state(state, n, 12.0, detail)
        win.root.update()
        lines_fit(win._fauna_chip, win._fauna_chip.winfo_width() - th.S(16))

    # 12. Umbral 5/25/95 y vídeo vivo: el stepper cabe en el raíl.
    for value in (5, 25, 95):
        win.settings["detect_conf"] = value / 100  # el raíl refleja el ajuste: un tick del HUD lo repone
        win._thr_stepper.set(value, notify=False)
        win.root.update()
        assert inside(rect(win._thr_stepper), rect(win._right_rail))
        assert win._thr_stepper.value == value

    # 16. Vídeo congelado + menú + enlace perdido: sin tarjeta partida ni contradicción.
    frozen = demo_snapshot()
    win.set_banner("idle", "")
    win._snapshot_provider = lambda snap=frozen: snap
    win._update_chrome(frozen, "", "", False, 0.0)
    win.root.update()
    assert win._cp_badge.winfo_manager() == "pack"
    lost = replace(frozen, link_age_s=12.0)
    win._snapshot_provider = lambda snap=lost: snap
    win.open_menu("conexion")
    win._update_chrome(lost, "", "", False, 0.0)
    win.root.update()
    assert win._cp.winfo_manager() == ""
    assert win._cp_badge.winfo_manager() == ""
    assert win._link_chip._shown[0] == "ENLACE PERDIDO"
    assert strip._flight.startswith("ENLACE PERDIDO")
    win.close_menu()

    # 7-8. Cajas: 30 etiquetas dentro del vídeo y sin solaparse.
    video = win._layout.video
    taken: list[tuple[int, int, int, int]] = []
    protected = [(16, 52, 230, 48)]
    for i in range(30):
        x = 8 + (i % 5) * 120
        y = 8 + (i // 5) * 24
        placed = ui_boxes.place_label([(x, y, 120, 18)], taken, (0, 0, video[2], video[3]), protected)
        label_x, label_y, label_w, label_h = placed
        assert label_x >= 4 and label_y >= 4
        assert label_x + label_w <= video[2] - 4 and label_y + label_h <= video[3] - 4
        taken.append(placed)
    for i, first in enumerate(taken):
        for second in taken[i + 1 :]:
            assert not (
                first[0] < second[0] + second[2]
                and second[0] < first[0] + first[2]
                and first[1] < second[1] + second[3]
                and second[1] < first[1] + first[3]
            )

    labels_fit(win.root, win.root)
    win._handle_close()
