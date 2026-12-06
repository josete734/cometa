"""Tests for BLE QuickConnect 0x07/0x45 ('DJI Fly'), 00 02 button prompt, and 0x07/0x46 ACK."""

from __future__ import annotations

import asyncio

import pytest

from ally_neo.ble import (
    PAIR_MODEL_PRIMARY,
    BleQuickConnectError,
    _BleExchange,
    build_connect_wifi_request,
    build_get_bssid_request,
    build_get_psk_request,
    build_get_ssid_request,
    build_pair_pin_request,
    build_verify_ack,
    build_wlm_report_request,
    parse_bssid_reply,
    parse_counted_string_reply,
    parse_pair_pin_reply,
    parse_verify_push,
)
from ally_neo.cred import load_or_create_ble_identity
from ally_neo.duml import DumlPacket


def test_pair_pin_and_verify_ack_packets():
    ident = "A" * 32
    p45 = build_pair_pin_request(0x0101, ident)
    assert (p45.sender, p45.receiver, p45.cmd_type, p45.cmd_set, p45.cmd_id) == (
        0x02,
        0x07,
        0x40,
        0x07,
        0x45,
    )
    assert p45.payload == b"\x20" + (b"A" * 32) + b"\x07" + PAIR_MODEL_PRIMARY.encode("ascii")

    ack = build_verify_ack(0x4321)
    assert (ack.sender, ack.receiver, ack.seq, ack.cmd_type, ack.cmd_set, ack.cmd_id, ack.payload) == (
        0x02,
        0x07,
        0x4321,
        0xC0,
        0x07,
        0x46,
        b"\x00",
    )

    rep = build_wlm_report_request(0x0102)
    assert (rep.cmd_set, rep.cmd_id) == (0x07, 0x93)
    assert len(rep.payload) == 24
    assert rep.payload[:4] == b"\x01\x2b\x23\x00"  # port 9003 LE = 0x232B

    wake = build_connect_wifi_request(0x0103, "DJI-NEO-1234", "secret123")
    assert (wake.cmd_set, wake.cmd_id) == (0x07, 0x47)
    assert b"DJI-NEO-1234" in wake.payload and b"secret123" in wake.payload


def test_ble_reply_parsers():
    assert parse_pair_pin_reply(b"\x00\x01") == "approved"
    assert parse_pair_pin_reply(b"\x00\x02") == "needs_button"
    with pytest.raises(BleQuickConnectError):
        parse_pair_pin_reply(b"\x00\x03")
    with pytest.raises(BleQuickConnectError):
        parse_pair_pin_reply(b"\xe4")

    assert parse_verify_push(b"\x01") == "approved"
    with pytest.raises(BleQuickConnectError):
        parse_verify_push(b"\x02")

    assert parse_bssid_reply(b"\x00\x60\x60\x1f\xaa\xbb\xcc") == "60:60:1F:AA:BB:CC"
    assert parse_counted_string_reply(b"\x00\x0cDJI-NEO-8499", "SSID") == "DJI-NEO-8499"


def test_persistent_ble_identity_reused(tmp_path):
    p = tmp_path / "ble_identity.json"
    id1 = load_or_create_ble_identity(p)
    id2 = load_or_create_ble_identity(p)
    assert len(id1) == 32 and id1 == id2


def test_scan_tries_next_candidates_when_first_is_not_the_neo(monkeypatch):
    """Un device llamado 'NEO' (TV/altavoz) no debe bloquear: se prueban hasta 3."""
    from ally_neo import ble as ble_mod

    attempts: list[str] = []

    class FakeClient:
        def __init__(self, addr: str, **_kw):
            self.addr = addr

        async def connect(self) -> None:
            attempts.append(self.addr)
            raise OSError("connection refused")

        async def disconnect(self) -> None:
            return

    async def fake_scan(timeout: float = 8.0):
        return [
            ble_mod.BleCandidate("AA:AA", "NEO", -30, False, False),
            ble_mod.BleCandidate("BB:BB", "DJI-Neo", -50, True, True),
            ble_mod.BleCandidate("CC:CC", "NEO TV", -60, False, False),
            ble_mod.BleCandidate("DD:DD", "DJI", -70, False, True),
        ]

    monkeypatch.setattr(ble_mod, "_import_bleak", lambda: (None, FakeClient))
    monkeypatch.setattr(ble_mod, "scan_neo", fake_scan)
    monkeypatch.setattr(ble_mod, "load_or_create_ble_identity", lambda _p=None: "A" * 32)

    with pytest.raises(ble_mod.BleQuickConnectError):
        asyncio.run(ble_mod.pair_and_get_wifi(scan_timeout=0.01))
    assert attempts == ["AA:AA", "BB:BB", "CC:CC"]


