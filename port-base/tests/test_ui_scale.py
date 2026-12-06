"""Escala HiDPI: los tamaños de diseño (96 ppp) pasan a píxeles reales en un solo sitio."""

from __future__ import annotations

import pytest

from ally_neo import ui_layout
from ally_neo import ui_theme as th


@pytest.fixture(autouse=True)
def _restore_scale():
    yield
    th.set_scale(1.0)


def test_scale_one_is_identity():
    assert th.S(10) == 10
    assert th.px(12) == -12


def test_sizes_and_fonts_follow_the_scale():
    th.set_scale(1.5)
    assert th.S(10) == 15
    assert th.S(1) == 2  # redondeo hacia arriba en el medio: nada baja a 0
    assert th.S(0) == 0
    assert th.S(-8) == -12
    assert th.px(12) == -18
    assert th.ui(10)[1] == -15


def test_scale_is_clamped_to_a_sane_range():
    th.set_scale(0.2)
    assert th.SCALE == 1.0
    th.set_scale(9)
    assert th.SCALE == 3.0


def test_scale_from_env_wins(monkeypatch):
    monkeypatch.setenv("ALLY_NEO_UI_SCALE", "2")
    assert th.init_scale(None) == 2.0
    monkeypatch.setenv("ALLY_NEO_UI_SCALE", "basura")
    assert th.init_scale(None) == 1.0  # fuera de Windows, sin pantalla que consultar


def test_layout_at_scale_keeps_the_logical_preset_and_fills_the_window():
    # Legion Go: 2560x1600 al 150 % son 1707x1067 lógicos (preset 1600), no el preset 1920.
    lay = ui_layout.compute_layout(2560, 1600, scale=1.5)
    assert lay.preset == "1600"
    assert lay.bar == (0, 0, 2560, 114)  # 76 px de diseño
    assert lay.rail_l[2] == 276 and lay.rail_r[2] == 264
    assert lay.tele == (0, 1600 - 156, 2560, 156)
    x, y, w, h = lay.video
    assert (x, y) == (276, 114) and x + w + lay.rail_r[2] == 2560
    assert y + h + lay.alert[3] + lay.tele[3] == 1600
    last = lay.bar_cells["menu"]
    assert last[0] + last[2] == 2560 - 18  # la barra llega justo al margen derecho


def test_layout_scale_one_is_unchanged():
    assert ui_layout.compute_layout(1280, 800) == ui_layout.compute_layout(1280, 800, scale=1.0)


def test_folds_use_logical_width():
    assert ui_layout.bar_fold(1536, 1.5) == ui_layout.ALL_FOLDS  # 1024 lógicos
    assert ui_layout.bar_fold(1920, 1.5) == frozenset()


# ---- bloque MANDO de la telemetría: qué sticks se pintan y por qué ----
from types import SimpleNamespace  # noqa: E402

from ally_neo.display import sticks_view  # noqa: E402

PAD = SimpleNamespace(lx=0.5, ly=-0.25, rx=0.0, ry=1.0)
KEYS = (0.0, 0.0, 0.0, 0.0, 0.0)
NEUTRAL = (1024, 1024, 1024, 1024)


def _snap(**kw):
    base = dict(stage="live", dry=False, awaiting_neutral=False, last_sticks=NEUTRAL)
    return SimpleNamespace(**{**base, **kw})


def test_sticks_without_session_show_the_physical_pad():
    vals, head, detail = sticks_view(None, PAD, KEYS)
    assert vals == (0.5, -0.25, 0.0, 1.0)
    assert head[0] == "MANDO" and detail[0] == "sticks del mando"


def test_sticks_under_seguro_show_the_pad_and_say_why_nothing_is_sent():
    # Antes pintaba lo enviado (neutro): con SEGURO los pads parecían muertos.
    vals, _head, detail = sticks_view(_snap(dry=True), PAD, KEYS)
    assert vals == (0.5, -0.25, 0.0, 1.0)
    assert detail[0] == "SEGURO · sin envío"


def test_sticks_waiting_for_neutral_show_the_pad_and_ask_to_centre():
    vals, _head, detail = sticks_view(_snap(awaiting_neutral=True), PAD, KEYS)
    assert vals == (0.5, -0.25, 0.0, 1.0)
    assert detail[0] == "centra los sticks"


def test_sticks_armed_show_what_the_drone_receives():
    snap = _snap(last_sticks=(1024 + 660, 1024, 1024 - 330, 1024))  # roll, pitch, throttle, yaw
    vals, _head, detail = sticks_view(snap, PAD, KEYS)
    assert vals == (0.0, -0.5, 1.0, 0.0)
    assert detail[0] == "sticks al dron"


def test_sticks_without_pad_fall_back_to_keyboard_and_warn():
    vals, head, detail = sticks_view(None, None, (1.0, 0.0, -1.0, 0.0, 0.0))
    assert vals == (1.0, 0.0, -1.0, 0.0)
    assert head[0] == "SIN MANDO" and detail[0] == "teclado"


def test_a_mute_pad_is_called_out():
    _vals, head, detail = sticks_view(None, PAD, KEYS, mute=True)
    assert head[0] == "MANDO MUDO" and "MENÚ" in detail[0]
