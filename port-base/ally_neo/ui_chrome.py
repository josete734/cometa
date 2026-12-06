"""Rejilla, barra de estado y telemetría (Tareas 9a/9b de 1.7.0).

Todo se coloca con `place` dentro de contenedores ya existentes; nada se recrea al
redimensionar. Las cifras de telemetría se miden para bajar de 24 a 20 px.
"""

from __future__ import annotations

import tkinter.font as tkfont

from . import ui_layout
from . import ui_theme as th

TELE_KEYS = ("alt", "spd", "vs", "dist", "hdg", "gps")
TELE_PAD_W = 288  # 17 caracteres de detalle + los dos sticks, con holgura para la fuente al 125 %
TELE_SIZES = (24, 22, 20)


def format_cell(key: str, value, *, stale: bool = False, age_s: float | None = None) -> str:
    """Texto de una celda: sin dato es ``—``; nunca cero inventado."""
    if value is None:
        return "—"
    if isinstance(value, bool):
        return "SÍ" if value else "NO"
    return str(value)


def fit_value_font(text: str, width: int, sizes: tuple[int, ...] = TELE_SIZES) -> int:
    """Mayor tamaño (px) con el que el texto cabe; 20 px como mínimo."""
    for size in sizes:
        if tkfont.Font(font=th.head(size)).measure(text) <= width:
            return size
    return sizes[-1]


def apply_layout(win, layout) -> None:
    """Coloca barra, raíles, vídeo, franja y telemetría con `place`, sin recrear nada."""
    topbar = getattr(win, "_topbar", None)
    if topbar is not None:
        topbar.place(x=0, y=0, width=layout.bar[2], height=layout.bar[3])
    for name, rect in (("_left_rail", layout.rail_l), ("_right_rail", layout.rail_r)):
        widget = getattr(win, name, None)
        if widget is not None:
            widget.place(x=rect[0], y=rect[1], width=rect[2], height=rect[3])
    center = getattr(win, "_center", None)
    center_rect = layout.video
    if getattr(win, "_sightings_open", False) or getattr(win, "_menu_visible", False):
        if layout.panel_rect is not None:
            center_rect = layout.video_live
    if center is not None:
        x, y, width, height = center_rect
        center.place(x=x, y=y, width=width, height=height)
    alert = getattr(win, "_alert_zone", None)
    if alert is not None:
        x, y, width, height = layout.alert
        alert.place(x=x, y=y, width=width, height=height)
    tele = getattr(win, "_tele_strip", None)
    if tele is not None:
        x, y, width, height = layout.tele
        tele.place(x=x, y=y, width=width, height=height)
    win._canvas_wh = (center_rect[2], center_rect[3])


def build_topbar(win, layout) -> None:
    """Reubica las piezas de la barra en sus celdas y aplica el plegado por ancho."""
    cells = layout.bar_cells
    fold = ui_layout.bar_fold(layout.bar[2], th.SCALE)
    win._bar_fold = fold
    win._bar_cells = cells

    mark = getattr(win, "_mark", None)
    if mark is not None:
        x, y, width, height = cells["marca"]
        mark.place(x=x, y=y, width=width, height=height)

    link = getattr(win, "_link_chip", None)
    if link is not None:
        x, y, width, _height = cells["enlace"]
        link.place(x=x, y=y)
        sub = getattr(win, "_link_sub", None)
        if sub is not None:
            sub.place(x=x, y=y + th.S(22), width=max(1, width - th.S(4)), height=th.S(22))

    for name, key in (
        ("_flight_chip", "tiempo"),
        ("_log_btn", "registro"),
        ("_menu_btn", "menu"),
    ):
        widget = getattr(win, name, None)
        if widget is not None:
            x, y, width, height = cells[key]
            widget.place(x=x, y=y, width=width, height=height)

    chips = getattr(win, "_chips", {})
    for chip_key, cell_key in (("gps", "gps"), ("mode", "modo"), ("safe", "seguro")):
        chip = chips.get(chip_key)
        if chip is not None:
            x, y, _width, _height = cells[cell_key]
            chip.place(x=x, y=y)

    battery = getattr(win, "_batt_cv", None)
    if battery is not None:
        x, y, width, height = cells["bateria"]
        inset = th.S(4)
        battery.configure(width=max(th.S(64), width - 2 * inset), height=max(th.S(28), height - 2 * inset))
        battery.place(x=x + inset, y=y + inset)

    brand_sub = getattr(win, "_brand_sub", None)
    if brand_sub is not None:
        if "no_dji_neo" in fold:
            brand_sub.pack_forget()
        elif not brand_sub.winfo_manager():
            brand_sub.pack(anchor="w")

    menu = getattr(win, "_menu_btn", None)
    if menu is not None:
        menu.key = "" if "no_shortcut_sub" in fold else "M"
        menu._draw()

    log = getattr(win, "_log_btn", None)
    if log is not None:  # a 1024 «REGISTRO» + F1 no cabía en 80 px
        log.key = "" if "no_shortcut_sub" in fold else "F1"
        log._draw()


def build_telemetry(win, layout) -> None:
    """Seis celdas iguales + bloque MANDO; etiquetas cortas bajo 1280."""
    width = layout.tele[2]
    height = layout.tele[3]
    fold = ui_layout.bar_fold(width, th.SCALE)
    win._tele_folded = bool(fold)
    pad_w = min(th.S(TELE_PAD_W), width // 3)
    inset = th.S(6)
    cell_w = max(1, (width - pad_w) // len(TELE_KEYS))
    win._tele_cell_w = cell_w
    short = {"vs": "VERT.", "dist": "DIST."}
    full = {
        "alt": "ALTITUD",
        "spd": "VELOCIDAD",
        "vs": "VERTICAL",
        "dist": "DISTANCIA",
        "hdg": "RUMBO",
        "gps": "GPS",
    }
    for index, key in enumerate(TELE_KEYS):
        cell = win._tele_cells[key]
        cell.place(x=index * cell_w, y=0, width=cell_w, height=height)
        label = win._tele_labels[key]
        label.configure(text=short[key] if fold and key in short else full[key])
        separator = win._tele_seps[index]
        separator.place(x=(index + 1) * cell_w - 1, y=inset, width=1, height=max(1, height - 2 * inset))
    win._tele_pad.place(x=width - pad_w, y=0, width=pad_w, height=height)
    win._tele_seps[-1].place(x=width - pad_w - 1, y=inset, width=1, height=max(1, height - 2 * inset))
    win._tele_top.place(x=0, y=0, width=width, height=1)
