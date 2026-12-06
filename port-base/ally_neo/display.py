"""Ventana de vuelo de Cometa (Tkinter, solo hilo principal) para la Legion Go.

Abre a pantalla completa en Windows (F11 o Sistema la quitan). Disposición
(1280x800 lógicos, pensada para el dedo; diseño C2, diciembre de 2026):
  * Barra superior: marca, chip del enlace (toca → Conexión), tiempo de vuelo,
    GPS / modo de vuelo / sport / SEGURO, batería (pila, % y voltios), REGISTRO y MENÚ.
  * Raíl izquierdo (vuelo): SEGURO, DESPEGAR, ATERRIZAR, RTH (con confirmación)
    y ATERRIZAR YA (aterrizaje forzado: hay que mantenerlo 1 s).
  * Centro: vídeo con HUD (esquinas, cinta de rumbo, horizonte, avisos y mensajes)
    o, sin vídeo, la tarjeta de conexión con sus etapas y su checklist en vivo.
  * Raíl derecho (cámara): FOTO, REC y gimbal vertical.
  * Franja inferior: altitud, velocidad, vertical, distancia, rumbo, GPS y mando.
  * MENÚ (M/F2) y REGISTRO (F1) abren una capa sobre el vídeo; los raíles siguen
    accesibles para poder aterrizar en cualquier momento.

Hilos: los hilos de trabajo solo tocan ``push_frame``/``set_banner``/
``set_credentials`` (con lock); todo Tk ocurre en ``_tick`` (60 Hz) en el hilo
principal. Cada acción de la interfaz queda en el log con el logger
``ally_neo.ui``.
"""

from __future__ import annotations

import logging
import math
import os
import platform
import subprocess
import sys
import threading
import time
import tkinter as tk
import tkinter.font as tkfont
from collections.abc import Callable
from pathlib import Path
from tkinter import PhotoImage

from . import (
    alert_fx,
    brand,
    legion_hid,
    ui_alerts,
    ui_boxes,
    ui_chrome,
    ui_connect,
    ui_layout,
    ui_parts,
    ui_sightings,
    ui_textfit,
)
from . import ui_theme as th
from .cred import forget_ble_identity
from .logbuf import LEVEL_NAMES, LogBuffer
from .loop import FORCE_LAND_HOLD_S, SessionSnapshot
from .settings import DEFAULTS
from .sightings import Sighting
from .sticks import (
    XINPUT_A,
    XINPUT_DPAD_DOWN,
    XINPUT_DPAD_LEFT,
    XINPUT_DPAD_RIGHT,
    XINPUT_DPAD_UP,
    XINPUT_X,
    running_gamepad_hogs,
    shutdown_steam,
)
from .telemetry import battery_state, compass_label, fmt_clock
from .ui_menu import MenuOverlay
from .ui_theme import AMB, BLU, G0, G1, G2, GRN, MUT, RED, RED_HI, TXT, S, TouchButton

CANVAS_W = 1030
CANVAS_H = 600
_CARD_W = 568  # ancho útil de la tarjeta de conexión (616 de C2 menos sus márgenes)
_CHECK_ROW = 26  # alto de cada fila del checklist

_HUD = "hud"
_DET = "det"  # cajas de la detección de fauna: etiqueta propia, no se borran con el HUD
DET_HOLD_S = 0.5  # las cajas se mantienen tras la última detección (a 12 Hz no parpadean)
DET_NOTICE_S = 4.0  # cuánto se avisa de «detección no disponible»
_LINK_STAGES = ("connecting", "init", "engaging", "live")
_DPAD_EVENTS = (
    (XINPUT_DPAD_UP, "up"),
    (XINPUT_DPAD_DOWN, "down"),
    (XINPUT_DPAD_LEFT, "left"),
    (XINPUT_DPAD_RIGHT, "right"),
)
# Etapas del banner mientras el controlador conecta (BLE → Wi-Fi → UDP), antes de haber sesión.
_FLOW_STAGES = (
    "ble_scan",
    "ble_connect",
    "ble_pair",
    "ble_retry",
    "ble_button",
    "ble_approved",
    "ble_creds",
    "ble_done",
    "wifi",
    "connecting",
    "retry",
)
# Subtítulo del chip de enlace en cada etapa (el texto largo va en el panel de conexión).
_CHIP_STAGE_TEXT = {
    "ble_scan": "Buscando por Bluetooth",
    "ble_connect": "Conectando Bluetooth",
    "ble_pair": "Emparejando",
    "ble_retry": "Reintentando Bluetooth",
    "ble_button": "En el Neo, ahora",
    "ble_approved": "Emparejado",
    "ble_creds": "Leyendo su Wi-Fi",
    "ble_done": "Bluetooth listo",
    "wifi": "Entrando en su Wi-Fi",
    "connecting": "Abriendo el enlace",
    "retry": "Reintentando",
}
_UI_ONLY_KEYS = ("hud", "video_fill", "fast_render", "detect")

_COLD_RECOVERY_STEPS = (  # cada paso cabe en una línea del panel; solo nombra botones que están en él
    ("1. Con el Neo encendido, abre DJI Fly hasta ver imagen", "info"),
    ("2. Sal de DJI Fly", "info"),
    ("3. Apaga Wi-Fi y Bluetooth del móvil", "info"),
    ("4. Pulsa REINTENTAR BLUETOOTH", "warn"),
    ("5. Si lo pide, mantén el botón del Neo 2-3 s", "info"),
)

_log = logging.getLogger("ally_neo.ui")


def report_tk_error(exc_type, exc, tb) -> None:
    """Tk escribe los fallos de sus callbacks en stderr, que el .exe sin consola pierde: al log."""
    _log.error("[ui] fallo en un callback de Tk", exc_info=(exc_type, exc, tb))


def _gimbal_title(deg: float) -> str:
    return f"GIMBAL {deg:+.0f}°".replace("-", "−")


def _fauna_reason(reason: str) -> str:
    """Motivo corto para el chip FAUNA."""
    low = reason.lower()
    if "modelo" in low:
        return "SIN MODELO"
    if "directml" in low or "dml" in low or "gpu" in low:
        return "SIN GPU"
    return "ERROR ONNX"


def _fmt_setting(key: str, value) -> str:
    if isinstance(value, bool):
        return "sí" if value else "no"
    if key in ("gain", "expo", "deadzone"):
        return f"{float(value) * 100:.0f} %"
    if key.startswith("geofence_"):
        return f"{float(value):.0f} m"
    if key == "batt_land_soc":
        return f"{int(value)} %"
    return str(value)


VIDEO_MAX_UPSCALE = 2.0  # más allá no hay detalle que ganar y el frame pesa demasiado


def sticks_view(snap, pad, keys, mute: bool = False):
    """Qué pinta el bloque MANDO: (lx, ly, rx, ry), (título, color) y (detalle, color).

    Con SEGURO o a la espera de neutro el dron recibe neutro: se pintan los sticks físicos
    y se dice por qué no se envían, para que unos pads quietos no parezcan un mando roto."""
    phys = (pad.lx, pad.ly, pad.rx, pad.ry) if pad is not None else tuple(keys[:4])
    if mute:
        return phys, ("MANDO MUDO", AMB), ("mira MENÚ → MANDO", AMB)
    head = ("MANDO", MUT) if pad is not None else ("SIN MANDO", AMB)
    if snap is not None and snap.stage in _LINK_STAGES:
        if snap.dry:
            return phys, head, ("SEGURO · sin envío", th.BLU_TXT)
        if getattr(snap, "awaiting_neutral", False):
            return phys, head, ("centra los sticks", AMB)
        if snap.last_sticks:
            roll, pitch, throttle, yaw = snap.last_sticks
            sent = tuple((v - 1024) / 660 for v in (yaw, throttle, roll, pitch))
            return sent, head, ("sticks al dron", MUT)
    return phys, head, ("sticks del mando" if pad is not None else "teclado", MUT)


def video_target_size(w: int, h: int, cw: int, ch: int, fill: bool) -> tuple[int, int] | None:
    """Tamaño al que el decodificador entrega un frame w×h para un canvas cw×ch (None = tal cual).

    Una sola pasada de swscale, también al ampliar: en pantallas HiDPI el canvas supera los
    1920 px, y reescalar otra vez con PIL en el hilo de Tk emborrona y frena la interfaz."""
    if w <= 0 or h <= 0 or cw <= 0 or ch <= 0:
        return None
    scale = min(VIDEO_MAX_UPSCALE, max(cw / w, ch / h) if fill else min(cw / w, ch / h))
    tw, th_ = max(1, round(w * scale)), max(1, round(h * scale))
    if abs(tw - w) <= 2 and abs(th_ - h) <= 2:
        return None
    return tw, th_


def needs_resize(w: int, h: int, cw: int, ch: int, fill: bool) -> bool:
    """False si el frame ya tiene el tamaño de pantalla para este canvas y modo
    (±2 px de redondeo); True para reducir o ampliar (repintados, fuente pequeña)."""
    scale = max(cw / w, ch / h) if fill else min(cw / w, ch / h)
    return abs(w * scale - w) > 2 or abs(h * scale - h) > 2


def video_rect(w: int, h: int, cw: int, ch: int, fill: bool) -> tuple[float, float, float] | None:
    """(escala, x0, y0) con que un frame w×h queda pintado en el canvas (centrado; con fill se recorta)."""
    if w <= 0 or h <= 0 or cw <= 0 or ch <= 0:
        return None
    s = max(cw / w, ch / h) if fill else min(cw / w, ch / h)
    return s, cw / 2 - w * s / 2, ch / 2 - h * s / 2


def boxes_to_canvas(boxes, w: int, h: int, cw: int, ch: int, fill: bool) -> list[tuple[float, ...]]:
    """Cajas en píxeles del frame w×h -> coordenadas del canvas."""
    r = video_rect(w, h, cw, ch, fill)
    if r is None:
        return []
    s, ox, oy = r
    return [(ox + x1 * s, oy + y1 * s, ox + x2 * s, oy + y2 * s, c) for x1, y1, x2, y2, c in boxes]


def hold_detections(prev: tuple[list, float], boxes: list, ts: float, now: float, hold: float = DET_HOLD_S):
    """(estado, cajas a pintar): conserva la última lista no vacía `hold` s desde que se detectó."""
    if boxes and ts > prev[1]:
        prev = (boxes, ts)
    return prev, (prev[0] if prev[0] and now - prev[1] <= hold else [])


FC_LANDING_MODES = ("AutoLanding", "AttiLanding", "FORCE_LANDING")
PILOT_DESCENT_GRACE_S = 5.0  # tras ATERRIZAR/RTH del piloto, el modo del FC no repite el aviso
DESCENT_TIMEOUT_SHOW_S = 10.0


def warning_message(snap, batt_land_soc: int) -> tuple[str, str, bool]:
    """Aviso central del HUD por prioridad: (texto, color, ¿enlace perdido?). Texto vacío = nada."""
    if snap is None:
        return "", RED_HI, False
    soc = snap.batt.get("soc", 100) if snap.batt else 100
    flying = bool(snap.osd and snap.osd.get("motor_on"))
    sats = int(snap.osd.get("sats", 0)) if snap.osd else None
    lost = snap.stage == "live" and (snap.link_age_s or 0) > 4
    if not lost and snap.osd and snap.osd.get("start_fail_reason"):  # sin enlace es un dato viejo
        return f"PREVUELO: {snap.osd.get('start_fail_text', snap.osd['start_fail_reason'])}", RED_HI, False
    if snap.landing_active:
        if getattr(snap, "awaiting_neutral", False):  # gate cerrado: el gas cuenta como 0
            return "ATERRIZANDO — centra sticks 0,25 s; después, gas arriba cancela", AMB, False
        return "ATERRIZANDO — throttle arriba para cancelar", AMB, False
    if lost:  # la acción del Neo al perder el enlace no está verificada (TEL-E1)
        msg = f"ENLACE PERDIDO · sin datos {snap.link_age_s:.0f} s — el dron aplicará su propia acción"
        return msg + " (sin verificar)", RED_HI, True
    mode = snap.osd.get("flyc_state_name") if snap.osd else None
    asked = snap.pilot_descent_age_s is not None and snap.pilot_descent_age_s < PILOT_DESCENT_GRACE_S
    if mode in FC_LANDING_MODES and not asked:  # neutro: también lo provocan los botones propios
        return f"DRON ATERRIZANDO (modo {mode})", AMB, False
    if mode == "GoHome" and not asked:
        return "DRON VOLVIENDO A CASA", AMB, False
    timeout = snap.descent_timeout_age_s
    if flying and timeout is not None and timeout < DESCENT_TIMEOUT_SHOW_S:
        return "DESCENSO SIN TERMINAR — motores en marcha: baja con el stick", AMB, False
    if getattr(snap, "awaiting_neutral", False) and not snap.dry:
        culprit = getattr(snap, "neutral_culprit", "")
        if culprit:
            return f"{culprit.upper()} — 0,25 s en neutro para activar los controles", AMB, False
        return "CENTRA STICKS Y SUELTA BOTONES — 0,25 s para activar los controles", AMB, False
    if snap.batt and soc <= batt_land_soc + 5:
        return f"BATERÍA BAJA {soc}% — {'aterriza' if flying else 'carga antes de volar'}", RED_HI, False
    if flying and snap.batt and soc <= batt_land_soc + 15:
        return f"BATERÍA {soc}% — ve pensando en volver", AMB, False
    if flying and sats is not None and sats < 6:
        return f"GPS DÉBIL · {sats} sat — sin posición fija, RTH puede fallar", AMB, False
    if snap.stage == "live" and not snap.dry and not snap.pad_connected:
        return "SIN MANDO — sticks a neutro (teclado activo)", AMB, False
    if snap.dry and flying:
        return "SEGURO ACTIVO CON MOTORES EN MARCHA — pulsa ATERRIZAR", AMB, False
    return "", RED_HI, False


def _pad_diagnostics(win) -> str:
    """Mando para el diagnóstico: ranura leída, otras ranuras, quién lo retiene y el lector HID."""
    pad = getattr(win, "_pad", None)
    if pad is None:
        parts = ["no detectado"]
    else:
        slot = getattr(pad, "slot", None)
        parts = ["conectado" + (f" (ranura XInput {slot})" if slot is not None else "")]
    others = getattr(win, "_pad_others", None)
    if others:
        parts.append("otras ranuras: " + ", ".join(str(slot) for slot in others))
    hogs = getattr(win, "_pad_hogs", None)
    if hogs:
        parts.append("lo retiene: " + ", ".join(hogs))
    hid = getattr(win, "_legion_hid", None)
    if hid is not None:
        parts.append(f"HID Legion: {hid.status()}")
    return " · ".join(parts)


def render_log_line(ms: float, fps: float, src: tuple[int, int], dst: tuple[int, int], *, fast: bool) -> str:
    """Línea periódica del registro: coste de pintar y, si toca, por qué la imagen se ve peor."""
    line = f"render vídeo {ms:.1f} ms/frame · {fps:.0f} fps · {src[0]}x{src[1]} → {dst[0]}x{dst[1]}"
    return line + " · render rápido activado (se ve pixelado)" if fast else line


class RenderMeter:
    """Media exponencial del tiempo de render (ms), sin los primeros frames
    (importar ImageTk y crear la primera imagen Tk cuesta ~100 ms en la Legion)."""

    def __init__(self, alpha: float = 0.1, warmup: int = 10):
        self.alpha = alpha
        self.warmup = warmup
        self.n = 0
        self.value: float | None = None

    def add(self, ms: float) -> None:
        self.n += 1
        if self.n <= self.warmup:
            return
        self.value = ms if self.value is None else self.value + self.alpha * (ms - self.value)


