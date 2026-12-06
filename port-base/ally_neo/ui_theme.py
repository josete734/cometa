"""Estética «Cometa»: paleta, fuentes y controles táctiles en Tk.

Neutros casi negros con un punto azul (diseño C2, diciembre de 2026) y
color solo cuando significa algo:
  blanco  acción principal (DESPEGAR, CONECTAR, confirmar)
  azul    selección, información y controles activos (pestañas, SÍ, gimbal, en curso)
  verde   en vivo o correcto
  ámbar   atención (pulsa el botón, sport, GPS bajo, sin mando)
  rojo    peligro o error (FORZAR, enlace perdido, grabando)

Todo pensado para el dedo en la Legion Go (1280x800 lógicos): botones grandes
dibujados en Canvas (Tk no deja colorear tk.Button en todas las plataformas),
pulsación mantenida con barra de progreso, steppers −/+ con repetición e
interruptores SÍ/NO en vez de sliders y checkboxes diminutos.
"""

from __future__ import annotations

import ctypes
import os
import sys
import time
import tkinter as tk
import tkinter.font as tkfont
from collections.abc import Callable

# ---- Neutros Geist (grises neutros; el color solo cuando significa algo) ----
G0 = "#0a0a0a"  # fondo de la app, raíles y vídeo vacío
G1 = "#1a1a1a"  # surface-1: paneles, botones y tarjetas en reposo
G2 = "#3a3a3a"  # border-1: filetes y bordes (decorativo)
G3 = "#1f1f1f"  # surface-2: menú y avistamientos
G4 = "#262626"  # surface-hover: pulsado o seleccionado
LINE = "#6e6e6e"  # border-2: borde de lo que se toca (≥ 3:1 sobre G0 y G1, se ve al sol)
TXT = "#ededed"  # text-1: texto principal
MUT = "#a1a1a1"  # text-2: secundario y etiquetas (~6,8:1 sobre G1)
DIM = "#666666"  # text-3: SOLO decorativo, nunca información
INK = "#0a0a0a"  # texto sobre relleno claro
# ---- Color con significado: tono, fondo, borde y texto (≥ 4,5:1 sobre su fondo) ----
BLU, BLU_BG, BLU_LINE, BLU_TXT = "#0071f6", "#071933", "#2f6fb8", "#52a8ff"  # acción, SEGURO, foco
GRN, GRN_BG, GRN_LINE = "#00ab3e", "#0b2012", "#2a8054"  # en vivo, correcto, GPS ✓
AMB, AMB_BG, AMB_LINE = "#ffb200", "#211805", "#96681a"  # ARMADO, fauna, atención
RED, RED_HI, RED_BG, RED_LINE = "#f13242", "#ff6b76", "#241012", "#b83d43"  # peligro, error, REC
RED_TXT = RED_HI  # texto rojo legible sobre RED_BG

# Tonos de estado (relleno, borde, texto) de chips y avisos.
TONES = {
    "neutral": (G1, G2, TXT),
    "quiet": (G1, G2, MUT),
    "off": (G0, G2, MUT),  # apagado se lee; DIM queda para filetes
    "info": (BLU_BG, BLU_LINE, BLU_TXT),
    "ok": (GRN_BG, GRN_LINE, GRN),
    "warn": (AMB_BG, AMB_LINE, AMB),
    "danger": (RED_BG, RED_LINE, RED_HI),
    "time": (BLU_BG, G2, TXT),  # crono de vuelo en marcha
    "time_idle": (BLU_BG, G2, MUT),
}
# Tono de cada color de estado (punto del enlace, avisos del HUD).
TONE_OF = {BLU: "info", BLU_TXT: "info", GRN: "ok", AMB: "warn", RED_HI: "danger", RED: "danger"}
_PRESSED = {TXT: "#c9c9c9", RED_BG: "#3a1a1d", BLU_BG: "#0f2a4d", AMB_BG: "#3b2a08", RED: "#c92836"}
RADIUS = 8
RADIUS_PANEL = 12


# ---- Fuentes (Geist empaquetada; init_fonts la carga y elige respaldo) ----
class _Fonts:
    head = "Segoe UI Semibold"
    head_bold = False
    ui = "Segoe UI"
    mono = "Consolas"


FONT_INFO: dict = {"ui": "", "ui_semibold": "", "mono": "", "geist": False, "path": None}


# ---- Escala HiDPI: el diseño está en píxeles a 96 ppp; S() los pasa a píxeles reales ----
SCALE = 1.0


def set_scale(value: float) -> None:
    global SCALE  # noqa: PLW0603 (un único valor de proceso, fijado al arrancar)
    SCALE = min(3.0, max(1.0, float(value)))


