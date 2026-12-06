"""tools/pcap_duml.py y tools/pcap_check.py sobre capturas sintéticas (no hay pcap reales en el repo)."""

import os
import struct
import subprocess
import sys
from pathlib import Path
from types import SimpleNamespace

from ally_neo import udp
from ally_neo.duml import DumlPacket
from ally_neo.flight import gimbal_abs_angle_frame, stick_frame

TOOLS = Path(__file__).resolve().parents[1] / "tools"
LOCAL, DRONE = ("192.0.2.10", 40000), ("192.0.2.1", udp.DRONE_PORT)
NEUTRAL = (1024, 1024, 1024, 1024)


def _dgram(seq: int, duml: bytes) -> bytes:
    return udp.type5(1, seq, 0, seq & 0xFF, duml)  # las herramientas solo descartan el vídeo (tipo 2)


def _sticks(secs: float, *, odd: int | None = None, hz: float = 20.0) -> list:
    out = []
    for i in range(int(secs * hz)):
        roll, pitch, thr, yaw = (1024, 1024, 1300, 1024) if i == odd else NEUTRAL
        out.append((i / hz, True, _dgram(i, stick_frame(i, roll, pitch, thr, yaw, counter_ms=0))))
    return out


def _gimbal_push(t: float, pitch_deg: float) -> tuple:
    duml = DumlPacket(0x04, 0x02, 1, 0x00, 0x04, 0x05, struct.pack("<hhh", round(pitch_deg * 10), 0, 0))
    return (t, False, _dgram(1, duml.encode()))


def _pcap(tmp_path, monkeypatch, packets) -> Path:
    clock = [0.0]
    monkeypatch.setattr(udp, "time", SimpleNamespace(time=lambda: clock[0]))
    w = udp.PcapWriter(tmp_path / "captura.pcap")
    for t, tx, data in sorted(packets, key=lambda p: p[0]):
        clock[0] = 1_765_000_000.0 + t
        w.write(data, LOCAL, DRONE, tx=tx)
    w.close()
    return w.path


def _run(tool: str, *args) -> subprocess.CompletedProcess:
    cmd = [sys.executable, str(TOOLS / tool), *map(str, args)]
    # UTF-8 de ida y vuelta: en Windows la salida a una tubería va en cp1252, que no tiene «→».
    env = {**os.environ, "PYTHONIOENCODING": "utf-8"}
    return subprocess.run(cmd, check=False, capture_output=True, encoding="utf-8", env=env, timeout=60)


def test_seguro_gate_passes_a_full_neutral_capture(tmp_path, monkeypatch):
    r = _run("pcap_check.py", _pcap(tmp_path, monkeypatch, _sticks(60)), "--seguro")
    assert r.returncode == 0, r.stdout + r.stderr
    assert "1200 paquetes, 20.0 Hz" in r.stdout and "SEGURO: OK" in r.stdout


def test_seguro_gate_fails_on_one_non_neutral_stick(tmp_path, monkeypatch):
    r = _run("pcap_check.py", _pcap(tmp_path, monkeypatch, _sticks(60, odd=100)), "--seguro")
    assert r.returncode == 1 and "1 paquetes con sticks no neutros" in r.stdout


def test_seguro_gate_is_not_vacuous_without_stick_packets(tmp_path, monkeypatch):
    pushes = [_gimbal_push(i / 10, 0.0) for i in range(600)]
    r = _run("pcap_check.py", _pcap(tmp_path, monkeypatch, pushes), "--seguro")
    assert r.returncode == 1 and "0 paquetes 0x01/0x0A" in r.stdout


def test_seguro_gate_fails_on_a_short_capture(tmp_path, monkeypatch):
    r = _run("pcap_check.py", _pcap(tmp_path, monkeypatch, _sticks(10)), "--seguro")
    assert r.returncode == 1 and "captura de 10.0 s" in r.stdout


def test_without_seguro_non_neutral_sticks_are_only_reported(tmp_path, monkeypatch):
    r = _run("pcap_check.py", _pcap(tmp_path, monkeypatch, _sticks(60, odd=100)))
    assert r.returncode == 0 and "(1024, 1024, 1300, 1024): 1" in r.stdout


def test_gimbal_pitch_and_unanswered_abs_angle_are_reported(tmp_path, monkeypatch):
    order = (2.0, True, _dgram(5, gimbal_abs_angle_frame(5, -90.0)))
    path = _pcap(tmp_path, monkeypatch, [*_sticks(60), _gimbal_push(1.0, -45.0), order])
    r = _run("pcap_check.py", path)
    assert r.returncode == 0
    assert "gimbal pitch" in r.stdout and "-45.0" in r.stdout
    assert "0x04/0x14: 1 enviadas, 0 respuestas (sin respuesta)" in r.stdout


def test_pcap_duml_lists_commands_without_dumping_the_drone_serial(tmp_path, monkeypatch):
    serial = b"FAKESERIAL0123456789"
    beacon = DumlPacket(0xE9, 0x02, 1, 0x00, 0x51, 0x13, b"\x00" * 4 + serial + b"\x04\x04\x04")
    path = _pcap(tmp_path, monkeypatch, [*_sticks(5), (1.0, False, _dgram(1, beacon.encode()))])
    r = _run("pcap_duml.py", path)
    assert r.returncode == 0, r.stdout + r.stderr
    assert "0x01/0x0a" in r.stdout and "0x51/0x13" in r.stdout
    assert not any(serial[i : i + 4].hex() in r.stdout for i in range(0, len(serial) - 3))


def test_pcap_duml_lists_position_frames_without_dumping_them(tmp_path, monkeypatch):
    """OSD (0x03/0x43) y punto de origen (0x03/0x44) llevan lat/lon: se listan, no se vuelcan."""
    mark = b"\xab\xcd\xef\x12" * 12
    frames = [DumlPacket(0xE9, 0x02, n, 0x00, 0x03, cid, mark) for n, cid in ((1, 0x43), (2, 0x44))]
    path = _pcap(tmp_path, monkeypatch, [*_sticks(5), *((1.0, False, _dgram(1, f.encode())) for f in frames)])
    r = _run("pcap_duml.py", path)
    assert r.returncode == 0, r.stdout + r.stderr
    assert "0x03/0x43" in r.stdout and "0x03/0x44" in r.stdout and "lleva la posición" in r.stdout
    assert mark[:4].hex() not in r.stdout


def test_tools_reject_a_file_that_is_not_a_cometa_pcap(tmp_path):
    bad = tmp_path / "no.pcap"
    bad.write_bytes(b"\x00" * 64)
    for tool in ("pcap_duml.py", "pcap_check.py"):
        r = _run(tool, bad, "--seguro") if tool == "pcap_check.py" else _run(tool, bad)
        assert r.returncode == 2 and "no es una pcap de Cometa" in r.stderr