def test_reply_matched_by_cmd_id_when_drone_does_not_echo_seq():
    """El dron puede responder con otro seq (neo-control empareja por cmd_id);
    exigir el eco dejaba todos los request() en timeout."""

    class FakeWriter:
        max_write_without_response_size = 20

    class FakeClient:
        exchange: _BleExchange | None = None

        async def write_gatt_char(self, _writer, data: bytes, response: bool = False) -> None:
            req = DumlPacket.decode(bytes(data))
            wrong_seq = (req.seq ^ 0x5555) & 0xFFFF
            reply = DumlPacket(0x07, 0x02, wrong_seq, 0xC0, 0x07, req.cmd_id, b"\x00\x0cDJI-NEO-7777")
            assert self.exchange is not None
            self.exchange.on_notify(None, bytearray(reply.encode()))

    async def _run():
        client = FakeClient()
        ex = _BleExchange(client, FakeWriter(), request_timeout=1.0)
        client.exchange = ex
        reply = await ex.request(build_get_ssid_request(ex.next_seq()))
        assert parse_counted_string_reply(reply.payload, "SSID") == "DJI-NEO-7777"

    asyncio.run(_run())


def test_async_ble_exchange_button_flow_and_fragmented_replies():
    """Simulate a Neo 1 returning 00 02, pushing 0x07/0x46 after button hold, and answering creds."""

    class FakeWriter:
        max_write_without_response_size = 20

    class FakeNeoClient:
        def __init__(self):
            self.written_chunks: list[bytes] = []
            self.received_packets: list[DumlPacket] = []
            self._buf = bytearray()
            self.exchange: _BleExchange | None = None

        def _deliver(self, pkt: DumlPacket) -> None:
            raw = pkt.encode()
            assert self.exchange is not None
            # Split into 7-byte BLE chunks to test incremental reassembly.
            for i in range(0, len(raw), 7):
                self.exchange.on_notify(None, bytearray(raw[i : i + 7]))

        async def write_gatt_char(self, _writer, data: bytes, response: bool = False) -> None:
            assert response is False
            self.written_chunks.append(bytes(data))
            self._buf.extend(data)
            if len(self._buf) >= 4:
                ln = self._buf[1] | ((self._buf[2] & 0x03) << 8)
                if len(self._buf) >= ln:
                    frame_raw = bytes(self._buf[:ln])
                    del self._buf[:ln]
                    pkt = DumlPacket.decode(frame_raw)
                    self.received_packets.append(pkt)
                    if pkt.cmd_id == 0x45:
                        # Reply 00 02 (needs physical button) then push 0x07/0x46 approval.
                        self._deliver(DumlPacket(0x07, 0x02, pkt.seq, 0xC0, 0x07, 0x45, b"\x00\x02"))
                        asyncio.get_running_loop().call_later(
                            0.05,
                            lambda: self._deliver(DumlPacket(0x07, 0x02, 0x7777, 0x40, 0x07, 0x46, b"\x01")),
                        )
                    elif pkt.cmd_id == 0x0C:
                        self._deliver(
                            DumlPacket(0x07, 0x02, pkt.seq, 0xC0, 0x07, 0x0C, b"\x00\x11\x22\x33\x44\x55\x66")
                        )
                    elif pkt.cmd_id == 0x07:
                        self._deliver(
                            DumlPacket(0x07, 0x02, pkt.seq, 0xC0, 0x07, 0x07, b"\x00\x0cDJI-NEO-9999")
                        )
                    elif pkt.cmd_id == 0x0E:
                        self._deliver(DumlPacket(0x07, 0x02, pkt.seq, 0xC0, 0x07, 0x0E, b"\x00\x0812345678"))

    async def _run():
        client = FakeNeoClient()
        ex = _BleExchange(client, FakeWriter(), request_timeout=2.0)
        client.exchange = ex

        r45 = await ex.request(build_pair_pin_request(ex.next_seq(), "B" * 32))
        assert parse_pair_pin_reply(r45.payload) == "needs_button"
        await ex.wait_button_approval(timeout=2.0)

        # Verify mandatory 0xC0 0x07 0x46 0x00 ACK echoed exact push seq 0x7777!
        acks = [p for p in client.received_packets if p.cmd_id == 0x46 and p.cmd_type == 0xC0]
        assert len(acks) == 1
        assert acks[0].seq == 0x7777 and acks[0].payload == b"\x00"

        r0c = await ex.request(build_get_bssid_request(ex.next_seq()))
        r07 = await ex.request(build_get_ssid_request(ex.next_seq()))
        r0e = await ex.request(build_get_psk_request(ex.next_seq()))
        assert parse_bssid_reply(r0c.payload) == "11:22:33:44:55:66"
        assert parse_counted_string_reply(r07.payload, "SSID") == "DJI-NEO-9999"
        assert parse_counted_string_reply(r0e.payload, "PSK") == "12345678"

    asyncio.run(_run())


