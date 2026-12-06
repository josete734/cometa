"""Tests for SWUDP framing, exact HELLO/type4/type5 wire layout, STAT offsets, and wrap-safe Link."""

from __future__ import annotations

import socket
import struct

from ally_neo.flight import AUTO_FLY, funcctrl_frame
from ally_neo.udp import (
    HELLO_CAPTURED,
    T_ACK,
    T_CMD,
    T_STAT,
    T_SYN,
    Link,
    hello,
    is_syn_ack,
    parse_datagram,
    stat_rx_window,
    stat_video_cursor,
    type4,
    type5,
    udp_header,
)


def test_hello_exact_capture_bytes():
    h = hello(0x6E4D, 0x7268)
    assert len(h) == 48
    assert h == HELLO_CAPTURED
    pkt = parse_datagram(h)
    assert pkt is not None
    assert pkt.ptype == T_SYN
    assert pkt.session == 0x6E4D


def test_syn_ack_neo1_and_neo2():
    neo1_ack = udp_header(9, 0x6E4D, 0, T_SYN) + b"\x01"
    neo2_ack = udp_header(15, 0x6E4D, 0, T_SYN) + b"\x01\x00\x02\x00\x00\x00\x00"
    bad_ack = udp_header(9, 0x6E4D, 0, T_SYN) + b"\x00"
    assert is_syn_ack(neo1_ack)
    assert is_syn_ack(neo2_ack)
    assert not is_syn_ack(bad_ack)


def test_type5_header_xor_and_length():
    auto = funcctrl_frame(0x8865, AUTO_FLY)
    t5 = type5(0x1234, 0x00A0, 0x0090, 3, auto)
    assert len(t5) == 20 + len(auto)
    pkt = parse_datagram(t5)
    assert pkt is not None
    assert pkt.ptype == T_CMD
    assert pkt.seq == 0x00A0
    assert struct.unpack_from("<HH", t5, 8) == (0x0090, 0x00A0)
    assert t5[16] == 3
    assert t5[17] == 1
    assert t5[20:] == auto


def test_type4_ack_34_bytes():
    t4 = type4(0x2222, 0x1008, 0x2010)
    assert len(t4) == 34
    pkt = parse_datagram(t4)
    assert pkt is not None
    assert pkt.ptype == T_ACK
    assert struct.unpack_from("<HH", t4, 8) == (0x1008, 0x1008)
    assert struct.unpack_from("<HH", t4, 16) == (0x1008, 0x1008)
    assert struct.unpack_from("<HH", t4, 24) == (0x2010, 0x2010)


def test_stat_offsets_match_real_datagram():
    payload = bytearray(26)
    struct.pack_into("<HH", payload, 0, 0x0100, 0x0120)  # video window at datagram[8:12]
    struct.pack_into("<HH", payload, 16, 0x3000, 0x3018)  # type-5 RX window at datagram[24:28]
    datagram = udp_header(34, 0x1234, 0x0040, T_STAT) + bytes(payload)
    assert stat_video_cursor(datagram) == 0x0120
    assert stat_rx_window(datagram) == (0x3000, 0x3018)


def test_link_seq_increments_by_exact_8_and_wraps():
    srv = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    srv.bind(("127.0.0.1", 0))
    port = srv.getsockname()[1]
    srv.settimeout(0.5)
    try:
        link = Link("127.0.0.1", port, session=0x4444, seed=0xFFF0)
        link.sock = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        link.sock.bind(("127.0.0.1", 0))

        s1 = link.send(b"\x55" * 13)
        s2 = link.send(b"\x55" * 13)
        s3 = link.send(b"\x55" * 13)
        assert (s1, s2, s3) == (0xFFF8, 0x0000, 0x0008)
        assert link.seq == 0x0010

        seqs_on_wire = []
        for _ in range(3):
            data, _ = srv.recvfrom(4096)
            pkt = parse_datagram(data)
            assert pkt is not None
            seqs_on_wire.append(pkt.seq)
        assert seqs_on_wire == [0xFFF8, 0x0000, 0x0008]
        link.close()
    finally:
        srv.close()


