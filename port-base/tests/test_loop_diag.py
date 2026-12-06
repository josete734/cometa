"""Tests del bucle de diagnóstico: reintento de despegue, keyframe por stall,
heartbeat y watchdog de downlink (sin sockets reales)."""

from __future__ import annotations

import sys
import time
from pathlib import Path

import pytest

from ally_neo.duml import DumlPacket, parse_frames
from ally_neo.flight import THROTTLE_MIN_STICKS
from ally_neo.loop import NeoSession


class FakeLink:
    """Stub mínimo con la superficie que usa NeoSession."""

    addr = ("127.0.0.1", 9003)
    bind_ip = None
    capture = None
    hellos = 0
    sock = None
    last_rx_at = 0.0
    tx_packets = 0
    rx_packets = 0
    retransmits = 0
    tx_errors = 0
    rx_resets = 0
    cb_errors = 0
    cb_last_error = ""
    capture_error = ""
    on_packet = None
    stat_windows = 0
    stat_gap_max = 0.0
    dropped_tx = 0
    stat_len_last = stat_len_max = 0

    def __init__(self):
        self.sent: list[bytes] = []
        self.rx_types: dict[int, int] = {}

    def _ahead(self) -> int:
        return 0

    def send(self, duml: bytes, critical: bool = False) -> int:
        self.sent.append(duml)
        self.tx_packets += 1
        return 0

    def close(self) -> None:
        pass


def ready_session(link: FakeLink | None = None) -> NeoSession:
    """Una sesión real con autoridad y OSD fresco; las pruebas negativas lo alteran después."""
    session = NeoSession(link=link or FakeLink())
    now = time.monotonic()
    session.stage = "live"
    session.method = "ble"
    session.serial = b"\x01" * 20
    session.authority = "granted"
    session.osd = {
        "height_m": 0.0,
        "sats": 10,
        "motor_on": False,
        "in_air": False,
        "flyc_state_name": "GPS_Atti",
        "start_fail_reason": 0,
        "start_fail_text": "OK",
    }
    session._osd_at = now
    session._session_t0 = now - 5.0
    session._awaiting_neutral = False
    session._pad_connected = True  # el mando ya pasó la puerta de neutral con la sesión
    return session


def pad_session(pad_provider, link: FakeLink | None = None, **kwargs) -> NeoSession:
    """Sesión con el mando ya conectado y la puerta de neutral pasada, como tras start()."""
    session = NeoSession(link=link or FakeLink(), gamepad_provider=pad_provider, **kwargs)
    session._pad_connected = True
    return session


def _count(sent: list[bytes], cmd_set: int, cmd_id: int, first_byte: int | None = None) -> int:
    n = 0
    for raw in sent:
        for f in parse_frames(raw):
            if f.cmd_set == cmd_set and f.cmd_id == cmd_id:
                if first_byte is None or f.payload[:1] == bytes((first_byte,)):
                    n += 1
    return n


def test_takeoff_retry_window_cancel_says_why():
    """M2: si la puerta de neutral se cierra con la ventana de reintentos abierta, el log dice por qué."""
    logs: list[str] = []
    s = ready_session()
    s.on_log = logs.append
    s.dry = False
    s._takeoff_deadline = 10.0
    s._awaiting_neutral = True  # p. ej., el mando se reconectó
    s._update_takeoff(1.0)
    assert s._takeoff_deadline == 0.0
    assert any("reintentos de despegue cancelados" in m and "neutral" in m for m in logs)


def test_takeoff_retries_until_fc_ack():
    link = FakeLink()
    logs: list[str] = []
    s = ready_session(link)
    s.on_log = logs.append

    s._takeoff_deadline = 10.0
    s._next_takeoff = 0.0
    s._diagnostics(1.0)
    assert _count(link.sent, 0x03, 0x2A, 0x01) == 1

    s._next_takeoff = 1.6  # tocaba reintento
    s._diagnostics(2.0)
    assert _count(link.sent, 0x03, 0x2A, 0x01) == 2
    assert any("reintento AUTO_FLY" in m for m in logs)

    # ACK del FC (aunque sea rechazo) detiene los reintentos.
    s.fc_ack = (0x00, 2.0)
    s._next_takeoff = 2.5
    s._diagnostics(3.0)
    assert s._takeoff_deadline == 0.0
    s._next_takeoff = 3.5
    s._diagnostics(4.0)
    assert _count(link.sent, 0x03, 0x2A, 0x01) == 2


@pytest.mark.parametrize("already_sent", [False, True])
@pytest.mark.parametrize("cancel", ["dry", "land", "force_land", "go_home"])
def test_pilot_can_cancel_pending_takeoff_or_retry(already_sent, cancel):
    link = FakeLink()
    session = ready_session(link)
    session.home = {"homepoint_set": True}
    session.request_takeoff()
    now = time.monotonic()
    if already_sent:
        session._process_pending_actions(now)
        session._diagnostics(now)
    if cancel == "dry":
        session.set_dry(True)
        session.set_dry(False)  # rearmar tampoco recupera una orden anterior
    elif cancel == "land":
        session.request_land()
    elif cancel == "force_land":
        session.request_force_land()
    else:
        session.request_go_home()
    session._process_pending_actions(now)
    session._diagnostics(now + 1.0)
    assert _count(link.sent, 0x03, 0x2A, 0x01) == int(already_sent)
    if cancel in ("land", "force_land"):
        assert session.snapshot().landing_active
    if cancel == "force_land":
        assert _count(link.sent, 0x03, 0x2A, 0x1F) == 1
    if cancel == "go_home":
        assert _count(link.sent, 0x03, 0x2A, 0x06) == 1


def test_takeoff_expires_while_session_busy_and_new_request_still_works(monkeypatch):
    link = FakeLink()
    now = 100.0
    monkeypatch.setattr(time, "monotonic", lambda: now)
    session = ready_session(link)
    session.request_takeoff()
    now += 5.0
    session._process_pending_actions(now)
    session._diagnostics(now)
    assert _count(link.sent, 0x03, 0x2A, 0x01) == 0
    session._osd_at = now  # llega un OSD nuevo antes del intento del usuario
    session.request_takeoff()
    session._diagnostics(now)
    assert _count(link.sent, 0x03, 0x2A, 0x01) == 1


def test_video_stall_requests_keyframe_with_rate_limit():
    link = FakeLink()
    logs: list[str] = []
    s = NeoSession(link=link, on_log=logs.append)
    s.video_stream.packets = 5
    s._last_decoded_ts = 0.0
    s._last_keyframe_req = 0.0

    s._diagnostics(10.0)
    assert _count(link.sent, 0x18, 0x47) == 1
    assert any("keyframe 0x18/0x47" in m for m in logs)

    # Dentro de la ventana de 6 s no se repite.
    s._diagnostics(12.0)
    assert _count(link.sent, 0x18, 0x47) == 1

    s._diagnostics(17.0)
    assert _count(link.sent, 0x18, 0x47) == 2


def test_downlink_watchdog_and_heartbeat_logged():
    link = FakeLink()
    logs: list[str] = []
    s = NeoSession(link=link, on_log=logs.append)
    s._last_decoded_ts = 100.0
    link.last_rx_at = 90.0

    s._diagnostics(100.0)  # 10 s de silencio > 4 s
    assert any("downlink en silencio" in m for m in logs)

    link.last_rx_at = 100.5
    s._diagnostics(100.6)  # recuperado
    assert any("downlink recuperado" in m for m in logs)

    s._diagnostics(106.0)  # heartbeat cada 5 s
    assert any("[hb]" in m and " corrupt=0" in m for m in logs)


if __name__ == "__main__":
    test_takeoff_retries_until_fc_ack()
    test_video_stall_requests_keyframe_with_rate_limit()
    test_downlink_watchdog_and_heartbeat_logged()
    print("loop diag tests OK")


def test_rth_requires_home_point_and_sends_gohome():
    link = FakeLink()
    logs: list[str] = []
    s = NeoSession(link=link, on_log=logs.append)
    s.request_go_home()
    s._process_pending_actions(0.0)
    assert link.sent == [], "sin home point no debe mandarse RTH"
    assert any("no hay home point" in m for m in logs)

    s.home = {"homepoint_set": True, "lat": 40.0, "lon": -3.0}
    s.request_go_home()
    s._process_pending_actions(0.0)
    assert _count(link.sent, 0x03, 0x2A, 0x06) == 1


def test_gimbal_absolute_angle_frame():
    import struct

    link = FakeLink()
    s = NeoSession(link=link)
    s.request_gimbal_abs(-45.0)
    s._process_pending_actions(0.0)
    frames = [f for raw in link.sent for f in parse_frames(raw)]
    target = [f for f in frames if f.cmd_set == 0x04 and f.cmd_id == 0x14]
    assert len(target) == 1
    pitch10, _roll, _yaw = struct.unpack("<hhh", target[0].payload[:6])
    assert pitch10 == -450


def test_failsafe_auto_descends_after_link_loss():
    from ally_neo.flight import CH_MIN

    link = FakeLink()
    s = NeoSession(link=link)
    link.last_rx_at = time.monotonic() - 9.0
    chans, _gimbal = s._compute_controls()
    assert s._landing_active is True
    assert chans[2] == CH_MIN, "el failsafe debe bajar el throttle a CH_MIN"


def test_failsafe_not_armed_when_landed():
    link = FakeLink()
    logs: list[str] = []
    s = NeoSession(link=link, on_log=logs.append)
    s.osd = {"motor_on": False, "in_air": False, "height_m": 0.0}
    link.last_rx_at = time.monotonic() - 9.0
    s._compute_controls()
    assert s._landing_active is False
    assert not any("failsafe" in m for m in logs)


def test_battery_critical_triggers_auto_land():
    link = FakeLink()
    logs: list[str] = []
    s = NeoSession(link=link, on_log=logs.append)
    s.osd = {"motor_on": True, "in_air": True}  # solo en vuelo según el OSD (A3)
    s.batt = {"soc": 8}
    s._diagnostics(1.0)
    assert s._landing_active is True
    assert any("batería 8%" in m for m in logs)

    dry = NeoSession(link=FakeLink())
    dry.dry = True
    dry.batt = {"soc": 8}
    dry._diagnostics(1.0)
    assert dry._landing_active is False


def test_geofence_warns_and_optionally_descends():
    logs: list[str] = []
    s = NeoSession(link=FakeLink(), on_log=logs.append)
    s.osd = {"height_m": 75.0}
    s.geofence_alt_m = 60.0
    s._diagnostics(1.0)
    assert any("[geo] fuera de límite" in m for m in logs)

    s2 = NeoSession(link=FakeLink())
    s2.osd = {"height_m": 75.0}
    s2.geofence_alt_m = 60.0
    s2.geofence_land = True
    s2._diagnostics(1.0)
    assert s2._landing_active is True


