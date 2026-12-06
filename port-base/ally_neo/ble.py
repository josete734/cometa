"""BLE QuickConnect for DJI Neo 1/2 via GATT 0xFFF0 (WinRT on Windows 11, CoreBluetooth on macOS).

Protocol verified across dji-neo2-lan-client, KonradIT/osmosis, yigitkonur/lib-osmo-ble,
and lslv1243/neo-control:
  1. Connect without OS bonding (``pair=False``), subscribe to 0xFFF4.
  2. Write DUML frames (write-without-response, paced >= 80 ms) to 0xFFF5:
     - 0x07/0x45 SetPairingPIN: PackString(persistent_32B_id) + PackString("DJI FLY")
       * Reply ``00 01`` -> already authorized. Replies are matched by cmd_id
         (the drone does not reliably echo the request seq).
       * Reply ``00 02`` -> user must hold the Neo power button for 2-3 s.
         Drone pushes 0x07/0x46 (cmd_type=0x40); client MUST immediately ACK
         with 0xC0 0x07 0x46 0x00 using the push's exact seq.
     - 0x07/0x93 WLM device link report (port 9003 + 19-char client SN).
     - 0x07/0x0C GetWifiMac  -> [0x00][6B BSSID]
     - 0x07/0x07 GetWifiSsid -> [0x00][len][SSID]
     - 0x07/0x0E GetWifiPsk  -> [0x00][len][PSK]
     - Optional 0x07/0x47 ConnectToWiFi (AP wake nudge).
"""

from __future__ import annotations

import asyncio
import struct
import threading
from collections.abc import Callable
from dataclasses import dataclass
from pathlib import Path
from typing import Any

from .cred import WifiCredentials, load_or_create_ble_identity, save_credentials
from .duml import DumlPacket, DumlStreamDecoder
from .flight import DEFAULT_CLIENT_SN19
from .udp import DRONE_PORT

SERVICE_UUID = "0000fff0-0000-1000-8000-00805f9b34fb"
NOTIFY_UUID = "0000fff4-0000-1000-8000-00805f9b34fb"
WRITE_UUID = "0000fff5-0000-1000-8000-00805f9b34fb"
DJI_COMPANY_ID = 0x08AA

# docs/protocolos-dji-neo.md §2.2 CRITICAL 2: "iPhone"/"osmo" no reciben credenciales;
# el token verificado en dji-neo2-lan-client/osmosis es "DJI FLY".
PAIR_MODEL_PRIMARY = "DJI FLY"
PAIR_MODEL_FALLBACK = "DJI Fly"
WRITE_PACE_S = 0.08
MAX_WRITE_CHUNK = 240


class BleQuickConnectError(RuntimeError):
    """Raised when BLE discovery, pairing, or credential retrieval fails."""


class _RetryablePairError(BleQuickConnectError):
    """Sin respuesta a 0x07/0x45: el único fallo que permite probar el otro token."""


class _NotNeoCandidate(BleQuickConnectError):
    """Conexión o servicio FFF0 falló en este dispositivo: probar el siguiente candidato."""


@dataclass(frozen=True)
class BleCandidate:
    address: str
    name: str
    rssi: int
    has_fff0: bool
    has_dji_mfr: bool


# ---------------------------------------------------------------------------
# Pure protocol builders & parsers (unit-testable without Bluetooth hardware)
# ---------------------------------------------------------------------------
def pack_string(text: str) -> bytes:
    raw = text.encode("utf-8")
    if len(raw) > 255:
        raise ValueError("BLE string exceeds 255 bytes")
    return bytes((len(raw),)) + raw


def build_pair_pin_request(
    seq: int,
    identification_id: str,
    *,
    model: str = PAIR_MODEL_PRIMARY,
) -> DumlPacket:
    """0x07/0x45 SetPairingPIN."""
    if len(identification_id) != 32 or not identification_id.isascii():
        raise ValueError("identification_id must be 32 ASCII characters")
    payload = pack_string(identification_id) + pack_string(model)
    return DumlPacket(0x02, 0x07, seq & 0xFFFF, 0x40, 0x07, 0x45, payload)


