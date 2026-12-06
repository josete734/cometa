"""Tarjeta de conexión, toasts y confirmación Geist (Tarea 14 de 1.7.0), con Tk en subproceso."""

from __future__ import annotations

import os
import subprocess
import sys

import pytest

NO_DISPLAY = 77


def _run(mode: str, size: str = "1280x800") -> None:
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


def test_connection_texts_fit_at_1280_and_1024():
    _run("texts")


def test_toast_wraps_two_lines_and_keeps_the_full_text_in_the_log():
    _run("toast")


def test_confirmation_stays_inside_the_video_rect():
    _run("confirm")


def test_frozen_badge_lost_link_and_demo_do_not_contradict():
    _run("states")


def test_connect_card_stays_in_the_video_rect_at_every_size():
    _run("sizes")


def test_escape_priority_confirm_then_panel_then_exit():
    from types import SimpleNamespace

    from ally_neo.display import VideoWindow

    calls: list[str] = []
    fake = SimpleNamespace(
        _confirm_frame=object(),
        _menu_visible=True,
        _cancel_confirm=lambda: calls.append("confirm"),
        close_menu=lambda: calls.append("menu"),
        request_exit=lambda: calls.append("exit"),
    )
    VideoWindow._escape(fake)
    assert calls == ["confirm"]
    fake._confirm_frame = None
    VideoWindow._escape(fake)
    assert calls == ["confirm", "menu"]
    fake._menu_visible = False
    VideoWindow._escape(fake)
    assert calls == ["confirm", "menu", "exit"]


