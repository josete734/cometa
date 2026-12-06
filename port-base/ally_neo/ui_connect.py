"""Tarjeta de conexión Geist: contenido que scrollea y acciones fijas abajo (Tarea 14).

La tarjeta vive en `Layout.connect_card`, recortada al vídeo. Las acciones no se
mueven al hacer scroll: en ventanas bajas (1152x648) el checklist se desplaza y
los botones siguen alcanzables.
"""

from __future__ import annotations

import tkinter as tk
from collections.abc import Callable

from . import ui_theme as th

ButtonSpec = tuple[str, str, Callable[[], None], str, str]


def _set_label(widget: tk.Label, **kw) -> None:
    if any(widget.cget(key) != value for key, value in kw.items()):
        widget.configure(**kw)


class ConnectPanel:
    def __init__(self, parent: tk.Misc, sets: dict[str, tuple[ButtonSpec, ...]]):
        self.card = th.Card(parent, bg="black", radius=14, padx=20, pady=16, expand=True)
        inner = self.card.inner

        self.actions = tk.Frame(inner, bg=th.G1)
        self.actions.pack(side="bottom", fill="x", pady=(th.S(12), 0))
        self.scroll = th.ScrollArea(inner, bg=th.G1)
        self.scroll.pack(fill="both", expand=True)
        content = self.scroll.inner

        head = tk.Frame(content, bg=th.G1)
        head.pack(fill="x")
        self.title = tk.Label(head, text="SIN ENLACE", font=th.head(24), fg=th.TXT, bg=th.G1, anchor="w")
        self.title.pack(side="left", fill="x", expand=True)
        self.badge = th.Badge(head, height=26, radius=5, bg=th.G1)
        self.text = tk.Label(
            content, text="", font=th.ui(15), fg=th.MUT, bg=th.G1, anchor="w", justify="left"
        )
        self.text.pack(fill="x", pady=(th.S(8), 0))
        self.stages = tk.Canvas(content, height=th.S(30), bg=th.G1, highlightthickness=0)
        self.stages.pack(fill="x", pady=(th.S(16), 0))
        self.checklist = tk.Canvas(content, height=th.S(8 * 26), bg=th.G1, highlightthickness=0)
        self.checklist.pack(fill="x", pady=(th.S(12), 0))

        self.sets: dict[str, tk.Frame] = {}
        for mode, buttons in sets.items():
            frame = tk.Frame(self.actions, bg=th.G1)
            for i, (text, sub, command, kind, icon) in enumerate(buttons):
                if len(buttons) > 1:
                    frame.grid_columnconfigure(i, weight=13 if i == 0 else 10)
                else:
                    frame.grid_columnconfigure(i, weight=1)
                th.TouchButton(
                    frame,
                    text,
                    command,
                    sub=sub,
                    kind=kind,
                    icon=icon,
                    align="left",
                    height=52,
                    size=12,
                    bg=th.G1,
                ).grid(row=0, column=i, sticky="ew", padx=(0, th.S(10)) if i == 0 and len(buttons) > 1 else 0)
            self.sets[mode] = frame
        self.mode = ""
        # El texto se parte al ancho que de verdad tiene la etiqueta: calcularlo desde la tarjeta
        # dependía de sus márgenes y en Windows a 125-150 % se quedaba corto.
        self.text.bind("<Configure>", self._fit_text, add="+")

    # ---- ciclo de vida ------------------------------------------------------
    def place(self, rect: tuple[int, int, int, int], video: tuple[int, int, int, int]) -> None:
        x, y, width, height = rect
        vx, vy = video[0], video[1]
        self.card.place(x=x - vx, y=y - vy, width=width, height=height)

    def hide(self) -> None:
        self.card.place_forget()

    def visible(self) -> bool:
        return bool(self.card.winfo_manager())

    def show_mode(self, mode: str) -> None:
        if mode == self.mode:
            return
        for name, frame in self.sets.items():
            if name == mode:
                frame.pack(fill="x")
            else:
                frame.pack_forget()
        self.mode = mode

    def set_state(self, title: str, text: str, color: str) -> None:
        _set_label(self.title, text=title, fg=color if color != th.MUT else th.TXT)
        _set_label(self.text, text=text)

    def set_frozen(self, frozen: bool) -> None:
        if frozen and not self.badge.winfo_manager():
            self.badge.set("VÍDEO CONGELADO", "warn")
            self.badge.pack(side="right", padx=(th.S(8), 0))
        elif not frozen and self.badge.winfo_manager():
            self.badge.pack_forget()

    def _fit_text(self, event) -> None:
        wrap = max(th.S(120), event.width - 4)
        if int(self.text.cget("wraplength")) != wrap:
            self.text.configure(wraplength=wrap)