def S(n: float) -> int:  # nombre corto: aparece en cada medida de la interfaz
    """Píxeles de diseño → píxeles reales. Las líneas de 1 px no se escalan: siguen finas."""
    return int(n * SCALE + 0.5) if n >= 0 else -int(-n * SCALE + 0.5)


def enable_dpi_awareness() -> None:
    """Antes de crear ninguna ventana. Sin esto Windows pinta la app a 96 ppp y estira el
    resultado: con la pantalla al 150 % (Legion Go) texto, botones y vídeo salen borrosos."""
    if sys.platform != "win32":
        return
    try:  # «system aware»: una sola pantalla, y Tk 8.6 no sigue los cambios de ppp en caliente
        ctypes.windll.shcore.SetProcessDpiAwareness(1)
    except Exception:
        try:
            ctypes.windll.user32.SetProcessDPIAware()
        except Exception:
            pass


def init_scale(root: tk.Misc | None) -> float:
    """Fija la escala: ALLY_NEO_UI_SCALE si es válida; en Windows, la de la pantalla."""
    value = 1.0
    try:
        value = float(os.environ["ALLY_NEO_UI_SCALE"])
    except (KeyError, ValueError):
        if sys.platform == "win32":
            try:
                value = ctypes.windll.user32.GetDpiForSystem() / 96.0
            except Exception:
                value = root.winfo_fpixels("1i") / 96.0 if root is not None else 1.0
    set_scale(value)
    return SCALE


def px(size: int) -> int:
    """Tamaño de letra en píxeles reales: Tk usa negativo para píxeles y positivo para puntos."""
    return -S(abs(size))


def init_fonts(root: tk.Misc) -> None:
    """Carga Geist solo para el proceso y elige la familia efectiva con respaldo."""
    from . import ui_fonts

    ui_fonts.load_private()
    picked = ui_fonts.pick(set(tkfont.families(root)))
    _Fonts.ui = picked["ui"]
    _Fonts.head = picked["ui_semibold"]
    _Fonts.head_bold = picked["ui_semibold"] == picked["ui"]
    _Fonts.mono = picked["mono"]
    FONT_INFO.update(picked)


def head(size: int) -> tuple:
    if _Fonts.head_bold:
        return (_Fonts.head, px(size), "bold")
    return (_Fonts.head, px(size))


def ui(size: int, weight: str = "normal") -> tuple:
    return (_Fonts.ui, px(size), weight)


def mono(size: int, weight: str = "normal") -> tuple:
    return (_Fonts.mono, px(size), weight)


def disable_press_and_hold(widget: tk.Misc) -> None:
    """Sin esto, Windows convierte «mantener pulsado» con el dedo en clic derecho y
    no entrega el ButtonPress hasta soltar: FORZAR (mantener 1 s) y los −/+ con
    repetición no funcionarían en la pantalla táctil."""
    if sys.platform != "win32":
        return
    try:
        set_prop = ctypes.windll.user32.SetPropW
        set_prop.argtypes = [ctypes.c_void_p, ctypes.c_wchar_p, ctypes.c_void_p]
        # TABLET_DISABLE_PRESSANDHOLD | TABLET_DISABLE_PENTAPFEEDBACK | ..._BARRELFEEDBACK | ..._FLICKS
        set_prop(widget.winfo_id(), "MicrosoftTabletPenServiceProperty", 0x00010019)
    except Exception:
        pass


def _fit(
    widget: tk.Misc, text: str, font_fn: Callable[[int], tuple], size: int, width: int, floor: int = 12
) -> int:
    """Mayor tamaño (≤ size, ≥ floor) con el que el texto cabe en el ancho del botón.
    Por debajo de 12 px no se lee en la Legion: si no cabe, hay que dar más ancho."""
    while size > floor and tkfont.Font(root=widget, font=font_fn(size)).measure(text) > width:
        size -= 1
    return size


def elide(widget: tk.Misc, text: str, font: tuple, width: float) -> str:
    """El texto, recortado con «…» si no cabe en width px."""
    f = tkfont.Font(root=widget, font=font)
    if f.measure(text) <= width:
        return text
    while text and f.measure(text + "…") > width:
        text = text[:-1]
    return text.rstrip() + "…"


def autowrap(label: tk.Label) -> tk.Label:
    """Que el texto salte de línea al ancho real de la etiqueta: a 10 pt las ayudas con
    saltos de línea a mano se salían de su columna."""
    label.bind("<Configure>", lambda e: label.configure(wraplength=max(60, e.width - 4)))
    return label


