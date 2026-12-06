"""MARCAR y despacho del D-pad por contexto (Tarea 12b de 1.7.0)."""

from __future__ import annotations

import dataclasses
import os
import queue
import subprocess
import sys
import threading
import time
from pathlib import Path
from types import SimpleNamespace

import pytest

from ally_neo import ui_menu
from ally_neo.display import VideoWindow
from ally_neo.sightings import Sighting
from ally_neo.ui_theme import GRN

NO_DISPLAY = 77


def _dispatch(**_kw):
    calls: list[tuple] = []

    class Dock:
        detail = False

        def move(self, delta):
            calls.append(("move", delta))

        def open_detail(self):
            calls.append(("detail",))

        def back(self):
            calls.append(("back",))

    fake = SimpleNamespace(
        _confirm_frame=None,
        _menu_visible=False,
        _sightings_open=False,
        _sightings_dock=Dock(),
        _mark_lockout_until=0.0,
        root=SimpleNamespace(focus_get=lambda: None),
        menu=SimpleNamespace(focus_move=lambda ev: calls.append(("menu", ev))),
        toggle_detection=lambda: calls.append(("fauna",)),
        open_sightings=lambda: calls.append(("open",)),
        mark=lambda: calls.append(("mark",)),
        alert_strip=SimpleNamespace(accept=lambda: calls.append(("accept",))),
    )
    for key, value in _kw.items():
        setattr(fake, key, value)
    fake._dispatch_dpad = VideoWindow._dispatch_dpad.__get__(fake)
    return fake, calls


def test_dpad_flight_context():
    fake, calls = _dispatch()
    for event in ("up", "down", "left", "right"):
        fake._dispatch_dpad(event)
    assert calls == [("fauna",), ("accept",), ("mark",), ("open",)]


def test_dpad_list_context_never_marks():
    fake, calls = _dispatch()
    fake._sightings_open = True
    for event in ("up", "down", "right"):
        fake._dispatch_dpad(event)
    assert calls == [("move", -1), ("move", 1), ("detail",)]
    fake._dispatch_dpad("left")
    assert calls[-1] == ("back",) and ("mark",) not in calls
    assert fake._mark_lockout_until > time.monotonic()


def test_dpad_detail_left_goes_back():
    fake, calls = _dispatch()
    fake._sightings_open = True
    fake._sightings_dock.detail = True
    fake._dispatch_dpad("left")
    assert calls == [("back",)]


def test_dpad_ignored_with_confirm_open():
    fake, calls = _dispatch(_confirm_frame=object())
    for event in ("up", "down", "left", "right"):
        fake._dispatch_dpad(event)
    assert calls == []


def test_dpad_ignored_with_connection_card_open():
    fake, calls = _dispatch(_cp=SimpleNamespace(winfo_ismapped=lambda: True))
    fake._dispatch_dpad("up")
    assert calls == []


def test_dpad_menu_moves_focus():
    fake, calls = _dispatch(_menu_visible=True)
    fake._dispatch_dpad("down")
    assert calls == [("menu", "down")]


def test_dpad_left_after_closing_a_panel_is_locked_out():
    fake, calls = _dispatch(_mark_lockout_until=time.monotonic() + 1.0)
    fake._dispatch_dpad("left")
    assert calls == []


class _Results:
    def __init__(self, items):
        self._items = list(items)

    def get_nowait(self):
        if not self._items:
            raise queue.Empty
        return self._items.pop(0)


class _Store:
    def __init__(self, results=None):
        self.saved: list[tuple] = []
        self.results = _Results(results or [])

    def save(self, *args, **kwargs):
        self.saved.append((args, kwargs))
        return 1

    def list(self):
        return []


def _mark(**kw):
    toasts: list[tuple] = []
    fake = SimpleNamespace(
        _mark_last=0.0,
        _mark_lockout_until=0.0,
        _lock=threading.Lock(),
        _pending_frame=kw.get("fallback"),
        _last_rgb=None,
        _snap=SimpleNamespace(osd=kw["osd"]) if kw.get("osd") is not None else None,
        settings={"detect_conf": 0.25},
        detection=SimpleNamespace(latest_result=lambda: kw.get("result"))
        if kw.get("result") is not None
        else None,
        sightings=kw.get("store"),
        toast=lambda text, color=None: toasts.append((text, color)),
        _sightings_open=False,
        ui_log=lambda *_a, **_k: None,
    )
    fake.mark = VideoWindow.mark.__get__(fake)
    fake._drain_sighting_results = VideoWindow._drain_sighting_results.__get__(fake)
    return fake, toasts


