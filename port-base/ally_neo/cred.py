"""Wi-Fi credential storage, persistent client identity, and USB DUML extractor.

USB extraction uses the same DJI bulk DUML flow as n0nexist/DJI-Wifi-Extractor
(VID 0x2CA3, sender 0x0A -> receiver 0x07, cmd_set 0x07, cmd_ids 0x07/0x0E/0x0C).
Requires optional ``pyusb`` + libusb0 driver (from DJI Assistant 2 on Windows).
"""

from __future__ import annotations

import functools
import json
import os
import secrets
import shutil
import sys
from dataclasses import asdict, dataclass
from pathlib import Path

from .duml import DumlPacket, parse_frames

DJI_USB_VID = 0x2CA3
_CREDS_FILENAME = "wifi_creds.json"
_IDENTITY_FILENAME = "ble_identity.json"


@dataclass(frozen=True)
class WifiCredentials:
    ssid: str
    passphrase: str
    mac: str = ""

    def __repr__(self) -> str:
        return f"WifiCredentials(ssid={self.ssid!r}, passphrase='***', mac={self.mac!r})"


# Lo que el usuario quiere ver (fotos, CSV, vídeo, diagnósticos) va a Documentos;
# el resto (log, credenciales, ajustes) a la carpeta de datos de la app.
_USER_FILE_PATTERNS = ("foto-*", "telemetria-*", "vuelo-*", "diagnostico-*", "media")


def _windows_documents() -> Path:
    try:
        import ctypes

        buf = ctypes.create_unicode_buffer(260)
        # CSIDL_PERSONAL=5: respeta la redirección de Documentos a OneDrive.
        if ctypes.windll.shell32.SHGetFolderPathW(None, 5, None, 0, buf) == 0 and buf.value:  # type: ignore[attr-defined]
            return Path(buf.value)
    except Exception:
        pass
    return Path.home() / "Documents"


def migrate_legacy_dir(legacy: Path, config: Path, user: Path) -> list[str]:
    """Mueve ~/.ally-neo (v0.x) a las carpetas nuevas sin pisar nada; devuelve lo movido."""
    if not legacy.is_dir():
        return []
    moved: list[str] = []
    for item in sorted(legacy.iterdir()):
        dest_dir = user if any(item.match(p) for p in _USER_FILE_PATTERNS) else config
        dest = dest_dir / item.name
        if dest.exists():
            continue
        try:
            dest_dir.mkdir(parents=True, exist_ok=True)
            shutil.move(str(item), str(dest))
            moved.append(item.name)
        except OSError:
            pass  # fichero en uso (otra instancia vieja abierta): se queda donde estaba
    try:
        legacy.rmdir()  # solo si quedó vacía
    except OSError:
        pass
    return moved


@functools.cache
def _migrate_once(base: Path) -> None:
    migrate_legacy_dir(Path.home() / ".ally-neo", base, user_dir())


def config_dir() -> Path:
    """Datos internos: %LOCALAPPDATA%\\ally-neo en Windows, ~/.ally-neo en el resto.

    ALLY_NEO_HOME lo sustituye todo (tests y pruebas aisladas).
    """
    override = os.environ.get("ALLY_NEO_HOME")
    if override:
        base = Path(override)
    elif sys.platform == "win32":
        local = os.environ.get("LOCALAPPDATA") or str(Path.home() / "AppData" / "Local")
        base = Path(local) / "ally-neo"
        _migrate_once(base)
    else:
        base = Path.home() / ".ally-neo"
    base.mkdir(parents=True, exist_ok=True)
    return base


def user_dir() -> Path:
    """Fotos, vídeos, CSV y diagnósticos: Documentos\\ally-neo en Windows."""
    override = os.environ.get("ALLY_NEO_HOME")
    if override:
        base = Path(override)
    elif sys.platform == "win32":
        base = _windows_documents() / "ally-neo"
    else:
        base = Path.home() / ".ally-neo"
    base.mkdir(parents=True, exist_ok=True)
    return base


def credentials_path() -> Path:
    return config_dir() / _CREDS_FILENAME


def identity_path() -> Path:
    return config_dir() / _IDENTITY_FILENAME


def atomic_write_text(target: Path, text: str) -> None:
    """Escribe a un temporal y lo cambia de golpe: un corte a medias no deja el fichero truncado."""
    tmp = target.with_name(target.name + ".tmp")
    tmp.write_text(text, encoding="utf-8")
    os.replace(tmp, target)


def save_credentials(creds: WifiCredentials, path: Path | None = None) -> Path:
    target = path or credentials_path()
    target.parent.mkdir(parents=True, exist_ok=True)
    atomic_write_text(target, json.dumps(asdict(creds), indent=2, ensure_ascii=False) + "\n")
    return target


def load_credentials(path: Path | None = None) -> WifiCredentials | None:
    target = path or credentials_path()
    if not target.is_file():
        return None
    try:
        data = json.loads(target.read_text(encoding="utf-8"))
        ssid = str(data.get("ssid", "")).strip()
        psk = str(data.get("passphrase", "")).strip()
        mac = str(data.get("mac", "")).strip()
        if not ssid or not psk:
            return None
        return WifiCredentials(ssid=ssid, passphrase=psk, mac=mac)
    except (OSError, ValueError, TypeError):
        return None