def round_rect(c: tk.Canvas, x0: float, y0: float, x1: float, y1: float, r: float, **kw) -> int:
    """Rectángulo de esquinas redondeadas (radio r) como polígono suavizado: cada lado
    lleva sus extremos duplicados para salir recto, y el suavizado de Tk deja el radio
    en la mitad de la distancia a la esquina, de ahí el 2r."""
    d = max(0.0, min(2 * r, (x1 - x0) / 2, (y1 - y0) / 2))
    xa, xb, ya, yb = x0 + d, x1 - d, y0 + d, y1 - d
    # fmt: off
    pts = (
        xa, y0, xa, y0, xb, y0, xb, y0, x1, y0,  # lado superior y esquina superior derecha
        x1, ya, x1, ya, x1, yb, x1, yb, x1, y1,
        xb, y1, xb, y1, xa, y1, xa, y1, x0, y1,
        x0, yb, x0, yb, x0, ya, x0, ya, x0, y0,
    )
    # fmt: on
    return c.create_polygon(pts, smooth=True, **kw)


def draw_icon(c: tk.Canvas, name: str, cx: float, cy: float, s: float, color: str) -> None:
    """Icono de trazo de s px centrado en (cx, cy), en la rejilla de 24 de los SVG de C2.
    Vectorial en el Canvas: sin fuentes de iconos (Segoe Fluent solo existe en Windows 11)."""
    k = s / 24.0
    lw = max(1.5, 2.0 * k)

    def p(*xy: float) -> list[float]:
        return [(cx if i % 2 == 0 else cy) + (v - 12.0) * k for i, v in enumerate(xy)]

    line = {"fill": color, "width": lw, "capstyle": "round", "joinstyle": "round"}
    stroke = {"outline": color, "width": lw}

    def dot(x: float, y: float, r: float) -> None:
        (px, py), r = p(x, y), max(1.0, r * k)
        c.create_oval(px - r, py - r, px + r, py + r, fill=color, outline="")

    if name == "dot":  # punto de 7 px en una caja de 14, como el de REC en C2
        dot(12, 12, 6)
    elif name == "stop":
        c.create_rectangle(*p(6, 6, 18, 18), fill=color, outline="")
    elif name == "up":
        c.create_line(*p(12, 19, 12, 5), **line)
        c.create_line(*p(5, 12, 12, 5, 19, 12), **line)
    elif name == "down":
        c.create_line(*p(12, 5, 12, 19), **line)
        c.create_line(*p(19, 12, 12, 19, 5, 12), **line)
    elif name == "shield":
        pts = p(12, 2.5, 20, 5.5, 20, 12, 16.5, 17.5, 12, 21.5, 7.5, 17.5, 4, 12, 4, 5.5)
        c.create_polygon(*pts, fill="", joinstyle="round", **stroke)
    elif name == "rth":  # vuelta a casa: flecha que gira
        c.create_arc(*p(3, 3, 21, 21), start=180, extent=270, style="arc", **stroke)
        c.create_line(*p(12, 3, 7.5, 4.6, 3, 8), smooth=True, **line)
        c.create_line(*p(3, 3, 3, 8, 8, 8), **line)
    elif name == "camera":
        round_rect(c, *p(1.5, 6.5, 22.5, 20.5), 2 * k, fill="", **stroke)
        c.create_line(*p(8, 6.5, 9.5, 3.5, 14.5, 3.5, 16, 6.5), **line)
        c.create_oval(*p(8, 9.5, 16, 17.5), **stroke)
    elif name == "lock":
        round_rect(c, *p(5, 11, 19, 21), 2 * k, fill="", **stroke)
        c.create_arc(*p(8, 3, 16, 15), start=0, extent=180, style="arc", **stroke)
        c.create_line(*p(8, 9, 8, 11), **line)
        c.create_line(*p(16, 9, 16, 11), **line)
    elif name == "globe":
        c.create_oval(*p(3, 3, 21, 21), **stroke)
        c.create_line(*p(12, 3, 12, 21), **line)
        c.create_line(*p(3, 12, 21, 12), **line)
    elif name == "plane":  # flecha de navegación (tiempo de vuelo)
        c.create_polygon(*p(3, 11, 22, 2, 13, 21, 11, 13), fill="", joinstyle="round", **stroke)
    elif name == "bluetooth":
        c.create_line(*p(6.5, 6.5, 17.5, 17.5, 12, 22, 12, 2, 17.5, 6.5, 6.5, 17.5), **line)
    elif name == "wifi":
        c.create_arc(*p(1, 10, 23, 32), start=50, extent=80, style="arc", **stroke)
        c.create_arc(*p(6, 15, 18, 27), start=55, extent=70, style="arc", **stroke)
        dot(12, 20, 1.4)
    elif name == "check":
        c.create_line(*p(5, 12.5, 10, 17.5, 19.5, 7), **line)
    elif name == "ring":  # pendiente
        c.create_oval(*p(3, 3, 21, 21), outline=color, width=max(1.0, 1.5 * k))
    elif name in ("info", "alert"):
        c.create_oval(*p(3, 3, 21, 21), **stroke)
        (y0, y1), yd = ((11, 16.5), 7.5) if name == "info" else ((7, 12.5), 16.5)
        c.create_line(*p(12, y0, 12, y1), **line)
        dot(12, yd, 1.3)


