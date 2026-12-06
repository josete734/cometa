"""Connect to the DJI Neo hidden Wi-Fi AP (192.168.2.1) on Windows 11 and macOS.

Windows 11 (Legion Go):
  Uses ``netsh wlan`` with a valid Microsoft WLANProfile XML containing
  ``<nonBroadcast>true</nonBroadcast>`` (required because the Neo AP hides its SSID).
  Temporarily switches other auto-connect Wi-Fi profiles to ``manual`` so Windows
  doesn't bounce back to home Wi-Fi when it sees "No internet", and ALWAYS restores
  them in ``close()``.

macOS:
  Uses ``networksetup -setairportnetwork``.
"""

from __future__ import annotations

import json
import logging
import os
import re
import shutil
import socket
import struct
import subprocess
import sys
import tempfile
import threading
import time
from collections.abc import Callable, Iterator
from pathlib import Path
from xml.sax.saxutils import escape as xml_escape

from .udp import DRONE_IP, DRONE_PORT

log = logging.getLogger(__name__)

_IS_WIN = sys.platform == "win32"
_IS_MAC = sys.platform == "darwin"

_CREATE_NO_WINDOW = getattr(subprocess, "CREATE_NO_WINDOW", 0)
# netsh escribe en la página OEM de la consola (cp850 en un Windows en español),
# no en la ANSI que aplica text=True (cp1252): «Casa de José» llegaba con la «é»
# rota y ese perfil no se podía pausar ni restaurar.
_NETSH_ENCODING = "oem" if _IS_WIN else "utf-8"


def local_drone_subnet_ip(
    target_ip: str = DRONE_IP,
    prefix: str = "192.168.2.",
) -> str | None:
    """Return local IPv4 on the drone subnet (e.g. '192.168.2.20') or None.

    Uses a non-sending UDP socket route lookup (locale-independent on Windows & macOS).
    """
    try:
        with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as s:
            s.connect((target_ip, DRONE_PORT))
            ip = s.getsockname()[0]
            if isinstance(ip, str) and ip.startswith(prefix):
                return ip
    except OSError:
        pass
    return None


def build_windows_profile_xml(
    ssid: str,
    passphrase: str,
    *,
    auth: str = "WPA2PSK",
    hidden: bool = True,
) -> str:
    """Build a Windows WLANProfile XML supporting hidden SSIDs (<nonBroadcast>true)."""
    if auth not in ("WPA2PSK", "WPA3SAE"):
        raise ValueError(f"unsupported Windows WLAN auth: {auth}")
    ssid_xml = xml_escape(ssid)
    ssid_hex = ssid.encode("utf-8").hex().upper()
    psk_xml = xml_escape(passphrase)
    non_broadcast = "true" if hidden else "false"
    return (
        '<?xml version="1.0"?>\n'
        '<WLANProfile xmlns="http://www.microsoft.com/networking/WLAN/profile/v1">\n'
        f"  <name>{ssid_xml}</name>\n"
        "  <SSIDConfig>\n"
        "    <SSID>\n"
        f"      <hex>{ssid_hex}</hex>\n"
        f"      <name>{ssid_xml}</name>\n"
        "    </SSID>\n"
        f"    <nonBroadcast>{non_broadcast}</nonBroadcast>\n"
        "  </SSIDConfig>\n"
        "  <connectionType>ESS</connectionType>\n"
        "  <connectionMode>manual</connectionMode>\n"
        "  <MSM>\n"
        "    <security>\n"
        "      <authEncryption>\n"
        f"        <authentication>{auth}</authentication>\n"
        "        <encryption>AES</encryption>\n"
        "        <useOneX>false</useOneX>\n"
        "      </authEncryption>\n"
        "      <sharedKey>\n"
        "        <keyType>passPhrase</keyType>\n"
        "        <protected>false</protected>\n"
        f"        <keyMaterial>{psk_xml}</keyMaterial>\n"
        "      </sharedKey>\n"
        "    </security>\n"
        "  </MSM>\n"
        "</WLANProfile>\n"
    )


