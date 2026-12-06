"""ally-neo: DJI Neo 1 controller & 1080p HEVC live viewer for Lenovo Legion Go (Windows 11) and macOS.

Quick usage:
  ally-neo                         (opens GUI with BLE Auto / Wi-Fi / Solo UDP buttons)
  ally-neo --ble                   (BLE QuickConnect -> hidden Wi-Fi -> UDP 9003 + HEVC)
  ally-neo --ssid DJI-NEO-XXXX --psk <pass>
  ally-neo --no-wifi               (already joined to DJI-NEO-XXXX manually)
  ally-neo --no-wifi --dry         (safe view-only mode; takeoff disabled)
"""

from __future__ import annotations

import argparse
import faulthandler
import logging
import platform
import shutil
import sys
import threading
import time
import urllib.request
from logging.handlers import RotatingFileHandler
from pathlib import Path

from . import media
from .ble import BleQuickConnectError, pair_and_get_wifi_sync
from .cred import WifiCredentials, config_dir, load_credentials, read_from_usb, save_credentials, user_dir
from .logbuf import BufferHandler, LogBuffer
from .loop import BASE_GAIN, NeoSession, SessionSnapshot
from .settings import load_settings, save_settings, settings_summary
from .sticks import AllySticks
from .udp import DRONE_IP, DRONE_PORT
from .video import REC_CLOSE_WAIT_S, remux_to_mp4
from .wifi import (
    LOW_LATENCY,
    ManualWifiConnection,
    WindowsWifiConnection,
    connect_wifi,
    local_drone_subnet_ip,
    restore_orphaned_profiles,
    wlan_link_probe,
)


def _paused_profiles_file():
    return config_dir() / "paused_profiles.json"


SINGLE_INSTANCE_MUTEX = "Local\\ally-neo"  # el mismo nombre va en AppMutex de packaging/ally-neo.iss
ERROR_ALREADY_EXISTS = 183
ERROR_ACCESS_DENIED = 5  # el mutex es de una Cometa abierta como administrador
_instance_handles: list[int] = []  # el handle del mutex vive hasta que sale el proceso


def _on_ground(osd: dict | None) -> bool:
    """OSD positivo de tierra (motores parados, sin vuelo); sin OSD no se sabe."""
    return osd is not None and not (osd.get("motor_on") or osd.get("in_air"))


def acquire_single_instance(kernel32=None, get_last_error=None) -> bool:
    """Mutex con nombre (Windows). False si otra instancia de Cometa ya lo tiene.

    Una segunda instancia restauraría los perfiles Wi-Fi que la primera acaba de pausar.
    """
    if kernel32 is None:
        import ctypes

        kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
        kernel32.CreateMutexW.restype = ctypes.c_void_p
        get_last_error = ctypes.get_last_error
    handle = kernel32.CreateMutexW(None, False, SINGLE_INSTANCE_MUTEX)
    if not handle:
        return get_last_error() != ERROR_ACCESS_DENIED  # otro fallo de la API no bloquea el arranque
    if get_last_error() == ERROR_ALREADY_EXISTS:
        return False
    _instance_handles.append(handle)
    return True


def _alert(title: str, text: str) -> None:
    """Aviso modal antes de que exista la ventana de Tk."""
    try:
        import ctypes

        ctypes.windll.user32.MessageBoxW(None, text, title, 0x30)  # MB_ICONWARNING
    except Exception:
        print(f"{title}: {text}", file=sys.stderr)


_WARN_WORDS = (
    "rechazad",
    "bloquead",
    "perdido",
    "sin respuesta",
    "desconectado",
    "silencio",
    "fuera de límite",
)


def _log_level(msg: str) -> int:
    """Nivel a partir de la etiqueta del mensaje, para que los filtros Avisos/Errores sirvan."""
    head = msg[:40].lower()
    if head.startswith(("[error]", "[crash]")):
        return logging.ERROR
    if head.startswith(("[warn]", "[failsafe]", "[geo]")) or any(w in msg.lower() for w in _WARN_WORDS):
        return logging.WARNING
    return logging.INFO


# El fichero de faulthandler debe seguir abierto toda la vida del proceso.
_crash_handles: list = []


def _setup_logger(buffer: LogBuffer | None = None) -> logging.Logger:
    logger = logging.getLogger("ally_neo")
    if logger.handlers:
        return logger
    logger.setLevel(logging.DEBUG)
    logger.propagate = False
    fmt = logging.Formatter(
        "%(asctime)s.%(msecs)03d %(levelname)-5s %(name)s: %(message)s",
        datefmt="%Y-%m-%d %H:%M:%S",
    )
    try:
        log_path = config_dir() / "ally-neo.log"
        fh = RotatingFileHandler(log_path, maxBytes=2_000_000, backupCount=3, encoding="utf-8")
        fh.setFormatter(fmt)
        logger.addHandler(fh)
    except OSError:
        pass
    if sys.stdout is not None:
        sh = logging.StreamHandler(sys.stdout)
        sh.setFormatter(fmt)
        logger.addHandler(sh)
    if buffer is not None:
        bh = BufferHandler(buffer)
        bh.setFormatter(logging.Formatter("%(levelname)-5s %(name)s: %(message)s"))
        bh.setLevel(logging.DEBUG)  # el panel muestra todo; DEBUG en gris
        logger.addHandler(bh)
    # Volcados de fallos duros (access violation en un .exe --windowed no se ven
    # en ningún sitio): faulthandler los escribe en crash.log.
    try:
        crash = open(config_dir() / "crash.log", "a", encoding="utf-8", buffering=1)
        _crash_handles.append(crash)
        faulthandler.enable(file=crash, all_threads=True)
    except OSError:
        pass

    # Excepciones no capturadas: al log (y al panel), con traza.
    def _hook(exc_type, exc, tb):
        logger.critical("Excepción no capturada", exc_info=(exc_type, exc, tb))

    def _thread_hook(args):
        logger.critical(
            "Excepción no capturada en hilo %s",
            args.thread.name if args.thread else "?",
            exc_info=(args.exc_type, args.exc_value, args.exc_traceback),
        )

    sys.excepthook = _hook
    threading.excepthook = _thread_hook
    return logger