def test_control_profile_mode_invert_and_expo():
    from ally_neo.sticks import GamepadReading

    pad = GamepadReading(lx=1.0, ly=0.0, rx=0.0, ry=0.0)
    s = pad_session(lambda: pad)
    chans, _ = s._compute_controls()
    assert chans[3] > 1024, "Modo 2: lx es yaw"

    s.control_mode = 1
    chans1, _ = s._compute_controls()
    assert chans1[0] > 1024, "Modo 1: lx pasa a roll"
    assert chans1[3] == 1024

    pad_up = GamepadReading(lx=0.0, ly=1.0, rx=0.0, ry=0.0)
    s2 = pad_session(lambda: pad_up)
    s2.invert = (True, False, False, False)
    chans2, _ = s2._compute_controls()
    assert chans2[2] < 1024, "throttle invertido debe ir hacia abajo"

    # Expo reduce la salida a la mitad de recorrido.
    pad_mid = GamepadReading(lx=0.5, ly=0.0, rx=0.0, ry=0.0)
    a = pad_session(lambda: pad_mid)
    b = pad_session(lambda: pad_mid)
    b.expo = 0.5
    ya, _ = a._compute_controls()
    yb, _ = b._compute_controls()
    assert yb[3] < ya[3]


def test_deadzone_setting_and_button_and_pad_logs():
    from ally_neo.sticks import XINPUT_Y, GamepadReading

    logs: list[str] = []
    pad = GamepadReading(lx=0.15, ly=0.0, rx=0.0, ry=0.0)
    s = NeoSession(link=FakeLink(), gamepad_provider=lambda: pad, on_log=logs.append)
    s._compute_controls()  # al aparecer, el mando pasa por la puerta de neutral
    assert any("[mando] conectado" in m for m in logs)
    s._awaiting_neutral = False
    chans, _ = s._compute_controls()
    assert chans[3] > 1024, "0.15 supera la zona muerta por defecto (8 %)"
    s.set_control_profile(deadzone=0.2)
    chans, _ = s._compute_controls()
    assert chans[3] == 1024, "con zona muerta 20 % el mismo deriva queda en neutro"

    pad = GamepadReading(lx=0.0, ly=0.0, rx=0.0, ry=0.0, buttons=XINPUT_Y)
    s.dry = True
    s._compute_controls()
    assert any("Y → despegar" in m for m in logs)


def test_flight_summary_logged_when_motors_stop():
    logs: list[str] = []
    s = NeoSession(link=FakeLink(), on_log=logs.append)
    s.batt = {"soc": 80, "voltage_mv": 7900}
    s._track_flight_time(True)
    s.osd = {"height_m": 12.5, "vgx": 3.0, "vgy": 4.0, "vgz": 0.0}
    s._update_flight_stats()
    s.batt = {"soc": 71, "voltage_mv": 7700}
    s._track_flight_time(False)
    s._motor_off_since -= 5.0  # simula 5 s con motores parados
    s._track_flight_time(False)
    summary = next(m for m in logs if "resumen vuelo #1" in m)
    assert "alt máx 12.5 m" in summary and "18.0 km/h" in summary and "80→71%" in summary


def test_stale_fc_ack_before_first_autofly_does_not_cancel_takeoff():
    link = FakeLink()
    session = ready_session(link)
    session.request_takeoff()
    session.fc_ack = (0x00, time.monotonic())  # ACK 0x03/0x2a de una orden anterior (p. ej. RTH)
    session._diagnostics(time.monotonic())
    assert _count(link.sent, 0x03, 0x2A, 0x01) == 1


def test_takeoff_with_full_window_retries_fast_and_logs_truthfully(monkeypatch):
    class FullLink(FakeLink):
        full = True

        def send(self, duml: bytes, critical: bool = False):
            if self.full:
                return None  # ventana llena: Link.send no envía
            return super().send(duml, critical)

    link = FullLink()
    logs: list[str] = []
    now = 100.0
    monkeypatch.setattr(time, "monotonic", lambda: now)
    session = ready_session(link)
    session.on_log = logs.append
    session.request_takeoff()
    session._diagnostics(now)
    assert not any("→ AUTO_FLY" in m for m in logs)  # no salió: no se anuncia
    link.full = False
    now += 0.06  # reintento a los 50 ms, no a los 0,6 s
    session._diagnostics(now)
    assert _count(link.sent, 0x03, 0x2A, 0x01) == 1
    assert any("→ AUTO_FLY" in m for m in logs)


def test_takeoff_that_never_left_says_so_at_deadline(monkeypatch):
    link = FakeLink()
    link.send = lambda duml, critical=False: None
    logs: list[str] = []
    now = 100.0
    monkeypatch.setattr(time, "monotonic", lambda: now)
    session = ready_session(link)
    session.on_log = logs.append
    session.request_takeoff()
    session._diagnostics(now)
    now += 5.0
    session._osd_at = now  # el FC no contesta, pero la telemetría sigue fresca
    session._diagnostics(now)
    assert any("no pudo salir" in m for m in logs)
    assert not any("FC sin respuesta" in m for m in logs)


def _landing_after(pad, mode: int, invert: tuple[bool, bool, bool, bool]) -> bool:
    s = pad_session(lambda: pad)
    s.control_mode = mode
    s.invert = invert
    s._landing_active = True
    s._landing_deadline = time.monotonic() + 15.0
    s._compute_controls()
    return s._landing_active


@pytest.mark.parametrize("mode", [1, 2])
@pytest.mark.parametrize("inv_thr", [False, True])
def test_landing_cancel_follows_effective_throttle(mode, inv_thr):
    """Solo «gas arriba» del piloto cancela el aterrizaje: en Modo 1 (gas en el
    stick derecho) y con el gas invertido; el pitch nunca lo cancela."""
    from ally_neo.sticks import GamepadReading

    up = -0.8 if inv_thr else 0.8
    inv = (inv_thr, False, False, False)
    thr, pitch = ("ry", "ly") if mode == 1 else ("ly", "ry")
    axes = {"lx": 0.0, "ly": 0.0, "rx": 0.0, "ry": 0.0}
    assert not _landing_after(GamepadReading(**{**axes, thr: up}), mode, inv), "gas arriba cancela"
    assert _landing_after(GamepadReading(**{**axes, thr: -up}), mode, inv), "gas abajo no cancela"
    assert _landing_after(GamepadReading(**{**axes, pitch: 0.8}), mode, inv), "el pitch no cancela"


def test_stay_awake_request_lives_on_the_session_thread(monkeypatch):
    """SetThreadExecutionState se cuenta por hilo: lo pide y lo suelta el hilo de
    sesión, que vive todo el vuelo, no el hilo efímero que llama a start()."""
    import threading
    from types import SimpleNamespace

    from ally_neo import loop as loop_mod

    calls: list[tuple[int, int]] = []

    def set_state(flags: int) -> int:
        calls.append((threading.get_ident(), flags))
        return 1

    k32 = SimpleNamespace(SetThreadExecutionState=set_state)
    monkeypatch.setattr(loop_mod, "ctypes", SimpleNamespace(windll=SimpleNamespace(kernel32=k32)))
    monkeypatch.setattr(loop_mod, "sys", SimpleNamespace(platform="win32"))
    link = FakeLink()
    link.open = lambda **_kw: False  # SYN sin respuesta: la sesión acaba enseguida
    s = NeoSession(link=link)
    s.start()
    th = s._thread
    th.join(2.0)
    s.stop()
    awake = loop_mod._ES_CONTINUOUS | loop_mod._ES_SYSTEM_REQUIRED | loop_mod._ES_DISPLAY_REQUIRED
    assert [f for _, f in calls] == [awake, loop_mod._ES_CONTINUOUS]
    assert {tid for tid, _ in calls} == {th.ident}


def test_gimbal_stop_is_retried_when_the_full_window_drops_it():
    """Soltar el gatillo justo con la ventana de envío llena: la parada del gimbal
    se descartaba y no se reintentaba, así que no salía nunca."""
    import threading

    from ally_neo.flight import CH_CENTER
    from ally_neo.sticks import GamepadReading

    class WindowLink(FakeLink):
        seq = drone_next = 0
        full = False

        def pump(self, _n: int = 0) -> int:
            return 0

        def send_ack(self, *_a, **_kw) -> bool:
            return True

        def keepalive(self) -> bool:
            return True

        def retransmit_if_stuck(self, *_a) -> None:
            pass

        def send(self, duml: bytes, critical: bool = False) -> int | None:
            if self.full and not critical:
                return None  # ventana llena: dropped_tx
            return super().send(duml, critical)

    def gimbal_values(sent: list[bytes]) -> list[int]:
        wrapped = [f for raw in sent for f in parse_frames(raw) if (f.cmd_set, f.cmd_id) == (0x51, 0x01)]
        return [
            int.from_bytes(g.payload[:2], "little")
            for f in wrapped
            for g in parse_frames(f.payload[:-22])
            if (g.cmd_set, g.cmd_id) == (0x04, 0x01)
        ]

    link = WindowLink()
    pad = [GamepadReading(0.0, 0.0, 0.0, 0.0, rt=1.0)]
    s = pad_session(lambda: pad[0], link=link)
    t = threading.Thread(target=s._live_loop, daemon=True)
    t.start()
    try:
        time.sleep(0.3)
        link.full = True
        pad[0] = GamepadReading(0.0, 0.0, 0.0, 0.0)
        time.sleep(0.2)
        link.full = False
        time.sleep(0.3)
    finally:
        s._stop_event.set()
        t.join(1.0)
    values = gimbal_values(link.sent)
    assert values and values[0] != CH_CENTER, "el gimbal llegó a moverse"
    assert values[-1] == CH_CENTER, "la parada debe salir al liberarse la ventana"


def test_duml_census_logs_each_new_command_once_and_summarises():
    from ally_neo.duml import encode
    from ally_neo.udp import T_STAT

    link = FakeLink()
    logs: list[str] = []
    s = NeoSession(link=link, on_log=logs.append)
    frame = encode(0x03, 0x02, 1, 0x00, 0x03, 0x99, b"\x01\x02\x03")
    datagram = bytes((0, 0, 0, 0, 1, 0, T_STAT, 0)) + frame
    for _ in range(3):
        s._on_packet(datagram)
    new = [m for m in logs if m.startswith("[duml] nuevo")]
    assert len(new) == 1 and "0x03/0x99" in new[0] and "010203" in new[0]
    assert "0x03/0x99×3" in s._duml_census()


def test_track_osd_logs_only_changes():
    logs: list[str] = []
    s = NeoSession(link=FakeLink(), on_log=logs.append)
    base = {
        "flyc_state_name": "Atti",
        "start_fail_reason": 0,
        "start_fail_text": "OK",
        "gohome_state": 0,
        "batt_req_land": False,
    }
    s._track_osd(base)
    s._track_osd(base)
    assert not logs  # primer OSD y repetidos: silencio
    s._track_osd(
        {
            **base,
            "flyc_state_name": "GPS_Atti",
            "start_fail_reason": 0x1D,
            "start_fail_text": "IMU",
            "batt_req_land": True,
        }
    )
    s._track_osd(
        {
            **base,
            "flyc_state_name": "GPS_Atti",
            "start_fail_reason": 0x1D,
            "start_fail_text": "IMU",
            "batt_req_land": True,
        }
    )
    text = "\n".join(logs)
    assert "[modo] Atti → GPS_Atti" in text and "fallo de arranque: IMU (0x1d)" in text
    assert "pide aterrizar" in text and len(logs) == 3


