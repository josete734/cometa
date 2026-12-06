"""Unified DJI Neo 1 flight, WLM 0x51, telemetry, and live HEVC session loop.

Ports the live-verified engine from josete734/console@cab0abb/tools/dji-neo/neo.py:
  1. SWUDP HELLO -> wait SYN ACK (09 80 / 0f 80) + SO_RCVBUF = 16 MB
  2. 8-frame INIT sequence (critical)
  3. Live 20-byte drone serial discovery -> wrapped WLM 0x51/0x02 + 0x06(serial) + 0x08(serial)
  4. Continuous loop:
       - RX pump (256 pkts/tick) -> VideoStream -> VideoWorker + OSD/Batt/Gimbal/Home/FC ACK
       - Downlink ACK type-4 @ 30 Hz (vid_seq / tel_seq)
       - HELLO keepalive @ 2 Hz
       - WLM 0x51/0x13 @ 5 Hz
       - Camera start CAM_B5 (one-shot) + CAM_D8/E8/EB @ 3 Hz (NEVER 0x02/0xB3!)
       - Flight mode Manual 0x03/0xF9 @ 10 Hz
       - Authority/GPS 0x03/0x20 @ 1 Hz
       - Mode 2 sticks 0x01/0x0A @ 20 Hz with real ms timestamp + safe throttle-min landing
       - Gimbal pitch velocity 0x04/0x01 @ 10 Hz when requested
"""

from __future__ import annotations

import ctypes
import queue
import re
import secrets
import sys
import threading
import time
from collections import Counter
from collections.abc import Callable
from dataclasses import dataclass, field
from pathlib import Path

from . import _clock, media
from .duml import DumlPacket, parse_frames
from .flight import (
    AUTO_FLY,
    CAM_KEEPALIVE,
    CAM_ONESHOT,
    CH_CENTER,
    CH_MAX,
    CH_MIN,
    COMMITTED_WLM_MODES,
    CONFIRM_LANDING,
    DEFAULT_WLM_MODES,
    FORCE_LANDING,
    GOHOME,
    GOHOME_STATE,
    INIT_FRAMES,
    MODE_MANUAL,
    NEUTRAL_STICKS,
    OWN_WLM_DEVICE_ID,
    THROTTLE_MIN_STICKS,
    apply_deadzone,
    authority_frame,
    axis,
    beacon_flags,
    beacon_modes,
    capability_query_frame,
    decode_battery,
    decode_gimbal,
    decode_home_point,
    decode_osd,
    drone_device_id,
    drone_peer_hash,
    drone_serial,
    funcctrl_frame,
    gimbal_abs_angle_frame,
    gimbal_control_frame,
    gimbal_seek_speed,
    link_state,
    mode2_to_channels,
    mode_follow_reply_frame,
    mode_frame,
    own_presence_frame,
    parse_mode_follow_request,
    stick_frame,
    sub02_frame,
    sub06_frame,
    sub08_frame,
    sub13_frame,
    switch_ack_frame,
    switch_completion_frame,
    switch_request_frame,
    wifi_keyframe_request,
    wlm_link_report_frame,
    wlm_wifi_report_frame,
    wrap_5101,
)
from .sticks import (
    BUTTON_NAMES,
    XINPUT_B,
    XINPUT_BACK,
    XINPUT_DPAD_DOWN,
    XINPUT_DPAD_LEFT,
    XINPUT_DPAD_RIGHT,
    XINPUT_DPAD_UP,
    XINPUT_START,
    XINPUT_Y,
    GamepadReading,
)
from .telemetry import (
    TelemetryCsv,
    distance_to_home_m,
    fmt_clock,
    heading_deg,
    horizontal_speed_ms,
    vertical_speed_ms,
)
from .udp import DRONE_IP, DRONE_PORT, T_STAT, T_VIDEO, Link, PcapWriter
from .video import VideoStream, VideoWorker

BASE_GAIN = 0.60
SPORT_GAIN = 1.0  # recorrido completo del stick, como el modo S de DJI Fly
LAND_MAX_SECS = 15.0
LINK_LOST_TIMEOUT_S = 4.0
TAKEOFF_RETRY_S = 0.6
TAKEOFF_RETRY_WINDOW_S = 4.0
VIDEO_STALL_S = 3.0
KEYFRAME_MIN_INTERVAL_S = 6.0
# Keyframe por pérdida: >=3 frames incompletos en ~1 s, con freno para no
# inundar de IDR un enlace que ya va mal.
AUTO_KF_ON_LOSS = True
KEYFRAME_LOSS_DROPS = 3
KEYFRAME_LOSS_MIN_INTERVAL_S = 3.0
KEYFRAME_LOSS_MAX_PER_30S = 5
# Petición de IDR descartada por la ventana llena (misma causa que la pérdida):
# se reintenta a los 100 ms en vez de esperar al siguiente freno de 3-6 s.
KEYFRAME_RETRY_S = 0.1
# Fallos seguidos calculando sticks antes de abortar la sesión (~1 s a 20 Hz).
STICK_FAIL_LIMIT = 20
# Ningún control armado entra hasta demostrar 250 ms de ejes/gatillos/botones en reposo.
NEUTRAL_ARM_DELAY_S = 0.25
# ATERRIZAR YA desde tecla F y Vista (Back) exige mantener 1 s (la pantalla ya lo hacía).
FORCE_LAND_HOLD_S = 1.0
# Reconexión: si el dron calla más de RESYNC_AFTER_S, se negocia una sesión SWUDP
# nueva (SYN) cada RESYNC_RETRY_S; cada intento bloquea como mucho ~1 s, con el
# downlink ya muerto y los sticks a neutral.
AUTO_RESYNC = True
RESYNC_AFTER_S = 6.0
RESYNC_RETRY_S = 2.0
RF_PROBE_PERIOD_S = 5.0
# Dron en tierra y callado tanto tiempo = apagado o fuera de alcance: se cierra la
# sesión (en vuelo nunca). Log real 2026-12-04: 5 min de sesión zombi tras apagarlo.
DRONE_GONE_TIMEOUT_S = 20.0
BATT_AUTO_LAND_SOC = 12
GEOFENCE_ALT_M = 60.0
GEOFENCE_DIST_M = 60.0
# Sin un paquete de vídeo y con STAT corto tanto tiempo = arranque en frío fallido (s01 10:35 y
# s05 12:07 del 2026-12-05); las sesiones buenas reciben vídeo en ~0,1 s.
NO_VIDEO_WARN_S = 15.0
# Tramas que llevan el serial del dron (4 capturas del 2026-12-05 + 0x51/0x08 de flight.drone_serial):
# su payload no va a `[duml] nuevo`, porque los logs viajan a otros agentes para diagnóstico.
SERIAL_FRAMES = frozenset({(0x51, 0x01), (0x51, 0x08), (0x51, 0x13), (0x07, 0x94)})
POSITION_FRAMES = frozenset({(0x03, 0x43), (0x03, 0x44)})  # OSD y home point: lat/lon, no se vuelcan
_SERIAL_TEXT = re.compile(rb"[0-9A-Z]{14,}")  # un serial DJI en ASCII: 14+ mayúsculas y cifras seguidas


def duml_dump(cmd_set: int, cmd_id: int, payload: bytes, serial: bytes | None) -> str:
    """Lo que se escribe en el log de una trama nueva: su inicio en hex, nunca el serial ni la posición."""
    if (
        cmd_set == 0x51  # todo WLM: 0x51/0x34 no estaba en la lista y volcó el serial (2026-12-06)
        or (cmd_set, cmd_id) in SERIAL_FRAMES
        or (serial and serial in payload)
        or _SERIAL_TEXT.search(payload)
    ):
        return "lleva el serial, no se vuelca"
    if (cmd_set, cmd_id) in POSITION_FRAMES:
        return "lleva la posición, no se vuelca"
    return payload[:32].hex()


_AXIS_SIDES = ("stick izquierdo", "stick izquierdo", "stick derecho", "stick derecho")


def neutral_culprit(buttons: int, axes: tuple[float, float, float, float, float]) -> str:
    """Lo primero que impide confirmar el neutral, como orden («suelta B», «centra el stick derecho»)."""
    for mask, name in BUTTON_NAMES:
        if buttons & mask:
            return f"suelta {name}"
    for side, v in zip(_AXIS_SIDES, axes[:4], strict=True):
        if abs(v) > 0.25:
            return f"centra el {side}"
    return "suelta los gatillos" if abs(axes[4]) > 0.25 else ""


# SetThreadExecutionState: evitar que Windows duerma/apague la pantalla en vuelo.
_ES_CONTINUOUS = 0x80000000
_ES_SYSTEM_REQUIRED = 0x00000001
_ES_DISPLAY_REQUIRED = 0x00000002


@dataclass
class SessionSnapshot:
    stage: str = "idle"
    method: str = ""
    status_text: str = "Desconectado"
    takeoff_refusal: str = ""  # motivo del último DESPEGAR rechazado; status_text lo pisa el lazo
    error: str = ""
    serial_hex: str = ""
    authority: str | None = None
    dry: bool = False
    awaiting_neutral: bool = False
    neutral_culprit: str = ""
    landing_active: bool = False
    flew_this_session: bool = False
    sport_mode: bool = False
    gain: float = BASE_GAIN
    pad_connected: bool = False
    back_hold: float = 0.0  # 0..1, progreso de mantener Vista (Back) para ATERRIZAR YA
    osd: dict | None = None
    batt: dict | None = None
    gimbal: dict | None = None
    home: dict | None = None
    fc_ack: tuple[int, float] | None = None
    tx_packets: int = 0
    rx_packets: int = 0
    retransmits: int = 0
    tx_errors: int = 0
    link_age_s: float | None = None
    session_age_s: float | None = None
    osd_age_s: float | None = None
    video_packets: int = 0
    video_kept: int = 0
    video_dropped: int = 0
    video_skipped: int = 0
    video_synced: bool = False
    video_decoded: int = 0
    video_decode_errors: int = 0
    last_sticks: tuple[int, int, int, int] = field(default_factory=lambda: NEUTRAL_STICKS)
    # Derivados para el HUD (telemetry.py).
    speed_ms: float | None = None
    vspeed_ms: float | None = None
    dist_home_m: float | None = None
    heading_deg: float | None = None
    flight_time_s: float | None = None
    recording: bool = False
    csv_active: bool = False  # hay un CSV de telemetría abierto y escribiéndose
    # Segundos desde que el piloto pidió aterrizar/RTH y desde que venció la ventana de
    # descenso con motores en marcha (None = nunca): el HUD no se pisa con el modo del FC.
    pilot_descent_age_s: float | None = None
    descent_timeout_age_s: float | None = None

    @property
    def control_ready(self) -> bool:
        return (
            self.stage == "live"
            and bool(self.serial_hex)
            and self.authority == "granted"
            and self.osd is not None
            and self.osd_age_s is not None
            and 0.0 <= self.osd_age_s <= LINK_LOST_TIMEOUT_S
        )