class VideoWindow:
    """HUD táctil y de mando para la Legion Go; todo Tk en el hilo principal."""

    def __init__(
        self,
        *,
        title: str = f"{brand.APP_NAME} — DJI Neo",
        initial_ssid: str = "",
        initial_psk: str = "",
        initial_dry: bool = False,
        on_connect_ble: Callable[[], None] | None = None,
        on_connect_wifi: Callable[[str, str], None] | None = None,
        on_connect_udp: Callable[[], None] | None = None,
        on_disconnect: Callable[[], None] | None = None,
        on_takeoff: Callable[[], bool | None] | None = None,
        on_land: Callable[[], None] | None = None,
        on_force_land: Callable[[], None] | None = None,
        on_keyframe: Callable[[], None] | None = None,
        on_toggle_dry: Callable[[bool], None] | None = None,
        on_toggle_sport: Callable[[], None] | None = None,
        on_toggle_record: Callable[[bool], None] | None = None,
        on_set_gain: Callable[[float], None] | None = None,
        on_go_home: Callable[[], None] | None = None,
        on_gimbal_abs: Callable[[float], None] | None = None,
        on_toggle_csv: Callable[[bool], None] | None = None,
        on_settings_changed: Callable[[dict], None] | None = None,
        on_media_download: Callable[[], None] | None = None,
        initial_settings: dict | None = None,
        on_close: Callable[[], None] | None = None,
        snapshot_provider: Callable[[], SessionSnapshot | None] | None = None,
        auto_action: Callable[[], None] | None = None,
        log_buffer: LogBuffer | None = None,
        gamepad=None,
    ):
        self._on_connect_ble = on_connect_ble
        self._on_connect_wifi = on_connect_wifi
        self._on_connect_udp = on_connect_udp
        self._on_disconnect = on_disconnect
        self._on_takeoff = on_takeoff
        self._on_land = on_land
        self._on_force_land = on_force_land
        self._on_keyframe = on_keyframe
        self._on_toggle_dry = on_toggle_dry
        self._on_toggle_sport = on_toggle_sport
        self._on_toggle_record = on_toggle_record
        self._on_set_gain = on_set_gain
        self._on_go_home = on_go_home
        self._on_gimbal_abs = on_gimbal_abs
        self._on_toggle_csv = on_toggle_csv
        self._on_settings_changed = on_settings_changed
        self._on_media_download = on_media_download
        self._on_close = on_close
        self._snapshot_provider = snapshot_provider
        self._auto_action = auto_action
        self._gamepad = gamepad  # AllySticks (read_full / rumble / index) o None
        self.log_buffer = log_buffer

        self.settings = dict(DEFAULTS)
        self.settings.update({k: v for k, v in (initial_settings or {}).items() if k in DEFAULTS})

        self._lock = threading.Lock()
        self._pending_frame: tuple[bytes, int, int] | None = None
        self._last_rgb: tuple[bytes, int, int] | None = None
        self._pending_creds: tuple[str, str] | None = None
        self._banner_stage = "idle"
        self._banner_text = "Enciende el Neo y pulsa CONECTAR"
        self._held_keys: set[str] = set()
        self._action_keys: set[str] = set()  # pulsadas: el autorepeat de Windows no repite la acción
        self._f_hold_job = None
        self._f_hold_t0 = 0.0
        self._f_fired = False

        self._image = None
        self._img_item = None
        self._video_res = (0, 0)
        self._last_frame_ts = 0.0
        self._frames_total = 0
        self._fps_counter = 0
        self._fps_t0 = time.monotonic()
        self.fps = 0.0
        self._closed = False
        self._next_tick_error_log = 0.0
        self._fullscreen = False
        self._hud_next = 0.0
        self._hud_key: tuple | None = None
        self._det_held: tuple[list, float] = ([], 0.0)
        self._det_items: list[tuple[int, int, int]] = []  # (caja, fondo de etiqueta, etiqueta) reutilizados
        self._det_shown = 0  # cuántas de _det_items están visibles
        self._warn_shown: tuple[str, str] | None = None
        self._encounter_saved: dict[int, int] = {}
        self._det_chip: tuple[int, int] | None = None
        self._det_unavail: float | None = None
        self._dry = bool(initial_dry)
        self._snap: SessionSnapshot | None = None
        self._last_banner = ("", "")
        self._toast_text = ""
        self._toast_color = TXT
        self._toast_until = 0.0
        self._rec_since: float | None = None
        self._was_recording = False
        self._menu_visible = False
        self._sightings_open = False
        self._mark_last = 0.0
        self._mark_lockout_until = 0.0
        self.dpad_provider = None
        self._confirm_frame: th.Card | None = None
        self._cp_mode = ""
        self._pad = None
        self._pad_seen: bool | None = None
        self._pad_slot: int | None = None
        self._pad_buttons = 0
        self._pad_next = 0.0
        self._pad_hogs: list[str] = []  # programas que se quedan el mando (Steam); lo rellena un hilo
        self._pad_hogs_shown: list[str] = []
        self._warns = 0
        self._errs = 0
        self._errs_seen = 0
        self._count_seq = 0
        self._count_next = 0.0
        # Coste real de pintar vídeo en la Legion (no medible offline): EMA en ms.
        self.render_ms = RenderMeter()
        self._canvas_wh = (CANVAS_W, CANVAS_H)
        self._video_src_res: tuple[int, int] | None = None
        # Foto a resolución nativa (lo pone AppController con la sesión viva).
        self.full_frame_provider: Callable[[], tuple[bytes, int, int] | None] | None = None
        # Como full_frame_provider, pero solo entrega frames nuevos: lo lee el detector (detect.py).
        self.detect_frame_provider: Callable[[], tuple[bytes, int, int] | None] | None = None
        # Detección de fauna (DetectionService); la UI solo lee latest() desde _tick.
        self.detection = None
        self._render_log_next = 0.0
        self._gimbal_target = -15.0
        self._gimbal_drawn: tuple | None = None
        self._gimbal_dragging = False
        self._batt_drawn: tuple | None = None
        self._sticks_drawn: tuple | None = None
        self._pad_mute = False
        self._pad_watch = legion_hid.MuteWatch()
        self._pad_moved_logged: set[str] = set()
        self._dry_hint_since: float | None = None
        self._pad_others: list | None = None
        self._pad_other_warned = False
        self._dry_hint_next = 0.0
        # Solo diagnóstico (nunca entrada de vuelo); fuera de Windows no arranca nada.
        self._legion_hid = legion_hid.LegionHid() if gamepad is not None else None

        th.enable_dpi_awareness()  # antes de la primera ventana
        self.root = tk.Tk()
        th.init_scale(self.root)
        self.root.report_callback_exception = report_tk_error
        self.root.title(title)
        if sys.platform == "win32":
            try:  # icono de barra de tareas/ventana (el .ico va junto al módulo, también en el build)
                self.root.iconbitmap(default=str(Path(__file__).with_name("ally-neo.ico")))
            except tk.TclError:
                pass
        th.init_fonts(self.root)
        self._warn_font = tkfont.Font(
            root=self.root, font=th.head(13)
        )  # tras init_fonts: si no, mide otra familia
        self.root.configure(bg=G0)
        sw, sh = self.root.winfo_screenwidth(), self.root.winfo_screenheight()
        # Más estrecha que 1280, VUELO, SEGURIDAD y CÁMARA recortan controles (la Legion es 1280x800).
        self.root.minsize(min(S(1280), sw), min(S(720), sh - S(60)))
        if sw < S(1280) or sh < S(720):
            _log.warning(
                "[ui] pantalla de %dx%d, menor que 1280x720: algún control del menú puede verse recortado "
                "(baja la escala de Windows si puedes)",
                sw,
                sh,
            )
        self.ssid_var = tk.StringVar(value=initial_ssid)
        self.psk_var = tk.StringVar(value=initial_psk)

        self._build_ui()
        self.root.geometry(f"{min(S(1280), sw)}x{min(S(800), sh - S(60))}")
        self.root.bind("<Configure>", self._on_root_configure)
        self.root.update_idletasks()
        self._relayout()
        if sys.platform == "win32":
            self.set_fullscreen(True)  # la Legion es una consola: nada de barra de título ni de tareas
            self._bring_to_front()
        th.disable_press_and_hold(self.root)
        self.root.bind("<KeyPress>", self._on_key_press)
        self.root.bind("<KeyRelease>", self._on_key_release)
        self.root.bind("<FocusOut>", self._on_focus_out)
        self.root.bind("<F1>", lambda _e: self._key_action(lambda: self.open_menu("registro")))
        self.root.bind("<F2>", lambda _e: self._key_action(self.toggle_menu))
        self.root.bind("<F6>", lambda _e: self._key_action(self.toggle_detection))
        self.root.bind("<F11>", lambda _e: self._key_action(self.toggle_fullscreen))
        self.root.protocol("WM_DELETE_WINDOW", self.request_exit)
        _log.info(
            "[ui] ventana %s lista (%s) · pantalla %dx%d · escala %.2f",
            brand.APP_NAME,
            platform.platform(terse=True),
            sw,
            sh,
            th.SCALE,
        )

        if self._gamepad is not None and sys.platform == "win32":
            threading.Thread(target=self._watch_pad_hogs, name="pad-hogs", daemon=True).start()
        if self._auto_action is not None:
            self.root.after(150, self._auto_action)
        self.root.after(16, self._tick)

    # ==================================================================
    # Construcción
    # ==================================================================
    def _build_ui(self) -> None:
        root = self.root
        self._relayout_job = None
        self._layout = None
        self._build_topbar()
        self._build_left_rail()
        self._center = tk.Frame(root, bg="black")
        self.canvas = tk.Canvas(
            self._center, width=CANVAS_W, height=CANVAS_H, bg="black", highlightthickness=0, takefocus=1
        )
        self.canvas.place(relx=0, rely=0, relwidth=1, relheight=1)
        th.disable_press_and_hold(self.canvas)
        self._video_fauna_chip = ui_parts.FaunaChip(self.canvas, width=230, height=48)
        self._video_fauna_chip.place(x=S(16), y=S(52))
        self._video_fauna_chip.bind("<Button-1>", lambda _e: self._on_fauna())
        self._alert_zone = tk.Frame(root, bg=G0)
        self.alert_strip = ui_alerts.AlertStrip(self._alert_zone, on_mark=self.mark)
        self.alert_strip.pack(fill="both", expand=True)
        self.alert_strip.set_mark_enabled(True)
        self._sightings_panel = tk.Frame(root, bg=G0)
        self._sightings_panel.pack_propagate(False)
        self._sightings_dock = ui_sightings.SightingsDock(
            self._sightings_panel,
            on_back=self.close_sightings,
            on_error=lambda message: self.toast(message, RED_HI),
        )
        self._sightings_dock.pack(fill="both", expand=True)
        self._build_right_rail()
        self._build_telemetry()
        self._build_connect_panel()
        self.menu = MenuOverlay(self.root, self)

    def _panel_state(self) -> str:
        if self._menu_visible:
            return "menu"
        if self._sightings_open:
            return "sightings"
        return "none"

    def _on_root_configure(self, event) -> None:
        if event.widget is not self.root:
            return  # los Configure de hijos también llegan a la raíz por los bindtags
        if self._relayout_job is not None:
            try:
                self.root.after_cancel(self._relayout_job)
            except tk.TclError:
                pass
        self._relayout_job = self.root.after(60, self._relayout)

    def _relayout(self) -> None:
        self._relayout_job = None
        try:
            w = self.root.winfo_width()
            h = self.root.winfo_height()
            if w < 200 or h < 200:
                return
            layout = ui_layout.compute_layout(w, h, self._panel_state(), th.SCALE)
            ui_chrome.apply_layout(self, layout)
            ui_chrome.build_topbar(self, layout)
            ui_chrome.build_telemetry(self, layout)
            if self._sightings_open and not self._menu_visible and layout.panel_rect is not None:
                x, y, width, height = layout.panel_rect
                self._sightings_panel.place(x=x, y=y, width=width, height=height)
            else:
                self._sightings_panel.place_forget()
            if self._menu_visible and layout.panel_rect is not None:
                x, y, width, height = layout.panel_rect
                self.menu.place(x=x, y=y, width=width, height=height)
                self.menu.lift()
            else:
                self.menu.place_forget()
            self._layout = layout
        except Exception as exc:
            self.ui_log(f"layout: {exc}", logging.ERROR)

    # ---- barra superior ----
    def _build_topbar(self) -> None:
        bar = tk.Frame(self.root, bg=G0, height=S(62))
        self._topbar = bar
        bar.pack_propagate(False)

        self._menu_btn = TouchButton(bar, "MENÚ", self.toggle_menu, key="M", width=92, height=40, size=11)
        self._log_btn = TouchButton(
            bar, "REGISTRO", lambda: self.open_menu("registro"), key="F1", width=136, height=40, size=11
        )
        self._batt_cv = tk.Canvas(bar, width=S(128), height=S(40), bg=G0, highlightthickness=0)

        self._mark = tk.Frame(bar, bg=G0)
        self._logo = brand.logo_photo(self._mark, S(28))
        tk.Label(self._mark, image=self._logo, bg=G0).pack(side="left")
        name = tk.Frame(self._mark, bg=G0)
        name.pack(side="left", padx=(S(8), 0))
        tk.Label(name, text=brand.APP_NAME, font=th.head(12), fg=TXT, bg=G0).pack(anchor="w")
        self._brand_sub = tk.Label(name, text="DJI NEO", font=th.mono(10), fg=MUT, bg=G0)
        self._brand_sub.pack(anchor="w")

        # Enlace en dos líneas: título en chip y detalle debajo; tocar abre CONEXIÓN.
        self._link_chip = th.Badge(bar, height=24, radius=5, padx=8, bg=G0)
        self._link_chip.configure(cursor="hand2")
        self._link_chip.bind("<ButtonRelease-1>", lambda _e: self.open_menu("conexion"))
        self._link_sub = tk.Label(bar, font=th.mono(10), fg=MUT, bg=G0, anchor="w")
        self._link_sub.configure(cursor="hand2")
        self._link_sub.bind("<ButtonRelease-1>", lambda _e: self.open_menu("conexion"))

        self._flight_chip = th.Badge(bar, radius=5, padx=8, bg=G0, mono_text=True)
        self._chips: dict[str, th.Badge] = {}
        for key in ("safe", "mode", "gps"):
            self._chips[key] = th.Badge(bar, radius=5, padx=8, bg=G0)
        self._bar_fold = frozenset()
        self._bar_cells: dict = {}

    # ---- raíl izquierdo: vuelo ----
    def _build_left_rail(self) -> None:
        rail = tk.Frame(self.root, bg=G0, width=S(136))
        self._left_rail = rail
        rail.pack_propagate(False)
        tk.Frame(rail, bg=G2, width=1).pack(side="right", fill="y")  # filete contra el vídeo

        def no_fly() -> None:
            self.toast("Dron no listo: revisa la conexión, quita SEGURO y centra los sticks", AMB)

        def no_land() -> None:  # ATERRIZAR y FORZAR no piden sticks centrados
            self.toast("Sin enlace con el dron, o en SEGURO con los motores parados", AMB)

        tk.Label(rail, text="VUELO", font=th.head(10), fg=MUT, bg=G0, anchor="w").pack(
            fill="x", padx=(S(12), S(10)), pady=(S(10), 0)
        )
        flight = {"mono_sub": True, "size": 13}
        self._btn_safe = ui_parts.ArmToggle(rail, self.request_dry, height=80)
        self._btn_safe.pack(fill="x", padx=S(10), pady=(S(8), 0))
        self._btn_takeoff = ui_parts.FlightButton(
            rail,
            "DESPEGAR",
            "Y · T",
            command=self.takeoff,
            icon="up",
            kind="primary",
            height=88,
            on_disabled=no_fly,
            **flight,
        )
        self._btn_takeoff.pack(fill="x", padx=S(10), pady=(S(8), 0))
        self._btn_rth = ui_parts.FlightButton(
            rail,
            "VOLVER A CASA",
            "RTH",
            command=self.go_home,
            icon="rth",
            height=72,
            on_disabled=no_fly,
            **flight,
        )
        self._btn_rth.pack(fill="x", padx=S(10), pady=(S(8), 0))
        tk.Frame(rail, bg=G0).pack(fill="both", expand=True)  # hueco flexible
        self._btn_force = ui_parts.FlightButton(
            rail,
            "ATERRIZAR\nYA",  # aterrizaje forzado (0x1F + 0x1E), no corte de motores
            "MANTENER 1 s",
            command=lambda: self.force_land("pantalla"),
            kind="alarm",
            hold_ms=1000,
            height=76,
            on_disabled=no_land,
            on_hold_cancel=lambda: self.toast("Mantén ATERRIZAR YA pulsado 1 s · no probado en vuelo", AMB),
            **flight,
        )
        self._btn_force.pack(side="bottom", fill="x", padx=S(10), pady=(0, S(12)))
        self._btn_land = ui_parts.FlightButton(
            rail,
            "ATERRIZAR",
            "B · L",
            command=self.land,
            icon="down",
            height=88,
            on_disabled=no_land,
            **flight,
        )
        self._btn_land.pack(side="bottom", fill="x", padx=S(10), pady=(0, S(8)))

    # ---- raíl derecho: cámara ----
    def _build_right_rail(self) -> None:
        rail = tk.Frame(self.root, bg=G0, width=S(118))
        self._right_rail = rail
        rail.pack_propagate(False)
        tk.Frame(rail, bg=G2, width=1).pack(side="left", fill="y")  # filete contra el vídeo
        tk.Label(rail, text="CÁMARA", font=th.head(10), fg=MUT, bg=G0, anchor="w").pack(
            fill="x", padx=(S(12), S(10)), pady=(S(10), 0)
        )
        self._fauna_chip = ui_parts.FaunaChip(rail, width=140, height=80)
        self._fauna_chip.pack(fill="x", padx=(S(10), S(6)), pady=(S(8), 0))
        self._fauna_chip.bind("<Button-1>", lambda _e: self._on_fauna())
        self._thr_stepper = ui_parts.ThresholdStepper(
            rail,
            value=round(float(self.settings["detect_conf"]) * 100),
            on_change=self._set_threshold,
            lo=5,
            hi=95,
            step=5,
            width=140,
            height=64,
        )
        self._thr_stepper.pack(fill="x", padx=(S(10), S(6)), pady=(S(8), 0))
        self._btn_sightings = ui_parts.FlightButton(
            rail,
            "AVISTAMIENTOS",
            command=self.open_sightings,
            height=64,
            size=11,
        )
        self._btn_sightings.pack(fill="x", padx=(S(10), S(6)), pady=(S(8), 0))
        self._btn_photo = ui_parts.FlightButton(
            rail,
            "FOTO",
            "A · P",
            command=lambda: self.take_photo("pantalla"),
            icon="camera",
            mono_sub=True,
            height=56,
            size=13,
        )
        self._btn_photo.pack(fill="x", padx=(S(10), S(6)), pady=(S(8), 0))
        self._btn_rec = ui_parts.FlightButton(
            rail,
            "REC",
            "X · R",
            command=lambda: self.toggle_record("pantalla"),
            icon="dot",
            icon_color=RED,
            mono_sub=True,
            height=56,
            size=13,
        )
        self._btn_rec.pack(fill="x", padx=(S(10), S(6)), pady=(S(8), 0))
        self._gimbal_lbl = tk.Label(
            rail, text=_gimbal_title(self._gimbal_target), font=th.head(10), fg=MUT, bg=G0, anchor="w"
        )
        self._gimbal_lbl.pack(fill="x", padx=(S(12), S(10)), pady=(S(10), 0))
        box = th.Card(rail, bg=G0, fill=G1, radius=8, padx=6, pady=8, expand=True)
        box.pack(fill="both", expand=True, padx=(S(10), S(6)), pady=(S(6), S(12)))
        self._gimbal_box = box
        row = tk.Frame(box.inner, bg=G1)
        row.pack(fill="both", expand=True)
        self._gimbal_cv = tk.Canvas(
            row, width=S(84), height=S(100), bg=G1, highlightthickness=0, cursor="hand2"
        )
        self._gimbal_cv.pack(side="left", fill="both", expand=True)
        th.disable_press_and_hold(self._gimbal_cv)
        self._gimbal_cv.bind("<ButtonPress-1>", self._gimbal_press)
        self._gimbal_cv.bind("<B1-Motion>", self._gimbal_drag)
        self._gimbal_cv.bind("<ButtonRelease-1>", self._gimbal_release)
        self._gimbal_cv.bind("<Configure>", lambda _e: self._draw_gimbal(force=True))
        # Presets en columna junto al deslizador: apilados debajo no cabían y el segundo se cortaba.
        presets = tk.Frame(row, bg=G1)
        presets.pack(side="right", fill="y", padx=(S(6), 0))
        self._gimbal_presets: list[th.TouchButton] = []
        for i, (text, deg) in enumerate((("0°", 0.0), ("−90°", -90.0))):
            b = th.TouchButton(
                presets,
                text,
                lambda d=deg, t=text: self._gimbal_set(d, f"botón {t}"),
                width=48,
                height=48,
                size=12,
                bg=G1,
            )
            b.pack(fill="x", pady=(0, S(6)) if i == 0 else 0)
            self._gimbal_presets.append(b)
        self._rail_short = False
        rail.bind("<Configure>", self._fit_right_rail)
        # MEDIOS oculto: el Neo 1 rechaza 0x00/0x26; falta una captura real de DJI Fly.

    def _fit_right_rail(self, event) -> None:
        """En ventanas bajas (1152x648) se aprieta la cámara para que el gimbal no se corte."""
        short = event.height < S(520)
        if short == self._rail_short:
            return
        self._rail_short = short
        gap = S(4 if short else 8)
        self._fauna_chip.configure(height=S(64 if short else 80))
        self._fauna_chip.pack_configure(pady=(gap, 0))
        self._thr_stepper.configure(height=S(56 if short else 64))
        self._thr_stepper.pack_configure(pady=(gap, 0))
        for widget, tall, low in (
            (self._btn_sightings, 64, 56),
            (self._btn_photo, 56, 48),
            (self._btn_rec, 56, 48),
        ):
            widget.configure(height=S(low if short else tall))
            widget.pack_configure(pady=(gap, 0))

    # ---- franja inferior de telemetría ----
    def _build_telemetry(self) -> None:
        strip = tk.Frame(self.root, bg=G0, height=S(80))
        self._tele_strip = strip
        strip.pack_propagate(False)
        self._tele_top = tk.Frame(strip, bg=G2, height=1)
        self._tele_cells: dict[str, tk.Frame] = {}
        self._tele_labels: dict[str, tk.Label] = {}
        self._tele: dict[str, tuple[tk.Label, tk.Label]] = {}
        self._tele_seps: list[tk.Frame] = []
        spec = (
            ("alt", "ALTITUD", "m"),
            ("spd", "VELOCIDAD", "km/h"),
            ("vs", "VERTICAL", "m/s"),
            ("dist", "DISTANCIA", "m"),
            ("hdg", "RUMBO", ""),
            ("gps", "GPS", "sat"),
        )
        for key, label, unit in spec:
            cell = tk.Frame(strip, bg=G0)
            box = tk.Frame(cell, bg=G0)
            box.pack(anchor="w", padx=S(14), expand=True)  # centrado en vertical
            lbl = tk.Label(box, text=label, font=th.ui(11, "bold"), fg=MUT, bg=G0)
            lbl.pack(anchor="w")
            row = tk.Frame(box, bg=G0)
            row.pack(anchor="w")
            val = tk.Label(row, text="—", font=th.head(24), fg=MUT, bg=G0)
            val.pack(side="left")
            unit_lbl = tk.Label(row, text=unit, font=th.mono(11), fg=MUT, bg=G0)
            unit_lbl.pack(side="left", anchor="s", padx=(S(3), 0), pady=(0, S(4)))
            self._tele_cells[key] = cell
            self._tele_labels[key] = lbl
            self._tele[key] = (val, unit_lbl)
        for _ in range(len(spec) + 1):
            self._tele_seps.append(tk.Frame(strip, bg=G2, width=1))
        pad = tk.Frame(strip, bg=G0)
        self._tele_pad = pad
        # El lienzo va primero y a la derecha: si falta ancho se recorta el texto, nunca un stick.
        self._sticks_cv = tk.Canvas(pad, width=S(142), height=S(64), bg=G0, highlightthickness=0)
        self._sticks_cv.pack(side="right", padx=(S(10), S(8)))
        info = tk.Frame(pad, bg=G0)
        info.pack(side="left", padx=(S(12), 0))
        self._pad_lbl = tk.Label(info, text="MANDO", font=th.ui(11, "bold"), fg=MUT, bg=G0, anchor="w")
        self._pad_lbl.pack(anchor="w")
        # Ancho fijo (el del detalle más largo): que los sticks no bailen al cambiar el texto.
        self._pad_src = tk.Label(info, text="", font=th.mono(10), fg=MUT, bg=G0, anchor="w", width=17)
        self._pad_src.pack(anchor="w")
        self._tele_folded = False
        self._tele_cell_w = S(166)

    # ---- panel central sin vídeo: conexión + checklist ----
    def _build_connect_panel(self) -> None:
        sets = {
            "idle": (
                (
                    "CONECTAR",
                    "Automático: Bluetooth + Wi-Fi + datos",
                    self.connect_ble,
                    "primary",
                    "bluetooth",
                ),
                ("AVANZADO", "Wi-Fi manual y solo UDP", lambda: self.open_menu("conexion"), "normal", "wifi"),
            ),
            "connecting": (("CANCELAR", "desconectar", self.disconnect, "normal", ""),),
            "video": (
                (
                    "RECUPERAR VÍDEO",
                    "si no arranca o se congela",
                    lambda: self.request_keyframe("pantalla"),
                    "normal",
                    "",
                ),
                ("DESCONECTAR", "", self.disconnect, "normal", ""),
            ),
            "recovery": (
                ("REINTENTAR BLUETOOTH", "nueva autorización", self.repair_ble, "primary", ""),
                ("DESCONECTAR", "", self.disconnect, "normal", ""),
            ),
        }
        panel = ui_connect.ConnectPanel(self._center, sets)
        self._cp_panel = panel
        self._cp = panel.card
        self._cp_title = panel.title
        self._cp_badge = panel.badge
        self._cp_text = panel.text
        self._cp_stages = panel.stages
        self._cp_list = panel.checklist
        self._cp_stages_drawn = None
        self._cp_list_drawn = None
        self._cp_sets = panel.sets
        self._cp_btns = panel.actions

    # ==================================================================
    # Setters llamados desde otros hilos
    # ==================================================================
    def push_frame(self, rgb24: bytes, w: int, h: int) -> None:
        now = time.monotonic()
        with self._lock:
            self._pending_frame = (rgb24, w, h)
            self._last_rgb = (rgb24, w, h)
            self._last_frame_ts = now
            self._frames_total += 1
            self._fps_counter += 1
            if now - self._fps_t0 >= 0.5:
                self.fps = self._fps_counter / (now - self._fps_t0)
                self._fps_counter = 0
                self._fps_t0 = now

    def video_size_for(self, w: int, h: int) -> tuple[int, int, bool] | None:
        """Llamado desde el hilo de vídeo: tamaño de salida para swscale."""
        self._video_src_res = (w, h)
        target = video_target_size(w, h, *self._canvas_wh, bool(self.settings["video_fill"]))
        return (*target, bool(self.settings["fast_render"])) if target else None

    def set_banner(self, stage: str, text: str) -> None:
        with self._lock:
            self._banner_stage = stage
            self._banner_text = text

    def set_credentials(self, ssid: str, passphrase: str) -> None:
        with self._lock:
            self._pending_creds = (ssid, passphrase)

    def read_keyboard_axes(self) -> tuple[float, float, float, float, float]:
        """Modo 2 por teclado (lx=yaw, ly=throttle, rx=roll, ry=pitch, gimbal)."""
        with self._lock:
            keys = set(self._held_keys)
        lx = (1.0 if "d" in keys else 0.0) - (1.0 if "a" in keys else 0.0)
        ly = (1.0 if "w" in keys else 0.0) - (1.0 if "s" in keys else 0.0)
        rx = (1.0 if "Right" in keys else 0.0) - (1.0 if "Left" in keys else 0.0)
        ry = (1.0 if "Up" in keys else 0.0) - (1.0 if "Down" in keys else 0.0)
        gimbal = (1.0 if "e" in keys else 0.0) - (1.0 if "q" in keys else 0.0)
        return (lx, ly, rx, ry, gimbal)

    # ==================================================================
    # Utilidades de interfaz (también las usa el menú)
    # ==================================================================
    def ui_log(self, msg: str, level: int = logging.INFO) -> None:
        _log.log(level, "[ui] %s", msg)

    def toast(self, text: str, color: str = TXT, seconds: float = 5.0) -> None:
        self._toast_text = text
        self._toast_color = color
        self._toast_until = time.monotonic() + seconds
        self.ui_log(f"aviso: {text}")  # la causa completa queda en REGISTRO
        self._hud_next = 0.0

    def log_counts(self) -> tuple[int, int]:
        return self._warns, self._errs

    def dry_state(self) -> bool:
        snap = self._snap
        return bool(snap.dry) if snap is not None else self._dry

    @staticmethod
    def flight_actions_ready(snap) -> bool:
        return bool(
            snap is not None
            and getattr(snap, "control_ready", False)
            and not getattr(snap, "awaiting_neutral", False)
            and not snap.dry
        )

    @staticmethod
    def land_actions_ready(snap) -> bool:
        """ATERRIZAR y FORZAR no exigen control_ready ni neutral (tras un resync faltan
        modo de enlace y OSD); en SEGURO, solo con OSD positivo de motores en marcha."""
        if snap is None or snap.stage != "live":
            return False
        osd = snap.osd
        return not snap.dry or bool(osd and (osd.get("motor_on") or osd.get("in_air")))

    def _maybe_flying(self) -> bool:
        """En vuelo, o sin OSD tras haber volado (resync en el aire): no cortar el enlace a la ligera."""
        snap = self._snap
        flew = snap is not None and getattr(snap, "flew_this_session", False)
        return self._flying() or bool(flew and snap.osd is None)

    @staticmethod
    def safe_button_look(dry: bool, link_up: bool) -> dict:
        """Botón SEGURO/ARMADO: ámbar solo si los mandos están armados y hay enlace con el dron."""
        if dry:
            return {"text": "SEGURO", "sub": "toca para armar", "selected": True, "kind": "normal"}
        kind = "warn" if link_up else "normal"
        return {"text": "ARMADO", "sub": "mandos activos", "selected": False, "kind": kind}

    def _link_up(self) -> bool:
        snap = self._snap
        return snap is not None and snap.stage in _LINK_STAGES

    def _flying(self) -> bool:
        snap = self._snap
        return bool(snap is not None and snap.osd and (snap.osd.get("motor_on") or snap.osd.get("in_air")))

    @staticmethod
    def user_dir_path() -> Path:
        from .cred import user_dir

        try:
            return user_dir()
        except OSError:
            return Path.home()

    @staticmethod
    def config_dir_path() -> Path:
        from .cred import config_dir

        try:
            return config_dir()
        except OSError:
            return Path.home()

    def _open_path(self, path: Path) -> None:
        try:
            if sys.platform == "win32":
                os.startfile(str(path))  # type: ignore[attr-defined]
            elif sys.platform == "darwin":
                subprocess.Popen(["open", str(path)])
            else:
                subprocess.Popen(["xdg-open", str(path)])
        except Exception as exc:
            self.toast(f"No se pudo abrir {path}: {exc}", RED_HI)

    def confirm(
        self, title: str, text: str, ok_text: str, on_ok: Callable[[], None], *, danger: bool = False
    ):
        """Confirmación medida en `Layout.confirm`: sobre el vídeo, nunca barra/raíles/telemetría."""
        self._close_confirm()
        x, y, width, height = self._layout.confirm
        pad = 26
        inner_w = max(S(200), width - 2 * S(pad))

        def measure_head(value: str, size: int) -> int:
            return tkfont.Font(root=self.root, font=th.head(size)).measure(value)

        def measure_ui(value: str, size: int) -> int:
            return tkfont.Font(root=self.root, font=th.ui(size)).measure(value)

        fit_title = ui_textfit.fit_text(measure_head, title, width=inner_w, sizes=(28, 24, 20), max_lines=1)
        fit_body = ui_textfit.fit_text(measure_ui, text, width=inner_w, sizes=(15, 13), max_lines=3)
        # Radio pequeño: sobre el vídeo, las esquinas de la tarjeta se ven negras.
        f = th.Card(
            self.root, bg="black", outline=RED if danger else G2, radius=6, padx=pad, pady=18, expand=True
        )
        inner = f.inner
        row = tk.Frame(inner, bg=G1)
        row.pack(side="bottom", fill="x", pady=(S(14), 0))
        tk.Label(
            inner,
            text=fit_title.lines[0],
            font=th.head(fit_title.size),
            fg=RED_HI if danger else TXT,
            bg=G1,
            anchor="w",
        ).pack(fill="x")
        tk.Label(
            inner,
            text="\n".join(fit_body.lines),
            font=th.ui(fit_body.size),
            fg=TXT,
            bg=G1,
            anchor="nw",
            justify="left",
        ).pack(fill="both", expand=True, pady=(S(8), 0))

        def ok() -> None:
            self._close_confirm()
            on_ok()

        TouchButton(
            row,
            "CANCELAR",
            self._cancel_confirm,
            sub="Esc",
            kind="ghost",
            width=180,
            height=64,
            size=13,
            bg=G1,
        ).pack(side="left")
        TouchButton(
            row, ok_text, ok, kind="danger" if danger else "primary", width=240, height=64, size=14, bg=G1
        ).pack(side="right", padx=(S(24), 0))
        f.place(x=x, y=y, width=width, height=height)
        f.lift()
        self._confirm_frame = f
        self.ui_log(f"confirmación abierta: {title}")

    def _cancel_confirm(self) -> None:
        if self._confirm_frame is not None:
            self.ui_log("confirmación cancelada")
        self._close_confirm()

    def _close_confirm(self) -> None:
        if self._confirm_frame is not None:
            self._confirm_frame.destroy()
            self._confirm_frame = None

    # ==================================================================
    # Menú
    # ==================================================================
    def open_menu(self, tab: str = "") -> None:
        if not self._menu_visible:
            self._menu_visible = True
            self._sightings_open = False
            if self._cp_mode:  # la tarjeta central quedaría partida bajo la hoja
                self._cp.place_forget()
            self._menu_btn.set_look(selected=True)
            self._relayout()
            self.menu.lift()
            if self._confirm_frame is not None:
                self._confirm_frame.lift()
        self.menu.show(tab or self.menu.current or "conexion")
        if self.menu.current == "registro":
            self._errs_seen = self._errs
        self._hud_next = 0.0

    def close_menu(self) -> None:
        if not self._menu_visible:
            return
        self.menu.place_forget()
        self._menu_visible = False
        self._menu_btn.set_look(selected=False)
        self._relayout()
        self.ui_log("menú cerrado")
        self.canvas.focus_set()
        self._hud_next = 0.0
        with self._lock:
            self._pending_frame = self._last_rgb  # repintar el último fotograma ya

    def toggle_menu(self) -> None:
        if self._menu_visible:
            self.close_menu()
        else:
            self.open_menu()

    # Compatibilidad con la API anterior (F1/F2).
    def toggle_log(self) -> None:
        self.open_menu("registro")

    def toggle_settings(self) -> None:
        self.toggle_menu()

    # ==================================================================
    # Acciones (pantalla, teclado, mando y menú)
    # ==================================================================
    def _reconnect(self, ok_text: str, go: Callable[[], None]) -> None:
        """Conectar corta la sesión: en el aire se confirma (tras perder el enlace puede hacer falta)."""
        if self._maybe_flying():
            self.ui_log(f"{ok_text}: en vuelo, pido confirmación", logging.WARNING)
            self.confirm(
                "¿RECONECTAR EN VUELO?",
                "Se corta la sesión y el dron queda sin mando unos segundos. Aterriza antes si puedes.",
                ok_text,
                go,
                danger=True,
            )
        else:
            go()

    def connect_ble(self) -> None:
        def go() -> None:
            self.ui_log("CONECTAR POR BLUETOOTH")
            self.close_menu()
            if self._on_connect_ble is not None:
                self._on_connect_ble()

        self._reconnect("CONECTAR BLE", go)

    def repair_ble(self) -> None:
        def go() -> None:
            try:
                moved = forget_ble_identity()
            except OSError as exc:
                self.ui_log(f"REEMPAREJAR: no se pudo apartar la identidad BLE: {exc}", logging.ERROR)
                self.toast("No pude olvidar el emparejamiento", RED_HI, 6.0)
                return
            self.ui_log("REEMPAREJAR: identidad BLE " + ("apartada (.old)" if moved else "no existía"))
            self.connect_ble()

        if self._maybe_flying():  # reemparejar corta el enlace: en el aire, se confirma
            self.ui_log("REEMPAREJAR en vuelo: pido confirmación", logging.WARNING)
            self.confirm(
                "¿REEMPAREJAR EN VUELO?",
                "Reemparejar corta el enlace y el dron queda sin mando unos segundos. "
                "Aterriza antes si puedes.",
                "REEMPAREJAR",
                go,
                danger=True,
            )
            return
        self.confirm(
            "¿REEMPAREJAR CON EL NEO?",
            "Cometa olvida su emparejamiento y el Neo pedirá pulsar su botón 2-3 s. "
            "Úsalo si conecta pero no llega vídeo.",
            "REEMPAREJAR",
            go,
        )

    def connect_wifi(self) -> None:
        def go() -> None:
            ssid, psk = self.ssid_var.get().strip(), self.psk_var.get().strip()
            self.ui_log(f"CONECTAR WI-FI + UDP (SSID {ssid or '—'}, clave {'sí' if psk else 'no'})")
            self.close_menu()
            if self._on_connect_wifi is not None:
                self._on_connect_wifi(ssid, psk)

        self._reconnect("CONECTAR WI-FI", go)

    def connect_udp(self) -> None:
        def go() -> None:
            self.ui_log("CONECTAR SOLO UDP")
            self.close_menu()
            if self._on_connect_udp is not None:
                self._on_connect_udp()

        self._reconnect("CONECTAR UDP", go)

    def disconnect(self) -> None:
        def go() -> None:
            self.ui_log("DESCONECTAR")
            if self._on_disconnect is not None:
                self._on_disconnect()

        if self._maybe_flying():
            self.confirm(
                "¿DESCONECTAR EN VUELO?",
                "El dron perderá el enlace y aplicará su propia acción (sin verificar). "
                "Aterriza antes si puedes.",
                "DESCONECTAR",
                go,
                danger=True,
            )
        else:
            go()

    def request_dry(self, dry: bool | None = None) -> None:
        """SEGURO desde la pantalla o el menú (None = alternar). En el aire corta los mandos: se confirma."""
        dry = not self.dry_state() if dry is None else bool(dry)
        if dry and not self.dry_state() and self._flying():
            self.confirm(
                "¿ASEGURAR EN VUELO?",
                "Sticks a neutro hasta que vuelvas a armar. "
                "Un aterrizaje en curso continúa: sube el gas para cancelarlo.",
                "ASEGURAR",
                lambda: self.set_dry(True),
                danger=True,
            )
            return
        self.set_dry(dry)

    def set_dry(self, dry: bool) -> None:
        self._dry = bool(dry)
        self.ui_log(f"SEGURO {'ACTIVADO (solo vídeo)' if dry else 'DESACTIVADO (control armado)'}")
        if self._on_toggle_dry is not None:
            self._on_toggle_dry(self._dry)

    def takeoff(self, source: str = "pantalla") -> None:
        if not self._link_up():
            self.toast("Sin enlace con el dron: conecta primero", AMB)
            return
        if getattr(self._snap, "awaiting_neutral", False):
            self.toast("CENTRA STICKS Y SUELTA BOTONES durante 0,25 s", AMB)
            return
        if self.dry_state():
            self.ui_log(f"DESPEGAR ({source}) ignorado: SEGURO activo", logging.WARNING)
            self.toast("SEGURO activo: tócalo para armar y vuelve a pulsar DESPEGAR", AMB)
            return
        if not self.flight_actions_ready(self._snap):
            self.toast("El dron no está listo: falta su enlace Wi-Fi o telemetría reciente", AMB)
            return
        self.ui_log(f"DESPEGAR ({source})")
        if self._on_takeoff is not None and self._on_takeoff() is False:
            fresh = self._snapshot_provider() if self._snapshot_provider else None
            self.toast(getattr(fresh, "takeoff_refusal", "") or "La sesión ha rechazado DESPEGAR", AMB)

    def land(self, source: str = "pantalla") -> None:
        self.ui_log(f"ATERRIZAR ({source})")
        if self._on_land is not None:
            self._on_land()

    def force_land(self, source: str = "pantalla") -> None:
        self.ui_log(f"FORZAR ATERRIZAJE ({source}) — no probado en vuelo", logging.WARNING)
        if self._on_force_land is not None:
            self._on_force_land()

    def go_home(self) -> None:
        if self.dry_state():
            self.ui_log("RTH ignorado: SEGURO activo", logging.WARNING)
            self.toast("SEGURO activo: tócalo para armar y vuelve a pulsar RTH", AMB)
            return
        snap = self._snap
        if not (snap is not None and snap.home and snap.home.get("homepoint_set")):
            self.ui_log("RTH no disponible: sin home point", logging.WARNING)
            self.toast("RTH no disponible: el dron no tiene home point (necesita GPS)", AMB)
            return

        def go() -> None:
            self.ui_log("RTH confirmado")
            if self._on_go_home is not None:
                self._on_go_home()

        dist = f" (a {snap.dist_home_m:.0f} m)" if snap.dist_home_m is not None else ""
        self.confirm(
            "¿VOLVER A CASA?",
            f"El dron volverá al home point{dist} y aterrizará allí.",
            "VOLVER Y ATERRIZAR",
            go,
        )

    def toggle_sport(self, source: str = "pantalla") -> None:
        snap = self._snap
        self.ui_log(f"SPORT {'OFF' if snap is not None and snap.sport_mode else 'ON'} ({source})")
        if self._on_toggle_sport is not None:
            self._on_toggle_sport()

    def toggle_record(self, source: str = "pantalla") -> None:
        snap = self._snap
        if snap is None:
            self.toast("Conecta primero: la grabación va con la sesión", AMB)
            return
        on = not snap.recording
        self.ui_log(f"GRABAR {'ON' if on else 'OFF'} ({source})")
        if self._on_toggle_record is not None:
            self._on_toggle_record(on)

    def toggle_csv(self) -> None:
        if self._snap is None:
            self.toast("Conecta primero para volcar telemetría", AMB)
            return
        want = not getattr(self._snap, "csv_active", False)
        self.ui_log(f"TELEMETRÍA CSV {'ON' if want else 'OFF'}")
        if self._on_toggle_csv is not None:
            self._on_toggle_csv(want)

    @property
    def csv_on(self) -> bool:
        """Lo que escribe la sesión de verdad: tras un fallo de disco o una reconexión vuelve a OFF."""
        return bool(getattr(self._snap, "csv_active", False))

    def close_steam(self) -> None:
        """Steam Input se queda el mando: cerrar Steam (con su -shutdown) lo devuelve a XInput."""

        def go() -> None:
            if not running_gamepad_hogs():  # sin Steam, «steam.exe -shutdown» lo arrancaría
                self._pad_hogs = []
                self.toast("Steam ya está cerrado", TXT, 4.0)
                return
            ok = shutdown_steam()
            self.ui_log(
                "CERRAR STEAM: " + ("pedido" if ok else "no se pudo"), logging.INFO if ok else logging.WARNING
            )
            if ok:
                self.toast("Cerrando Steam: el mando vuelve en unos segundos", TXT, 6.0)
            else:
                self.toast("No pude cerrar Steam: ciérralo desde su icono", AMB, 8.0)

        self.confirm(
            "¿CERRAR STEAM?",
            "Se cierra del todo, con sus juegos y descargas. Cometa recupera el mando en unos segundos.",
            "CERRAR STEAM",
            go,
        )

    def request_keyframe(self, source: str = "menú") -> None:
        if not self._link_up():
            self.toast("Sin enlace: no se puede pedir keyframe", AMB)
            return
        self.ui_log(f"PEDIR KEYFRAME ({source})")
        if self._on_keyframe is not None:
            self._on_keyframe()
        self.toast("Keyframe pedido al dron")

    def take_photo(self, source: str = "menú") -> threading.Thread:
        # El PNG 1080p (to_ndarray + compresión) cuesta 0,2-0,4 s: en el hilo Tk
        # congelaría el vídeo y dejaría teclas de vuelo «pulsadas». toast y ui_log
        # no tocan Tk, así que el hilo los puede llamar.
        with self._lock:
            fallback = self._pending_frame or self._last_rgb
        th = threading.Thread(
            target=self._save_photo,
            args=(self.full_frame_provider, fallback, source),
            name="ally-neo-photo",
            daemon=True,
        )
        th.start()
        return th

    def _save_photo(self, provider, fallback, source: str) -> None:
        frame = None
        if provider is not None:
            try:
                frame = provider()
            except Exception:
                frame = None
        reduced = frame is None and fallback is not None
        frame = frame or fallback
        if frame is None:
            self.toast("Aún no hay vídeo para fotografiar", AMB)
            return
        rgb, w, h = frame
        try:
            from PIL import Image

            stamp = time.strftime("%Y%m%d-%H%M%S") + f"-{int(time.time() * 1000) % 1000:03d}"
            target = self.user_dir_path() / f"foto-{stamp}.png"
            Image.frombytes("RGB", (w, h), rgb).save(target)
            note = f" ({w}x{h}, resolución de pantalla)" if reduced else ""
            self.ui_log(f"FOTO ({source}) → {target}{note}")
            self.toast(f"Foto guardada · {target.name}{note}", GRN)
        except Exception as exc:
            self.ui_log(f"FOTO fallida: {exc}", logging.ERROR)
            self.toast(f"No se pudo guardar la foto: {exc}", RED_HI)

    def download_media(self) -> None:
        self.ui_log("DESCARGAR MEDIOS")
        if self._on_media_download is not None:
            self._on_media_download()

    def open_replay(self) -> None:
        from .replay import open_replay

        self.ui_log("REPLAY de telemetría")
        open_replay(self.root)

    def open_user_dir(self) -> None:
        self.ui_log("abrir carpeta de vuelos")
        self._open_path(self.user_dir_path())

    def open_config_dir(self) -> None:
        self.ui_log("abrir carpeta de logs")
        self._open_path(self.config_dir_path())

    def open_touch_keyboard(self) -> None:
        if sys.platform != "win32":
            self.toast("El teclado en pantalla solo existe en Windows", AMB)
            return
        tabtip = Path(os.environ.get("CommonProgramFiles", r"C:\Program Files\Common Files"))
        tabtip = tabtip / "microsoft shared" / "ink" / "TabTip.exe"
        try:
            os.startfile(str(tabtip) if tabtip.exists() else "osk.exe")  # type: ignore[attr-defined]
            self.ui_log("teclado en pantalla")
        except Exception as exc:
            self.toast(f"No se pudo abrir el teclado: {exc}", RED_HI)

    def test_rumble(self) -> None:
        if self._gamepad is None or self._pad is None:
            self.toast("No hay mando XInput para vibrar", AMB)
            return
        self.ui_log("prueba de vibración")
        self._gamepad.rumble(0.8, 300)

    def update_setting(self, key: str, value) -> None:
        old = self.settings.get(key)
        if old == value:
            return
        self.settings[key] = value
        self.ui_log(f"ajuste {key}: {_fmt_setting(key, old)} → {_fmt_setting(key, value)}")
        if key in _UI_ONLY_KEYS:
            self._hud_next = 0.0
            with self._lock:
                self._pending_frame = self._last_rgb
        if self.detection is not None and key in ("detect", "detect_conf"):
            self.detection.apply(self.settings)
        if self._on_settings_changed is not None:
            self._on_settings_changed(dict(self.settings))

    @property
    def fullscreen(self) -> bool:
        return self._fullscreen

    def set_fullscreen(self, on: bool) -> None:
        try:
            self.root.attributes("-fullscreen", bool(on))
            self._fullscreen = bool(on)
        except tk.TclError:
            self._fullscreen = False
        if not self._fullscreen and sys.platform == "win32":
            try:
                self.root.state("zoomed")  # sin pantalla completa, al menos maximizada
            except tk.TclError:
                pass
        self.ui_log(f"pantalla completa {'ON' if self._fullscreen else 'OFF'}")
        self._hud_next = 0.0

    def _bring_to_front(self) -> None:
        """Windows no deja a una app nueva robar el foco: si se abrió desde otra, quedaba detrás."""
        try:
            self.root.lift()
            self.root.attributes("-topmost", True)
            self.root.focus_force()
            self.root.after(500, lambda: self._closed or self.root.attributes("-topmost", False))
        except tk.TclError:
            pass

    def toggle_fullscreen(self) -> None:
        self.set_fullscreen(not self._fullscreen)

    def request_exit(self) -> None:
        if self._maybe_flying():
            self.confirm(
                "¿SALIR EN VUELO?",
                "Los motores siguen en marcha. Al salir se cierra el enlace y el dron descenderá solo. "
                "Aterriza antes si puedes.",
                "SALIR",
                self._handle_close,
                danger=True,
            )
            return
        self._handle_close()

    # ---- registro ----
    def copy_log(self) -> None:
        try:
            self.root.clipboard_clear()
            self.root.clipboard_append(self._diagnostics_text())
            self.ui_log("registro copiado al portapapeles")
            self.toast("Registro y diagnóstico copiados", GRN)
        except tk.TclError as exc:
            self.toast(f"No se pudo copiar: {exc}", RED_HI)

    def save_diagnostics(self) -> None:
        target = self.user_dir_path() / f"diagnostico-{time.strftime('%Y%m%d-%H%M%S')}.txt"
        try:
            target.write_text(self._diagnostics_text() + "\n", encoding="utf-8")
            self.ui_log(f"diagnóstico guardado → {target}")
            self.toast(f"Diagnóstico guardado · {target.name}", GRN)
        except OSError as exc:
            self.toast(f"No se pudo guardar el diagnóstico: {exc}", RED_HI)

    def clear_log(self) -> None:
        def go() -> None:
            if self.log_buffer is not None:
                self.log_buffer.clear()
            self._warns = self._errs = self._errs_seen = 0
            self.menu._reload_log()
            self.ui_log("registro en pantalla vaciado (el fichero se conserva)")

        self.confirm(
            "¿LIMPIAR EL REGISTRO?", "Solo se vacía la vista; ally-neo.log se conserva.", "LIMPIAR", go
        )

    def _diagnostics_text(self) -> str:
        from . import __version__

        cfg = self.config_dir_path()
        snap = self._snapshot_provider() if self._snapshot_provider else None
        safe_settings = ", ".join(f"{k}={_fmt_setting(k, v)}" for k, v in sorted(self.settings.items()))
        out = [
            f"=== {brand.APP_NAME} {__version__} · diagnóstico {time.strftime('%Y-%m-%d %H:%M:%S')} ===",
            f"OS: {platform.platform()} · Python {platform.python_version()}",
            f"log: {cfg / 'ally-neo.log'} · crash: {cfg / 'crash.log'}",
            f"estado: {self._banner_stage} · {self._banner_text}",
            f"ajustes: {safe_settings}",
            f"mando: {_pad_diagnostics(self)} · vídeo {self.fps:.0f} fps "
            f"({self._frames_total} frames) · {self._video_res[0]}x{self._video_res[1]}",
        ]
        if snap is not None:
            osd = snap.osd and {k: v for k, v in snap.osd.items() if k not in ("lat", "lon")}  # sin posición
            out += [
                f"sesión: {snap.stage} · {snap.status_text}"
                + (f" · error: {snap.error}" if snap.error else ""),
                f"serial: {'…' + snap.serial_hex[-4:] if snap.serial_hex else '—'} · enlace: "
                + {"granted": "Wi-Fi", "denied": "SDR"}.get(snap.authority, "—"),
                f"dry={snap.dry} sport={snap.sport_mode} pad={snap.pad_connected} "
                f"gain={int(snap.gain * 100)}% grabando={snap.recording}",
                f"tx={snap.tx_packets} rx={snap.rx_packets} rtx={snap.retransmits} txerr={snap.tx_errors}",
                f"vídeo: pkts={snap.video_packets} kept={snap.video_kept} dec={snap.video_decoded} "
                f"err={snap.video_decode_errors} dropped={snap.video_dropped} skipped={snap.video_skipped} "
                f"synced={snap.video_synced}",
                f"vuelo: alt={snap.osd.get('height_m') if snap.osd else None} vel={snap.speed_ms} "
                f"vs={snap.vspeed_ms} dist={snap.dist_home_m} rumbo={snap.heading_deg} "
                f"t={snap.flight_time_s}",
                f"batería: {snap.batt} · osd: {osd}",
            ]
        if self.log_buffer is not None:
            out.append("=== log ===")
            for _seq, levelno, stamp, text in self.log_buffer.recent(800):
                out.append(f"{stamp} {LEVEL_NAMES.get(levelno, 'INFO'):5s} {text}")
        return "\n".join(out)

    # ---- gimbal vertical ----
    def _gimbal_geom(self) -> tuple[int, int, int, int]:
        c = self._gimbal_cv
        w = max(S(60), c.winfo_width())
        h = max(S(96), c.winfo_height())
        return w, h, S(14), h - S(14)

    def _gimbal_value_at(self, y: float) -> float:
        _w, _h, top, bottom = self._gimbal_geom()
        frac = (min(max(y, top), bottom) - top) / (bottom - top)
        return round(10.0 - frac * 100.0)

    def _gimbal_press(self, event) -> None:
        self._gimbal_dragging = True
        self._gimbal_drag(event)

    def _gimbal_drag(self, event) -> None:
        self._gimbal_target = self._gimbal_value_at(event.y)
        self._gimbal_lbl.configure(text=_gimbal_title(self._gimbal_target))
        self._draw_gimbal(force=True)

    def _gimbal_release(self, _event) -> None:
        self._gimbal_dragging = False
        self._gimbal_set(self._gimbal_target, "deslizador")

    def _gimbal_set(self, value: float, source: str) -> None:
        self._gimbal_target = max(-90.0, min(10.0, float(value)))
        self._gimbal_lbl.configure(text=_gimbal_title(self._gimbal_target))
        self._draw_gimbal(force=True)
        self.ui_log(f"GIMBAL {self._gimbal_target:+.0f}° ({source})")
        if not self._link_up():
            self.toast("Sin enlace: gimbal no enviado", AMB)
            return
        if self._snap is not None and self._snap.osd is not None and not self._flying():
            # pcap 122914/123714: con motores parados el Neo 1 ignora 0x04/0x14 y el lazo 0x04/0x01
            self.toast("En tierra el Neo 1 no mueve el gimbal (motores parados). Despega y repite.", AMB)
            return
        if self._on_gimbal_abs is not None:
            self._on_gimbal_abs(self._gimbal_target)

    def _draw_gimbal(self, force: bool = False) -> None:
        snap = self._snap
        actual = snap.gimbal.get("pitch") if snap is not None and snap.gimbal else None
        key = (self._gimbal_target, None if actual is None else round(actual), self._gimbal_geom())
        if not force and key == self._gimbal_drawn:
            return
        self._gimbal_drawn = key
        c = self._gimbal_cv
        c.delete("all")
        w, _h, top, bottom = self._gimbal_geom()
        cx = min(w // 2 + S(8), w - S(36))  # el triángulo de posición no puede salirse del lienzo

        def y_of(deg: float) -> float:
            return top + (10.0 - deg) / 100.0 * (bottom - top)

        c.create_line(cx, top, cx, bottom, fill=G2, width=S(6), capstyle="round")
        c.create_line(cx, y_of(0), cx, y_of(self._gimbal_target), fill=BLU, width=S(6))
        for deg in (0, -30, -60, -90):
            y = y_of(deg)
            c.create_line(cx - S(16), y, cx - S(8), y, fill=MUT)
            c.create_text(
                cx - S(20), y, text=f"{deg}".replace("-", "−"), anchor="e", fill=MUT, font=th.mono(11)
            )
        y = y_of(self._gimbal_target)
        th.round_rect(c, cx - S(20), y - S(9), cx + S(20), y + S(9), S(5), fill=TXT, outline=G0)
        if actual is not None:
            ya = y_of(max(-90.0, min(10.0, float(actual))))
            c.create_polygon(
                cx + S(24), ya, cx + S(34), ya - S(6), cx + S(34), ya + S(6), fill=TXT, outline=""
            )

    # ==================================================================
    # Teclado
    # ==================================================================
    def _key_action(self, fn: Callable[[], None]) -> str:
        fn()
        return "break"

    def _escape(self) -> None:
        if self._confirm_frame is not None:
            self._cancel_confirm()
        elif self._menu_visible:
            self.close_menu()
        else:
            self.request_exit()

    def _on_focus_out(self, _event) -> None:
        self._f_hold_cancel(show_toast=False)
        with self._lock:
            self._held_keys.clear()
            self._action_keys.clear()

    def _on_key_press(self, event):
        # Nunca disparar vuelo mientras se escribe SSID/clave.
        if isinstance(event.widget, tk.Entry):
            if event.keysym in ("Escape", "Return"):
                self.canvas.focus_set()
            return None
        k = event.keysym
        key = k.lower() if len(k) == 1 else k
        if key == "f":
            with self._lock:
                repeat = key in self._action_keys
                self._action_keys.add(key)
            if not repeat:
                self._f_hold_start(time.monotonic())
            return "break"
        actions: dict[str, Callable[[], None]] = {
            "Escape": self._escape,
            "t": lambda: None if self._confirm_frame is not None else self.takeoff("tecla T"),
            "l": lambda: self.land("tecla L"),
            "k": lambda: self.request_keyframe("tecla K"),
            "r": lambda: self.toggle_record("tecla R"),
            "p": lambda: self.take_photo("tecla P"),
            "h": lambda: self.update_setting("hud", not self.settings["hud"]),
            "m": self.toggle_menu,
            "Tab": lambda: self.toggle_sport("tecla Tab"),
        }
        if key in actions:
            with self._lock:
                repeat = key in self._action_keys
                self._action_keys.add(key)
            if not repeat:
                actions[key]()
            return "break"
        with self._lock:
            self._held_keys.add(key)
        return "break"

    def _on_key_release(self, event) -> None:
        k = event.keysym
        key = k.lower() if len(k) == 1 else k
        if key == "f":
            self._f_hold_cancel(show_toast=True, clear_fired=True)
        with self._lock:
            self._held_keys.discard(key)
            self._action_keys.discard(key)

    # ---- ATERRIZAR YA con F: mantener 1 s, igual que la pantalla y Vista ----------
    def _f_hold_start(self, now: float) -> None:
        if self._f_fired:
            return
        self._f_hold_t0 = now
        if self._f_hold_job is not None:
            try:
                self.after_cancel(self._f_hold_job)
            except Exception:
                pass
        self._f_hold_job = self.after(30, self._f_hold_tick)

    def _f_hold_progress(self, now: float | None = None) -> float:
        if self._f_hold_t0 <= 0 or self._f_fired:
            return 0.0
        t = time.monotonic() if now is None else now
        return min(1.0, max(0.0, (t - self._f_hold_t0) / FORCE_LAND_HOLD_S))

    def _f_hold_tick(self, now: float | None = None) -> None:
        self._f_hold_job = None
        if self._f_hold_t0 <= 0:
            return
        if "f" not in self._action_keys:
            self._f_hold_cancel(show_toast=False)
            return
        t = time.monotonic() if now is None else now
        if (t - self._f_hold_t0) >= FORCE_LAND_HOLD_S:
            self._f_fired = True
            self._f_hold_t0 = 0.0
            self.force_land("tecla F")
            return
        self._f_hold_job = self.after(30, self._f_hold_tick)

    def _f_hold_cancel(self, *, show_toast: bool, clear_fired: bool = False) -> None:
        if self._f_hold_job is not None:
            try:
                self.after_cancel(self._f_hold_job)
            except Exception:
                pass
            self._f_hold_job = None
        started = self._f_hold_t0 > 0
        fired = self._f_fired
        self._f_hold_t0 = 0.0
        if clear_fired:
            self._f_fired = False
        if show_toast and started and not fired:
            self.toast("Mantén F 1 s para aterrizar ya", th.AMB)

    def force_hold_progress(self) -> float:
        """Progreso que pinta el botón: el mayor entre toque, F y la retención de Vista."""
        btn = getattr(self, "_btn_force", None)
        touch = btn.progress() if btn is not None else 0.0
        snap = getattr(self._snap, "back_hold", 0.0) or 0.0
        return max(touch, self._f_hold_progress(), float(snap))

    # ==================================================================
    # Cierre
    # ==================================================================
    def _handle_close(self) -> None:
        if self._closed:
            return
        self._closed = True
        _log.info("[ui] cerrando %s", brand.APP_NAME)
        self._f_hold_cancel(show_toast=False)
        with self._lock:
            self._held_keys.clear()
        if self._on_close is not None:
            try:
                self._on_close()
            except Exception:
                pass
        try:
            self.root.quit()
            self.root.destroy()
        except tk.TclError:
            pass

    # ==================================================================
    # Bucle principal (60 Hz)
    # ==================================================================
    def _tick(self) -> None:
        if self._closed:
            return
        started = time.monotonic()
        try:
            self._refresh_ui()
        except Exception:
            if started >= self._next_tick_error_log:
                self._next_tick_error_log = started + 5.0
                _log.exception("Error al actualizar la pantalla")
        finally:
            if not self._closed:
                elapsed_ms = int((time.monotonic() - started) * 1000)
                self.root.after(max(1, 16 - elapsed_ms), self._tick)

    def _refresh_ui(self) -> None:
        with self._lock:
            frame = self._pending_frame
            self._pending_frame = None
            creds = self._pending_creds
            self._pending_creds = None
            banner_stage = self._banner_stage
            banner_text = self._banner_text
            last_frame_ts = self._last_frame_ts
            fps = self.fps

        if creds is not None:
            self.ssid_var.set(creds[0])
            self.psk_var.set(creds[1])
            self.ui_log(f"credenciales Wi-Fi recibidas del dron (SSID {creds[0]})")

        if (banner_stage, banner_text) != self._last_banner:
            self._last_banner = (banner_stage, banner_text)
            if banner_stage not in ("idle", "demo") and banner_text:
                color = {"error": RED_HI, "ble_button": AMB, "retry": AMB, "demo": BLU}.get(banner_stage, TXT)
                self.toast(banner_text, color, 8.0 if banner_stage == "error" else 5.0)

        if frame is not None:
            t0 = time.perf_counter()
            self._render_frame(*frame)
            self.render_ms.add((time.perf_counter() - t0) * 1000.0)

        snap = self._snapshot_provider() if self._snapshot_provider else None
        self._snap = snap
        now = time.monotonic()
        video_live = last_frame_ts > 0 and (now - last_frame_ts) < 1.5
        if not video_live:
            fps = 0.0

        self._poll_gamepad(now, snap)
        if video_live and self.render_ms.n >= 60 and now >= self._render_log_next:
            self._render_log_next = now + 30.0
            w, h = self._video_res
            fast = bool(self.settings["fast_render"])
            dst = (self.canvas.winfo_width(), self.canvas.winfo_height())
            self.ui_log(
                render_log_line(self.render_ms.value, fps, (w, h), dst, fast=fast),
                logging.DEBUG if self.render_ms.value < 12 and not fast else logging.INFO,
            )
        if now >= self._count_next:
            self._count_next = now + 0.25
            self._count_log()
        if now >= self._hud_next:
            self._hud_next = now + 0.085  # ~12 Hz: el HUD no necesita 60 Hz
            self._update_chrome(snap, banner_stage, banner_text, video_live, fps)
            if self._menu_visible:
                self.menu.refresh(snap, banner_stage, banner_text, video_live)
            else:
                self._draw_hud(snap, video_live, fps)
            self._draw_detections(video_live, now)
            self._drain_detection_events()
            self._drain_sighting_results()
            if getattr(self, "dpad_provider", None) is not None:
                try:
                    events = self.dpad_provider() or []
                except Exception:
                    events = []
                for event in events[:1]:
                    self._dispatch_dpad(event)

    def _poll_gamepad(self, now: float, snap) -> None:
        if now < self._pad_next:
            return
        self._pad_next = now + 0.033
        pad = None
        if self._gamepad is not None:
            try:
                pad = self._gamepad.read_full()
            except Exception as exc:
                pad = None
                if not getattr(self, "_pad_error_logged", False):
                    self._pad_error_logged = True
                    self.ui_log(f"mando: no se puede leer ({type(exc).__name__}: {exc})", logging.WARNING)
        self._pad = pad
        VideoWindow._update_pad_mute(self, now, pad)  # por la clase: los tests pasan un doble
        VideoWindow._hint_dry_sticks(self, now, pad, snap)
        connected = pad is not None
        slot = pad.slot if pad is not None else None
        fresh = connected and (not self._pad_seen or slot != self._pad_slot)  # reaparece u otra ranura
        self._pad_slot = slot
        if connected != self._pad_seen:
            in_session = snap is not None and snap.stage in _LINK_STAGES
            if not in_session and (self._pad_seen is not None or connected):  # la sesión ya lo registra
                self.ui_log(
                    "mando conectado (XInput)" if connected else "mando desconectado",
                    logging.INFO if connected else logging.WARNING,
                )
            self._pad_seen = connected
        buttons = pad.buttons if pad is not None else 0
        pressed = 0 if fresh else buttons & ~self._pad_buttons  # lo ya pulsado al llegar no es un flanco
        self._pad_buttons = buttons
        if pressed & XINPUT_A:
            self.take_photo("botón A")
        if pressed & XINPUT_X:
            self.toggle_record("botón X")
        if pressed and not (snap is not None and snap.stage in _LINK_STAGES):
            # Sin sesión nadie más lee la cruceta (con sesión llega por su cola): solo mueve la interfaz.
            for mask, name in _DPAD_EVENTS:
                if pressed & mask:
                    self._dispatch_dpad(name)
                    break
        hogs = self._pad_hogs
        if hogs != self._pad_hogs_shown:
            self._pad_hogs_shown = hogs
            if hogs and not (self._menu_visible and self.menu.current == "mando"):  # el menú ya lo explica
                self.toast(f"{', '.join(hogs)} abierto: puede quitarle el mando · MENÚ → MANDO", AMB, 8.0)
        if self._menu_visible:
            self.menu.refresh_pad(pad, getattr(self._gamepad, "index", None))

    def _hint_dry_sticks(self, now: float, pad, snap) -> None:
        """Con SEGURO puesto los sticks no se envían: si se empujan 1 s seguido, decir por qué.
        Solo informa; no cambia SEGURO ni lo que recibe el dron."""
        if not hasattr(self, "_dry_hint_since"):
            return
        pushing = (
            pad is not None
            and snap is not None
            and snap.stage in _LINK_STAGES
            and bool(getattr(snap, "dry", False))
            and max(abs(pad.lx), abs(pad.ly), abs(pad.rx), abs(pad.ry)) > 0.3
        )
        if not pushing:
            self._dry_hint_since = None
            return
        if self._dry_hint_since is None:
            self._dry_hint_since = now
        if now - self._dry_hint_since >= 1.0 and now >= self._dry_hint_next:
            self._dry_hint_next = now + 20.0
            self.toast("SEGURO puesto: los sticks no se envían · toca SEGURO para armar", BLU, 6.0)

    def _update_pad_mute(self, now: float, pad) -> None:
        """Compara XInput con la interfaz HID de la Legion: si los sticks se mueven y XInput
        sigue a cero, el mando está «mudo» (lo tiene Legion Space, Steam o un modo de escritorio)."""
        hid = getattr(self, "_legion_hid", None)
        if hid is None:
            return
        idle = pad is None or (
            not pad.buttons and max(abs(pad.lx), abs(pad.ly), abs(pad.rx), abs(pad.ry)) < 0.05
        )
        hid_moved = hid.moved(now)
        for source, seen, line in (
            ("hid", hid_moved, "mando: primer movimiento de sticks (interfaz HID de la Legion)"),
            ("xinput", pad is not None and not idle, "mando: los sticks llegan por XInput"),
        ):
            if seen and source not in self._pad_moved_logged:  # una vez por sesión: rastro para el log
                self._pad_moved_logged.add(source)
                self.ui_log(line, logging.INFO)
        mute = self._pad_watch.update(hid_moved=hid_moved, xinput_idle=idle, now=now)
        if mute and not self._pad_mute:
            self.ui_log(
                "mando mudo: los sticks se mueven (HID) pero XInput llega a cero · MENÚ → MANDO",
                logging.WARNING,
            )
            if not (self._menu_visible and self.menu.current == "mando"):  # el menú ya lo explica
                self.toast("MANDO MUDO: Windows no entrega los sticks · MENÚ → MANDO", AMB, 8.0)
        self._pad_mute = mute

    def _watch_pad_hogs(self) -> None:
        """Cada 10 s mira si Steam está abierto: Steam Input se queda el mando de la Legion
        y lo convierte en ratón y teclado, así que XInput llega a Cometa a cero."""
        while not self._closed:
            hogs = running_gamepad_hogs()
            if hogs != self._pad_hogs:
                self._pad_hogs = hogs
                if hogs:  # el aviso en pantalla lo da _poll_gamepad: Tk solo desde su hilo
                    self.ui_log(
                        f"{', '.join(hogs)} abierto: puede quedarse el mando (XInput a cero)", logging.WARNING
                    )
            for _ in range(5):  # las otras ranuras, cada 2 s: un stick empujado no se escapa
                try:
                    self._note_other_pads(self._gamepad.other_slots())
                except Exception:
                    pass  # un mando de pruebas sin other_slots, o XInput caído: no es crítico
                time.sleep(2.0)

    def _note_other_pads(self, others: list[tuple[int, bool]]) -> None:
        """Deja en el registro si hay más mandos XInput y si uno que no es el leído se mueve
        (un mando «fantasma» en la ranura leída explicaría unos sticks que no responden)."""
        slots = [slot for slot, _moving in others]
        if slots != (self._pad_others or []):
            self._pad_others = slots
            if slots:
                listed = ", ".join(str(slot) for slot in slots)
                self.ui_log(
                    f"mando: Cometa lee la ranura XInput {self._pad_slot}; hay más mandos en la {listed}",
                    logging.INFO,
                )
        moving = [slot for slot, is_moving in others if is_moving]
        if moving and not self._pad_other_warned:
            self._pad_other_warned = True
            self.ui_log(
                f"mando: el de la ranura XInput {moving[0]} se mueve, pero Cometa lee la {self._pad_slot}",
                logging.WARNING,
            )

    def _count_log(self) -> None:
        if self.log_buffer is None:
            return
        items, self._count_seq = self.log_buffer.drain_since(self._count_seq)
        for _seq, levelno, _stamp, _text in items:
            if levelno >= logging.ERROR:
                self._errs += 1
            elif levelno >= logging.WARNING:
                self._warns += 1
        if self._menu_visible and self.menu.current == "registro":
            self._errs_seen = self._errs
        new = self._errs - self._errs_seen
        count = ui_parts.Counter99(new)
        folded = "no_shortcut_sub" in getattr(self, "_bar_fold", frozenset())
        self._log_btn.set_look(
            kind="warn" if new else "normal",
            key=f"{count} ERR" if new else ("" if folded else "F1"),
        )

    # ==================================================================
    # Vídeo
    # ==================================================================
    def _render_frame(self, rgb24: bytes, w: int, h: int) -> None:
        cw = max(320, self.canvas.winfo_width() or CANVAS_W)
        ch = max(180, self.canvas.winfo_height() or CANVAS_H)
        self._canvas_wh = (cw, ch)
        # Resolución del dron (no la ya escalada por el decoder) para el HUD.
        self._video_res = self._video_src_res or (w, h)
        img = self._make_image(rgb24, w, h, cw, ch)
        if img is None:
            return
        self._image = img
        if self._img_item is None:
            self._img_item = self.canvas.create_image(cw // 2, ch // 2, image=img)
            self.canvas.tag_lower(self._img_item)
        else:
            self.canvas.coords(self._img_item, cw // 2, ch // 2)
            self.canvas.itemconfigure(self._img_item, image=img)

    def _make_image(self, rgb24: bytes, w: int, h: int, cw: int, ch: int):
        try:
            from PIL import Image, ImageTk

            im = Image.frombytes("RGB", (w, h), rgb24)
            # Bajo consumo: nearest es mucho más barato que bilinear a 1080p.
            method = Image.Resampling.NEAREST if self.settings["fast_render"] else Image.Resampling.BILINEAR
            fill = self.settings["video_fill"]
            if not needs_resize(w, h, cw, ch, fill):
                pass  # ya viene escalado del decoder: el canvas recorta lo que sobre
            elif fill:
                scale = max(cw / w, ch / h)
                sw, sh = cw / scale, ch / scale
                x0, y0 = (w - sw) / 2, (h - sh) / 2
                im = im.resize((cw, ch), method, box=(x0, y0, x0 + sw, y0 + sh))
            else:
                scale = min(cw / w, ch / h)
                im = im.resize((max(1, round(w * scale)), max(1, round(h * scale))), method)
            cur = self._image
            if isinstance(cur, ImageTk.PhotoImage) and (cur.width(), cur.height()) == im.size:
                cur.paste(im)  # ~0,5 ms frente a ~16 ms de crear una imagen Tk por frame
                return cur
            return ImageTk.PhotoImage(im)
        except Exception as exc:
            error = exc  # PIL falló: se intenta en gris, pero queda dicho en el registro
        try:
            import numpy as np

            arr = np.frombuffer(rgb24, dtype=np.uint8).reshape(h, w, 3)
            gray = (
                arr[:, :, 0].astype(np.uint16) * 77
                + arr[:, :, 1].astype(np.uint16) * 150
                + arr[:, :, 2].astype(np.uint16) * 29
            ) >> 8
            pgm = f"P5\n{w} {h}\n255\n".encode("ascii") + gray.astype(np.uint8).tobytes()
            image = PhotoImage(data=pgm)
        except Exception:
            image = None
        if not getattr(self, "_paint_error_logged", False):
            self._paint_error_logged = True
            how = "se muestra en gris" if image is not None else "no se puede pintar"
            self.ui_log(f"vídeo: {how} ({type(error).__name__}: {error})"[:160], logging.WARNING)
        return image

    # ==================================================================
    # Estado común (barra, panel de conexión y menú)
    # ==================================================================
    def connection_summary(self, snap, banner_stage: str, banner_text: str, video_live: bool):
        """(título, color, texto) del estado del enlace, en lenguaje de piloto."""
        # Azul = en curso, verde = en vivo, ámbar = te toca hacer algo, rojo = fallo.
        if banner_stage == "demo":
            return "DEMO · SIN DRON", BLU, "Sesión simulada, sin dron real"
        if snap is not None and snap.stage == "error":
            return "ERROR", RED_HI, snap.error or snap.status_text
        if snap is not None and snap.stage == "live":
            age = snap.link_age_s or 0.0
            if age > 4.0:
                return "ENLACE PERDIDO", RED_HI, f"Sin datos {age:.0f} s · sticks a neutro"
            if not getattr(snap, "control_ready", False):
                return (
                    "DRON NO LISTO",
                    AMB,
                    "Hay transporte, pero falta el enlace Wi-Fi del dron o datos. Reempareja si persiste.",
                )
            if video_live:
                return "EN VIVO", GRN, f"Enlace {age * 1000:.0f} ms · vídeo {self.fps:.0f} fps"
            return "CONTROL LISTO", BLU, "Telemetría recibida; esperando vídeo"
        if snap is not None and snap.stage in _LINK_STAGES:
            return "CONECTANDO", BLU, snap.status_text
        if banner_stage == "ble_button":
            return (
                "PULSA EL BOTÓN DEL NEO",
                AMB,
                "Mantenlo pulsado 2-3 s, hasta que parpadeen sus LED.\n"
                "Cometa espera hasta 35 s y sigue sola en cuanto el dron lo confirme.",
            )
        if banner_stage in _FLOW_STAGES:
            return "CONECTANDO", BLU, banner_text
        if banner_stage == "error":
            return "ERROR", RED_HI, banner_text
        return "SIN ENLACE", MUT, "Cierra DJI Fly y pulsa CONECTAR"

    @staticmethod
    def cold_recovery_required(snap) -> bool:
        # Tras volar no: con el OSD viejo o tras un resync en el aire, REINTENTAR BLUETOOTH cortaría el mando.
        return bool(
            snap is not None
            and snap.stage == "live"
            and not getattr(snap, "control_ready", False)
            and not getattr(snap, "flew_this_session", False)
            and (getattr(snap, "session_age_s", None) or 0.0) >= 6.0
        )

    @staticmethod
    def connection_checklist(snap, banner_stage: str):
        if VideoWindow.cold_recovery_required(snap):
            return _COLD_RECOVERY_STEPS
        return VideoWindow.checklist_items(snap, banner_stage)

    def chip_summary(self, snap, banner_stage: str, banner_text: str, video_live: bool):
        """Versión corta del estado para el chip de la barra (cabe sin «…» a 10 pt); el detalle
        sigue en el panel de conexión y en MENÚ → CONEXIÓN, que usan connection_summary."""
        title, color, text = self.connection_summary(snap, banner_stage, banner_text, video_live)
        age = (snap.link_age_s or 0.0) if snap is not None else 0.0
        short = {
            "DEMO · SIN DRON": "Sesión simulada",
            "ERROR": "Toca para ver el detalle",
            "ENLACE PERDIDO": f"Sin datos hace {age:.0f} s",
            "DRON NO LISTO": "Faltan enlace o datos",
            "EN VIVO": f"{age * 1000:.0f} ms · {self.fps:.0f} fps",
            "CONTROL LISTO": "Esperando el vídeo",
            "ENLAZADO": "Esperando el vídeo",
            "SIN ENLACE": "Toca para conectar",
        }
        if title == "PULSA EL BOTÓN DEL NEO":
            return "PULSA EL BOTÓN", color, "En el Neo, ahora"
        if title == "CONECTANDO":
            stage = banner_stage if banner_stage in _CHIP_STAGE_TEXT else "connecting"
            return title, color, _CHIP_STAGE_TEXT[stage]
        return title, color, short.get(title, text)

    @staticmethod
    def pipeline_states(snap, banner_stage: str, video_live: bool) -> dict[str, bool]:
        in_link = snap is not None and snap.stage in _LINK_STAGES
        after_udp = snap is not None and snap.stage in ("init", "engaging", "live")
        method = getattr(snap, "method", "") if snap is not None else ""
        return {
            "BLE": banner_stage in ("ble_approved", "ble_creds", "ble_done") or (method == "ble" and in_link),
            "WI-FI": banner_stage in ("wifi", "connecting") or after_udp,
            "UDP": after_udp,
            "WLM": bool(snap is not None and snap.serial_hex),
            "VÍDEO": video_live,
        }

    @staticmethod
    def checklist_items(snap, banner_stage: str) -> list[tuple[str, str]]:
        states = VideoWindow.pipeline_states(snap, banner_stage, False)
        auth = snap.authority if snap is not None else None
        video_ok = bool(snap is not None and snap.video_synced)
        return [
            ("Dron encendido y autochequeo superado", "info"),
            ("DJI Fly cerrado; el móvil sin Wi-Fi ni Bluetooth", "info"),
            ("Autorizando por Bluetooth", "ok" if states["BLE"] else "pending"),
            ("Uniendo Wi-Fi del dron (192.168.2.x)", "ok" if states["WI-FI"] else "pending"),
            ("Abriendo el enlace de datos (UDP)", "ok" if states["UDP"] else "pending"),
            ("Recibiendo datos del dron (serial real)", "ok" if states["WLM"] else "pending"),
            (
                "Enlace Wi-Fi del dron (baliza)",
                "ok" if auth == "granted" else ("warn" if auth == "denied" else "pending"),
            ),
            ("Imagen HEVC en vivo", "ok" if video_ok else "pending"),
        ]

    # Compatibilidad: el nombre antiguo lo usan pruebas y scripts.
    _checklist_items = checklist_items

    @staticmethod
    def _set(widget: tk.Widget, **kw) -> None:
        if any(str(widget.cget(k)) != str(v) for k, v in kw.items()):
            widget.configure(**kw)

    def _update_chrome(self, snap, banner_stage, banner_text, video_live, fps) -> None:
        # Barra superior: enlace.
        title, color, text = self.connection_summary(snap, banner_stage, banner_text, video_live)
        self._draw_link(*self.chip_summary(snap, banner_stage, banner_text, video_live))

        # Tiempo de vuelo (MUT y no DIM en tierra: no es un dato apagado).
        flight = snap.flight_time_s if snap is not None else None
        flight_text = ui_layout.format_time(flight) if flight is not None else "00:00"
        # A 1024 no cabe «VUELO»; con horas (h:mm:ss) tampoco a 1280. El avión ya lo dice.
        if "no_shortcut_sub" not in self._bar_fold and not (flight is not None and flight >= 3600):
            flight_text = f"VUELO {flight_text}"
        self._flight_chip.set(
            flight_text,
            "time" if flight is not None else "time_idle",
            icon="plane",
            max_width=max(S(40), self._bar_cells.get("tiempo", (0, 0, S(124), 0))[2] - S(4)),
        )

        # Chips. Con el enlace perdido los datos son los últimos conocidos: en gris, no en verde.
        lost = snap is not None and snap.stage == "live" and (snap.link_age_s or 0) > 4
        osd = snap.osd if snap is not None else None
        sats = int(osd.get("sats", 0)) if osd else None
        compact = "no_shortcut_sub" in self._bar_fold
        gps_text = (
            (str(sats) if compact else f"{sats} sat") if sats is not None else ("—" if compact else "GPS —")
        )
        self._chips["gps"].set(
            gps_text,
            "off" if lost or sats is None else ("ok" if sats >= 6 else "warn"),
            icon="globe",
            max_width=max(S(40), self._bar_cells.get("gps", (0, 0, S(78), 0))[2] - S(4)),
        )
        sport = bool(snap is not None and snap.sport_mode)
        gain = int((snap.gain if snap is not None else self.settings["gain"]) * 100)
        self._chips["mode"].set(
            f"{'SPORT' if sport else 'NORMAL'} · {gain}%",
            "warn" if sport else "quiet",
            max_width=max(S(40), self._bar_cells.get("modo", (0, 0, S(118), 0))[2] - S(4)),
        )
        dry = self.dry_state()
        armed_link = not dry and self._link_up()
        self._chips["safe"].set(
            "SEGURO" if dry else "ARMADO",
            "warn" if armed_link else "info",
            icon="lock" if dry else "",
            max_width=max(S(40), self._bar_cells.get("seguro", (0, 0, S(130), 0))[2] - S(4)),
        )

        self._draw_battery(snap.batt if snap is not None else None, stale=lost)

        # Raíles: el botón blanco es siempre el siguiente paso (despegar en tierra, aterrizar en el aire).
        flying = self._flying()
        self._btn_safe.set_state(not dry, self._link_up())
        if getattr(self, "_fauna_chip", None) is not None:
            self._fauna_chip.set_state(*self.fauna_state())
        if getattr(self, "_thr_stepper", None) is not None:
            self._thr_stepper.set(round(float(self.settings.get("detect_conf", 0.25)) * 100), notify=False)
        msg, color, _lost = warning_message(snap, int(self.settings["batt_land_soc"]))
        if msg:
            if (msg, color) != self._warn_shown:
                self.alert_strip.show_flight(msg, color)
                self._warn_shown = (msg, color)
        elif self._warn_shown is not None:
            self.alert_strip.clear_flight()
            self._warn_shown = None
        if getattr(self, "_video_fauna_chip", None) is not None:
            self._video_fauna_chip.set_state(*self.fauna_state())
        if getattr(self, "alert_strip", None) is not None:
            self.alert_strip.set_idle(self._fauna_chip.text() if getattr(self, "_fauna_chip", None) else "")
            if self._toast_text and time.monotonic() < self._toast_until:
                self.alert_strip.show_toast(self._toast_text, self._toast_color)
            else:
                self.alert_strip.clear_toast()
            self.alert_strip.tick()
        can_fly = self.flight_actions_ready(snap)
        can_land = self.land_actions_ready(snap)
        self._btn_takeoff.set_look(enabled=can_fly, kind="normal" if flying else "primary")
        self._btn_land.set_look(enabled=can_land, kind="primary" if flying else "normal")
        self._btn_rth.set_look(enabled=can_fly)  # RTH necesita home point y el resync lo borra
        self._btn_force.set_look(enabled=can_land)
        if self._btn_force is not None:
            back = float(getattr(snap, "back_hold", 0.0) or 0.0)
            self._btn_force.set_external_progress(
                max(self._btn_force.progress(), self._f_hold_progress(), back)
            )
        recording = bool(snap is not None and snap.recording)
        if recording and not self._was_recording:
            self._rec_since = time.monotonic()
        self._was_recording = recording
        rec_clock = fmt_clock(time.monotonic() - self._rec_since) if recording and self._rec_since else ""
        self._btn_rec.set_look(
            text="STOP" if recording else "REC",
            icon="stop" if recording else "dot",
            sub=rec_clock if recording else "X · R",
            kind="danger" if recording else "normal",
        )
        if not self._gimbal_dragging:
            self._draw_gimbal()

        # Telemetría.
        def cell(key: str, value: str | None, unit: str | None = None) -> None:
            val, unit_lbl = self._tele[key]
            text = ui_chrome.format_cell(key, value)
            size = ui_chrome.fit_value_font(text, max(S(24), self._tele_cell_w - S(32)))
            self._set(
                val,
                text=text,
                fg=TXT if value is not None and not lost else MUT,
                font=th.head(size),
            )
            if unit is not None:
                self._set(unit_lbl, text=unit)

        cell("alt", f"{osd['height_m']:.1f}" if osd else None)
        spd = snap.speed_ms if snap is not None else None
        cell("spd", f"{spd * 3.6:.1f}" if spd is not None else None)
        vs = snap.vspeed_ms if snap is not None else None
        cell("vs", f"{vs:+.1f}" if vs is not None else None)
        dist = snap.dist_home_m if snap is not None else None
        cell("dist", f"{dist:.0f}" if dist is not None else None)
        hdg = snap.heading_deg if snap is not None else None
        cell(
            "hdg", f"{hdg:03.0f}°" if hdg is not None else None, compass_label(hdg) if hdg is not None else ""
        )
        home = bool(snap is not None and snap.home and snap.home.get("homepoint_set"))
        if self._tele_folded:
            gps_unit = "· casa" if home else ""  # sin ✓: no cabe en la celda plegada
        else:
            gps_unit = "sat · casa ✓" if home else "sat"
        cell("gps", str(sats) if sats is not None else None, gps_unit)
        self._draw_sticks(snap)

        # Panel de conexión (solo sin vídeo).
        self._update_connect_panel(snap, banner_stage, banner_text, video_live, title, color, text)

    def _draw_link(self, title: str, color: str, text: str) -> None:
        # Sin enlace (gris) va en azul, como en C2: es una invitación a tocar, no un fallo.
        fill, outline, _fg = th.TONES[th.TONE_OF.get(color, "info")]
        max_width = max(S(60), self._bar_cells.get("enlace", (0, 0, S(300), 0))[2] - S(16))
        self._link_chip.set(
            title,
            (fill, outline, TXT),
            icon="dot",
            icon_color=color if color in th.TONE_OF else BLU,
            max_width=max_width,
        )
        self._set(self._link_sub, text=text)

    def _draw_battery(self, batt: dict | None, *, stale: bool = False) -> None:
        soc = int(batt.get("soc", 0)) if batt else None
        state = "none" if soc is None or stale else battery_state(soc)  # stale: último dato, sin enlace
        blink = state == "crit" and int(time.monotonic() * 2) % 2 == 0
        volts = batt.get("voltage_mv", 0) / 1000.0 if batt else 0.0
        key = (soc, state, blink, round(volts, 2), int(self._batt_cv["width"]))
        if key == self._batt_drawn:
            return
        self._batt_drawn = key
        c = self._batt_cv
        c.delete("all")
        w, h = int(c["width"]), int(c["height"])
        color = {"ok": GRN, "warn": AMB, "crit": RED_HI}.get(state, MUT)
        th.round_rect(c, 1, 1, w - 2, h - 2, S(5), fill=G1, outline=G2)
        # Pila de 22x12 con borne; el relleno sigue a la carga y parpadea en crítica.
        x0, y0 = S(8), h / 2 - S(6)
        th.round_rect(c, x0, y0, x0 + S(22), y0 + S(12), S(2), fill="", outline=color, width=1.5 * th.SCALE)
        c.create_rectangle(x0 + S(23), h / 2 - S(3), x0 + S(25), h / 2 + S(3), fill=color, outline="")
        if soc and not blink:
            c.create_rectangle(
                x0 + S(3),
                y0 + S(3),
                x0 + S(3) + S(16) * min(soc, 100) / 100,
                y0 + S(9),
                fill=color,
                outline="",
            )
        c.create_text(
            x0 + S(30),
            h / 2,
            text=f"{soc}%" if soc is not None else "—",
            anchor="w",
            fill=TXT if soc and state != "none" else MUT,
            font=th.mono(11, "bold"),
        )
        if batt and w >= S(110):  # en la celda compacta de 1024 el voltaje pisaba el «62 %»
            c.create_text(w - S(8), h / 2, text=f"{volts:.2f} V", anchor="e", fill=MUT, font=th.mono(10))

    def _draw_sticks(self, snap) -> None:
        vals, head, detail = sticks_view(snap, self._pad, self.read_keyboard_axes(), self._pad_mute)
        key = (tuple(round(v, 2) for v in vals), head, detail)
        if key == self._sticks_drawn:
            return
        self._sticks_drawn = key
        self._set(self._pad_lbl, text=head[0], fg=head[1])
        self._set(self._pad_src, text=detail[0], fg=detail[1])
        c = self._sticks_cv
        c.delete("all")
        pw, ph = S(65), S(62)  # cada pad, como en C2; el nudo de 18 px recorre ±(mitad - 12)
        inset, knob = S(8), S(9)
        for i, (sx, sy) in enumerate(((vals[0], vals[1]), (vals[2], vals[3]))):
            x0 = 1 + i * (pw + S(10))
            cx, cy = x0 + pw / 2, ph / 2
            th.round_rect(c, x0, 0, x0 + pw, ph - 1, S(8), fill=G1, outline=G2)
            c.create_line(x0 + inset, cy, x0 + pw - inset, cy, fill=G2)
            c.create_line(cx, inset, cx, ph - inset, fill=G2)
            px = cx + max(-1.0, min(1.0, sx)) * (pw / 2 - S(12))
            py = cy - max(-1.0, min(1.0, sy)) * (ph / 2 - S(12))
            moved = abs(sx) > 0.05 or abs(sy) > 0.05
            th.round_rect(
                c, px - knob, py - knob, px + knob, py + knob, S(5), fill=BLU if moved else MUT, outline=""
            )

    def _update_connect_panel(self, snap, banner_stage, banner_text, video_live, title, color, text) -> None:
        if video_live or banner_stage == "demo":
            if self._cp_mode:
                self._cp.place_forget()
                self._cp_mode = ""
            self._cp_panel.set_frozen(False)
            if self._video_fauna_chip.winfo_manager() != "place":  # la tarjeta tapaba el chip
                self._video_fauna_chip.place(x=S(16), y=S(52))
            return
        if snap is not None and snap.stage == "live":
            if self.cold_recovery_required(snap):
                mode = "recovery"
            else:
                mode = "video" if getattr(snap, "control_ready", False) else "connecting"
        elif (snap is not None and snap.stage in _LINK_STAGES) or (
            snap is None and banner_stage in _FLOW_STAGES
        ):
            mode = "connecting"
        else:
            mode = "idle"
            if banner_stage == "error" or (snap is not None and snap.stage == "error"):
                title = "NO SE PUDO CONECTAR"
        self._cp_mode = mode
        self._cp_panel.show_mode(mode)
        # Con menú o dock abiertos el centro se encoge y la tarjeta quedaría partida:
        # se sigue calculando su estado, pero solo se enseña cuando no hay panel.
        if self._menu_visible or getattr(self, "_sightings_open", False):
            if self._cp.winfo_manager():
                self._cp.place_forget()
            if self._video_fauna_chip.winfo_manager() != "place":
                self._video_fauna_chip.place(x=S(16), y=S(52))
        else:
            self._cp_panel.place(self._layout.connect_card, self._layout.video)
            self._video_fauna_chip.place_forget()  # la tarjeta lo taparía a medias
            if self._confirm_frame is not None:
                self._confirm_frame.lift()
        lost = snap is not None and snap.stage == "live" and (snap.link_age_s or 0) > 4
        self._cp_panel.set_frozen(snap is not None and snap.stage == "live" and not video_live and not lost)
        self._cp_panel.set_state(title, text, color)
        self._draw_stages(tuple(self.pipeline_states(snap, banner_stage, video_live).items()))
        self._draw_checklist(tuple(self.connection_checklist(snap, banner_stage)))

    def _draw_stages(self, states: tuple[tuple[str, bool], ...]) -> None:
        """Etapas del enlace en columnas: etiqueta y barra de 3 px, verdes al completarse."""
        if states == self._cp_stages_drawn:
            return
        self._cp_stages_drawn = states
        c = self._cp_stages
        c.delete("all")
        gap = S(12)
        width = c.winfo_width() if c.winfo_width() > 1 else S(_CARD_W)
        col = (width - gap * (len(states) - 1)) / len(states)
        for i, (name, ok) in enumerate(states):
            x = i * (col + gap)
            c.create_text(x, S(8), text=name, anchor="w", fill=GRN if ok else MUT, font=th.mono(10, "bold"))
            c.create_rectangle(x, S(20), x + col, S(23), fill=GRN if ok else G2, outline="")

    def _draw_checklist(self, items: tuple[tuple[str, str], ...]) -> None:
        """Una fila por paso con su icono: hecho, dato, atención o pendiente."""
        if items == self._cp_list_drawn:
            return
        self._cp_list_drawn = items
        c = self._cp_list
        c.delete("all")
        row = S(_CHECK_ROW)
        c.configure(height=row * len(items))  # 8 pasos, o 5 en la recuperación en frío
        width = c.winfo_width() if c.winfo_width() > 1 else S(_CARD_W)
        look = {"ok": ("check", GRN, TXT), "info": ("info", BLU, MUT), "warn": ("alert", AMB, AMB)}
        font = th.ui(11)
        for i, (item, state) in enumerate(items):
            icon, icon_color, fg = look.get(state, ("ring", MUT, MUT))
            y = i * row + row / 2
            th.draw_icon(c, icon, S(9), y, S(16), icon_color)
            c.create_text(
                S(28), y, text=th.elide(c, item, font, width - S(30)), anchor="w", fill=fg, font=font
            )

    # ==================================================================
    # HUD sobre el vídeo
    # ==================================================================
    def _box(self, x0, y0, x1, y1, *, outline: str = G2, fill: str = G0) -> None:
        # Caja opaca para lecturas: el punteado de antes ensuciaba el vídeo al escalarlo.
        th.round_rect(self.canvas, x0, y0, x1, y1, S(6), fill=fill, outline=outline, tags=_HUD)

    def _text(self, x, y, text, *, font, color=TXT, anchor="center", shadow: bool = True) -> None:
        c = self.canvas
        if shadow:  # halo negro de 1 px: se lee igual sobre cielo, nieve o asfalto
            for dx, dy in ((-1, -1), (1, -1), (-1, 1), (1, 1)):
                c.create_text(x + dx, y + dy, text=text, fill="#000000", anchor=anchor, font=font, tags=_HUD)
        c.create_text(x, y, text=text, fill=color, anchor=anchor, font=font, tags=_HUD)

    def _line(self, *pts, color: str = TXT, width: int = 1) -> None:
        c = self.canvas
        width = S(width)  # el grosor llega en píxeles de diseño
        c.create_line(*pts, fill="#000000", width=width + 2, tags=_HUD)
        c.create_line(*pts, fill=color, width=width, tags=_HUD)

    def toggle_detection(self) -> None:
        self.update_setting("detect", not self.settings["detect"])

    def open_sightings(self, select: int | None = None) -> None:
        """Abre el dock; con `select` deja elegido ese avistamiento (VER de la franja)."""
        self._sightings_open = True
        if self._cp_mode:  # igual que con el menú: el centro encogido partiría la tarjeta
            self._cp.place_forget()
        store = getattr(self, "sightings", None)
        items = store.list() if store is not None else []
        self._sightings_dock.refresh(items)
        if select is not None:
            self._sightings_dock.select_id(select)
        self._relayout()

    def close_sightings(self) -> None:
        self._sightings_open = False
        self._sightings_panel.place_forget()
        self._relayout()

    def _dispatch_dpad(self, event: str) -> None:
        """Una acción por contexto; con confirmación/Entry abiertos, el D-pad se ignora."""
        if event not in ("up", "down", "left", "right"):
            return
        if self._confirm_frame is not None:
            return
        try:
            if isinstance(self.root.focus_get(), tk.Entry):
                return
        except Exception:
            pass
        if self._menu_visible:
            try:
                self.menu.focus_move(event)
            except Exception:
                pass
            return
        if self._sightings_open:
            dock = self._sightings_dock
            if dock.detail:
                if event == "left":
                    dock.back()
                    self._mark_lockout_until = time.monotonic() + 0.6
                return
            if event == "up":
                dock.move(-1)
            elif event == "down":
                dock.move(1)
            elif event == "right":
                dock.open_detail()
            elif event == "left":
                dock.back()
                self._mark_lockout_until = time.monotonic() + 0.6
            return
        if getattr(self, "_cp", None) is not None and self._cp.winfo_ismapped():
            return  # tarjeta de conexión abierta
        if event == "up":
            self.toggle_detection()
        elif event == "right":
            self.open_sightings()
        elif event == "down":
            self.alert_strip.accept()
        elif event == "left" and time.monotonic() >= self._mark_lockout_until:
            self.mark()

    def mark(self) -> bool:
        """Avistamiento manual con el frame de la última inferencia o el último vídeo."""
        now = time.monotonic()
        if now < self._mark_lockout_until or now - self._mark_last < 1.5:
            return False
        self._mark_last = now
        det = getattr(self, "detection", None)
        result = det.latest_result() if det is not None and hasattr(det, "latest_result") else None
        if result is not None:
            rgb, width, height, boxes = result.rgb, result.w, result.h, list(result.boxes)
        else:
            with self._lock:
                fallback = self._pending_frame or self._last_rgb
            if fallback is None:
                self.toast("SIN VÍDEO", AMB)
                return False
            rgb, width, height = fallback
            boxes = []
        snap = self._snap
        osd = snap.osd if snap is not None else None
        pos = None
        if osd and osd.get("lat") is not None and osd.get("lon") is not None:
            pos = (osd["lat"], osd["lon"])
        store = getattr(self, "sightings", None)
        if store is None:
            self.toast("No se pudo marcar: almacén no disponible", RED_HI)
            return False
        try:
            store.save(
                rgb,
                width,
                height,
                boxes,
                conf=0.0,
                threshold=float(self.settings.get("detect_conf", 0.25)),
                pos=pos,
                height_m=osd.get("height_m") if osd else None,
                source="manual",
            )
        except Exception as exc:
            self.toast(f"No se pudo marcar: {exc}", RED_HI)
            return False
        self.toast("Guardando avistamiento…", MUT)
        return True

    def fauna_state(self) -> tuple[str, int, float, str]:
        """Estado del chip FAUNA: off · loading · idle · active · unavailable."""
        if not self.settings.get("detect", False):
            return ("off", 0, 0.0, "")
        det = getattr(self, "detection", None)
        if det is None:
            return ("off", 0, 0.0, "")
        reason = det.unavailable_reason()
        if reason:
            return ("unavailable", 0, 0.0, _fauna_reason(reason))
        result = det.latest_result()
        if result is None:
            return ("loading", 0, 0.0, "")
        if time.monotonic() - result.ts > 1.0:
            return ("unavailable", 0, 0.0, "DETECTOR DETENIDO")
        if not result.boxes:
            return ("idle", 0, result.ips, "")
        return ("active", len(result.boxes), result.ips, "")

    def _on_fauna(self) -> None:
        state = self.fauna_state()[0]
        if state == "unavailable":
            if self.detection is not None:
                self.detection.apply({**self.settings, "detect": True})
            self.toast("Reintentando la detección…", BLU)
            return
        self.toggle_detection()
        if self.settings["detect"]:
            self.toast("YOLO experimental: revisa cada aviso", AMB)
        else:
            self.toast("Detección apagada", MUT)

    def _set_threshold(self, percent: int) -> None:
        self.update_setting("detect_conf", max(0.05, min(0.95, round(int(percent) / 100.0, 2))))

    def _draw_detections(self, show: bool, now: float) -> None:
        """Cajas y etiquetas: items reutilizados; `confirmed` llega atómico con las cajas."""
        c = self.canvas
        det = self.detection
        boxes: list = []
        confirmed_idx: frozenset[int] = frozenset()
        if show and det is not None and self.settings["detect"] and not det.unavailable_reason():
            self._det_unavail = None
            result = det.latest_result() if hasattr(det, "latest_result") else None
            if result is not None:
                got, ts = result.boxes, result.ts
                confirmed_idx = result.confirmed
            else:
                got, ts, _ips = det.latest()
            self._det_held, held = hold_detections(self._det_held, got, ts, now)
            fw, fh = det.frame_wh
            cw, ch = self._canvas_wh
            boxes = boxes_to_canvas(held, fw, fh, cw, ch, bool(self.settings["video_fill"]))
        elif show and det is not None and self.settings["detect"]:
            self._det_unavail = self._det_unavail or now
        else:
            self._det_unavail = None
            self._det_held = ([], 0.0)
        cw, ch = self._canvas_wh
        protected = [
            (0, 0, S(250), S(40)),
            (max(0, cw - S(250)), 0, S(250), S(40)),
            (S(16), S(52), S(246), S(100)),
        ]
        taken: list = []
        font = th.mono(13)
        for i, (x1, y1, x2, y2, conf) in enumerate(boxes):
            if i == len(self._det_items):
                self._det_items.append(
                    (
                        c.create_rectangle(0, 0, 0, 0, outline=TXT, width=2, tags=_DET),
                        c.create_rectangle(0, 0, 0, 0, fill=G0, outline="", tags=_DET),
                        c.create_text(0, 0, anchor="w", fill=TXT, font=font, tags=_DET),
                    )
                )
            box, bg, lbl = self._det_items[i]
            confirmed = i in confirmed_idx
            style = ui_boxes.box_style(confirmed)
            text = ui_boxes.label_text(conf)
            width = int(tkfont.Font(root=c, font=font).measure(text) + S(12))
            lab_h = S(20)
            label_rect = ui_boxes.place_label(
                [
                    (int(x1), int(y1) - lab_h - S(4), width, lab_h),
                    (int(x1) + S(4), int(y1) + S(4), width, lab_h),
                    (int(x1), int(y2) + S(4), width, lab_h),
                ],
                taken,
                (0, 0, cw, ch),
                protected,
            )
            taken.append(label_rect)
            lx, ly, _lw, lh = label_rect
            c.coords(box, x1, y1, x2, y2)
            c.itemconfigure(box, outline=style["outline"], width=S(style["width"]))
            c.coords(bg, lx, ly, lx + width, ly + lh)
            c.coords(lbl, lx + S(4), ly + lh / 2)
            c.itemconfigure(lbl, text=text, fill=style["outline"])
            for item in (box, bg, lbl):
                c.itemconfigure(item, state="normal")
        for box, bg, lbl in self._det_items[len(boxes) : self._det_shown]:
            for item in (box, bg, lbl):
                c.itemconfigure(item, state="hidden")
        self._det_shown = len(boxes)
        c.tag_raise(_DET)

    def _drain_detection_events(self) -> None:
        """Nuevos encuentros → aviso + avistamiento con SU frame; merge → mejor foto."""
        det = getattr(self, "detection", None)
        if det is None:
            return
        events = []
        try:
            while not det.events.empty():
                events.append(det.events.get())
        except Exception:
            return
        if not events:
            return
        new = [event for event in events if event.kind == "new"]
        saved: list[int] = []
        for event in new:
            try:
                sid = self._save_event(event)
                saved.append(sid)
                self._encounter_saved[event.encounter_id] = sid
            except Exception as exc:
                self.ui_log(f"avistamiento: {exc}", logging.ERROR)
        for event in (item for item in events if item.kind == "merge"):
            try:
                sid = self._encounter_saved.get(event.encounter_id)
                if sid is not None and getattr(self, "sightings", None) is not None:
                    self.sightings.update_best(sid, event.rgb, event.w, event.h, event.boxes, event.best_conf)
            except Exception as exc:
                self.ui_log(f"avistamiento (mejor foto): {exc}", logging.ERROR)
        if not new:
            return
        try:
            alert_fx.alert(
                self._gamepad,
                sound=bool(self.settings.get("detect_sound", True)),
                vibration=bool(self.settings.get("detect_vibration", True)),
            )
        except Exception as exc:
            self.ui_log(f"aviso de fauna: {exc}", logging.WARNING)
        try:
            self.alert_strip.show_fauna(new, saved)
        except Exception as exc:
            self.ui_log(f"franja de fauna: {exc}", logging.WARNING)

    def _save_event(self, event) -> int:
        store = getattr(self, "sightings", None)
        if store is None:
            raise RuntimeError("almacén de avistamientos no disponible")
        height = self._snap.osd.get("height_m") if self._snap is not None and self._snap.osd else None
        return store.save(
            event.rgb,
            event.w,
            event.h,
            event.boxes,
            conf=event.best_conf,
            threshold=float(self.settings.get("detect_conf", 0.25)),
            pos=event.pos,
            height_m=height,
            source="auto",
        )

    def _drain_sighting_results(self) -> None:
        """Resultado del guardado: toast verde o aviso rojo; refresca el dock si está abierto."""
        store = getattr(self, "sightings", None)
        if store is None:
            return
        drained = False
        for _ in range(16):
            try:
                result = store.results.get_nowait()
            except Exception:
                break
            drained = True
            if isinstance(result, Sighting):
                if result.source == "manual":
                    gps = "sin GPS" if result.lat is None else "foto y GPS guardados"
                    self.toast(f"#{result.id:03d} marcado · {gps}", GRN)
                else:
                    seen = getattr(self, "_sighting_toasted", None)
                    if seen is None:
                        seen = self._sighting_toasted = set()
                    if (result.session, result.id) not in seen:  # una mejor foto no vuelve a avisar
                        seen.add((result.session, result.id))
                        gps = "foto, sin GPS" if result.lat is None else "foto y GPS"
                        self.toast(f"#{result.id:03d} guardado · {gps}", GRN)
            else:
                message = getattr(result, "message", str(result))
                self.ui_log(f"avistamiento no guardado: {message}", logging.ERROR)
                self.toast(f"No se pudo guardar: {message}", RED_HI)
        if drained and self._sightings_open:  # sin novedades no se relee el disco en cada tick
            self._sightings_dock.refresh(store.list())

    def _draw_hud(self, snap, video_live: bool, fps: float) -> None:
        c = self.canvas
        cw = max(320, c.winfo_width() or CANVAS_W)
        ch = max(180, c.winfo_height() or CANVAS_H)
        now = time.monotonic()
        # Sin cambios visibles no se borra ni recrea el centenar de items del HUD (en hover es lo normal).
        osd = snap.osd if snap is not None else None
        rec = snap is not None and snap.recording and self._rec_since
        key = (
            cw,
            ch,
            video_live,
            round(fps),
            self._video_res[1],
            self.settings["hud"],
            int(now - self._rec_since) if rec else None,
            None if snap is None or snap.heading_deg is None else round(snap.heading_deg * 2),
            (round(float(osd.get("roll", 0.0)) * 2), round(float(osd.get("pitch", 0.0)) * 2))
            if osd
            else None,
            warning_message(snap, int(self.settings["batt_land_soc"])),
            (self._toast_text, self._toast_color) if self._toast_text and now < self._toast_until else None,
        )
        if key == self._hud_key:
            return
        self._hud_key = key
        c.delete(_HUD)

        # Esquinas del visor (neutras: solo enmarcan).
        m, arm = S(14), S(24)
        for x, y, dx, dy in ((m, m, 1, 1), (cw - m, m, -1, 1), (m, ch - m, 1, -1), (cw - m, ch - m, -1, -1)):
            self._line(x, y + dy * arm, x, y, x + dx * arm, y, color=MUT, width=2)

        if video_live:
            h = self._video_res[1]
            label = f"{h}p · {fps:.0f} fps" if h else f"{fps:.0f} fps"
            self._box(m + S(10), m + S(8), m + S(18) + S(8) * len(label), m + S(30))
            self._text(m + S(14), m + S(19), label, font=th.mono(10), color=TXT, anchor="w", shadow=False)
        if snap is not None and snap.recording and self._rec_since:
            label = f"● REC {fmt_clock(now - self._rec_since)}"
            self._box(
                cw - m - S(22) - S(8) * len(label),
                m + S(8),
                cw - m - S(10),
                m + S(30),
                outline=th.RED_LINE,
                fill=th.RED_BG,
            )
            self._text(
                cw - m - S(16),
                m + S(19),
                label,
                font=th.mono(10, "bold"),
                color=RED_HI,
                anchor="e",
                shadow=False,
            )

        if self.settings["hud"] and video_live and snap is not None:
            if snap.heading_deg is not None:
                self._draw_heading(cw // 2, S(30), min(S(230), cw // 4), snap.heading_deg)
            if snap.osd:
                self._draw_horizon(cw // 2, ch // 2, cw, ch, snap.osd)

    def _draw_heading(self, cx: int, cy: int, half: int, heading: float) -> None:
        ppd = half / 60.0
        base = math.floor(heading)
        for deg in range(base - 60, base + 61):
            if deg % 5:
                continue
            dx = (deg - heading) * ppd
            if abs(dx) > half - S(8):
                continue
            x = cx + dx
            major = deg % 15 == 0
            self._line(x, cy + S(15), x, cy + S(5 if major else 10), color=TXT if major else MUT)
            if deg % 30 == 0:
                d = deg % 360
                label = {0: "N", 90: "E", 180: "S", 270: "O"}.get(d, f"{d}")
                cardinal = d % 90 == 0
                self._text(
                    x,
                    cy - S(5),
                    label,
                    font=th.head(11) if cardinal else th.mono(10),
                    color=TXT if cardinal else MUT,
                )
        self.canvas.create_polygon(
            cx - S(7),
            cy + S(17),
            cx + S(7),
            cy + S(17),
            cx,
            cy + S(7),
            fill=TXT,
            outline="#000000",
            tags=_HUD,
        )
        label = f"{heading:03.0f}° {compass_label(heading)}"
        self._box(cx - S(46), cy + S(20), cx + S(46), cy + S(42))
        self._text(cx, cy + S(31), label, font=th.mono(10, "bold"), color=TXT, shadow=False)

    def _draw_horizon(self, cx: int, cy: int, cw: int, ch: int, osd: dict) -> None:
        roll = float(osd.get("roll", 0.0))
        pitch = float(osd.get("pitch", 0.0))
        rad = math.radians(-roll)
        cos, sin = math.cos(rad), math.sin(rad)
        ppd = ch / 90.0

        def seg(offset_deg: float, x_in: float, x_out: float, width: int, label: str = "") -> None:
            dy = offset_deg * ppd
            if abs(dy) > ch * 0.42:
                return
            for sgn in (-1, 1):
                pts = []
                for along in (x_in, x_out):
                    a = sgn * along
                    pts += [cx + a * cos + dy * sin, cy + a * sin - dy * cos]
                self._line(*pts, width=width)
            if label:
                a = x_out + S(16)
                self._text(cx + a * cos + dy * sin, cy + a * sin - dy * cos, label, font=th.mono(10))

        length = min(cw * 0.22, S(230))
        seg(-pitch, S(60), length, 2)  # horizonte (hueco central para la retícula)
        for step in (-20, -10, 10, 20):
            seg(step - pitch, S(34), S(70), 2, f"{abs(step)}")
        # Retícula fija del dron.
        a, b, d = S(48), S(20), S(10)
        wings = (cx - a, cy, cx - b, cy, cx - d, cy + d, cx, cy, cx + d, cy + d, cx + b, cy, cx + a, cy)
        self._line(*wings, width=2)
        # En caja, como el rumbo: suelta se pegaba a las rayas de la escala de cabeceo.
        self._box(cx - S(68), cy + S(19), cx + S(68), cy + S(37))
        self._text(cx, cy + S(28), f"R {roll:+.0f}°  P {pitch:+.0f}°", font=th.mono(10), shadow=False)

    def _draw_warning(self, cw: int, snap) -> None:
        msg, color, lost = warning_message(snap, int(self.settings["batt_land_soc"]))
        if not msg:
            return
        fill, _line, fg = th.TONES[th.TONE_OF[color]]
        y = S(104)
        if lost:  # lo más grave: banda a todo el ancho, más alta y con letra mayor
            self._box(S(16), y - S(24), cw - S(16), y + S(24), outline=fg, fill=fill)
            self._text(cw // 2, y, msg, font=th.head(17), color=fg, shadow=False)
            return
        # Ancho medido, no estimado por letras: los avisos largos se salían de la caja.
        half = min(cw // 2 - S(8), self._warn_font.measure(msg) // 2 + S(20))
        self._box(cw // 2 - half, y - S(18), cw // 2 + half, y + S(18), outline=fg, fill=fill)
        self._text(cw // 2, y, msg, font=th.head(13), color=fg, shadow=False)

    # ==================================================================
    def run(self) -> None:
        self.root.mainloop()