def test_gimbal_seek_drives_velocity_until_measured_pitch_arrives():
    from ally_neo.flight import gimbal_seek_speed

    assert gimbal_seek_speed(-90, 0) == -0.5  # lejos: velocidad máxima hacia abajo
    assert gimbal_seek_speed(10, 9) == 0.0  # dentro de ±1.5°: llegado
    assert gimbal_seek_speed(0, -3) == 0.12  # cerca: mínimo para que no se quede corto
    logs: list[str] = []
    s = NeoSession(link=FakeLink(), on_log=logs.append)
    s._gimbal_seek = (-90.0, 10.0, None, 0.0)
    s.gimbal = {"pitch": 0.0}
    assert s._gimbal_seek_step(1.0) == -1.0  # por 0.5 al enviar = -0.5
    s.gimbal = {"pitch": -89.0}
    assert s._gimbal_seek_step(2.0) == 0.0
    assert s._gimbal_seek is None and "alcanzado" in logs[-1]
    s._gimbal_seek = (-90.0, 10.0, None, 0.0)
    s.gimbal = {"pitch": 0.0}
    assert s._gimbal_seek_step(11.0) == 0.0  # pasado el límite: se rinde y lo dice
    assert "NO alcanzado" in logs[-1]


def test_control_ready_exposes_fresh_data_and_method():
    snap = ready_session().snapshot()
    assert snap.control_ready
    assert snap.method == "ble"
    assert 0.0 <= snap.osd_age_s < 0.2
    assert 4.9 <= snap.session_age_s <= 5.2


def test_control_ready_rejects_missing_authority_or_fresh_osd():
    missing = ready_session()
    missing.authority = None
    assert not missing.snapshot().control_ready
    missing_serial = ready_session()
    missing_serial.serial = None
    assert not missing_serial.snapshot().control_ready
    early = ready_session()
    early.stage = "init"
    assert not early.snapshot().control_ready
    missing = ready_session()
    missing.osd = None
    assert not missing.snapshot().control_ready
    stale = ready_session()
    stale._osd_at -= 4.1
    assert not stale.snapshot().control_ready


def test_takeoff_refusal_survives_the_loop_status_and_names_seguro():
    session = ready_session()
    session.dry = True
    assert session.request_takeoff() is False
    session.status_text = "Vídeo HEVC activo"  # el lazo lo reescribe en cada vuelta
    assert session.snapshot().takeoff_refusal == "SEGURO activo: quítalo para despegar"
    session.dry = False
    assert session.request_takeoff() is True
    assert session.snapshot().takeoff_refusal == ""


def test_takeoff_is_rejected_until_control_is_ready_and_feedback_is_honest():
    import threading

    from ally_neo.__main__ import AppController

    link = FakeLink()
    session = NeoSession(link=link)
    assert session.request_takeoff() is False
    session._diagnostics(time.monotonic())
    assert _count(link.sent, 0x03, 0x2A, 0x01) == 0

    ready = ready_session(link)
    accepted: list[str] = []
    ctrl = AppController.__new__(AppController)
    ctrl._lock = threading.RLock()
    ctrl._session = ready
    ctrl.feedback = accepted.append
    assert ctrl.takeoff() is True
    assert accepted == ["takeoff"]
    ready._diagnostics(time.monotonic())
    assert _count(link.sent, 0x03, 0x2A, 0x01) == 1


def test_takeoff_does_not_vibrate_when_rejected():
    import threading

    from ally_neo.__main__ import AppController

    ctrl = AppController.__new__(AppController)
    ctrl._lock = threading.RLock()
    ctrl._session = NeoSession(link=FakeLink())
    accepted: list[str] = []
    ctrl.feedback = accepted.append
    assert ctrl.takeoff() is False
    assert accepted == []


def test_pending_takeoff_stops_when_osd_becomes_stale():
    link = FakeLink()
    session = ready_session(link)
    assert session.request_takeoff() is True
    session._osd_at -= 5.0
    session._diagnostics(time.monotonic())
    assert session._takeoff_deadline == 0.0
    assert _count(link.sent, 0x03, 0x2A, 0x01) == 0


def test_resync_discards_stale_flight_data_and_control_readiness():
    class ResyncLink(FakeLink):
        session = 0x1234

        def pump(self, _budget: int = 0) -> int:
            return 0

        def resync(self):
            return True

    link = ResyncLink()
    session = ready_session(link)
    session.batt = {"soc": 55}
    session.gimbal = {"pitch": -10.0}
    session.home = {"homepoint_set": True, "lat": 42.0, "lon": 2.0}
    link.last_rx_at = time.monotonic() - 7.0
    assert session._maybe_resync(time.monotonic()) is True
    snap = session.snapshot()
    assert snap.osd is None and snap.batt is None
    assert snap.gimbal is None and snap.home is None and snap.authority is None
    assert not snap.control_ready
    assert session.serial == b"\x01" * 20


FIXTURES = Path(__file__).parent / "fixtures"


def _fixture(name: str) -> bytes:
    return bytes.fromhex((FIXTURES / name).read_text().strip())


class _ResyncLink(FakeLink):
    session = 0x1234

    def pump(self, _budget: int = 0) -> int:
        return 0

    def resync(self):
        return True


def test_real_beacon_and_osd_datagrams_make_control_ready():
    """Ruta real, sin ready_session ni authority a mano: solo datagramas capturados del Neo."""
    logs: list[str] = []
    session = NeoSession(link=FakeLink())
    session.on_log = logs.append
    session.stage = "live"
    session._on_packet(_fixture("osd_0x03_43.hex"))
    assert session.authority is None and not session.snapshot().control_ready
    session._on_packet(_fixture("beacon_0x51_13.hex"))
    assert session.authority == "granted"
    assert session.snapshot().control_ready
    assert "[wlm] baliza modos=040404" in logs and "[wlm] enlace granted" in logs


def test_frames_carrying_the_drone_serial_never_dump_it_to_the_log():
    """Túnel 0x51/0x01 y baliza 0x51/0x13 llevan el serial: ni entero ni a trozos en `[duml] nuevo`."""
    fake = b"FAKESERIAL0123456789"
    real = _fixture("beacon_0x51_13.hex")
    t = next(f for f in parse_frames(real, recurse_tunnel=False) if (f.cmd_set, f.cmd_id) == (0x51, 0x01))
    b = next(f for f in parse_frames(real) if (f.cmd_set, f.cmd_id) == (0x51, 0x13))
    inner = DumlPacket(
        b.sender, b.receiver, b.seq, b.cmd_type, 0x51, 0x13, b.payload[:4] + fake + b.payload[24:]
    ).encode()
    tunnel = DumlPacket(t.sender, t.receiver, t.seq, t.cmd_type, 0x51, 0x01, inner + t.payload[len(inner) :])
    logs: list[str] = []
    session = NeoSession(link=FakeLink())
    session.on_log = logs.append
    session._on_packet(real[:8] + tunnel.encode())
    assert session.serial == fake and session.authority == "granted"
    assert any("0x51/0x13" in line for line in logs) and any("0x51/0x01" in line for line in logs)
    chunks = [fake.hex()[i : i + 8] for i in range(0, 33, 2)]  # cualquier trozo de 4 B
    assert not [line for line in logs if any(c in line for c in chunks)]


def test_unknown_beacon_mode_drops_the_link_state():
    logs: list[str] = []
    session = ready_session()
    session.on_log = logs.append
    real = _fixture("beacon_0x51_13.hex")
    session._on_packet(real)
    b = next(f for f in parse_frames(real) if (f.cmd_set, f.cmd_id) == (0x51, 0x13))
    odd = DumlPacket(
        b.sender, b.receiver, b.seq, b.cmd_type, 0x51, 0x13, b.payload[:24] + b"\x05\x05\x05" + b.payload[27:]
    )
    session._on_packet(real[:8] + odd.encode())
    assert session.authority is None and not session.snapshot().control_ready
    assert "[wlm] baliza modos=050505" in logs


def test_resync_drops_the_link_state_until_the_next_real_beacon():
    link = _ResyncLink()
    session = ready_session(link)
    session.authority = None
    session._on_packet(_fixture("beacon_0x51_13.hex"))
    assert session.authority == "granted"
    link.last_rx_at = time.monotonic() - 7.0
    assert session._maybe_resync(time.monotonic()) is True
    assert session.authority is None
    session._on_packet(_fixture("beacon_0x51_13.hex"))
    assert session.authority == "granted"


@pytest.mark.parametrize("button", [0x2000, 0x0020])  # B / Vista
def test_safe_mode_neutralizes_gamepad_landing_buttons(button):
    from ally_neo.sticks import GamepadReading

    link = FakeLink()
    pad = GamepadReading(lx=0.0, ly=0.0, rx=0.0, ry=0.0, buttons=button)
    session = NeoSession(link=link, dry=True, gamepad_provider=lambda: pad)
    now = time.monotonic()
    chans, _gimbal = session._compute_controls()
    session._process_pending_actions(now)
    assert chans == (1024, 1024, 1024, 1024)
    assert _count(link.sent, 0x03, 0x2A, 0x1F) == 0
    assert _count(link.sent, 0x03, 0x2A, 0x1E) == 0


def test_safe_mode_rejects_every_direct_flight_action():
    link = FakeLink()
    session = NeoSession(link=link, dry=True)
    session.home = {"homepoint_set": True}
    session.request_takeoff()
    session.request_land()
    session.request_force_land()
    session.request_go_home()
    session._process_pending_actions(time.monotonic())
    session._diagnostics(time.monotonic())
    assert session._pending_actions == []
    assert not session.snapshot().landing_active
    assert _count(link.sent, 0x03, 0x2A, 0x01) == 0
    assert _count(link.sent, 0x03, 0x2A, 0x06) == 0
    assert _count(link.sent, 0x03, 0x2A, 0x1F) == 0
    assert _count(link.sent, 0x03, 0x2A, 0x1E) == 0


def test_armed_controls_require_a_quarter_second_of_neutral(monkeypatch):
    from ally_neo.sticks import GamepadReading

    now = 100.0
    monkeypatch.setattr(time, "monotonic", lambda: now)
    pad = [GamepadReading(lx=0.0, ly=1.0, rx=0.0, ry=0.0)]
    session = ready_session()
    session.gamepad_provider = lambda: pad[0]
    session.dry = True
    session.set_dry(False)
    assert session.snapshot().awaiting_neutral
    chans, gimbal = session._compute_controls()
    assert chans == (1024, 1024, 1024, 1024) and gimbal == 0.0

    pad[0] = GamepadReading(lx=0.0, ly=0.0, rx=0.0, ry=0.0)
    now += 0.10
    session._compute_controls()
    assert session.snapshot().awaiting_neutral
    now += 0.15
    session._compute_controls()
    assert session.snapshot().awaiting_neutral
    now += 0.10  # 0,250 s desde el primer paquete neutral
    session._compute_controls()
    assert not session.snapshot().awaiting_neutral

    pad[0] = GamepadReading(lx=0.0, ly=1.0, rx=0.0, ry=0.0)
    now += 0.01
    chans, _ = session._compute_controls()
    assert chans[2] > 1024