def build_verify_ack(push_seq: int) -> DumlPacket:
    """0x07/0x46 mandatory ACK to drone button-press verification push (same seq!)."""
    return DumlPacket(0x02, 0x07, push_seq & 0xFFFF, 0xC0, 0x07, 0x46, b"\x00")


def build_wlm_report_request(
    seq: int,
    *,
    sn19: str = DEFAULT_CLIENT_SN19,
    port: int = DRONE_PORT,
) -> DumlPacket:
    """0x07/0x93 WLM device link report (24 bytes: 01 | port_le | 00 | sn19 + 0x00)."""
    sn_bytes = sn19.encode("ascii")[:19].ljust(20, b"\x00")
    payload = b"\x01" + struct.pack("<H", port & 0xFFFF) + b"\x00" + sn_bytes
    return DumlPacket(0x02, 0x07, seq & 0xFFFF, 0x40, 0x07, 0x93, payload)


def build_get_bssid_request(seq: int) -> DumlPacket:
    return DumlPacket(0x02, 0x07, seq & 0xFFFF, 0x40, 0x07, 0x0C, b"")


def build_get_ssid_request(seq: int) -> DumlPacket:
    return DumlPacket(0x02, 0x07, seq & 0xFFFF, 0x40, 0x07, 0x07, b"")


def build_get_psk_request(seq: int) -> DumlPacket:
    return DumlPacket(0x02, 0x07, seq & 0xFFFF, 0x40, 0x07, 0x0E, b"")


def build_connect_wifi_request(seq: int, ssid: str, passphrase: str) -> DumlPacket:
    """0x07/0x47 ConnectToWiFi (used on some firmwares to ensure the Wi-Fi AP is active)."""
    payload = pack_string(ssid) + pack_string(passphrase)
    return DumlPacket(0x02, 0x07, seq & 0xFFFF, 0x40, 0x07, 0x47, payload)


def parse_pair_pin_reply(payload: bytes) -> str:
    """Classify a 0x07/0x45 reply payload."""
    if not payload or payload[0] != 0x00:
        code = f"0x{payload[0]:02x}" if payload else "empty"
        raise BleQuickConnectError(f"0x07/0x45 rechazado por el dron (status={code})")
    if payload == b"\x00\x01":
        return "approved"
    if payload == b"\x00\x02":
        return "needs_button"
    if payload == b"\x00\x03":
        raise BleQuickConnectError("Dron ocupado en otra sesión (00 03). Cierra DJI Fly.")
    if payload == b"\x00\x04":
        raise BleQuickConnectError("Dron en protección por alta temperatura (00 04).")
    raise BleQuickConnectError(f"Respuesta inesperada a 0x07/0x45: {payload.hex()}")


def parse_verify_push(payload: bytes) -> str:
    """Classify a drone push 0x07/0x46 payload."""
    if not payload:
        raise BleQuickConnectError("Push 0x07/0x46 vacío")
    code = payload[0]
    if code == 0x01:
        return "approved"
    reasons = {
        0x00: "Emparejamiento denegado por el dron.",
        0x02: "Tiempo agotado esperando pulsar el botón del DJI Neo.",
        0x03: "El dron sigue esperando confirmación de emparejamiento.",
        0x04: "Dron ocupado en otra sesión BLE.",
        0x05: "Dron en protección por alta temperatura.",
    }
    raise BleQuickConnectError(reasons.get(code, f"Error de verificación 0x07/0x46: 0x{code:02x}"))


def parse_bssid_reply(payload: bytes) -> str:
    if len(payload) != 7 or payload[0] != 0x00:
        raise BleQuickConnectError(f"Respuesta BSSID inválida: {payload.hex()}")
    return ":".join(f"{b:02X}" for b in payload[1:7])


