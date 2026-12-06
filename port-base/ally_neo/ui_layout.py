"""Geometría pura de la ventana (Tarea 3 de 1.7.0).

Todos los rectángulos salen de aquí, sin Tk: se puede probar en cualquier equipo.
El vídeo nunca queda con alto o ancho ≤ 0 y las confirmaciones se centran en él,
recortadas a su caja (nunca tapan barra, raíles ni telemetría).
"""

from __future__ import annotations

from dataclasses import dataclass

Rect = tuple[int, int, int, int]

ALL_FOLDS = frozenset(
    {
        "no_dji_neo",
        "no_shortcut_sub",
        "mode_one_line",
        "time_hms",
        "vert_dist_short",
        "pad_side_hidden",
    }
)

_CELL_ORDER = ("marca", "enlace", "tiempo", "gps", "modo", "seguro", "bateria", "registro", "menu")

_PRESETS = {
    # bar, raíl I, raíl D, aviso, telemetría, márgenes, apilado, hoja, dock
    "1024": dict(bar=64, rail_l=148, rail_r=144, alert=72, tele=88, margins=8, compact=True, sheet=0, dock=0),
    "1280": dict(
        bar=72, rail_l=168, rail_r=164, alert=72, tele=96, margins=12, compact=False, sheet=600, dock=420
    ),
    "1366": dict(
        bar=72, rail_l=168, rail_r=164, alert=72, tele=96, margins=12, compact=False, sheet=600, dock=440
    ),
    "1600": dict(
        bar=76, rail_l=184, rail_r=176, alert=76, tele=104, margins=12, compact=False, sheet=640, dock=460
    ),
    "1920": dict(
        bar=80, rail_l=192, rail_r=184, alert=80, tele=112, margins=12, compact=False, sheet=680, dock=480
    ),
}

_COMPACT_WIDTHS = {
    "marca": 96,
    "enlace": 140,
    "tiempo": 78,
    "gps": 60,
    "modo": 90,
    "seguro": 100,
    "bateria": 92,
    "registro": 80,
    "menu": 96,
}

_WIDE_WIDTHS = {
    "marca": 124,
    "enlace": 0,
    "tiempo": 124,
    "gps": 78,
    "modo": 118,
    "seguro": 130,
    "bateria": 128,
    "registro": 108,
    "menu": 116,
}


@dataclass(frozen=True)
class Layout:
    bar: Rect
    rail_l: Rect
    rail_r: Rect
    video: Rect
    alert: Rect
    tele: Rect
    panel_rect: Rect | None
    video_live: Rect
    preview: Rect | None
    stacked: bool
    preset: str
    bar_cells: dict[str, Rect]
    confirm: Rect
    connect_card: Rect


def _preset(w: int, h: int) -> str:
    if w < 1280:
        return "1024"
    if w >= 1920 and h >= 1080:
        return "1920"
    if w >= 1600 and h >= 900:
        return "1600"
    if w >= 1366:
        return "1366"
    return "1280"


def _px(n: float, scale: float) -> int:
    """Píxeles de diseño → reales (el mismo redondeo que ui_theme.S, sin depender de Tk)."""
    return int(n * scale + 0.5)


def _cells(w: int, bar_h: int, margins: int, compact: bool, scale: float = 1.0) -> dict[str, Rect]:
    gap = _px(8, scale)
    widths = {k: _px(v, scale) for k, v in (_COMPACT_WIDTHS if compact else _WIDE_WIDTHS).items()}
    fixed = 2 * margins + sum(widths.values()) + gap * (len(_CELL_ORDER) - 1)
    if compact:
        spare = max(0, w - fixed)
        widths["enlace"] += spare // 2
        widths["modo"] += spare - spare // 2
    else:
        widths["enlace"] = max(1, w - fixed)
    height = bar_h - 2 * margins
    x = margins
    cells: dict[str, Rect] = {}
    for key in _CELL_ORDER:
        cells[key] = (x, margins, widths[key], height)
        x += widths[key] + gap
    return cells


def _centered(size: tuple[int, int], video: Rect, margin: int) -> Rect:
    vx, vy, vw, vh = video
    cw = min(size[0], max(1, vw - 2 * margin))
    ch = min(size[1], max(1, vh - 2 * margin))
    return (vx + (vw - cw) // 2, vy + (vh - ch) // 2, cw, ch)


def compute_layout(w: int, h: int, panel: str = "none", scale: float = 1.0) -> Layout:
    """w y h en píxeles reales; `scale` es la de la pantalla (1,5 al 150 %). El preset se elige
    con el tamaño de diseño (w/scale) y sus medidas se pasan a píxeles reales."""
    if panel not in ("none", "sightings", "menu"):
        raise ValueError(f"panel desconocido: {panel}")
    preset = _preset(round(w / scale), round(h / scale))
    p = {k: v if isinstance(v, bool) else _px(v, scale) for k, v in _PRESETS[preset].items()}
    preview_h = _px(144, scale)
    bar = (0, 0, w, p["bar"])
    rail_h = h - p["bar"] - p["tele"]
    rail_l = (0, p["bar"], p["rail_l"], rail_h)
    rail_r = (w - p["rail_r"], p["bar"], p["rail_r"], rail_h)
    video_w = w - p["rail_l"] - p["rail_r"]
    video_h = h - p["bar"] - p["alert"] - p["tele"]
    video = (p["rail_l"], p["bar"], video_w, video_h)
    alert = (p["rail_l"], p["bar"] + video_h, video_w, p["alert"])
    tele = (0, h - p["tele"], w, p["tele"])
    bar_cells = _cells(w, p["bar"], p["margins"], p["compact"], scale)
    confirm = _centered((_px(544, scale), _px(320, scale)), video, _px(8, scale))
    connect_card = _centered((_px(620, scale), _px(536, scale)), video, _px(8, scale))
    stacked = panel != "none" and p["compact"]
    if panel == "none":
        panel_rect = None
        preview = None
        video_live = video
    elif stacked:
        preview = (video[0], video[1], video_w, preview_h)
        panel_rect = (video[0], video[1] + preview_h, video_w, video_h - preview_h)
        video_live = preview
    else:
        panel_width = p["sheet"] if panel == "menu" else p["dock"]
        panel_width = min(panel_width, max(1, video_w - 1))
        panel_rect = (video[0] + video_w - panel_width, video[1], panel_width, video_h)
        preview = None
        video_live = (video[0], video[1], video_w - panel_width, video_h)
    return Layout(
        bar=bar,
        rail_l=rail_l,
        rail_r=rail_r,
        video=video,
        alert=alert,
        tele=tele,
        panel_rect=panel_rect,
        video_live=video_live,
        preview=preview,
        stacked=stacked,
        preset=preset,
        bar_cells=bar_cells,
        confirm=confirm,
        connect_card=connect_card,
    )


def bar_fold(width: int, scale: float = 1.0) -> frozenset[str]:
    """Banderas de plegado de la barra: todas por debajo de 1280 px de diseño."""
    return ALL_FOLDS if round(width / scale) < 1280 else frozenset()


def format_time(seconds: float) -> str:
    total = max(0, int(seconds))
    hours, rest = divmod(total, 3600)
    minutes, secs = divmod(rest, 60)
    if hours:
        return f"{hours}:{minutes:02d}:{secs:02d}"
    return f"{minutes:02d}:{secs:02d}"