def test_pad_reconnecting_while_armed_requires_neutral_again(monkeypatch):
    from ally_neo.sticks import GamepadReading

    now = 100.0
    monkeypatch.setattr(time, "monotonic", lambda: now)
    pad = [GamepadReading(lx=0.0, ly=0.0, rx=0.0, ry=0.0)]
    session = ready_session()
    session.gamepad_provider = lambda: pad[0]
    session.dry = True
    session.set_dry(False)
    for _ in range(3):  # 0,26 s centrado abre la puerta
        session._compute_controls()
        now += 0.13
    assert not session.snapshot().awaiting_neutral

    pad[0] = None  # el mando se desconecta…
    session._compute_controls()
    pad[0] = GamepadReading(lx=0.0, ly=1.0, rx=0.0, ry=0.0)  # …y vuelve con el gas arriba
    now += 0.01
    chans, _ = session._compute_controls()
    assert session.snapshot().awaiting_neutral
    assert chans == (1024, 1024, 1024, 1024)


def test_seguro_removed_mid_tick_still_sends_neutral(monkeypatch):
    """M1: SEGURO quitado desde la UI entre la comprobación de la puerta y la salida."""
    from ally_neo.sticks import GamepadReading

    monkeypatch.setattr(time, "monotonic", lambda: 100.0)
    session = ready_session()
    session.gamepad_provider = lambda: GamepadReading(lx=0.0, ly=1.0, rx=0.0, ry=0.0, rt=1.0)
    session.dry = True  # en SEGURO la puerta no vigila: _awaiting_neutral es False

    class FlipOnFirstRead(dict):  # la primera lectura del OSD en el tick llega después de la puerta
        armed = True

        def get(self, key, default=None):
            if self.armed:
                self.armed = False
                session.set_dry(False)  # el hilo de la UI quita SEGURO justo aquí
            return super().get(key, default)

    session.osd = FlipOnFirstRead(session.osd)
    chans, gimbal = session._compute_controls()
    assert session.snapshot().awaiting_neutral
    assert chans == (1024, 1024, 1024, 1024) and gimbal == 0.0


def test_start_requires_neutral_before_enabling_an_armed_session():
    link = FakeLink()
    link.open = lambda **_kwargs: False
    session = NeoSession(link=link)
    session.start()
    session._thread.join(1.0)
    assert session.snapshot().awaiting_neutral
    session.stop()


def test_button_held_since_arm_does_not_fire_on_release(monkeypatch):
    from ally_neo.sticks import XINPUT_Y, GamepadReading

    now = 200.0
    monkeypatch.setattr(time, "monotonic", lambda: now)
    pad = [GamepadReading(lx=0.0, ly=0.0, rx=0.0, ry=0.0, buttons=XINPUT_Y)]
    session = ready_session()
    session.gamepad_provider = lambda: pad[0]
    session.dry = True
    session.set_dry(False)
    session._compute_controls()
    session._diagnostics(now)
    assert _count(session.link.sent, 0x03, 0x2A, 0x01) == 0

    pad[0] = GamepadReading(lx=0.0, ly=0.0, rx=0.0, ry=0.0, buttons=0)
    now += 0.25
    session._compute_controls()
    session._diagnostics(now)
    assert _count(session.link.sent, 0x03, 0x2A, 0x01) == 0
    now += 0.25
    session._compute_controls()
    session._diagnostics(now)
    assert _count(session.link.sent, 0x03, 0x2A, 0x01) == 0

    pad[0] = GamepadReading(lx=0.0, ly=0.0, rx=0.0, ry=0.0, buttons=XINPUT_Y)
    now += 0.1
    session._compute_controls()
    session._diagnostics(now)
    assert _count(session.link.sent, 0x03, 0x2A, 0x01) == 1
    session._compute_controls()  # mantener Y no repite el despegue
    assert session._takeoff_tries == 1


@pytest.mark.parametrize("mode", [1, 2])
def test_normal_and_sport_channel_limits(mode):
    from ally_neo.sticks import GamepadReading

    pad = GamepadReading(lx=1.0, ly=1.0, rx=1.0, ry=1.0)
    session = pad_session(lambda: pad)
    session.control_mode = mode
    chans, _ = session._compute_controls()
    assert chans == (1420, 1420, 1486, 1519)
    session.sport_mode = True
    chans, _ = session._compute_controls()
    assert chans == (1684, 1684, 1684, 1684)


@pytest.mark.parametrize(
    ("axis", "invert_index", "channel"),
    [("ly", 0, 2), ("lx", 1, 3), ("ry", 2, 1), ("rx", 3, 0)],
)
def test_each_axis_can_be_inverted_once(axis, invert_index, channel):
    from ally_neo.sticks import GamepadReading

    axes = {"lx": 0.0, "ly": 0.0, "rx": 0.0, "ry": 0.0, axis: 1.0}
    pad = GamepadReading(**axes)
    session = pad_session(lambda: pad)
    inverted = [False, False, False, False]
    inverted[invert_index] = True
    session.invert = tuple(inverted)
    chans, _ = session._compute_controls()
    assert chans[channel] < 1024
    assert all(chans[i] == 1024 for i in range(4) if i != channel)


# --- A3: auto-aterrizaje por batería y geocerca -------------------------------------------


def _airborne(session: NeoSession, soc: int | None = None, **osd) -> NeoSession:
    session.osd = {**(session.osd or {}), "motor_on": True, "in_air": True, "height_m": 5.0, **osd}
    if soc is not None:
        session.batt = {"soc": soc}
    return session


def _landed(session: NeoSession) -> None:
    session.osd = {**session.osd, "motor_on": False, "in_air": False, "height_m": 0.0}


def _cycles(session: NeoSession, n: int = 1) -> None:
    for _ in range(n):
        session._osd_at = time.monotonic()
        session._diagnostics(time.monotonic())


def _stick_throttle(session: NeoSession, thr: float):
    from ally_neo.sticks import GamepadReading

    pad = GamepadReading(lx=0.0, ly=thr, rx=0.0, ry=0.0, buttons=0)
    session.gamepad_provider = lambda: pad
    return session._compute_controls()


def _auto_land_logs(logs: list[str]) -> list[str]:
    return [line for line in logs if line.startswith("[seguridad] batería")]


def test_battery_auto_land_never_arms_with_the_motors_stopped():
    logs: list[str] = []
    session = ready_session()
    session.on_log = logs.append
    session.batt = {"soc": 10}
    _cycles(session, 3)
    assert not session._landing_active and _auto_land_logs(logs) == []


def test_battery_auto_land_arms_once_in_flight():
    logs: list[str] = []
    session = _airborne(ready_session(), soc=10)
    session.on_log = logs.append
    _cycles(session, 3)
    assert session._landing_active and len(_auto_land_logs(logs)) == 1


def test_pilot_cancel_of_the_battery_landing_is_not_rearmed_next_cycle():
    session = _airborne(ready_session(), soc=10)
    _cycles(session)
    assert session._landing_active
    _stick_throttle(session, 1.0)
    assert not session._landing_active
    _cycles(session, 3)
    assert not session._landing_active


def test_battery_landing_window_timeout_rearms_to_keep_descending():
    session = _airborne(ready_session(), soc=10)
    _cycles(session)
    session._landing_deadline = time.monotonic() - 0.1
    _stick_throttle(session, 0.0)
    assert not session._landing_active
    _cycles(session)
    assert session._landing_active


def test_landing_clears_the_pilot_cancel_and_the_next_flight_rearms():
    session = _airborne(ready_session(), soc=10)
    _cycles(session)
    _stick_throttle(session, 1.0)
    _landed(session)
    _cycles(session, 2)
    assert not session._landing_active
    _airborne(session)
    _cycles(session)
    assert session._landing_active


def test_pilot_cancel_expires_after_four_more_points_or_at_six_percent():
    session = _airborne(ready_session(), soc=12)
    _cycles(session)
    _stick_throttle(session, 1.0)
    session.batt = {"soc": 9}
    _cycles(session, 2)
    assert not session._landing_active
    session.batt = {"soc": 8}
    _cycles(session)
    assert session._landing_active

    low = _airborne(ready_session(), soc=7)
    _cycles(low)
    _stick_throttle(low, 1.0)
    _cycles(low)
    assert not low._landing_active
    low.batt = {"soc": 6}
    _cycles(low)
    assert low._landing_active


def test_takeoff_is_blocked_explicitly_on_low_battery():
    session = ready_session()
    session.batt = {"soc": 12}
    session._landing_active = False
    assert session.request_takeoff() is False
    assert "batería insuficiente" in session.status_text
    session.batt = {"soc": 13}
    assert session.request_takeoff() is True


def test_osd_gap_after_resync_in_flight_keeps_the_landing_and_the_pilot_cancel():
    session = _airborne(ready_session(), soc=10)
    _cycles(session)
    session.osd = None  # resync en vuelo: el OSD viejo se descarta
    _cycles(session, 3)
    assert session._landing_active
    assert _stick_throttle(session, 0.0)[0] == THROTTLE_MIN_STICKS

    cancelled = _airborne(ready_session(), soc=10)
    _cycles(cancelled)
    _stick_throttle(cancelled, 1.0)
    cancelled.osd = None
    _cycles(cancelled, 2)
    _airborne(cancelled)
    _cycles(cancelled, 2)
    assert not cancelled._landing_active  # OSD None no es «en tierra»: la cancelación sigue


def test_pilot_cancel_of_the_geofence_descent_holds_until_back_inside():
    session = _airborne(ready_session(), height_m=80.0)  # límite 60 m · descenso a > 72 m
    session.geofence_land = True
    _cycles(session)
    assert session._landing_active
    _stick_throttle(session, 1.0)
    _cycles(session, 3)
    assert not session._landing_active
    _airborne(session, height_m=50.0)
    _cycles(session)
    _airborne(session, height_m=80.0)
    _cycles(session)
    assert session._landing_active


def test_geofence_pilot_cancel_survives_an_osd_gap_after_resync():
    session = _airborne(ready_session(), height_m=80.0)  # límite 60 m · descenso a > 72 m
    session.geofence_land = True
    _cycles(session)
    _stick_throttle(session, 1.0)
    session.osd = None  # resync en vuelo: un hueco de OSD no es «de vuelta dentro»
    _cycles(session, 2)
    _airborne(session, height_m=80.0)
    _cycles(session)
    assert not session._landing_active


def test_geofence_distance_cancel_survives_the_home_point_coming_back_late():
    home = {"lat": 41.0, "lon": 2.0}
    session = _airborne(ready_session(), lat=41.00054, lon=2.0)  # ~60 m de home
    session.geofence_land = True
    session.geofence_dist_m = 30.0
    session.home = dict(home)
    _cycles(session)
    assert session._landing_active
    _stick_throttle(session, 1.0)
    session.osd, session.home = None, None  # resync: OSD y home se descartan
    _cycles(session)
    _airborne(session, lat=41.00054, lon=2.0)  # el OSD vuelve antes que el home
    _cycles(session)
    session.home = dict(home)
    _cycles(session)
    assert not session._landing_active