def test_mark_saves_the_detection_frame_with_gps():
    result = SimpleNamespace(rgb=b"frame", w=4, h=4, boxes=[(0.0, 0.0, 1.0, 1.0, 0.9)])
    store = _Store()
    fake, toasts = _mark(result=result, osd={"lat": 40.4, "lon": -3.7, "height_m": 12.0}, store=store)
    assert fake.mark() is True
    args, kwargs = store.saved[0]
    assert args == (b"frame", 4, 4, [(0.0, 0.0, 1.0, 1.0, 0.9)])
    assert kwargs["source"] == "manual" and kwargs["pos"] == (40.4, -3.7)
    assert kwargs["height_m"] == 12.0
    assert toasts[-1][0] == "Guardando avistamiento…"
    assert fake.mark() is False  # antirrebote de 1,5 s


def test_mark_without_video_toasts_and_returns_false():
    fake, toasts = _mark(store=_Store())
    assert fake.mark() is False
    assert toasts and toasts[-1][0] == "SIN VÍDEO"


def test_mark_without_detection_uses_the_last_frame_and_no_gps():
    store = _Store()
    fake, _toasts = _mark(fallback=(b"last", 2, 2), osd={}, store=store)
    assert fake.mark() is True
    args, kwargs = store.saved[0]
    assert args[0] == b"last" and kwargs["pos"] is None
    assert kwargs["source"] == "manual"


def test_manual_result_toast_says_marcado_and_sin_gps():
    base = Sighting(1, "s", "t", 40.4, -3.7, 12.0, 0.0, 0.25, "manual", Path("a"), Path("b"), Path("c"))
    fake, toasts = _mark(store=_Store(results=[base]))
    fake._drain_sighting_results()
    assert toasts[-1] == ("#001 marcado · foto y GPS guardados", GRN)

    without_gps = dataclasses.replace(base, lat=None, lon=None)
    fake, toasts = _mark(store=_Store(results=[without_gps]))
    fake._drain_sighting_results()
    assert toasts[-1][0] == "#001 marcado · sin GPS"


def test_menu_focus_move_left_closes_and_empty_pages_do_nothing():
    calls: list[str] = []
    fake = SimpleNamespace(
        win=SimpleNamespace(close_menu=lambda: calls.append("close")),
        pages={},
        current="",
        _focus_index=-1,
    )
    fake.focus_move = ui_menu.MenuOverlay.focus_move.__get__(fake)
    fake._focusable_widgets = ui_menu.MenuOverlay._focusable_widgets.__get__(fake)
    assert fake.focus_move("up") is False
    assert fake.focus_move("left") is True
    assert calls == ["close"]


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


def test_dpad_ignored_with_entry_focused():
    _run()


if __name__ == "__main__":
    import tkinter as tk

    try:
        root = tk.Tk()
    except tk.TclError:
        sys.exit(NO_DISPLAY)
    root.withdraw()
    try:
        entry = tk.Entry(root)
        calls: list[tuple] = []
        fake = SimpleNamespace(
            _confirm_frame=None,
            _menu_visible=False,
            _sightings_open=False,
            _cp=None,
            root=SimpleNamespace(focus_get=lambda: entry),
            toggle_detection=lambda: calls.append(("fauna",)),
            open_sightings=lambda: calls.append(("open",)),
            mark=lambda: calls.append(("mark",)),
            alert_strip=SimpleNamespace(accept=lambda: calls.append(("accept",))),
            menu=SimpleNamespace(focus_move=lambda ev: calls.append(("menu", ev))),
        )
        fake._dispatch_dpad = VideoWindow._dispatch_dpad.__get__(fake)
        for event in ("up", "down", "left", "right"):
            fake._dispatch_dpad(event)
        assert calls == [], calls
    finally:
        root.destroy()
    sys.exit(0)


def test_open_dock_is_only_refreshed_when_a_save_result_arrives():
    # A 12 Hz releía todos los JSON del disco y redibujaba la lista en el hilo de Tk.
    store = _Store(results=[SimpleNamespace(message="disco lleno")])
    fake, _toasts = _mark(store=store)
    refreshed: list = []
    fake._sightings_open = True
    fake._sightings_dock = SimpleNamespace(refresh=refreshed.append)
    fake._drain_sighting_results()
    assert len(refreshed) == 1
    fake._drain_sighting_results()
    fake._drain_sighting_results()
    assert len(refreshed) == 1


def test_auto_result_toast_is_shown_once_and_never_claims_gps_without_a_fix():
    # 2026-12-06: cada mejora de foto repetía «#001 guardado», y decía «foto y GPS» con 0 satélites.
    base = Sighting(1, "s", "t", None, None, 0.0, 0.5, 0.25, "auto", Path("a"), Path("b"), Path("c"))
    better = dataclasses.replace(base, conf=0.9)
    fixed = dataclasses.replace(base, id=2, lat=40.4, lon=-3.7)
    fake, toasts = _mark(store=_Store(results=[base, better, better, fixed]))
    fake._drain_sighting_results()
    assert toasts == [("#001 guardado · foto, sin GPS", GRN), ("#002 guardado · foto y GPS", GRN)]