class NeoSession:
    """Background session managing SWUDP, WLM 0x51, flight control, telemetry, and HEVC video."""

    def __init__(
        self,
        *,
        ip: str = DRONE_IP,
        port: int = DRONE_PORT,
        dry: bool = False,
        gain: float = BASE_GAIN,
        bind_ip: str | None = None,
        gamepad_provider: Callable[[], GamepadReading | None] | None = None,
        keyboard_axes_provider: Callable[[], tuple[float, float, float, float, float]] | None = None,
        on_frame: Callable[[bytes, int, int], None] | None = None,
        on_log: Callable[[str], None] | None = None,
        record_path: str | Path | None = None,
        link: Link | None = None,
        link_probe: Callable[[], dict | None] | None = None,
        method: str = "",
    ):
        self.link = link if link is not None else Link(ip, port, bind_ip=bind_ip)
        self.dry = dry
        self.method = method
        self.base_gain = max(0.1, min(1.0, float(gain)))
        self.sport_mode = False
        self.gamepad_provider = gamepad_provider
        self.keyboard_axes_provider = keyboard_axes_provider
        self.on_log = on_log

        self._on_frame = on_frame
        self.video_stream = VideoStream(wait_keyframe=True)
        self.video_worker = VideoWorker(
            on_frame=self._emit_frame,
            codec="hevc",
            drop_sei=True,
            record_path=record_path,
        )

        self._lock = threading.RLock()
        self._stop_event = threading.Event()
        self._thread: threading.Thread | None = None

        self.stage = "idle"
        self.status_text = "Desconectado"
        self._takeoff_refusal = ""
        self.error = ""
        self.serial: bytes | None = None
        self.authority: str | None = None
        self._beacon_modes: bytes | None = None
        self.osd: dict | None = None
        self._osd_at = 0.0
        self.batt: dict | None = None
        self.gimbal: dict | None = None
        self.home: dict | None = None
        self.fc_ack: tuple[int, float] | None = None

        self._dseq = 0xE600
        self._wdseq = 1
        self._sub_ctr = 2
        self._kf_ssfn = 0
        self._peer_id: bytes | None = None
        self._peer_hash: int | None = None
        self._reset_wlm_state()

        self._landing_active = False
        self.flew_this_session = False  # el dron voló en esta sesión; el resync no lo borra
        self._landing_deadline = 0.0
        self._landing_saw_motors = False
        # Cancelaciones del piloto (gas arriba) de un descenso: la batería no rearma hasta bajar
        # 4 puntos más (o ≤ 6 %) ni la geocerca hasta volver dentro; en tierra caducan.
        self._batt_cancel_soc: int | None = None
        self._geo_cancelled = False
        self._geo_last_dist: float | None = None  # última distancia a home medida (huecos de resync)
        self._pilot_descent_at = 0.0
        self._descent_timeout_at = 0.0
        self._pad_connected = False
        self._pad_slot: int | None = None
        self._prev_buttons = 0
        # Retención de Vista (Back) para ATERRIZAR YA; reloj inyectable en tests.
        self._back_since = 0.0
        self._back_last_sample = 0.0
        self._back_fired = False
        self._back_hold = 0.0
        self._clock: Callable[[], float] | None = None
        # D-pad por flanco para la UI: (monotonic, "up|down|left|right"), tope 64.
        self.dpad_events: queue.Queue[tuple[float, str]] = queue.Queue(maxsize=64)
        self._awaiting_neutral = False
        self._neutral_culprit = ""
        self._neutral_since = 0.0
        self._gimbal_was_moving = False
        # (objetivo°, límite monotonic, pitch medido al empezar, inicio monotonic)
        self._gimbal_seek: tuple[float, float, float | None, float] | None = None
        self._last_sticks = NEUTRAL_STICKS

        # Reintento de despegue (neo-control: AUTO_FLY hasta que el FC actúe).
        self._takeoff_deadline = 0.0
        self._next_takeoff = 0.0
        self._takeoff_tries = 0
        self._flight_t0: float | None = None
        self._motor_off_since = 0.0
        # Resumen por vuelo y de sesión (solo para el log).
        self._flight_stats: dict | None = None
        self._flights = 0
        # Censo DUML: cuántas tramas de cada (origen, destino, set, id) manda el dron.
        self._duml_seen: Counter[tuple[int, int, int, int]] = Counter()
        self._flight_total_s = 0.0
        self._session_t0 = 0.0
        self._soc_step: int | None = None
        self._gps_ok: bool | None = None
        self._osd_prev: tuple | None = None

        # Diagnóstico / log en vivo.
        self._logged = set()
        self._last_decoded = 0
        self._last_decoded_ts = 0.0
        self._last_decode_errors = 0
        self._last_keyframe_req = 0.0
        self._kf_retry_at = 0.0  # >0: petición descartada por ventana llena, pendiente
        self._kf_retry_reason = ""
        self._kf_loss_times: list[float] = []
        self._drop_mark = 0
        self._drop_mark_t = 0.0
        self._qdrop_mark = 0
        self._last_cb_errors = 0
        self._last_rx_resets = 0
        self._stick_fails = 0
        self.resyncs = 0
        self._next_resync = 0.0
        self._resync_fails = 0
        self._loop_errors: set[str] = set()
        # Sonda de radio (Wi-Fi: señal/canal) en su propio hilo; nunca en el loop.
        self.link_probe = link_probe
        self._rf: tuple[float, dict] | None = None
        self._link_down_logged = False
        self._next_hb = 0.0
        self._hb_stat: tuple[int, float] | None = None  # (STAT contados, instante) del [hb] anterior
        self._awake = False
        self._csv: TelemetryCsv | None = None
        self._csv_next = 0.0
        self._media_lock = threading.Lock()
        self._media_chunks: list[media.Chunk] = []
        self._media_event = threading.Event()
        self._media_seq = 0

        # Seguridad configurable.
        self.batt_land_soc = BATT_AUTO_LAND_SOC
        self.geofence_alt_m = GEOFENCE_ALT_M
        self.geofence_dist_m = GEOFENCE_DIST_M
        self.geofence_land = False
        self._last_geo_warn = -1e9  # primer aviso inmediato
        self.expo = 0.0
        self.deadzone = 0.08
        self.invert: tuple[bool, bool, bool, bool] = (False, False, False, False)
        self.control_mode = 2

        # Pending discrete actions pushed from UI/keyboard threads.
        self._pending_actions: list[str] = []

        self.link.on_packet = self._on_packet

    def _log(self, msg: str) -> None:
        if self.on_log is not None:
            try:
                self.on_log(msg)
            except Exception:
                pass

    def _once(self, key: str, msg: str) -> None:
        if key not in self._logged:
            self._logged.add(key)
            self._log(msg)

    def _emit_frame(self, rgb: bytes, w: int, h: int) -> None:
        self._once("first_frame", f"[video] primer frame decodificado {w}x{h}")
        if self._on_frame is not None:
            try:
                self._on_frame(rgb, w, h)
            except Exception as exc:  # el hilo de vídeo sigue, pero una pantalla en negro deja rastro
                why = f"{type(exc).__name__}: {exc}"
                self._once("frame_cb_error", f"[video] no se puede mostrar el frame ({why})")

    def _on_media_frame(self, payload: bytes) -> None:
        env = media.envelope_subtype(payload)
        if env is None:
            return
        sub, seq = env
        if seq != self._media_seq:
            return
        if sub == media.SUB_STATE:
            with self._lock:
                dseq = self._next_dseq()
            self.link.send(DumlPacket(0x02, 0x01, dseq, 0x40, 0x00, 0x27, media.build_proceed(seq)).encode())
            self._log("[media] state del dron → proceed")
            return
        if sub == media.SUB_REPLY:
            chunk = media.parse_chunk(payload)
            if chunk is None:
                return
            with self._media_lock:
                self._media_chunks.append(chunk)
                if chunk.final:
                    self._media_event.set()

    def request_media_list(self, timeout: float = 4.0) -> list[media.MediaFile]:
        """Pide la lista de medios por DUML (0x00/0x26) y descarga los chunks 0x27."""
        with self._lock:
            seq = self._next_dseq()
        with self._media_lock:
            self._media_seq = seq
            self._media_chunks = []
            self._media_event.clear()
        query = media.build_list_query(seq)
        if self.link.send(DumlPacket(0x02, 0x01, seq, 0x40, 0x00, 0x26, query).encode()) is None:
            raise RuntimeError("no se pudo enviar la consulta de medios")
        # Sin pump aquí: lo hace el hilo de sesión (_on_packet no es reentrante).
        got = self._media_event.wait(timeout)
        # Liberar SIEMPRE el slot (si no, el dron deja de responder a medios).
        try:
            with self._lock:
                dseq = self._next_dseq()
            self.link.send(DumlPacket(0x02, 0x01, dseq, 0x40, 0x00, 0x27, media.build_release(seq)).encode())
        except Exception:
            pass
        with self._media_lock:
            chunks = list(self._media_chunks)
        if not chunks:
            raise RuntimeError("el dron no devolvió la lista de medios")
        blob, count, total = media.assemble(chunks)
        files = media.decode_records(blob, count, total)
        self._log(f"[media] {len(files)} archivo(s) · final={got} · {total} B de manifiesto")
        return files

    def _track_flight_time(self, motor_on: bool) -> None:
        """Contador de vuelo: arranca con motores en marcha, para 3 s después."""
        now = time.monotonic()
        if motor_on:
            if self._flight_t0 is None:
                self._flight_t0 = now
                soc = self.batt.get("soc") if self.batt else None
                self._flight_stats = {"alt": 0.0, "dist": 0.0, "speed": 0.0, "soc0": soc}
                self._log(
                    f"[vuelo] motores en marcha: vuelo #{self._flights + 1} iniciado"
                    + (f" con batería {soc}%" if soc is not None else "")
                )
            self._motor_off_since = 0.0
        elif self._flight_t0 is not None:
            if not self._motor_off_since:
                self._motor_off_since = now
            elif now - self._motor_off_since > 3.0:
                duration = self._motor_off_since - self._flight_t0
                self._flight_t0 = None
                self._motor_off_since = 0.0
                self._flights += 1
                self._flight_total_s += duration
                self._log(self._flight_summary(duration))
                self._flight_stats = None

    def _update_flight_stats(self) -> None:
        st = self._flight_stats
        if st is None or self.osd is None:
            return
        st["alt"] = max(st["alt"], float(self.osd.get("height_m", 0.0)))
        dist = distance_to_home_m(self.osd, self.home)
        if dist is not None:
            st["dist"] = max(st["dist"], dist)
        speed = horizontal_speed_ms(self.osd)
        if speed is not None:
            st["speed"] = max(st["speed"], speed)

    def _flight_summary(self, duration: float) -> str:
        st = self._flight_stats or {}
        parts = [
            f"[vuelo] resumen vuelo #{self._flights}: {fmt_clock(duration)}",
            f"alt máx {st.get('alt', 0.0):.1f} m",
            f"dist máx {st.get('dist', 0.0):.0f} m",
            f"vel máx {st.get('speed', 0.0) * 3.6:.1f} km/h",
        ]
        soc0 = st.get("soc0")
        soc1 = self.batt.get("soc") if self.batt else None
        if soc0 is not None and soc1 is not None:
            parts.append(f"batería {soc0}→{soc1}% (−{max(0, soc0 - soc1)})")
        return " · ".join(parts)

    def _track_battery(self, batt: dict) -> None:
        """Una línea de log por cada 10 % de batería (sube o baja)."""
        step = int(batt.get("soc", 0)) // 10
        if self._soc_step is not None and step != self._soc_step:
            self._log(f"[batería] {batt['soc']}% · {batt.get('voltage_mv', 0) / 1000:.2f} V")
        self._soc_step = step

    def _track_gps(self, osd: dict) -> None:
        ok = int(osd.get("sats", 0)) >= 6
        if ok != self._gps_ok:
            if self._gps_ok is not None or not ok:
                self._log(
                    f"[gps] {osd.get('sats', 0)} satélites: "
                    + ("señal suficiente para home point/RTH" if ok else "señal débil, sin RTH fiable")
                )
            self._gps_ok = ok

    def _track_osd(self, osd: dict) -> None:
        """Solo cambios: modo de vuelo, motivo de no-arranque, RTH y petición de aterrizar."""
        cur = (
            osd.get("flyc_state_name"),
            osd.get("start_fail_reason", 0),
            osd.get("gohome_state", 0),
            osd.get("batt_req_land", False),
            osd.get("gohome_landing_reason", 0),
        )
        prev, self._osd_prev = self._osd_prev, cur
        if prev is None or cur == prev:
            return  # el primer OSD ya sale en [tel] primer OSD
        if cur[0] != prev[0]:
            self._log(f"[modo] {prev[0]} → {cur[0]}")
        if cur[1] != prev[1] and cur[1]:
            self._log(f"[vuelo] fallo de arranque: {osd.get('start_fail_text')} (0x{cur[1]:02x})")
        if cur[2] != prev[2]:
            names = f"{GOHOME_STATE.get(prev[2], '?')} → {GOHOME_STATE.get(cur[2], '?')}"
            self._log(f"[rth] gohome_state {prev[2]} → {cur[2]} ({names}, nombres sin verificar en el Neo)")
        if cur[3] and not prev[3]:
            self._log("[seguridad] el dron pide aterrizar por batería")
        if cur[4] != prev[4] and cur[4]:
            self._log(f"[rth] motivo del FC: 0x{cur[4]:02x} (byte 37 del OSD, sin tabla verificada)")

    def _stay_awake(self) -> None:
        if sys.platform != "win32" or self._awake:
            return
        try:
            ctypes.windll.kernel32.SetThreadExecutionState(
                _ES_CONTINUOUS | _ES_SYSTEM_REQUIRED | _ES_DISPLAY_REQUIRED
            )
            self._awake = True
        except Exception:
            pass

    def _allow_sleep(self) -> None:
        if sys.platform != "win32" or not self._awake:
            return
        try:
            ctypes.windll.kernel32.SetThreadExecutionState(_ES_CONTINUOUS)
        except Exception:
            pass
        self._awake = False

    def _reset_wlm_state(self) -> None:
        """Reinicia el estado transaccional WLM (inicio o resync SWUDP)."""
        # Arranque en frío: el dron anuncia SDR (01 01 01) y hay que pedirle el servicio Wi-Fi. Solo
        # entonces se usa la negociación nueva (sacada del SDK, sin probar en el dron el 2026-12-06);
        # con el enlace ya en Wi-Fi todo va como en la 1.7.1, con las tramas capturadas.
        self._cold = False
        self._cold_ctr = 0
        self._wlm_nonce = secrets.randbelow(0xFFFF) + 1
        self._wlm_modes: tuple[int, int, int, int, int] = DEFAULT_WLM_MODES
        self._beacon_flags: int | None = None
        self._saw_0794 = False
        self._sent_0794_reports = False
        self._pending_follow_reply: bytes | None = None
        self._presences_sent = 0
        self._cap_query_sent = False
        self._cap_query_done = False
        self._cap_query_at = 0.0
        self._switch_trigger_seq: int | None = None
        self._switch_next_trigger_at = 0.0
        self._switch_triggers_sent = 0
        self._switch_prepare_ack: bytes | None = None
        self._switch_comp_seq: int | None = None
        self._switch_comp_sent = 0
        self._switch_next_comp_at = 0.0
        self._switch_own_acked = False
        self._switch_result_ack: bytes | None = None
        self._switch_peer_done = False
        self._switch_committed = False
        self._need_post_switch_init = False

    def _next_dseq(self) -> int:
        v = self._dseq
        self._dseq = (self._dseq + 1) & 0xFFFF
        return v

    def _send_wrapped(
        self,
        inner: bytes,
        *,
        destination_hash: int = 0xFFFFFFFF,
        critical: bool = False,
    ) -> int | None:
        with self._lock:
            seq = self._wdseq
            self._wdseq = (self._wdseq + 1) & 0xFFFFFFFF
        return self.link.send(
            wrap_5101(seq, inner, destination_hash=destination_hash),
            critical=critical,
        )

    def _send_presence(self) -> int | None:
        if not self._cold:
            if self.serial is None:
                return None
            self._sub_ctr = (self._sub_ctr + 1) & 0xFF
            return self._send_wrapped(sub13_frame(self._sub_ctr))
        ctr = self._cold_ctr
        self._cold_ctr = (self._cold_ctr + 1) & 0xFFFFFFFF
        sent = self._send_wrapped(own_presence_frame(ctr, nonce=self._wlm_nonce, modes=self._wlm_modes))
        if sent is not None:
            self._presences_sent += 1
        return sent

    # ------------------------------------------------------------------
    # Thread-safe control methods callable from Tkinter / CLI
    # ------------------------------------------------------------------
    @property
    def active_gain(self) -> float:
        return SPORT_GAIN if self.sport_mode else self.base_gain

    def _arm_after_neutral(self) -> None:
        self._awaiting_neutral = not self.dry
        self._neutral_since = 0.0
        self._prev_buttons = 0
        self._reset_back_hold()
        self._clear_dpad()

    def _clear_dpad(self) -> None:
        try:
            while True:
                self.dpad_events.get_nowait()
        except queue.Empty:
            pass

    def _pad_edges(self, pressed: int) -> None:
        """Encola un evento por flanco de D-pad; un fallo aquí no tumba los sticks."""
        try:
            for mask, name in (
                (XINPUT_DPAD_UP, "up"),
                (XINPUT_DPAD_DOWN, "down"),
                (XINPUT_DPAD_LEFT, "left"),
                (XINPUT_DPAD_RIGHT, "right"),
            ):
                if not pressed & mask:
                    continue
                try:
                    self.dpad_events.put_nowait((time.monotonic(), name))
                except queue.Full:
                    try:
                        self.dpad_events.get_nowait()
                    except queue.Empty:
                        pass
                    try:
                        self.dpad_events.put_nowait((time.monotonic(), name))
                    except queue.Full:
                        pass
        except Exception as exc:
            self._log(f"[mando] cola del D-pad falló: {exc}")

    def drain_dpad(self) -> list[str]:
        """Como máximo un evento fresco (≤ 0,5 s) por llamada; los viejos se descartan."""
        now = time.monotonic()
        while True:
            try:
                ts, event = self.dpad_events.get_nowait()
            except queue.Empty:
                return []
            if now - ts > 0.5:
                continue
            return [event]

    def _reset_back_hold(self) -> None:
        self._back_since = 0.0
        self._back_last_sample = 0.0
        self._back_fired = False
        self._back_hold = 0.0

    def _update_back_hold(self, held: bool) -> None:
        """Mantener Vista 1 s; un fallo aquí NUNCA propaga al cálculo de sticks.

        Solo cuentan muestras consecutivas (≤ 0,3 s): un parón del bucle con Back
        pulsado antes y después no dispara.
        """
        try:
            if not held:
                self._reset_back_hold()
                return
            sample = (self._clock or time.monotonic)()
            if self._back_since <= 0.0 or sample - self._back_last_sample > 0.3:
                self._back_since = sample
                self._back_fired = False
            self._back_last_sample = sample
            self._back_hold = min(1.0, max(0.0, sample - self._back_since) / FORCE_LAND_HOLD_S)
            if self._back_hold >= 1.0 and not self._back_fired:
                self._back_fired = True
                self._log("[mando] Vista (Back) 1 s → aterrizar ya (forzado)")
                self.request_force_land()
        except Exception as exc:
            self._log(f"[mando] retención de Vista falló: {exc}")
            self._reset_back_hold()

    def _motors_running(self) -> bool:
        """OSD positivo de motores en marcha o en el aire; un hueco de OSD (resync) no cuenta."""
        return self.osd is not None and bool(self.osd.get("motor_on") or self.osd.get("in_air"))

    def set_dry(self, dry: bool) -> None:
        with self._lock:
            self.dry = bool(dry)
            if self.dry:
                # SEGURO con motores en marcha no corta un aterrizaje en curso (decisión 2, opción b).
                keep = self._motors_running()
                if not keep:
                    self._landing_active = False
                self._takeoff_deadline = 0.0
                self._awaiting_neutral = False
                self._reset_back_hold()
                self._clear_dpad()
                drop = ("go_home",) if keep else ("land", "force_land", "go_home")
                self._pending_actions = [act for act in self._pending_actions if act not in drop]
            else:
                self._arm_after_neutral()
        self._log(f"[modo] {'DRY (solo vídeo, sin vuelo)' if self.dry else 'ARMADO (control activo)'}")

    def toggle_sport(self) -> None:
        with self._lock:
            self.sport_mode = not self.sport_mode
            g = self.active_gain
        self._log(f"[sticks] ganancia {'SPORT' if self.sport_mode else 'NORMAL'} ({int(g * 100)}%)")

    def request_takeoff(self) -> bool:
        with self._lock:
            if self.dry:
                self.status_text = self._takeoff_refusal = "SEGURO activo: quítalo para despegar"
                self._log("[vuelo] despegue bloqueado en modo DRY")
                return False
            if self._awaiting_neutral:
                why = "centra sticks y suelta botones 0,25 s"
                self.status_text = self._takeoff_refusal = f"Despegue bloqueado: {why}"
                self._log("[mando] armado bloqueado hasta confirmar neutral 0,25 s")
                return False
            if not self.snapshot().control_ready:
                why = "falta el enlace Wi-Fi del dron o telemetría reciente"
                self.status_text = self._takeoff_refusal = f"Despegue bloqueado: {why}"
                self._log("[vuelo] despegue bloqueado: sin enlace Wi-Fi del dron u OSD reciente")
                return False
            soc = self.batt.get("soc") if self.batt else None
            if soc is not None and soc <= self.batt_land_soc:
                why = f"batería insuficiente ({soc}% ≤ {self.batt_land_soc}%)"
                self.status_text = self._takeoff_refusal = f"Despegue bloqueado: {why}"
                self._log(f"[vuelo] despegue bloqueado: {why}")
                return False
            self._takeoff_refusal = ""
            self._landing_active = False
            # La ventana empieza cuando lo pide el piloto. Una reconexión lenta
            # no debe ejecutar un despegue que ya habría caducado.
            self.fc_ack = None
            self._takeoff_deadline = time.monotonic() + TAKEOFF_RETRY_WINDOW_S
            self._next_takeoff = 0.0
            self._takeoff_tries = 0
            return True

    def request_land(self) -> None:
        """Sin exigir neutral ni control_ready; en SEGURO, solo con OSD positivo de motores en marcha."""
        with self._lock:
            if self.dry and not self._motors_running():
                self.status_text = "Aterrizaje bloqueado: SEGURO activo y el OSD no dice motores en marcha"
                self._log("[vuelo] aterrizaje bloqueado: SEGURO sin motores en marcha en el OSD")
                return
            self._takeoff_deadline = 0.0
            self._pilot_descent_at = time.monotonic()
            self._pending_actions.append("land")

    def request_force_land(self) -> None:
        """Como request_land; FORZAR no está probado en vuelo (C7)."""
        with self._lock:
            if self.dry and not self._motors_running():
                self.status_text = "Forzar aterrizaje bloqueado: SEGURO y el OSD no dice motores en marcha"
                self._log("[vuelo] forzar aterrizaje bloqueado: SEGURO sin motores en marcha en el OSD")
                return
            self._takeoff_deadline = 0.0
            self._pilot_descent_at = time.monotonic()
            if "force_land" not in self._pending_actions:
                self._pending_actions.append("force_land")

    def request_keyframe(self) -> None:
        with self._lock:
            self._pending_actions.append("keyframe")

    def request_go_home(self) -> None:
        """RTH (0x03/0x2a:06): solo si hay home point; sin GPS se rechaza con aviso."""
        with self._lock:
            if self.dry or self._awaiting_neutral:
                self.status_text = "RTH bloqueado: modo seguro o mandos sin neutral"
                self._log("[vuelo] RTH bloqueado: DRY o neutral pendiente")
                return
            if not (self.home and self.home.get("homepoint_set")):
                self.status_text = "RTH: no hay home point fijado (sin GPS)"
                self._log("[vuelo] RTH rechazado: no hay home point (sin GPS)")
                return
            self._landing_active = False
            self._takeoff_deadline = 0.0
            self._pilot_descent_at = time.monotonic()
            self._pending_actions.append("go_home")

    def request_gimbal_abs(self, pitch_deg: float) -> None:
        """Gimbal absoluto 0x04/0x14 (decenas de grado, -90 = abajo)."""
        with self._lock:
            self._pending_actions.append(("gimbal_abs", float(pitch_deg)))

    def _gimbal_seek_step(self, now: float) -> float:
        """Velocidad para el ángulo absoluto pedido, con el pitch medido (0x04/0x05) como realimentación."""
        if self._gimbal_seek is None:
            return 0.0
        target, until, pitch0, t0 = self._gimbal_seek
        pitch = self.gimbal.get("pitch") if self.gimbal else None
        v = 0.0 if pitch is None else gimbal_seek_speed(target, pitch)
        if v and now < until:
            return v / 0.5  # el envío lo multiplica por 0.5
        self._gimbal_seek = None
        got = "sin telemetría" if pitch is None else f"{pitch:+.1f}°"
        since = "" if pitch0 is None else f" desde {pitch0:+.1f}°"
        self._log(
            f"[gimbal] objetivo {target:+.0f}° {'alcanzado' if not v else 'NO alcanzado'}: medido {got}"
            f"{since} en {now - t0:.1f} s"
        )
        return 0.0

    def set_telemetry_csv(self, path: str | Path | None) -> None:
        """Activa/desactiva el volcado de telemetría a CSV (5 Hz)."""
        if self._csv is not None:
            self._csv.close()
            self._csv = None
        if path is not None:
            self._csv = TelemetryCsv(path)
        self._csv_next = 0.0
        self._log(f"[tel] CSV {'ON -> ' + str(path) if path else 'OFF'}")

    def snapshot(self) -> SessionSnapshot:
        with self._lock:
            now = time.monotonic()
            last_rx = self.link.last_rx_at
            link_age = (now - last_rx) if last_rx > 0 else None
            osd = dict(self.osd) if self.osd else None
            home = dict(self.home) if self.home else None
            flight_time = (time.monotonic() - self._flight_t0) if self._flight_t0 is not None else None
            return SessionSnapshot(
                stage=self.stage,
                method=self.method,
                status_text=self.status_text,
                takeoff_refusal=self._takeoff_refusal,
                error=self.error,
                serial_hex=self.serial.hex() if self.serial else "",
                authority=self.authority,
                dry=self.dry,
                awaiting_neutral=self._awaiting_neutral,
                neutral_culprit=self._neutral_culprit,
                landing_active=self._landing_active,
                flew_this_session=self.flew_this_session,
                pilot_descent_age_s=(now - self._pilot_descent_at) if self._pilot_descent_at else None,
                descent_timeout_age_s=(now - self._descent_timeout_at) if self._descent_timeout_at else None,
                sport_mode=self.sport_mode,
                gain=self.active_gain,
                pad_connected=self._pad_connected,
                back_hold=self._back_hold,
                osd=osd,
                batt=dict(self.batt) if self.batt else None,
                gimbal=dict(self.gimbal) if self.gimbal else None,
                home=home,
                fc_ack=self.fc_ack,
                tx_packets=self.link.tx_packets,
                rx_packets=self.link.rx_packets,
                retransmits=self.link.retransmits,
                tx_errors=self.link.tx_errors,
                link_age_s=link_age,
                session_age_s=(max(0.0, now - self._session_t0) if self._session_t0 > 0 else None),
                osd_age_s=(now - self._osd_at if self._osd_at > 0 else None),
                video_packets=self.video_stream.packets,
                video_kept=self.video_stream.kept,
                video_dropped=self.video_stream.dropped,
                video_skipped=self.video_stream.skipped,
                video_synced=self.video_stream.synced,
                video_decoded=self.video_worker.decoder.frames_decoded,
                video_decode_errors=self.video_worker.decoder.decode_errors,
                last_sticks=self._last_sticks,
                speed_ms=horizontal_speed_ms(osd),
                vspeed_ms=vertical_speed_ms(osd),
                dist_home_m=distance_to_home_m(osd, home),
                heading_deg=heading_deg(osd),
                flight_time_s=flight_time,
                recording=self.video_worker.recording,
                csv_active=self._csv is not None,
            )

    @property
    def rec_closed(self) -> threading.Event:
        """Se activa cuando el escritor cierra el último .hevc: el remux lo espera, no la UI."""
        return self.video_worker.rec_closed

    def set_record_path(self, path: str | Path | None) -> bool:
        """Activa/desactiva la grabación del stream HEVC crudo en caliente; False si no se pudo abrir."""
        if not self.video_worker.set_record_path(path):
            self._log(f"[error] grabación no iniciada: {self.video_worker.rec_error}")
            return False
        self._log(f"[video] grabación {'ON -> ' + str(path) if path else 'OFF'}")
        return True

    def set_capture(self, path: str | Path | None) -> None:
        """Activa/desactiva la captura pcap del enlace UDP (para Wireshark) en caliente."""
        old = self.link.capture
        self.link.capture = None
        if old is not None:
            old.close()
            tope = " · llegó al tope de 200 MB" if old.full else ""
            self._log(
                f"[captura] cerrada {old.path.name}: {old.packets} paquetes, {old.bytes // 1024} KB{tope}"
            )
        if path is None:
            return
        try:
            self.link.capture = PcapWriter(path)
        except OSError as exc:
            self._log(f"[captura] no se pudo abrir {path}: {exc}")
            return
        self._log(f"[captura] pcap del enlace -> {path}")

    def set_gain(self, gain: float) -> None:
        with self._lock:
            self.base_gain = max(0.1, min(1.0, float(gain)))
        self._log(f"[sticks] ganancia {int(self.active_gain * 100)}%")

    def set_safety(
        self,
        *,
        batt_land_soc: int | None = None,
        geofence_alt_m: float | None = None,
        geofence_dist_m: float | None = None,
        geofence_land: bool | None = None,
    ) -> None:
        if batt_land_soc is not None:
            self.batt_land_soc = max(5, min(40, int(batt_land_soc)))
        if geofence_alt_m is not None:
            self.geofence_alt_m = max(10.0, min(120.0, float(geofence_alt_m)))
        if geofence_dist_m is not None:
            self.geofence_dist_m = max(10.0, min(200.0, float(geofence_dist_m)))
        if geofence_land is not None:
            self.geofence_land = bool(geofence_land)
        self._log(
            f"[seguridad] batería<{self.batt_land_soc}% · geo {self.geofence_alt_m:.0f}m/"
            f"{self.geofence_dist_m:.0f}m · descenso={self.geofence_land}"
        )

    def set_control_profile(
        self,
        *,
        expo: float = 0.0,
        invert: tuple[bool, bool, bool, bool] = (False, False, False, False),
        mode: int = 2,
        deadzone: float = 0.08,
    ) -> None:
        self.expo = max(0.0, min(0.6, float(expo)))
        self.invert = tuple(bool(v) for v in invert)  # (throttle, yaw, pitch, roll)
        self.control_mode = 1 if int(mode) == 1 else 2
        self.deadzone = max(0.03, min(0.25, float(deadzone)))
        names = ("throttle", "yaw", "pitch", "roll")
        inv = ", ".join(n for n, on in zip(names, self.invert, strict=True) if on) or "ninguno"
        self._log(
            f"[mando] perfil: modo {self.control_mode} · expo {int(self.expo * 100)}% · "
            f"zona muerta {int(self.deadzone * 100)}% · invertidos: {inv}"
        )

    # ------------------------------------------------------------------
    # RX callback (invoked synchronously inside link.pump())
    # ------------------------------------------------------------------
    def _on_packet(self, d: bytes) -> None:
        if len(d) < 8:
            return
        seq = d[4] | (d[5] << 8)
        ptype = d[6]
        if ptype == T_VIDEO:
            self._once("first_video", f"[video] primer paquete 0x02 (seq={seq}, {len(d)} B)")
            es = self.video_stream.push(d[8:], seq)
            if es is not None:
                self.video_worker.submit(es)
            return
        if ptype == T_STAT:
            self._once("first_stat", f"[udp] primer STAT del dron ({len(d)} B): telemetría activa")

        modes = beacon_modes(d)
        if modes is not None:  # baliza 0x51/0x13 del dron: modo de enlace, no un permiso
            if modes != self._beacon_modes:
                self._beacon_modes = modes
                self._log(f"[wlm] baliza modos={modes.hex()}")
            flags = beacon_flags(d)
            if flags is not None:
                self._beacon_flags = flags
            auth = link_state(modes)
            if auth != self.authority:
                prev_auth = self.authority
                self._log(f"[wlm] enlace {auth or 'desconocido'}")
                self.authority = auth
                if auth == "denied" and not self._cold:
                    self._cold = True
                    self._log(
                        "[wlm] arranque en frío: el dron está en SDR; pido el servicio Wi-Fi (experimental)"
                    )
                elif auth == "granted" and prev_auth == "denied":
                    self._wlm_modes = COMMITTED_WLM_MODES
                    self._need_post_switch_init = True
        peer_id = drone_device_id(d)
        if peer_id is not None and self._peer_id is None:
            self._peer_id = peer_id
        if self.serial is None:
            sn = peer_id[3:23] if peer_id is not None else drone_serial(d)
            if sn is not None:
                self.serial = sn
                self._log(f"[wlm] serial del dron detectado: …{sn.hex()[-4:]}")
        if self._peer_hash is None:
            ph = drone_peer_hash(d, self.serial)
            if ph is not None:
                self._peer_hash = ph

        for f in parse_frames(d):
            key = (f.sender, f.receiver, f.cmd_set, f.cmd_id)
            if key not in self._duml_seen:  # referencia para descifrar lo que aún no decodificamos
                dump = duml_dump(f.cmd_set, f.cmd_id, f.payload, self.serial)
                self._log(
                    f"[duml] nuevo {f.sender:#04x}→{f.receiver:#04x} {f.cmd_set:#04x}/{f.cmd_id:#04x} "
                    f"tipo={f.cmd_type:#04x} ({len(f.payload)} B): {dump}"
                )
            self._duml_seen[key] += 1
            if (f.sender, f.receiver, f.cmd_set, f.cmd_id) == (0x07, 0x02, 0x07, 0x94):
                if f.payload and (f.payload[0] & 0x1F) > 0:
                    self._saw_0794 = True
            elif (f.sender, f.receiver, f.cmd_set, f.cmd_id) == (
                0xE9,
                0xEE,
                0x51,
                0x1C,
            ) and f.cmd_type == 0x40:
                follow = parse_mode_follow_request(f.payload)
                if follow is not None:
                    scene, req_modes = follow
                    if self._switch_committed or self._switch_triggers_sent > 0:
                        scene = 0  # conmutación activa o fijada: conserva modos actuales según SDK
                    else:
                        self._wlm_modes = req_modes
                    self._pending_follow_reply = mode_follow_reply_frame(f.seq, scene, self._wlm_modes)
            elif (f.sender, f.receiver, f.cmd_set, f.cmd_id) == (0xE9, 0xEE, 0x51, 0x41) and f.cmd_type in (
                0x80,
                0xC0,
            ):
                self._cap_query_done = True
            elif (
                (f.sender, f.receiver, f.cmd_set, f.cmd_id) == (0xE9, 0xEE, 0x51, 0x08)
                and f.cmd_type == 0x40
                and len(f.payload) >= 23
            ):
                if len(f.payload) < 46 or f.payload[23:46] == OWN_WLM_DEVICE_ID:
                    producer = f.payload[:23]
                    if self._peer_id is None:
                        self._peer_id = producer
                    self._switch_prepare_ack = switch_ack_frame(0x08, f.seq, producer)
                    if self._switch_comp_seq is None:
                        self._switch_comp_seq = self._next_dseq()
            elif (
                (f.sender, f.receiver, f.cmd_set, f.cmd_id) == (0xE9, 0xEE, 0x51, 0x06)
                and f.cmd_type in (0x80, 0xC0)
                and len(f.payload) >= 24
            ):
                if f.payload[:23] == OWN_WLM_DEVICE_ID and f.payload[23] == 0:
                    self._switch_own_acked = True
            elif (
                (f.sender, f.receiver, f.cmd_set, f.cmd_id) == (0xE9, 0xEE, 0x51, 0x06)
                and f.cmd_type == 0x40
                and len(f.payload) >= 47
            ):
                if f.payload[23:46] == OWN_WLM_DEVICE_ID:
                    producer = f.payload[:23]
                    status = f.payload[46]
                    self._switch_result_ack = switch_ack_frame(0x06, f.seq, producer, status=status)
                    if status == 0:
                        self._switch_peer_done = True
            elif f.cmd_set == 0x03 and f.cmd_id == 0x2A and (f.cmd_type & 0x80) and f.payload:
                code = f.payload[0]
                self.fc_ack = (code, time.monotonic())
                meaning = {
                    0x00: "OK",
                    0x85: "rechazado (sin GPS / no listo)",
                }.get(code, "ver HUD")
                self._log(f"[fc] respuesta 0x03/0x2a = 0x{code:02x} ({meaning})")
            elif f.cmd_set == 0x03 and f.cmd_id == 0x43:
                parsed = decode_osd(f.payload)
                if parsed is not None:
                    self.osd = parsed
                    self._osd_at = time.monotonic()
                    self.flew_this_session |= bool(parsed.get("motor_on") or parsed.get("in_air"))
                    self._track_gps(parsed)
                    self._track_osd(parsed)
                    self._update_flight_stats()
                    self._once(
                        "first_osd",
                        f"[tel] primer OSD: alt={parsed['height_m']:.1f}m sats={parsed['sats']} "
                        f"estado={parsed['flyc_state_name']} motor={parsed['motor_on']}",
                    )
                    self._track_flight_time(bool(parsed.get("motor_on")))
            elif f.cmd_set == 0x0D and f.cmd_id == 0x02:
                parsed = decode_battery(f.payload)
                if parsed is not None:
                    self.batt = parsed
                    self._track_battery(parsed)
                    self._once(
                        "first_batt",
                        f"[tel] primera batería: {parsed['soc']}% {parsed['voltage_mv'] / 1000:.2f}V",
                    )
            elif f.cmd_set == 0x04 and f.cmd_id == 0x05:
                parsed = decode_gimbal(f.payload)
                if parsed is not None:
                    self.gimbal = parsed
                    self._once("first_gimbal", f"[tel] primer gimbal: pitch={parsed['pitch']:+.1f}°")
            elif f.cmd_set == 0x03 and f.cmd_id == 0x44:
                parsed = decode_home_point(f.payload)
                if parsed is not None:
                    self.home = parsed
                    fixed = "fijado" if parsed["homepoint_set"] else "sin fijar"
                    self._once("first_home", f"[tel] home point {fixed} (RTH a {parsed['go_home_height']} m)")
            elif f.cmd_set == 0x00 and f.cmd_id == 0x27:
                self._on_media_frame(f.payload)

    # ------------------------------------------------------------------
    # Lifecycle
    # ------------------------------------------------------------------
    def start(self) -> None:
        if self._thread is not None and self._thread.is_alive():
            return
        self._session_t0 = time.monotonic()
        self._stop_event.clear()
        self._arm_after_neutral()
        self.video_worker.start()
        self._log(
            f"[sesión] inicio udp={self.link.addr[0]}:{self.link.addr[1]} "
            f"bind={self.link.bind_ip or '0.0.0.0'} dry={self.dry} gain={int(self.active_gain * 100)}%"
        )
        before = _clock.BEFORE
        after = time.get_clock_info("perf_counter") if _clock.SWITCHED else before
        self._log(
            f"[reloj] resolución={before.resolution * 1e6:g} µs (monotonic, {before.implementation})"
            f" → {after.resolution * 1e6:g} µs"
            + (" (monotonic conmutado a perf_counter)" if _clock.SWITCHED else " (sin cambio)")
        )
        self._thread = threading.Thread(target=self._run, name="ally-neo-session", daemon=True)
        self._thread.start()
        if self.link_probe is not None:
            threading.Thread(target=self._probe_rf, name="ally-neo-rf", daemon=True).start()

    def _probe_rf(self) -> None:
        while not self._stop_event.wait(0 if self._rf is None else RF_PROBE_PERIOD_S):
            try:
                sample = self.link_probe() if self.link_probe else None
            except Exception:
                sample = None
            if sample:
                self._rf = (time.monotonic(), sample)
            elif self._rf is None:
                self._rf = (0.0, {})

    def stop(self, timeout: float = 2.0) -> None:
        self._stop_event.set()
        if self._thread is not None:
            self._thread.join(timeout=timeout)
            self._thread = None
        self.video_worker.stop(timeout=1.5)
        if self._csv is not None:
            self._csv.close()
            self._csv = None
        self.link.close()
        self.set_capture(None)
        self._allow_sleep()
        self._log(self._session_summary())
        if self._duml_seen:
            self._log(self._duml_census())
        with self._lock:
            if self.stage != "error":
                self.stage = "disconnected"
                self.status_text = "Desconectado"

    def is_running(self) -> bool:
        return self._thread is not None and self._thread.is_alive()

    # ------------------------------------------------------------------
    # Handshake + live loop
    # ------------------------------------------------------------------
    def _session_summary(self) -> str:
        dur = time.monotonic() - self._session_t0 if self._session_t0 else 0.0
        vw = self.video_worker.decoder
        return (
            f"[sesión] detenida · duración {fmt_clock(dur)} · vuelos {self._flights} "
            f"({fmt_clock(self._flight_total_s)} en el aire) · tx={self.link.tx_packets} "
            f"rx={self.link.rx_packets} rtx={self.link.retransmits} · vídeo {vw.frames_decoded} frames, "
            f"{vw.decode_errors} errores"
        )

    def _duml_census(self) -> str:
        by_cmd: Counter[tuple[int, int]] = Counter()
        for (_src, _dst, cset, cid), n in self._duml_seen.items():
            by_cmd[(cset, cid)] += n
        top = " ".join(f"{c:#04x}/{i:#04x}×{n}" for (c, i), n in by_cmd.most_common(20))
        return f"[duml] resumen: {len(by_cmd)} órdenes distintas · {top}"

    def _set_stage(self, stage: str, text: str, error: str = "") -> None:
        if stage != self.stage:
            self._log(f"[etapa] {self.stage} → {stage}: {text}")
        with self._lock:
            self.stage = stage
            self.status_text = text
            if error:
                self.error = error

    def _run(self) -> None:
        # SetThreadExecutionState se cuenta por hilo: lo pide y lo suelta este hilo, que
        # vive todo el vuelo, no el efímero de conexión que llama a start().
        self._stay_awake()
        try:
            self._set_stage(
                "connecting",
                f"UDP: abriendo sesión en {self.link.addr[0]}:{self.link.addr[1]}...",
            )
            # 5 s: el AP recién levantado del Neo tarda en responder al primer SYN.
            if not self.link.open(tries=20, try_wait=0.25, cancel=self._stop_event):
                if self._stop_event.is_set():
                    return  # cancelado por el piloto: no es un error de SYN
                self._set_stage(
                    "error",
                    "Sin respuesta SYN ACK del Neo en 192.168.2.1:9003",
                    error=(
                        "No llegó SYN ACK. Comprueba el Wi-Fi del Neo, cierra DJI Fly "
                        "y permite ally-neo en el Firewall de Windows (red privada)."
                    ),
                )
                self._log("[error] SYN sin respuesta en 192.168.2.1:9003")
                return

            self._log(
                f"[udp] SYN ACK OK (session={self.link.session:#06x} seed={self.link.seed:#06x} "
                f"hellos={self.link.hellos} bind={self.link.bind_ip or '0.0.0.0'})"
            )
            self._set_stage("init", "WLM: enviando secuencia INIT (8 tramas)...")
            self.link.pump(64)
            for fr in INIT_FRAMES:
                if self._stop_event.is_set():
                    return
                self.link.send(fr, critical=True)
                self.link.pump(32)
                time.sleep(0.03)

            self._set_stage("engaging", "WLM: esperando serial real del dron...")
            t_eng = time.monotonic()
            while not self._stop_event.is_set() and self.serial is None and (time.monotonic() - t_eng < 4.0):
                self.link.keepalive()
                self.link.pump(128)
                time.sleep(0.08)

            if self._stop_event.is_set():
                return

            if self._cold:
                self._log("[wlm] sin enganche a ciegas: en frío se negocia paso a paso")
            elif self.serial is not None:
                self._send_engage()
                self._log("[wlm] enganche 0x51/02+06+08 enviado con serial real")
            else:
                self._log("[warn] no llegó serial en 4 s; sigo bombeando y engancharé al recibirlo")

            # One-shot camera liveview start (B5). NEVER send 0x02/0xB3!
            for fr in CAM_ONESHOT:
                self._send_wrapped(fr, critical=True)
            self._log("[video] CAM_B5 enviado; esperando primer keyframe HEVC (VPS)...")
            self._set_stage("live", "Enlazado — esperando primer keyframe HEVC (VPS)...")

            self._live_loop()
        except Exception as exc:
            self._set_stage("error", f"Error de sesión: {exc}", error=str(exc))
            self._log(f"[error] sesión interrumpida: {exc}")
        finally:
            self._stop_event.set()  # Stop RF polling on natural session exits as well as manual disconnects.
            # Best-effort neutral stick burst before closing the UDP socket.
            if self.link.sock is not None:
                for _ in range(3):
                    self.link.send(stick_frame(self._next_dseq(), *NEUTRAL_STICKS))
                    time.sleep(0.015)
            self.video_worker.stop(timeout=1.5)
            self.link.close()
            self._allow_sleep()

    def _compute_controls(self) -> tuple[tuple[int, int, int, int], float]:
        """Read gamepad (or keyboard fallback), handle button edges, and apply landing safety.

        Con el gate de neutral cerrado los sticks del piloto cuentan como 0: el failsafe y el
        aterrizaje siguen funcionando, pero el gas no puede cancelar el descenso hasta que el
        gate se abra (0,25 s de neutral).
        """
        pad: GamepadReading | None = None
        if self.gamepad_provider is not None:
            try:
                pad = self.gamepad_provider()
            except Exception as exc:  # se trata como sin mando (neutro), pero la causa queda escrita
                pad = None
                self._once("pad_error", f"[mando] no se puede leer el mando ({type(exc).__name__}: {exc})")
        slot = pad.slot if pad is not None else None
        if pad is not None and (not self._pad_connected or slot != self._pad_slot):
            with self._lock:
                self._arm_after_neutral()  # armada, un mando que reaparece (u otra ranura) pasa por el centro
            self._prev_buttons = pad.buttons  # después, que _arm_after_neutral() lo pone a 0: no es un flanco
        if (pad is not None) != self._pad_connected:
            self._log(
                "[mando] conectado (XInput)"
                if pad is not None
                else "[mando] desconectado: sticks a neutro (teclado como respaldo)"
            )
        self._pad_connected = pad is not None
        self._pad_slot = slot

        # Gather raw axes [-1..1] + gimbal velocity [-1..1].
        lx = ly = rx = ry = gimbal_v = 0.0
        if pad is not None:
            lx, ly, rx, ry = pad.lx, pad.ly, pad.rx, pad.ry
            gimbal_v = pad.gimbal_axis
        elif self.keyboard_axes_provider is not None:
            try:
                lx, ly, rx, ry, gimbal_v = self.keyboard_axes_provider()
            except Exception:
                pass

        now = time.monotonic()
        blocked = False
        if self._awaiting_neutral:
            buttons = pad.buttons if pad is not None else 0
            calm = not buttons and all(abs(v) <= 0.25 for v in (lx, ly, rx, ry, gimbal_v))
            self._neutral_culprit = "" if calm else neutral_culprit(buttons, (lx, ly, rx, ry, gimbal_v))
            if not calm:
                self._neutral_since = 0.0
                self._prev_buttons = buttons
                blocked = True
            elif not self._neutral_since:
                self._neutral_since = now
                blocked = True
            elif now - self._neutral_since < NEUTRAL_ARM_DELAY_S:
                blocked = True
            else:
                self._awaiting_neutral = False
                self._prev_buttons = buttons
                self._log("[mando] neutral confirmado: controles activos")
        if blocked:
            lx = ly = rx = ry = gimbal_v = 0.0

        # Handle gamepad button rising edges only after the neutral gate has opened.
        if pad is not None and not blocked:
            pressed = pad.buttons & ~self._prev_buttons
            self._prev_buttons = pad.buttons
            if pressed & XINPUT_START:
                self._log("[mando] Menú (Start) → sport")
                self.toggle_sport()
            if pressed & XINPUT_Y:
                self._log("[mando] Y → despegar")
                self.request_takeoff()
            if pressed & XINPUT_B:
                self._log("[mando] B → aterrizar")
                self.request_land()
            if pressed & XINPUT_BACK:
                self._log("[mando] Vista (Back): mantén 1 s para aterrizar ya")
            self._update_back_hold(bool(pad.buttons & XINPUT_BACK))
            self._pad_edges(pressed)
        elif pad is None:
            self._prev_buttons = 0
            self._reset_back_hold()
        else:
            self._reset_back_hold()  # puerta de neutro cerrada: la retención empieza de cero

        # Failsafe de enlace: con el dron callado > 8 s, descenso automático
        # por throttle mínimo (no quedarse flotando para siempre).
        now = time.monotonic()
        # Con el dron ya en tierra (motores parados) no hay nada que bajar: sin esto
        # el failsafe se rearmaba cada 15 s tras aterrizar y apagar el Neo.
        grounded = self.osd is not None and not (self.osd.get("motor_on") or self.osd.get("in_air"))
        if (
            not self.dry
            and not self._landing_active
            and not grounded
            and self.link.last_rx_at > 0
            and (now - self.link.last_rx_at) > 8.0
        ):
            self._landing_active = True
            self._landing_deadline = now + LAND_MAX_SECS
            self._landing_saw_motors = bool(self.osd and self.osd.get("motor_on"))
            self._log("[failsafe] enlace perdido > 8 s: descenso automático por throttle mínimo")

        # Safe Neo 1 landing state machine: sustained throttle = CH_MIN (364). Se evalúa también en
        # SEGURO con los motores parados (así termina al tocar suelo); el gas mínimo solo sale armado
        # o con motores en marcha según el OSD (opción b).
        if self._landing_active:
            # Gas efectivo: en Modo 1 va en el stick derecho y puede estar invertido
            # (con el eje crudo, en Modo 1 cancelaba el pitch y no el gas).
            thr = ry if self.control_mode == 1 else ly
            if self.invert[0]:
                thr = -thr
            if thr > 0.25:
                self._landing_active = False
                soc = self.batt.get("soc") if self.batt else None
                if soc is not None and soc <= self.batt_land_soc:
                    self._batt_cancel_soc = soc  # por encima del umbral no hay automático que aplazar
                self._geo_cancelled = True
                self._log("[vuelo] descenso cancelado por el piloto (throttle arriba)")
            else:
                if self.osd is not None:
                    if self.osd.get("motor_on"):
                        self._landing_saw_motors = True
                    elif self._landing_saw_motors:
                        self._landing_active = False
                        self._log("[vuelo] aterrizaje completado (motores apagados)")
                if time.monotonic() >= self._landing_deadline:
                    self._landing_active = False
                    if self.osd is not None and self.osd.get("motor_on"):
                        self._descent_timeout_at = time.monotonic()
                        self.status_text = "Descenso sin terminar en 15 s con motores en marcha: baja a mano"
                        self._log("[vuelo] fin de ventana de descenso (15 s) con motores en marcha")
                    else:
                        self._log("[vuelo] fin de ventana de descenso (15 s)")
                if self._landing_active and (not self.dry or self._motors_running()):
                    return THROTTLE_MIN_STICKS, gimbal_v

        with self._lock:  # SEGURO se puede quitar desde la UI después de la comprobación de la puerta
            dry, gate_closed = self.dry, blocked or self._awaiting_neutral
        if dry or gate_closed:
            return NEUTRAL_STICKS, 0.0 if gate_closed else gimbal_v

        # Failsafe: never send non-neutral sticks if downlink has gone silent.
        if self.link.last_rx_at > 0 and (time.monotonic() - self.link.last_rx_at) > LINK_LOST_TIMEOUT_S:
            return NEUTRAL_STICKS, 0.0

        # Perfil de mando: zona muerta primero (la expo no debe agrandarla), luego
        # Modo 1/2, inversión por eje y curva expo.
        dz = self.deadzone
        lx, ly, rx, ry = (apply_deadzone(v, dz) for v in (lx, ly, rx, ry))
        if self.control_mode == 1:
            lx, ly, rx, ry = rx, ry, lx, ly
        inv_thr, inv_yaw, inv_pitch, inv_roll = self.invert
        if inv_yaw:
            lx = -lx
        if inv_thr:
            ly = -ly
        if inv_roll:
            rx = -rx
        if inv_pitch:
            ry = -ry
        if self.expo > 0:
            e = self.expo
            lx, ly, rx, ry = ((1 - e) * v + e * v * v * v for v in (lx, ly, rx, ry))

        gain = self.active_gain
        chans = mode2_to_channels(
            lx,
            ly,
            rx,
            ry,
            gain=gain,
            yaw_gain=min(1.0, gain + 0.15),
            throttle_gain=min(1.0, gain + 0.10),
            deadzone=0.0,
        )
        return chans, gimbal_v

    def _process_pending_actions(self, now: float) -> None:
        with self._lock:
            actions = self._pending_actions[:]
            self._pending_actions.clear()
        for act in actions:
            if isinstance(act, tuple) and act[0] == "gimbal_abs":
                self._send_wrapped(gimbal_abs_angle_frame(self._next_dseq(), act[1]), critical=True)
                pitch0 = self.gimbal.get("pitch") if self.gimbal else None
                self._gimbal_seek = (act[1], now + 6.0, pitch0, now)
                self._log(f"[gimbal] ángulo absoluto pitch={act[1]:+.0f}° (0x04/0x14 + lazo 0x04/0x01)")
                continue
            if act == "go_home":
                if self.dry:  # copiada antes de que la UI activara SEGURO, que siempre la anula
                    self._log("[vuelo] RTH descartado: SEGURO activado antes de ejecutarlo")
                    continue
                self._send_wrapped(funcctrl_frame(self._next_dseq(), GOHOME), critical=True)
                self._log("[vuelo] → RTH (0x03/0x2a:06)")
                continue
            if act in ("land", "force_land") and self.dry and not self._motors_running():
                # copiada antes de que la UI activara SEGURO: en tierra no se ejecuta
                self._log(f"[vuelo] {act} descartado: SEGURO activado antes de ejecutarlo")
                continue
            if act == "land":
                self._landing_active = True
                self._landing_deadline = now + LAND_MAX_SECS
                self._landing_saw_motors = bool(self.osd and self.osd.get("motor_on"))
                self._log("[vuelo] → ATERRIZAJE SEGURO (throttle mínimo sostenido)")
            elif act == "force_land":
                self._landing_active = True
                self._landing_deadline = now + LAND_MAX_SECS
                self._landing_saw_motors = bool(self.osd and self.osd.get("motor_on"))
                self._send_wrapped(funcctrl_frame(self._next_dseq(), FORCE_LANDING), critical=True)
                self._send_wrapped(funcctrl_frame(self._next_dseq(), CONFIRM_LANDING), critical=True)
                self._log("[vuelo] → FORCE-LAND (0x1f + 0x1e + throttle mínimo)")
            elif act == "keyframe":
                self._request_keyframe(now, "manual", critical=True)

    def _request_keyframe(self, now: float, reason: str, *, critical: bool = False) -> None:
        """Pide un IDR (0x18/0x47). Los automáticos no son críticos para no frenar el
        loop: si la ventana está llena, la petición queda pendiente y se reintenta."""
        retry = self._kf_retry_at > 0.0
        self._last_keyframe_req = now
        self._kf_ssfn = (self._kf_ssfn + 1) & 0xFFFFFFFF
        sent = self.link.send(wifi_keyframe_request(self._next_dseq(), self._kf_ssfn), critical=critical)
        if sent is None:
            if not retry:
                self._log(f"[video] keyframe 0x18/0x47 · {reason}: ventana llena, se reintenta")
            self._kf_retry_at, self._kf_retry_reason = now + KEYFRAME_RETRY_S, reason
            return
        self._kf_retry_at = 0.0
        self._log(f"[video] → keyframe 0x18/0x47 · {reason} (ssfn={self._kf_ssfn})")

    def _update_takeoff(self, now: float) -> None:
        # Validar y enviar bajo el mismo lock que desarmar/aterrizar.
        with self._lock:
            if not self._takeoff_deadline:
                return
            why = (
                "SEGURO activo"
                if self.dry
                else "neutral pendiente (centra sticks 0,25 s)"
                if self._awaiting_neutral
                else "aterrizaje en curso"
                if self._landing_active
                else "sin enlace Wi-Fi del dron u OSD reciente"
                if not self.snapshot().control_ready
                else ""
            )
            if why:
                self._takeoff_deadline = 0.0
                self._log(f"[vuelo] reintentos de despegue cancelados: {why}")
                return
            if self._takeoff_tries == 0:
                # Aún no ha salido ningún AUTO_FLY: un ACK 0x03/0x2a anterior no es de este despegue.
                self.fc_ack = None
            motors_on = bool(self.osd and (self.osd.get("motor_on") or self.osd.get("in_air")))
            if now >= self._takeoff_deadline or self.fc_ack is not None or motors_on:
                if self.fc_ack is not None:
                    self._log("[vuelo] AUTO_FLY respondido; fin de reintentos")
                elif motors_on:
                    self._log("[vuelo] motor en marcha; fin de reintentos")
                elif self._takeoff_tries == 0:
                    self._log("[vuelo] AUTO_FLY no pudo salir en 4 s (ventana de envío llena)")
                else:
                    self._log("[vuelo] FC sin respuesta en 4 s; fin de reintentos")
                self._takeoff_deadline = 0.0
            elif now >= self._next_takeoff:
                # Sin espera de ventana bajo el lock: con la ventana llena no sale y se
                # reintenta a los 50 ms, sin bloquear los sticks ni el desarmado.
                if self._send_wrapped(funcctrl_frame(self._next_dseq(), AUTO_FLY)) is None:
                    self._next_takeoff = now + 0.05
                    return
                self._takeoff_tries += 1
                self._next_takeoff = now + TAKEOFF_RETRY_S
                self._log(
                    "[vuelo] → AUTO_FLY (0x03/0x2a:01); reintento si el FC no responde"
                    if self._takeoff_tries == 1
                    else "[vuelo] reintento AUTO_FLY (sin ACK del FC aún)"
                )

    def _diagnostics(self, now: float) -> None:
        """Reintento de despegue, watchdog de vídeo/link y heartbeat al log."""
        self._update_takeoff(now)
        if (
            self.stage == "live"
            and self._session_t0
            and now - self._session_t0 > NO_VIDEO_WARN_S
            and not self.link.rx_types.get(T_VIDEO, 0)
            and self.link.stat_len_max <= 40
            and "no_video" not in self._logged
        ):
            self.status_text = (
                "Sin vídeo: el dron solo envía STAT corto; revisa emparejado BLE / arranque en frío"
            )
            self._once(
                "no_video", f"[warn] sin vídeo en {NO_VIDEO_WARN_S:.0f} s y STAT corto: {self.status_text}"
            )
        if self.link.capture_error:  # la captura se apagó sola (disco lleno, OneDrive…): una línea
            self._log(f"[captura] detenida: {self.link.capture_error}")
            self.link.capture_error = ""

        # --- Vídeo: sincronización, errores de decode y stall -> keyframe
        if self.video_stream.synced:
            self._once("video_synced", "[video] sincronizado: primer VPS recibido")
        dec = self.video_worker.decoder.frames_decoded
        if dec != self._last_decoded:
            self._last_decoded = dec
            self._last_decoded_ts = now
        errs = self.video_worker.decoder.decode_errors
        if errs > self._last_decode_errors:
            self._log(
                f"[video] errores de decodificación acumulados: {errs} "
                f"(último: {self.video_worker.decoder.last_error or '-'})"
            )
            self._last_decode_errors = errs
        self._video_keyframe_policy(now)

        # --- Seguridad: batería crítica y geocerca. La batería solo arma en vuelo según el OSD
        # (en tierra no hay nada que bajar y DESPEGAR ya se bloquea en request_takeoff).
        osd = self.osd
        flying = osd is not None and bool(osd.get("motor_on") or osd.get("in_air"))
        if osd is not None and not flying:  # en tierra (OSD positivo, no un hueco tras resync)
            self._batt_cancel_soc = None
            self._geo_cancelled = False
            self._geo_last_dist = None
        soc = self.batt.get("soc") if self.batt else None
        cancel = self._batt_cancel_soc
        if cancel is not None and soc is not None and (soc <= cancel - 4 or soc <= 6):
            self._batt_cancel_soc = None  # la cancelación del piloto caduca
        if (
            flying
            and not self.dry
            and not self._landing_active
            and self._batt_cancel_soc is None
            and soc is not None
            and soc <= self.batt_land_soc
        ):
            self._landing_active = True
            self._landing_deadline = now + LAND_MAX_SECS
            self._landing_saw_motors = bool(self.osd and self.osd.get("motor_on"))
            self._log(
                f"[seguridad] batería {self.batt['soc']}% ≤ {self.batt_land_soc}%: aterrizaje automático"
            )
        alt = self.osd.get("height_m") if self.osd else None
        dist = distance_to_home_m(self.osd, self.home)
        over_alt = alt is not None and alt > self.geofence_alt_m
        over_dist = dist is not None and dist > self.geofence_dist_m
        if (over_alt or over_dist) and now - self._last_geo_warn > 8.0:
            self._last_geo_warn = now
            bits = []
            if over_alt:
                bits.append(f"altitud {alt:.0f} m > {self.geofence_alt_m:.0f} m")
            if over_dist:
                bits.append(f"distancia {dist:.0f} m > {self.geofence_dist_m:.0f} m")
            self._log("[geo] fuera de límite: " + " · ".join(bits))
        if dist is not None:
            self._geo_last_dist = dist
        last_dist = self._geo_last_dist
        # De vuelta dentro, la cancelación del piloto caduca; pero solo con la altura medida y la última
        # distancia conocida dentro: un hueco de OSD o de home tras un resync no cuenta.
        if alt is not None and not over_alt and (last_dist is None or last_dist <= self.geofence_dist_m):
            self._geo_cancelled = False
        if (
            self.geofence_land
            and not self.dry
            and not self._landing_active
            and not self._geo_cancelled
            and (
                (alt is not None and alt > self.geofence_alt_m * 1.2)
                or (dist is not None and dist > self.geofence_dist_m * 1.2)
            )
        ):
            self._landing_active = True
            self._landing_deadline = now + LAND_MAX_SECS
            self._landing_saw_motors = bool(self.osd and self.osd.get("motor_on"))
            self._log("[geo] límite superado en un 20%: descenso automático")

        # --- Errores de parser (bytes del aire) y resets ICMP de Windows
        if self.link.cb_errors > self._last_cb_errors:
            self._last_cb_errors = self.link.cb_errors
            self._log(f"[error] parser de paquete #{self.link.cb_errors}: {self.link.cb_last_error}")
        if self.link.rx_resets > self._last_rx_resets:
            if self._last_rx_resets == 0:
                self._log("[udp] WSAECONNRESET (10054) en recepción: ignorado, el enlace sigue")
            self._last_rx_resets = self.link.rx_resets

        # --- Watchdog de downlink (el failsafe de sticks ya actúa; esto lo registra)
        last = self.link.last_rx_at
        if last > 0 and now - last > LINK_LOST_TIMEOUT_S:
            if not self._link_down_logged:
                self._link_down_logged = True
                self._log(f"[udp] downlink en silencio {now - last:.1f} s: sticks a neutral")
        elif self._link_down_logged:
            self._link_down_logged = False
            self._log("[udp] downlink recuperado")
        grounded = self.osd is not None and not (self.osd.get("motor_on") or self.osd.get("in_air"))
        if grounded and last > 0 and now - last > DRONE_GONE_TIMEOUT_S and not self._stop_event.is_set():
            self._log(
                f"[sesión] el dron no responde desde hace {now - last:.0f} s con los motores parados "
                "(¿apagado o fuera de alcance?): cierro la sesión"
            )
            self._set_stage(
                "error",
                "El dron no responde (¿apagado?). Pulsa conectar para volver a enlazar.",
                error="dron sin respuesta en tierra",
            )
            self._stop_event.set()

        # --- Heartbeat cada 5 s
        if now >= self._next_hb:
            self._next_hb = now + 5.0
            age = f"{1000 * (now - last):.0f} ms" if last > 0 else "—"
            recdrop = self.video_worker.rec_drops
            self._log(
                f"[hb] tx={self.link.tx_packets} rx={self.link.rx_packets} "
                f"vid={self.video_stream.packets} kept={self.video_stream.kept} "
                f"dec={dec} err={errs} link={age}"
                f" bat={self.batt.get('soc') if self.batt else '—'}%"
                f" alt={self.osd.get('height_m', 0.0) if self.osd else 0.0:.1f}m"
                f" motor={int(bool(self.osd and self.osd.get('motor_on')))}"
                f" rtx={self.link.retransmits} resync={self.resyncs} drop={self.video_stream.dropped}"
                f" qdrop={self.video_worker.queue_drops}"
                f" corrupt={self.video_worker.decoder.corrupt_frames}"
                f"{f' recdrop={recdrop}' if recdrop else ''}"
                f"{self._stat_text(now)}{self._rf_text(now)}"
                f" txdrop={self.link.dropped_tx} ahead={self.link._ahead()}"
                f" statlen={self.link.stat_len_last}/{self.link.stat_len_max}"
                f" tipos={','.join(f'{t}:{n}' for t, n in sorted(self.link.rx_types.items()))}"
            )

    def _stat_text(self, now: float) -> str:
        """STAT por segundo y su peor hueco desde el [hb] anterior (mismo hilo que pump)."""
        n, gap = self.link.stat_windows, self.link.stat_gap_max
        self.link.stat_gap_max = 0.0
        prev, self._hb_stat = self._hb_stat, (n, now)
        if prev is None or now <= prev[1]:
            return ""
        if n == prev[0]:
            return " stat=0Hz"  # el silencio ya lo cuenta link=
        return f" stat={(n - prev[0]) / (now - prev[1]):.1f}Hz statmax={1000 * gap:.0f}ms"

    def _rf_text(self, now: float) -> str:
        if self.link_probe is None or self._rf is None:
            return ""
        t, rf = self._rf
        if not rf or now - t > 3 * RF_PROBE_PERIOD_S:
            return " sig=—"
        sig = rf.get("signal")
        ch = rf.get("channel")
        return f" sig={sig if sig is not None else '—'}% ch={ch if ch is not None else '—'}"

    def _video_keyframe_policy(self, now: float) -> None:
        """Inicio (primer paquete sin VPS), stall (sin frames) y pérdida (frames rotos)."""
        vs = self.video_stream
        if vs.packets <= 0:
            return
        last = self.link.last_rx_at
        if last > 0 and now - last > LINK_LOST_TIMEOUT_S:
            return  # sin downlink no llegaría el IDR: pedirlo solo ensucia el log
        if self._kf_retry_at and now >= self._kf_retry_at:
            self._request_keyframe(now, self._kf_retry_reason)
            return
        # packets, no kept: sin VPS kept=0 y el primer keyframe tardaba ~23 s en llegar.
        if not vs.synced and self._last_keyframe_req == 0.0:
            # Crítico (una sola vez): si se descartara, el siguiente intento sería a 6 s.
            self._request_keyframe(now, "inicio de vídeo sin VPS", critical=True)
            return
        if (
            now - self._last_decoded_ts > VIDEO_STALL_S
            and now - self._last_keyframe_req > KEYFRAME_MIN_INTERVAL_S
        ):
            self._request_keyframe(now, f"sin frames decodificados {VIDEO_STALL_S:.0f} s (kept={vs.kept})")
            return
        if not (AUTO_KF_ON_LOSS and vs.synced):
            return
        # Un chunk tirado en la cola de decode rompe la cadena de referencias igual
        # que un frame incompleto; basta uno (la cola solo se llena si el decode se atasca).
        qd = self.video_worker.queue_drops
        if qd > self._qdrop_mark and self._loss_keyframe(
            now, f"cola de decode saturada ({qd - self._qdrop_mark} chunks tirados)"
        ):
            self._qdrop_mark = qd
            return
        if now - self._drop_mark_t >= 1.0:
            self._drop_mark_t, self._drop_mark = now, vs.dropped
            return
        lost = vs.dropped - self._drop_mark
        if lost >= KEYFRAME_LOSS_DROPS and self._loss_keyframe(now, f"{lost} frames incompletos en <1 s"):
            self._drop_mark = vs.dropped

    def _loss_keyframe(self, now: float, reason: str) -> bool:
        """Keyframe por pérdida con freno: uno cada 3 s y como mucho 5 cada 30 s."""
        if now - self._last_keyframe_req < KEYFRAME_LOSS_MIN_INTERVAL_S:
            return False
        self._kf_loss_times = [t for t in self._kf_loss_times if now - t < 30.0]
        if len(self._kf_loss_times) >= KEYFRAME_LOSS_MAX_PER_30S:
            return False
        self._request_keyframe(now, reason)  # si la ventana la descarta, queda pendiente
        self._kf_loss_times.append(now)
        return True

    def _send_engage(self) -> None:
        assert self.serial is not None
        self._send_wrapped(sub02_frame(), critical=True)
        self._send_wrapped(sub06_frame(self.serial), critical=True)
        self._send_wrapped(sub08_frame(self.serial), critical=True)

    def _step_wlm(self, now: float) -> None:
        """Avanza el protocolo WLM en frío: 0x07/0x93 (24B+31B), 0x51/0x1C, 0x51/0x41 y 0x51/02→08→06."""
        if not self._cold:
            return
        if self._saw_0794 and not self._sent_0794_reports:
            r24 = wlm_link_report_frame(self._next_dseq(), port=self.link.addr[1])
            r31 = wlm_wifi_report_frame(self._next_dseq(), port=self.link.addr[1])
            if (
                self.link.send(r24, critical=True) is not None
                and self.link.send(r31, critical=True) is not None
            ):
                self._sent_0794_reports = True
                self._log("[wlm] informe Wi-Fi 0x07/0x93 (24B + 31B) enviado tras 0x07/0x94")

        if self._pending_follow_reply is not None:
            if self._send_wrapped(self._pending_follow_reply) is not None:
                self._pending_follow_reply = None

        peer_hash = self._peer_hash if self._peer_hash is not None else 0xFFFFFFFF

        if self._switch_prepare_ack is not None:
            if (
                self._send_wrapped(self._switch_prepare_ack, destination_hash=peer_hash, critical=True)
                is not None
            ):
                self._switch_prepare_ack = None
                if (
                    self._peer_id is not None
                    and self._switch_comp_seq is not None
                    and self._switch_comp_sent == 0
                ):
                    comp = switch_completion_frame(self._switch_comp_seq, self._peer_id)
                    if self._send_wrapped(comp, destination_hash=peer_hash, critical=True) is not None:
                        self._switch_comp_sent = 1
                        self._switch_next_comp_at = now + 0.3

        if self._switch_result_ack is not None:
            if (
                self._send_wrapped(self._switch_result_ack, destination_hash=peer_hash, critical=True)
                is not None
            ):
                self._switch_result_ack = None

        if (
            0 < self._switch_comp_sent < 5
            and not self._switch_own_acked
            and now >= self._switch_next_comp_at
            and self._peer_id is not None
            and self._switch_comp_seq is not None
        ):
            comp = switch_completion_frame(self._switch_comp_seq, self._peer_id)
            if self._send_wrapped(comp, destination_hash=peer_hash) is not None:
                self._switch_comp_sent += 1
                self._switch_next_comp_at = now + 0.3

        if (
            not self._switch_committed
            and self._switch_peer_done
            and (self._switch_own_acked or self._switch_comp_sent > 0)
        ):
            self._switch_committed = True
            self._wlm_modes = COMMITTED_WLM_MODES
            self._need_post_switch_init = True
            self._send_presence()
            self._log("[wlm] conmutación Wi-Fi completada (0x51/02→08→06)")

        if self._peer_id is not None and self._peer_hash is not None and self._presences_sent >= 1:
            if not self._cap_query_sent:
                if self._send_wrapped(capability_query_frame(self._next_dseq())) is not None:
                    self._cap_query_sent = True
                    self._cap_query_at = now
                    if (
                        self._beacon_flags is not None
                        and (self._beacon_flags & 0x40)
                        and not self._cap_query_done
                    ):
                        self._switch_next_trigger_at = max(self._switch_next_trigger_at, now + 0.12)
                        return
            if (
                self._beacon_flags is not None
                and (self._beacon_flags & 0x40)
                and not self._cap_query_done
                and (now - self._cap_query_at) < 0.12
            ):
                return
            if (
                self.authority != "granted"
                and not self._switch_committed
                and self._switch_comp_seq is None
                and now >= self._switch_next_trigger_at
            ):
                if self._switch_trigger_seq is None:
                    self._switch_trigger_seq = self._next_dseq()
                trig = switch_request_frame(self._switch_trigger_seq, self._wlm_modes)
                sent = self._send_wrapped(
                    trig,
                    destination_hash=self._peer_hash,
                    critical=(self._switch_triggers_sent == 0),
                )
                if sent is not None:
                    self._switch_triggers_sent += 1
                    self._switch_next_trigger_at = now + (0.5 if self._switch_triggers_sent <= 6 else 2.0)
                    if self._switch_triggers_sent == 1:
                        self._log("[wlm] solicitando conmutación a Wi-Fi (0x51/0x02 al dron)")

        if self._need_post_switch_init and (self.authority == "granted" or self._switch_committed):
            self._need_post_switch_init = False
            if not self.video_stream.packets:
                for fr in INIT_FRAMES:
                    self.link.send(fr, critical=True)
                for fr in CAM_ONESHOT:
                    self._send_wrapped(fr, critical=True)
                self._last_keyframe_req = 0.0
                self._log("[wlm] enlace Wi-Fi activo: INIT + CAM_B5 reenviados tras conmutación")

    def _maybe_resync(self, now: float) -> bool:
        """Nueva sesión SWUDP si el dron lleva >RESYNC_AFTER_S sin hablar.

        Tras un corte de Wi-Fi el Neo puede tirar nuestra sesión y desde entonces
        ignora todo lo que no sea un SYN: sin esto la app se queda zombi.
        """
        last = self.link.last_rx_at
        if not AUTO_RESYNC or last <= 0 or now - last < RESYNC_AFTER_S or now < self._next_resync:
            return False
        self._next_resync = now + RESYNC_RETRY_S
        if not self.link.resync():
            # Un log por intento llenaría el fichero en un corte largo: 1 de cada 5.
            if self._resync_fails % 5 == 0:
                self._log(
                    f"[udp] dron en silencio {now - last:.0f} s: SYN sin respuesta "
                    f"(intento {self._resync_fails + 1}, cada {RESYNC_RETRY_S:.0f} s)"
                )
            self._resync_fails += 1
            return False
        self._resync_fails = 0
        self.resyncs += 1
        # El flujo nuevo arranca en un IDR: descartar el frame a medias y esperar VPS.
        self.video_stream.flush()
        self.video_stream.synced = False
        self._last_keyframe_req = self._kf_retry_at = 0.0
        self.authority = self._beacon_modes = None
        self._reset_wlm_state()
        self.osd = self.batt = self.gimbal = self.home = None
        self._osd_at = 0.0
        self.status_text = "Reconectado; esperando telemetría del dron..."
        for fr in INIT_FRAMES:
            self.link.send(fr, critical=True)
            self.link.pump(32)
        if self.serial is not None:
            self._send_engage()
        for fr in CAM_ONESHOT:
            self._send_wrapped(fr, critical=True)
        self._log(
            f"[udp] reconectado #{self.resyncs} (session={self.link.session:#06x}): "
            "INIT + enganche + liveview reenviados"
        )
        return True

    def _guard(self, name: str, fn: Callable[[], None]) -> None:
        """Un fallo en diagnóstico/acciones/CSV no puede tumbar el loop de vuelo."""
        try:
            fn()
        except Exception as exc:
            msg = f"{name}: {type(exc).__name__}: {exc}"
            if msg not in self._loop_errors:
                self._loop_errors.add(msg)
                self._log(f"[error] {msg} (el loop sigue)")

    def _write_csv(self) -> None:
        if self._csv is None:
            return
        try:
            self._csv.write(self.snapshot())
        except OSError as exc:
            self._csv = None
            self._log(f"[error] CSV de telemetría desactivado: {exc}")

    def _safe_controls(self) -> tuple[tuple[int, int, int, int], float]:
        try:
            out = self._compute_controls()
        except Exception as exc:
            self._stick_fails += 1
            if self._stick_fails == 1:
                self._log(f"[error] cálculo de sticks: {type(exc).__name__}: {exc} → neutral")
            if self._stick_fails >= STICK_FAIL_LIMIT:
                raise
            return NEUTRAL_STICKS, 0.0
        self._stick_fails = 0
        return out

    def _live_loop(self) -> None:
        engaged_sent = self.serial is not None
        self._last_decoded_ts = time.monotonic()
        next_ka = 0.0
        next_sub = 0.0
        next_cam = 0.0
        next_ack = 0.0
        next_mode = 0.0
        next_auth = 0.0
        next_stick = 0.0
        next_gimbal = 0.0
        next_rtx = 0.0

        while not self._stop_event.is_set():
            now = time.monotonic()
            self.link.pump(256)

            # Late serial arrival: complete WLM engage automatically (en frío lo lleva _step_wlm).
            if not engaged_sent and self.serial is not None:
                if not self._cold:
                    self._send_engage()
                for fr in CAM_ONESHOT:
                    self._send_wrapped(fr, critical=True)
                engaged_sent = True
                self._log("[wlm] enganche diferido 0x51/02+06+08 enviado")
            self._guard("wlm", lambda t=now: self._step_wlm(t))

            self._guard("acciones", lambda t=now: self._process_pending_actions(t))
            now = time.monotonic()
            self._guard("diagnóstico", lambda t=now: self._diagnostics(t))
            self._guard("reconexión", lambda t=now: self._maybe_resync(t))

            if self._csv is not None and now >= self._csv_next:
                self._csv_next = now + 0.2
                self._guard("csv", self._write_csv)

            if now >= next_ack:
                self.link.send_ack()
                next_ack = now + 0.033  # ~30 Hz (mandatory for Neo video)

            if now >= next_ka:
                self.link.keepalive()
                next_ka = now + 0.5  # 2 Hz

            if now >= next_sub:
                self._send_presence()
                next_sub = now + 0.2  # 5 Hz

            if now >= next_cam:
                for fr in CAM_KEEPALIVE:
                    self._send_wrapped(fr)
                next_cam = now + 0.33  # ~3 Hz

            if now >= next_mode:
                self._send_wrapped(mode_frame(self._next_dseq(), MODE_MANUAL))
                next_mode = now + 0.1  # 10 Hz

            if now >= next_auth:
                self.link.send(authority_frame(self._next_dseq()))
                next_auth = now + 1.0  # 1 Hz

            if now >= next_stick:
                chans, gimbal_v = self._safe_controls()
                self._last_sticks = chans
                self.link.send(stick_frame(self._next_dseq(), *chans))
                next_stick = now + 0.05  # 20 Hz

                if now >= next_gimbal:
                    if abs(gimbal_v) >= 0.08:
                        if self._gimbal_seek is not None:
                            self._gimbal_seek = None
                            self._log("[gimbal] objetivo cancelado: manda el mando")
                    else:
                        gimbal_v = self._gimbal_seek_step(now)
                    if abs(gimbal_v) >= 0.08:
                        v_pitch = axis(gimbal_v * 0.5)
                        v_pitch = max(CH_MIN, min(CH_MAX, v_pitch))
                        self._send_wrapped(gimbal_control_frame(self._next_dseq(), v_pitch))
                        self._gimbal_was_moving = True
                        next_gimbal = now + 0.1  # 10 Hz
                    elif self._gimbal_was_moving:
                        # Con la ventana llena la parada se descarta: reintentar en el
                        # siguiente tick, o no llega a enviarse nunca.
                        stop = gimbal_control_frame(self._next_dseq(), CH_CENTER)
                        if self._send_wrapped(stop) is not None:
                            self._gimbal_was_moving = False
                            next_gimbal = now + 0.1

            if self.link.drone_next != self.link.seq and now >= next_rtx:
                self.link.retransmit_if_stuck(0.3)
                next_rtx = now + 0.025  # fino: el hueco encadenado sale a 50 ms

            if self.video_stream.synced:
                if self._landing_active:
                    self.status_text = "ATERRIZANDO (throttle mínimo)..."
                else:
                    self.status_text = "Vídeo HEVC activo"

            time.sleep(0.003)
