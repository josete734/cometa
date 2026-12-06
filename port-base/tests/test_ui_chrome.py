"""Rejilla raíz y aplicación del layout (Tarea 9a de 1.7.0), en un subproceso Tk."""

from __future__ import annotations

import os
import subprocess
import sys

import pytest

NO_DISPLAY = 77


def _run(mode: str, size: str) -> None:
    env = {**os.environ, "PYTHONIOENCODING": "utf-8"}
    result = subprocess.run(
        [sys.executable, __file__, mode, size],
        capture_output=True,
        encoding="utf-8",
        env=env,
        timeout=120,
        check=False,
    )
    if result.returncode == NO_DISPLAY:
        pytest.skip("sin pantalla para Tk")
    assert result.returncode == 0, result.stdout[-3000:] + result.stderr[-3000:]


def test_master_grid_matches_the_layout_at_1280x800():
    _run("grid", "1280x800")


def test_resize_recomputes_layout_and_canvas():
    _run("resize", "1600x900")


def test_topbar_cells_and_fonts():
    _run("bar", "1280x800")


def test_compact_fold_at_1024():
    _run("fold", "1024x768")


def test_no_informative_text_uses_dim():
    _run("dim", "1280x800")


def test_format_cell_never_shows_zero_for_missing():
    from ally_neo.ui_chrome import format_cell

    assert format_cell("alt", None) == "—"
    assert format_cell("alt", "12.5") == "12.5"
    assert format_cell("alt", 0) == "0"  # un cero real sí se muestra


def test_time_59_59_1h_and_10h():
    from ally_neo.ui_layout import format_time

    assert format_time(59) == "00:59"
    assert format_time(3599) == "59:59"
    assert format_time(3600) == "1:00:00"
    assert format_time(36000) == "10:00:00"


def test_rails_layout_at_1280x800():
    _run("rails", "1280x800")


def test_fauna_state_machine_and_threshold():
    _run("fauna", "1280x800")


def test_dock_and_live_video():
    _run("dock", "1280x800")


def test_menu_sheet_geometry_and_focus():
    _run("menu", "1280x800")


def test_camera_page_orders_fauna_first_and_threshold_stays_in_sync():
    _run("camera", "1280x800")


def test_flight_warning_stays_visible_with_menu_and_dock_open():
    _run("warnpanel", "1280x800")
    _run("warnpanel", "1024x768")


def test_shortcuts_text_fits_in_the_sheet_at_1280x720():
    _run("sistema", "1280x720")


def test_log_page_buttons_go_on_two_rows_at_1024():
    _run("registro", "1024x768")


def test_tiny_window_keeps_the_camera_rail_and_nav_inside():
    _run("tiny", "1152x648")