def parse_counted_string_reply(payload: bytes, field_name: str = "field") -> str:
    # Puede ser el PSK: los errores dan estado y longitudes, nunca el contenido (el log se comparte).
    if len(payload) < 2 or payload[0] != 0x00:
        status = payload[:1].hex() or "-"
        raise BleQuickConnectError(f"Error leyendo {field_name}: estado {status} ({len(payload)} B)")
    ln = payload[1]
    if ln == 0 or len(payload) < 2 + ln:
        raise BleQuickConnectError(
            f"Longitud inválida en {field_name}: declara {ln} B y llegan {len(payload) - 2}"
        )
    return payload[2 : 2 + ln].rstrip(b"\x00").decode("utf-8", errors="replace").strip()


# ---------------------------------------------------------------------------
# Async BLE exchange (bleak)
# ---------------------------------------------------------------------------
def _import_bleak():
    try:
        from bleak import BleakClient, BleakScanner  # type: ignore[import-not-found]
    except ImportError as exc:
        raise BleQuickConnectError(
            "Falta el paquete 'bleak' para Bluetooth. Instálalo con: pip install bleak"
        ) from exc
    return BleakScanner, BleakClient


# Tras ver un Neo claro, margen para su scan response (nombre) y para otros candidatos.
SCAN_GRACE_S = 0.8


def _candidate(device: Any, adv: Any) -> BleCandidate | None:
    name = (device.name or getattr(adv, "local_name", None) or "").strip()
    uuids = [u.lower() for u in (getattr(adv, "service_uuids", None) or ())]
    mfr = getattr(adv, "manufacturer_data", None) or {}
    rssi = getattr(adv, "rssi", None)
    has_fff0 = SERVICE_UUID in uuids
    has_dji_mfr = DJI_COMPANY_ID in mfr
    name_upper = name.upper()
    if not (has_fff0 or has_dji_mfr or ("NEO" in name_upper) or ("DJI" in name_upper)):
        return None
    return BleCandidate(
        address=device.address,
        name=name or "(DJI BLE)",
        rssi=int(rssi) if isinstance(rssi, (int, float)) else -127,
        has_fff0=has_fff0,
        has_dji_mfr=has_dji_mfr,
    )


async def scan_neo(timeout: float = 8.0) -> list[BleCandidate]:
    """Scan BLE advertisements for DJI Neo candidates, sorted by match quality & RSSI.

    Termina antes de ``timeout`` en cuanto ve uno de la mejor categoría (nombre NEO
    con servicio FFF0 o fabricante DJI), tras ``SCAN_GRACE_S`` de margen.
    """
    BleakScanner, _ = _import_bleak()
    found = asyncio.Event()

    def on_adv(device: Any, adv: Any) -> None:  # bleak lo llama en el hilo del event loop
        c = _candidate(device, adv)
        if c is not None and "NEO" in c.name.upper() and (c.has_fff0 or c.has_dji_mfr):
            found.set()

    loop = asyncio.get_running_loop()
    end = loop.time() + timeout
    async with BleakScanner(detection_callback=on_adv) as scanner:
        try:
            await asyncio.wait_for(found.wait(), timeout)
            await asyncio.sleep(min(SCAN_GRACE_S, max(0.0, end - loop.time())))
        except TimeoutError:
            pass
        discovered = dict(scanner.discovered_devices_and_advertisement_data)
    candidates = [c for d, adv in discovered.values() if (c := _candidate(d, adv)) is not None]
    candidates.sort(
        key=lambda c: (
            "NEO" not in c.name.upper(),
            not c.has_fff0,
            not c.has_dji_mfr,
            -c.rssi,
        )
    )
    return candidates