def test_cancelling_a_manual_landing_above_the_battery_threshold_keeps_the_auto_land():
    session = _airborne(ready_session(), soc=14)
    session.request_land()
    session._process_pending_actions(time.monotonic())
    _stick_throttle(session, 1.0)  # el piloto cancela su ATERRIZAR al 14 %
    assert not session._landing_active
    _airborne(session, soc=12)
    _cycles(session)
    assert session._landing_active  # el auto-aterrizaje por batería sigue en su umbral (12 %)


# --- A6: HUD veraz ---------------------------------------------------------------------------


def test_landing_window_end_with_motors_running_is_visible_and_sends_nothing_new():
    link = FakeLink()
    session = _airborne(ready_session(link))
    session.request_land()
    session._process_pending_actions(time.monotonic())
    session._landing_deadline = time.monotonic() - 0.1
    _stick_throttle(session, 0.0)
    assert not session._landing_active
    assert "motores en marcha" in session.status_text
    assert 0.0 <= session.snapshot().descent_timeout_age_s < 1.0
    assert _count(link.sent, 0x03, 0x2A, 0x1F) == 0  # no escala a FORCE_LANDING


def test_pilot_land_and_rth_requests_are_stamped_for_the_hud():
    session = ready_session()
    assert session.snapshot().pilot_descent_age_s is None
    session.request_land()
    assert 0.0 <= session.snapshot().pilot_descent_age_s < 1.0
    rth = ready_session()
    rth.home = {"homepoint_set": True}
    rth.request_go_home()
    assert 0.0 <= rth.snapshot().pilot_descent_age_s < 1.0


def test_rth_log_names_the_gohome_state_and_reports_the_fc_landing_reason():
    logs: list[str] = []
    session = ready_session()
    session.on_log = logs.append
    base = {"flyc_state_name": "GPS_Atti", "start_fail_reason": 0, "batt_req_land": False}
    session._track_osd({**base, "gohome_state": 0, "gohome_landing_reason": 0})
    session._track_osd({**base, "gohome_state": 4, "gohome_landing_reason": 0})
    session._track_osd({**base, "gohome_state": 4, "gohome_landing_reason": 5})
    assert any(line.startswith("[rth] gohome_state 0 → 4 (STANDBY → CRUISE") for line in logs)
    assert any(line.startswith("[rth] motivo del FC: 0x05") for line in logs)


# --- A8a: reloj y aviso de «sin vídeo» ---------------------------------------------------------


def test_session_start_logs_the_clock_resolution():
    logs: list[str] = []
    link = FakeLink()
    link.open = lambda **_kw: False
    session = NeoSession(link=link, on_log=logs.append)
    session.start()
    session._thread.join(1.0)
    session.stop()
    (line,) = [m for m in logs if m.startswith("[reloj] resolución=")]
    from ally_neo import _clock

    assert "monotonic" in line and " → " in line
    assert ("conmutado a perf_counter" in line) is _clock.SWITCHED
    assert line.count(" µs") == 2 and " ms" not in line  # QPC da 0,1 µs: en ms salía 0.000


def _no_video_session(logs: list[str]) -> NeoSession:
    session = ready_session()
    session.on_log = logs.append
    session.link.stat_len_max = 34
    session._session_t0 = time.monotonic() - 16.0
    return session


def _no_video_warnings(logs: list[str]) -> list[str]:
    return [m for m in logs if m.startswith("[warn] sin vídeo")]


def test_no_video_warning_after_15_s_of_short_stat_only_once():
    """Arranque en frío fallido (s01 10:35, s05 12:07): STAT de 34 B y ni un paquete de vídeo."""
    logs: list[str] = []
    session = _no_video_session(logs)
    session._diagnostics(time.monotonic())
    session._diagnostics(time.monotonic())
    assert len(_no_video_warnings(logs)) == 1
    assert "revisa emparejado BLE" in session.status_text


@pytest.mark.parametrize(
    "tweak",
    [
        lambda s: s.link.rx_types.__setitem__(2, 5),  # ya llega vídeo
        lambda s: setattr(s.link, "stat_len_max", 307),  # STAT largo: el dron está en marcha
        lambda s: setattr(s, "_session_t0", time.monotonic() - 10.0),  # arranque lento, aún pronto
    ],
)
def test_no_video_warning_stays_quiet_otherwise(tweak):
    logs: list[str] = []
    session = _no_video_session(logs)
    tweak(session)
    session._diagnostics(time.monotonic())
    assert _no_video_warnings(logs) == []


# --- A7: gimbal ------------------------------------------------------------------------------


def test_gimbal_seek_log_reports_start_pitch_and_duration():
    logs: list[str] = []
    session = ready_session()
    session.on_log = logs.append
    session.gimbal = {"pitch": 12.7}
    session.request_gimbal_abs(-90.0)
    t0 = time.monotonic()
    session._process_pending_actions(t0)
    session.gimbal = {"pitch": -89.6}
    assert session._gimbal_seek_step(t0 + 2.3) == 0.0
    assert any("alcanzado: medido -89.6° desde +12.7° en 2.3 s" in m for m in logs)


# --- A4: ATERRIZAR y FORZAR sin depender del gate de neutral ni de control_ready -------------


def test_land_is_queued_during_the_neutral_gate_and_descends_at_once():
    session = _airborne(ready_session())
    session._awaiting_neutral = True
    session.request_land()
    assert session._pending_actions == ["land"]
    session._process_pending_actions(time.monotonic())
    assert session._compute_controls()[0] == THROTTLE_MIN_STICKS


def test_link_failsafe_runs_while_the_neutral_gate_is_closed():
    link = FakeLink()
    session = _airborne(ready_session(link))
    session._awaiting_neutral = True
    link.last_rx_at = time.monotonic() - 9.0
    assert _stick_throttle(session, 1.0)[0] == THROTTLE_MIN_STICKS  # gas del piloto ignorado: gate cerrado
    assert session._landing_active


def test_safe_mode_on_the_ground_never_sends_min_throttle_even_if_a_landing_slipped_in():
    """Carrera: _process_pending_actions copió un «land» y la UI activó SEGURO antes de ejecutarlo."""
    from ally_neo.flight import NEUTRAL_STICKS

    session = ready_session()
    session.set_dry(True)
    session._landing_active = True
    session._landing_deadline = time.monotonic() + 15.0
    assert session._compute_controls()[0] == NEUTRAL_STICKS


def test_force_land_copied_before_safe_mode_is_not_sent_on_the_ground():
    link = FakeLink()
    session = ready_session(link)
    session.set_dry(True)
    session._pending_actions.append("force_land")  # copiada antes de set_dry(True)
    session._process_pending_actions(time.monotonic())
    assert not session._landing_active
    assert _count(link.sent, 0x03, 0x2A, 0x1F) == 0 and _count(link.sent, 0x03, 0x2A, 0x1E) == 0


def test_rth_copied_before_safe_mode_is_not_sent_even_in_the_air():
    """Carrera: _process_pending_actions copió un «go_home» y la UI activó SEGURO antes de ejecutarlo."""
    link = FakeLink()
    session = _airborne(ready_session(link))
    session.set_dry(True)
    session._pending_actions.append("go_home")  # copiada antes de set_dry(True)
    session._process_pending_actions(time.monotonic())
    assert _count(link.sent, 0x03, 0x2A, 0x06) == 0


def test_safe_mode_keeps_the_gimbal_speed_and_neutral_sticks():
    from ally_neo.flight import NEUTRAL_STICKS

    session = ready_session()
    session.set_dry(True)
    session.keyboard_axes_provider = lambda: (0.0, 0.0, 0.0, 0.0, 0.5)
    assert session._compute_controls() == (NEUTRAL_STICKS, 0.5)


def test_safe_mode_in_the_air_lets_land_and_force_land_through():
    link = FakeLink()
    session = _airborne(ready_session(link))
    session.set_dry(True)
    session.request_land()
    session._process_pending_actions(time.monotonic())
    assert session._landing_active
    assert _stick_throttle(session, 0.0)[0] == THROTTLE_MIN_STICKS
    session.request_force_land()
    session._process_pending_actions(time.monotonic())
    assert _count(link.sent, 0x03, 0x2A, 0x1F) == 1 and _count(link.sent, 0x03, 0x2A, 0x1E) == 1


def test_safe_mode_does_not_cancel_a_landing_with_the_motors_running():
    session = _airborne(ready_session())
    session.request_land()
    session._process_pending_actions(time.monotonic())
    session.set_dry(True)
    assert session._landing_active
    assert _stick_throttle(session, 0.0)[0] == THROTTLE_MIN_STICKS


def test_safe_mode_landing_ends_when_the_motors_stop():
    """Revisión final: con SEGURO y motores en marcha el aterrizaje sigue (opción b); al parar los
    motores termina, en vez de quedarse «ATERRIZANDO» con el dron en tierra."""
    from ally_neo.flight import NEUTRAL_STICKS

    session = _airborne(ready_session())
    session.request_land()
    session._process_pending_actions(time.monotonic())
    session.set_dry(True)
    assert _stick_throttle(session, 0.0)[0] == THROTTLE_MIN_STICKS
    _landed(session)
    assert _stick_throttle(session, 0.0)[0] == NEUTRAL_STICKS
    assert not session._landing_active


def test_safe_mode_landing_is_cancelled_by_throttle_up():
    """Lo que promete el diálogo «¿ASEGURAR EN VUELO?»: el aterrizaje sigue y el gas lo cancela."""
    from ally_neo.flight import NEUTRAL_STICKS

    session = _airborne(ready_session())
    session.request_land()
    session._process_pending_actions(time.monotonic())
    session.set_dry(True)
    assert _stick_throttle(session, 1.0)[0] == NEUTRAL_STICKS
    assert not session._landing_active


def test_safe_mode_in_the_air_still_ignores_the_pilot_sticks():
    from ally_neo.flight import NEUTRAL_STICKS

    session = _airborne(ready_session())
    session.set_dry(True)
    assert _stick_throttle(session, 1.0)[0] == NEUTRAL_STICKS
    assert not session._landing_active


# --- A9: reloj fino en Windows ---------------------------------------------------------------


@pytest.mark.parametrize(
    ("platform", "resolution", "switched"),
    [("win32", 0.015625, True), ("win32", 0.001, False), ("darwin", 0.015625, False)],
)
def test_clock_switches_to_perf_counter_only_on_a_coarse_windows_clock(platform, resolution, switched):
    from types import SimpleNamespace

    from ally_neo import _clock

    fake = SimpleNamespace(monotonic=object(), perf_counter=object())
    original = fake.monotonic
    assert _clock.switch(platform, lambda _name: SimpleNamespace(resolution=resolution), fake) is switched
    assert fake.monotonic is (fake.perf_counter if switched else original)


