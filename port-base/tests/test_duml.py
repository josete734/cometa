"""Tests for DUML v1 framing, CRCs, recursive tunnel parsing, and incremental BLE decoder."""

from __future__ import annotations

import pytest

from ally_neo.duml import DumlPacket, DumlStreamDecoder, crc8, crc16, encode, parse_frames
from ally_neo.flight import MODE_MANUAL, mode_frame, wrap_5101


def test_auto_fly_exact_capture_bytes():
    raw = DumlPacket(0x02, 0x03, 0x8865, 0x40, 0x03, 0x2A, b"\x01").encode()
    assert raw.hex() == "550e04660203658840032a01df87"
    pkt = DumlPacket.decode(raw)
    assert (pkt.sender, pkt.receiver, pkt.seq, pkt.cmd_type, pkt.cmd_set, pkt.cmd_id, pkt.payload) == (
        0x02,
        0x03,
        0x8865,
        0x40,
        0x03,
        0x2A,
        b"\x01",
    )


def test_mode_manual_exact_capture_bytes():
    raw = mode_frame(0xD2E4, MODE_MANUAL)
    assert raw.hex() == "551504a90217e4d24003f9878867a3090000003d10"


def test_crc_mismatch_rejected():
    raw = bytearray(encode(0x02, 0x07, 1, 0x40, 0x07, 0x07, b""))
    raw[-1] ^= 0xFF
    with pytest.raises(ValueError, match="CRC-16"):
        DumlPacket.decode(bytes(raw))
    assert list(parse_frames(bytes(raw))) == []

    bad_hdr = bytearray(encode(0x02, 0x07, 1, 0x40, 0x07, 0x07, b""))
    bad_hdr[3] ^= 0x01
    with pytest.raises(ValueError, match="CRC-8"):
        DumlPacket.decode(bytes(bad_hdr))


def test_recursive_tunnel_parse():
    inner = mode_frame(0x0102)
    outer = wrap_5101(7, inner)
    parsed = list(parse_frames(outer))
    assert len(parsed) == 2
    assert (parsed[0].cmd_set, parsed[0].cmd_id) == (0x51, 0x01)
    assert (parsed[1].cmd_set, parsed[1].cmd_id, parsed[1].seq) == (0x03, 0xF9, 0x0102)


def test_stream_decoder_fragmented_with_noise():
    f1 = encode(0x07, 0x02, 0x0101, 0xC0, 0x07, 0x45, b"\x00\x02")
    f2 = encode(0x07, 0x02, 0x0102, 0x40, 0x07, 0x46, b"\x01")
    stream = b"\xAA\xBB\x55\x00\x00\x00" + f1 + b"\xFF" + f2
    dec = DumlStreamDecoder()
    got: list[DumlPacket] = []
    for i in range(0, len(stream), 5):
        got.extend(dec.feed(stream[i : i + 5]))
    assert len(got) == 2
    assert (got[0].cmd_id, got[0].payload) == (0x45, b"\x00\x02")
    assert (got[1].cmd_id, got[1].payload) == (0x46, b"\x01")
    assert dec.discarded_bytes >= 7
    assert crc8(f1[:3]) == f1[3]
    assert crc16(f1[:-2]) == (f1[-2] | (f1[-1] << 8))


def test_stream_decoder_keeps_a_real_frame_hidden_behind_a_false_start():
    """Un 0x55 suelto con cabecera válida por azar no puede tragarse la trama buena que viene detrás."""
    from ally_neo.duml import DumlPacket, DumlStreamDecoder, crc8

    fake = bytes((0x55, 30, 0x04))  # dice 30 B, versión 1
    fake += bytes((crc8(fake),))
    real = DumlPacket(0x02, 0x07, 7, 0x40, 0x07, 0x45, b"hola").encode()
    dec = DumlStreamDecoder()
    got = dec.feed(fake + real + b"\x00" * 20)
    assert [p.payload for p in got] == [b"hola"]