class AppController:
    """Coordinates BLE/Wi-Fi setup worker thread, NeoSession, AllySticks, and VideoWindow."""

    def __init__(
        self,
        *,
        ip: str = DRONE_IP,
        port: int = DRONE_PORT,
        dry: bool = False,
        gain: float = BASE_GAIN,
        wake_ap: bool = False,
        ble_address: str | None = None,
        record_path: str | None = None,
        logger: logging.Logger | None = None,
        settings: dict | None = None,
    ):
        self.ip = ip
        self.port = port
        self.dry = dry
        self.settings = settings if settings is not None else load_settings()
        # --gain explícito manda sobre settings.json.
        self.gain = gain if gain != BASE_GAIN else float(self.settings.get("gain", gain))
        self.settings["gain"] = self.gain
        self.wake_ap = wake_ap
        self.ble_address = ble_address
        self._method = ""
        self.record_path = record_path
        self.force_capture = False
        self.logger = logger or _setup_logger()

        self.sticks = AllySticks()
        self.win = None
        self.detection = None

        self._lock = threading.RLock()
        self._wifi_conn = None
        self._session: NeoSession | None = None
        self._connect_thread: threading.Thread | None = None
        # REC: el .hevc en curso y los que esperan a pasar a .mp4 (nunca en vuelo).
        self._rec_path: Path | None = None
        self._remux_pending: list[tuple[Path, threading.Event | None]] = []  # con su aviso de cierre
        self._remux_thread: threading.Thread | None = None
        self._cancel_connect = threading.Event()
        self._shut_down = False
        # Event del intento que está dentro de connect_wifi (netsh); None si ninguno.
        self._wifi_owner: threading.Event | None = None
        self.banner_stage = "idle"
        self.banner_text = ""

    def attach_window(self, win) -> None:
        self.win = win
        from .detect import DetectionService
        from .sightings import SightingStore

        # Lee win.detect_frame_provider en cada ciclo: la sesión lo reasigna al reconectar.
        win.detection = self.detection = DetectionService(lambda: (p := win.detect_frame_provider) and p())
        win.detection.position_provider = self._live_position
        win.sightings = self.sightings = SightingStore()
        win.dpad_provider = self.drain_dpad
        self.detection.apply(self.settings)
        self.detection.preload()  # aquí aún no hay enlace: la carga no le roba tiempo a los sticks

    def _live_position(self):
        """(lat, lon) del último OSD, leído sin el RLock de la sesión; None si no hay."""
        snap = getattr(self.win, "_snap", None)
        osd = getattr(snap, "osd", None) if snap is not None else None
        if not osd:
            return None
        lat, lon = osd.get("lat"), osd.get("lon")
        if lat is None or lon is None:
            return None
        return (lat, lon)

    def log(self, msg: str) -> None:
        self.logger.log(_log_level(msg), msg)

    def _set_banner(self, stage: str, msg: str) -> None:
        with self._lock:
            self.banner_stage = stage
            self.banner_text = msg
        self.log(f"[{stage}] {msg}")
        if self.win is not None:
            self.win.set_banner(stage, msg)

    def _banner(self, cancel: threading.Event, stage: str, msg: str) -> None:
        """Un intento ya cancelado no pisa el banner del actual (ni «Desconectado»)."""
        if not cancel.is_set():
            self._set_banner(stage, msg)

    def current_snapshot(self) -> SessionSnapshot | None:
        with self._lock:
            sess = self._session
        return sess.snapshot() if sess is not None else None

    def drain_dpad(self) -> list[str]:
        """Eventos de D-pad del mando para la UI (como mucho uno por llamada)."""
        with self._lock:
            session = self._session
        if session is None:
            return []
        try:
            return session.drain_dpad()
        except Exception:
            return []

    def _stop_active(self, *, remux: bool = True) -> None:
        self._cancel_connect.set()
        if self.win is not None:
            self.win.detect_frame_provider = None  # sin sesión, el detector no tiene nada que inferir
        with self._lock:
            sess = self._session
            self._session = None
            conn = self._wifi_conn
            self._wifi_conn = None
        osd = closed = None
        if sess is not None:
            try:
                osd = sess.snapshot().osd
            except Exception:  # sin OSD el remux espera a tierra o a la salida; parar va primero
                pass
        try:
            if sess is not None:
                sess.stop(timeout=2.0)
        except Exception as exc:  # disco lleno al cerrar captura o CSV: la Wi-Fi de casa se devuelve igual
            self.log(f"[error] al cerrar la sesión: {type(exc).__name__}: {exc}")
        finally:
            # Antes de devolver la Wi-Fi de casa: el escaneo de fondo vuelve a ser cosa de Windows.
            LOW_LATENCY.release()
            if conn is not None:
                try:
                    conn.close()
                except Exception:
                    pass
        if sess is not None:  # también si stop() falló: el remux espera a que el .hevc se cierre
            closed = sess.rec_closed
        # En vuelo, una reconexión rápida competiría con el remux: espera a tierra o a la salida.
        # Sin sesión tampoco hay OSD de tierra (DESCONECTAR en vuelo y luego CANCELAR o CONECTAR).
        self._queue_remux(start=remux and _on_ground(osd), closed=closed)

    def disconnect(self) -> None:
        self._stop_active()
        self._method = ""
        self._set_banner("disconnected", "Desconectado. Elige BLE Auto, Wi-Fi + UDP o Solo UDP.")

    def _launch_worker(self, target, *, keep_wifi: bool = False) -> None:
        if keep_wifi:
            # "Solo UDP" debe conservar la asociación Wi-Fi actual: cerrar
            # _wifi_conn devolvería el equipo a la red de casa y el UDP fallaría.
            self._cancel_connect.set()
            if self.win is not None:
                self.win.detect_frame_provider = None
            with self._lock:
                sess = self._session
                self._session = None
            if sess is not None:
                sess.stop(timeout=2.0)
        else:
            self._stop_active()
        # Un Event por lanzamiento: con clear(), el worker anterior aún bloqueado en
        # BLE o netsh revivía y abría una segunda sesión huérfana.
        cancel = self._cancel_connect = threading.Event()
        prev = self._connect_thread

        def run() -> None:
            # El intento anterior, ya cancelado, suelta el BLE y restaura la Wi-Fi de casa
            # al salir: sin esperarle, lo haría bajo los pies de este (sesión sin enlace).
            if prev is not None and prev.is_alive():
                self._banner(cancel, "connecting", "Cerrando el intento de conexión anterior...")
                prev.join(timeout=15.0)
                if prev.is_alive():
                    self.log("[conexión] el intento anterior no terminó en 15 s; sigo igualmente")
            if not cancel.is_set():
                target(cancel)

        t = threading.Thread(target=run, name="ally-neo-connect", daemon=True)
        self._connect_thread = t
        t.start()

    def start_ble_flow(self) -> None:
        self._method = "ble"

        def _worker(cancel: threading.Event) -> None:
            try:
                creds = pair_and_get_wifi_sync(
                    address=self.ble_address,
                    wake_ap=self.wake_ap,
                    on_status=lambda stage, msg: self._banner(cancel, stage, msg),
                    cancel=cancel,
                )
                if cancel.is_set():
                    return
                if self.win is not None:
                    self.win.set_credentials(creds.ssid, creds.passphrase)
                self._connect_wifi_and_session(creds.ssid, creds.passphrase, cancel)
            except BleQuickConnectError as exc:
                self._banner(cancel, "error", f"BLE: {exc}")
            except Exception as exc:
                self._banner(cancel, "error", f"Error en BLE/Wi-Fi: {exc}")

        self._launch_worker(_worker)

    def start_wifi_flow(self, ssid: str, passphrase: str) -> None:
        if not ssid or not passphrase:
            self._set_banner(
                "error",
                "Introduce SSID y PSK (o pulsa 'BLE Auto' para leerlos del dron).",
            )
            return
        self._method = "wifi"
        save_credentials(WifiCredentials(ssid=ssid, passphrase=passphrase))

        def _worker(cancel: threading.Event) -> None:
            try:
                self._connect_wifi_and_session(ssid, passphrase, cancel)
            except Exception as exc:
                self._banner(cancel, "error", f"Wi-Fi: {exc}")

        self._launch_worker(_worker)

    def start_udp_only_flow(self) -> None:
        owner = self._wifi_owner
        if owner is not None and not owner.is_set():
            # «Solo UDP» no cambia la Wi-Fi: cancelar este intento devolvería la red de
            # casa. Si el Neo responde, este mismo intento abre la sesión. Aviso aparte
            # (toast + log): el banner sigue mostrando el progreso de la Wi-Fi.
            msg = "Conexión Wi-Fi en curso: espera a que termine o pulsa Desconectar."
            self.log(f"[conexión] {msg}")
            if self.win is not None:
                self.win.toast(msg)
            return

        self._method = "udp"

        def _worker(cancel: threading.Event) -> None:
            try:
                conn = ManualWifiConnection(self.ip)
                with self._lock:
                    # No pisar una conexión real previa: es la que guarda los
                    # perfiles pausados y los restaura al cerrar.
                    if self._wifi_conn is None:
                        self._wifi_conn = conn
                if conn.local_ip:
                    self._banner(
                        cancel,
                        "connecting",
                        f"Subred del dron detectada ({conn.local_ip}). Abriendo UDP...",
                    )
                else:
                    self._banner(
                        cancel,
                        "connecting",
                        f"Intentando UDP directo a {self.ip}:{self.port} (sin cambiar Wi-Fi)...",
                    )
                self._start_session(cancel)
            except Exception as exc:
                self._banner(cancel, "error", f"UDP: {exc}")

        self._launch_worker(_worker, keep_wifi=True)

    def _connect_wifi_and_session(self, ssid: str, passphrase: str, cancel: threading.Event) -> None:
        self._banner(cancel, "wifi", f"Wi-Fi: conectando al AP oculto '{ssid}'...")
        with self._lock:
            self._wifi_owner = cancel
        try:
            conn = connect_wifi(
                ssid,
                passphrase,
                target_ip=self.ip,
                on_status=lambda m: self._banner(cancel, "wifi", m),
                paused_file=_paused_profiles_file(),
                cancel=cancel,
            )
        finally:
            with self._lock:
                # Solo el dueño se borra: un intento anterior que acabe tarde no
                # desprotege al que ya está en netsh.
                if self._wifi_owner is cancel:
                    self._wifi_owner = None
        # Bajo el lock: _stop_active() pone el Event antes de cogerlo, así que o se
        # lleva esta conexión para cerrarla o aquí ya se ve cancelado.
        with self._lock:
            keep = not cancel.is_set()
            if keep:
                self._wifi_conn = conn
        if not keep:
            conn.close()
            return
        self._start_session(cancel, managed_wifi=conn if isinstance(conn, WindowsWifiConnection) else None)

    def _start_session(
        self, cancel: threading.Event, _retry: int = 0, managed_wifi: WindowsWifiConnection | None = None
    ) -> None:
        on_frame = self.win.push_frame if self.win is not None else None
        kb_provider = self.win.read_keyboard_axes if self.win is not None else None
        # Bindear el socket a la IP de la subred del dron (no 0.0.0.0): con VPN
        # o varias NICs el paquete puede salir por la interfaz equivocada.
        bind_ip = local_drone_subnet_ip(self.ip)

        def probe_wifi():
            return wlan_link_probe(managed_wifi, lambda: self._session is sess and sess.stage == "live")

        sess = NeoSession(
            ip=self.ip,
            port=self.port,
            dry=self.dry,
            gain=self.gain,
            bind_ip=bind_ip,
            gamepad_provider=self.sticks.read_full,
            keyboard_axes_provider=kb_provider,
            on_frame=on_frame,
            on_log=self.log,
            record_path=self.record_path,
            link_probe=probe_wifi if sys.platform == "win32" else None,
            method=self._method,
        )
        with self._lock:
            # Mismo orden que en _connect_wifi_and_session: o _stop_active() ve la
            # sesión ya arrancada y la para, o aquí se ve cancelado.
            if cancel.is_set():
                return
            if self.force_capture or self.settings.get("capture_link"):
                sess.set_capture(self._capture_path())
            if self.win is not None:
                sess.video_worker.size_provider = self.win.video_size_for
                self.win.full_frame_provider = sess.video_worker.last_full_frame
                self.win.detect_frame_provider = sess.video_worker.fresh_full_frame
            self._session = sess
            self._apply_to_session(sess)
            sess.start()
        self.feedback("connect")
        threading.Thread(
            target=self._watch_session,
            args=(sess, _retry, managed_wifi, cancel),
            name="ally-neo-watch",
            daemon=True,
        ).start()

    def _apply_to_session(self, sess: NeoSession) -> None:
        s = self.settings
        sess.set_gain(float(s.get("gain", self.gain)))
        sess.set_safety(
            batt_land_soc=int(s.get("batt_land_soc", 12)),
            geofence_alt_m=float(s.get("geofence_alt_m", 60.0)),
            geofence_dist_m=float(s.get("geofence_dist_m", 60.0)),
            geofence_land=bool(s.get("geofence_land", False)),
        )
        sess.set_control_profile(
            expo=float(s.get("expo", 0.0)),
            invert=(
                bool(s.get("invert_throttle", False)),
                bool(s.get("invert_yaw", False)),
                bool(s.get("invert_pitch", False)),
                bool(s.get("invert_roll", False)),
            ),
            mode=int(s.get("mode", 2)),
            deadzone=float(s.get("deadzone", 0.08)),
        )

    def update_settings(self, patch: dict) -> None:
        """Merge de ajustes desde la UI, persistencia y aplicación en caliente."""
        merged = dict(self.settings)
        merged.update(patch)
        changed = {k for k, v in merged.items() if self.settings.get(k) != v}
        self.settings = merged
        self.gain = float(merged.get("gain", self.gain))
        try:
            save_settings(merged)
        except OSError as exc:
            self.log(f"[settings] no se pudo guardar: {exc}")
        with self._lock:
            sess = self._session
        if sess is not None and "capture_link" in changed:
            sess.set_capture(self._capture_path() if merged["capture_link"] else None)
        # hud / video_fill / fast_render / captura no tocan el perfil de vuelo.
        if sess is not None and changed - {
            "hud",
            "video_fill",
            "fast_render",
            "capture_link",
            "detect",
            "detect_conf",
        }:
            self._apply_to_session(sess)

    @staticmethod
    def _capture_path():
        return user_dir() / f"captura-{time.strftime('%Y%m%d-%H%M%S')}.pcap"

    def _watch_session(
        self,
        sess: NeoSession,
        retry: int,
        managed_wifi: WindowsWifiConnection | None,
        cancel: threading.Event,
    ) -> None:
        """Si la sesión muere antes de enlazar, reintenta hasta 2 veces (AP frío)."""
        t0 = time.monotonic()
        while time.monotonic() - t0 < 14.0:
            if cancel.is_set():
                return
            with self._lock:
                if self._session is not sess:
                    return
            snap = sess.snapshot()
            if snap.stage == "live":
                return
            if snap.stage == "error":
                if retry >= 2:
                    self._banner(cancel, "error", f"{snap.status_text} (reintentos agotados)")
                    self.feedback("error")
                    return
                self._banner(cancel, "retry", f"Reintento {retry + 1}/2: {snap.status_text}")
                time.sleep(2.0)
                if cancel.is_set():
                    return
                with self._lock:
                    if self._session is not sess:
                        return
                    self._session = None
                sess.stop(timeout=1.5)
                self._start_session(cancel, _retry=retry + 1, managed_wifi=managed_wifi)
                return
            time.sleep(0.25)

    def feedback(self, kind: str) -> None:
        """Confirmación háptica y sonora (como neo-control: tono + vibración)."""
        if kind == "alert":
            from .alert_fx import alert

            alert(
                self.sticks,
                sound=self.settings.get("detect_sound", True),
                vibration=self.settings.get("detect_vibration", True),
            )
            return
        spec = {
            "takeoff": (880, 120, 0.7),
            "land": (660, 160, 0.6),
            "force": (440, 320, 1.0),
            "keyframe": (1200, 60, 0.3),
            "connect": (1000, 90, 0.4),
            "error": (300, 400, 1.0),
        }.get(kind)
        if spec is None:
            return
        freq, ms, strength = spec
        try:
            self.sticks.rumble(strength, max(120, ms))
        except Exception:
            pass
        if sys.platform == "win32":
            try:
                import winsound

                winsound.Beep(freq, ms)
            except Exception:
                pass

    # Flight actions wired to GUI buttons & keyboard shortcuts
    def takeoff(self) -> bool:
        with self._lock:
            sess = self._session
        if sess is None:
            return False
        accepted = sess.request_takeoff()
        if accepted:
            self.feedback("takeoff")
        return accepted

    def land(self) -> None:
        with self._lock:
            sess = self._session
        if sess is not None:
            sess.request_land()
            self.feedback("land")

    def force_land(self) -> None:
        with self._lock:
            sess = self._session
        if sess is not None:
            sess.request_force_land()
            self.feedback("force")

    def keyframe(self) -> None:
        with self._lock:
            sess = self._session
        if sess is not None:
            sess.request_keyframe()
            self.feedback("keyframe")

    def go_home(self) -> None:
        with self._lock:
            sess = self._session
        if sess is not None:
            sess.request_go_home()
            self.feedback("land")

    def gimbal_abs(self, pitch_deg: float) -> None:
        with self._lock:
            sess = self._session
        if sess is not None:
            sess.request_gimbal_abs(pitch_deg)

    def toggle_csv(self, on: bool) -> None:
        with self._lock:
            sess = self._session
        if sess is None:
            self._set_banner("info", "Conecta primero para volcar telemetría")
            return
        if on:
            path = user_dir() / f"telemetria-{time.strftime('%Y%m%d-%H%M%S')}.csv"
            try:
                sess.set_telemetry_csv(path)
            except OSError as exc:  # sin permiso o disco lleno: decirlo, no dejar el interruptor mintiendo
                self._set_banner("error", f"No se pudo crear el CSV de telemetría: {exc}")
                return
            self._set_banner("telemetry", f"Telemetría CSV: {path}")
        else:
            sess.set_telemetry_csv(None)
            self._set_banner("telemetry", "Telemetría CSV detenida")

    def media_download(self, limit: int = 8) -> None:
        """Lista los medios del dron y descarga los N más recientes por HTTP /v1."""

        def _worker() -> None:
            try:
                with self._lock:
                    sess = self._session
                if sess is None:
                    self._set_banner("error", "Conecta al dron antes de descargar medios")
                    return
                self._set_banner("media", "Listando medios del dron…")
                files = sess.request_media_list()
                files = sorted(files, key=lambda f: f.file_index, reverse=True)[:limit]
                dest = user_dir() / "media"
                dest.mkdir(parents=True, exist_ok=True)
                done = 0
                for f in files:
                    target = dest / f.name
                    if target.exists():
                        continue
                    self._set_banner("media", f"Descargando {f.name} ({f.size / 1048576:.1f} MB)…")
                    with urllib.request.urlopen(media.http_url(f.file_index), timeout=30) as resp:
                        # .part + rename: un corte a medias no deja un fichero que luego se salta como hecho.
                        part = target.with_name(target.name + ".part")
                        with part.open("wb") as out:
                            shutil.copyfileobj(resp, out)
                        part.replace(target)
                    done += 1
                    self.log(f"[media] {f.name} OK ({f.size} B)")
                self._set_banner("media", f"{done} archivo(s) descargados en {dest}")
            except Exception as exc:
                self._set_banner("error", f"Medios: {exc}")

        threading.Thread(target=_worker, name="ally-neo-media", daemon=True).start()

    def toggle_record(self, on: bool) -> None:
        with self._lock:
            sess = self._session
        if sess is None:
            self._set_banner("info", "Conecta primero: la grabación va con la sesión")
            return
        if on:
            stamp = time.strftime("%Y%m%d-%H%M%S")
            path = user_dir() / f"vuelo-{stamp}.hevc"
            if not sess.set_record_path(path):
                self._set_banner("record", f"No se pudo grabar en {path.parent}: mira MENÚ → REGISTRO")
                return
            self._rec_path = path
            self._set_banner("record", f"Grabando HEVC crudo en {path}")
        else:
            sess.set_record_path(None)
            self._set_banner("record", "Grabación detenida")
            osd = sess.snapshot().osd
            self._queue_remux(start=_on_ground(osd), closed=sess.rec_closed)

    def _queue_remux(self, *, start: bool, closed: threading.Event | None = None) -> None:
        """Pasa a .mp4 el REC cerrado, en un hilo y solo en tierra (o sin sesión): compite por CPU."""
        with self._lock:
            if self._rec_path is not None:
                self._remux_pending.append((self._rec_path, closed))
                self._rec_path = None
            busy = self._remux_thread is not None and self._remux_thread.is_alive()
            if not start or busy or not self._remux_pending:
                return
            paths, self._remux_pending = self._remux_pending, []
            self._remux_thread = threading.Thread(
                target=self._remux, args=(paths,), name="ally-neo-remux", daemon=True
            )
            self._remux_thread.start()

    def _remux(self, paths: list[tuple[Path, threading.Event | None]]) -> None:
        for path, closed in paths:
            if closed is not None and not closed.wait(REC_CLOSE_WAIT_S):
                self.log(f"[error] no se convierte {path.name} a mp4: el .hevc sigue sin cerrar (queda él)")
                continue
            try:
                out = remux_to_mp4(path)
                self.log(f"[video] grabación convertida: {out.name} (se conserva {path.name})")
            except Exception as exc:  # el .hevc queda intacto; el .mp4 es una comodidad
                self.log(f"[error] no se pudo convertir {path.name} a mp4: {type(exc).__name__}: {exc}")

    def _join_remux(self, timeout: float = 30.0) -> bool:
        t = self._remux_thread
        if t is not None:
            t.join(timeout=timeout)
        return t is None or not t.is_alive()

    def set_gain(self, gain: float) -> None:
        self.update_settings({"gain": max(0.1, min(1.0, float(gain)))})

    def set_dry(self, dry: bool) -> None:
        self.dry = bool(dry)
        with self._lock:
            sess = self._session
        if sess is not None:
            sess.set_dry(self.dry)

    def toggle_sport(self) -> None:
        with self._lock:
            sess = self._session
        if sess is not None:
            sess.toggle_sport()

    def shutdown(self) -> None:
        if self._shut_down:
            return  # la GUI llama dos veces (ventana y salida): una sola espera
        self._shut_down = True
        self._stop_active(remux=False)  # en tierra también: el remux arranca tras la Wi-Fi de casa
        if self.detection is not None:  # después de la sesión: cargando el modelo, tarda hasta 2 s
            self.detection.stop()
        store = getattr(self, "sightings", None)
        if store is not None:
            store.close()
        # El intento cancelado restaura los perfiles y la Wi-Fi de casa en su hilo
        # (daemon): sin esperarle, salir lo mata a medias y quedan en manual hasta el
        # siguiente arranque. Va antes que el remux: la Wi-Fi de casa no espera a un .mp4.
        t, self._connect_thread = self._connect_thread, None
        if t is not None and t.is_alive():
            self.log("[cierre] esperando a que el intento de conexión devuelva la Wi-Fi de casa (máx. 15 s)")
            t.join(timeout=15.0)
        self._queue_remux(start=True)  # sin sesión: lo que dejó pendiente un vuelo se convierte ahora
        # El remux espera hasta REC_CLOSE_WAIT_S a que el hilo REC (daemon) cierre el .hevc: salir
        # antes lo dejaría cortado. Después, 10 s para el .mp4, que es prescindible.
        if not self._join_remux(timeout=REC_CLOSE_WAIT_S + 10.0):
            # El hilo muere con la app: su .mp4.part se quedaría a medias. El .hevc sigue intacto.
            self.log("[video] conversión a mp4 sin terminar al cerrar: queda solo el .hevc")
            for part in user_dir().glob("*.mp4.part"):  # también los de cierres anteriores
                try:
                    part.unlink(missing_ok=True)
                except OSError:  # Windows: abierto por el hilo; se borra en un cierre posterior
                    pass


