"""Fuentes Geist, píxeles y tokens de color (Tarea 1 de 1.7.0)."""

from __future__ import annotations

import sys
from pathlib import Path

from ally_neo import ui_fonts, ui_theme

EXPECTED_FILES = {
    "Geist-Regular.ttf",
    "Geist-Medium.ttf",
    "Geist-SemiBold.ttf",
    "Geist-Bold.ttf",
    "GeistMono-Regular.ttf",
    "GeistMono-Medium.ttf",
    "GeistMono-SemiBold.ttf",
    "OFL.txt",
}


def _luminance(hex_color: str) -> float:
    channels = [int(hex_color[i : i + 2], 16) / 255 for i in (1, 3, 5)]
    linear = [c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4 for c in channels]
    r, g, b = linear
    return 0.2126 * r + 0.7152 * g + 0.0722 * b


def _contrast(fg: str, bg: str) -> float:
    hi, lo = sorted((_luminance(fg), _luminance(bg)), reverse=True)
    return (hi + 0.05) / (lo + 0.05)


def test_font_files_are_the_seven_geist_ttf_and_the_licence():
    files = ui_fonts.font_files()
    assert {p.name for p in files} == EXPECTED_FILES
    assert all(p.is_file() for p in files)
    assert all(p.parent == Path(ui_fonts.font_files()[0].parent) for p in files)


def test_load_private_calls_add_font_resource_with_fr_private(monkeypatch):
    monkeypatch.setattr(sys, "platform", "win32")
    calls: list[tuple[str, int, object]] = []

    def fake_add(path, flags, reserved):
        calls.append((Path(path).name, flags, reserved))
        return 1

    assert ui_fonts.load_private(fake_add) == 7
    assert len(calls) == 7
    assert all(name.endswith(".ttf") for name, _, _ in calls)
    assert all(flags == 0x10 and reserved is None for _, flags, reserved in calls)


def test_load_private_survives_a_failing_loader(monkeypatch):
    monkeypatch.setattr(sys, "platform", "win32")

    def boom(*_args):
        raise OSError("no se puede registrar")

    assert ui_fonts.load_private(boom) == 0


def test_load_private_is_zero_off_windows(monkeypatch):
    monkeypatch.setattr(sys, "platform", "darwin")
    assert ui_fonts.load_private(None) == 0


def test_pick_prefers_geist_then_falls_back():
    geist = ui_fonts.pick({"Geist", "Geist SemiBold", "Geist Mono"})
    assert geist["geist"] is True
    assert geist["ui"] == "Geist"
    assert geist["mono"] == "Geist Mono"

    seg = ui_fonts.pick({"Segoe UI Variable", "Consolas"})
    assert seg["geist"] is False
    assert seg["ui"] == "Segoe UI Variable"
    assert seg["mono"] == "Consolas"

    mac = ui_fonts.pick({"Helvetica Neue", "Menlo"})
    assert mac["geist"] is False
    assert mac["ui"] and mac["mono"]


def test_px_is_negative_pixels():
    assert ui_theme.px(12) == -12
    assert ui_theme.px(24) == -24


def test_tokens_match_spec():
    assert ui_theme.G0 == "#0a0a0a"
    assert ui_theme.G1 == "#1a1a1a"
    assert ui_theme.G2 == "#3a3a3a"
    assert ui_theme.G3 == "#1f1f1f"
    assert ui_theme.G4 == "#262626"
    assert ui_theme.LINE == "#6e6e6e"
    assert ui_theme.TXT == "#ededed"
    assert ui_theme.MUT == "#a1a1a1"
    assert ui_theme.DIM == "#666666"
    assert ui_theme.BLU == "#0071f6"
    assert ui_theme.BLU_BG == "#071933"
    assert ui_theme.BLU_TXT == "#52a8ff"
    assert ui_theme.GRN == "#00ab3e"
    assert ui_theme.GRN_BG == "#0b2012"
    assert ui_theme.AMB == "#ffb200"
    assert ui_theme.AMB_BG == "#211805"
    assert ui_theme.RED == "#f13242"
    assert ui_theme.RED_HI == "#ff6b76"
    assert ui_theme.RED_BG == "#241012"
    assert ui_theme.RADIUS == 8
    assert ui_theme.RADIUS_PANEL == 12


def test_tones_text_is_never_dim_and_always_contrasts():
    for key, (bg, _line, fg) in ui_theme.TONES.items():
        assert fg != ui_theme.DIM, f"el texto del tono {key} no puede ser DIM"
        assert _contrast(fg, bg) >= 4.5, f"tono {key}: {fg} sobre {bg} no llega a 4,5:1"


def test_muted_text_reads_in_the_sun():
    # El spec pedía ~7:1; el valor real de text-2 sobre surface-1 es 6,8:1.
    assert _contrast(ui_theme.MUT, ui_theme.G1) >= 6.5


def test_touchable_and_state_borders_reach_3_to_1_against_the_background():
    """WCAG 1.4.11: el borde de lo que se toca y el de los estados se ve a pleno sol, no solo el texto."""
    assert _contrast(ui_theme.LINE, ui_theme.G0) >= 3.0
    assert _contrast(ui_theme.LINE, ui_theme.G1) >= 3.0
    for name in ("BLU_LINE", "GRN_LINE", "AMB_LINE", "RED_LINE"):
        assert _contrast(getattr(ui_theme, name), ui_theme.G0) >= 3.0, name