def test_pcap_capture_writes_tx_and_rx_with_truncated_video(tmp_path):
    from ally_neo.udp import T_VIDEO, PcapWriter

    srv = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    srv.bind(("127.0.0.1", 0))
    try:
        link = Link("127.0.0.1", srv.getsockname()[1], session=0x4444, seed=0x1000)
        link.sock = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        link.sock.bind(("127.0.0.1", 0))
        link._local_addr = link.sock.getsockname()
        link.capture = PcapWriter(tmp_path / "c.pcap")
        link.send(b"\x55" * 13)
        link._note(udp_header(34, 1, 0, T_STAT) + bytes(26))
        link._note(udp_header(1000, 2, 0, T_VIDEO) + bytes(992))
        link.capture.close()
        link.close()
    finally:
        srv.close()

    raw = (tmp_path / "c.pcap").read_bytes()
    magic, _, _, _, _, _, linktype = struct.unpack_from("<IHHiIII", raw)
    assert (magic, linktype) == (0xA1B2C3D4, 101)
    recs, off = [], 24
    while off < len(raw):
        _, _, incl, orig = struct.unpack_from("<IIII", raw, off)
        recs.append((raw[off + 16 : off + 16 + incl], orig))
        off += 16 + incl
    assert len(recs) == 3
    (tx, _), (stat, _), (vid, vid_orig) = recs
    assert tx[12:16] == socket.inet_aton("127.0.0.1") and tx[22:24] == struct.pack("!H", link.addr[1])
    assert stat[20:22] == struct.pack("!H", link.addr[1])  # rx: puerto origen = dron
    assert len(vid) == 28 + PcapWriter.VIDEO_SNAP and vid_orig == 28 + 1000
    # checksum IPv4 válido: la suma de la cabecera con su checksum da 0xFFFF
    total = sum(struct.unpack("!10H", tx[:20]))
    assert (total & 0xFFFF) + (total >> 16) == 0xFFFF


class _FullDisk:
    """Fichero de captura en un disco lleno: escribir y cerrar fallan con ENOSPC."""

    def write(self, _data: bytes) -> int:
        raise OSError(28, "No space left on device")

    def close(self) -> None:
        raise OSError(28, "No space left on device")


def _full_disk_capture(path):
    from ally_neo.udp import PcapWriter

    cap = PcapWriter(path)
    cap._f.close()
    cap._f = _FullDisk()
    return cap


def _local_link(srv: socket.socket) -> Link:
    link = Link("127.0.0.1", srv.getsockname()[1], session=0x4444, seed=0x1000)
    link.sock = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    link.sock.bind(("127.0.0.1", 0))
    link._local_addr = link.sock.getsockname()
    return link


def test_capture_write_error_never_breaks_send_pump_or_close(tmp_path):
    """Disco lleno / OneDrive: la captura se apaga sola; el enlace sigue con su seq al día."""
    import time

    srv = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    srv.bind(("127.0.0.1", 0))
    srv.settimeout(0.5)
    try:
        link = _local_link(srv)
        cap = _full_disk_capture(tmp_path / "tx.pcap")
        link.capture = cap
        seq0 = link.seq
        assert link.send(b"\x55" * 13) == seq0  # tx: enviado y contado
        assert link.seq == (seq0 + 8) & 0xFFFF and link.tx_errors == 0 and link.capture is None
        assert "No space left" in link.capture_error
        assert srv.recvfrom(2048)[0][4:6] == struct.pack("<H", seq0)
        cap.close()  # el cierre con el disco lleno tampoco lanza

        link.capture = _full_disk_capture(tmp_path / "rx.pcap")
        srv.sendto(udp_header(34, 1, 0, T_STAT) + bytes(26), link.sock.getsockname())
        time.sleep(0.05)
        assert link.pump(8) == 1 and link.capture is None  # rx: no lanza
        link.close()
    finally:
        srv.close()


def test_safe_mode_sends_neutral_sticks_while_the_capture_fails(tmp_path):
    """Regresión de seguridad: en SEGURO, con la captura rota, al aire solo van sticks a neutro."""
    import time

    from ally_neo.duml import parse_frames
    from ally_neo.flight import stick_frame
    from ally_neo.loop import NeoSession
    from ally_neo.sticks import GamepadReading

    srv = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    srv.bind(("127.0.0.1", 0))
    srv.settimeout(0.5)
    try:
        link = _local_link(srv)
        link.capture = _full_disk_capture(tmp_path / "c.pcap")
        full = GamepadReading(lx=1.0, ly=1.0, rx=1.0, ry=1.0, buttons=0)
        logs: list[str] = []
        session = NeoSession(link=link, dry=True, gamepad_provider=lambda: full)
        session.on_log = logs.append
        seqs = [link.send(stick_frame(session._next_dseq(), *session._safe_controls()[0])) for _ in range(3)]
        wire = [srv.recvfrom(2048)[0] for _ in range(3)]
        session._diagnostics(time.monotonic())
        session._diagnostics(time.monotonic())
        link.close()
    finally:
        srv.close()
    assert seqs == [0x1008, 0x1010, 0x1018]
    for d in wire:
        (f,) = [f for f in parse_frames(d) if (f.cmd_set, f.cmd_id) == (0x01, 0x0A)]
        c = int.from_bytes(f.payload[3:9], "little")
        assert (c & 0x7FF, (c >> 11) & 0x7FF, (c >> 22) & 0x7FF, (c >> 33) & 0x7FF) == (1024,) * 4
    assert [line for line in logs if line.startswith("[captura] detenida:")] == [
        "[captura] detenida: c.pcap: [Errno 28] No space left on device"
    ]