def build_parser() -> argparse.ArgumentParser:
    ap = argparse.ArgumentParser(
        prog="ally-neo",
        description="Controla el DJI Neo 1 y ve vídeo HEVC 1080p en vivo (Legion Go / macOS).",
    )
    ap.add_argument("--ble", action="store_true", help="emparejar y obtener SSID/PSK por BLE al arrancar")
    ap.add_argument("--ble-address", default=None, help="dirección BLE explícita (MAC/UUID)")
    ap.add_argument("--wake-ap", action="store_true", help="enviar 0x07/0x47 por BLE para despertar el AP")
    ap.add_argument("--usb", action="store_true", help="leer SSID/PSK del dron conectado por USB-C")
    ap.add_argument("--ssid", default="", help="SSID del dron (DJI-NEO-XXXX)")
    ap.add_argument("--psk", default="", help="contraseña Wi-Fi del dron")
    ap.add_argument("--no-wifi", action="store_true", help="no tocar la Wi-Fi del SO (ya conectado al dron)")
    ap.add_argument("--dry", action="store_true", help="modo seguro solo vídeo + telemetría (sin despegue)")
    ap.add_argument("--gain", type=float, default=BASE_GAIN, help="ganancia sticks (por defecto 0.60)")
    ap.add_argument("--record", default=None, help="guardar stream HEVC crudo en un fichero .hevc")
    ap.add_argument(
        "--pcap", action="store_true", help="capturar el enlace UDP en Documentos\\ally-neo (Wireshark)"
    )
    ap.add_argument("--ip", default=DRONE_IP, help=f"IP del dron (por defecto {DRONE_IP})")
    ap.add_argument("--port", type=int, default=DRONE_PORT, help=f"puerto UDP (por defecto {DRONE_PORT})")
    ap.add_argument("--headless", action="store_true", help="ejecutar sin ventana Tkinter (diagnóstico CLI)")
    ap.add_argument(
        "--demo",
        action="store_true",
        help="muestra el HUD con una sesión simulada (sin dron ni Wi-Fi)",
    )
    ap.add_argument(
        "--selftest",
        action="store_true",
        help="comprueba dependencias empaquetadas (av/PIL/tkinter/bleak/WinRT) y sale",
    )
    return ap


