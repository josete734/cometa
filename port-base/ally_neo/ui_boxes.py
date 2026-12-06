"""Cajas de detección y etiquetas (Tarea 11 de 1.7.0): colocación pura y estilos."""

from __future__ import annotations

from . import ui_theme as th

Rect = tuple[int, int, int, int]


def label_text(conf: float, cls: str | None = None) -> str:
    """``animal 92 %``; el espacio antes del % evita que se lea como unidad pegada."""
    return f"{cls or 'animal'} {conf * 100:.0f} %"


def box_style(confirmed: bool) -> dict:
    """Blanco para una detección sin confirmar; ámbar con halo para un encuentro."""
    if confirmed:
        return {"outline": th.AMB, "width": 2, "halo": 0}
    return {"outline": th.TXT, "width": 2, "halo": 6}


def _intersects(a: Rect, b: Rect) -> bool:
    ax, ay, aw, ah = a
    bx, by, bw, bh = b
    return not (ax + aw <= bx or bx + bw <= ax or ay + ah <= by or by + bh <= ay)


def _clamp(rect: Rect, video: Rect, margin: int = 4) -> Rect:
    x, y, w, h = rect
    vx, vy, vw, vh = video
    w = max(1, min(w, vw - 2 * margin))
    h = max(1, min(h, vh - 2 * margin))
    x = max(vx + margin, min(x, vx + vw - margin - w))
    y = max(vy + margin, min(y, vy + vh - margin - h))
    return (x, y, w, h)


def place_label(candidates: list[Rect], taken: list[Rect], video: Rect, protected: list[Rect]) -> Rect:
    """Primera posición que cabe dentro del vídeo y no pisa etiquetas ni zonas protegidas."""
    obstacles = [*taken, *protected]
    for candidate in candidates:
        rect = _clamp(candidate, video)
        if not any(_intersects(rect, obstacle) for obstacle in obstacles):
            return rect
    return _clamp(candidates[0], video)
