"""Colocación y estilos de cajas de detección (Tarea 11 de 1.7.0)."""

from __future__ import annotations

from ally_neo import ui_boxes
from ally_neo import ui_theme as th

VIDEO = (168, 72, 948, 560)


def inside(rect, outer) -> bool:
    x, y, w, h = rect
    ox, oy, ow, oh = outer
    return x >= ox and y >= oy and x + w <= ox + ow and y + h <= oy + oh


def test_label_text_has_a_space_before_percent():
    assert ui_boxes.label_text(0.92) == "animal 92 %"
    assert ui_boxes.label_text(0.5, "zorro") == "zorro 50 %"


def test_box_style_white_unconfirmed_amber_confirmed_with_halo():
    unconfirmed = ui_boxes.box_style(False)
    assert unconfirmed["outline"] == th.TXT and unconfirmed["halo"] == 6
    confirmed = ui_boxes.box_style(True)
    assert confirmed["outline"] == th.AMB and confirmed["halo"] == 0


def test_place_label_clamps_inside_the_video_in_every_corner():
    for candidate in ((-80, -80, 120, 20), (1200, -80, 120, 20), (-80, 700, 120, 20), (1200, 700, 120, 20)):
        rect = ui_boxes.place_label([candidate], [], VIDEO, [])
        assert inside(rect, VIDEO), (candidate, rect)


def test_place_label_avoids_protected_zones():
    protected = [(0, 0, 260, 40)]  # fps/rumbo arriba-izquierda
    candidates = [(10, 10, 100, 20), (300, 300, 100, 20), (10, 10, 100, 20)]
    rect = ui_boxes.place_label(candidates, [], (0, 0, 800, 600), protected)
    assert rect[:2] == (300, 300)


def test_place_label_avoids_previous_labels():
    taken = [(100, 100, 120, 20)]
    candidates = [(100, 100, 120, 20), (100, 130, 120, 20)]
    rect = ui_boxes.place_label(candidates, taken, (0, 0, 800, 600), [])
    assert rect == (100, 130, 120, 20)


def test_place_label_falls_back_to_the_first_candidate_clamped():
    video = (0, 0, 200, 100)
    rect = ui_boxes.place_label([(10, 10, 500, 40)], [(0, 0, 200, 100)], video, [])
    assert inside(rect, video)
    assert rect[2] <= 192 and rect[3] <= 92