# Datagrama real del Neo con su baliza 0x51/0x13 (serial a ceros; el mismo que
# tests/fixtures/beacon_0x51_13.hex). El selftest exige leer «granted»: la 1.4.2 pasó el selftest
# con un parser de autoridad que no la encontraba nunca.
SELFTEST_BEACON = bytes.fromhex(
    "8980dcbd00000169a0aec0ae00000000a01ca01c00000000384538450000000067005567048e27eeee0c005101554404"
    "1ae9ee7f000051130500001a000000000000000000000000000000000000000004040400000000000401010100000010"
    "0e0000cc7b1b000000d68904020100c6533d1e06990204000000ffffffff01a2000000000000008303"
)


def _selftest(logger: logging.Logger) -> int:
    """Import every runtime dependency; validates the frozen .exe's bundled modules.

    Exit code 0 = OK, 1 = fallo (lo usa build-legion-go.ps1 tras compilar).
    """
    try:
        import importlib

        for mod in ("tkinter", "av", "bleak", "numpy", "PIL"):
            importlib.import_module(mod)
        if sys.platform == "win32":
            # Fuerza la importación del backend WinRT de bleak + sus winrt-*.
            importlib.import_module("bleak.backends.winrt.client")
        for mod in ("ally_neo.ble", "ally_neo.display", "ally_neo.loop"):
            importlib.import_module(mod)
        import codecs

        from .wifi import _NETSH_ENCODING

        # Sin este codec en el .exe, todas las llamadas a netsh fallarían.
        codecs.lookup(_NETSH_ENCODING)
        from . import detect, flight, legion_hid, ui_fonts
        from .udp import udp_loopback_check
        from .video import video_convert_check
        from .wifi import wlan_selftest

        beacon = flight.authority_state(SELFTEST_BEACON)
        if beacon != "granted":
            raise RuntimeError(f"baliza 0x51/0x13 de referencia leída como {beacon!r}, no 'granted'")
        udp = udp_loopback_check()
        geist = any(path.name == ui_fonts.GEIST_REGULAR for path in ui_fonts.font_files())
        line = (
            "[selftest] OK: av/bleak/PIL/tkinter"
            + (" + winrt" if sys.platform == "win32" else "")
            + f" importados - baliza granted - {udp} - {video_convert_check()} - {wlan_selftest()}"
            + f" - {detect.selftest_line()} - fuentes: {'Geist' if geist else 'respaldo'}"
            + f" - {legion_hid.selftest_line()}"
        )
        logger.info(line)
        if sys.stdout is not None:
            print(line)
        return 0
    except Exception as exc:  # importa cualquier fallo de empaquetado
        logger.exception("[selftest] FALLO: %s", exc)
        if sys.stdout is not None:
            print(f"[selftest] FALLO: {exc}")
        return 1


