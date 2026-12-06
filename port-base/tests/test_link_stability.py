"""Estabilidad de enlace y vídeo (v1.2): resets ICMP, callbacks que fallan, ACK durante
la espera de ventana, política de keyframes, perfiles Wi-Fi huérfanos y sonda RF."""

from __future__ import annotations

import itertools
import struct
import subprocess
import threading
import time

import pytest
from test_loop_diag import FakeLink

from ally_neo import wifi
from ally_neo.display import RenderMeter
from ally_neo.duml import parse_frames
from ally_neo.flight import NEUTRAL_STICKS
from ally_neo.loop import KEYFRAME_LOSS_MAX_PER_30S, STICK_FAIL_LIMIT, NeoSession
from ally_neo.udp import T_ACK, Link, parse_datagram


class FakeSock:
    def __init__(self, rx: list):
        self.rx = list(rx)
        self.out: list[bytes] = []

    def settimeout(self, _t):
        pass

    def recvfrom(self, _n):
        if not self.rx:
            raise BlockingIOError
        item = self.rx.pop(0)
        if isinstance(item, BaseException):
            raise item
        return item, ("192.168.2.1", 9003)

    def sendto(self, data, _addr):
        self.out.append(bytes(data))
        return len(data)

    def close(self):
        pass


def _kf(sent: list[bytes]) -> int:
    return sum(1 for raw in sent for f in parse_frames(raw) if (f.cmd_set, f.cmd_id) == (0x18, 0x47))


def test_pump_survives_wsaeconnreset_and_keeps_draining():
    link = Link()
    link.sock = FakeSock([ConnectionResetError(10054), b"a" * 20, b"b" * 20, b"c" * 20])
    assert link.pump(16) == 3
    assert link.rx_resets == 1
    assert link.tx_errors == 0


def test_on_packet_exception_is_contained_and_counted():
    link = Link()
    link.sock = FakeSock([b"x" * 20, b"y" * 20])

    def boom(_d):
        raise ValueError("trama rota")

    link.on_packet = boom
    assert link.pump(8) == 2
    assert link.cb_errors == 2
    assert "trama rota" in link.cb_last_error


def test_critical_send_keeps_video_ack_alive_while_window_is_full():
    link = Link()
    link.sock = FakeSock([])
    link.send_ack(1234, 77)
    from ally_neo.udp import T_STAT, T_VIDEO, udp_header

    link.sock.rx.extend([udp_header(8, link.session, 1242, T_VIDEO), udp_header(8, link.session, 85, T_STAT)])
    link.drone_next = (link.seq - 8 * 20) & 0xFFFF  # ventana llena: _ahead() > WINDOW
    t0 = time.monotonic()
    assert link.send(b"\x55" * 13, critical=True) is not None
    assert time.monotonic() - t0 >= 0.45  # mismo tope que antes
    acks = [p for p in link.sock.out if (pkt := parse_datagram(p)) and pkt.ptype == T_ACK]
    assert all(struct.unpack_from("<H", p, 8)[0] == 1242 for p in acks[1:])
    assert all(struct.unpack_from("<H", p, 24)[0] == 85 for p in acks[1:])
    assert len(acks) >= 10, f"solo {len(acks)} ACK en 0.5 s"


def test_critical_sends_without_transport_ack_stay_bounded():
    """0x04/0x14 va con critical=True y en tierra nadie lo confirma: cada envío espera ≤ 0,6 s
    y avanza la ventana un solo paquete (sin reintentos en bucle)."""
    link = Link()
    link.sock = FakeSock([])
    link.drone_next = (link.seq - 8 * 20) & 0xFFFF  # ventana llena y el dron no avanza
    ahead0 = link._ahead()
    for n in range(1, 4):
        t0 = time.monotonic()
        assert link.send(b"\x55" * 13, critical=True) is not None
        assert time.monotonic() - t0 <= 0.6
        assert link._ahead() == (ahead0 + 8 * n) & 0xFFFF


def test_non_critical_send_drops_when_window_full():
    link = Link()
    link.sock = FakeSock([])
    link.drone_next = (link.seq - 8 * 20) & 0xFFFF
    assert link.send(b"\x55" * 13) is None
    assert link.dropped_tx == 1


def test_keyframe_on_first_packet_without_vps_once():
    link = FakeLink()
    s = NeoSession(link=link, on_log=lambda _m: None)
    s._last_decoded_ts = 100.0
    s.video_stream.packets = 1
    s._diagnostics(100.1)
    assert _kf(link.sent) == 1
    s._diagnostics(100.3)
    assert _kf(link.sent) == 1


def test_keyframe_on_loss_burst_with_rate_limit_and_cap():
    link = FakeLink()
    logs: list[str] = []
    s = NeoSession(link=link, on_log=logs.append)
    vs = s.video_stream
    vs.packets = 100
    vs.synced = True
    s._last_keyframe_req = 1.0  # ya hubo keyframe de inicio
    t = 50.0
    s._last_decoded_ts = t
    s._diagnostics(t)  # abre ventana de 1 s
    vs.dropped += 1
    s._diagnostics(t + 0.2)
    assert _kf(link.sent) == 0, "un drop aislado no pide IDR"
    vs.dropped += 2
    s._diagnostics(t + 0.4)
    assert _kf(link.sent) == 1
    assert any("frames incompletos" in m for m in logs)
    vs.dropped += 5
    s._last_decoded_ts = t + 1.0
    s._diagnostics(t + 1.0)  # nueva ventana
    s._diagnostics(t + 1.5)
    assert _kf(link.sent) == 1, "dentro de 3 s no se repite"

    sent = 1
    for k in range(1, 20):
        now = t + 4.0 * k
        s._last_decoded_ts = now
        s._diagnostics(now)  # abre ventana
        vs.dropped += 3
        s._diagnostics(now + 0.5)
        sent = _kf(link.sent)
        if now + 0.5 - t < 30.0:
            assert sent <= KEYFRAME_LOSS_MAX_PER_30S
    assert sent > KEYFRAME_LOSS_MAX_PER_30S, "pasados 30 s se vuelve a permitir"


class _FullWindowLink(FakeLink):
    full = True

    def send(self, duml: bytes, critical: bool = False) -> int | None:
        if self.full and not critical:
            return None  # ventana llena: Link.send tira lo no crítico
        return super().send(duml, critical)


def test_loss_keyframe_dropped_by_full_window_is_retried_at_100ms():
    """La ventana llena y la pérdida de vídeo vienen de la misma radio mala: la petición
    descartada queda pendiente y sale en cuanto hay hueco, sin esperar al freno de 3 s."""
    link = _FullWindowLink()
    logs: list[str] = []
    s = NeoSession(link=link, on_log=logs.append)
    vs = s.video_stream
    vs.packets, vs.synced = 100, True
    s._last_keyframe_req = 1.0  # ya hubo keyframe de inicio
    t = 50.0
    s._last_decoded_ts = t
    s._diagnostics(t)  # abre la ventana de 1 s
    vs.dropped += 3
    s._diagnostics(t + 0.2)  # se pide, pero la ventana llena lo tira
    s._diagnostics(t + 0.25)  # antes de 100 ms no se reintenta
    s._diagnostics(t + 0.31)  # sigue llena: otro intento, sin repetir el aviso
    link.full = False
    s._diagnostics(t + 0.36)
    assert _kf(link.sent) == 0
    s._diagnostics(t + 0.42)
    assert _kf(link.sent) == 1
    s._diagnostics(t + 0.6)
    assert _kf(link.sent) == 1  # entregada: ya no queda nada pendiente
    assert sum("se reintenta" in m for m in logs) == 1
    assert len(s._kf_loss_times) == 1  # cuenta una sola vez para el tope de 5 cada 30 s


def test_no_loss_keyframe_before_sync():
    link = FakeLink()
    s = NeoSession(link=link, on_log=lambda _m: None)
    s.video_stream.packets = 10
    s._last_keyframe_req = 5.0
    s._last_decoded_ts = 10.0
    s._diagnostics(10.0)
    s.video_stream.dropped = 9
    s._diagnostics(10.5)
    assert _kf(link.sent) == 0


