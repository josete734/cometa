"""Menú táctil a pantalla de vídeo (capa sobre el centro; los raíles de vuelo
siguen accesibles). Pestañas: Conexión · Vuelo · Mando · Seguridad · Cámara ·
Registro · Sistema. Toda acción pasa por la ventana (``win``), que la registra."""

from __future__ import annotations

import os
import platform
import tkinter as tk
import tkinter.font as tkfont
from pathlib import Path
from typing import TYPE_CHECKING

from . import brand
from .logbuf import LEVEL_NAMES
from .sticks import BUTTON_NAMES
from .ui_theme import (
    AMB,
    AMB_BG,
    AMB_LINE,
    BLU,
    BLU_BG,
    DIM,
    G0,
    G1,
    G2,
    GRN,
    MUT,
    RED_BG,
    RED_HI,
    TXT,
    Card,
    S,
    ScrollArea,
    ScrollBar,
    Segmented,
    Stepper,
    Switch,
    TouchButton,
    autowrap,
    head,
    mono,
    section,
    ui,
)

if TYPE_CHECKING:
    from .display import VideoWindow

_PAD_W, _PAD_H = 440, 256  # rejilla de diseño del lienzo de MANDO


def SCALE_NOW() -> float:
    """La escala vigente (el `SCALE` importado arriba sería una copia del arranque)."""
    from . import ui_theme

    return ui_theme.SCALE


def pad_hint_text(hogs: list[str], mute: bool) -> str:
    """Qué hacer cuando el mando está conectado pero sus sticks no llegan."""
    if mute:
        text = (
            "Los mandos se mueven, pero Windows no los entrega como mando de juego (XInput a cero). "
            "En la Legion Go suele ser que los sticks están haciendo de ratón o teclado: revisa en "
            "Legion Space el modo de los mandos, mantén Legion L + RB 1 s para volver a X-input y "
            "deja el interruptor FPS del mando derecho en OFF."
        )
        return f"{text} Además, {', '.join(hogs)} está abierto: ciérralo." if hogs else text
    return (
        f"{', '.join(hogs)} está abierto y puede quedarse el mando: si el número de "
        "paquete no cambia al moverlo, ciérralo (o desactiva Steam Input para Cometa)."
    )

TABS = (
    ("conexion", "CONEXIÓN"),
    ("vuelo", "VUELO"),
    ("mando", "MANDO"),
    ("seguridad", "SEGURIDAD"),
    ("camara", "CÁMARA"),
    ("registro", "REGISTRO"),
    ("sistema", "SISTEMA"),
)

# Filtros del registro: nivel mínimo y categorías por etiqueta «[xxx]» del mensaje.
LOG_LEVELS = (("TODO", 10), ("INFO", 20), ("AVISOS", 30), ("ERRORES", 40))
LOG_CATEGORIES: dict[str, tuple[str, ...]] = {
    "VUELO": ("vuelo", "fc", "geo", "failsafe", "seguridad", "gimbal"),
    "MANDO": ("mando", "sticks", "modo"),
    "ENLACE": ("ble", "wifi", "udp", "wlm", "sesi", "etapa", "connect", "retry", "usb", "error"),
    "VÍDEO": ("video", "vídeo", "media", "record", "photo"),
    "DATOS": ("tel", "batería", "gps", "telemetry"),
    "UI": ("ui",),
}
_LEVEL_COLORS = {"DEBUG": MUT, "INFO": TXT, "WARN": AMB, "ERROR": RED_HI, "CRIT": RED_HI}


def _short_path(path, width: int = 22) -> str:
    """La carpeta personal como «~» y la ruta partida por sus separadores en líneas de ≤ width."""
    path, home = Path(path), Path.home()
    text = str(Path("~") / path.relative_to(home)) if path.is_relative_to(home) else str(path)
    lines = [""]
    for i, part in enumerate(text.replace("\\", "/").split("/")):
        piece = ("/" if i else "") + part
        if lines[-1] and len(lines[-1]) + len(piece) > width:
            lines.append("")
        lines[-1] += piece
    return "\n".join(lines).replace("/", os.sep)


SHORTCUTS = """MANDO (Legion Go, modo 2)
  Stick izq.   gas ↕ · giro ↔
  Stick der.   pitch ↕ · roll ↔
  LT/LB · RT/RB  gimbal abajo/arriba
  Y despegar · B aterrizar
  Vista (1 s)  aterrizar ya
  Menú sport · A foto · X grabar

D-PAD
  ↑ YOLO       → avistamientos
  ↓ aceptar    ← marcar

TECLADO
  W/S A/D      gas / giro
  Flechas      pitch / roll
  Q/E          gimbal
  T · L        despegar / aterrizar
  F (1 s)      aterrizar ya
  P · R · K    foto / grabar / vídeo
  Tab sport · H HUD
  F6 YOLO · F11 pantalla completa
  M/F2 menú · F1 registro
  Esc cerrar capa / salir"""


def log_category(text: str) -> str:
    """Categoría de una línea a partir de su primera etiqueta «[xxx]»."""
    start = text.find("[")
    end = text.find("]", start + 1)
    if start < 0 or end < 0:
        return ""
    tag = text[start + 1 : end].lower()
    for cat, prefixes in LOG_CATEGORIES.items():
        if tag.startswith(prefixes):
            return cat
    return ""


def log_display_text(text: str) -> str:
    """Quita el «INFO  ally_neo: » del formateador: el color ya dice el nivel."""
    head_, sep, rest = text.partition(": ")
    if sep and head_.split(" ", 1)[0] in ("DEBUG", "INFO", "WARNING", "ERROR", "CRITICAL"):
        return rest
    return text