def _run_headless(ctrl: AppController, args: argparse.Namespace, ssid: str, psk: str) -> int:
    if args.ble:
        ctrl.start_ble_flow()
    elif args.no_wifi:
        ctrl.start_udp_only_flow()
    elif ssid and psk:
        ctrl.start_wifi_flow(ssid, psk)
    else:
        print("[error] En --headless indica --ble, --no-wifi o --ssid/--psk.")
        return 2
    seen_banner: tuple[str, str] | None = None
    try:
        while True:
            time.sleep(1.0)
            banner = (ctrl.banner_stage, ctrl.banner_text)
            if banner != seen_banner and banner[1]:
                seen_banner = banner
                print(f"[{banner[0]}] {banner[1]}")
            if ctrl.banner_stage == "error":
                return 1
            snap = ctrl.current_snapshot()
            if snap is None:
                continue
            batt = f"{snap.batt['soc']}%" if snap.batt else "—"
            alt = f"{snap.osd['height_m']:.1f}m" if snap.osd else "—"
            print(
                f"[{snap.stage}] {snap.status_text} | tx={snap.tx_packets} rx={snap.rx_packets} "
                f"vid_pkts={snap.video_packets} kept={snap.video_kept} dec={snap.video_decoded} "
                f"bat={batt} alt={alt}"
            )
            if snap.stage == "error":
                return 1
    except KeyboardInterrupt:
        return 0
    finally:
        ctrl.shutdown()


