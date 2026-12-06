"""Geometría pura de la ventana (Tarea 3 de 1.7.0)."""

from __future__ import annotations

import pytest

from ally_neo import ui_layout

ALL_FOLDS = {
    "no_dji_neo",
    "no_shortcut_sub",
    "mode_one_line",
    "time_hms",
    "vert_dist_short",
    "pad_side_hidden",
}


def inside(inner, outer) -> bool:
    x, y, w, h = inner
    ox, oy, ow, oh = outer
    return x >= ox and y >= oy and x + w <= ox + ow and y + h <= oy + oh


def overlap(a, b) -> bool:
    ax, ay, aw, ah = a
    bx, by, bw, bh = b
    return not (ax + aw <= bx or bx + bw <= ax or ay + ah <= by or by + bh <= ay)


def test_1280x800_rects():
    layout = ui_layout.compute_layout(1280, 800)
    assert layout.bar == (0, 0, 1280, 72)
    assert layout.rail_l == (0, 72, 168, 632)
    assert layout.video == (168, 72, 948, 560)
    assert layout.rail_r == (1116, 72, 164, 632)
    assert layout.alert == (168, 632, 948, 72)
    assert layout.tele == (0, 704, 1280, 96)
    # Centradas en el vídeo y recortadas a él (el 436/220 de DISENO no lo estaba).
    assert layout.confirm == (370, 192, 544, 320)
    assert layout.connect_card == (332, 84, 620, 536)


def test_1280x800_bar_cells():
    cells = ui_layout.compute_layout(1280, 800).bar_cells
    assert cells["marca"] == (12, 12, 124, 48)
    assert cells["enlace"] == (144, 12, 266, 48)
    assert cells["tiempo"] == (418, 12, 124, 48)
    assert cells["gps"] == (550, 12, 78, 48)
    assert cells["modo"] == (636, 12, 118, 48)
    assert cells["seguro"] == (762, 12, 130, 48)
    assert cells["bateria"] == (900, 12, 128, 48)
    assert cells["registro"] == (1036, 12, 108, 48)
    assert cells["menu"] == (1152, 12, 116, 48)


def test_panels_1280x800():
    sightings = ui_layout.compute_layout(1280, 800, "sightings")
    assert sightings.panel_rect == (696, 72, 420, 560)
    assert sightings.video_live == (168, 72, 528, 560)
    menu = ui_layout.compute_layout(1280, 800, "menu")
    assert menu.panel_rect == (516, 72, 600, 560)
    assert menu.video_live == (168, 72, 348, 560)


@pytest.mark.parametrize(
    ("w", "h", "video"),
    [
        (1280, 720, (168, 72, 948, 480)),
        (1366, 768, (168, 72, 1034, 528)),
        (1600, 900, (184, 76, 1240, 644)),
        (1920, 1080, (192, 80, 1544, 808)),
        (1024, 768, (148, 64, 732, 544)),
    ],
)
def test_video_for_each_size(w, h, video):
    assert ui_layout.compute_layout(w, h).video == video


def test_1024_stacks_with_a_144px_preview():
    layout = ui_layout.compute_layout(1024, 768, "menu")
    assert layout.stacked is True
    assert layout.preview == (148, 64, 732, 144)
    assert layout.panel_rect == (148, 208, 732, 400)
    assert layout.video_live == layout.preview


@pytest.mark.parametrize(
    ("w", "h", "sheet", "dock"),
    [(1366, 768, 600, 440), (1600, 900, 640, 460), (1920, 1080, 680, 480)],
)
def test_panel_widths_per_preset(w, h, sheet, dock):
    assert ui_layout.compute_layout(w, h, "menu").panel_rect[2] == sheet
    assert ui_layout.compute_layout(w, h, "sightings").panel_rect[2] == dock


@pytest.mark.parametrize(
    ("w", "h"),
    [
        (1280, 800),
        (1280, 720),
        (1366, 768),
        (1600, 900),
        (1920, 1080),
        (1024, 768),
        (1152, 648),
        (1440, 900),
        (1280, 1024),
        (1000, 600),
    ],
)
def test_every_rect_inside_the_window_and_video_positive(w, h):
    for panel in ("none", "sightings", "menu"):
        layout = ui_layout.compute_layout(w, h, panel)
        for rect in (layout.bar, layout.rail_l, layout.rail_r, layout.video, layout.alert, layout.tele):
            assert inside(rect, (0, 0, w, h)), (w, h, panel, rect)
            assert rect[2] >= 1 and rect[3] >= 1
        assert inside(layout.confirm, layout.video)
        assert inside(layout.connect_card, layout.video)
        if layout.panel_rect is not None:
            assert inside(layout.panel_rect, (0, 0, w, h))
            assert layout.video_live[2] >= 1 and layout.video_live[3] >= 1


def test_confirm_and_connect_card_inside_video_at_every_size():
    for w, h in [(1280, 800), (1024, 768), (1600, 900), (1920, 1080), (1152, 648)]:
        layout = ui_layout.compute_layout(w, h)
        assert inside(layout.confirm, layout.video)
        assert inside(layout.connect_card, layout.video)


@pytest.mark.parametrize(("w", "h"), [(1024, 768), (1152, 648), (1280, 800)])
def test_bar_cells_do_not_overlap(w, h):
    layout = ui_layout.compute_layout(w, h)
    rects = list(layout.bar_cells.values())
    for index, first in enumerate(rects):
        assert inside(first, layout.bar)
        for second in rects[index + 1 :]:
            assert not overlap(first, second), (w, h, first, second)


def test_bar_fold_flags():
    for w in (1280, 1366, 1600, 1920):
        assert ui_layout.bar_fold(w) == frozenset()
    for w in (1024, 1152, 1279):
        assert ui_layout.bar_fold(w) == ui_layout.ALL_FOLDS


def test_format_time_59_59_1h_and_10h():
    assert ui_layout.format_time(0) == "00:00"
    assert ui_layout.format_time(3599) == "59:59"
    assert ui_layout.format_time(3600) == "1:00:00"
    assert ui_layout.format_time(36000) == "10:00:00"