def _log_safe(text: str, args: tuple[str, ...]) -> str:
    """Sin redes de casa ni rutas del usuario: el log se comparte para depurar. El dron sí se ve."""
    for key, sep, value in (a.partition("=") for a in args):
        if sep and value and key in ("name", "ssid", "filename") and not value.upper().startswith("DJI-"):
            text = text.replace(value, "<ruta>" if key == "filename" else "<red>")
    return text


def _run_netsh(*args: str, timeout: float = 10.0) -> subprocess.CompletedProcess[str]:
    res = subprocess.run(
        ["netsh", "wlan", *args],
        check=False,
        capture_output=True,
        encoding=_NETSH_ENCODING,
        errors="replace",
        timeout=timeout,
        creationflags=_CREATE_NO_WINDOW if _IS_WIN else 0,
    )
    # Cada comando queda en el log (DEBUG en ally-neo.log); los fallos, visibles.
    joined = _log_safe(" ".join(args), args)
    if res.returncode != 0:
        detail = ((res.stderr or "") + " " + (res.stdout or "")).strip().replace("\n", " | ")
        log.warning("netsh %s -> rc=%d %s", joined, res.returncode, _log_safe(detail, args)[:300])
    else:
        log.debug("netsh %s -> ok", joined)
    return res


def parse_netsh_profiles(output: str) -> list[str]:
    """Parse ``netsh wlan show profiles`` output in English, Spanish, or any locale."""
    profiles: list[str] = []
    seen_sep = False
    for raw_line in output.splitlines():
        line = raw_line.strip()
        if not line:
            continue
        if set(line) == {"-"} and len(line) >= 5:
            seen_sep = True
            continue
        if seen_sep and ":" in line:
            _, value = line.split(":", 1)
            name = value.strip()
            if name and name not in profiles:
                profiles.append(name)
    return profiles


def _connected_ssids(output: str) -> Iterator[str]:
    # One SSID per connected interface. Avoid BSSID and empty/disconnected entries.
    for line in output.splitlines():
        key, _, name = line.partition(":")
        if key.strip().lower() == "ssid" and name.strip():
            yield name.strip()


def parse_netsh_current_ssid(output: str) -> str | None:
    """Parse the first active SSID from ``netsh wlan show interfaces`` (ignoring BSSID)."""
    return next(_connected_ssids(output), None)


def parse_wlan_link(output: str) -> dict:
    """Señal (%), canal y tipo de radio de ``netsh wlan show interfaces`` (EN/ES).

    El % de Windows es una cifra gruesa (no RSSI), útil solo como tendencia.
    """
    out: dict = {"signal": None, "channel": None, "radio": None}
    for raw_line in output.splitlines():
        if ":" not in raw_line:
            continue
        key, val = (x.strip() for x in raw_line.split(":", 1))
        low = key.lower()
        # "Señal" llega como "Se¤al" si netsh (OEM cp850) se decodifica como cp1252.
        if low.startswith(("signal", "se")) and "%" in val:
            m = re.search(r"(\d+)\s*%", val)
            if m:
                out["signal"] = int(m.group(1))
        elif low.startswith(("channel", "canal")):
            m = re.match(r"(\d+)", val)
            if m:
                out["channel"] = int(m.group(1))
        elif low.startswith(("radio type", "tipo de radio")):
            out["radio"] = val or None
    return out


# --- Modo baja latencia de la WLAN (Windows) ------------------------------------
# WlanSetInterface (wlanapi.h): votos de este cliente que solo valen con la interfaz
# conectada; Windows los anula al desconectarse y al cerrar el handle.
_WLAN_OP_BACKGROUND_SCAN = 2
_WLAN_OP_MEDIA_STREAMING = 3
_WLAN_CONNECTED = 1
_WLAN_INFO_SIZE = 532  # WLAN_INTERFACE_INFO: GUID (16) + WCHAR[256] (512) + estado (4)


