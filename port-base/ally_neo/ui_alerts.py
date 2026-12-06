"""Franja de avisos: vuelo > fauna, MARCAR, parpadeo y plegado (Tarea 11 de 1.7.0)."""

from __future__ import annotations

import time
import tkinter as tk
import tkinter.font as tkfont

from . import ui_textfit
from . import ui_theme as th
from .encounters import EncounterEvent


def pick_alert(flight_msg: str, fauna_pending: bool) -> str:
    """El aviso de vuelo siempre manda; la fauna queda pendiente hasta que se despeje."""
    if flight_msg:
        return "flight"
    return "fauna" if fauna_pending else "none"


def blink_on(t_since: float, now: float | None = None) -> bool:
    """Parpadeo a 3 Hz (6 alternancias/s) durante los primeros 2 s."""
    now = time.monotonic() if now is None else now
    elapsed = max(0.0, now - t_since)
    return elapsed < 2.0 and int(elapsed * 6) % 2 == 0


def folded(t_since: float, now: float | None = None) -> bool:
    """A los 12 s la franja se pliega a insignia."""
    now = time.monotonic() if now is None else now
    return now - t_since >= 12.0


class AlertStrip(tk.Canvas):
    """Franja de altura FIJA (la del Layout): no crece con el texto."""

    HEIGHT = 72
    BTN_W = 76
    BTN_H = 48

    def __init__(
        self,
        parent: tk.Misc,
        *,
        on_accept=None,
        on_mark=None,
        on_view=None,
    ):
        super().__init__(parent, bg=th.G0, height=th.S(self.HEIGHT), highlightthickness=0, bd=0)
        self._on_accept = on_accept
        self._on_mark = on_mark
        self._on_view = on_view
        self._flight = ""
        self._cause = th.AMB
        self._fauna: list[EncounterEvent] = []
        self._saved: list[int] = []
        self._idle = ""
        self._toast = ""
        self._toast_color = th.TXT
        self._t_since = 0.0
        self._mark_enabled = False
        self._drawn_phase: tuple | None = None
        self._hit: dict[str, tuple[int, int, int, int]] = {}
        self.bind("<Button-1>", self._click)
        self.bind("<Configure>", lambda _e: self._render())
        self._render()

    # ---- estado -------------------------------------------------------------
    def set_idle(self, text: str) -> None:
        if text != self._idle:
            self._idle = text
            self._render()

    def show_toast(self, text: str, color: str = th.TXT) -> None:
        if (text, color) != (self._toast, self._toast_color):
            self._toast, self._toast_color = text, color
            self._render()

    def clear_toast(self) -> None:
        if self._toast:
            self._toast = ""
            self._render()

    def set_mark_enabled(self, enabled: bool) -> None:
        self._mark_enabled = bool(enabled)
        self._render()

    def show_flight(self, text: str, cause: str = th.AMB) -> None:
        if (text, cause) == (self._flight, self._cause):
            return
        self._flight, self._cause = text, cause
        self._t_since = time.monotonic()
        self._render()

    def clear_flight(self) -> None:
        if self._flight:
            self._flight = ""
            self._render()

    def show_fauna(self, group: list[EncounterEvent], saved_ids: list[int]) -> None:
        self._fauna = list(group)
        self._saved = list(saved_ids)
        self._flight = ""
        self._t_since = time.monotonic()
        self._render()

    def accept(self) -> None:
        if self._on_accept is not None:
            self._on_accept()
        self._fauna, self._saved = [], []
        self._render()

    def _phase(self, now: float) -> tuple | None:
        """Lo único que cambia solo con el tiempo: el parpadeo y el plegado del aviso de YOLO."""
        if self._flight or not self._fauna:
            return None
        return (blink_on(self._t_since, now), now - self._t_since < 2.0, folded(self._t_since, now))

    def tick(self, now: float | None = None) -> None:
        now = time.monotonic() if now is None else now
        if self._phase(now) != self._drawn_phase:  # llega a 12 Hz: sin cambio visible no se redibuja
            self._render(now)

    # ---- dibujo -------------------------------------------------------------
    def _render(self, now: float | None = None) -> None:
        now = time.monotonic() if now is None else now
        self._drawn_phase = self._phase(now)
        self.delete("all")
        self._hit = {}
        w = self.winfo_width() if self.winfo_width() > 1 else 1000
        h = self.winfo_height() if self.winfo_height() > 1 else th.S(self.HEIGHT)
        bw, gap = th.S(self.BTN_W), th.S(8)
        mode = pick_alert(self._flight, bool(self._fauna))
        if mode == "none" and self._toast:  # el aviso de vuelo y la fauna mandan sobre el toast
            mode = "toast"
        sub = ""
        if mode == "flight":
            tone = th.TONE_OF.get(self._cause, "warn")
            fill, line, fg = th.TONES[tone]
        elif mode == "toast":
            fill, line, fg = th.G0, th.G2, self._toast_color
            title = self._toast
        elif mode == "fauna":
            fill, line, fg = th.TONES["warn"]
            count = len(self._fauna)
            title = "ANIMAL DETECTADO" if count == 1 else f"{count} ANIMALES"
            ids = " y ".join(f"#{sid:03d}" for sid in self._saved) or "#—"
            conf = max((event.best_conf for event in self._fauna), default=0.0)
            if folded(self._t_since, now):
                title = f"YOLO · {ids}"
            else:
                gps = all(getattr(event, "pos", None) is not None for event in self._fauna)
                saved = "foto y GPS guardados" if gps else "foto guardada, sin GPS"
                sub = f"{ids} · {conf * 100:.0f} % · {saved}"
            if not blink_on(self._t_since, now) and now - self._t_since < 2.0:
                line = th.G2
        else:
            fill, line, fg = th.G0, th.G2, th.MUT
            title = self._idle or "YOLO APAGADO · PULSA PARA BUSCAR"
        # Fondo PRIMERO: el texto se pintaba antes y el redondeo lo tapaba.
        th.round_rect(self, 1, 1, w - 2, h - 2, th.S(th.RADIUS), fill=fill, outline=line, width=1)
        if mode == "flight":
            self._draw_lines(self._flight, "", fg, w, h)
        elif mode == "toast":
            self._draw_toast(self._toast, fg, w, h)
        elif mode == "fauna":
            self._draw_lines(title, sub, fg, w, h)
        else:
            self._draw_lines(title, "", fg, w, h, sizes=(14, 12))
        # Botones (encima del fondo). MARCAR siempre; VER/ACEPTAR con fauna.
        right = w - th.S(12)
        mark_x = right - bw
        self._button(mark_x, "MARCAR", enabled=self._mark_enabled, name="mark", h=h)
        if mode == "fauna" and not folded(self._t_since, now):
            accept_x = mark_x - bw - gap
            self._button(accept_x, "ACEPTAR", name="accept", h=h)
            view_x = accept_x - bw - gap
            self._button(view_x, "VER", name="view", h=h)

    def _text_room(self, w: int) -> int:
        """Ancho para el texto: la franja menos los tres botones y sus márgenes."""
        return max(th.S(80), w - th.S(12) - 3 * (th.S(self.BTN_W) + th.S(8)) - th.S(16))

    def _draw_toast(self, text: str, fg: str, w: int, h: int) -> None:
        """Toast fijo a 15 px y como mucho dos líneas; la causa completa va al registro."""
        room = self._text_room(w)
        font = th.ui(15, "bold")

        def measure(value: str, size: int) -> int:
            return tkfont.Font(root=self, font=th.ui(size, "bold")).measure(value)

        def elide(line: str) -> str:
            if measure(line, 15) <= room:
                return line
            while line and measure(line + "…", 15) > room:
                line = line[:-1]
            return line + "…"

        lines = ui_textfit.wrap_by_measure(measure, text, 15, room)
        if len(lines) > 2:
            lines = [lines[0], elide(" ".join(lines[1:]))]
        lines = [elide(line) for line in lines[:2]]
        fnt = tkfont.Font(root=self, font=font)
        lh = fnt.metrics("linespace")
        top = (h - lh * len(lines)) / 2
        for index, line in enumerate(lines):
            self.create_text(th.S(16), top + lh * index + lh / 2, text=line, anchor="w", fill=fg, font=font)

    def _draw_lines(
        self, title: str, sub: str, fg: str, w: int, h: int, *, sizes: tuple[int, ...] = (20, 17)
    ) -> int:
        room = self._text_room(w)

        def measure(text: str, size: int) -> int:
            return tkfont.Font(root=self, font=th.head(size)).measure(text)

        fit = ui_textfit.fit_text(measure, title, width=room, sizes=sizes, max_lines=2)
        lines = fit.lines
        lh = tkfont.Font(root=self, font=th.head(fit.size)).metrics("linespace")
        sub_size = 13
        sh = tkfont.Font(root=self, font=th.mono(sub_size)).metrics("linespace") if sub else 0
        top = (h - lh * len(lines) - sh) / 2
        for index, line in enumerate(lines):
            self.create_text(
                th.S(16), top + lh * index + lh / 2, text=line, anchor="w", fill=fg, font=th.head(fit.size)
            )
        if sub:
            self.create_text(
                th.S(16),
                top + lh * len(lines) + sh / 2,
                text=sub,
                anchor="w",
                fill=th.MUT,
                font=th.mono(sub_size),
            )
        return th.S(16)

    def _button(self, x: int, text: str, *, name: str, enabled: bool = True, h: int) -> None:
        bw, bh = th.S(self.BTN_W), th.S(self.BTN_H)
        y = (h - bh) / 2
        fg = th.TXT if enabled else th.MUT
        th.round_rect(self, x, y, x + bw, y + bh, th.S(th.RADIUS), fill=th.G1, outline=th.LINE)
        self.create_text(x + bw / 2, y + bh / 2, text=text, fill=fg, font=th.head(13))
        self._hit[name] = (x, int(y), bw, bh)

    def _click(self, event) -> None:
        for name, (x, y, w, h) in self._hit.items():
            if x <= event.x <= x + w and y <= event.y <= y + h:
                if name == "accept":
                    self.accept()
                elif name == "view" and self._saved and self._on_view is not None:
                    self._on_view(self._saved[0])
                elif name == "mark" and self._mark_enabled and self._on_mark is not None:
                    self._on_mark()
                return