def test_media_list_does_not_pump_from_caller_thread():
    link = FakeLink()  # sin pump(): si se llamara, AttributeError
    s = NeoSession(link=link, on_log=lambda _m: None)
    with pytest.raises(RuntimeError, match="no devolvió"):
        s.request_media_list(timeout=0.05)


def test_loop_guard_logs_once_and_stick_failure_goes_neutral_then_escalates():
    logs: list[str] = []
    s = NeoSession(link=FakeLink(), on_log=logs.append)

    def bad():
        raise KeyError("x")

    s._guard("diagnóstico", bad)
    s._guard("diagnóstico", bad)
    assert sum("diagnóstico" in m for m in logs) == 1

    s._compute_controls = bad  # type: ignore[method-assign]
    for _ in range(STICK_FAIL_LIMIT - 1):
        assert s._safe_controls() == (NEUTRAL_STICKS, 0.0)
    with pytest.raises(KeyError):
        s._safe_controls()


def test_csv_write_error_disables_csv_without_killing_loop():
    logs: list[str] = []
    s = NeoSession(link=FakeLink(), on_log=logs.append)

    class BadCsv:
        def write(self, _snap):
            raise OSError("disco lleno")

        def close(self):
            pass

    s._csv = BadCsv()  # type: ignore[assignment]
    s._write_csv()
    assert s._csv is None
    assert any("CSV" in m for m in logs)


def test_rf_probe_reported_in_heartbeat():
    logs: list[str] = []
    s = NeoSession(link=FakeLink(), on_log=logs.append, link_probe=lambda: {"signal": 87, "channel": 149})
    s._rf = (10.0, {"signal": 87, "channel": 149})
    s._last_decoded_ts = 10.0
    s._diagnostics(10.0)
    assert any("[hb]" in m and "sig=87% ch=149" in m for m in logs)
    logs.clear()
    s._next_hb = 0.0
    s._diagnostics(60.0)  # muestra caducada
    assert any("[hb]" in m and "sig=—" in m for m in logs)


def test_rf_probe_thread_stops_with_session():
    calls = []
    s = NeoSession(link=FakeLink(), on_log=lambda _m: None, link_probe=lambda: calls.append(1) or None)
    t = threading.Thread(target=s._probe_rf, daemon=True)
    t.start()
    time.sleep(0.05)
    s._stop_event.set()
    t.join(1.0)
    assert not t.is_alive()
    assert calls


def test_parse_wlan_link_english_and_spanish():
    en = """
    Name                   : Wi-Fi
    SSID                   : DJI-NEO-8499
    Radio type             : 802.11ac
    Channel                : 149
    Signal                 : 87%
    """
    es = """
    Nombre                 : Wi-Fi
    Tipo de radio          : 802.11n
    Canal                  : 6
    Señal                  : 54 %
    """
    assert wifi.parse_wlan_link(en) == {"signal": 87, "channel": 149, "radio": "802.11ac"}
    assert wifi.parse_wlan_link(es) == {"signal": 54, "channel": 6, "radio": "802.11n"}
    assert wifi.parse_wlan_link("basura") == {"signal": None, "channel": None, "radio": None}


def test_paused_profiles_persist_and_are_restored_after_crash(monkeypatch, tmp_path):
    calls: list[tuple[str, ...]] = []

    def fake_run(*args: str, timeout: float = 10.0) -> subprocess.CompletedProcess[str]:
        calls.append(args)
        out = ""
        if args == ("show", "profiles"):
            out = (
                "User profiles\n-------------\n"
                "    All User Profile     : Casa\n    All User Profile     : Bar\n"
            )
        elif args[:2] == ("show", "profile"):
            out = "    Connection mode        : Connect automatically\n"
        return subprocess.CompletedProcess(["netsh"], 0, out, "")

    monkeypatch.setattr(wifi, "_run_netsh", fake_run)
    f = tmp_path / "paused_profiles.json"
    f.write_text('["Viejo"]', encoding="utf-8")  # de un crash anterior: la unión no lo pierde

    conn = wifi.WindowsWifiConnection("DJI-NEO", "x", paused_file=f)
    conn._pause_other_auto_profiles()
    assert set(wifi._read_paused(f)) == {"Viejo", "Casa", "Bar"}

    # "Crash": el objeto desaparece sin close(). Nuevo arranque:
    calls.clear()
    # "Viejo" ya no existe en Windows: se da por cerrado en vez de fallar siempre.
    assert set(wifi.restore_orphaned_profiles(f)) == {"Casa", "Bar"}
    assert all("connectionmode=auto" in c for c in calls if c[0] == "set")
    assert not f.exists()
    assert wifi.restore_orphaned_profiles(f) == []


def test_close_removes_paused_file_and_corrupt_file_is_ignored(monkeypatch, tmp_path):
    monkeypatch.setattr(wifi, "_run_netsh", lambda *a, **k: subprocess.CompletedProcess(["netsh"], 0, "", ""))
    f = tmp_path / "p.json"
    f.write_text("{no es json", encoding="utf-8")
    assert wifi.restore_orphaned_profiles(f) == []
    assert not f.exists()

    f.write_text('["Casa"]', encoding="utf-8")
    conn = wifi.WindowsWifiConnection("DJI-NEO", "x", paused_file=f)
    conn._paused_profiles = ["Casa"]
    conn.close()
    assert not f.exists()


def test_render_meter_ema():
    m = RenderMeter(alpha=0.5, warmup=1)
    m.add(500.0)  # primer frame (carga de ImageTk): fuera
    assert m.value is None
    m.add(10.0)
    assert m.value == 10.0
    m.add(20.0)
    assert m.value == 15.0


def test_failed_restore_keeps_only_pending_names(monkeypatch, tmp_path):
    def fake_run(*args: str, timeout: float = 10.0) -> subprocess.CompletedProcess[str]:
        if args == ("show", "profiles"):
            return subprocess.CompletedProcess(["netsh"], 1, "", "servicio no listo")
        rc = 1 if "name=Casa" in args else 0
        return subprocess.CompletedProcess(["netsh"], rc, "", "")

    monkeypatch.setattr(wifi, "_run_netsh", fake_run)
    f = tmp_path / "p.json"
    f.write_text('["Casa", "Bar"]', encoding="utf-8")
    assert wifi.restore_orphaned_profiles(f) == ["Bar"]
    assert wifi._read_paused(f) == ["Casa"], "lo no restaurado se reintenta en el próximo arranque"

    conn = wifi.WindowsWifiConnection("DJI-NEO", "x", paused_file=f)
    conn._paused_profiles = ["Bar", "Casa"]
    conn.close()
    assert wifi._read_paused(f) == ["Casa"]


def test_parse_wlan_link_real_legion_lines():
    # Copiadas tal cual de la Legion Go (es-ES), 2026-12-04.
    raw = "    Canal: 52\n    Tipo de radio          : 802.11ac\n    Señal                           : 60% \n"
    assert wifi.parse_wlan_link(raw) == {"signal": 60, "channel": 52, "radio": "802.11ac"}


def test_parse_wlan_link_survives_oem_mojibake():
    # netsh escribe en cp850 y Python lo lee como cp1252: "Señal" -> "Se¤al".
    raw = "    Señal                  : 71 %\n    Canal                  : 11\n".encode("cp850").decode(
        "cp1252"
    )
    assert wifi.parse_wlan_link(raw)["signal"] == 71
    assert wifi.parse_wlan_link(raw)["channel"] == 11


def test_decoder_survives_conversion_failure_and_worker_keeps_running():
    from ally_neo.video import HevcDecoder, VideoWorker

    class Frame:
        width, height, colorspace, is_corrupt = 3, 2, 2, False

        def __init__(self, ok):
            self.ok = ok

        def reformat(self, **_kw):
            if not self.ok:
                raise ValueError("formato raro")
            return self

        def to_ndarray(self):
            import numpy as np

            return np.zeros((2, 3, 3), dtype=np.uint8)

    class Ctx:
        def parse(self, _data):
            return [1]

        def decode(self, _pkt):
            return [Frame(True), Frame(False)]

    d = HevcDecoder(drop_sei=False)
    d._ctx = Ctx()
    out = d.decode(b"\x00\x00\x01\x26", last_only=True)
    assert out == [(bytes(18), 3, 2)], "cae al frame anterior si el último no convierte"
    assert d.decode_errors == 1

    got = []
    w = VideoWorker(on_frame=lambda *a: got.append(a))
    w.decoder.decode = lambda *_a, **_k: (_ for _ in ()).throw(RuntimeError("x"))  # type: ignore[method-assign]
    w.start()
    w.submit(b"a")
    time.sleep(0.2)
    alive = w._thread is not None and w._thread.is_alive()
    w.stop()
    assert alive, "el hilo de vídeo no debe morir"