@pytest.mark.skipif(not sys.platform.startswith("win"), reason="el reloj de 15,6 ms es de Windows")
def test_monotonic_ticks_finer_than_two_ms_on_windows():
    import ally_neo  # noqa: F401  (al importarse conmuta el reloj)

    t0 = t1 = time.monotonic()
    while t1 == t0:
        t1 = time.monotonic()
    assert t1 - t0 < 0.002


# --- A11: latch de vuelo ---------------------------------------------------------------------


def _osd_datagram(*, flying: bool) -> bytes:
    """El OSD real del fixture (en tierra) con motor_on/in_air puestos o quitados (byte 32, bits 3 y 2)."""
    real = _fixture("osd_0x03_43.hex")
    o = next(f for f in parse_frames(real) if (f.cmd_set, f.cmd_id) == (0x03, 0x43))
    p = bytearray(o.payload)
    p[32] = p[32] | 0x0C if flying else p[32] & ~0x0C
    old = o.encode()
    new = DumlPacket(o.sender, o.receiver, o.seq, o.cmd_type, 0x03, 0x43, bytes(p)).encode()
    assert real.count(old) == 1 and len(new) == len(old)
    return real.replace(old, new)


def test_flight_latch_survives_a_resync_and_is_in_the_snapshot():
    session = ready_session()
    session._on_packet(_osd_datagram(flying=False))
    assert not session.snapshot().flew_this_session
    session._on_packet(_osd_datagram(flying=True))
    assert session.osd["motor_on"]
    session.osd = None  # resync: el OSD viejo se descarta, el latch no
    assert session.snapshot().flew_this_session


# --- A12: mando que reaparece y culpable del gate de neutral -------------------------------


def test_gamepad_reappearing_with_a_held_button_is_not_an_edge():
    from ally_neo.sticks import XINPUT_BACK, GamepadReading

    session = _airborne(ready_session())
    reads = iter([None, GamepadReading(lx=0.0, ly=0.0, rx=0.0, ry=0.0, buttons=XINPUT_BACK)])
    session.gamepad_provider = lambda: next(reads)
    session._compute_controls()  # el XInput desaparece
    session._compute_controls()  # y vuelve con Vista (ATERRIZAR YA) ya pulsado
    assert session._pending_actions == []


def test_gamepad_reappearing_in_seguro_with_a_held_button_is_not_an_edge():
    from ally_neo.sticks import XINPUT_BACK, XINPUT_START, GamepadReading

    session = _airborne(ready_session())
    session.set_dry(True)  # en SEGURO la puerta no se cierra: solo el flanco protege
    held = GamepadReading(lx=0.0, ly=0.0, rx=0.0, ry=0.0, buttons=XINPUT_BACK | XINPUT_START)
    reads = iter([None, held])
    session.gamepad_provider = lambda: next(reads)
    session._compute_controls()  # el XInput desaparece
    session._compute_controls()  # y vuelve con Vista (ATERRIZAR YA) y Menú (sport) ya pulsados
    assert session._pending_actions == []
    assert not session.sport_mode


def test_session_start_in_seguro_with_a_held_button_is_not_an_edge():
    from ally_neo.sticks import XINPUT_BACK, XINPUT_START, GamepadReading

    session = _airborne(ready_session())
    session.set_dry(True)
    session._pad_connected = False  # sesión recién arrancada: el mando aún no se ha visto
    held = GamepadReading(lx=0.0, ly=0.0, rx=0.0, ry=0.0, buttons=XINPUT_BACK | XINPUT_START)
    session.gamepad_provider = lambda: held
    session._compute_controls()
    assert session._pending_actions == []
    assert not session.sport_mode


def test_switching_to_another_xinput_slot_while_armed_requires_neutral_again():
    from ally_neo.flight import NEUTRAL_STICKS
    from ally_neo.sticks import XINPUT_Y, GamepadReading

    session = ready_session()  # armada, con el mando de la ranura 0 ya pasado por la puerta
    session._pad_slot = 0
    reads = iter(
        [
            GamepadReading(lx=0.0, ly=0.0, rx=0.0, ry=0.0, slot=0),
            # La ranura 0 cae y el mismo sondeo devuelve otro mando (p. ej. uno virtual de Steam)
            GamepadReading(lx=0.0, ly=0.0, rx=0.0, ry=0.8, buttons=XINPUT_Y, slot=1),
        ]
    )
    session.gamepad_provider = lambda: next(reads)
    session._compute_controls()
    sticks, _gimbal = session._compute_controls()
    assert sticks == NEUTRAL_STICKS
    assert session._pending_actions == []


def test_neutral_gate_names_the_first_culprit():
    from ally_neo.sticks import XINPUT_B, GamepadReading

    session = ready_session()
    session._awaiting_neutral = True
    for pad, culprit in [
        (GamepadReading(lx=0.0, ly=0.0, rx=0.0, ry=0.0, buttons=XINPUT_B), "suelta B"),
        (GamepadReading(lx=0.0, ly=0.0, rx=0.0, ry=0.8, buttons=0), "centra el stick derecho"),
        (GamepadReading(lx=0.0, ly=0.0, rx=0.0, ry=0.0, buttons=0), ""),
    ]:
        session.gamepad_provider = lambda pad=pad: pad
        session._compute_controls()
        assert session.snapshot().neutral_culprit == culprit


def test_safe_mode_has_no_neutral_culprit_and_sends_neutral_sticks():
    from ally_neo.flight import NEUTRAL_STICKS
    from ally_neo.sticks import XINPUT_B, GamepadReading

    session = ready_session()
    session.set_dry(True)
    pad = GamepadReading(lx=0.9, ly=0.9, rx=0.0, ry=0.0, buttons=XINPUT_B)
    session.gamepad_provider = lambda: pad
    assert session._compute_controls()[0] == NEUTRAL_STICKS
    assert session.snapshot().neutral_culprit == ""


def test_heartbeat_reports_recording_drops_only_when_there_are_some():
    logs: list[str] = []
    session = ready_session()
    session.on_log = logs.append
    for drops, expected in [(0, False), (3, True)]:
        session.video_worker.rec_drops = drops
        session._next_hb = 0.0
        session._diagnostics(time.monotonic())
        (hb,) = [m for m in logs if m.startswith("[hb]")][-1:]
        assert ("recdrop=3" in hb) is expected


def test_session_reports_a_recording_that_could_not_open(tmp_path):
    logs: list[str] = []
    session = ready_session()
    session.on_log = logs.append
    session.video_worker.start()
    try:
        blocker = tmp_path / "no-es-carpeta"
        blocker.write_text("x")
        assert session.set_record_path(blocker / "vuelo.hevc") is False
        assert any(m.startswith("[error] grabación no iniciada") for m in logs)
    finally:
        session.video_worker.stop()


def test_position_frames_never_reach_the_log_with_coordinates():
    """OSD 0x03/0x43 y home point 0x03/0x44 llevan lat/lon: ni en `[duml] nuevo` ni en `[tel] home point`."""
    import math
    import struct

    from ally_neo.duml import encode
    from ally_neo.udp import T_STAT

    coords = struct.pack("<dd", math.radians(2.654321), math.radians(41.123456))
    logs: list[str] = []
    s = NeoSession(link=FakeLink(), on_log=logs.append)
    header = bytes((0, 0, 0, 0, 1, 0, T_STAT, 0))
    home = coords + struct.pack("<fHH", 12.0, 0x01, 30)
    s._on_packet(header + encode(0x03, 0x02, 1, 0x00, 0x03, 0x44, home))
    s._on_packet(header + encode(0x03, 0x02, 2, 0x00, 0x03, 0x43, coords + bytes(40)))
    assert s.home is not None and round(s.home["lat"], 4) == 41.1235
    assert any("0x03/0x44" in m for m in logs) and any("home point" in m for m in logs)
    text = "\n".join(logs)
    assert "41.12" not in text and "2.65" not in text
    assert not [c for c in (coords.hex()[i : i + 8] for i in range(0, 25, 2)) if c in text]


# --- A13: ATERRIZAR YA desde Vista (Back) exige mantener 1 s ----------------------------


class _FakeClock:
    def __init__(self, start: float = 100.0) -> None:
        self.t = start

    def __call__(self) -> float:
        return self.t

    def tick(self, dt: float) -> None:
        self.t += dt


def _back_session():
    from ally_neo.sticks import XINPUT_BACK, GamepadReading

    session = _airborne(ready_session())
    clock = _FakeClock()
    session._clock = clock
    pad = GamepadReading(lx=0.0, ly=0.0, rx=0.0, ry=0.0, buttons=XINPUT_BACK)
    session.gamepad_provider = lambda: pad
    return session, clock


def _back_ticks(session, clock, seconds: float, step: float = 0.1) -> None:
    session._compute_controls()
    elapsed = 0.0
    while elapsed + 1e-9 < seconds:
        clock.tick(step)
        session._compute_controls()
        elapsed += step


def test_back_does_not_fire_on_the_press_edge():
    session, _clock = _back_session()
    session._compute_controls()
    assert "force_land" not in session._pending_actions


def test_back_below_one_second_never_force_lands():
    session, clock = _back_session()
    _back_ticks(session, clock, 0.9)
    assert "force_land" not in session._pending_actions
    assert session.snapshot().back_hold > 0.8


def test_back_held_one_second_sends_exactly_one_force_land():
    session, clock = _back_session()
    _back_ticks(session, clock, 3.0)
    assert session._pending_actions.count("force_land") == 1


def test_back_released_at_0_9_s_cancels_and_progress_resets():
    from ally_neo.sticks import GamepadReading

    session, clock = _back_session()
    _back_ticks(session, clock, 0.9)
    released = GamepadReading(lx=0.0, ly=0.0, rx=0.0, ry=0.0, buttons=0)
    session.gamepad_provider = lambda: released
    session._compute_controls()
    assert session.snapshot().back_hold == 0.0
    assert "force_land" not in session._pending_actions


def test_back_progress_is_published_in_the_snapshot():
    session, clock = _back_session()
    _back_ticks(session, clock, 0.5)
    assert abs(session.snapshot().back_hold - 0.5) < 0.05


def test_pad_lost_mid_hold_cancels():
    session, clock = _back_session()
    _back_ticks(session, clock, 0.5)
    session.gamepad_provider = lambda: None
    session._compute_controls()
    assert session.snapshot().back_hold == 0.0
    from ally_neo.sticks import XINPUT_BACK, GamepadReading

    pad = GamepadReading(lx=0.0, ly=0.0, rx=0.0, ry=0.0, buttons=XINPUT_BACK)
    session.gamepad_provider = lambda: pad
    _back_ticks(session, clock, 1.2)
    assert "force_land" not in session._pending_actions  # puerta cerrada con Back pulsado


def test_back_held_while_neutral_gate_closed_does_not_fire():
    session, clock = _back_session()
    session._awaiting_neutral = True
    _back_ticks(session, clock, 1.2)
    assert "force_land" not in session._pending_actions
    assert session.snapshot().back_hold == 0.0