class TouchButton(tk.Canvas):
    """Botón táctil grande. kind: normal · primary (blanco) · danger · warn · ghost (solo borde)
    · alarm (rojo macizo, para ATERRIZAR YA).

    hold_ms > 0  → hay que mantenerlo pulsado (barra de progreso) para dispararlo.
    repeat=True  → dispara al pulsar y repite mientras se mantiene (steppers).
    selected     → aspecto «activo» (azul) para interruptores y pestañas.
    icon         → icono de draw_icon delante del título; con align="left" el icono y el texto
                   se alinean a la izquierda (botones de la tarjeta de conexión).
    key          → tecla en una cajita a la derecha del título (REGISTRO F1, MENÚ M).
    """

    def __init__(
        self,
        parent: tk.Misc,
        text: str,
        command: Callable[[], None] | None = None,
        *,
        sub: str = "",
        kind: str = "normal",
        width: int = 120,
        height: int = 60,
        size: int = 13,
        hold_ms: int = 0,
        repeat: bool = False,
        selected: bool = False,
        bg: str = G0,
        icon: str = "",
        icon_color: str = "",
        align: str = "center",
        key: str = "",
        mono_sub: bool = False,
        on_disabled: Callable[[], None] | None = None,
        on_hold_cancel: Callable[[], None] | None = None,
    ):
        super().__init__(
            parent,
            width=S(width),
            height=S(height),
            bg=bg,
            highlightthickness=0,
            bd=0,
            takefocus=0,
            cursor="hand2",
        )
        self.text = text
        self.sub = sub
        self.kind = kind
        self.command = command
        self.size = size
        self.hold_ms = hold_ms
        self.repeat = repeat
        self.selected = selected
        self.icon = icon
        self.icon_color = icon_color
        self.align = align
        self.key = key
        self.mono_sub = mono_sub
        self.enabled = True
        self.on_disabled = on_disabled
        self.on_hold_cancel = on_hold_cancel
        self._pressed = False
        self._focused = False
        self._progress = 0.0
        self._t0 = 0.0
        self._job: str | None = None
        self.bind("<Configure>", lambda _e: self._draw())
        self.bind("<ButtonPress-1>", self._on_press)
        self.bind("<ButtonRelease-1>", self._on_release)
        self.bind("<Leave>", self._on_leave)
        self.bind("<Destroy>", lambda _e: self._cancel_job())
        disable_press_and_hold(self)
        self._draw()

    def set_look(
        self,
        *,
        text: str | None = None,
        sub: str | None = None,
        kind: str | None = None,
        selected: bool | None = None,
        enabled: bool | None = None,
        icon: str | None = None,
        key: str | None = None,
    ) -> None:
        changed = False
        for attr, value in (
            ("text", text),
            ("sub", sub),
            ("kind", kind),
            ("selected", selected),
            ("enabled", enabled),
            ("icon", icon),
            ("key", key),
        ):
            if value is not None and getattr(self, attr) != value:
                setattr(self, attr, value)
                changed = True
        if changed:
            self._draw()

    def _colors(self) -> tuple[str, str, str, str]:
        """(relleno, borde, texto, subtexto) según tipo y estado."""
        if not self.enabled:
            return G1, G2, MUT, MUT  # apagado: se lee el motivo (nunca DIM para información)
        if self.selected:
            fill, outline, fg, subfg = BLU_BG, BLU, BLU, BLU
        elif self.kind == "primary":
            fill, outline, fg, subfg = TXT, TXT, INK, "#4D4D4D"
        elif self.kind == "danger":
            fill, outline, fg, subfg = RED_BG, RED, RED_HI, RED_HI
        elif self.kind == "warn":  # aviso que no es de vuelo (errores sin leer): ámbar, no el rojo de FORZAR
            fill, outline, fg, subfg = AMB_BG, AMB, AMB, AMB
        elif self.kind == "alarm":  # ATERRIZAR YA: rojo macizo y sin rayas, se ve sin leerlo
            fill, outline, fg, subfg = RED, RED, TXT, TXT
        elif self.kind == "ghost":
            fill, outline, fg, subfg = self["bg"], LINE, TXT, MUT
        else:
            fill, outline, fg, subfg = G3, LINE, TXT, MUT
        if self._pressed:
            fill = _PRESSED.get(fill, G4)
        return fill, outline, fg, subfg

    def _draw(self) -> None:
        self.delete("all")
        w = self.winfo_width() if self.winfo_width() > 1 else int(self["width"])
        h = self.winfo_height() if self.winfo_height() > 1 else int(self["height"])
        fill, outline, fg, subfg = self._colors()
        round_rect(self, 1, 1, w - 2, h - 2, S(RADIUS), fill=fill, outline=outline, width=1)
        if self.kind == "danger" and self.enabled:
            for x in range(S(16), w - S(22), S(11)):  # franja de rayas: «esto no es un botón cualquiera»
                self.create_line(x, S(10), x + S(6), S(4), fill=RED_LINE, width=S(2))
        if self._progress > 0:
            bar = {"danger": RED_HI, "alarm": TXT}.get(self.kind, BLU)
            x_bar = S(7)
            round_rect(
                self,
                x_bar,
                h - S(10),
                x_bar + (w - 2 * x_bar) * min(1.0, self._progress),
                h - S(5),
                S(2),
                fill=bar,
                outline="",
            )
        left = self.align == "left"
        ic = S(18 if left else min(18, self.size + 3)) if self.icon else 0
        gap = S(10 if left else 6) if self.icon else 0
        kfont = mono(10, "bold")
        kw = tkfont.Font(root=self, font=kfont).measure(self.key) + S(12) if self.key else 0
        kgap = kw + S(8) if kw else 0
        pad = min(S(24), w // 4)  # en botones estrechos (48 px) un margen fijo encogía el texto
        x0 = S(16) + ic + gap  # con align="left", donde empieza el texto
        room = w - x0 - S(16) if left else w - pad - ic - gap - kgap
        # Admite «\n» en el título: cada línea debe caber, y la altura cuenta todas.
        lines = self.text.split("\n")
        size = min(_fit(self, line, head, self.size, room) for line in lines)
        tf = tkfont.Font(root=self, font=head(size))
        lh, tw = tf.metrics("linespace") * len(lines), max(tf.measure(line) for line in lines)
        sub_fn, sub_size, sh = mono if self.mono_sub else ui, 0, 0
        if self.sub:
            sub_size = _fit(
                self, self.sub, sub_fn, max(10, self.size - 3), room if left else w - min(S(20), pad)
            )
            sh = tkfont.Font(root=self, font=sub_fn(sub_size)).metrics("linespace")
        # Alturas reales de línea: con size*0.55 los subtítulos grandes pisaban el texto.
        top = (h - lh - sh) / 2
        ty, sy = top + lh / 2, top + lh + sh / 2
        icolor = self.icon_color if self.icon_color and self.enabled else fg
        if left:
            if self.icon:
                draw_icon(self, self.icon, S(16) + ic / 2, h / 2, ic, icolor)
            self.create_text(x0, ty, text=self.text, fill=fg, font=head(size), anchor="w", justify="left")
            if self.sub:
                self.create_text(x0, sy, text=self.sub, fill=subfg, font=sub_fn(sub_size), anchor="w")
            self._focus_ring(w, h)
            return
        x = (w - ic - gap - tw - kgap) / 2  # icono, título y tecla, centrados juntos
        if self.icon:
            draw_icon(self, self.icon, x + ic / 2, ty, ic, icolor)
        x += ic + gap
        self.create_text(x + tw / 2, ty, text=self.text, fill=fg, font=head(size), justify="center")
        if kw:
            x += tw + S(8)
            round_rect(self, x, ty - S(10), x + kw, ty + S(10), S(3), fill=G0, outline=LINE)
            self.create_text(x + kw / 2, ty, text=self.key, fill=subfg, font=kfont)
        if self.sub:
            self.create_text(w / 2, sy, text=self.sub, fill=subfg, font=sub_fn(sub_size))
        self._focus_ring(w, h)

    def _cancel_job(self) -> None:
        if self._job is not None:
            try:
                self.after_cancel(self._job)
            except tk.TclError:
                pass
            self._job = None

    def _on_press(self, _event) -> None:
        if not self.enabled:
            if self.on_disabled is not None:
                self.on_disabled()
            return
        self._pressed = True
        self._draw()
        if self.hold_ms:
            self._t0 = time.monotonic()
            self._hold_tick()
        elif self.repeat:
            self._fire()
            self._job = self.after(420, self._repeat_tick)

    def _hold_tick(self) -> None:
        self._job = None
        if not self._pressed:
            return
        if not self.enabled or not self.winfo_exists():
            self._pressed = False
            self._progress = 0.0
            self._draw()
            return
        p = (time.monotonic() - self._t0) * 1000.0 / self.hold_ms
        if p >= 1.0:
            self._pressed = False
            self._progress = 0.0
            self._draw()
            self._fire()
            return
        self._progress = p
        self._draw()
        self._job = self.after(30, self._hold_tick)

    def _on_leave(self, _event) -> None:
        """Salir del botón cancela la retención (no dispara aunque se complete el tiempo)."""
        if not self._pressed:
            return
        self._pressed = False
        self._cancel_job()
        self._progress = 0.0
        self._draw()
        if self.hold_ms and self.on_hold_cancel is not None:
            self.on_hold_cancel()

    def _repeat_tick(self) -> None:
        self._job = None
        if self._pressed:
            self._fire()
            self._job = self.after(90, self._repeat_tick)

    def _on_release(self, event) -> None:
        was_pressed = self._pressed
        self._pressed = False
        self._cancel_job()
        if self.hold_ms:
            if was_pressed:
                self._progress = 0.0
                self._draw()
                if self.on_hold_cancel is not None:
                    self.on_hold_cancel()
            return
        self._draw()
        inside = 0 <= event.x <= self.winfo_width() and 0 <= event.y <= self.winfo_height()
        if was_pressed and not self.repeat and inside:
            self._fire()

    def _fire(self) -> None:
        if self.command is not None:
            self.command()

    def progress(self) -> float:
        """Progreso de la retención (0..1); la fuente externa pinta el de F/Back."""
        return self._progress

    @property
    def focused(self) -> bool:
        return self._focused

    @focused.setter
    def focused(self, value: bool) -> None:
        value = bool(value)
        if value != self._focused:
            self._focused = value
            self._draw()

    def _focus_ring(self, w: int, h: int) -> None:
        """Borde azul de 2 px por dentro: el foco del mando no mueve el layout."""
        if self._focused:
            m = S(3)
            round_rect(self, m, m, w - m, h - m, S(max(1, RADIUS - 2)), fill="", outline=BLU, width=S(2))

    def set_external_progress(self, p: float) -> None:
        """Pinta un progreso que no viene del propio toque; no pisa una retención táctil."""
        if self._pressed:
            return
        p = max(0.0, min(1.0, p))
        if p != self._progress:  # llega en cada tick del HUD, casi siempre con 0
            self._progress = p
            self._draw()


class Badge(tk.Canvas):
    """Chip de estado; el ancho sigue al texto y el color al tono (TONES o una terna propia).
    radius=None lo deja en píldora; el icono, si lo hay, va delante del texto."""

    def __init__(
        self,
        parent: tk.Misc,
        *,
        height: int = 30,
        size: int = 10,
        padx: int = 10,
        bg: str = G0,
        radius: float | None = None,
        mono_text: bool = False,
    ):
        super().__init__(parent, width=2 * S(padx), height=S(height), bg=bg, highlightthickness=0, bd=0)
        self._h, self._padx = S(height), S(padx)
        self._radius = None if radius is None else S(radius)
        self._font = mono(size, "bold") if mono_text else head(size)
        self._shown: tuple | None = None

    def set(
        self,
        text: str,
        tone: str | tuple[str, str, str] = "neutral",
        *,
        icon: str = "",
        icon_color: str = "",
        max_width: int = 0,
    ) -> None:
        key = (text, tone, icon, icon_color, max_width)
        if key == self._shown:
            return
        self._shown = key
        fill, outline, fg = TONES[tone] if isinstance(tone, str) else tone
        ic, gap = (round(self._h / 2), S(7)) if icon else (0, 0)
        if max_width:
            text = elide(self, text, self._font, max_width - 2 * self._padx - ic - gap)
        w = tkfont.Font(root=self, font=self._font).measure(text) + 2 * self._padx + ic + gap
        self.configure(width=w)
        self.delete("all")
        r = self._h / 2 if self._radius is None else self._radius
        round_rect(self, 1, 1, w - 2, self._h - 2, r, fill=fill, outline=outline)
        if icon:
            draw_icon(self, icon, self._padx + ic / 2, self._h / 2, ic, icon_color or fg)
        self.create_text(self._padx + ic + gap, self._h / 2, text=text, fill=fg, font=self._font, anchor="w")


class Card(tk.Frame):
    """Tarjeta de esquinas redondeadas: el fondo se pinta en un Canvas y el contenido
    va en ``inner`` (Tk no redondea Frames). ``bg`` es el color de lo que hay detrás."""

    def __init__(
        self,
        parent: tk.Misc,
        *,
        bg: str,
        fill: str = G1,
        outline: str = G2,
        radius: int = 12,
        padx: int = 24,
        pady: int = 20,
        expand: bool = False,
    ):
        super().__init__(parent, bg=bg)
        self._look = (fill, outline, S(radius))
        self._cv = tk.Canvas(self, bg=bg, highlightthickness=0, bd=0)
        self._cv.place(x=0, y=0, relwidth=1, relheight=1)
        self._cv.bind("<Configure>", lambda _e: self._paint())
        self.inner = tk.Frame(self, bg=fill)
        self.inner.pack(padx=S(padx), pady=S(pady), fill="both" if expand else "none", expand=expand)
        self.inner.lift()  # el lienzo del fondo no puede tapar el contenido

    def _paint(self) -> None:
        c = self._cv
        c.delete("all")
        fill, outline, r = self._look
        round_rect(c, 0, 0, c.winfo_width() - 1, c.winfo_height() - 1, r, fill=fill, outline=outline)


class ScrollBar(tk.Canvas):
    """Barra de desplazamiento fina y oscura: la nativa de Windows es clara y no se tiñe.
    Se usa como ``yscrollcommand=bar.set``; tocar o arrastrar en ella mueve la vista."""

    def __init__(self, parent: tk.Misc, target: tk.YView, *, bg: str = G0):
        super().__init__(parent, width=S(44), bg=bg, highlightthickness=0, bd=0, cursor="hand2")
        self._target = target
        self._lo, self._hi = 0.0, 1.0
        self.bind("<Configure>", lambda _e: self._draw())
        self.bind("<ButtonPress-1>", self._jump)
        self.bind("<B1-Motion>", self._jump)
        disable_press_and_hold(self)

    def set(self, lo: str | float, hi: str | float) -> None:
        self._lo, self._hi = float(lo), float(hi)
        self._draw()

    def _draw(self) -> None:
        self.delete("all")
        if self._hi - self._lo >= 0.999:
            return  # todo cabe: sin barra
        h = self.winfo_height()
        m = S(4)
        y0 = m + self._lo * (h - 2 * m)
        y1 = max(m + self._hi * (h - 2 * m), y0 + S(28))
        round_rect(self, S(17), y0, S(27), y1, m, fill=MUT, outline="")  # 44 px táctiles, 10 de barra

    def _jump(self, event) -> None:
        span = self._hi - self._lo
        frac = event.y / max(1, self.winfo_height()) - span / 2
        self._target.yview_moveto(min(max(frac, 0.0), 1.0))


class ScrollArea(tk.Frame):
    """Contenido (en ``inner``) que se desplaza en vertical solo si no cabe, como en pantallas de
    720 px de alto. Mientras cabe no hay barra y ocupa todo el alto, igual que un Frame con
    fill="both": en la Legion (1280x800) todo queda donde estaba."""

    def __init__(self, parent: tk.Misc, *, bg: str = G1):
        super().__init__(parent, bg=bg)
        self.scrolls = False
        self.canvas = tk.Canvas(self, bg=bg, highlightthickness=0, bd=0, width=1, height=1)
        self.canvas.pack(side="left", fill="both", expand=True)
        self._bar = ScrollBar(self, self.canvas, bg=bg)
        self.canvas.configure(yscrollcommand=self._bar.set)
        # Hoja con alto mínimo = el de la vista: si el contenido cabe se estira como antes; si no,
        # la hoja crece y su <Configure> avisa (también cuando aparece un panel), sin sondear.
        self._sheet = tk.Frame(self.canvas, bg=bg)
        self._sheet.grid_columnconfigure(0, weight=1)
        self._sheet.grid_rowconfigure(0, weight=1)
        self.inner = tk.Frame(self._sheet, bg=bg)
        self.inner.grid(row=0, column=0, sticky="nsew")
        self._item = self.canvas.create_window(0, 0, window=self._sheet, anchor="nw")
        self.canvas.bind("<Configure>", self._on_view)
        self._sheet.bind("<Configure>", lambda _e: self._update())
        self.bind_all("<MouseWheel>", self._on_wheel, add="+")

    def _on_view(self, event) -> None:
        self.canvas.itemconfigure(self._item, width=event.width)
        self._sheet.grid_rowconfigure(0, minsize=event.height)
        self._update()

    def _update(self) -> None:
        view = self.canvas.winfo_height()
        if view <= 1:
            return  # aún sin tamaño
        need = self.inner.winfo_reqheight()
        self.canvas.configure(scrollregion=(0, 0, self.canvas.winfo_width(), max(view, need)))
        if (need > view + 1) == self.scrolls:
            return
        self.scrolls = not self.scrolls
        if self.scrolls:  # la barra estrecha el contenido, que solo puede crecer: no oscila
            self._bar.pack(side="right", fill="y", before=self.canvas)
        else:
            self._bar.pack_forget()
            self.canvas.yview_moveto(0)

    def _on_wheel(self, event) -> None:
        if not self.scrolls:
            return
        over = str(self.tk.call("winfo", "containing", event.x_root, event.y_root))
        if over == str(self) or over.startswith(f"{self}."):
            self.canvas.yview_scroll(-1 if event.delta > 0 else 1, "units")


class Stepper(tk.Frame):
    """Valor numérico con −/+ grandes (mantener = repetir). Avisa 350 ms después
    del último toque para no guardar ajustes en cada paso."""

    def __init__(
        self,
        parent: tk.Misc,
        label: str,
        value: float,
        lo: float,
        hi: float,
        step: float,
        fmt: Callable[[float], str],
        on_change: Callable[[float], None],
        *,
        hint: str = "",
        bg: str = G1,
    ):
        super().__init__(parent, bg=bg)
        self.lo, self.hi, self.step, self.fmt, self.on_change = lo, hi, step, fmt, on_change
        self.value = value
        self._job: str | None = None
        tk.Label(self, text=label, font=ui(11, "bold"), fg=TXT, bg=bg, anchor="w").pack(fill="x")
        if hint:
            autowrap(tk.Label(self, text=hint, font=ui(10), fg=MUT, bg=bg, anchor="w", justify="left")).pack(
                fill="x"
            )
        row = tk.Frame(self, bg=bg)
        row.pack(fill="x", pady=(S(6), 0))
        TouchButton(row, "−", lambda: self._bump(-1), width=64, height=50, size=18, repeat=True, bg=bg).pack(
            side="left"
        )
        self._lbl = tk.Label(
            row,
            text=fmt(value),
            font=mono(17, "bold"),
            fg=TXT,
            bg=G0,
            width=7,
            highlightthickness=1,
            highlightbackground=G2,
        )
        self._lbl.pack(side="left", fill="both", expand=True, padx=S(6))
        TouchButton(row, "+", lambda: self._bump(1), width=64, height=50, size=18, repeat=True, bg=bg).pack(
            side="left"
        )

    def _bump(self, direction: int) -> None:
        v = round((self.value + direction * self.step) / self.step) * self.step
        v = round(max(self.lo, min(self.hi, v)), 4)
        if v == self.value:
            return
        self.value = v
        self._lbl.configure(text=self.fmt(v))
        if self._job is not None:
            self.after_cancel(self._job)
        self._job = self.after(350, self._commit)

    def _commit(self) -> None:
        self._job = None
        self.on_change(self.value)

    def set(self, value: float) -> None:
        self.value = value
        self._lbl.configure(text=self.fmt(value))


class Switch(tk.Frame):
    """Fila «etiqueta + explicación» con un interruptor SÍ/NO grande a la derecha."""

    def __init__(
        self,
        parent: tk.Misc,
        label: str,
        value: bool,
        on_change: Callable[[bool], None],
        *,
        hint: str = "",
        bg: str = G1,
    ):
        super().__init__(parent, bg=bg)
        self.value = bool(value)
        self.on_change = on_change
        self._btn = TouchButton(self, "", self._toggle, width=96, height=46, size=12, bg=bg)
        self._btn.pack(side="right", padx=(S(10), 0))
        text = tk.Frame(self, bg=bg)
        text.pack(side="left", fill="x", expand=True)
        tk.Label(text, text=label, font=ui(11, "bold"), fg=TXT, bg=bg, anchor="w").pack(fill="x")
        if hint:
            autowrap(tk.Label(text, text=hint, font=ui(10), fg=MUT, bg=bg, anchor="w", justify="left")).pack(
                fill="x"
            )
        self.set(self.value)

    def _toggle(self) -> None:
        self.set(not self.value)
        self.on_change(self.value)

    def set(self, value: bool) -> None:
        self.value = bool(value)
        self._btn.set_look(text="SÍ" if self.value else "NO", selected=self.value)


class Segmented(tk.Frame):
    """Selector de una opción entre varias (pestañas pequeñas)."""

    def __init__(
        self,
        parent: tk.Misc,
        options: list[tuple[str, object]],
        value: object,
        on_change: Callable[[object], None],
        *,
        width: int = 110,
        height: int = 46,
        size: int = 11,
        bg: str = G1,
    ):
        super().__init__(parent, bg=bg)
        self.value = value
        self.on_change = on_change
        self._btns: dict[object, TouchButton] = {}
        for label, val in options:
            b = TouchButton(
                self,
                label,
                lambda v=val: self._pick(v),
                width=width,
                height=height,
                size=size,
                selected=val == value,
                bg=bg,
            )
            b.pack(side="left", padx=(0, S(6)))
            self._btns[val] = b

    def _pick(self, value: object) -> None:
        if value == self.value:
            return
        self.set(value)
        self.on_change(value)

    def set(self, value: object) -> None:
        self.value = value
        for val, b in self._btns.items():
            b.set_look(selected=val == value)

    def set_width(self, width: int) -> None:
        """Ancho de cada opción, en píxeles de diseño."""
        for b in self._btns.values():
            b.configure(width=S(width))


def section(parent: tk.Misc, title: str, *, bg: str = G1) -> tk.Frame:
    """Título de bloque discreto (gris) con filete; devuelve el contenedor para su contenido."""
    box = tk.Frame(parent, bg=bg)
    tk.Label(box, text=title, font=head(11), fg=MUT, bg=bg, anchor="w").pack(fill="x")
    tk.Frame(box, bg=G2, height=1).pack(fill="x", pady=(S(3), S(8)))
    return box