def _connected_wlan_guids(raw: bytes) -> list[bytes]:
    """GUIDs (16 B) de las interfaces conectadas de un WLAN_INTERFACE_INFO_LIST."""
    (count,) = struct.unpack_from("<I", raw, 0)
    guids = []
    for i in range(count):
        base = 8 + i * _WLAN_INFO_SIZE
        if struct.unpack_from("<i", raw, base + 528)[0] == _WLAN_CONNECTED:
            guids.append(raw[base : base + 16])
    return guids


class _WlanApi:
    """wlanapi.dll por ctypes con las firmas reales: una mal puesta tumba el proceso."""

    def __init__(self) -> None:
        import ctypes
        from ctypes import wintypes

        self._ct = ctypes
        dll = ctypes.WinDLL("wlanapi.dll")
        handle, dword, ptr = wintypes.HANDLE, wintypes.DWORD, ctypes.c_void_p
        dll.WlanOpenHandle.argtypes = [dword, ptr, ctypes.POINTER(dword), ctypes.POINTER(handle)]
        dll.WlanCloseHandle.argtypes = [handle, ptr]
        dll.WlanEnumInterfaces.argtypes = [handle, ptr, ctypes.POINTER(ptr)]
        dll.WlanSetInterface.argtypes = [handle, ptr, ctypes.c_int, dword, ptr, ptr]
        dll.WlanFreeMemory.argtypes = [ptr]
        dll.WlanFreeMemory.restype = None
        for fn in (dll.WlanOpenHandle, dll.WlanCloseHandle, dll.WlanEnumInterfaces, dll.WlanSetInterface):
            fn.restype = dword
        self._dll = dll
        self._handle_t, self._dword_t = handle, dword

    def open(self):
        ct = self._ct
        version, handle = self._dword_t(), self._handle_t()
        rc = self._dll.WlanOpenHandle(2, None, ct.byref(version), ct.byref(handle))
        if rc:
            raise OSError(rc, "WlanOpenHandle")
        return handle

    def close(self, handle) -> None:
        self._dll.WlanCloseHandle(handle, None)

    def interfaces(self, handle) -> bytes:
        ct = self._ct
        lst = ct.c_void_p()
        rc = self._dll.WlanEnumInterfaces(handle, None, ct.byref(lst))
        if rc:
            raise OSError(rc, "WlanEnumInterfaces")
        if not lst.value:
            return bytes(8)
        try:
            count = ct.c_uint32.from_address(lst.value).value
            return ct.string_at(lst.value, 8 + count * _WLAN_INFO_SIZE)
        finally:
            self._dll.WlanFreeMemory(lst)

    def set_bool(self, handle, guid: bytes, opcode: int, value: bool) -> int:
        ct = self._ct
        g = (ct.c_ubyte * 16).from_buffer_copy(guid)
        v = ct.c_int(1 if value else 0)  # BOOL
        return self._dll.WlanSetInterface(handle, ct.addressof(g), opcode, 4, ct.addressof(v), None)