def test_back_in_seguro_on_ground_is_still_rejected():
    session, clock = _back_session()
    _landed(session)
    session.set_dry(True)
    _back_ticks(session, clock, 1.2)
    assert "force_land" not in session._pending_actions
    assert session.status_text.startswith("Forzar aterrizaje bloqueado")


def test_clock_jump_with_back_held_between_samples_does_not_fire():
    session, clock = _back_session()
    session._compute_controls()
    clock.tick(1.5)  # parón del bucle: no son muestras consecutivas
    session._compute_controls()
    assert "force_land" not in session._pending_actions
    assert session.snapshot().back_hold == 0.0


def test_back_hold_exception_keeps_stick_output():
    session, _clock = _back_session()

    def boom() -> float:
        raise RuntimeError("reloj roto")

    session._clock = boom
    channels, _gimbal = session._compute_controls()
    assert len(channels) == 4
    assert session._stick_fails == 0
    assert "force_land" not in session._pending_actions


def test_force_land_is_not_duplicated_in_pending_actions():
    session = _airborne(ready_session())
    session.request_force_land()
    session.request_force_land()
    assert session._pending_actions.count("force_land") == 1


# --- A14: cola del D-pad --------------------------------------------------------------


def _dpad_session():
    from ally_neo.sticks import GamepadReading

    session = _airborne(ready_session())
    pad = [GamepadReading(lx=0.0, ly=0.0, rx=0.0, ry=0.0, buttons=0)]
    session.gamepad_provider = lambda: pad[0]
    return session, pad


def _dpad_buttons(session, pad, buttons: int) -> None:
    from ally_neo.sticks import GamepadReading

    pad[0] = GamepadReading(lx=0.0, ly=0.0, rx=0.0, ry=0.0, buttons=buttons)
    session._compute_controls()


def test_dpad_edges_are_queued_once_per_press():
    from ally_neo.sticks import XINPUT_DPAD_LEFT, XINPUT_DPAD_UP

    session, pad = _dpad_session()
    _dpad_buttons(session, pad, XINPUT_DPAD_UP)
    session._compute_controls()  # mantener no repite el flanco
    _dpad_buttons(session, pad, 0)
    _dpad_buttons(session, pad, XINPUT_DPAD_LEFT)
    assert session.drain_dpad() == ["up"]
    assert session.drain_dpad() == ["left"]


def test_dpad_ignored_while_neutral_gate_closed():
    from ally_neo.sticks import XINPUT_DPAD_UP

    session, pad = _dpad_session()
    session._awaiting_neutral = True
    _dpad_buttons(session, pad, XINPUT_DPAD_UP)
    session._compute_controls()
    assert session.drain_dpad() == []
    assert session._awaiting_neutral is True


def test_dpad_one_event_per_tick():
    from ally_neo.sticks import XINPUT_DPAD_LEFT, XINPUT_DPAD_UP

    session, pad = _dpad_session()
    _dpad_buttons(session, pad, XINPUT_DPAD_UP | XINPUT_DPAD_LEFT)
    assert session.drain_dpad() == ["up"]
    assert session.drain_dpad() == ["left"]


def test_dpad_queue_is_bounded():
    from ally_neo.sticks import XINPUT_DPAD_UP

    session, pad = _dpad_session()
    for _ in range(200):
        _dpad_buttons(session, pad, XINPUT_DPAD_UP)
        _dpad_buttons(session, pad, 0)
    assert session.dpad_events.qsize() == 64
    assert session.drain_dpad() == ["up"]


def test_stale_dpad_events_are_dropped():
    session, _pad = _dpad_session()
    session.dpad_events.put_nowait((time.monotonic() - 0.6, "up"))
    assert session.drain_dpad() == []


def test_dpad_queue_is_cleared_when_neutral_rearms():
    session, _pad = _dpad_session()
    session.dpad_events.put_nowait((time.monotonic(), "up"))
    session._arm_after_neutral()
    assert session.drain_dpad() == []


def test_dpad_does_not_change_controls_or_pending_actions():
    from ally_neo.sticks import XINPUT_DPAD_UP

    session, pad = _dpad_session()
    _dpad_buttons(session, pad, XINPUT_DPAD_UP)
    assert session._pending_actions == []
    channels, _gimbal = session._compute_controls()
    assert channels == (1024, 1024, 1024, 1024)


def test_dpad_queue_failure_does_not_neutralize_sticks(monkeypatch):
    import queue

    from ally_neo.sticks import XINPUT_DPAD_UP

    session, pad = _dpad_session()

    def full(*_args):
        raise queue.Full

    def empty(*_args):
        raise queue.Empty

    monkeypatch.setattr(session.dpad_events, "put_nowait", full)
    monkeypatch.setattr(session.dpad_events, "get_nowait", empty)
    _dpad_buttons(session, pad, XINPUT_DPAD_UP)
    assert session._stick_fails == 0
    channels, _gimbal = session._compute_controls()
    assert len(channels) == 4


def test_a_gamepad_read_that_raises_is_logged_once_and_sends_neutral():
    """Un fallo de XInput se veía igual que «mando desconectado»: ahora deja la causa en el registro."""
    from ally_neo.flight import NEUTRAL_STICKS

    def broken():
        raise OSError("xinput roto")

    logs: list[str] = []
    s = NeoSession(link=FakeLink(), on_log=logs.append, gamepad_provider=broken, dry=True)
    for _ in range(3):
        chans, _gimbal = s._compute_controls()
    assert chans == NEUTRAL_STICKS
    hits = [m for m in logs if "no se puede leer el mando" in m]
    assert len(hits) == 1 and "xinput roto" in hits[0]


def test_duml_dump_never_prints_a_serial_from_an_unlisted_frame():
    # 2026-12-06: 0x51/0x34 no estaba en la lista y dejó el serial en ally-neo.log.
    from ally_neo.loop import duml_dump

    serial = b"1581F00XX000A00000ZZ"
    payload = b"\x01\x00\x00\x00\x1a\x00" + serial + b"\x00\x00\x00\x01\x00"
    hidden = "lleva el serial, no se vuelca"
    assert duml_dump(0x51, 0x34, payload, None) == hidden  # todo el set 0x51 (WLM) va tapado
    assert duml_dump(0x00, 0x99, payload, None) == hidden  # texto largo tipo serial, sin conocerlo aún
    assert (
        duml_dump(0x00, 0x99, b"\x00" + bytes(range(20)), bytes(range(20))) == hidden
    )  # el serial en binario
    assert duml_dump(0x03, 0x43, bytes(84), None) == "lleva la posición, no se vuelca"
    assert duml_dump(0x00, 0x82, b"WA521" + bytes(59), None) == (b"WA521" + bytes(27)).hex()


def _drone_5101(inner: bytes, peer_hash: int, dest_hash: int = 0xFFFFFFFF) -> bytes:
    import struct

    tail = struct.pack("<IBIIBB7x", peer_hash & 0xFFFFFFFF, 2, 1, dest_hash & 0xFFFFFFFF, 1, 0xA2)
    return DumlPacket(0x27, 0xEE, 1, 0x00, 0x51, 0x01, inner + tail).encode()


def _drone_beacon(peer_id: bytes, peer_hash: int, modes: bytes, flags: int = 0x04) -> bytes:
    payload = bytearray(55)
    payload[0] = 5
    payload[1:24] = peer_id
    payload[24:27] = modes
    payload[49:51] = b"\xd6\x89"
    payload[51] = flags
    payload[52:54] = b"\x02\x01" if modes != b"\x01\x01\x01" else b"\x00\x00"
    inner = DumlPacket(0xE9, 0xEE, 1, 0x00, 0x51, 0x13, bytes(payload)).encode()
    return b"\x89\x80\x01\x00\x00\x00\x01\x09" + _drone_5101(inner, peer_hash)