def main(argv: list[str] | None = None) -> int:
    args = build_parser().parse_args(argv)
    log_buffer = LogBuffer()
    logger = _setup_logger(log_buffer)

    if args.selftest:
        return _selftest(logger)

    if args.demo:
        from .demo import run_demo

        return run_demo(log_buffer)

    # Nunca volcar argv: lleva la PSK en claro.
    from . import __version__

    logger.info(
        "=== ally-neo v%s arranque | %s | Python %s | dry=%s | udp=%s:%s | ble=%s no_wifi=%s ===",
        __version__,
        platform.platform(),
        platform.python_version(),
        args.dry,
        args.ip,
        args.port,
        args.ble,
        args.no_wifi,
    )

    if sys.platform == "win32":
        if not acquire_single_instance():
            logger.warning("[app] ya hay otra instancia de Cometa abierta: esta se cierra sin tocar la Wi-Fi")
            _alert(
                "Cometa ya está abierta",
                "Cometa ya está abierta: usa la ventana que tienes.\n\n"
                "Si no responde, ciérrala con el botón de la ventana o desde el Administrador de tareas "
                "(ally-neo.exe) y vuelve a abrir Cometa.",
            )
            return 3
        # Síncrono y antes de cualquier conexión: un hilo podría volver a poner en
        # auto un perfil que la nueva conexión acaba de pausar.
        restored = restore_orphaned_profiles(_paused_profiles_file())
        if restored:
            # Solo el número: los nombres de las redes de casa no van al registro.
            logger.warning("[wifi] perfiles restaurados tras cierre brusco: %d", len(restored))

    cached = load_credentials()
    ssid = args.ssid or (cached.ssid if cached else "")
    psk = args.psk or (cached.passphrase if cached else "")

    if args.usb:
        try:
            creds = read_from_usb()
        except Exception as exc:
            logger.error("[usb] %s", exc)
            print(f"[usb] {exc}")
            return 2
        ssid, psk = creds.ssid, creds.passphrase
        logger.info("[usb] credenciales leídas: SSID=%s MAC=%s", ssid, creds.mac)

    settings = load_settings()
    logger.info("[ajustes] %s", settings_summary(settings))
    ctrl = AppController(
        ip=args.ip,
        port=args.port,
        dry=args.dry,
        gain=args.gain,
        wake_ap=args.wake_ap,
        ble_address=args.ble_address,
        record_path=args.record,
        logger=logger,
        settings=settings,
    )
    ctrl.force_capture = args.pcap  # solo esta ejecución: no se guarda en settings.json

    if args.headless:
        return _run_headless(ctrl, args, ssid, psk)

    from .display import VideoWindow

    auto_action = None
    if args.ble:
        auto_action = ctrl.start_ble_flow
    elif args.no_wifi:
        auto_action = ctrl.start_udp_only_flow
    elif args.ssid and args.psk:

        def auto_action() -> None:
            ctrl.start_wifi_flow(ssid, psk)

    win = VideoWindow(
        initial_ssid=ssid,
        initial_psk=psk,
        initial_dry=args.dry,
        log_buffer=log_buffer,
        on_connect_ble=ctrl.start_ble_flow,
        on_connect_wifi=ctrl.start_wifi_flow,
        on_connect_udp=ctrl.start_udp_only_flow,
        on_disconnect=ctrl.disconnect,
        on_takeoff=ctrl.takeoff,
        on_land=ctrl.land,
        on_force_land=ctrl.force_land,
        on_keyframe=ctrl.keyframe,
        on_toggle_dry=ctrl.set_dry,
        on_toggle_sport=ctrl.toggle_sport,
        on_toggle_record=ctrl.toggle_record,
        on_set_gain=ctrl.set_gain,
        on_go_home=ctrl.go_home,
        on_gimbal_abs=ctrl.gimbal_abs,
        on_toggle_csv=ctrl.toggle_csv,
        on_settings_changed=ctrl.update_settings,
        on_media_download=ctrl.media_download,
        initial_settings=settings,
        on_close=ctrl.shutdown,
        snapshot_provider=ctrl.current_snapshot,
        auto_action=auto_action,
        gamepad=ctrl.sticks,
    )
    ctrl.attach_window(win)

    try:
        win.run()
    except KeyboardInterrupt:
        pass
    finally:
        ctrl.shutdown()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