if __name__ == "__main__":
    import tempfile
    import tkinter as tk

    mode, size = sys.argv[1], sys.argv[2]
    os.environ["ALLY_NEO_HOME"] = tempfile.mkdtemp(prefix="cometa-connect-")

    from ally_neo.display import VideoWindow
    from ally_neo.logbuf import LogBuffer
    from ally_neo.loop import SessionSnapshot
    from ally_neo.ui_theme import TouchButton

    VideoWindow.set_fullscreen = lambda self, on: setattr(self, "_fullscreen", bool(on))
    win = VideoWindow(log_buffer=LogBuffer(), snapshot_provider=lambda: None)
    win.root.maxsize(1920, 1080)
    # El buffer solo recibe líneas si el logger de la app lo tiene enganchado.
    import logging

    from ally_neo.logbuf import BufferHandler

    logger = logging.getLogger("ally_neo")
    logger.setLevel(logging.DEBUG)
    handler = BufferHandler(win.log_buffer)
    handler.setFormatter(logging.Formatter("%(levelname)-5s %(name)s: %(message)s"))
    logger.addHandler(handler)

    def resize(value: str) -> None:
        w, h = map(int, value.split("x"))
        win.root.geometry(f"{w}x{h}+0+0")
        win.root.update()
        win._relayout()
        win.root.update()

    def walk(widget):
        for child in widget.winfo_children():
            yield child
            yield from walk(child)

    def card_rect() -> tuple[int, int, int, int]:
        x = win._cp.winfo_rootx() - win.root.winfo_rootx()
        y = win._cp.winfo_rooty() - win.root.winfo_rooty()
        return (x, y, win._cp.winfo_width(), win._cp.winfo_height())

    def actions_inside_card() -> None:
        card = card_rect()
        for frame in win._cp_sets.values():
            if not frame.winfo_ismapped():
                continue
            for button in frame.winfo_children():
                assert button.winfo_ismapped(), button
                top = button.winfo_rooty() - win.root.winfo_rooty()
                assert card[1] <= top and top + button.winfo_height() <= card[1] + card[3]

    try:
        if mode == "texts":
            resize("1280x720")
            long_error = (
                "No se pudo conectar: cierra DJI Fly, revisa que el Wi-Fi del dron esté libre y "
                "vuelve a intentarlo. Si sigue igual, reempareja el Neo y espera a que parpadeen "
                "sus LED; el registro completa la causa exacta."
            )
            for size_ in ("1280x720", "1024x768"):
                resize(size_)
                for stage, text in (
                    ("retry", "Reintentando Bluetooth"),
                    ("ble_button", "PULSA EL BOTÓN DEL NEO"),
                    ("error", long_error),
                ):
                    win._update_chrome(None, stage, text, False, 0.0)
                    win.root.update()
                    layout = win._layout
                    assert card_rect() == layout.connect_card, (size_, stage, card_rect())
                    assert win._cp_text.winfo_reqwidth() <= win._cp.winfo_width() + 1
                    actions_inside_card()
                # Recuperación en frío: la acción principal debe verse y alcanzarse.
                recovery = SessionSnapshot(stage="live", session_age_s=30.0)
                win._snapshot_provider = lambda snap=recovery: snap
                win._update_chrome(recovery, "", "", False, 0.0)
                win.root.update()
                assert win._cp_mode == "recovery"
                assert win._cp_sets["recovery"].winfo_ismapped()
                actions_inside_card()
            win._handle_close()
        elif mode == "toast":
            resize(size)
            text = (
                "El vídeo se ha congelado y el dron sigue en el aire: pide un keyframe desde "
                "la cámara o aterriza antes de seguir, y revisa el registro completo para ver "
                "la causa exacta del enlace."
            )
            win.toast(text)
            win._hud_next = 0.0
            win._refresh_ui()
            win.root.update()
            strip = win.alert_strip
            assert strip._toast == text
            toast_items = [
                item
                for item in strip.find_all()
                if strip.type(item) == "text" and strip.itemcget(item, "text") != "MARCAR"
            ]
            assert 1 <= len(toast_items) <= 2, [strip.itemcget(i, "text") for i in toast_items]
            lines = [strip.itemcget(item, "text") for item in toast_items]
            assert any("vídeo se ha congelado" in line for line in lines), lines
            assert all("-15" in strip.itemcget(item, "font") for item in toast_items)
            items, _ = win.log_buffer.drain_since(0)
            assert any(text in shown for _seq, _level, _stamp, shown in items), items
            win._handle_close()
        elif mode == "confirm":
            resize(size)
            body = (
                "El dron perderá el enlace y aplicará su propia acción (sin verificar). "
                "Aterriza antes si puedes; si no, vuelve a conectar cuando esté en el suelo."
            )
            win.confirm("¿VOLVER A CASA?", body, "VOLVER Y ATERRIZAR", lambda: None)
            win.root.update()
            frame = win._confirm_frame
            assert frame is not None
            rect = (
                frame.winfo_rootx() - win.root.winfo_rootx(),
                frame.winfo_rooty() - win.root.winfo_rooty(),
                frame.winfo_width(),
                frame.winfo_height(),
            )
            assert rect == win._layout.confirm, (rect, win._layout.confirm)
            video = win._layout.video
            assert video[0] <= rect[0] and rect[0] + rect[2] <= video[0] + video[2]
            assert video[1] <= rect[1] and rect[1] + rect[3] <= video[1] + video[3]
            buttons = [child for child in walk(frame) if isinstance(child, TouchButton)]
            assert len(buttons) == 2 and all(button.winfo_ismapped() for button in buttons)
            labels = [child for child in walk(frame) if isinstance(child, tk.Label) and child.cget("text")]
            assert any("El dron perderá" in label.cget("text") for label in labels)
            assert all(label.cget("text").count("\n") <= 2 for label in labels)
            win._cancel_confirm()
            win.root.update()
            win._handle_close()
        elif mode == "states":
            from dataclasses import replace

            from ally_neo import ui_theme as th
            from ally_neo.demo import demo_snapshot

            resize(size)
            snap = demo_snapshot()
            win._snapshot_provider = lambda: snap
            win._update_chrome(snap, "", "", False, 0.0)
            win.root.update()
            assert win._cp_badge.winfo_manager() == "pack"
            assert win._cp_badge._shown[0] == "VÍDEO CONGELADO"
            lost = replace(snap, link_age_s=6.0)
            win._snapshot_provider = lambda: lost
            win._update_chrome(lost, "", "", False, 0.0)
            win.root.update()
            assert win._cp_badge.winfo_manager() == ""
            assert win._cp_title.cget("text") == "ENLACE PERDIDO"
            win.open_menu("conexion")
            win._update_chrome(lost, "", "", False, 0.0)
            win.root.update()
            assert win._cp.winfo_manager() == ""
            assert win._link_chip._shown[0] == "ENLACE PERDIDO"
            win.close_menu()
            win.set_banner("demo", "DEMO · SIN DRON")
            win._snapshot_provider = lambda: snap
            win._update_chrome(snap, "demo", "DEMO · SIN DRON", False, 0.0)
            win.root.update()
            assert win._cp.winfo_manager() == ""
            assert win._link_chip._shown[0] == "DEMO · SIN DRON"
            assert win._link_chip._shown[1] == (th.BLU_BG, th.BLU_LINE, th.TXT)
            win._handle_close()
        elif mode == "sizes":
            from ally_neo.demo import demo_snapshot

            for size_ in ("1024x768", "1152x648", "1280x720", "1280x800", "1600x900", "1920x1080"):
                resize(size_)
                win._update_chrome(demo_snapshot(), "", "", False, 0.0)
                win.root.update()
                layout = win._layout
                card = card_rect()
                assert card == layout.connect_card, (size_, card, layout.connect_card)
                video = layout.video
                assert video[0] <= card[0] and card[0] + card[2] <= video[0] + video[2]
                assert video[1] <= card[1] and card[1] + card[3] <= video[1] + video[3]
                actions_inside_card()
            win._handle_close()
        else:
            raise AssertionError(mode)
    except tk.TclError as exc:
        if "no display" in str(exc).lower():
            sys.exit(NO_DISPLAY)
        raise