def test_cold_start_bilateral_wlm_switch_and_0794_bootstrap():
    """Arranque en frío sin iPhone (modos=010101): responde a 0x07/0x94 (24B+31B),
    0x51/0x1C, 0x51/0x41 y completa la conmutación bilateral 0x51/02→08→06 con peer_hash."""
    import struct

    from ally_neo.flight import COMMITTED_WLM_MODES, DEFAULT_WLM_HASH, OWN_WLM_DEVICE_ID, wlm_serial_hash

    serial = b"1581F7F8248001234567"
    peer_id = b"\x00\x00\x1a" + serial
    peer_hash = wlm_serial_hash(serial)

    link = FakeLink()
    logs: list[str] = []
    s = NeoSession(link=link, on_log=logs.append, dry=True)

    # 1) Antes de la baliza no se sabe si el dron está en frío: no sale nada nuevo
    s._send_presence()
    s._step_wlm(1.0)
    assert link.sent == [] and not s._cold

    # 2) El dron envía 0x07/0x94 + baliza fría 010101 + ModeFollowRequest 0x51/0x1C
    push_94 = DumlPacket(0x07, 0x02, 7, 0x00, 0x07, 0x94, b"\x01\x00\x00\x02" + bytes(27)).encode()
    s._on_packet(b"\x89\x80\x01\x00\x00\x00\x01\x09" + push_94)
    s._on_packet(_drone_beacon(peer_id, peer_hash, b"\x01\x01\x01"))
    assert s.authority == "denied" and s._peer_hash == peer_hash and s._peer_id == peer_id
    assert s._cold and any("arranque en frío" in line for line in logs)
    s._send_presence()
    assert s._presences_sent == 1

    follow_pl = b"\x01\x00\x00" + struct.pack("<I", peer_hash) + b"\x01\x01\x01\x01\x00\x00" + bytes(6)
    follow_in = DumlPacket(0xE9, 0xEE, 0x9050, 0x40, 0x51, 0x1C, follow_pl).encode()
    s._on_packet(b"\x89\x80\x01\x00\x00\x00\x01\x09" + _drone_5101(follow_in, peer_hash))

    link.sent.clear()
    s._step_wlm(10.0)

    # Verifica que salieron: 0x07/0x93 (24B a 0x07 y 31B a 0x1B), 0x51/0x1C C0, 0x51/0x41 y
    # 0x51/0x02(dest=peer_hash)
    sent_frames = [(raw, list(parse_frames(raw))) for raw in link.sent]
    assert any(
        (f.receiver, f.cmd_set, f.cmd_id, len(f.payload)) == (0x07, 0x07, 0x93, 24)
        for _, fs in sent_frames
        for f in fs
    )
    assert any(
        (f.receiver, f.cmd_set, f.cmd_id, len(f.payload)) == (0x1B, 0x07, 0x93, 31)
        for _, fs in sent_frames
        for f in fs
    )
    assert any(
        (f.cmd_set, f.cmd_id, f.cmd_type, f.seq) == (0x51, 0x1C, 0xC0, 0x9050)
        for _, fs in sent_frames
        for f in fs
    )
    assert any((f.cmd_set, f.cmd_id) == (0x51, 0x41) for _, fs in sent_frames for f in fs)
    trig_outer = next(
        DumlPacket.decode(raw)
        for raw, fs in sent_frames
        if any((f.cmd_set, f.cmd_id) == (0x51, 0x02) for f in fs)
    )
    assert struct.unpack_from("<I", trig_outer.payload, len(trig_outer.payload) - 13)[0] == peer_hash

    # 3) El dron responde 0x51/0x08 (seq=0x9123) → Cometa responde ACK 0x08 (seq=0x9123) + 0x06 completion
    link.sent.clear()
    prep_in = DumlPacket(
        0xE9, 0xEE, 0x9123, 0x40, 0x51, 0x08, peer_id + OWN_WLM_DEVICE_ID + b"\x05\x04\x04"
    ).encode()
    s._on_packet(b"\x89\x80\x01\x00\x00\x00\x01\x09" + _drone_5101(prep_in, peer_hash, DEFAULT_WLM_HASH))
    s._step_wlm(10.1)

    sent_step2 = [(DumlPacket.decode(raw), list(parse_frames(raw))) for raw in link.sent]
    ack08_outer, ack08_fs = next((o, fs) for o, fs in sent_step2 if any(f.cmd_id == 0x08 for f in fs))
    comp06_outer, comp06_fs = next((o, fs) for o, fs in sent_step2 if any(f.cmd_id == 0x06 for f in fs))
    ack08 = next(f for f in ack08_fs if f.cmd_id == 0x08)
    comp06 = next(f for f in comp06_fs if f.cmd_id == 0x06)
    assert (ack08.cmd_type, ack08.seq, ack08.payload) == (0xC0, 0x9123, peer_id + b"\x00")
    assert struct.unpack_from("<I", ack08_outer.payload, len(ack08_outer.payload) - 13)[0] == peer_hash
    assert (comp06.cmd_type, comp06.payload) == (0x40, OWN_WLM_DEVICE_ID + peer_id + bytes(5))
    assert struct.unpack_from("<I", comp06_outer.payload, len(comp06_outer.payload) - 13)[0] == peer_hash

    # 4) El dron envía ACK de nuestro 0x06 + su propio 0x06 (seq=0x9234) → Cometa envía ACK 0x06
    # (seq=0x9234) y comitea
    link.sent.clear()
    ack_own = DumlPacket(0xE9, 0xEE, comp06.seq, 0x80, 0x51, 0x06, OWN_WLM_DEVICE_ID + b"\x00").encode()
    peer_comp = DumlPacket(
        0xE9, 0xEE, 0x9234, 0x40, 0x51, 0x06, peer_id + OWN_WLM_DEVICE_ID + bytes(5)
    ).encode()
    s._on_packet(b"\x89\x80\x01\x00\x00\x00\x01\x09" + _drone_5101(ack_own, peer_hash, DEFAULT_WLM_HASH))
    s._on_packet(b"\x89\x80\x01\x00\x00\x00\x01\x09" + _drone_5101(peer_comp, peer_hash, DEFAULT_WLM_HASH))
    s._on_packet(_drone_beacon(peer_id, peer_hash, b"\x04\x04\x04"))
    s._step_wlm(10.2)

    assert s._switch_committed and s.authority == "granted"
    assert s._wlm_modes == COMMITTED_WLM_MODES
    sent_step3 = [(DumlPacket.decode(raw), list(parse_frames(raw))) for raw in link.sent]
    res_outer, res_fs = next(
        (o, fs) for o, fs in sent_step3 if any((f.cmd_id, f.cmd_type) == (0x06, 0xC0) for f in fs)
    )
    res_ack = next(f for f in res_fs if (f.cmd_id, f.cmd_type) == (0x06, 0xC0))
    assert (res_ack.seq, res_ack.payload) == (0x9234, peer_id + b"\x00")
    assert struct.unpack_from("<I", res_outer.payload, len(res_outer.payload) - 13)[0] == peer_hash
    # Reenvía CAM_B5 tras pasar de 010101 -> 040404
    assert any((f.cmd_set, f.cmd_id) == (0x02, 0xB5) for _, fs in sent_step3 for f in fs)
    assert any("conmutación Wi-Fi completada" in m for m in logs)


def test_link_already_on_wifi_keeps_the_captured_frames_and_skips_the_cold_negotiation():
    """Con el dron ya en Wi-Fi (040404) nada de lo nuevo sale: es el camino probado en vuelo de la 1.7.1."""
    import struct

    from ally_neo.flight import sub13_frame, wlm_serial_hash

    serial = b"1581F7F8248001234567"
    peer_id = b"\x00\x00\x1a" + serial
    peer_hash = wlm_serial_hash(serial)
    link = FakeLink()
    s = NeoSession(link=link, on_log=lambda _m: None, dry=True)

    push_94 = DumlPacket(0x07, 0x02, 7, 0x00, 0x07, 0x94, b"\x01\x00\x00\x02" + bytes(27)).encode()
    s._on_packet(b"\x89\x80\x01\x00\x00\x00\x01\x09" + push_94)
    s._on_packet(_drone_beacon(peer_id, peer_hash, b"\x04\x04\x04"))
    follow_pl = b"\x01\x00\x00" + struct.pack("<I", peer_hash) + b"\x01\x01\x01\x01\x00\x00" + bytes(6)
    follow_in = DumlPacket(0xE9, 0xEE, 0x9050, 0x40, 0x51, 0x1C, follow_pl).encode()
    s._on_packet(b"\x89\x80\x01\x00\x00\x00\x01\x09" + _drone_5101(follow_in, peer_hash))
    assert s.authority == "granted" and not s._cold

    link.sent.clear()
    s._step_wlm(10.0)
    assert link.sent == []
    s._send_presence()
    inner = [f for f in parse_frames(link.sent[0]) if f.cmd_id == 0x13]
    assert inner and inner[0].payload == DumlPacket.decode(sub13_frame(3)).payload


def test_cold_start_end_to_end_udp_loopback():
    """Sesión UDP real contra un Neo simulado en frío (010101): exige presencia previa y
    peer_hash en 0x51/0x02→08→06 antes de pasar a 040404 y emitir OSD."""
    import socket
    import struct
    import threading

    from ally_neo.flight import DEFAULT_WLM_HASH, OWN_WLM_DEVICE_ID, wlm_serial_hash
    from ally_neo.udp import T_CMD, T_STAT, T_SYN, udp_header

    serial = b"1581F7F8248009999999"
    peer_id = b"\x00\x00\x1a" + serial
    peer_hash = wlm_serial_hash(serial)

    sock = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    sock.bind(("127.0.0.1", 0))
    sock.settimeout(0.02)
    port = sock.getsockname()[1]
    stop = threading.Event()
    registered = False
    switched = False

    osd_pl = bytearray(42)
    osd_pl[30] = 0x06
    struct.pack_into("<I", osd_pl, 32, 0x02)
    osd_pl[36] = 10
    osd_pkt = DumlPacket(0x03, 0x0E, 1, 0x00, 0x03, 0x43, bytes(osd_pl)).encode()

    def stat_pkt(session_id: int, ack_seq: int, duml_bytes: bytes) -> bytes:
        body = bytearray(26)
        struct.pack_into("<HH", body, 16, ack_seq & 0xFFFF, ack_seq & 0xFFFF)
        total = 8 + len(body) + len(duml_bytes)
        return udp_header(total, session_id, 0, T_STAT) + bytes(body) + duml_bytes

    def drone_loop() -> None:
        nonlocal registered, switched
        session_id = 0
        next_rx = 0
        while not stop.is_set():
            try:
                raw, addr = sock.recvfrom(65535)
            except TimeoutError:
                continue
            if len(raw) < 8:
                continue
            ptype = raw[6]
            if ptype == T_SYN:
                session_id = struct.unpack_from("<H", raw, 2)[0]
                seed = struct.unpack_from("<H", raw, 8)[0]
                if next_rx == 0:
                    next_rx = (seed + 8) & 0xFFFF
                sock.sendto(udp_header(9, session_id, 0, T_SYN) + b"\x01", addr)
                modes = b"\x04\x04\x04" if switched else b"\x01\x01\x01"
                beacon_inner = _drone_beacon(peer_id, peer_hash, modes)[8:]
                extra = osd_pkt if switched else b""
                sock.sendto(stat_pkt(session_id, next_rx, beacon_inner + extra), addr)
                continue
            if ptype == T_CMD and len(raw) > 20:
                pkt_seq = struct.unpack_from("<H", raw, 4)[0]
                next_rx = (pkt_seq + 8) & 0xFFFF
                duml = raw[20:]
                replies = bytearray()
                for outer in parse_frames(duml, recurse_tunnel=False):
                    if (outer.cmd_set, outer.cmd_id) == (0x51, 0x01) and len(outer.payload) >= 35:
                        dest = struct.unpack_from("<I", outer.payload, len(outer.payload) - 13)[0]
                        for inner in parse_frames(outer.payload[:-22], recurse_tunnel=False):
                            if inner.cmd_id == 0x13 and inner.payload[51] == 0x04:
                                registered = True
                            elif inner.cmd_id == 0x02 and registered and dest == peer_hash:
                                p08 = DumlPacket(
                                    0xE9,
                                    0xEE,
                                    0x5511,
                                    0x40,
                                    0x51,
                                    0x08,
                                    peer_id + OWN_WLM_DEVICE_ID + b"\x05\x04\x04",
                                ).encode()
                                replies += _drone_5101(p08, peer_hash, DEFAULT_WLM_HASH)
                            elif inner.cmd_id == 0x06 and inner.cmd_type == 0x40 and dest == peer_hash:
                                a06 = DumlPacket(
                                    0xE9, 0xEE, inner.seq, 0x80, 0x51, 0x06, OWN_WLM_DEVICE_ID + b"\x00"
                                ).encode()
                                c06 = DumlPacket(
                                    0xE9,
                                    0xEE,
                                    0x6622,
                                    0x40,
                                    0x51,
                                    0x06,
                                    peer_id + OWN_WLM_DEVICE_ID + bytes(5),
                                ).encode()
                                replies += _drone_5101(a06, peer_hash, DEFAULT_WLM_HASH)
                                replies += _drone_5101(c06, peer_hash, DEFAULT_WLM_HASH)
                            elif (
                                inner.cmd_id == 0x06
                                and inner.cmd_type == 0xC0
                                and inner.seq == 0x6622
                                and dest == peer_hash
                            ):
                                switched = True
                modes = b"\x04\x04\x04" if switched else b"\x01\x01\x01"
                replies += _drone_beacon(peer_id, peer_hash, modes)[8:]
                if switched:
                    replies += osd_pkt
                sock.sendto(stat_pkt(session_id, next_rx, bytes(replies)), addr)

    t = threading.Thread(target=drone_loop, daemon=True)
    t.start()
    sess = NeoSession(ip="127.0.0.1", port=port, dry=True)
    try:
        sess.start()
        deadline = time.monotonic() + 5.0
        while time.monotonic() < deadline:
            snap = sess.snapshot()
            if snap.control_ready:
                break
            time.sleep(0.05)
        snap = sess.snapshot()
        assert switched and snap.authority == "granted" and snap.control_ready
    finally:
        sess.stop(timeout=1.5)
        stop.set()
        t.join(timeout=1.0)
        sock.close()
