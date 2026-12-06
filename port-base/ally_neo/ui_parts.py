"""Primitivas de Canvas Geist para la interfaz 1.7.0 (Tarea 8 de 1.7.0).

Reutilizan ``ui_theme.TouchButton`` (retención, deshabilitado, foco de mando) y
los helpers ``round_rect``/``draw_icon``. No hay dependencias nuevas.
"""

from __future__ import annotations

import tkinter as tk
import tkinter.font as tkfont
from collections.abc import Callable
from typing import ClassVar

from . import ui_theme as th


def Counter99(n: int) -> str:
    """Contador con tope visual: desde 100 se muestra ``99+``."""
    value = int(n)
    return "99+" if value >= 100 else str(value)


class FlightButton(th.TouchButton):
    """Botón de vuelo: dos líneas, retención segura y foco de mando sin mover el layout."""

    def __init__(
        self,
        parent: tk.Misc,
        title: str,
        sub: str | None = None,
        *,
        command: Callable[[], None] | None = None,
        kind: str = "normal",
        width: int = 120,
        height: int = 56,
        disabled_reason: str | None = None,
        hold_ms: int = 0,
        source_hint: str | None = None,
        on_disabled: Callable[[], None] | None = None,
        **extra,
    ):
        super().__init__(
            parent,
            title,
            command,
            sub=sub or "",
            kind=kind,
            width=width,
            height=height,
            hold_ms=hold_ms,
            on_disabled=on_disabled,
            **extra,
        )
        self.title = title
        self.disabled_reason = disabled_reason
        self.source_hint = source_hint

    def set_progress(self, p: float) -> None:
        """Progreso de la retención de F/Back (0..1), sin pisar un toque en curso."""
        self.set_external_progress(p)

    def set_look(self, **kw) -> None:
        if "enabled" in kw and not kw["enabled"] and self.disabled_reason:
            kw.setdefault("sub", self.disabled_reason)
        super().set_look(**kw)


class ArmToggle(tk.Canvas):
    """SEGURO/ARMADO: un único objetivo táctil, azul en seguro y ámbar armado."""

    def __init__(self, parent: tk.Misc, command: Callable[[], None], *, width: int = 128, height: int = 80):
        super().__init__(
            parent,
            width=th.S(width),
            height=th.S(height),
            bg=th.G0,
            highlightthickness=0,
            bd=0,
            takefocus=0,
            cursor="hand2",
        )
        self.command = command
        self._armed = False
        self._link = False
        self.bind("<Button-1>", self._on_click)
        self.bind("<Configure>", lambda _e: self._draw())
        self._draw()

    def set_state(self, armed: bool, link_up: bool) -> None:
        state = (bool(armed), bool(link_up))
        if state == (self._armed, self._link):  # llega en cada tick del HUD
            return
        self._armed, self._link = state
        self._draw()

    def _on_click(self, _event) -> None:
        self.command()

    def _draw(self) -> None:
        self.delete("all")
        w = self.winfo_width() if self.winfo_width() > 1 else int(self["width"])
        h = self.winfo_height() if self.winfo_height() > 1 else int(self["height"])
        if self._armed:
            fill, line = th.AMB_BG, th.AMB
            title, sub = "ARMADO", ("MANDOS ACTIVOS" if self._link else "SIN ENLACE")
        else:
            fill, line = th.BLU_BG, th.BLU
            title, sub = "SEGURO", "TOCA PARA ARMAR"
        th.round_rect(self, 1, 1, w - 2, h - 2, th.S(th.RADIUS), fill=fill, outline=line, width=1)
        self.create_text(w / 2, h * 0.38, text=title, fill=line, font=th.head(15))
        self.create_text(w / 2, h * 0.68, text=sub, fill=th.MUT, font=th.mono(11))