def test_scan_neo_stops_early_on_a_clear_neo_and_waits_otherwise(monkeypatch):
    """El escaneo acaba al ver un Neo claro (nombre NEO + FFF0 o fabricante DJI) en
    vez de esperar el timeout entero; un «NEO» sin señales DJI no lo corta."""
    import time
    from types import SimpleNamespace

    import ally_neo.ble as ble_mod

    adverts: list = []

    class FakeScanner:
        def __init__(self, detection_callback=None):
            self.cb = detection_callback
            self.discovered_devices_and_advertisement_data = {}

        async def __aenter__(self):
            async def feed():
                for delay, dev, adv in adverts:
                    await asyncio.sleep(delay)
                    self.discovered_devices_and_advertisement_data[dev.address] = (dev, adv)
                    self.cb(dev, adv)

            self._task = asyncio.create_task(feed())
            return self

        async def __aexit__(self, *_exc):
            self._task.cancel()

    def ad(addr: str, name: str, uuids=(), mfr=None):
        adv = SimpleNamespace(
            local_name=name, service_uuids=list(uuids), manufacturer_data=mfr or {}, rssi=-50
        )
        return SimpleNamespace(address=addr, name=name), adv

    monkeypatch.setattr(ble_mod, "SCAN_GRACE_S", 0.05)
    monkeypatch.setattr(ble_mod, "_import_bleak", lambda: (FakeScanner, None))
    tv = (0.01, *ad("AA", "NEO TV"))
    neo = (0.01, *ad("BB", "DJI-Neo", [ble_mod.SERVICE_UUID.upper()], {ble_mod.DJI_COMPANY_ID: b""}))
    adverts[:] = [tv, neo, (5.0, *ad("CC", "DJI late"))]
    t0 = time.monotonic()
    got = asyncio.run(ble_mod.scan_neo(timeout=3.0))
    assert time.monotonic() - t0 < 0.5
    assert [c.address for c in got] == ["BB", "AA"]

    adverts[:] = [tv]
    t0 = time.monotonic()
    got = asyncio.run(ble_mod.scan_neo(timeout=0.3))
    assert time.monotonic() - t0 >= 0.3
    assert [c.address for c in got] == ["AA"]


def test_pairing_is_cancelled_promptly_and_cleans_up(monkeypatch):
    """Desconectar durante el emparejamiento (espera del botón, hasta 35 s) lo
    aborta enseguida y deja correr los finally (bleak desconecta el BLE)."""
    import threading
    import time

    import ally_neo.ble as ble_mod

    cleaned: list[bool] = []

    async def slow_pair(**_kw):
        try:
            await asyncio.sleep(30)
        finally:
            cleaned.append(True)

    monkeypatch.setattr(ble_mod, "pair_and_get_wifi", slow_pair)
    cancel = threading.Event()
    threading.Timer(0.2, cancel.set).start()
    t0 = time.monotonic()
    with pytest.raises(ble_mod.BleQuickConnectError, match="cancelado"):
        ble_mod.pair_and_get_wifi_sync(cancel=cancel)
    assert time.monotonic() - t0 < 1.0
    assert cleaned == [True]


def test_cancel_during_ble_disconnect_still_closes_the_gatt_session(monkeypatch):
    """Una cancelación que cae dentro del disconnect() (bleak duerme 0,1 s antes de
    cerrar la sesión GATT) no lo deja a medias: el Neo quedaría retenido."""
    import threading
    from types import SimpleNamespace

    import ally_neo.ble as ble_mod

    log: list[str] = []

    class FakeClient:
        services = SimpleNamespace(get_characteristic=lambda _uuid: None)  # no es un Neo: sale ya

        def __init__(self, *_a, **_kw):
            pass

        async def connect(self) -> None:
            pass

        async def disconnect(self) -> None:
            log.append("disconnect")
            await asyncio.sleep(0.5 if len(log) == 1 else 0.01)
            log.append("closed")

    monkeypatch.setattr(ble_mod, "_import_bleak", lambda: (None, FakeClient))
    monkeypatch.setattr(ble_mod, "load_or_create_ble_identity", lambda _p=None: "A" * 32)
    monkeypatch.setattr(ble_mod, "save_credentials", lambda _c: None)
    cancel = threading.Event()
    threading.Timer(0.05, cancel.set).start()
    with pytest.raises(ble_mod.BleQuickConnectError, match="cancelado"):
        ble_mod.pair_and_get_wifi_sync(address="AA:BB", cancel=cancel)
    assert log[-1] == "closed"