def test_no_keyframe_requests_while_downlink_is_silent():
    link = FakeLink()
    s = NeoSession(link=link, on_log=lambda _m: None)
    s.video_stream.packets = 100
    s.video_stream.synced = True
    s._last_keyframe_req = 1.0
    s._last_decoded_ts = 10.0
    link.last_rx_at = 10.0
    s._diagnostics(40.0)  # 30 s sin downlink ni frames
    assert _kf(link.sent) == 0


def test_session_closes_when_grounded_drone_goes_silent_but_never_in_flight():
    link = FakeLink()
    logs: list[str] = []
    s = NeoSession(link=link, on_log=logs.append)
    s.osd = {"motor_on": True, "in_air": True}
    link.last_rx_at = 10.0
    s._last_decoded_ts = 10.0
    s._diagnostics(60.0)
    assert not s._stop_event.is_set(), "en vuelo nunca se cierra la sesión"

    s.osd = {"motor_on": False, "in_air": False}
    s._diagnostics(25.0)
    assert not s._stop_event.is_set(), "15 s aún no"
    s._diagnostics(31.0)
    assert s._stop_event.is_set()
    assert s.stage == "error"
    assert any("no responde" in m for m in logs)


def test_video_target_size_fit_fill_and_single_pass_upscale():
    from ally_neo.display import video_target_size

    assert video_target_size(1920, 1080, 1026, 611, False) == (1026, 577)
    assert video_target_size(1920, 1080, 1026, 611, True) == (1086, 611)
    assert video_target_size(0, 0, 1026, 611, False) is None
    # HiDPI: el canvas supera al frame y amplía el decodificador (una pasada, bicúbica),
    # no PIL en el hilo de Tk. Hasta x2: más allá no hay detalle que ganar.
    assert video_target_size(1280, 720, 1920, 1080, False) == (1920, 1080)
    assert video_target_size(1920, 1080, 2020, 1216, False) == (2020, 1136)
    assert video_target_size(640, 360, 2560, 1440, False) == (1280, 720)
    assert video_target_size(1920, 1080, 1921, 1081, False) is None  # ya encaja: sin reescalar