class ThresholdStepper(tk.Canvas):
    """− / valor / + con zonas táctiles de un tercio del ancho (≥ 48 px)."""

    def __init__(
        self,
        parent: tk.Misc,
        value: int = 25,
        on_change: Callable[[int], None] | None = None,
        lo: int = 5,
        hi: int = 95,
        step: int = 5,
        *,
        width: int = 128,
        height: int = 64,
    ):
        super().__init__(
            parent,
            width=th.S(width),
            height=th.S(height),
            bg=th.G0,
            highlightthickness=0,
            bd=0,
            takefocus=0,
            cursor="hand2",
        )
        self.lo, self.hi, self.step = int(lo), int(hi), max(1, int(step))
        self.on_change = on_change
        self._value = self._clamp(value)
        self.bind("<Button-1>", self._on_click)
        self.bind("<Configure>", lambda _e: self._draw())
        self._draw()

    @property
    def value(self) -> int:
        return self._value

    def _clamp(self, value: int) -> int:
        return max(self.lo, min(self.hi, int(value)))

    def set(self, value: int, *, notify: bool = True) -> None:
        value = self._clamp(value)
        if value == self._value:
            return
        self._value = value
        self._draw()
        if notify and self.on_change is not None:
            self.on_change(value)

    def decrement(self) -> None:
        self.set(self._value - self.step)

    def increment(self) -> None:
        self.set(self._value + self.step)

    def _on_click(self, event) -> None:
        w = self.winfo_width() if self.winfo_width() > 1 else int(self["width"])
        if event.x < w / 3:
            self.decrement()
        elif event.x > 2 * w / 3:
            self.increment()

    def _draw(self) -> None:
        self.delete("all")
        w = self.winfo_width() if self.winfo_width() > 1 else int(self["width"])
        h = self.winfo_height() if self.winfo_height() > 1 else int(self["height"])
        th.round_rect(self, 1, 1, w - 2, h - 2, th.S(th.RADIUS), fill=th.G1, outline=th.LINE, width=1)
        self.create_text(w * 0.16, h / 2, text="−", fill=th.TXT, font=th.head(18))
        self.create_text(w / 2, h / 2, text=f"{self._value} %", fill=th.TXT, font=th.mono(13, "bold"))
        self.create_text(w * 0.84, h / 2, text="+", fill=th.TXT, font=th.head(18))


class FaunaChip(tk.Canvas):
    """Chip de FAUNA con cinco estados; el texto se encoge para caber en su caja."""

    _COLORS: ClassVar[dict[str, tuple[str, str, str]]] = {
        "off": (th.G1, th.G2, th.MUT),
        "loading": (th.BLU_BG, th.BLU_LINE, th.BLU_TXT),
        "idle": (th.GRN_BG, th.GRN_LINE, th.GRN),
        "active": (th.AMB_BG, th.AMB_LINE, th.AMB),
        "unavailable": (th.RED_BG, th.RED_LINE, th.RED_HI),
    }

    def __init__(self, parent: tk.Misc, *, width: int = 230, height: int = 48):
        super().__init__(
            parent,
            width=th.S(width),
            height=th.S(height),
            bg=th.G0,
            highlightthickness=0,
            bd=0,
            takefocus=0,
            cursor="hand2",
        )
        self._state = "off"
        self._n = 0
        self._ips = 0.0
        self._detail = ""
        self.bind("<Configure>", lambda _e: self._draw())
        self._draw()

    def set_state(self, state: str, n: int = 0, ips: float = 0.0, detail: str = "") -> None:
        shown = (self._state, self.text())
        self._state = state
        self._n = int(n)
        self._ips = float(ips)
        self._detail = detail
        if (self._state, self.text()) != shown:  # llega en cada tick del HUD
            self._draw()

    def text(self) -> str:
        if self._state == "off":
            return "YOLO APAGADO · PULSA PARA BUSCAR"
        if self._state == "loading":
            return "CARGANDO MODELO… · PUEDES VOLAR"
        if self._state == "idle":
            return f"YOLO ACTIVO · SIN ANIMALES · {self._ips:.0f}/s"
        if self._state == "active":
            noun = "ANIMAL" if self._n == 1 else "ANIMALES"
            return f"{self._n} {noun} · {self._ips:.0f}/s"
        text = "YOLO NO DISPONIBLE"
        return f"{text} · {self._detail}" if self._detail else text

    def _draw(self) -> None:
        self.delete("all")
        w = self.winfo_width() if self.winfo_width() > 1 else int(self["width"])
        h = self.winfo_height() if self.winfo_height() > 1 else int(self["height"])
        fill, line, fg = self._COLORS.get(self._state, self._COLORS["off"])
        th.round_rect(self, 1, 1, w - 2, h - 2, th.S(th.RADIUS), fill=fill, outline=line, width=1)
        text = self.text()
        avail = w - th.S(16)

        def font(size: int) -> tkfont.Font:
            return tkfont.Font(root=self, font=th.mono(size, "bold"))

        size = 11
        lines = [text]
        if font(size).measure(text) > avail:  # el raíl de 140 px: dos líneas antes que recortar
            lines = []  # tantas líneas como hagan falta: las fuentes de Windows son más anchas
            for part in text.split(" · "):
                if lines and font(size).measure(f"{lines[-1]} · {part}") <= avail:
                    lines[-1] += f" · {part}"
                else:
                    lines.append(part)

            def fits(px_size: int) -> bool:
                f = font(px_size)
                wide = any(f.measure(line) > avail for line in lines)
                return not wide and f.metrics("linespace") * len(lines) <= h - th.S(4)

            while size > 8 and not fits(size):
                size -= 1
        f = font(size)
        lh = f.metrics("linespace")
        y0 = h / 2 - (lh * len(lines)) / 2 + lh / 2
        for i, line in enumerate(lines):
            # La tupla, no el objeto Font: su fuente con nombre muere con `f` y Tk pasa a la de respaldo.
            self.create_text(w / 2, y0 + i * lh, text=line, fill=fg, font=th.mono(size, "bold"))