class _PairFlowClient:
    """BLE de apoyo real para pair_and_get_wifi: decide una respuesta por intento."""

    def __init__(self, mode: str):
        self.mode = mode
        self.received: list[DumlPacket] = []
        self.services = type("Services", (), {"get_characteristic": lambda _self, _uuid: object()})()


class _PairFlowExchange:
    def __init__(self, client: _PairFlowClient, _writer):
        self.client = client
        self.seq = 0x0100

    def next_seq(self) -> int:
        self.seq += 1
        return self.seq

    async def request(self, pkt: DumlPacket, **_kwargs) -> DumlPacket:
        client = self.client
        client.received.append(pkt)
        cmd = pkt.cmd_id
        if cmd == 0x45:
            if client.mode == "timeout":
                raise BleQuickConnectError("Timeout esperando respuesta BLE a 0x07/0x45")
            payload = {"busy": b"\x00\x03", "button": b"\x00\x02", "ssid": b"\x00\x01"}[client.mode]
            return DumlPacket(0x07, 0x02, pkt.seq, 0xC0, 0x07, cmd, payload)
        if cmd == 0x93:
            return DumlPacket(0x07, 0x02, pkt.seq, 0xC0, 0x07, cmd, b"\x00")
        if cmd == 0x0C:
            return DumlPacket(0x07, 0x02, pkt.seq, 0xC0, 0x07, cmd, b"\x00" + bytes(6))
        if cmd == 0x07:
            return DumlPacket(0x07, 0x02, pkt.seq, 0xC0, 0x07, cmd, b"\x00\x00")
        if cmd == 0x0E:
            return DumlPacket(0x07, 0x02, pkt.seq, 0xC0, 0x07, cmd, b"\x00\x0812345678")
        if cmd == 0x47:
            return DumlPacket(0x07, 0x02, pkt.seq, 0xC0, 0x07, cmd, b"\x00")
        raise AssertionError(f"unexpected BLE command {cmd:#x}")

    async def wait_button_approval(self, timeout: float = 35.0) -> None:
        raise BleQuickConnectError("Tiempo agotado esperando confirmación del botón del DJI Neo.")

    async def write_packet(self, _pkt: DumlPacket) -> None:
        return

    def on_notify(self, _characteristic, _data) -> None:
        return


def _run_pair_flow(monkeypatch, mode: str):
    import ally_neo.ble as ble_mod

    attempts: list[_PairFlowClient] = []

    class Client(_PairFlowClient):
        def __init__(self, _address, **_kwargs):
            super().__init__(mode)
            attempts.append(self)

        async def connect(self):
            return

        async def disconnect(self):
            return

        async def start_notify(self, _characteristic, _callback):
            return

        async def stop_notify(self, _characteristic):
            return

    monkeypatch.setattr(ble_mod, "_import_bleak", lambda: (None, Client))
    monkeypatch.setattr(ble_mod, "_BleExchange", _PairFlowExchange)
    monkeypatch.setattr(ble_mod, "load_or_create_ble_identity", lambda _p=None: "A" * 32)
    monkeypatch.setattr(ble_mod, "save_credentials", lambda _c: None)
    error = None
    try:
        asyncio.run(ble_mod.pair_and_get_wifi(address="AA:BB", button_timeout=0.01))
    except BleQuickConnectError as exc:
        error = exc
    models = [p.payload[34:].decode() for client in attempts for p in client.received if p.cmd_id == 0x45]
    return models, error


@pytest.mark.parametrize("mode", ["busy", "button", "ssid"])
def test_definitive_ble_errors_do_not_retry_the_other_model_token(monkeypatch, mode):
    models, error = _run_pair_flow(monkeypatch, mode)
    assert models == ["DJI FLY"]
    assert isinstance(error, BleQuickConnectError)


def test_no_pairing_response_retries_once_with_fallback_token(monkeypatch):
    models, error = _run_pair_flow(monkeypatch, "timeout")
    assert models.count("DJI FLY") == 2 and models.count("DJI Fly") == 2
    assert isinstance(error, BleQuickConnectError) and "Timeout" in str(error)


def test_counted_string_errors_never_carry_the_value():
    """Un PSK mal formado no puede acabar en el log: el error da longitudes, no el contenido."""
    psk = b"clave-secreta-del-dron"
    for payload in (b"\x00\x40" + psk, b"\x01\x16" + psk):  # longitud declarada de más / estado de error
        with pytest.raises(BleQuickConnectError) as err:
            parse_counted_string_reply(payload, "PSK")
        assert psk.hex()[:8] not in str(err.value) and "secreta" not in str(err.value)