class WlanLowLatency:
    """Sin escaneo de fondo y con modo streaming mientras la sesión vuela (Windows).

    El escaneo de fondo de Windows saca la radio del canal del Neo cada poco: picos
    de latencia en los sticks y frames de vídeo rotos. Windows anula los votos al
    reasociar, así que la sonda RF los reaplica cada 5 s; release() los retira.
    """

    def __init__(self, api_factory: Callable[[], _WlanApi] = _WlanApi) -> None:
        self._factory = api_factory
        self._lock = threading.Lock()
        self._api: _WlanApi | None = None
        self._handle = None
        self._logged: set[bytes] = set()
        self._warned = False

    def apply(self) -> None:
        with self._lock:
            try:
                if self._handle is None:
                    self._api = self._api or self._factory()
                    self._handle = self._api.open()
                api, handle = self._api, self._handle
                for guid in _connected_wlan_guids(api.interfaces(handle)):
                    rc_scan = api.set_bool(handle, guid, _WLAN_OP_BACKGROUND_SCAN, False)
                    rc_stream = api.set_bool(handle, guid, _WLAN_OP_MEDIA_STREAMING, True)
                    if guid not in self._logged:
                        self._logged.add(guid)
                        log.info(
                            "[wifi] baja latencia: escaneo de fondo %s, modo streaming %s",
                            "off" if rc_scan == 0 else f"sin cambiar (rc={rc_scan})",
                            "on" if rc_stream == 0 else f"sin cambiar (rc={rc_stream})",
                        )
            except Exception as exc:  # sin Wi-Fi, servicio parado o DLL ausente
                # Un handle muerto (WlanSvc reiniciado) no revive: la próxima sonda abre otro.
                self._close_handle()
                if not self._warned:
                    self._warned = True
                    log.warning("[wifi] modo baja latencia no disponible: %s", exc)

    def release(self) -> None:
        with self._lock:
            self._close_handle()
            self._logged.clear()

    def _close_handle(self) -> None:
        if self._handle is not None and self._api is not None:
            try:
                self._api.close(self._handle)
            except Exception:
                pass
        self._handle = None


LOW_LATENCY = WlanLowLatency()


def wlan_selftest() -> str:
    """Selftest: firmas de wlanapi.dll con un voto neutro (escaneo de fondo activado)."""
    if not _IS_WIN:
        return "wlan n/a"
    try:
        api = _WlanApi()
        handle = api.open()
        try:
            guids = _connected_wlan_guids(api.interfaces(handle))
            rcs = [api.set_bool(handle, g, _WLAN_OP_BACKGROUND_SCAN, True) for g in guids]
        finally:
            api.close(handle)
        if not guids:
            return "wlan parcial (sin Wi-Fi conectada: WlanSetInterface sin probar)"
        return f"wlan ok ({len(guids)} conectada(s), rc={rcs})"
    except Exception as exc:
        return f"wlan no disponible ({exc})"


def wlan_link_probe(
    managed: WindowsWifiConnection | None = None,
    session_active: Callable[[], bool] | None = None,
) -> dict | None:
    """Sonda para el heartbeat de la sesión (solo Windows; None en el resto)."""
    if not _IS_WIN:
        return None
    res = _run_netsh("show", "interfaces", timeout=3.0)
    if res.returncode != 0:
        return None
    if managed is not None and session_active is not None:
        managed.rejoin_if_needed(res.stdout, session_active)
    if session_active is not None and session_active():
        LOW_LATENCY.apply()
    info = parse_wlan_link(res.stdout)
    return info if info["signal"] is not None or info["channel"] is not None else None


def _read_paused(path: Path) -> list[str]:
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return []
    return [n for n in data if isinstance(n, str) and n] if isinstance(data, list) else []


def _write_paused(path: Path, names: list[str]) -> None:
    """Guarda (unión con lo previo, escritura atómica) los perfiles puestos en manual."""
    merged = list(dict.fromkeys([*_read_paused(path), *names]))
    path.parent.mkdir(parents=True, exist_ok=True)
    tmp = path.with_suffix(".tmp")
    tmp.write_text(json.dumps(merged, ensure_ascii=False), encoding="utf-8")
    os.replace(tmp, path)


def _set_auto(names: list[str]) -> tuple[list[str], list[str]]:
    ok: list[str] = []
    failed: list[str] = []
    for name in names:
        try:
            res = _run_netsh("set", "profileparameter", f"name={name}", "connectionmode=auto")
            (ok if res.returncode == 0 else failed).append(name)
        except Exception:
            failed.append(name)
    return ok, failed


def _keep_failed(path: Path | None, failed: list[str]) -> None:
    """El registro solo desaparece cuando todo se restauró; si no, queda lo pendiente."""
    if path is None:
        return
    try:
        if failed:
            tmp = path.with_suffix(".tmp")
            tmp.write_text(json.dumps(failed, ensure_ascii=False), encoding="utf-8")
            os.replace(tmp, path)
        else:
            path.unlink(missing_ok=True)
    except OSError:
        pass


