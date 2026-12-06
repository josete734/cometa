"""Marca «Cometa»: una cometa facetada (blanco → grafito) con la cola en degradado azul → cian.

Se dibuja con Pillow a 4x y se reduce, así sale suave en cualquier tamaño: en la
barra superior, en Sistema y en el .ico del instalador (``write_ico``, que lanza
packaging/build.sh). Por debajo de 24 px se quita la cola para que se lea la forma.
"""

from __future__ import annotations

import logging
import math
from pathlib import Path

from PIL import Image, ImageDraw

APP_NAME = "Cometa"
TAGLINE = "Control de vuelo para el DJI Neo"
ICO_SIZES = (16, 20, 24, 32, 40, 48, 64, 128, 256)

_FACETS = ((255, 255, 255), (201, 201, 201), (150, 150, 150), (100, 100, 100))  # luz arriba-izq.
_TAIL = ((0x00, 0x70, 0xF3), (0x00, 0xDF, 0xD8))  # de la cometa a la punta
_TILE_BG = "#0A0A0A"
_TILE_LINE = "#2E2E2E"

Point = tuple[float, float]
Shape = tuple[tuple[int, ...], list[Point]]


def _mark(tail: bool) -> list[Shape]:
    """Polígonos (color, puntos) en orden de pintado; unidades libres, se encajan al dibujar."""
    a = math.radians(30.0)  # inclinada hacia la derecha, como subiendo con el viento
    ca, sa = math.cos(a), math.sin(a)

    def rot(x: float, y: float) -> Point:
        return (x * ca - y * sa, x * sa + y * ca)

    top, right, bottom, left, cross = (
        rot(x, y) for x, y in ((0, -0.50), (0.33, -0.12), (0, 0.55), (-0.33, -0.12), (0, -0.12))
    )
    shapes: list[Shape] = []
    if tail:
        ax, ay = -sa, ca  # eje largo de la cometa, hacia abajo: la cola sale en su prolongación
        bx, by = bottom
        p = (
            (bx - 0.03 * ax, by - 0.03 * ay),  # nace bajo la punta (la tapa la cometa)
            (bx + 0.22 * ax, by + 0.22 * ay),
            (bx - 0.40, by + 0.04),
            (bx - 0.58, by + 0.32),
        )
        n = 72
        sides: list[tuple[Point, Point]] = []
        for i in range(n + 1):
            t = i / n
            u = 1 - t
            w = (u**3, 3 * u * u * t, 3 * u * t * t, t**3)  # Bézier cúbica
            dw = (-3 * u * u, 3 * u * u - 6 * u * t, 6 * u * t - 3 * t * t, 3 * t * t)  # y su derivada
            x, y = (sum(c * q[d] for c, q in zip(w, p, strict=True)) for d in (0, 1))
            dx, dy = (sum(c * q[d] for c, q in zip(dw, p, strict=True)) for d in (0, 1))
            norm = math.hypot(dx, dy) or 1.0
            half = (0.012 + 0.16 * t) * u + 0.006 * t  # fina en el nudo, ancha en medio, afilada
            nx, ny = -dy / norm * half, dx / norm * half
            sides.append(((x + nx, y + ny), (x - nx, y - ny)))
        for i in range(n):  # tramos cortos, cada uno con su color: degradado que sigue la curva
            k = (i + 0.5) / n
            color = tuple(round(c0 + (c1 - c0) * k) for c0, c1 in zip(*_TAIL, strict=True))
            shapes.append((color, [sides[i][0], sides[i + 1][0], sides[i + 1][1], sides[i][1]]))
    shapes += [
        (_FACETS[0], [top, left, cross]),
        (_FACETS[1], [top, right, cross]),
        (_FACETS[2], [left, bottom, cross]),
        (_FACETS[3], [right, bottom, cross]),
    ]
    return shapes


def logo_image(px: int, *, tile: bool = False, tail: bool | None = None) -> Image.Image:
    """Logo RGBA de px×px; tile=True lo pone sobre el azulejo oscuro redondeado del icono."""
    tail = px > 24 if tail is None else tail
    ss = 4
    size = px * ss
    img = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    draw = ImageDraw.Draw(img)
    margin = 0.03
    if tile:
        line = max(ss, round(size * 0.008))
        draw.rounded_rectangle(
            (0, 0, size - 1, size - 1),
            radius=round(size * 0.22),
            fill=_TILE_BG,
            outline=_TILE_LINE,
            width=line,
        )
        margin = 0.14 if tail else 0.17
    shapes = _mark(tail)
    xs = [x for _c, pts in shapes for x, _y in pts]
    ys = [y for _c, pts in shapes for _x, y in pts]
    span = max(max(xs) - min(xs), max(ys) - min(ys))
    k = size * (1 - 2 * margin) / span
    ox = (size - (max(xs) - min(xs)) * k) / 2 - min(xs) * k
    oy = (size - (max(ys) - min(ys)) * k) / 2 - min(ys) * k
    for color, pts in shapes:
        draw.polygon([(ox + x * k, oy + y * k) for x, y in pts], fill=(*color, 255))
    return img.resize((px, px), Image.Resampling.LANCZOS)


def logo_photo(master, px: int, **kw):
    """PhotoImage de Tk con el logo (guarda la referencia: Tk no la retiene); None si no se puede.

    Es decoración: si Pillow/ImageTk falla, la ventana se abre igual con el nombre sin logo.
    """
    try:
        from PIL import ImageTk

        return ImageTk.PhotoImage(logo_image(px, **kw), master=master)
    except Exception as exc:
        logging.getLogger(__name__).warning("[ui] logo no disponible: %s", exc)
        return None


def write_ico(path: str | Path) -> Path:
    """Icono de Windows con todos los tamaños dibujados a su medida (no reescalados)."""
    imgs = [logo_image(s, tile=True) for s in ICO_SIZES]
    target = Path(path)
    imgs[-1].save(target, format="ICO", sizes=[(s, s) for s in ICO_SIZES], append_images=imgs[:-1])
    return target


if __name__ == "__main__":  # python -m ally_neo.brand ruta.ico
    import sys

    print(write_ico(sys.argv[1] if len(sys.argv) > 1 else Path(__file__).with_name("ally-neo.ico")))