class _BleExchange:
    """State machine managing DUML requests, 0x07/0x46 pushes, and paced FFF5 writes."""

    def __init__(self, client: Any, writer: Any, *, request_timeout: float = 4.0):
        self.client = client
        self.writer = writer
        self.request_timeout = request_timeout
        self.decoder = DumlStreamDecoder()
        self.seq = 0x0100
        # El dron no siempre ecoa el seq del request en la respuesta (neo-control
        # empareja solo por cmd_id); exigirlo dejaba los request() en timeout.
        self.pending_cmd_id: int | None = None
        self.pending_future: asyncio.Future[DumlPacket] | None = None
        self.verify_pushes: asyncio.Queue[DumlPacket] = asyncio.Queue(maxsize=32)
        self._last_write_at = 0.0
        self._loop = asyncio.get_running_loop()

    def next_seq(self) -> int:
        self.seq = (self.seq + 1) & 0xFFFF
        if self.seq == 0:
            self.seq = 1
        return self.seq

    def on_notify(self, _characteristic: Any, data: bytearray) -> None:
        for pkt in self.decoder.feed(bytes(data)):
            if pkt.cmd_set == 0x07 and pkt.cmd_id == 0x46 and pkt.sender == 0x07:
                try:
                    self.verify_pushes.put_nowait(pkt)
                except asyncio.QueueFull:
                    pass
                continue
            if (
                self.pending_cmd_id is not None
                and self.pending_future is not None
                and not self.pending_future.done()
                and pkt.cmd_set == 0x07
                and pkt.cmd_id == self.pending_cmd_id
                and (pkt.cmd_type & 0x80)
            ):
                self.pending_future.set_result(pkt)

    async def write_packet(self, pkt: DumlPacket) -> None:
        now = self._loop.time()
        wait = WRITE_PACE_S - (now - self._last_write_at)
        if wait > 0:
            await asyncio.sleep(wait)
        raw = pkt.encode()
        raw_limit = getattr(self.writer, "max_write_without_response_size", 20)
        limit = raw_limit if isinstance(raw_limit, int) and 20 <= raw_limit <= 500 else 20
        limit = min(limit, MAX_WRITE_CHUNK)
        for off in range(0, len(raw), limit):
            chunk = raw[off : off + limit]
            await self.client.write_gatt_char(self.writer, chunk, response=False)
            if off + limit < len(raw):
                await asyncio.sleep(0.02)
        self._last_write_at = self._loop.time()

    async def drain_verify_pushes(self) -> list[DumlPacket]:
        handled: list[DumlPacket] = []
        while not self.verify_pushes.empty():
            push = self.verify_pushes.get_nowait()
            await self.write_packet(build_verify_ack(push.seq))
            handled.append(push)
        return handled

    async def request(self, pkt: DumlPacket, *, timeout: float | None = None) -> DumlPacket:
        self.pending_cmd_id = pkt.cmd_id
        self.pending_future = self._loop.create_future()
        try:
            await self.write_packet(pkt)
            deadline = self._loop.time() + (timeout or self.request_timeout)
            while True:
                await self.drain_verify_pushes()
                if self.pending_future.done():
                    return self.pending_future.result()
                remaining = deadline - self._loop.time()
                if remaining <= 0:
                    raise BleQuickConnectError(f"Timeout esperando respuesta BLE a 0x07/0x{pkt.cmd_id:02x}")
                push_task = asyncio.create_task(self.verify_pushes.get())
                try:
                    done, _ = await asyncio.wait(
                        (self.pending_future, push_task),
                        timeout=min(remaining, 0.25),
                        return_when=asyncio.FIRST_COMPLETED,
                    )
                    if push_task in done:
                        push = push_task.result()
                        await self.write_packet(build_verify_ack(push.seq))
                finally:
                    if not push_task.done():
                        push_task.cancel()
                        try:
                            await push_task
                        except asyncio.CancelledError:
                            pass
        finally:
            self.pending_cmd_id = None
            self.pending_future = None

    async def wait_button_approval(self, timeout: float = 35.0) -> None:
        """Wait for the user to hold the Neo power button and ACK the 0x07/0x46 push."""
        deadline = self._loop.time() + timeout
        while True:
            remaining = deadline - self._loop.time()
            if remaining <= 0:
                raise BleQuickConnectError(
                    "Tiempo agotado esperando que mantengas pulsado el botón del DJI Neo (2-3 s)."
                )
            try:
                push = await asyncio.wait_for(self.verify_pushes.get(), timeout=remaining)
            except TimeoutError as exc:
                raise BleQuickConnectError(
                    "Tiempo agotado esperando confirmación del botón del DJI Neo."
                ) from exc
            await self.write_packet(build_verify_ack(push.seq))
            if parse_verify_push(push.payload) == "approved":
                return