def restore_orphaned_profiles(path: Path) -> list[str]:
    """Si un cierre brusco dejó perfiles Wi-Fi en manual, los vuelve a auto."""
    if not path.exists():
        return []
    names = _read_paused(path)
    try:
        # Un perfil borrado desde entonces fallaría para siempre: se da por cerrado.
        existing = set(parse_netsh_profiles(_run_netsh("show", "profiles").stdout))
        if existing:
            names = [n for n in names if n in existing]
    except Exception:
        pass
    restored, failed = _set_auto(names)
    _keep_failed(path, failed)
    if restored:
        log.info("perfiles Wi-Fi restaurados tras cierre brusco: %d", len(restored))  # sin nombres de casa
    return restored


def is_netsh_profile_auto(profile_detail: str) -> bool:
    """True if ``netsh wlan show profile name=...`` shows auto-connect (EN/ES)."""
    for raw_line in profile_detail.splitlines():
        low = raw_line.lower()
        if ("connection mode" in low or "modo de conexi" in low) and ":" in low:
            val = low.split(":", 1)[1]
            return "auto" in val
    return False


class ManualWifiConnection:
    """No-op Wi-Fi manager for ``--no-wifi`` (user already connected manually)."""

    def __init__(self, target_ip: str = DRONE_IP):
        self.target_ip = target_ip
        self.local_ip: str | None = local_drone_subnet_ip(target_ip)

    def close(self) -> None:
        return