if __name__ == "__main__":
    import tempfile
    import tkinter as tk

    mode, size = sys.argv[1], sys.argv[2]

    def window(size: str):
        import tkinter as tk

        os.environ["ALLY_NEO_HOME"] = tempfile.mkdtemp(prefix="cometa-chrome-")
        from ally_neo.demo import demo_snapshot
        from ally_neo.display import VideoWindow
        from ally_neo.logbuf import LogBuffer

        VideoWindow.set_fullscreen = lambda self, on: setattr(self, "_fullscreen", bool(on))
        snap = demo_snapshot()
        try:
            win = VideoWindow(log_buffer=LogBuffer(), snapshot_provider=lambda: snap)
        except tk.TclError:
            sys.exit(NO_DISPLAY)
        win.root.minsize(1, 1)
        win.root.maxsize(1920, 1080)
        w, h = map(int, size.split("x"))
        win.root.geometry(f"{w}x{h}+0+0")
        win.root.update()
        win._relayout()
        win.root.update()
        return win

    def rect(widget) -> tuple[int, int, int, int]:
        return (widget.winfo_x(), widget.winfo_y(), widget.winfo_width(), widget.winfo_height())

    if mode == "grid":
        win = window(size)
        layout = win._layout
        assert layout.video == (168, 72, 948, 560), layout.video
        expected = (
            (win._topbar, layout.bar),
            (win._left_rail, layout.rail_l),
            (win._center, layout.video),
            (win._alert_zone, layout.alert),
            (win._right_rail, layout.rail_r),
            (win._tele_strip, layout.tele),
        )
        for widget, target in expected:
            got = rect(widget)
            assert got == target, (str(widget), got, target)
        assert win._canvas_wh == (948, 560), win._canvas_wh
        win._handle_close()
    elif mode == "resize":
        win = window("1600x900")
        assert win._layout.video == (184, 76, 1240, 644), win._layout.video
        assert win._canvas_wh == (1240, 644), win._canvas_wh
        win.root.geometry("1280x800+0+0")
        win.root.update()
        win._relayout()
        win.root.update()
        assert win._layout.video == (168, 72, 948, 560), win._layout.video
        assert win._canvas_wh == (948, 560), win._canvas_wh
        win._handle_close()
    elif mode == "bar":
        win = window("1280x800")
        cells = win._layout.bar_cells

        def inside(widget, cell) -> bool:
            x, y, width, height = cell
            return (
                widget.winfo_x() >= x - 1
                and widget.winfo_y() >= y - 1
                and widget.winfo_x() + widget.winfo_width() <= x + width + 1
                and widget.winfo_y() + widget.winfo_height() <= y + height + 1
            )

        checks = (
            (win._mark, "marca"),
            (win._link_chip, "enlace"),
            (win._flight_chip, "tiempo"),
            (win._chips["gps"], "gps"),
            (win._chips["mode"], "modo"),
            (win._chips["safe"], "seguro"),
            (win._batt_cv, "bateria"),
            (win._log_btn, "registro"),
            (win._menu_btn, "menu"),
        )
        for widget, key in checks:
            assert widget.winfo_manager() == "place", (key, widget.winfo_manager())
            assert inside(widget, cells[key]), (
                key,
                (widget.winfo_x(), widget.winfo_y(), widget.winfo_width(), widget.winfo_height()),
                cells[key],
            )
        assert win._link_sub.winfo_manager() == "place"
        assert win._tele_labels["vs"].cget("text") == "VERTICAL"
        from ally_neo.demo import demo_snapshot

        win._update_chrome(demo_snapshot(), "demo", "", False, 0.0)
        win.root.update()
        assert "-24" in str(win._tele["alt"][0].cget("font"))  # px, no puntos
        # 1:02:03 con «VUELO» debe caber en la celda (antes se comía el último dígito).
        from dataclasses import replace

        hours = replace(demo_snapshot(), flight_time_s=3723.0)
        win._snapshot_provider = lambda: hours
        win._update_chrome(hours, "demo", "", False, 0.0)
        win.root.update()
        assert win._flight_chip._shown[0] == "1:02:03", win._flight_chip._shown
        assert win._flight_chip.winfo_reqwidth() <= cells["tiempo"][2], (
            win._flight_chip.winfo_reqwidth(),
            cells["tiempo"][2],
        )
        assert win._log_btn.key == "F1"
        batt_texts = [
            win._batt_cv.itemcget(i, "text")
            for i in win._batt_cv.find_all()
            if win._batt_cv.type(i) == "text"
        ]
        assert batt_texts == ["62%", "7.65 V"], batt_texts
        win._handle_close()
    elif mode == "fold":
        win = window("1024x768")
        assert "no_dji_neo" in win._bar_fold and "no_shortcut_sub" in win._bar_fold
        assert win._brand_sub.winfo_manager() == ""
        assert win._tele_labels["vs"].cget("text") == "VERT."
        assert win._tele_labels["dist"].cget("text") == "DIST."
        assert win._tele_folded is True
        # A 1024 el chip pierde «VUELO» y muestra solo el tiempo, pero entero.
        from ally_neo.demo import demo_snapshot

        win._update_chrome(demo_snapshot(), "", "", False, 0.0)
        win.root.update()
        assert win._flight_chip._shown[0] == "01:23", win._flight_chip._shown
        assert win._flight_chip.winfo_reqwidth() <= win._layout.bar_cells["tiempo"][2]
        assert win._log_btn.key == "", "sin F1: REGISTRO cabe en 80 px"
        batt_texts = [
            win._batt_cv.itemcget(i, "text")
            for i in win._batt_cv.find_all()
            if win._batt_cv.type(i) == "text"
        ]
        assert batt_texts == ["62%"], batt_texts  # el voltaje no cabe y no debe pisar el %
        win._handle_close()
    elif mode == "dim":
        win = window("1280x800")
        root = win.root
        bad: list[str] = []

        def walk(widget):
            for child in widget.winfo_children():
                yield child
                yield from walk(child)

        for widget in walk(root):
            if isinstance(widget, tk.Label):
                if str(widget.cget("fg")).upper() == "#666666":
                    bad.append(str(widget))
            elif isinstance(widget, tk.Canvas):
                for item in widget.find_all():
                    if widget.type(item) == "text":
                        try:
                            if str(widget.itemcget(item, "fill")).upper() == "#666666":
                                bad.append(f"{widget}:{item}")
                        except tk.TclError:
                            pass
        assert not bad, bad
        win._handle_close()
    elif mode == "rails":
        win = window("1280x800")
        assert win._btn_safe.winfo_height() == 80, win._btn_safe.winfo_height()
        assert win._btn_takeoff.winfo_height() == 88
        assert win._btn_rth.winfo_height() == 72
        assert win._btn_land.winfo_height() == 88
        assert win._btn_force.winfo_height() == 76
        assert (
            win._btn_takeoff.winfo_y()
            < win._btn_rth.winfo_y()
            < win._btn_land.winfo_y()
            < win._btn_force.winfo_y()
        )
        assert win._fauna_chip.winfo_height() == 80
        assert win._thr_stepper.winfo_height() == 64
        assert win._btn_sightings.winfo_height() == 64
        assert win._btn_photo.winfo_height() == 56
        assert win._btn_rec.winfo_height() == 56
        assert win._btn_sightings.enabled is True  # T12a: el dock ya existe
        assert win._gimbal_box.winfo_height() >= 168, win._gimbal_box.winfo_height()
        # El contenido del gimbal cabe: antes el segundo preset se quedaba en 2 px.
        assert win._gimbal_box.winfo_reqheight() <= win._gimbal_box.winfo_height()
        for b in win._gimbal_presets:
            assert b.winfo_ismapped() and b.winfo_height() == 48, (b.text, b.winfo_height())
        assert win._gimbal_cv.winfo_height() >= 96
        win._handle_close()
    elif mode == "fauna":
        import time as _time
        from types import SimpleNamespace

        from ally_neo.detect import DetectionResult

        win = window("1280x800")
        assert win.fauna_state() == ("off", 0, 0.0, "")
        texts = [
            win._fauna_chip.itemcget(i, "text")
            for i in win._fauna_chip.find_all()
            if win._fauna_chip.type(i) == "text"
        ]
        assert texts == ["YOLO APAGADO", "PULSA PARA BUSCAR"], texts
        win.settings["detect"] = True
        win.detection = SimpleNamespace(unavailable_reason=lambda: "", latest_result=lambda: None)
        assert win.fauna_state() == ("loading", 0, 0.0, "")
        now = _time.monotonic()
        win.detection = SimpleNamespace(
            unavailable_reason=lambda: "",
            latest_result=lambda: DetectionResult(1, [], frozenset(), now, 12.0, b"", 8, 8),
        )
        assert win.fauna_state() == ("idle", 0, 12.0, "")
        win.detection = SimpleNamespace(
            unavailable_reason=lambda: "",
            latest_result=lambda: DetectionResult(
                2, [(0.0, 0.0, 1.0, 1.0, 0.9)], frozenset({0}), now, 12.0, b"", 8, 8
            ),
        )
        active = win.fauna_state()
        assert active[0] == "active" and active[1] == 1
        win.detection = SimpleNamespace(
            unavailable_reason=lambda: "",
            latest_result=lambda: DetectionResult(3, [], frozenset(), now - 2.0, 0.0, b"", 8, 8),
        )
        assert win.fauna_state() == ("unavailable", 0, 0.0, "DETECTOR DETENIDO")
        applied: list[dict] = []
        win.detection = SimpleNamespace(
            unavailable_reason=lambda: "modelo no encontrado",
            latest_result=lambda: None,
            apply=lambda settings: applied.append(dict(settings)),
        )
        state = win.fauna_state()
        assert state[0] == "unavailable" and state[3] == "SIN MODELO"
        win._on_fauna()
        assert applied and applied[0]["detect"] is True
        win.settings["detect"] = False
        win.settings["detect_conf"] = 0.25
        win._thr_stepper.set(25, notify=False)
        win._thr_stepper.increment()
        assert win.settings["detect_conf"] == 0.30, win.settings["detect_conf"]
        win._handle_close()
    elif mode == "dock":
        import tempfile

        from ally_neo.sightings import SightingStore

        store = SightingStore(tempfile.mkdtemp(prefix="cometa-dock-"), session="2026-12-06_120000")
        sid = store.save(
            bytes(8 * 8 * 3), 8, 8, [(1.0, 1.0, 5.0, 5.0, 0.9)], conf=0.9, pos=(40.4168, -3.7038)
        )
        assert store.results.get(timeout=3).id == sid
        win = window("1280x800")
        win.sightings = store
        win.open_sightings()
        win.root.update()
        layout = win._layout
        assert win._sightings_panel.winfo_manager() == "place"
        panel = (
            win._sightings_panel.winfo_x(),
            win._sightings_panel.winfo_y(),
            win._sightings_panel.winfo_width(),
            win._sightings_panel.winfo_height(),
        )
        assert panel == layout.panel_rect, (panel, layout.panel_rect)
        center = (win._center.winfo_x(), win._center.winfo_y())
        assert center == layout.video_live[:2]
        assert win._canvas_wh == (layout.video_live[2], layout.video_live[3])
        assert win._left_rail.winfo_manager() == "place" and win._tele_strip.winfo_manager() == "place"
        assert len(win._sightings_dock.items) == 1
        win.close_sightings()
        win.root.update()
        assert win._sightings_panel.winfo_manager() == ""
        assert (win._center.winfo_x(), win._center.winfo_y()) == layout.video[:2]
        # A 1024 el vídeo se apila: preview de 144 arriba y el dock debajo.
        win.root.geometry("1024x768+0+0")
        win.root.update()
        win.open_sightings()
        win.root.update()
        stacked = win._layout
        assert win._sightings_panel.winfo_manager() == "place"
        panel = (
            win._sightings_panel.winfo_x(),
            win._sightings_panel.winfo_y(),
            win._sightings_panel.winfo_width(),
            win._sightings_panel.winfo_height(),
        )
        assert panel == stacked.panel_rect == (148, 208, 732, 400), (panel, stacked.panel_rect)
        assert win._center.winfo_height() == 144
        win.close_sightings()
        store.close()
        win._handle_close()
    elif mode == "menu":
        win = window("1280x800")
        assert win._cp.winfo_manager() == "place", "sin vídeo, la tarjeta de conexión se ve"
        assert win._video_fauna_chip.winfo_manager() == "", "la tarjeta no puede tapar el chip a medias"
        win.open_menu("conexion")
        win.root.update()
        assert win._cp.winfo_manager() == "", "con el menú abierto no puede quedar partida"
        assert win._video_fauna_chip.winfo_manager() == "place", "con el menú, el chip vuelve"
        strip = win.alert_strip
        assert strip.type(strip.find_all()[0]) != "text", "el fondo va antes que el texto"
        strip_texts = [strip.itemcget(i, "text") for i in strip.find_all() if strip.type(i) == "text"]
        assert any("YOLO APAGADO" in t for t in strip_texts), strip_texts
        idle_item = next(i for i in strip.find_all() if strip.type(i) == "text")
        idle_font = strip.itemcget(idle_item, "font")
        assert "-14" in idle_font, ("el reposo no puede gritar como un aviso", idle_font)
        layout = win._layout
        assert win.menu.winfo_manager() == "place"
        sheet = (win.menu.winfo_x(), win.menu.winfo_y(), win.menu.winfo_width(), win.menu.winfo_height())
        assert sheet == layout.panel_rect == (516, 72, 600, 560), (sheet, layout.panel_rect)
        assert win.menu.nav.winfo_width() == 152
        assert win.menu.close_btn.winfo_height() == 48
        assert all(b.winfo_height() == 46 for b in win.menu._tab_btns.values())
        assert (win._center.winfo_x(), win._center.winfo_width()) == (168, 348)
        assert win._left_rail.winfo_manager() == "place" and win._tele_strip.winfo_manager() == "place"
        win.menu.show("camara")
        win.root.update()
        assert win.menu.focus_move("down") is True
        assert win.menu._focus_index == 0
        assert all(getattr(b, "_dpad_ok", False) for b in win.menu._focusable_widgets())
        win.menu.show("vuelo")
        win.root.update()
        win.menu.focus_move("down")
        assert win.menu.focus_move("right") is False
        assert all(not getattr(b, "_dpad_ok", False) for b in win.menu._focusable_widgets())
        win.menu.focus_move("left")
        win.root.update()
        assert win._menu_visible is False
        win._hud_next = 0.0
        win._refresh_ui()
        win.root.update()
        assert win._cp.winfo_manager() == "place", "al cerrar el menú vuelve la tarjeta"
        assert win._video_fauna_chip.winfo_manager() == "", "y el chip se aparta otra vez"
        win._handle_close()
    elif mode == "camera":
        from ally_neo.demo import demo_snapshot

        win = window(size)
        win.open_menu("camara")
        win.root.update()
        menu = win.menu
        # fauna primero: el umbral del menú queda por encima del HUD
        assert menu._menu_thr.winfo_rooty() < menu._hud.winfo_rooty()
        assert menu._fauna_btn.text in ("ACTIVAR YOLO", "DESACTIVAR YOLO")
        # raíl -> menú
        win.update_setting("detect_conf", 0.65)
        menu.refresh(demo_snapshot(), "", "", True)
        win.root.update()
        assert menu._menu_thr.value == 0.65
        # menú -> raíl
        menu._menu_thr.on_change(0.35)
        win._hud_next = 0.0  # sin esperar el refresco de ~12 Hz
        win._refresh_ui()
        win.root.update()
        assert abs(float(win.settings["detect_conf"]) - 0.35) < 1e-9
        assert win._thr_stepper.value == 35
        # F6 (o el toque) cambia la etiqueta del botón en el siguiente refresco
        before = menu._fauna_btn.text
        win.toggle_detection()
        menu.refresh(demo_snapshot(), "", "", True)
        assert menu._fauna_btn.text != before
        # nada de lo que se pinta en CÁMARA se sale de la hoja por la derecha
        page = menu.pages["camara"]
        right = page.winfo_rootx() + page.winfo_width()
        for widget in (menu._menu_thr, menu._hud, menu._rec, menu._csv, menu._fauna_btn):
            assert widget.winfo_rootx() + widget.winfo_width() <= right + 1, widget
        win._handle_close()
    elif mode == "warnpanel":
        from dataclasses import replace

        from ally_neo.demo import demo_snapshot

        win = window(size)
        lost = replace(demo_snapshot(), link_age_s=12.0)
        win._snapshot_provider = lambda: lost
        win.open_menu("conexion")
        win.root.update()
        win._refresh_ui()
        win.root.update()
        strip = win.alert_strip
        assert strip.winfo_ismapped(), "la franja debe verse con el menú abierto"
        assert strip._flight.startswith("ENLACE PERDIDO"), strip._flight
        assert strip.type(strip.find_all()[0]) != "text", "el fondo va antes que el texto"
        warn_texts = [strip.itemcget(i, "text") for i in strip.find_all() if strip.type(i) == "text"]
        assert any(t.startswith("ENLACE PERDIDO") for t in warn_texts), warn_texts
        assert strip.winfo_height() == win._layout.alert[3]
        assert win._layout.video_live[3] >= 144
        win.close_menu()
        win.open_sightings()
        win.root.update()
        win._refresh_ui()
        win.root.update()
        assert strip.winfo_ismapped(), "la franja debe verse con el dock abierto"
        assert strip._flight.startswith("ENLACE PERDIDO"), strip._flight
        assert win._layout.video_live[3] >= 144
        win.close_sightings()
        win._handle_close()
    elif mode == "sistema":
        from ally_neo.ui_menu import SHORTCUTS

        win = window(size)
        win.open_menu("sistema")
        win.root.update()
        found = []

        def walk(widget):
            for child in widget.winfo_children():
                if isinstance(child, tk.Label) and child.cget("text") == SHORTCUTS:
                    found.append(child)
                walk(child)

        walk(win.menu.pages["sistema"])
        assert len(found) == 1, found
        lbl = found[0]
        assert lbl.winfo_reqwidth() <= lbl.winfo_width() + 1, (
            lbl.winfo_reqwidth(),
            lbl.winfo_width(),
        )
        assert lbl.winfo_reqheight() <= lbl.winfo_height() + 1, (
            lbl.winfo_reqheight(),
            lbl.winfo_height(),
        )
        win._handle_close()
    elif mode == "registro":
        win = window(size)
        win.open_menu("registro")
        win.root.update()
        acts, nav = win.menu._log_rows
        assert acts.winfo_rooty() + acts.winfo_height() <= nav.winfo_rooty() + 1, "dos filas a 1024"
        assert all(b.winfo_height() == 48 for b in win.menu._log_acts)
        assert win.menu.close_btn.winfo_height() == 48, "CERRAR no puede quedar aplastado"
        assert all(b.winfo_height() == 42 for b in win.menu._tab_btns.values())
        page = win.menu.pages["registro"]
        right = page.winfo_rootx() + page.winfo_width()
        for widget in (win.menu._log_levels, win.menu._log_cats, win.menu._log_cats2):
            assert widget.winfo_rootx() + widget.winfo_width() <= right + 1, widget
        win._handle_close()
    elif mode == "tiny":
        win = window(size)
        box = win._gimbal_box
        assert box.winfo_reqheight() <= box.winfo_height(), (box.winfo_reqheight(), box.winfo_height())
        assert all(b.winfo_ismapped() and b.winfo_height() == 48 for b in win._gimbal_presets)
        rail = win._right_rail
        bottom = rail.winfo_rooty() + rail.winfo_height()
        for widget in (box, *win._gimbal_presets, win._btn_rec):
            assert widget.winfo_rooty() + widget.winfo_height() <= bottom + 1, widget
        win.open_menu("conexion")
        win.root.update()
        assert win.menu.close_btn.winfo_height() == 48
        tabs = list(win.menu._tab_btns.values())
        assert all(24 <= b.winfo_height() < 42 for b in tabs), [b.winfo_height() for b in tabs]
        last = tabs[-1]
        assert win.menu.close_btn.winfo_rooty() >= last.winfo_rooty() + last.winfo_height() - 1
        win._handle_close()
    else:
        win = window(size)
        zones = (win._topbar, win._left_rail, win._center, win._alert_zone, win._right_rail, win._tele_strip)
        canvas = win.canvas
        win.root.geometry("1600x900+0+0")
        win.root.update()
        win._relayout()
        win.root.update()
        assert all(zone.winfo_exists() for zone in zones)
        assert win.canvas is canvas
        assert win._layout.video == (184, 76, 1240, 644), win._layout.video
        win._handle_close()
    sys.exit(0)