class MenuOverlay(tk.Frame):
    def __init__(self, parent: tk.Misc, win: VideoWindow):
        super().__init__(parent, bg=G0)
        self.win = win
        self.current = ""
        self._log_seq = 0
        self._log_level = 10
        self._log_cat = "TODO"
        self._drag_y = 0
        self._drag_acc = 0

        nav = tk.Frame(self, bg=G0, width=S(152))
        self.nav = nav
        nav.pack(side="left", fill="y", padx=(S(12), 0), pady=S(12))
        nav.pack_propagate(False)
        self._tab_btns: dict[str, TouchButton] = {}
        for key, label in TABS:
            b = TouchButton(
                nav, label, lambda k=key: self.show(k), width=152, height=46, size=12, kind="ghost"
            )
            b.pack(fill="x", pady=(0, S(6)))
            self._tab_btns[key] = b
        self.close_btn = TouchButton(nav, "CERRAR", win.close_menu, sub="Esc", width=152, height=48, size=13)
        self.close_btn.pack(side="bottom", fill="x")
        self._nav_fit = (46, 6)
        self.bind("<Configure>", self._fit_nav)

        card = Card(self, bg=G0, padx=4, pady=4, expand=True)
        card.pack(side="left", fill="both", expand=True, padx=S(12), pady=S(12))
        self.body = card.inner
        self.pages: dict[str, tk.Frame] = {}
        for key, _label in TABS:
            self.pages[key] = getattr(self, f"_build_{key}")()

    # ------------------------------------------------------------------
    def show(self, key: str) -> None:
        if key == self.current:
            return
        if self.current:
            self.pages[self.current].pack_forget()
            self._tab_btns[self.current].set_look(selected=False, kind="ghost")
        self.current = key
        self._pad_drawn = None  # al volver a MANDO se pinta una vez aunque nada cambie
        self.pages[key].pack(fill="both", expand=True, padx=S(18), pady=S(14))
        self._tab_btns[key].set_look(selected=True)
        self._focus_index = -1
        self._mark_dpad(key)
        self.win.ui_log(f"menú → {dict(TABS)[key]}")
        if key == "registro":
            self._reload_log()

    def _page(self, title: str, subtitle: str) -> tuple[tk.Frame, tk.Frame, tk.Frame]:
        page = tk.Frame(self.body, bg=G1)
        tk.Label(page, text=title, font=head(20), fg=TXT, bg=G1, anchor="w").pack(fill="x")
        tk.Label(page, text=subtitle, font=ui(10), fg=MUT, bg=G1, anchor="w").pack(fill="x", pady=(0, S(10)))
        # A 720 px de alto no cabía todo (se perdían TECLADO EN PANTALLA y PROBAR VIBRACIÓN).
        cols = ScrollArea(page, bg=G1)
        cols.pack(fill="both", expand=True)
        left = tk.Frame(cols.inner, bg=G1)
        right = tk.Frame(cols.inner, bg=G1)  # una columna: lo que antes iba a la derecha, debajo
        left.pack(fill="x", expand=False)
        right.pack(fill="x", expand=False)
        return page, left, right

    # ------------------------------------------------------------------
    # CONEXIÓN
    # ------------------------------------------------------------------
    def _build_conexion(self) -> tk.Frame:
        w = self.win
        page, left, right = self._page(
            "Conexión", "Automático recomendado · Wi-Fi manual/UDP solo para casos avanzados"
        )
        box = section(left, "CONECTAR")
        box.pack(fill="x")
        self._btn_ble = TouchButton(
            box,
            "CONECTAR POR BLUETOOTH",
            w.connect_ble,
            sub="empareja y lee la Wi-Fi del dron",
            kind="primary",
            height=56,
            size=13,
            bg=G1,
        )
        self._btn_ble.pack(fill="x", pady=(0, S(6)))
        pair = tk.Frame(box, bg=G1)
        pair.pack(fill="x")
        TouchButton(pair, "DESCONECTAR", w.disconnect, kind="ghost", height=48, size=12, bg=G1).pack(
            side="left", fill="x", expand=True, padx=(0, S(3))
        )
        # Conecta pero sin vídeo: el único vídeo real llegó tras emparejar pulsando el botón del Neo.
        TouchButton(
            pair,
            "REEMPAREJAR",
            w.repair_ble,
            sub="pide el botón del Neo",
            kind="ghost",
            height=48,
            size=12,
            bg=G1,
        ).pack(side="left", fill="x", expand=True, padx=(S(3), 0))

        advanced = section(left, "OPCIONES AVANZADAS")
        advanced.pack(fill="x", pady=(S(12), 0))
        TouchButton(
            advanced,
            "WI-FI + UDP",
            w.connect_wifi,
            sub="con el SSID y la clave de abajo",
            height=52,
            size=12,
            bg=G1,
        ).pack(fill="x", pady=(0, S(6)))
        TouchButton(
            advanced,
            "SOLO UDP",
            w.connect_udp,
            sub="el equipo ya está en la Wi-Fi del dron",
            height=52,
            size=12,
            bg=G1,
        ).pack(fill="x", pady=(0, S(6)))

        wifi = section(left, "WI-FI DEL DRON")
        wifi.pack(fill="x", pady=(S(12), 0))
        for label, var, show in (("SSID", w.ssid_var, ""), ("CLAVE", w.psk_var, "•")):
            row = tk.Frame(wifi, bg=G1)
            row.pack(fill="x", pady=(0, S(6)))
            tk.Label(row, text=label, font=ui(10, "bold"), fg=MUT, bg=G1, width=6, anchor="w").pack(
                side="left"
            )
            tk.Entry(
                row,
                textvariable=var,
                show=show,
                font=mono(13),
                bg=G0,
                fg=TXT,
                insertbackground=TXT,
                relief="flat",
                highlightthickness=1,
                highlightbackground=G2,
                highlightcolor=BLU,
            ).pack(side="left", fill="x", expand=True, ipady=S(6))
        TouchButton(
            wifi, "TECLADO EN PANTALLA", w.open_touch_keyboard, kind="ghost", height=48, size=11, bg=G1
        ).pack(fill="x")

        st = section(right, "ESTADO")
        st.pack(fill="x")
        self._conn_state = tk.Label(st, text="", font=head(18), fg=TXT, bg=G1, anchor="w")
        self._conn_state.pack(fill="x")
        self._conn_text = tk.Label(
            st, text="", font=ui(10), fg=MUT, bg=G1, anchor="w", justify="left", wraplength=S(360)
        )
        self._conn_text.pack(fill="x", pady=(0, S(6)))
        pipe = tk.Frame(st, bg=G1)
        pipe.pack(fill="x")
        self._pipe: dict[str, tk.Label] = {}
        for name in ("BLE", "WI-FI", "UDP", "WLM", "VÍDEO"):
            lbl = tk.Label(pipe, text=f"● {name}", font=head(11), fg=MUT, bg=G1)
            lbl.pack(side="left", padx=(0, S(10)))
            self._pipe[name] = lbl
        chk = section(right, "COMPROBACIONES")
        chk.pack(fill="x", pady=(S(12), 0))
        self._checks: list[tk.Label] = []
        for _ in range(8):
            lbl = tk.Label(chk, text="", font=ui(12), fg=MUT, bg=G1, anchor="w")
            lbl.pack(fill="x", pady=S(1))
            self._checks.append(lbl)
        return page

    # ------------------------------------------------------------------
    # VUELO
    # ------------------------------------------------------------------
    def _build_vuelo(self) -> tk.Frame:
        w = self.win
        st = w.settings
        page, left, right = self._page("Vuelo", "Respuesta de los sticks y modo de pilotaje")
        self._gain = Stepper(
            left,
            "Ganancia",
            st["gain"],
            0.1,
            1.0,
            0.05,
            lambda v: f"{v * 100:.0f} %",
            lambda v: w.update_setting("gain", v),
            hint="Cuánto responde el dron a los sticks",
        )
        self._gain.pack(fill="x", pady=(0, S(14)))
        self._expo = Stepper(
            left,
            "Expo",
            st["expo"],
            0.0,
            0.6,
            0.05,
            lambda v: f"{v * 100:.0f} %",
            lambda v: w.update_setting("expo", v),
            hint="Suaviza el centro del stick (precisión)",
        )
        self._expo.pack(fill="x", pady=(0, S(14)))
        self._sport = Switch(
            left, "Modo sport", False, lambda _v: w.toggle_sport(), hint="Stick al 100 % · botón Menú o Tab"
        )
        self._sport.pack(fill="x")

        mode = section(right, "MODO DE STICKS")
        mode.pack(fill="x")
        self._mode = Segmented(
            mode, [("MODO 2 · DJI", 2), ("MODO 1", 1)], st["mode"], self._on_mode, width=150, bg=G1
        )
        self._mode.pack(anchor="w")
        self._mode_txt = tk.Label(mode, text="", font=mono(12), fg=MUT, bg=G1, anchor="w", justify="left")
        self._mode_txt.pack(fill="x", pady=(S(8), 0))
        self._update_mode_text(st["mode"])

        inv = section(right, "INVERTIR EJES")
        inv.pack(fill="x", pady=(S(14), 0))
        grid = tk.Frame(inv, bg=G1)
        grid.pack(anchor="w")
        self._inv_btns: dict[str, TouchButton] = {}
        for i, (key, label) in enumerate(
            (
                ("invert_throttle", "THROTTLE"),
                ("invert_yaw", "YAW"),
                ("invert_pitch", "PITCH"),
                ("invert_roll", "ROLL"),
            )
        ):
            b = TouchButton(
                grid,
                label,
                lambda k=key: self._toggle_invert(k),
                width=150,
                height=48,
                size=12,
                selected=bool(st[key]),
                bg=G1,
            )
            b.grid(row=i // 2, column=i % 2, padx=(0, S(6)), pady=(0, S(6)))
            self._inv_btns[key] = b
        return page

    def _on_mode(self, value: object) -> None:
        self._update_mode_text(int(value))  # type: ignore[arg-type]
        self.win.update_setting("mode", int(value))  # type: ignore[arg-type]

    def _update_mode_text(self, mode: int) -> None:
        if mode == 1:
            txt = "Izq.  pitch ↕ · yaw ↔\nDer.  throttle ↕ · roll ↔"
        else:
            txt = "Izq.  throttle ↕ · yaw ↔\nDer.  pitch ↕ · roll ↔"
        self._mode_txt.configure(text=txt)

    def _toggle_invert(self, key: str) -> None:
        value = not bool(self.win.settings[key])
        self._inv_btns[key].set_look(selected=value)
        self.win.update_setting(key, value)

    # ------------------------------------------------------------------
    # MANDO
    # ------------------------------------------------------------------
    def _build_mando(self) -> tk.Frame:
        w = self.win
        page, left, right = self._page("Mando", "Prueba en vivo de los controles de la Legion Go")
        self._pad_status = tk.Label(left, text="", font=head(13), fg=MUT, bg=G1, anchor="w")
        self._pad_status.pack(fill="x")
        self._pad_effective = tk.Label(
            left, text="", font=mono(10), fg=MUT, bg=G1, anchor="w", justify="left"
        )
        self._pad_effective.pack(fill="x", pady=(S(3), 0))
        # Se dibuja en una rejilla de 440x256 y se escala al ancho de la hoja: fijo a 440 px,
        # LT/RT y la última columna de botones quedaban fuera en la hoja de 600.
        self._pad_canvas = tk.Canvas(
            left, width=1, height=S(_PAD_H), bg=G0, highlightthickness=1, highlightbackground=G2
        )
        self._pad_canvas.pack(fill="x", pady=(S(6), S(10)))
        self._pad_canvas.bind("<Configure>", self._fit_pad_canvas)
        self._pad_k = 1.0
        self._deadzone = Stepper(
            left,
            "Zona muerta de los sticks",
            w.settings["deadzone"],
            0.03,
            0.25,
            0.01,
            lambda v: f"{v * 100:.0f} %",
            lambda v: w.update_setting("deadzone", v),
            hint="Súbela si el punto se mueve con los sticks sueltos (deriva)",
        )
        self._deadzone.pack(fill="x")
        TouchButton(left, "PROBAR VIBRACIÓN", w.test_rumble, kind="ghost", height=48, size=11, bg=G1).pack(
            fill="x", pady=(S(8), 0)
        )

        table = section(right, "ASIGNACIÓN")
        table.pack(fill="x")
        # Solo con Steam abierto (se queda el mando y XInput llega a cero): tarjeta con el remedio.
        self._pad_hogs_box = tk.Frame(right, bg=AMB_BG, highlightthickness=1, highlightbackground=AMB_LINE)
        self._pad_hint = autowrap(
            tk.Label(
                self._pad_hogs_box, text="", font=ui(11, "bold"), fg=AMB, bg=AMB_BG, justify="left", width=1
            )
        )
        self._pad_hint.pack(fill="x", padx=S(12), pady=S(10))
        self._pad_steam_btn = TouchButton(
            self._pad_hogs_box,
            "CERRAR STEAM",
            w.close_steam,
            sub="devuelve el mando",
            height=52,
            size=12,
            bg=AMB_BG,
        )
        self._pad_hint_shown: tuple = ((), False)
        self._pad_drawn: tuple | None = None
        self._pad_first = table
        rows = (
            ("Stick izq.", "throttle ↕ · yaw ↔"),
            ("Stick der.", "pitch ↕ · roll ↔"),
            ("LT / LB", "gimbal abajo"),
            ("RT / RB", "gimbal arriba"),
            ("Y", "despegar"),
            ("B", "aterrizar"),
            ("Vista", "aterrizar ya"),
            ("Menú", "sport"),
            ("A", "foto"),
            ("X", "grabar vídeo"),
        )
        for key, action in rows:
            row = tk.Frame(table, bg=G1)
            row.pack(fill="x", pady=S(1))
            tk.Label(row, text=key, font=mono(10, "bold"), fg=TXT, bg=G1, width=11, anchor="w").pack(
                side="left"
            )
            tk.Label(row, text=action, font=ui(10), fg=MUT, bg=G1, anchor="w").pack(side="left")
        autowrap(
            tk.Label(
                table,
                text=(
                    "En SEGURO (DRY) los sticks no se envían al dron. "
                    "Y1–Y3, M2, M3 y la rueda no llegan por XInput: "
                    "asígnalos a teclas en Legion Space (P foto, R grabar)."
                ),
                font=ui(10),
                fg=MUT,
                bg=G1,
                anchor="w",
                justify="left",
            )
        ).pack(fill="x", pady=(S(8), 0))
        return page

    def refresh_pad(self, pad, index: int | None) -> None:
        if self.current != "mando":
            return
        hogs = getattr(self.win, "_pad_hogs", [])
        mute = bool(getattr(self.win, "_pad_mute", False))
        if (tuple(hogs), mute) != self._pad_hint_shown:
            self._pad_hint_shown = (tuple(hogs), mute)
            self._pad_drawn = None
            self._pad_steam_btn.pack_forget()
            if hogs or mute:
                self._pad_hint.configure(text=pad_hint_text(hogs, mute))
                if hogs:
                    self._pad_steam_btn.pack(fill="x", padx=S(12), pady=(0, S(12)))
                self._pad_hogs_box.pack(fill="x", before=self._pad_first, pady=(0, S(12)))
            else:
                self._pad_hogs_box.pack_forget()
        snap = getattr(self.win, "_snap", None)
        if snap is not None and snap.last_sticks:
            r, p, t, y = snap.last_sticks
            gain_pct = round(snap.gain * 100)
            expo_pct = round(float(self.win.settings.get("expo", 0.0)) * 100)
            mode = int(self.win.settings.get("mode", 2))
            neutral = "NEUTRO REQUERIDO" if snap.awaiting_neutral else "NEUTRO CORRECTO"
            sport = "SPORT" if snap.sport_mode else "NORMAL"
            effective = (
                f"SALIDA · roll {r} · pitch {p} · gas {t} · yaw {y}\n"
                f"{sport} {gain_pct} % · expo {expo_pct} % · MODO {mode} · {neutral}"
            )
        else:
            effective = "SALIDA · sin sesión"
        key = (
            None if pad is None else pad.packet,
            index,
            float(self.win.settings["deadzone"]),
            effective,
            self._pad_k,
            mute,
        )
        if key == self._pad_drawn:
            return
        self._pad_drawn = key
        self._pad_effective.configure(
            text=effective,
            fg=AMB if snap is not None and snap.awaiting_neutral else MUT,
        )
        c = self._pad_canvas
        c.delete("all")
        if pad is None:
            self._pad_status.configure(text="● SIN MANDO (XInput)", fg=AMB)
            c.create_text(
                c.winfo_width() / 2,
                c.winfo_height() / 2,
                fill=MUT,
                font=ui(10),
                justify="center",
                text=(
                    "Sin lectura XInput.\n\n"
                    "• Mandos acoplados o encendidos (Legion L/R 3 s)\n"
                    "• Luz del mando en verde fijo\n"
                    "• Modo X-input: mantén Legion L + RB 1 s\n"
                    "  (parpadea 2 veces al volver a X-input)\n"
                    "• Interruptor FPS del mando derecho en OFF\n\n"
                    "Mientras tanto: teclado (W/S A/D, flechas)."
                ),
            )
            return
        slot = index if index is not None else 0
        if mute:
            self._pad_status.configure(text=f"● MANDO MUDO · XInput #{slot} llega a cero", fg=AMB)
        else:
            self._pad_status.configure(
                text=f"● MANDO CONECTADO · XInput #{slot} · paquete {pad.packet}", fg=GRN
            )
        dz = float(self.win.settings["deadzone"])
        r = 70
        for cx, (sx, sy), name in ((95, (pad.lx, pad.ly), "IZQ."), (285, (pad.rx, pad.ry), "DER.")):
            cy = 105
            c.create_oval(cx - r, cy - r, cx + r, cy + r, outline=G2, width=2)
            c.create_line(cx - r, cy, cx + r, cy, fill=G2)
            c.create_line(cx, cy - r, cx, cy + r, fill=G2)
            c.create_rectangle(cx - dz * r, cy - dz * r, cx + dz * r, cy + dz * r, outline=DIM, fill=G1)
            live = abs(sx) > dz or abs(sy) > dz
            px, py = cx + sx * r, cy - sy * r
            c.create_oval(px - 9, py - 9, px + 9, py + 9, fill=BLU if live else MUT, outline="")
            c.create_text(cx, cy + r + 12, text=f"{name}  x {sx:+.2f}  y {sy:+.2f}", fill=TXT, font=mono(10))
        for i, (val, name) in enumerate(((pad.lt, "LT"), (pad.rt, "RT"))):
            x0 = 392 + i * 26
            c.create_rectangle(x0, 35, x0 + 16, 175, outline=G2)
            c.create_rectangle(x0, 175 - 140 * val, x0 + 16, 175, fill=BLU, outline="")
            c.create_text(x0 + 8, 188, text=name, fill=TXT, font=mono(10))
        for i, (mask, name) in enumerate(BUTTON_NAMES):
            on = bool(pad.buttons & mask)
            x, y = 10 + (i % 7) * 60, 206 + (i // 7) * 22
            c.create_rectangle(x, y, x + 54, y + 18, fill=BLU_BG if on else G1, outline=BLU if on else G2)
            c.create_text(x + 27, y + 9, text=name, fill=BLU if on else MUT, font=mono(10, "bold"))
        c.scale("all", 0, 0, self._pad_k, self._pad_k)

    def _fit_pad_canvas(self, event) -> None:
        """Escala del dibujo: la de la pantalla, o menos si la hoja es más estrecha que 440 px."""
        k = min(SCALE_NOW(), max(0.5, (event.width - 2) / _PAD_W))
        if abs(k - self._pad_k) < 0.01:
            return
        self._pad_k = k
        self._pad_drawn = None
        self._pad_canvas.configure(height=round(_PAD_H * k))

    # ------------------------------------------------------------------
    # SEGURIDAD
    # ------------------------------------------------------------------
    def _build_seguridad(self) -> tk.Frame:
        w = self.win
        st = w.settings
        page, left, right = self._page("Seguridad", "Límites y reacciones automáticas")
        Stepper(
            left,
            "Aterrizar con batería ≤",
            st["batt_land_soc"],
            5,
            40,
            1,
            lambda v: f"{v:.0f} %",
            lambda v: w.update_setting("batt_land_soc", int(v)),
            hint="Aterrizaje automático al llegar aquí",
        ).pack(fill="x", pady=(0, S(12)))
        Stepper(
            left,
            "Geocerca · altura máxima",
            st["geofence_alt_m"],
            10,
            120,
            5,
            lambda v: f"{v:.0f} m",
            lambda v: w.update_setting("geofence_alt_m", float(v)),
        ).pack(fill="x", pady=(0, S(12)))
        Stepper(
            left,
            "Geocerca · distancia máxima",
            st["geofence_dist_m"],
            10,
            200,
            5,
            lambda v: f"{v:.0f} m",
            lambda v: w.update_setting("geofence_dist_m", float(v)),
            hint="Necesita GPS y home point",
        ).pack(fill="x")

        self._geo_land = Switch(
            right,
            "Descender fuera de la geocerca",
            bool(st["geofence_land"]),
            lambda v: w.update_setting("geofence_land", v),
            hint="Si se supera el límite en un 20 %",
        )
        self._geo_land.pack(fill="x", pady=(0, S(12)))
        self._dry_switch = Switch(
            right,
            "SEGURO (solo vídeo)",
            w.dry_state(),
            w.request_dry,
            hint="Sin despegue ni sticks: vídeo y telemetría",
        )
        self._dry_switch.pack(fill="x", pady=(0, S(12)))
        info = section(right, "SIEMPRE ACTIVO")
        info.pack(fill="x")
        tk.Label(
            info,
            text=(
                "• Enlace perdido > 8 s en vuelo → descenso automático\n"
                "• Sin datos del dron > 4 s → sticks a neutro\n"
                "• Mando desconectado → sticks a neutro\n"
                "• Throttle arriba cancela un descenso automático\n"
                "• Salir en vuelo pide confirmación"
            ),
            font=ui(12),
            fg=TXT,
            bg=G1,
            anchor="w",
            justify="left",
        ).pack(fill="x")
        return page

    # ------------------------------------------------------------------
    # CÁMARA
    # ------------------------------------------------------------------
    def _build_camara(self) -> tk.Frame:
        w = self.win
        st = w.settings
        page, left, right = self._page("Cámara y vídeo", "YOLO, imagen, grabación y archivos del vuelo")
        fauna = section(left, "YOLO · EXPERIMENTAL")  # modelo térmico, sin medir en el vídeo en color
        fauna.pack(fill="x", pady=(0, S(10)))
        self._fauna_btn = TouchButton(
            fauna,
            "ACTIVAR YOLO",
            w.toggle_detection,
            sub="F6 · toque",
            height=52,
            size=12,
            bg=G1,
        )
        self._fauna_btn.pack(fill="x", pady=(S(6), S(8)))
        self._det_sound = Switch(
            fauna,
            "Sonido del aviso",
            bool(st["detect_sound"]),
            lambda v: w.update_setting("detect_sound", v),
            hint="Dos tonos al confirmar un animal",
        )
        self._det_sound.pack(fill="x", pady=(0, S(8)))
        self._det_vib = Switch(
            fauna,
            "Vibración del aviso",
            bool(st["detect_vibration"]),
            lambda v: w.update_setting("detect_vibration", v),
            hint="Dos pulsos en el mando",
        )
        self._det_vib.pack(fill="x", pady=(0, S(8)))
        self._menu_thr = Stepper(
            fauna,
            "Umbral de detección",
            st["detect_conf"],
            0.05,
            0.95,
            0.05,
            lambda v: f"{v * 100:.0f} %",
            lambda v: w.update_setting("detect_conf", v),
            hint="Sincronizado con el raíl · más alto, menos falsos avisos",
        )
        self._menu_thr.pack(fill="x", pady=(0, S(8)))
        TouchButton(
            fauna, "AVISTAMIENTOS", w.open_sightings, sub="lista, detalle y GPS", height=52, size=12, bg=G1
        ).pack(fill="x")

        self._hud = Switch(
            left,
            "HUD sobre el vídeo",
            bool(st["hud"]),
            lambda v: w.update_setting("hud", v),
            hint="Horizonte, rumbo y avisos · tecla H",
        )
        self._hud.pack(fill="x", pady=(0, S(10)))
        Switch(
            left,
            "Vídeo a toda la pantalla",
            bool(st["video_fill"]),
            lambda v: w.update_setting("video_fill", v),
            hint="Recorta los bordes en vez de dejar franjas",
        ).pack(fill="x", pady=(0, S(10)))
        Switch(
            left,
            "Render rápido",
            bool(st["fast_render"]),
            lambda v: w.update_setting("fast_render", v),
            hint="Menos CPU y batería, pero el vídeo se ve pixelado",
        ).pack(fill="x", pady=(0, S(10)))
        self._rec = Switch(
            left,
            "Grabar vídeo HEVC",
            False,
            lambda _v: w.toggle_record(),
            hint="Flujo crudo del dron · tecla R · botón X",
        )
        self._rec.pack(fill="x", pady=(0, S(10)))
        self._csv = Switch(
            left,
            "Telemetría CSV",
            False,
            lambda _v: w.toggle_csv(),
            hint="Cinco registros por segundo para el replay",
        )
        self._csv.pack(fill="x", pady=(0, S(10)))
        Switch(
            left,
            "Captura del enlace (pcap)",
            bool(st["capture_link"]),
            lambda v: w.update_setting("capture_link", v),
            hint="Todo el tráfico con el dron, para Wireshark",
        ).pack(fill="x")

        acts = section(right, "ACCIONES")
        acts.pack(fill="x")
        for text, sub, cmd in (
            ("FOTO", "fotograma del vídeo · A · P", w.take_photo),
            ("RECUPERAR VÍDEO", "si se congela: pide un keyframe · K", w.request_keyframe),
            ("REPLAY DE TELEMETRÍA", "abrir un CSV de vuelo", w.open_replay),
            ("CARPETA DE VUELOS", "Documentos\\ally-neo", w.open_user_dir),
        ):
            TouchButton(acts, text, cmd, sub=sub, height=54, size=12, bg=G1).pack(fill="x", pady=(0, S(6)))
        return page

    # ------------------------------------------------------------------
    # REGISTRO
    # ------------------------------------------------------------------
    def _build_registro(self) -> tk.Frame:
        w = self.win
        page = tk.Frame(self.body, bg=G1)
        top = tk.Frame(page, bg=G1)
        top.pack(fill="x")
        tk.Label(top, text="Registro", font=head(20), fg=TXT, bg=G1).pack(side="left")
        # padx: la negrita se dibuja algo más ancha de lo que Tk mide y se comía la última letra.
        self._log_counts = tk.Label(top, text="", font=ui(12, "bold"), fg=MUT, bg=G1, padx=S(8))
        self._log_counts.pack(side="right")
        filters = tk.Frame(page, bg=G1)
        filters.pack(fill="x", pady=(S(8), S(4)))
        self._log_levels = Segmented(
            filters, list(LOG_LEVELS), 10, self._set_log_level, width=100, height=46, size=11
        )
        self._log_levels.pack(side="left")
        top_cats = [("TODAS", "TODO"), ("VUELO", "VUELO"), ("MANDO", "MANDO"), ("ENLACE", "ENLACE")]
        low_cats = [("VÍDEO", "VÍDEO"), ("DATOS", "DATOS"), ("UI", "UI")]
        self._log_cats = Segmented(page, top_cats, "TODO", self._set_log_cat, width=88, height=46, size=11)
        self._log_cats.pack(anchor="w")
        self._log_cats2 = Segmented(page, low_cats, None, self._set_log_cat, width=88, height=46, size=11)
        self._log_cats2.pack(anchor="w", pady=(S(6), 0))

        # La barra se empaqueta antes que el cuerpo expandible: si no, el Text se come el alto y la tapa.
        row = tk.Frame(page, bg=G1)
        row.pack(side="bottom", fill="x")
        acts = tk.Frame(row, bg=G1)
        nav = tk.Frame(row, bg=G1)
        acts.pack(side="left")
        nav.pack(side="right")
        self._log_rows = (acts, nav)
        self._log_narrow = False
        page.bind("<Configure>", self._fit_registro)
        body = Card(page, bg=G1, fill=G0, radius=8, padx=4, pady=6, expand=True)
        body.pack(fill="both", expand=True, pady=(S(8), S(8)))
        self._log_text = tk.Text(
            body.inner,
            bg=G0,
            fg=TXT,
            font=mono(12),
            width=1,  # el tamaño lo da el Card (expand): 80 columnas pedían más ancho que la página
            height=1,
            relief="flat",
            highlightthickness=0,
            wrap="word",
            spacing1=S(2),
            spacing3=S(4),
            state="disabled",
            padx=S(8),
            pady=S(6),
            cursor="arrow",
        )
        sb = ScrollBar(body.inner, self._log_text)
        sb.pack(side="right", fill="y")
        self._log_text.configure(yscrollcommand=sb.set)
        self._log_text.pack(side="left", fill="both", expand=True)
        for name, color in _LEVEL_COLORS.items():
            self._log_text.tag_configure(name, foreground=color)
        # Avisos y errores con fondo propio: se ven al pasar el dedo aunque haya reflejos.
        self._log_text.tag_configure("WARN", background=AMB_BG)
        for name in ("ERROR", "CRIT"):
            self._log_text.tag_configure(name, background=RED_BG)
        self._log_text.tag_configure("stamp", foreground=MUT)
        # Sangría francesa: lo que no cabe en una línea sigue alineado con el mensaje, no bajo la hora.
        font = tkfont.Font(font=mono(12))
        self._log_line_px = font.metrics("linespace") + S(2) + S(4)  # + spacing1 + spacing3
        self._log_text.tag_configure("line", lmargin2=font.measure("00:00:00  "))
        # Arrastrar con el dedo desplaza (en vez de seleccionar texto).
        self._log_text.bind("<ButtonPress-1>", self._drag_start)
        self._log_text.bind("<B1-Motion>", self._drag_move)

        self._log_acts = []
        for text, sub, cmd, kind in (
            ("COPIAR", "al portapapeles", w.copy_log, "normal"),
            ("GUARDAR", "diagnóstico .txt", w.save_diagnostics, "normal"),
            ("CARPETA", "de logs", w.open_config_dir, "normal"),
            ("LIMPIAR", "la vista", w.clear_log, "ghost"),
        ):
            b = TouchButton(acts, text, cmd, sub=sub, kind=kind, width=130, height=48, size=12, bg=G1)
            b.pack(side="left", padx=(0, S(6)))
            self._log_acts.append(b)
        for text, cmd, pad in (
            ("▲ INICIO", lambda: self._log_text.see("1.0"), (0, S(6))),
            ("▼ FINAL", lambda: self._log_text.see("end"), 0),
        ):
            TouchButton(nav, text, cmd, kind="ghost", width=90, height=48, size=12, bg=G1).pack(
                side="left", padx=pad
            )
        return page

    def _fit_nav(self, event) -> None:
        """La hoja cambia de alto: 46 px de pestaña, 42 a 1024 y 24-30 en ventanas muy bajas."""
        height = event.height / SCALE_NOW()  # en píxeles de diseño
        if height < 342:  # 7 * (42 + 4) + 48 + 24 no cabe
            tab_h = max(24, int(height - 72) // 7 - 4)
            gap = 2
        elif height < 436:
            tab_h, gap = 42, 4
        else:
            tab_h, gap = 46, 6
        if (tab_h, gap) == self._nav_fit:
            return
        self._nav_fit = (tab_h, gap)
        for b in self._tab_btns.values():
            b.configure(height=S(tab_h))
            b.pack_configure(pady=(0, S(gap)))

    def _fit_registro(self, event) -> None:
        """En la hoja estrecha, niveles y categorías encogen para que DATOS/UI no se salgan."""
        width = int(event.width / SCALE_NOW())  # en píxeles de diseño
        self._log_levels.set_width(max(38, min(100, width // 4 - 10)))
        self._log_cats.set_width(max(40, min(88, width // 4 - 8)))
        self._log_cats2.set_width(max(40, min(88, width // 3 - 8)))
        narrow = width < 730  # 4 * (130 + 6) + 90 + 6 + 90
        for b in self._log_acts:
            b.configure(width=S((width - 24) // 4 if narrow else 130))
        if narrow == self._log_narrow:
            return
        self._log_narrow = narrow
        acts, nav = self._log_rows
        acts.pack_forget()
        nav.pack_forget()
        if narrow:
            acts.pack(fill="x")
            nav.pack(anchor="e", pady=(S(6), 0))
        else:
            acts.pack(side="left")
            nav.pack(side="right")

    def _drag_start(self, event):
        self._drag_y = event.y
        self._drag_acc = 0
        return "break"

    def _drag_move(self, event):
        self._drag_acc += self._drag_y - event.y
        self._drag_y = event.y
        lines = int(self._drag_acc / self._log_line_px)
        if lines:
            self._log_text.yview_scroll(lines, "units")
            self._drag_acc -= lines * self._log_line_px
        return "break"

    def _set_log_level(self, level: object) -> None:
        self._log_level = int(level)  # type: ignore[arg-type]
        self._reload_log()

    def _set_log_cat(self, cat: object) -> None:
        self._log_cat = str(cat)
        self._log_cats.set(cat)
        self._log_cats2.set(cat)
        self._reload_log()

    def _reload_log(self) -> None:
        self._log_text.configure(state="normal")
        self._log_text.delete("1.0", "end")
        self._log_text.configure(state="disabled")
        self._log_seq = 0
        self.drain_log()

    def drain_log(self) -> None:
        buf = self.win.log_buffer
        if buf is None or self.current != "registro":
            return
        items, self._log_seq = buf.drain_since(self._log_seq)
        warns, errs = self.win.log_counts()
        self._log_counts.configure(
            text=f"{warns} aviso{'' if warns == 1 else 's'} · {errs} error{'' if errs == 1 else 'es'}",
            fg=AMB if errs or warns else MUT,  # ámbar: el rojo queda para el peligro en vuelo
        )
        lines = []
        for _seq, levelno, stamp, text in items:
            if levelno < self._log_level:
                continue
            if self._log_cat != "TODO" and log_category(text) != self._log_cat:
                continue
            lines.append((stamp, LEVEL_NAMES.get(levelno, "INFO"), log_display_text(text)))
        if not lines:
            return
        t = self._log_text
        at_bottom = t.yview()[1] >= 0.995
        t.configure(state="normal")
        for stamp, level, text in lines:
            t.insert("end", f"{stamp[:8]}  ", ("stamp", "line"))  # sin milisegundos: GUARDAR los conserva
            t.insert("end", f"{text}\n", (level, "line"))
        total = int(t.index("end-1c").split(".")[0])
        if total > 1500:
            t.delete("1.0", f"{total - 1500}.0")
        t.configure(state="disabled")
        if at_bottom:
            t.see("end")

    # ------------------------------------------------------------------
    # SISTEMA
    # ------------------------------------------------------------------
    def _build_sistema(self) -> tk.Frame:
        from . import __version__

        w = self.win
        page, left, right = self._page("Sistema", "Versión, pantalla, carpetas y atajos")
        mark = tk.Frame(left, bg=G1)
        mark.pack(fill="x", pady=(0, S(12)))
        self._logo = brand.logo_photo(mark, S(56))  # Tk no guarda la imagen: la referencia va aquí
        tk.Label(mark, image=self._logo, bg=G1).pack(side="left")
        name = tk.Frame(mark, bg=G1)
        name.pack(side="left", padx=(S(10), 0))
        tk.Label(name, text=f"{brand.APP_NAME} {__version__}", font=head(18), fg=TXT, bg=G1, anchor="w").pack(
            fill="x"
        )
        tk.Label(name, text=brand.TAGLINE, font=ui(10), fg=MUT, bg=G1, anchor="w").pack(fill="x")
        info = section(left, "EQUIPO")
        info.pack(fill="x")
        for label, value in (
            ("Sistema", platform.platform(terse=True)),
            ("Python", platform.python_version()),
            ("Vuelos", _short_path(w.user_dir_path())),
            ("Logs y ajustes", _short_path(w.config_dir_path())),
        ):
            row = tk.Frame(info, bg=G1)
            row.pack(fill="x", pady=S(1))
            tk.Label(row, text=label, font=ui(10, "bold"), fg=MUT, bg=G1, width=13, anchor="w").pack(
                side="left"
            )
            # wraplength: red por si una sola carpeta pasa de 22 caracteres (Tk la parte).
            tk.Label(
                row, text=value, font=mono(10), fg=TXT, bg=G1, anchor="w", justify="left", wraplength=S(240)
            ).pack(side="left", fill="x")
        self._fullscreen = Switch(
            left,
            "Pantalla completa",
            w.fullscreen,
            w.set_fullscreen,
            hint="Sin barra de título ni de tareas · F11",
        )
        # Abajo y empaquetados antes que el resto: si las rutas ocupan muchas líneas se recortan
        # ellas, no SALIR ni el interruptor (pack reparte el alto por orden de empaquetado).
        first = left.pack_slaves()[0]
        for text, cmd, kind in (
            (f"SALIR DE {brand.APP_NAME.upper()}", w.request_exit, "danger"),
            ("CARPETA DE VUELOS", w.open_user_dir, "normal"),
        ):
            TouchButton(left, text, cmd, kind=kind, height=50, size=12, bg=G1).pack(
                side="bottom", fill="x", pady=(S(6), 0), before=first
            )
        self._fullscreen.pack(side="bottom", fill="x", pady=(S(14), S(4)), before=first)
        keys = section(right, "ATAJOS")
        keys.pack(fill="both", expand=True)
        tk.Label(keys, text=SHORTCUTS, font=mono(10), fg=TXT, bg=G1, anchor="nw", justify="left").pack(
            fill="both", expand=True
        )
        return page

    # ------------------------------------------------------------------
    # Refresco periódico (lo llama la ventana a ~10 Hz con el menú abierto)
    # ------------------------------------------------------------------
    def focus_move(self, ev: str) -> bool:
        """D-pad en el menú: ↑↓ foco, ← cerrar, → solo controles de la lista blanca."""
        if ev not in ("up", "down", "left", "right"):
            return False
        if ev == "left":
            self.win.close_menu()
            return True
        items = self._focusable_widgets()
        if not items:
            return False
        index = getattr(self, "_focus_index", -1)
        if ev in ("up", "down"):
            step = -1 if ev == "up" else 1
            index = (index + step) % len(items)
            self._focus_index = index
            for position, widget in enumerate(items):
                widget.focused = position == index
            return True
        if index < 0:
            return False
        widget = items[index]
        if getattr(widget, "_dpad_ok", False) and widget.command is not None:
            widget.command()
            return True
        return False

    def _focusable_widgets(self) -> list[TouchButton]:
        page = self.pages.get(self.current)
        if page is None or not page.winfo_ismapped():
            return []
        return self._page_buttons(page, mapped_only=True)

    def _page_buttons(self, page, *, mapped_only: bool) -> list[TouchButton]:
        from .ui_theme import Segmented, Stepper, Switch

        found: list[TouchButton] = []

        def walk(widget) -> None:
            for child in widget.winfo_children():
                if isinstance(child, TouchButton) and not isinstance(
                    child.master, (Segmented, Stepper, Switch)
                ):
                    if not mapped_only or child.winfo_ismapped():
                        found.append(child)
                walk(child)

        walk(page)
        return found

    def _mark_dpad(self, key: str) -> None:
        """Right solo activa navegación/CERRAR/FOTO/REC/umbral/sonido/vibración/HUD."""
        page = self.pages.get(key)
        if page is None:
            return
        allowed = key in ("conexion", "camara", "registro")
        for widget in self._page_buttons(page, mapped_only=False):
            text = getattr(widget, "text", "").upper()
            blocked = any(word in text for word in ("SALIR", "DESCONECTAR", "ARMAR", "SEGURO"))
            widget._dpad_ok = allowed and not blocked

    def refresh(self, snap, banner_stage: str, banner_text: str, video_live: bool) -> None:
        w = self.win
        if self.current == "conexion":
            title, color, text = w.connection_summary(snap, banner_stage, banner_text, video_live)
            self._set(self._conn_state, text=title, fg=color)
            self._set(self._conn_text, text=text)
            # Con enlace, el blanco es de ATERRIZAR/DESPEGAR: reconectar pasa a normal.
            self._btn_ble.set_look(kind="normal" if w._link_up() else "primary")
            for name, ok in w.pipeline_states(snap, banner_stage, video_live).items():
                self._set(self._pipe[name], fg=GRN if ok else MUT)
            items = list(w.connection_checklist(snap, banner_stage))
            items += [("", "pending")] * (len(self._checks) - len(items))
            for lbl, (text_, state) in zip(self._checks, items, strict=True):
                mark = {"ok": "✓", "warn": "!", "pending": "·", "info": "i"}[state]
                color_ = {"ok": GRN, "warn": AMB, "pending": MUT, "info": BLU}[state]
                self._set(lbl, text=f"  {mark}   {text_}", fg=color_)
        elif self.current == "vuelo" and snap is not None and self._sport.value != snap.sport_mode:
            self._sport.set(snap.sport_mode)
        elif self.current == "seguridad":
            if self._dry_switch.value != w.dry_state():
                self._dry_switch.set(w.dry_state())
        elif self.current == "camara":
            rec = bool(snap.recording) if snap is not None else False
            if self._rec.value != rec:
                self._rec.set(rec)
            if self._csv.value != w.csv_on:
                self._csv.set(w.csv_on)
            if self._hud.value != bool(w.settings["hud"]):
                self._hud.set(bool(w.settings["hud"]))
            self._menu_thr.set(float(w.settings["detect_conf"]))
            label = "DESACTIVAR YOLO" if bool(w.settings["detect"]) else "ACTIVAR YOLO"
            if self._fauna_btn.text != label:
                self._fauna_btn.set_look(text=label)
        elif self.current == "registro":
            self.drain_log()
        elif self.current == "sistema" and self._fullscreen.value != w.fullscreen:
            self._fullscreen.set(w.fullscreen)  # F11 también la cambia

    @staticmethod
    def _set(widget: tk.Label, **kw) -> None:
        if any(widget.cget(k) != v for k, v in kw.items()):
            widget.configure(**kw)