class WindowsWifiConnection:
    """Manage hidden-SSID DJI Neo connection on Windows 11 via ``netsh wlan``."""

    def __init__(
        self,
        ssid: str,
        passphrase: str,
        *,
        target_ip: str = DRONE_IP,
        timeout: float = 28.0,
        on_status: Callable[[str], None] | None = None,
        paused_file: Path | None = None,
        cancel: threading.Event | None = None,
    ):
        self.ssid = ssid
        # Desconectar o relanzar aborta la espera y restaura la red de casa ya, no en 28 s.
        self.cancel = cancel or threading.Event()
        # Registro en disco de perfiles pausados: si la app muere, el siguiente
        # arranque los restaura (restore_orphaned_profiles).
        self.paused_file = paused_file
        self.passphrase = passphrase
        self.target_ip = target_ip
        self.timeout = timeout
        self.on_status = on_status
        self.local_ip: str | None = None
        self._paused_profiles: list[str] = []
        self._previous_ssid: str | None = None
        self._rejoin_lock = threading.Lock()
        self._closed = False
        self._next_rejoin = 0.0

    def _emit(self, msg: str) -> None:
        if self.on_status is not None:
            self.on_status(msg)

    def _raise_if_cancelled(self, wait: float = 0.0) -> None:
        if self.cancel.wait(wait):
            raise RuntimeError("Conexión Wi-Fi cancelada")

    def _add_profile(self, auth: str) -> None:
        xml_text = build_windows_profile_xml(self.ssid, self.passphrase, auth=auth, hidden=True)
        tmp_path: str | None = None
        try:
            with tempfile.NamedTemporaryFile(
                mode="w",
                encoding="utf-8",
                suffix=".xml",
                prefix="ally-neo-wlan-",
                delete=False,
            ) as fh:
                fh.write(xml_text)
                tmp_path = fh.name
            # user=current: sin elevación. `user=all` (default de netsh) exige admin
            # y el .exe corre como usuario normal -> "Access is denied".
            res = _run_netsh("add", "profile", f"filename={tmp_path}", "user=current")
            if res.returncode != 0:
                detail = (res.stderr or res.stdout or "").strip()
                raise RuntimeError(f"netsh add profile ({auth}) falló: {detail}")
            log.info("perfil Wi-Fi oculto '%s' (%s) añadido (user=current)", self.ssid, auth)
        finally:
            if tmp_path:
                try:
                    os.unlink(tmp_path)
                except OSError:
                    pass

    def _pause_other_auto_profiles(self) -> None:
        try:
            ifaces = _run_netsh("show", "interfaces")
            cur = parse_netsh_current_ssid(ifaces.stdout)
            if cur and cur != self.ssid:
                self._previous_ssid = cur
        except Exception:
            pass

        try:
            listing = _run_netsh("show", "profiles")
            names = parse_netsh_profiles(listing.stdout)
        except Exception:
            return

        for name in names:
            if name == self.ssid:
                continue
            if self.cancel.is_set():
                break
            try:
                detail = _run_netsh("show", "profile", f"name={name}")
                if is_netsh_profile_auto(detail.stdout):
                    res = _run_netsh("set", "profileparameter", f"name={name}", "connectionmode=manual")
                    if res.returncode != 0:
                        continue
                    self._paused_profiles.append(name)
                    if self.paused_file is not None:
                        try:
                            _write_paused(self.paused_file, [name])
                        except OSError:
                            pass
            except Exception:
                continue
        if self._paused_profiles:
            log.info("perfiles pausados (auto→manual): %d", len(self._paused_profiles))  # sin nombres de casa

    def connect(self) -> str:
        existing = local_drone_subnet_ip(self.target_ip)
        if existing:
            self.local_ip = existing
            self._emit(f"Wi-Fi: ya en la subred del dron ({existing}).")
            return existing

        self._emit(f"Wi-Fi: preparando perfil oculto para {self.ssid}...")
        switched_wpa3 = False
        deadline = time.monotonic() + self.timeout
        attempt = 0
        try:
            # Dentro del try: si falla el perfil del Neo, los de casa se restauran ya.
            self._pause_other_auto_profiles()
            self._raise_if_cancelled()
            self._add_profile("WPA2PSK")
            while time.monotonic() < deadline:
                self._raise_if_cancelled()  # sin netsh connect al Neo tras cancelar
                if attempt % 2 == 0:
                    _run_netsh("connect", f"name={self.ssid}", f"ssid={self.ssid}")
                self._raise_if_cancelled(1.0)
                ip = local_drone_subnet_ip(self.target_ip)
                if ip:
                    self.local_ip = ip
                    self._emit(f"Wi-Fi: conectado a {self.ssid} ({ip}).")
                    return ip
                attempt += 1
                if not switched_wpa3 and attempt >= max(6, int(self.timeout // 2)):
                    try:
                        self._add_profile("WPA3SAE")
                        switched_wpa3 = True
                        self._emit(f"Wi-Fi: reintentando {self.ssid} con WPA3-SAE...")
                    except RuntimeError:
                        switched_wpa3 = True
        except Exception:
            self.close()
            raise

        self.close()
        raise RuntimeError(
            f"No se obtuvo IP 192.168.2.* tras conectar a '{self.ssid}'. "
            "Comprueba que el Neo esté encendido, sin DJI Fly conectado, o usa BLE Auto primero."
        )

    def rejoin_if_needed(self, interfaces: str, session_active: Callable[[], bool]) -> None:
        """Recover the managed WLAN on the RF worker if both association and route are lost."""
        if self.ssid in _connected_ssids(interfaces):
            return  # Already associated, possibly waiting for DHCP.
        with self._rejoin_lock:
            now = time.monotonic()
            if self._closed or now < self._next_rejoin or not session_active():
                return
            if local_drone_subnet_ip(self.target_ip):
                return
            # Do not recreate the profile or change other profiles on a transient loss.
            self._next_rejoin = now + 10.0
            log.info("[wifi] enlace perdido, solicitando reasociación a %s", self.ssid)
            _run_netsh("connect", f"name={self.ssid}", f"ssid={self.ssid}", timeout=3.0)

    def close(self) -> None:
        # A rejoin already submitted to netsh must finish before restoring the previous SSID.
        with self._rejoin_lock:
            self._closed = True
        ok, failed = _set_auto(self._paused_profiles)
        self._paused_profiles.clear()
        if failed:
            log.warning("%d perfiles sin volver a auto (se reintentará al arrancar)", len(failed))
        # Une con lo que hubiera (otro crash) y deja solo lo no restaurado.
        if self.paused_file is not None:
            pending = [n for n in _read_paused(self.paused_file) if n not in ok] + failed
            _keep_failed(self.paused_file, list(dict.fromkeys(pending)))
        if self._previous_ssid:
            prev = self._previous_ssid
            self._previous_ssid = None
            try:
                _run_netsh("connect", f"name={prev}", f"ssid={prev}")
            except Exception:
                pass


# ---------------------------------------------------------------------------
# macOS: networksetup
# ---------------------------------------------------------------------------
def _mac_wifi_device() -> str:
    out = subprocess.run(
        ["networksetup", "-listallhardwareports"],
        capture_output=True,
        text=True,
        check=True,
    ).stdout
    m = re.search(
        r"Hardware Port:\s*(?:Wi-Fi|AirPort)\s*\nDevice:\s*(\w+)",
        out,
        re.MULTILINE,
    )
    return m.group(1) if m else "en0"


class MacWifiConnection:
    """Connect to the DJI Neo AP on macOS via ``networksetup``."""

    def __init__(
        self,
        ssid: str,
        passphrase: str,
        *,
        target_ip: str = DRONE_IP,
        timeout: float = 20.0,
        on_status: Callable[[str], None] | None = None,
        cancel: threading.Event | None = None,
    ):
        self.ssid = ssid
        self.passphrase = passphrase
        self.target_ip = target_ip
        self.timeout = timeout
        self.on_status = on_status
        self.cancel = cancel or threading.Event()
        self.local_ip: str | None = None
        self._device = _mac_wifi_device()

    def connect(self) -> str:
        existing = local_drone_subnet_ip(self.target_ip)
        if existing:
            self.local_ip = existing
            return existing
        if not shutil.which("networksetup"):
            raise RuntimeError("networksetup no encontrado en macOS.")
        if self.on_status:
            self.on_status(f"Wi-Fi (macOS): uniendo {self._device} a {self.ssid}...")
        res = subprocess.run(
            ["networksetup", "-setairportnetwork", self._device, self.ssid, self.passphrase],
            check=False,
            capture_output=True,
            text=True,
        )
        if res.returncode != 0:
            raise RuntimeError(f"networksetup falló: {(res.stderr or res.stdout).strip()}")
        deadline = time.monotonic() + self.timeout
        while time.monotonic() < deadline:
            ip = local_drone_subnet_ip(self.target_ip)
            if ip:
                self.local_ip = ip
                return ip
            if self.cancel.wait(0.5):
                raise RuntimeError("Conexión Wi-Fi cancelada")
        raise RuntimeError(f"Asociado a {self.ssid} pero no llegó IP 192.168.2.*.")

    def close(self) -> None:
        return


def connect_wifi(
    ssid: str,
    passphrase: str,
    *,
    target_ip: str = DRONE_IP,
    timeout: float = 28.0,
    on_status: Callable[[str], None] | None = None,
    paused_file: Path | None = None,
    cancel: threading.Event | None = None,
) -> WindowsWifiConnection | MacWifiConnection:
    """Connect to the DJI Neo AP on the current OS and wait for IP 192.168.2.*."""
    if _IS_WIN:
        conn = WindowsWifiConnection(
            ssid,
            passphrase,
            target_ip=target_ip,
            timeout=timeout,
            on_status=on_status,
            paused_file=paused_file,
            cancel=cancel,
        )
        conn.connect()
        return conn
    if _IS_MAC:
        conn = MacWifiConnection(
            ssid, passphrase, target_ip=target_ip, timeout=timeout, on_status=on_status, cancel=cancel
        )
        conn.connect()
        return conn
    raise RuntimeError(f"Wi-Fi automático no soportado en {sys.platform}; usa --no-wifi.")