def forget_ble_identity(path: Path | None = None) -> bool:
    """Aparta la identidad BLE (sin leerla) a ``.old``: el próximo emparejamiento pide el botón del Neo."""
    target = path or identity_path()
    try:
        target.replace(target.with_name(target.name + ".old"))
    except FileNotFoundError:
        return False
    return True


def load_or_create_ble_identity(path: Path | None = None) -> str:
    """Return a persistent 32-char uppercase hex client ID for BLE 0x07/0x45."""
    target = path or identity_path()
    if target.is_file():
        try:
            data = json.loads(target.read_text(encoding="utf-8"))
            ident = str(data.get("identification_id", "")).strip()
            if len(ident) == 32 and ident.isascii():
                return ident
        except (OSError, ValueError, TypeError):
            pass
    ident = secrets.token_hex(16).upper()
    target.parent.mkdir(parents=True, exist_ok=True)
    atomic_write_text(target, json.dumps({"identification_id": ident}, indent=2) + "\n")
    return ident


def _usb_query_frame(cmd_id: int, seq: int) -> bytes:
    return DumlPacket(0x0A, 0x07, seq, 0x40, 0x07, cmd_id, b"").encode()


def _decode_counted_field(payload: bytes) -> str:
    if len(payload) < 2 or payload[0] != 0x00:
        return ""
    ln = payload[1]
    raw = payload[2 : 2 + ln] if len(payload) >= 2 + ln else payload[2:]
    return raw.rstrip(b"\x00").decode("utf-8", errors="replace").strip()


def _decode_mac_field(payload: bytes) -> str:
    if len(payload) >= 7 and payload[0] == 0x00:
        return ":".join(f"{b:02X}" for b in payload[1:7])
    return ""


def read_from_usb(timeout: float = 8.0) -> WifiCredentials:
    """Read SSID, PSK, and MAC from a DJI Neo plugged in via USB-C (VID 0x2CA3)."""
    try:
        import usb.core  # type: ignore[import-not-found]
        import usb.util  # type: ignore[import-not-found]
    except ImportError as exc:
        raise RuntimeError(
            "La lectura por USB requiere 'pyusb' y el driver libusb0 (DJI Assistant 2). "
            "Usa --ble o --ssid/--psk."
        ) from exc

    dev = usb.core.find(idVendor=DJI_USB_VID)
    if dev is None:
        raise RuntimeError("No se encontró ningún dron DJI (VID 0x2CA3) conectado por USB.")

    ep_out = None
    ep_in = None
    claimed_intf = None
    try:
        cfg = dev.get_active_configuration()
    except Exception:
        dev.set_configuration()
        cfg = dev.get_active_configuration()

    for intf in cfg:
        outs = [
            e
            for e in intf
            if usb.util.endpoint_direction(e.bEndpointAddress) == usb.util.ENDPOINT_OUT
            and usb.util.endpoint_type(e.bmAttributes) == usb.util.ENDPOINT_TYPE_BULK
        ]
        ins = [
            e
            for e in intf
            if usb.util.endpoint_direction(e.bEndpointAddress) == usb.util.ENDPOINT_IN
            and usb.util.endpoint_type(e.bmAttributes) == usb.util.ENDPOINT_TYPE_BULK
        ]
        if outs and ins:
            ep_out, ep_in, claimed_intf = outs[0], ins[0], intf.bInterfaceNumber
            break

    if ep_out is None or ep_in is None:
        raise RuntimeError("No se encontró interfaz bulk DUML en el dispositivo USB DJI.")

    timeout_ms = max(500, int(timeout * 1000))
    results: dict[int, bytes] = {}
    try:
        for idx, cmd_id in enumerate((0x07, 0x0E, 0x0C), start=1):
            ep_out.write(_usb_query_frame(cmd_id, idx), timeout=timeout_ms)
            for _ in range(8):
                try:
                    raw = bytes(ep_in.read(512, timeout=timeout_ms))
                except Exception:
                    break
                for pkt in parse_frames(raw, recurse_tunnel=False):
                    if pkt.cmd_set == 0x07 and pkt.cmd_id == cmd_id and (pkt.cmd_type & 0x80):
                        results[cmd_id] = pkt.payload
                        break
                if cmd_id in results:
                    break
    finally:
        if claimed_intf is not None:
            try:
                usb.util.release_interface(dev, claimed_intf)
            except Exception:
                pass

    ssid = _decode_counted_field(results.get(0x07, b""))
    psk = _decode_counted_field(results.get(0x0E, b""))
    mac = _decode_mac_field(results.get(0x0C, b""))
    if not ssid or not psk:
        raise RuntimeError("El dron no devolvió SSID/PSK por USB (comprueba encendido y driver).")
    creds = WifiCredentials(ssid=ssid, passphrase=psk, mac=mac)
    save_credentials(creds)
    return creds