async def pair_and_get_wifi(
    *,
    address: str | None = None,
    scan_timeout: float = 8.0,
    button_timeout: float = 35.0,
    wake_ap: bool = False,
    identity_file: Path | None = None,
    on_status: Callable[[str, str], None] | None = None,
) -> WifiCredentials:
    """Discover, pair (with button prompt if needed), and read Neo Wi-Fi credentials over BLE."""
    _, BleakClient = _import_bleak()

    def _emit(stage: str, msg: str) -> None:
        if on_status is not None:
            on_status(stage, msg)

    ident = load_or_create_ble_identity(identity_file)

    async def _connect_and_pair(target_addr: str, label: str) -> WifiCredentials:
        _emit("ble_connect", f"BLE: conectando a {label}...")
        client = BleakClient(target_addr, timeout=15.0, pair=False)
        try:
            await client.connect()
        except Exception as exc:
            raise _NotNeoCandidate(f"conexión BLE falló: {exc}") from exc

        try:
            writer = client.services.get_characteristic(WRITE_UUID)
            notifier = client.services.get_characteristic(NOTIFY_UUID)
            if writer is None or notifier is None:
                raise _NotNeoCandidate("no expone el servicio DJI 0xFFF0 (fff4/fff5)")

            ex = _BleExchange(client, writer)
            await client.start_notify(notifier, ex.on_notify)
            await asyncio.sleep(0.15)

            async def _pair_and_read(model_token: str) -> WifiCredentials:
                _emit("ble_pair", f"BLE: registrando identidad ({model_token})...")
                try:
                    pair_reply = await ex.request(
                        build_pair_pin_request(ex.next_seq(), ident, model=model_token),
                        timeout=2.5,
                    )
                except BleQuickConnectError:
                    # fff5 es write-without-response: un primer write puede
                    # perderse. Reintento con la MISMA identidad (osmosis).
                    _emit("ble_retry", "BLE: sin respuesta al pairing; reenviando identidad...")
                    try:
                        pair_reply = await ex.request(
                            build_pair_pin_request(ex.next_seq(), ident, model=model_token),
                            timeout=2.5,
                        )
                    except BleQuickConnectError as retry_exc:
                        raise _RetryablePairError(str(retry_exc)) from retry_exc
                state = parse_pair_pin_reply(pair_reply.payload)
                _emit(
                    "ble_pair", f"BLE: pairing {model_token} → {state} ({pair_reply.payload[:16].hex(' ')})"
                )
                if state == "needs_button":
                    _emit(
                        "ble_button",
                        "PULSA Y MANTÉN EL BOTÓN DEL NEO 2-3 s",
                    )
                    await ex.wait_button_approval(timeout=button_timeout)
                    _emit("ble_approved", "BLE: botón confirmado por el dron.")
                else:
                    # El único vídeo real llegó tras emparejar con botón: si ahora no llega, REEMPAREJAR.
                    _emit(
                        "ble_approved",
                        "BLE: dispositivo ya autorizado (sin botón). "
                        "Si no llega vídeo: MENÚ → CONEXIÓN → REEMPAREJAR.",
                    )

                # Informe WLM (puerto 9003 + SN del cliente): opcional, pero se registra qué contesta.
                try:
                    wlm_reply = await ex.request(build_wlm_report_request(ex.next_seq()), timeout=1.5)
                    _emit("ble_approved", f"BLE: informe WLM respondido ({wlm_reply.payload[:16].hex(' ')})")
                except BleQuickConnectError:
                    _emit("ble_approved", "BLE: informe WLM sin respuesta")
                except Exception as exc:
                    _emit("ble_approved", f"BLE: informe WLM falló: {exc}")
                await asyncio.sleep(0.1)

                _emit("ble_creds", "BLE: leyendo BSSID, SSID y contraseña Wi-Fi...")
                mac = ""
                try:
                    bssid_reply = await ex.request(build_get_bssid_request(ex.next_seq()))
                    mac = parse_bssid_reply(bssid_reply.payload)
                except BleQuickConnectError:
                    _emit("ble_retry", "BLE: BSSID sin respuesta (sigo sin él)")

                ssid_reply = await ex.request(build_get_ssid_request(ex.next_seq()))
                ssid = parse_counted_string_reply(ssid_reply.payload, "SSID")

                psk_reply = await ex.request(build_get_psk_request(ex.next_seq()))
                psk = parse_counted_string_reply(psk_reply.payload, "PSK")

                if wake_ap:
                    try:
                        await ex.request(
                            build_connect_wifi_request(ex.next_seq(), ssid, psk),
                            timeout=3.0,
                        )
                    except BleQuickConnectError:
                        _emit("ble_retry", "BLE: despertar AP sin respuesta")

                return WifiCredentials(ssid=ssid, passphrase=psk, mac=mac)

            try:
                creds = await _pair_and_read(PAIR_MODEL_PRIMARY)
            except _RetryablePairError:
                # Algunos firmwares validan el token con otra capitalización.
                _emit(
                    "ble_retry",
                    f"BLE: token {PAIR_MODEL_PRIMARY} sin respuesta; pruebo {PAIR_MODEL_FALLBACK}",
                )
                creds = await _pair_and_read(PAIR_MODEL_FALLBACK)

            try:
                await client.stop_notify(notifier)
            except Exception:
                pass
        finally:
            try:
                await client.disconnect()
            except asyncio.CancelledError:
                # Cancelado a mitad del cierre (bleak espera 0,1 s antes de cerrar la
                # sesión GATT): terminarlo antes de propagar o el Neo queda retenido.
                try:
                    await client.disconnect()
                except Exception:
                    pass
                raise
            except Exception:
                pass

        save_credentials(creds)
        _emit("ble_done", f"BLE OK: SSID={creds.ssid} (guardado en caché).")
        return creds

    if address:
        return await _connect_and_pair(address, address)

    _emit("ble_scan", "BLE: buscando DJI Neo...")
    candidates = await scan_neo(timeout=scan_timeout)
    if not candidates:
        raise BleQuickConnectError(
            "No se encontró ningún DJI Neo por Bluetooth. Enciéndelo y acerca la Legion Go."
        )
    # Prueba hasta 3 candidatos: un altavoz/TV llamado "NEO" puede colarse en el
    # escaneo y, sin esto, el primero de la lista bloquearía el emparejamiento.
    last_exc: BleQuickConnectError | None = None
    for chosen in candidates[:3]:
        label = f"{chosen.name} ({chosen.address}, {chosen.rssi} dBm)"
        try:
            return await _connect_and_pair(chosen.address, label)
        except _NotNeoCandidate as exc:
            last_exc = exc
            _emit("ble_retry", f"BLE: {chosen.address} no es el Neo ({exc}); probando otro...")
    raise last_exc or BleQuickConnectError("No se pudo conectar a ningún dispositivo BLE DJI.")


def pair_and_get_wifi_sync(*, cancel: threading.Event | None = None, **kwargs: Any) -> WifiCredentials:
    """Blocking wrapper safe to call from a background worker thread.

    ``cancel``: aborta el emparejamiento (bleak desconecta en los ``finally``). Sin
    esto, tras Desconectar el BLE del Neo seguía ocupado hasta 35 s (espera del botón).
    """

    async def run() -> WifiCredentials:
        task = asyncio.ensure_future(pair_and_get_wifi(**kwargs))
        while cancel is not None and not task.done():
            if cancel.is_set():
                task.cancel()
                try:
                    await task
                except asyncio.CancelledError:
                    pass
                raise BleQuickConnectError("Emparejamiento BLE cancelado")
            await asyncio.wait({task}, timeout=0.1)
        return await task

    return asyncio.run(run())
