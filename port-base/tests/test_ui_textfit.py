"""Ajuste de texto medido: encoger, envolver y abreviar (Tarea 2 de 1.7.0)."""

from __future__ import annotations

from pathlib import Path

import pytest

from ally_neo import ui_fonts, ui_textfit


def fake_measure(text: str, size: int) -> int:
    """Anchura proporcional al número de caracteres y al tamaño."""
    return int(len(text) * size * 0.6)


def test_shrinks_before_wrapping():
    fit = ui_textfit.fit_text(fake_measure, "HOLAA", width=55, sizes=(20, 17, 14))
    assert fit == ui_textfit.Fit(("HOLAA",), 17, False, True)


def test_wraps_at_minimum_size_when_it_still_overflows():
    text = "ENLACE PERDIDO · SIN DATOS 12 s · DRON EN FAILSAFE"
    fit = ui_textfit.fit_text(fake_measure, text, width=340, sizes=(20, 17), max_lines=2)
    assert fit.size == 17
    assert 1 < len(fit.lines) <= 2
    assert all(fake_measure(line, fit.size) <= 340 for line in fit.lines)
    assert "".join(fit.lines).replace(" ", "") == text.replace(" ", "")


def test_abbreviation_is_the_last_resort():
    fit = ui_textfit.fit_text(
        fake_measure,
        "VERTICAL",
        width=60,
        sizes=(17,),
        abbreviations=(("VERTICAL", "VERT."),),
    )
    assert fit.abbreviated is True
    assert fit.fits is True
    assert fit.lines == ("VERT.",)


def test_never_elides_numbers():
    fit = ui_textfit.fit_text(fake_measure, "-120,5", width=90, sizes=(28, 24))
    assert fit.size == 24
    assert fit.fits is True
    assert fit.lines == ("-120,5",)


def test_reports_fits_false_when_nothing_works():
    fit = ui_textfit.fit_text(fake_measure, "MUY LARGO", width=10, sizes=(17,))
    assert fit.fits is False
    assert fit.size == 17
    assert fit.lines == ("MUY LARGO",)


def test_wrap_is_by_measure_not_by_count():
    def weighted(text: str, size: int) -> int:
        return sum(int(size * (1.0 if c == "W" else 0.2)) for c in text)

    wide = ui_textfit.wrap_by_measure(weighted, "WWWW WWWW", 17, width=85)
    narrow = ui_textfit.wrap_by_measure(weighted, "iiii iiii", 17, width=85)
    assert len(wide) == 2
    assert len(narrow) == 1


def test_pil_measure_reads_the_truetype_width():
    path = Path(ui_fonts.font_dir()) / "Geist-Regular.ttf"
    if not path.is_file():
        pytest.skip("falta el TTF de Geist")
    wide = ui_textfit.pil_measure(path, 16, "MMMM")
    narrow = ui_textfit.pil_measure(path, 16, "iiii")
    assert wide > narrow > 0


def test_fit_with_pil_measure_leaves_a_3_percent_margin():
    path = Path(ui_fonts.font_dir()) / "Geist-Regular.ttf"
    if not path.is_file():
        pytest.skip("falta el TTF de Geist")
    measure = ui_textfit.make_pil_measure(path, margin=0.03)
    raw = ui_textfit.pil_measure(path, 16, "MMMM")
    assert measure("MMMM", 16) == int(raw * 1.03)
