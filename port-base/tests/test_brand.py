"""Tests del logo de Cometa: tamaños, transparencia y el .ico del instalador."""

from PIL import Image

from ally_neo import brand


def test_logo_is_rgba_with_transparent_background():
    img = brand.logo_image(64)
    assert img.size == (64, 64) and img.mode == "RGBA"
    assert img.getpixel((0, 0))[3] == 0  # sin azulejo: fondo transparente
    assert img.getchannel("A").getextrema()[1] == 255  # pero la cometa sí se pinta


def test_tile_has_rounded_corners_and_solid_body():
    img = brand.logo_image(64, tile=True)
    assert img.getpixel((0, 0))[3] == 0  # esquina redondeada, no cuadrada
    assert img.getpixel((32, 3))[3] == 255  # el azulejo cubre el borde de arriba


def test_ico_has_every_size(tmp_path):
    path = brand.write_ico(tmp_path / "cometa.ico")
    with Image.open(path) as ico:
        assert sorted(ico.info["sizes"]) == [(s, s) for s in brand.ICO_SIZES]


def test_logo_photo_failure_does_not_block_the_window(monkeypatch):
    from PIL import ImageTk

    def boom(*_a, **_k):
        raise RuntimeError("sin Tk")

    monkeypatch.setattr(ImageTk, "PhotoImage", boom)
    assert brand.logo_photo(None, 38) is None