def test_decoder_scales_in_swscale_and_keeps_full_res_for_photos():
    from test_video_decode import _generate_real_hevc_frames

    from ally_neo.video import VideoWorker

    es = b"".join(_generate_real_hevc_frames(width=320, height=240, count=6))
    w = VideoWorker()
    w.size_provider = lambda sw, sh: (sw // 2, sh // 2, False)
    out = w.decoder.decode(es, last_only=True, size_for=w.size_provider)
    assert out and out[-1][1:] == (160, 120)
    assert len(out[-1][0]) == 160 * 120 * 3
    full = w.last_full_frame()
    assert full is not None and full[1:] == (320, 240)
    assert VideoWorker().last_full_frame() is None


def test_fresh_full_frame_hands_each_decoded_frame_out_once():
    from test_video_decode import _generate_real_hevc_frames

    from ally_neo.video import VideoWorker

    w = VideoWorker()
    assert w.fresh_full_frame() is None
    w.decoder.decode(b"".join(_generate_real_hevc_frames(width=320, height=240, count=6)), last_only=True)
    assert w.fresh_full_frame() is not None
    assert w.fresh_full_frame() is None, "sin frame nuevo (desconexión o stream parado) no se reentrega"
    assert w.last_full_frame() is not None, "la foto sigue pudiendo leer el último frame"


def test_fresh_full_frame_converts_the_frame_it_checked(monkeypatch):
    """Si llega otro frame entre comprobar y convertir, se convierte el comprobado y el nuevo no se repite."""
    import numpy as np

    from ally_neo import video
    from ally_neo.video import VideoWorker

    class Dec:
        def __init__(self):
            self.seq = ["A", "B"]  # cada lectura avanza un frame hasta el último

        @property
        def last_frame(self):
            return self.seq.pop(0) if len(self.seq) > 1 else self.seq[0]

    w = VideoWorker()
    w.decoder = Dec()
    monkeypatch.setattr(video, "to_rgb", lambda f: np.full((1, 1, 3), ord(f), np.uint8))
    got = [w.fresh_full_frame(), w.fresh_full_frame()]
    assert [g[0][:1] for g in got] == [b"A", b"B"]


def test_needs_resize_handles_prescaled_repaint_and_upscale():
    from ally_neo.display import needs_resize, video_target_size

    cw, ch = 1026, 611
    fit = video_target_size(1920, 1080, cw, ch, False)
    fill = video_target_size(1920, 1080, cw, ch, True)
    assert not needs_resize(*fit, cw, ch, False)
    assert not needs_resize(*fill, cw, ch, True)
    assert needs_resize(*fit, cw, ch, True), "frame de 'ajustar' repintado en 'rellenar'"
    assert needs_resize(*fill, cw, ch, False), "frame de 'rellenar' repintado en 'ajustar'"
    assert needs_resize(1280, 720, 1920, 1200, False), "fuente pequeña: hay que ampliar"
    assert needs_resize(1920, 1080, cw, ch, False), "demo / sin decoder: reducir"


def test_make_image_reuses_photoimage_with_paste():
    import tkinter as tk
    from types import SimpleNamespace

    from ally_neo.display import VideoWindow

    try:
        root = tk.Tk()
    except tk.TclError:
        pytest.skip("sin display")
    try:
        fake = SimpleNamespace(settings={"fast_render": False, "video_fill": False}, _image=None)
        red = bytes((255, 0, 0)) * (64 * 36)
        blue = bytes((0, 0, 255)) * (64 * 36)
        first = VideoWindow._make_image(fake, red, 64, 36, 64, 36)
        fake._image = first
        second = VideoWindow._make_image(fake, blue, 64, 36, 64, 36)
        assert second is first, "mismo tamaño: se reutiliza la imagen Tk"
        assert first._PhotoImage__photo.get(5, 5) == (0, 0, 255)
        other = VideoWindow._make_image(fake, red * 4, 128, 72, 128, 72)
        assert other is not first, "cambio de tamaño: imagen nueva"
    finally:
        root.destroy()


def test_udp_loopback_check_with_real_sockets():
    from ally_neo.udp import udp_loopback_check

    assert udp_loopback_check().startswith("udp ok")


def test_e2e_frozen_drone_window_keeps_video_ack_alive_and_loop_recovers():
    """Dron falso por UDP loopback que congela su ventana RX (ventana de envío
    saturada): durante un envío crítico el ACK de vídeo no puede pararse
    (sin ACK el Neo corta el vídeo a ~460 ms) y al descongelar vuelven los sticks."""
    import socket
    import struct

    from ally_neo.duml import DumlPacket
    from ally_neo.udp import T_CMD, T_STAT, T_SYN, udp_header

    srv = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    srv.bind(("127.0.0.1", 0))
    srv.settimeout(0.02)
    port = srv.getsockname()[1]
    stop = threading.Event()
    frozen = threading.Event()
    acks: list[float] = []
    sticks: list[float] = []
    serial = b"1581F7F8248001234567"

    def stat(session: int, tel: int, rx_next: int, extra: bytes = b"") -> bytes:
        body = bytearray(26)
        struct.pack_into("<HH", body, 16, rx_next, rx_next)
        return udp_header(8 + 26 + len(extra), session, tel, T_STAT) + bytes(body) + extra

    def drone() -> None:
        rx_next, tel = 0, 0x3000
        while not stop.is_set():
            try:
                data, addr = srv.recvfrom(65535)
            except (TimeoutError, OSError):
                continue
            pkt = parse_datagram(data)
            if pkt is None:
                continue
            tel = (tel + 8) & 0xFFFF
            now = time.monotonic()
            if pkt.ptype == T_SYN:
                if rx_next == 0:
                    rx_next = (struct.unpack_from("<H", pkt.payload, 0)[0] + 8) & 0xFFFF
                srv.sendto(udp_header(9, pkt.session, 0, T_SYN) + b"\x01", addr)
                ser = DumlPacket(0xE9, 0xEE, 1, 0x40, 0x51, 0x08, b"\x00\x00\x1a" + serial + b"\x00").encode()
                srv.sendto(stat(pkt.session, tel, rx_next, ser), addr)
            elif pkt.ptype == T_ACK:
                acks.append(now)
            elif pkt.ptype == T_CMD:
                if not frozen.is_set():
                    rx_next = (pkt.seq + 8) & 0xFFFF
                # Congelado: sigue hablando (enlace vivo) pero sin avanzar la ventana.
                srv.sendto(stat(pkt.session, tel, rx_next), addr)
                if any((f.cmd_set, f.cmd_id) == (0x01, 0x0A) for f in parse_frames(data[20:])):
                    sticks.append(now)

    th = threading.Thread(target=drone, daemon=True)
    th.start()
    sess = NeoSession(ip="127.0.0.1", port=port, bind_ip="127.0.0.1", on_log=lambda _m: None)
    try:
        sess.start()
        t0 = time.monotonic()
        while sess.snapshot().stage != "live" and time.monotonic() - t0 < 5:
            time.sleep(0.05)
        assert sess.snapshot().stage == "live"
        time.sleep(0.4)
        assert sticks, "en vivo deben salir sticks"

        frozen.set()
        time.sleep(0.4)  # la ventana se llena (6 paquetes en vuelo)
        t_freeze = time.monotonic()
        for _ in range(3):
            sess.request_keyframe()  # crítico: espera hueco hasta 0,5 s cada uno
            time.sleep(0.4)
        window = [t for t in acks if t >= t_freeze]
        gaps = [b - a for a, b in itertools.pairwise(window)]
        assert len(window) >= 20, f"solo {len(window)} ACK en ~1,2 s con la ventana llena"
        assert max(gaps) < 0.15, f"hueco de ACK de {max(gaps) * 1000:.0f} ms (el Neo corta a ~460)"

        frozen.clear()
        t_thaw = time.monotonic()
        time.sleep(0.6)
        assert any(t > t_thaw for t in sticks), "al descongelar el loop debe volver a enviar sticks"
        assert sess.is_running()
    finally:
        sess.stop()
        stop.set()
        th.join(1.0)
        srv.close()


def test_link_resync_starts_fresh_session_and_keeps_counters(monkeypatch):
    link = Link("127.0.0.1", 9, session=0x1234, seed=0x2000)
    link.seq = 0x2400
    link.drone_next = 0x2300
    link.sent[0x2300] = b"x"
    link.rx_window = (0x2200, 0x2300)
    link.tx_packets = 99
    monkeypatch.setattr(link, "open", lambda tries, try_wait: True)
    assert link.resync()
    assert link.session != 0x1234 or link.seed != 0x2000
    assert link.seed % 8 == 0
    assert link.seq == (link.seed + 8) & 0xFFFF
    assert link.send_start == link.drone_next == link.seed
    assert not link.sent and link.rx_window is None
    assert link.tx_packets == 99


def test_maybe_resync_waits_for_silence_and_backs_off(monkeypatch):
    link = FakeLink()
    calls: list[float] = []

    def resync() -> bool:
        calls.append(time.monotonic())
        return False

    link.resync = resync
    logs: list[str] = []
    sess = NeoSession(link=link, on_log=logs.append)
    link.last_rx_at = 100.0
    assert not sess._maybe_resync(105.0)  # <6 s de silencio: nada
    assert not sess._maybe_resync(106.5)  # intento fallido
    assert not sess._maybe_resync(107.0)  # dentro del back-off de 2 s
    assert len(calls) == 1
    for t in (110.6, 114.7, 118.8, 122.9, 127.0):
        sess._maybe_resync(t)
    assert len(calls) == 6
    # Log acotado: intentos 1 y 6, no uno por intento.
    assert sum("SYN sin respuesta" in m for m in logs) == 2
    link.last_rx_at = 0.0
    assert not sess._maybe_resync(500.0)  # sin enlace previo no se reconecta


def test_e2e_drone_forgets_session_and_loop_reconnects(monkeypatch):
    """Dron falso que, tras un corte, olvida la sesión: ignora todo (incluidos los
    keepalive SYN de la sesión vieja) hasta recibir un SYN con sesión nueva."""
    import socket
    import struct

    from ally_neo import loop as loop_mod
    from ally_neo.duml import DumlPacket
    from ally_neo.udp import T_CMD, T_STAT, T_SYN, udp_header

    monkeypatch.setattr(loop_mod, "RESYNC_AFTER_S", 0.5)
    monkeypatch.setattr(loop_mod, "RESYNC_RETRY_S", 0.5)
    srv = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    srv.bind(("127.0.0.1", 0))
    srv.settimeout(0.02)
    port = srv.getsockname()[1]
    stop = threading.Event()
    amnesia = threading.Event()
    dead: set[int] = set()
    sticks: list[tuple[float, int]] = []
    serial = b"1581F7F8248001234567"
    state = {"session": None, "rx_next": 0}

    def stat(session: int, rx_next: int, extra: bytes = b"") -> bytes:
        body = bytearray(26)
        struct.pack_into("<HH", body, 16, rx_next, rx_next)
        return udp_header(8 + 26 + len(extra), session, 0, T_STAT) + bytes(body) + extra

    def drone() -> None:
        while not stop.is_set():
            try:
                data, addr = srv.recvfrom(65535)
            except (TimeoutError, OSError):
                continue
            pkt = parse_datagram(data)
            if pkt is None:
                continue
            if amnesia.is_set() and state["session"] is not None:
                dead.add(state["session"])
                state["session"] = None
            if pkt.session in dead:
                continue
            if pkt.ptype == T_SYN:
                if pkt.session != state["session"]:
                    state["session"] = pkt.session
                    state["rx_next"] = (struct.unpack_from("<H", pkt.payload, 0)[0] + 8) & 0xFFFF
                    amnesia.clear()
                srv.sendto(udp_header(9, pkt.session, 0, T_SYN) + b"\x01", addr)
                ser = DumlPacket(0xE9, 0xEE, 1, 0x40, 0x51, 0x08, b"\x00\x00\x1a" + serial + b"\x00").encode()
                srv.sendto(stat(pkt.session, state["rx_next"], ser), addr)
            elif pkt.ptype == T_CMD:
                state["rx_next"] = (pkt.seq + 8) & 0xFFFF
                srv.sendto(stat(pkt.session, state["rx_next"]), addr)
                if any((f.cmd_set, f.cmd_id) == (0x01, 0x0A) for f in parse_frames(data[20:])):
                    sticks.append((time.monotonic(), pkt.session))

    th = threading.Thread(target=drone, daemon=True)
    th.start()
    logs: list[str] = []
    sess = NeoSession(ip="127.0.0.1", port=port, bind_ip="127.0.0.1", on_log=logs.append)
    try:
        sess.start()
        t0 = time.monotonic()
        while sess.snapshot().stage != "live" and time.monotonic() - t0 < 5:
            time.sleep(0.05)
        assert sess.snapshot().stage == "live"
        time.sleep(0.3)
        first = sess.link.session
        amnesia.set()
        t0 = time.monotonic()
        while sess.resyncs == 0 and time.monotonic() - t0 < 4:
            time.sleep(0.05)
        assert sess.resyncs == 1, "el loop debe negociar una sesión nueva"
        assert sess.link.session != first
        t_new = time.monotonic()
        time.sleep(0.4)
        assert any(t > t_new and s == sess.link.session for t, s in sticks), "sticks con la sesión nueva"
        assert any("reconectado #1" in m for m in logs)
        assert sess.is_running()
    finally:
        sess.stop()
        stop.set()
        th.join(1.0)
        srv.close()


def test_ui_tick_recovers_after_a_transient_error(caplog):
    from unittest.mock import Mock

    from ally_neo.display import VideoWindow

    window = object.__new__(VideoWindow)
    window.root = Mock()
    window._closed = False
    window._next_tick_error_log = 0.0
    window._refresh_ui = Mock(side_effect=[ValueError("snapshot"), None])
    window._tick()
    delay, callback = window.root.after.call_args.args
    assert 1 <= delay <= 16
    callback()
    assert window._refresh_ui.call_count == 2
    assert window.root.after.call_count == 2
    assert "Error al actualizar la pantalla" in caplog.text


class _SlowFile:
    """Fichero falso cuyo write() tarda como un disco con antivirus."""

    def __init__(self, delay: float = 0.0):
        self.delay = delay
        self.data = b""
        self.closed = False

    def write(self, b: bytes) -> int:
        time.sleep(self.delay)
        self.data += b
        return len(b)

    def flush(self) -> None:
        pass

    def close(self) -> None:
        self.closed = True


def test_rec_write_never_blocks_submit_and_keeps_order():
    from ally_neo.video import VideoWorker

    worker = VideoWorker()
    slow = _SlowFile(delay=0.05)
    worker._swap_recording(slow)
    chunks = [bytes([i]) * 100 for i in range(10)]
    t0 = time.perf_counter()
    for c in chunks:
        worker.submit(c)  # hilo RX: no puede esperar al disco (~0,5 s en total)
    assert time.perf_counter() - t0 < 0.1
    assert worker.recording
    worker.stop()
    assert slow.data == b"".join(chunks) and slow.closed
    assert not worker.recording


def test_rec_switch_file_keeps_chunks_on_their_own_file():
    from ally_neo.video import VideoWorker

    worker = VideoWorker()
    f1, f2 = _SlowFile(delay=0.02), _SlowFile()
    worker._swap_recording(f1)
    worker.submit(b"a" * 10)
    worker._swap_recording(f2)  # REC a otro fichero en caliente
    worker.submit(b"b" * 10)
    worker.stop()
    assert (f1.data, f1.closed) == (b"a" * 10, True)
    assert (f2.data, f2.closed) == (b"b" * 10, True)


def test_rec_backlog_is_capped(monkeypatch):
    from ally_neo import video as video_mod
    from ally_neo.video import VideoWorker

    monkeypatch.setattr(video_mod, "REC_MAX_PENDING_BYTES", 250)
    worker = VideoWorker()
    gate = threading.Event()

    class Stuck(_SlowFile):
        def write(self, b: bytes) -> int:
            gate.wait(2)
            return super().write(b)

    stuck = Stuck()
    worker._swap_recording(stuck)
    for _ in range(5):
        worker.submit(b"x" * 100)
    assert worker.rec_drops == 3  # caben 2 de 100 B; el resto se tira, sin llenar la RAM
    gate.set()
    worker.stop()
    assert stuck.data == b"x" * 200


def test_decode_queue_drop_requests_rate_limited_keyframe():
    link = FakeLink()
    sess = NeoSession(link=link, on_log=lambda _m: None)
    vs = sess.video_stream
    vs.synced, vs.packets = True, 100
    now = 1000.0
    sess._last_keyframe_req = now - 10
    sess._last_decoded_ts = now
    sess._drop_mark_t = now
    sess._video_keyframe_policy(now)
    assert _kf(link.sent) == 0  # sin descartes, nada
    sess.video_worker.queue_drops = 1
    sess._video_keyframe_policy(now)
    assert _kf(link.sent) == 1
    sess.video_worker.queue_drops = 3
    sess._last_decoded_ts = now + 1
    sess._video_keyframe_policy(now + 1)
    assert _kf(link.sent) == 1  # freno de 3 s
    sess._last_decoded_ts = now + 3.1
    sess._video_keyframe_policy(now + 3.1)
    assert _kf(link.sent) == 2
    sess._last_decoded_ts = now + 3.2
    sess._video_keyframe_policy(now + 3.2)
    assert _kf(link.sent) == 2  # marca al día: no repite por los mismos descartes


def _burst_link(monkeypatch):
    clock = {"t": 0.0}
    monkeypatch.setattr(time, "monotonic", lambda: clock["t"])
    link = Link()
    link.sock = FakeSock([])
    seqs = [link.send(bytes([i]) * 8) for i in range(4)]
    assert None not in seqs
    link.sock.out.clear()
    return link, seqs, clock


def _at(link, clock, t):
    clock["t"] = t
    return link.retransmit_if_stuck(0.3)


def test_retransmit_burst_chains_next_gap_fast(monkeypatch):
    link, seqs, clock = _burst_link(monkeypatch)
    link.drone_next = seqs[0]  # perdidos el 0 y el 2 (ráfaga)
    assert not _at(link, clock, 0.0)
    assert _at(link, clock, 0.31)
    link.drone_next = seqs[2]  # el reenvío tapó el 0; aparece el hueco del 2
    assert not _at(link, clock, 0.32)
    assert not _at(link, clock, 0.36)
    assert _at(link, clock, 0.375)  # a los ~50 ms, no a los 0,3 s
    assert link.sock.out == [link.sent[seqs[0]], link.sent[seqs[2]]]
    link.drone_next = link.seq  # todo recibido
    assert not _at(link, clock, 0.38)
    assert not _at(link, clock, 0.9)
    assert link.retransmits == 2


def test_lost_retransmit_waits_full_threshold_again(monkeypatch):
    link, seqs, clock = _burst_link(monkeypatch)
    link.drone_next = seqs[0]
    _at(link, clock, 0.0)
    assert _at(link, clock, 0.31)
    assert not _at(link, clock, 0.37)  # el reenvío se perdió: sin tormenta cada 50 ms
    assert not _at(link, clock, 0.6)
    assert _at(link, clock, 0.62)
    assert link.retransmits == 2


def test_stat_cadence_and_worst_gap_reach_the_heartbeat(monkeypatch):
    """Solo el STAT con ventana confirma los envíos: su cadencia y su peor hueco deciden
    el temporizador de reenvío y en el Neo no se han medido, así que salen en el [hb]."""
    from ally_neo.udp import T_STAT, udp_header

    clock = {"t": 0.0}
    monkeypatch.setattr(time, "monotonic", lambda: clock["t"])
    link = Link()
    stat = bytearray(udp_header(0x1C, link.session, 0, T_STAT)) + bytearray(0x14)
    struct.pack_into("<HH", stat, 0x18, link.send_start, link.drone_next)
    logs: list[str] = []
    sess = NeoSession(link=link, on_log=logs.append)

    def stats(t0: float, missing: float | None = None) -> None:
        for k in range(1, 51):  # 10 Hz durante 5 s
            clock["t"] = round(t0 + 0.1 * k, 2)
            if clock["t"] != missing:
                link._note(bytes(stat))

    sess._diagnostics(1.0)  # primer [hb]: aún no hay intervalo que medir
    assert logs[-1].startswith("[hb]") and " stat=" not in logs[-1]
    stats(1.0, missing=3.0)  # un STAT perdido: hueco de 200 ms
    link._note(bytes(stat[:0x10]))  # STAT sin ventana: no confirma nada, no cuenta
    sess._diagnostics(6.0)
    assert logs[-1].startswith("[hb]") and " stat=9.8Hz statmax=200ms" in logs[-1]
    stats(6.0)
    sess._diagnostics(11.0)  # el peor hueco es por intervalo
    assert logs[-1].startswith("[hb]") and " stat=10.0Hz statmax=100ms" in logs[-1]
    sess._diagnostics(16.0)  # 5 s sin STAT
    assert logs[-1].startswith("[hb]") and " stat=0Hz " in logs[-1]


def _photo_window(tmp_path, monkeypatch, provider, fallback=None):
    from ally_neo.display import VideoWindow

    win = object.__new__(VideoWindow)
    win._lock = threading.Lock()
    win._pending_frame, win._last_rgb = None, fallback
    win.full_frame_provider = provider
    win._hud_next = 0.0
    win._toast_text = ""
    monkeypatch.setattr(VideoWindow, "user_dir_path", staticmethod(lambda: tmp_path))
    return win


def test_take_photo_saves_off_the_ui_thread(tmp_path, monkeypatch):
    from PIL import Image

    real_save = Image.Image.save

    def slow_save(self, *a, **k):
        time.sleep(0.3)  # PNG 1080p en la Legion
        return real_save(self, *a, **k)

    monkeypatch.setattr(Image.Image, "save", slow_save)
    win = _photo_window(tmp_path, monkeypatch, lambda: (b"\x10\x20\x30" * 64 * 48, 64, 48))
    t0 = time.perf_counter()
    th = win.take_photo("test")
    assert time.perf_counter() - t0 < 0.05  # el hilo Tk sigue pintando y leyendo teclas
    th.join(2)
    files = list(tmp_path.glob("foto-*.png"))
    assert len(files) == 1 and Image.open(files[0]).size == (64, 48)
    assert win._toast_text.startswith("Foto guardada") and "resolución de pantalla" not in win._toast_text


def test_take_photo_falls_back_to_screen_frame_and_says_so(tmp_path, monkeypatch):
    def broken():
        raise RuntimeError("decoder")

    win = _photo_window(tmp_path, monkeypatch, broken, fallback=(b"\x00" * 3 * 8 * 6, 8, 6))
    win.take_photo("test").join(2)
    assert len(list(tmp_path.glob("foto-*.png"))) == 1
    assert "resolución de pantalla" in win._toast_text


def test_take_photo_without_video_only_warns(tmp_path, monkeypatch):
    win = _photo_window(tmp_path, monkeypatch, lambda: None)
    win.take_photo("test").join(2)
    assert not list(tmp_path.glob("*.png"))
    assert win._toast_text == "Aún no hay vídeo para fotografiar"


def test_ui_tick_period_subtracts_render_time():
    from unittest.mock import Mock

    from ally_neo.display import VideoWindow

    window = object.__new__(VideoWindow)
    window.root = Mock()
    window._closed = False
    window._next_tick_error_log = 0.0
    window._refresh_ui = Mock()
    window._tick()
    assert window.root.after.call_args.args[0] >= 14  # tick barato: ~16 ms
    window._refresh_ui = Mock(side_effect=lambda: time.sleep(0.025))
    window._tick()
    assert window.root.after.call_args.args[0] == 1  # 25 ms pintando: el siguiente, ya


def test_stop_during_syn_returns_fast_without_syn_error():
    """Desconectar mientras el Neo aún no contesta al SYN (AP frío, hasta 5 s):
    stop() no se queda 2 s en el join y no deja «[error] SYN» ni etapa de error."""
    import socket

    mute = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    mute.bind(("127.0.0.1", 0))  # recibe y calla, como un dron que aún no responde
    logs: list[str] = []
    s = NeoSession(link=Link("127.0.0.1", mute.getsockname()[1]), on_log=logs.append)
    try:
        s.start()
        time.sleep(0.3)
        assert s.stage == "connecting"
        th = s._thread
        t0 = time.monotonic()
        s.stop()
        assert time.monotonic() - t0 < 0.5
        assert th is not None and not th.is_alive()
        assert s.stage == "disconnected"
        assert not any("[error]" in m for m in logs)
    finally:
        mute.close()


def _controller(name: str):
    import logging

    import ally_neo.__main__ as app

    return app, app.AppController(logger=logging.getLogger(name), settings={})


def test_relaunch_while_old_worker_is_blocked_starts_one_session(monkeypatch):
    """Conectar, cancelar y reconectar con el primer worker aún bloqueado en BLE:
    al soltarse, ese worker no revive ni abre una segunda sesión huérfana."""
    from ally_neo.cred import WifiCredentials

    app, c = _controller("test-relaunch")
    gate = threading.Event()
    conns: list[str] = []

    class FakeConn:
        def close(self) -> None:
            conns.append("close")

    def fake_pair(**_kw):
        gate.wait(5)
        return WifiCredentials(ssid="DJI-NEO-X", passphrase="p")

    def fake_connect(*_a, **_kw):
        conns.append("connect")
        return FakeConn()

    monkeypatch.setattr(app, "pair_and_get_wifi_sync", fake_pair)
    monkeypatch.setattr(app, "connect_wifi", fake_connect)
    started: list[threading.Event] = []
    monkeypatch.setattr(c, "_start_session", lambda cancel, **_kw: started.append(cancel))
    c.start_ble_flow()
    first = c._connect_thread
    time.sleep(0.1)
    c.disconnect()
    c.start_ble_flow()
    second = c._connect_thread
    time.sleep(0.1)
    gate.set()
    first.join(2)
    second.join(2)
    assert conns.count("connect") == 1
    assert len(started) == 1 and not started[0].is_set()


def test_start_session_does_nothing_once_cancelled():
    from types import SimpleNamespace

    _app, c = _controller("test-cancelled")
    c.win = SimpleNamespace(
        push_frame=lambda *_a: None,
        read_keyboard_axes=lambda: (0.0, 0.0, 0.0, 0.0, 0.0),
        video_size_for=lambda *_a: None,
        full_frame_provider="live",
    )
    cancel = threading.Event()
    cancel.set()
    c._start_session(cancel)
    assert c._session is None
    assert c.win.full_frame_provider == "live", "un intento cancelado no toca la ventana"


def test_stop_active_clears_the_detection_frame_provider():
    from types import SimpleNamespace

    _app, c = _controller("test-stop-detect")
    c.win = SimpleNamespace(detect_frame_provider=lambda: (b"x", 1, 1))
    c._stop_active()
    assert c.win.detect_frame_provider is None


def test_new_attempt_waits_for_the_cancelled_one_to_restore_wifi(monkeypatch):
    """Desconectar con «Wi-Fi + UDP» aún en netsh y pulsar «Solo UDP»: el intento
    viejo restaura la Wi-Fi de casa al cancelarse; la sesión nueva debe abrirse
    después, no antes (si no, ese restore la deja sin enlace)."""
    app, c = _controller("test-serialize")
    order: list[str] = []

    def fake_connect(*_a, cancel, **_kw):
        order.append("connect-old")
        cancel.wait(5)  # como WindowsWifiConnection.connect: al cancelar restaura y lanza
        time.sleep(0.2)  # netsh tarda en devolver los perfiles y la red de casa
        order.append("restore-old")
        raise RuntimeError("Conexión Wi-Fi cancelada")

    monkeypatch.setattr(app, "connect_wifi", fake_connect)
    monkeypatch.setattr(app, "save_credentials", lambda _creds: None)
    monkeypatch.setattr(c, "_start_session", lambda cancel, **_kw: order.append("session-new"))
    c.start_wifi_flow("DJI-NEO-X", "p")
    time.sleep(0.1)
    c.disconnect()
    c.start_udp_only_flow()
    c._connect_thread.join(2)
    assert order == ["connect-old", "restore-old", "session-new"]


def test_cancelled_attempt_does_not_overwrite_the_banner(monkeypatch):
    """Tras Desconectar, el intento viejo (aún en BLE) no pisa «Desconectado» con
    sus estados ni con su error final."""
    from ally_neo.ble import BleQuickConnectError

    app, c = _controller("test-banner")
    gate = threading.Event()

    def fake_pair(*, on_status, **_kw):
        gate.wait(5)
        on_status("ble_scan", "BLE: buscando DJI Neo...")
        raise BleQuickConnectError("sin respuesta")

    monkeypatch.setattr(app, "pair_and_get_wifi_sync", fake_pair)
    c.start_ble_flow()
    worker = c._connect_thread
    time.sleep(0.1)
    c.disconnect()
    gate.set()
    worker.join(2)
    assert c.banner_stage == "disconnected"


def test_udp_only_does_not_cancel_a_wifi_connection_in_progress(monkeypatch):
    """«Solo UDP» no cambia la Wi-Fi: con una conexión Wi-Fi en curso no la cancela
    (devolvería la red de casa); avisa y deja que ese intento abra la sesión."""
    app, c = _controller("test-udp-only-busy")
    gate = threading.Event()
    events: list[str] = []

    class FakeConn:
        def close(self) -> None:
            events.append("closed")

    def fake_connect(*_a, cancel, **_kw):
        gate.wait(5)
        return FakeConn()

    from types import SimpleNamespace

    toasts: list[str] = []
    win = SimpleNamespace(set_banner=lambda *_a: None, toast=lambda msg, *_a, **_k: toasts.append(msg))
    c.attach_window(win)
    monkeypatch.setattr(app, "connect_wifi", fake_connect)
    monkeypatch.setattr(app, "save_credentials", lambda _creds: None)
    monkeypatch.setattr(c, "_start_session", lambda cancel, **_kw: events.append("session"))
    c.start_wifi_flow("DJI-NEO-X", "p")
    wifi_worker = c._connect_thread
    time.sleep(0.1)
    c.start_udp_only_flow()
    # El banner sigue en la Wi-Fi (no «SIN ENLACE») y el aviso va aparte.
    assert c.banner_stage == "wifi" and len(toasts) == 1
    assert c._connect_thread is wifi_worker and not c._cancel_connect.is_set()
    gate.set()
    wifi_worker.join(2)
    assert events == ["session"]


@pytest.mark.parametrize("fails", [False, True])
def test_udp_only_is_accepted_again_once_the_wifi_attempt_ends(monkeypatch, fails):
    """El bloqueo de «Solo UDP» dura lo que netsh: acabada la conexión Wi-Fi, bien
    o con error, el botón vuelve a lanzar su intento."""
    from types import SimpleNamespace

    app, c = _controller("test-udp-only-after-wifi")

    def fake_connect(*_a, cancel, **_kw):
        if fails:
            raise RuntimeError("sin IP del Neo")
        return SimpleNamespace(close=lambda: None)

    monkeypatch.setattr(app, "connect_wifi", fake_connect)
    monkeypatch.setattr(app, "save_credentials", lambda _creds: None)
    monkeypatch.setattr(app, "ManualWifiConnection", lambda _ip: SimpleNamespace(local_ip="192.168.2.20"))
    monkeypatch.setattr(c, "_start_session", lambda cancel, **_kw: None)
    c.start_wifi_flow("DJI-NEO-X", "p")
    c._connect_thread.join(2)
    wifi_cancel = c._cancel_connect
    c.start_udp_only_flow()
    assert c._cancel_connect is not wifi_cancel  # lanzado: Event nuevo
    c._connect_thread.join(2)


def test_a_late_wifi_attempt_does_not_unprotect_the_current_one(monkeypatch):
    """Un intento anterior que sale de netsh tarde (pasados los 15 s de espera) no
    borra la marca del que está ahora en netsh: «Solo UDP» sigue sin cancelarlo."""
    import contextlib

    app, c = _controller("test-wifi-owner")
    gates = {"A": threading.Event(), "B": threading.Event()}

    def fake_connect(ssid, *_a, cancel, **_kw):
        gates[ssid].wait(5)
        raise RuntimeError("Conexión Wi-Fi cancelada")

    def attempt(ssid: str, cancel: threading.Event) -> threading.Thread:
        def run() -> None:
            with contextlib.suppress(RuntimeError):
                c._connect_wifi_and_session(ssid, "p", cancel)

        t = threading.Thread(target=run, daemon=True)
        t.start()
        end = time.monotonic() + 2
        while c._wifi_owner is not cancel and time.monotonic() < end:
            time.sleep(0.005)
        return t

    monkeypatch.setattr(app, "connect_wifi", fake_connect)
    old, new = threading.Event(), threading.Event()
    old.set()  # A ya está cancelado; B es el intento vivo
    ta = attempt("A", old)
    tb = attempt("B", new)
    assert c._wifi_owner is new
    gates["A"].set()
    ta.join(2)
    assert c._wifi_owner is new
    gates["B"].set()
    tb.join(2)
    assert c._wifi_owner is None


def test_shutdown_waits_for_the_cancelled_attempt_to_restore_wifi(monkeypatch):
    """Cerrar la app con la conexión Wi-Fi en curso: shutdown() espera a que el
    intento cancelado devuelva los perfiles y la red de casa (su hilo es daemon)."""
    app, c = _controller("test-shutdown")
    restored: list[bool] = []

    def fake_connect(*_a, cancel, **_kw):
        cancel.wait(5)
        time.sleep(0.2)  # netsh devolviendo perfiles y red de casa
        restored.append(True)
        raise RuntimeError("Conexión Wi-Fi cancelada")

    monkeypatch.setattr(app, "connect_wifi", fake_connect)
    monkeypatch.setattr(app, "save_credentials", lambda _creds: None)
    c.start_wifi_flow("DJI-NEO-X", "p")
    time.sleep(0.1)
    c.shutdown()
    assert restored == [True]


def test_disconnect_releases_the_low_latency_wlan_votes(monkeypatch):
    """Desconectar retira los votos (escaneo de fondo off) antes de devolver la Wi-Fi."""
    app, c = _controller("test-low-latency-release")
    order: list[str] = []

    class FakeConn:
        def close(self) -> None:
            order.append("wifi restaurada")

    fake = type("LL", (), {"release": lambda _self: order.append("votos fuera")})()
    monkeypatch.setattr(app, "LOW_LATENCY", fake)
    c._wifi_conn = FakeConn()
    c.disconnect()
    assert order == ["votos fuera", "wifi restaurada"]


def test_heartbeat_counts_datagrams_by_type_and_stat_size():
    from ally_neo.udp import T_STAT, udp_header

    link = Link()
    stat = bytearray(udp_header(0x1C, link.session, 0, T_STAT)) + bytearray(0x14)
    link._note(bytes(stat))
    link._note(bytes(stat[:0x10]))
    assert link.rx_types == {T_STAT: 2}
    assert (link.stat_len_last, link.stat_len_max) == (0x10, 0x1C)


def test_disconnect_restores_home_wifi_even_if_session_stop_raises(caplog):
    """Si cerrar la sesión lanza (disco lleno al cerrar la captura), la Wi-Fi de casa se devuelve igual."""
    import logging

    _app, c = _controller("test-stop-raises")

    class BoomSession:
        rec_closed = threading.Event()

        def stop(self, timeout: float = 2.0) -> None:
            raise OSError(28, "No space left on device")

    closed: list[str] = []

    class Conn:
        def close(self) -> None:
            closed.append("close")

    c._session = BoomSession()
    c._wifi_conn = Conn()
    with caplog.at_level(logging.DEBUG, logger="test-stop-raises"):
        c.disconnect()
    assert closed == ["close"]
    assert any("No space left on device" in r.getMessage() for r in caplog.records)


class _RecSession:
    def __init__(self, osd, opens: bool = True, closes: bool = True):
        self.osd, self.opens = osd, opens
        self.rec_closed = threading.Event()  # closes=False: el escritor no llega a cerrar el .hevc
        if closes:
            self.rec_closed.set()

    def set_record_path(self, path) -> bool:
        return self.opens or path is None

    def snapshot(self):
        from types import SimpleNamespace

        return SimpleNamespace(osd=self.osd)

    def stop(self, timeout: float = 2.0) -> None:
        pass


def test_recording_is_remuxed_on_the_ground_or_when_the_session_closes_never_in_flight(monkeypatch, tmp_path):
    app, c = _controller("test-remux")
    done: list = []
    monkeypatch.setattr(app, "remux_to_mp4", lambda p: done.append(p) or p.with_suffix(".mp4"))
    monkeypatch.setattr(app, "user_dir", lambda: tmp_path)
    c._session = _RecSession({"motor_on": True, "in_air": True})
    c.toggle_record(True)
    c.toggle_record(False)  # parar en vuelo: la conversión espera
    c._join_remux()
    assert done == []
    c.disconnect()  # desconectar en vuelo: una reconexión rápida no debe competir con ella
    c._join_remux()
    assert done == []
    c._session = _RecSession({"motor_on": False, "in_air": False})
    c.disconnect()  # al cerrar una sesión en tierra, sí
    c._join_remux()
    assert len(done) == 1 and done[0].suffix == ".hevc"
    c._session = _RecSession({"motor_on": False, "in_air": False})
    c.toggle_record(True)
    c.toggle_record(False)  # en tierra: enseguida
    c._join_remux()
    assert len(done) == 2


def test_remux_skips_a_recording_whose_hevc_did_not_close(monkeypatch, tmp_path):
    """M3: un .hevc que el escritor no cerró daría un .mp4 cortado anunciado como convertido."""
    app, c = _controller("test-remux-unclosed")
    done: list = []
    logs: list[str] = []
    monkeypatch.setattr(app, "remux_to_mp4", lambda p: done.append(p) or p.with_suffix(".mp4"))
    monkeypatch.setattr(app, "user_dir", lambda: tmp_path)
    monkeypatch.setattr(app, "REC_CLOSE_WAIT_S", 0.05)
    monkeypatch.setattr(c, "log", logs.append)
    c._session = _RecSession({"motor_on": False, "in_air": False}, closes=False)
    c.toggle_record(True)
    c.toggle_record(False)
    c._join_remux()
    assert done == []
    assert any("no se convierte" in m and "sin cerrar" in m for m in logs)


def test_a_failing_session_stop_still_waits_for_the_hevc_to_close(monkeypatch, tmp_path):
    """Disco lleno al cerrar el CSV: el remux sigue esperando al .hevc en vez de convertirlo a medias."""
    app, c = _controller("test-remux-stop-raises")
    done: list = []
    logs: list[str] = []
    monkeypatch.setattr(app, "remux_to_mp4", lambda p: done.append(p) or p.with_suffix(".mp4"))
    monkeypatch.setattr(app, "user_dir", lambda: tmp_path)
    monkeypatch.setattr(app, "REC_CLOSE_WAIT_S", 0.05)
    monkeypatch.setattr(c, "log", logs.append)

    class FullDisk(_RecSession):
        def stop(self, timeout: float = 2.0) -> None:
            raise OSError(28, "No space left on device")

    c._session = FullDisk({"motor_on": False, "in_air": False}, closes=False)
    c.toggle_record(True)
    c.disconnect()
    c._join_remux()
    assert done == []
    assert any("sin cerrar" in m for m in logs)


def test_exit_converts_the_recording_a_disconnect_in_flight_left_pending(monkeypatch, tmp_path):
    app, c = _controller("test-remux-exit")
    done: list = []
    monkeypatch.setattr(app, "remux_to_mp4", lambda p: done.append(p) or p.with_suffix(".mp4"))
    monkeypatch.setattr(app, "user_dir", lambda: tmp_path)
    c._session = _RecSession({"motor_on": True, "in_air": True})
    c.toggle_record(True)
    c.disconnect()
    c._join_remux()
    assert done == []
    c.shutdown()  # al salir ya no hay lazo de sticks con el que competir
    assert len(done) == 1


def test_exit_waits_for_the_recording_to_close_as_long_as_the_remux_does(monkeypatch):
    """El hilo REC es daemon: si al salir se espera menos que REC_CLOSE_WAIT_S, un .hevc que tarda
    en cerrarse en un disco lento se queda cortado al morir la app."""
    app, c = _controller("test-exit-rec-close")
    waits: list[float] = []
    monkeypatch.setattr(c, "_join_remux", lambda timeout=30.0: waits.append(timeout) or True)
    c.shutdown()
    assert waits and waits[0] > app.REC_CLOSE_WAIT_S


def test_exit_on_the_ground_returns_home_wifi_before_starting_the_remux(monkeypatch, tmp_path):
    """M4: al salir en tierra el remux arrancaba mientras el intento devolvía la Wi-Fi de casa."""
    app, c = _controller("test-remux-exit-ground")
    order: list[str] = []
    monkeypatch.setattr(app, "remux_to_mp4", lambda p: order.append("remux") or p.with_suffix(".mp4"))
    monkeypatch.setattr(app, "user_dir", lambda: tmp_path)

    class _Attempt:  # el intento cancelado restaura la Wi-Fi de casa en su hilo
        def is_alive(self) -> bool:
            return True

        def join(self, timeout: float | None = None) -> None:
            time.sleep(0.2)
            order.append("wifi")

    c._session = _RecSession({"motor_on": False, "in_air": False})
    c.toggle_record(True)
    c._connect_thread = _Attempt()
    c.shutdown()
    assert order == ["wifi", "remux"]


def test_reconnecting_after_an_in_flight_disconnect_leaves_the_remux_pending(monkeypatch, tmp_path):
    app, c = _controller("test-remux-reconnect")
    done: list = []
    monkeypatch.setattr(app, "remux_to_mp4", lambda p: done.append(p) or p.with_suffix(".mp4"))
    monkeypatch.setattr(app, "user_dir", lambda: tmp_path)
    c._session = _RecSession({"motor_on": True, "in_air": True})
    c.toggle_record(True)
    c.disconnect()  # DESCONECTAR en vuelo
    c.disconnect()  # CANCELAR sin sesión: el dron puede seguir en el aire
    c._launch_worker(lambda _cancel: None)  # CONECTAR otra vez
    c._connect_thread.join(timeout=5)
    c._join_remux()
    assert done == []
    c.shutdown()  # al salir, sí
    assert len(done) == 1


def test_shutdown_returns_home_wifi_before_waiting_for_the_remux_and_only_once(monkeypatch):
    _app, c = _controller("test-shutdown-order")
    order: list[str] = []

    class _Attempt:
        def is_alive(self) -> bool:
            return True

        def join(self, timeout: float | None = None) -> None:
            order.append("wifi")

    c._connect_thread = _Attempt()
    monkeypatch.setattr(c, "_join_remux", lambda timeout=30.0: order.append("remux") or True)
    c.shutdown()
    c.shutdown()  # la GUI llama dos veces (ventana y salida)
    assert order == ["wifi", "remux"]


def test_record_that_cannot_open_is_not_announced_as_recording(monkeypatch, tmp_path):
    app, c = _controller("test-rec-fail")
    monkeypatch.setattr(app, "user_dir", lambda: tmp_path)
    c._session = _RecSession(None, opens=False)
    c.toggle_record(True)
    assert "Grabando" not in c.banner_text and "No se pudo" in c.banner_text


def test_make_image_logs_once_when_a_frame_cannot_be_painted():
    """Un frame imposible no puede dejar el vídeo en gris o en negro sin rastro en el registro."""
    from types import SimpleNamespace

    from ally_neo.display import VideoWindow

    logs: list[str] = []
    fake = SimpleNamespace(
        settings={"fast_render": False, "video_fill": False},
        _image=None,
        ui_log=lambda text, *_a: logs.append(text),
    )
    for _ in range(3):
        assert VideoWindow._make_image(fake, b"\x00" * 10, 64, 36, 64, 36) is None
    assert len(logs) == 1 and "vídeo" in logs[0]


def test_emit_frame_logs_once_when_the_screen_callback_raises():
    from types import SimpleNamespace

    logs: list[str] = []

    def boom(rgb, w, h):
        raise ValueError("lienzo roto")

    fake = SimpleNamespace(_logged=set(), _log=logs.append, _on_frame=boom)
    fake._once = lambda key, msg: NeoSession._once(fake, key, msg)
    for _ in range(3):
        NeoSession._emit_frame(fake, b"\x00" * 12, 2, 2)
    errors = [m for m in logs if "no se puede mostrar el frame" in m]
    assert len(errors) == 1
    assert "ValueError" in errors[0] and "lienzo roto" in errors[0]


def test_render_log_line_says_when_fast_render_is_degrading_the_picture():
    from ally_neo.display import render_log_line

    plain = render_log_line(8.0, 30.0, (1920, 1080), (2020, 1136), fast=False)
    assert plain == "render vídeo 8.0 ms/frame · 30 fps · 1920x1080 → 2020x1136"
    fast = render_log_line(8.0, 30.0, (1920, 1080), (2020, 1136), fast=True)
    assert fast.endswith("· render rápido activado (se ve pixelado)")


def test_csv_switch_follows_what_the_session_really_writes(tmp_path):
    """Era una bandera de la ventana: tras un fallo de disco o al reconectar decía ON sin escribir."""
    from types import SimpleNamespace

    from ally_neo.display import VideoWindow

    s = NeoSession(link=FakeLink())
    assert s.snapshot().csv_active is False
    s.set_telemetry_csv(tmp_path / "t.csv")
    assert s.snapshot().csv_active is True
    s.set_telemetry_csv(None)
    assert s.snapshot().csv_active is False

    asked: list[bool] = []
    win = SimpleNamespace(
        _snap=SimpleNamespace(csv_active=False), ui_log=lambda *_a: None, _on_toggle_csv=asked.append
    )
    assert VideoWindow.csv_on.fget(win) is False
    VideoWindow.toggle_csv(win)
    win._snap = SimpleNamespace(csv_active=True)  # la sesión lo confirma
    assert VideoWindow.csv_on.fget(win) is True
    VideoWindow.toggle_csv(win)
    assert asked == [True, False]
    win._snap = None  # sesión nueva o caída: ya no se escribe
    assert VideoWindow.csv_on.fget(win) is False
