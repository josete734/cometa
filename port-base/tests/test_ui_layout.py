"""Ningún control del menú se pierde en pantallas menores que la Legion (Tk real, un proceso por tamaño)."""

from __future__ import annotations

import os
import subprocess
import sys
import tempfile
import tkinter as tk

import pytest

from ally_neo.demo import demo_snapshot
from ally_neo.logbuf import LogBuffer
from ally_neo.ui_theme import ScrollArea, Segmented, Stepper, Switch, TouchButton

NO_DISPLAY = 77
TABS = ("conexion", "vuelo", "mando", "seguridad", "camara", "registro", "sistema")
CONTROLS = (TouchButton, Segmented, Stepper, Switch)


def _run(*args: str) -> None:
    # UTF-8 de ida y vuelta: en Windows la tubería va en cp1252, que no tiene «▼» (y el fallo se perdería).
    env = {**os.environ, "PYTHONIOENCODING": "utf-8"}
    cmd = [sys.executable, __file__, *args]
    r = subprocess.run(cmd, capture_output=True, encoding="utf-8", env=env, timeout=120, check=False)
    if r.returncode == NO_DISPLAY:
        pytest.skip("sin pantalla para Tk")
    assert r.returncode == 0, r.stdout[-3000:] + r.stderr[-3000:]


def test_every_menu_control_is_reachable_at_1280x720():
    """1280x720 (un portátil de 1920x1080 al 150 %): TECLADO EN PANTALLA y PROBAR VIBRACIÓN no se pintaban."""
    _run("reachable", "1280x720", ",".join(TABS))


def test_registro_keeps_every_button_on_a_1024_wide_screen():
    _run("reachable", "1024x768", "registro")


def test_the_menu_pages_keep_every_control_reachable_on_the_legion_screen():
    """El menú vive ahora dentro del vídeo (948x560 a 1280x800) y la hoja de T13a
    admite scroll: hasta entonces se exige que no se pierda ningún control."""
    _run("reachable", "1280x800", ",".join(TABS))


def test_the_window_cannot_shrink_below_1280x720():
    """Más estrecha, VUELO, SEGURIDAD y CÁMARA recortan controles."""
    _run("minsize", "1280x800", "1280x720")


def test_a_smaller_screen_sets_its_own_minimum_and_warns():
    _run("minsize", "1024x768", "1024x708")  # 60 px para la barra de tareas, como el alto inicial


def _walk(w):
    for ch in w.winfo_children():
        yield ch
        yield from _walk(ch)


def _text_fits(b: tk.Canvas) -> bool:
    w, h = b.winfo_width(), b.winfo_height()
    for item in b.find_all():
        if b.type(item) == "text":
            x1, y1, x2, y2 = b.bbox(item)
            if x1 < 0 or y1 < 0 or x2 > w or y2 > h:
                return False
    return True


def _visible_in(w: tk.Misc, box: tk.Misc) -> bool:
    x, y = w.winfo_rootx(), w.winfo_rooty()
    bx, by = box.winfo_rootx(), box.winfo_rooty()
    return (
        w.winfo_viewable()  # pack desmapea lo que no cabe (el control o su sección entera)
        and x >= bx - 1
        and y >= by - 1
        and x + w.winfo_width() <= bx + box.winfo_width() + 1
        and y + w.winfo_height() <= by + box.winfo_height() + 1
    )


def _area_of(w: tk.Misc) -> ScrollArea | None:
    p = w.master
    while p is not None:
        if isinstance(p, ScrollArea):
            return p
        p = p.master
    return None


def _hidden_on_purpose(w: tk.Misc, page: tk.Misc) -> bool:
    """Quitado a propósito (pack_forget/place_forget, p. ej. un panel plegado): no cuenta como perdido."""
    while w is not page:
        if not w.winfo_manager():
            return True
        w = w.master
    return False


def _lost_controls(win, page) -> list[str]:
    """Controles que no se ven enteros ni desplazando hasta ellos el área a la que pertenecen."""
    lost = []
    for w in _walk(page):
        if not isinstance(w, CONTROLS) or isinstance(w.master, Segmented) or _hidden_on_purpose(w, page):
            continue
        area = _area_of(w)
        box = page
        if area is not None:
            inner = area.inner
            area.canvas.yview_moveto((w.winfo_rooty() - inner.winfo_rooty()) / max(1, inner.winfo_height()))
            win.root.update()
            box = area.canvas
        parts = list(w._btns.values()) if isinstance(w, Segmented) else [w]
        seen = all(_visible_in(p, box) and _visible_in(p, page) for p in parts)
        if not seen or not all(_text_fits(p) for p in parts if isinstance(p, TouchButton)):
            lost.append(getattr(w, "text", "") or type(w).__name__)
    return lost


def _window(size: str, *, keep_minsize: bool = False):
    os.environ["ALLY_NEO_HOME"] = tempfile.mkdtemp(prefix="cometa-layout-")
    from ally_neo.display import VideoWindow

    VideoWindow.set_fullscreen = lambda self, on: setattr(self, "_fullscreen", bool(on))
    snap = demo_snapshot()
    try:
        win = VideoWindow(log_buffer=LogBuffer(), snapshot_provider=lambda: snap)
    except tk.TclError:
        sys.exit(NO_DISPLAY)
    if keep_minsize:
        return win
    w, h = map(int, size.split("x"))
    win.root.minsize(1, 1)  # la de la app es 1280x720 si la pantalla da: aquí se miden tamaños menores
    win.root.maxsize(w, h)
    win.root.geometry(f"{w}x{h}+0+0")
    win.root.update()
    return win


def _check_minsize(screen: str, expected: str) -> None:
    import logging

    sw, sh = map(int, screen.split("x"))
    tk.Misc.winfo_screenwidth = lambda self: sw
    tk.Misc.winfo_screenheight = lambda self: sh
    warnings: list[str] = []
    handler = logging.Handler(logging.WARNING)
    handler.emit = lambda rec: warnings.append(rec.getMessage())
    logging.getLogger("ally_neo").addHandler(handler)
    win = _window(screen, keep_minsize=True)
    got = "{}x{}".format(*win.root.minsize())
    win._handle_close()
    small = sw < 1280 or sh < 720
    warned = any(screen in m for m in warnings)
    if got != expected or warned != small:
        print(f"pantalla {screen}: mínimo {got} (esperado {expected}), aviso={warned} {warnings}")
        sys.exit(1)


def _main(mode: str, size: str, arg: str) -> None:
    if mode == "minsize":
        _check_minsize(size, arg)
        return
    win = _window(size)
    failures = []
    for tab in arg.split(","):
        win.open_menu(tab)
        win.root.update()
        page = win.menu.pages[tab]
        if mode == "reachable":
            lost = _lost_controls(win, page)
            if lost:
                failures.append(f"{tab}: {lost}")
        else:
            bars = [a for a in _walk(page) if isinstance(a, ScrollArea) and a.scrolls]
            if bars:
                failures.append(f"{tab}: necesita scroll a {size}")
    win._handle_close()
    if failures:
        print("\n".join(failures))
        sys.exit(1)


if __name__ == "__main__":
    _main(*sys.argv[1:4])
