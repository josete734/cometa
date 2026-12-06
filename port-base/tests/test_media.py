"""Tests de media.py: query, chunks 0x4a, manifiesto DCF y URLs /v1."""

from __future__ import annotations

import struct

from ally_neo.media import (
    assemble,
    build_list_query,
    build_proceed,
    build_release,
    decode_records,
    envelope_subtype,
    http_url,
    parse_chunk,
)


def _record(index: int, size: int, duration: int, mtime: int = 0x3A2B1C00) -> bytes:
    rec = bytearray(94)
    struct.pack_into("<I", rec, 0, mtime)
    struct.pack_into("<I", rec, 4, size)
    struct.pack_into("<I", rec, 8, index)
    struct.pack_into("<H", rec, 12, duration)
    rec[14] = 0x03  # 30 fps
    rec[15] = 0x0A  # 1920x1080
    return bytes(rec)


def _chunk0(seq: int, count: int, total: int, data: bytes, final: bool = True) -> bytes:
    length = 10 + 8 + len(data)
    raw = length | (0x1000 if final else 0)
    return (
        bytes((0x4A, 0x01))
        + struct.pack("<H", raw)
        + struct.pack("<H", seq)
        + struct.pack("<I", 0)
        + struct.pack("<I", count)
        + struct.pack("<I", total)
        + data
    )


def _chunk_n(seq: int, index: int, data: bytes, final: bool = True) -> bytes:
    length = 10 + len(data)
    raw = length | (0x1000 if final else 0)
    return (
        bytes((0x4A, 0x01))
        + struct.pack("<H", raw)
        + struct.pack("<H", seq)
        + struct.pack("<I", index)
        + data
    )


def test_list_query_matches_capture_shape():
    q = build_list_query(0x1234, cursor=7)
    assert len(q) == 33
    assert q[:4] == bytes((0x4A, 0x00, 0x21, 0x10))
    assert struct.unpack_from("<H", q, 4)[0] == 0x1234
    assert struct.unpack_from("<I", q, 10)[0] == 7
    assert q[14] == 45


def test_parse_assemble_and_decode_manifest():
    r1 = _record((100 << 16) | 42, 12345, 5)
    r2 = _record((100 << 16) | 43, 999, 0)
    total = 8 + 94 * 2
    blob = bytes(8) + r1 + r2
    seq = 9
    c0 = parse_chunk(_chunk0(seq, 2, total, blob[:100], final=False))
    c1 = parse_chunk(_chunk_n(seq, 1, blob[100:]))
    assert c0 is not None and c1 is not None
    assert c0.count == 2 and c0.total_bytes == total and c0.index == 0
    assert c0.final is False and c1.final is True

    assembled, count, total_in = assemble([c1, c0])  # desordenados
    assert (count, total_in) == (2, total)
    assert assembled == blob

    files = decode_records(assembled, count, total_in)
    assert len(files) == 2
    assert files[0].file_index == (100 << 16) | 42
    assert files[0].size == 12345 and files[0].duration_s == 5 and files[0].is_video
    assert files[0].name == "DJI_100_0042.MP4"
    assert files[1].duration_s == 0 and files[1].name == "DJI_100_0043.JPG"


def test_parse_chunk_rejects_bad_length_and_envelope():
    bad = bytearray(_chunk0(1, 1, 102, b"x" * 4))
    bad[2] = (bad[2] + 1) & 0xFF  # longitud declarada distinta
    assert parse_chunk(bytes(bad)) is None
    assert parse_chunk(b"\x55\x00") is None
    assert envelope_subtype(b"\x4a\x03\x0a\x00\x05\x00") == (3, 5)
    assert envelope_subtype(b"xx") is None


def test_proceed_release_and_urls():
    go = build_proceed(0x0005)
    rel = build_release(0x0005)
    assert go[:4] == bytes((0x4A, 0x02, 0x0F, 0x10)) and len(go) == 15
    assert go[4:6] == b"\x05\x00"
    assert rel[:4] == bytes((0x4A, 0x04, 0x0E, 0x10)) and len(rel) == 14
    assert rel[4:6] == b"\x05\x00" and rel[10] == 1
    assert http_url(0x0064002A) == "http://192.168.2.1/v1?file_index=6553642&file_subtype=0"
    assert http_url(7, subtype=1).endswith("file_subtype=1")


if __name__ == "__main__":
    test_list_query_matches_capture_shape()
    test_parse_assemble_and_decode_manifest()
    test_parse_chunk_rejects_bad_length_and_envelope()
    test_proceed_release_and_urls()
    print("media tests OK")


def test_session_request_media_list_flow_with_fake_link():
    """Simula query/state/proceed/reply/release y valida la lista decodificada."""
    from ally_neo.duml import parse_frames
    from ally_neo.loop import NeoSession

    class FakeLink:
        addr = ("127.0.0.1", 9003)
        bind_ip = None
        capture = None
        sock = None
        last_rx_at = 0.0
        tx_packets = rx_packets = retransmits = tx_errors = 0
        on_packet = None

        def __init__(self):
            self.sent: list[bytes] = []
            self.session: NeoSession | None = None

        def pump(self, budget: int = 0) -> int:
            return 0

        def send(self, raw: bytes, critical: bool = False) -> int:
            self.sent.append(raw)
            if self.session is None:
                return 0
            for f in parse_frames(raw):
                if f.cmd_set == 0x00 and f.cmd_id == 0x26:
                    seq = f.seq
                    state = bytes((0x4A, 0x03, 0x0A, 0x00)) + struct.pack("<H", seq) + b"\x00\x00"
                    self.session._on_media_frame(state)
                    total = 8 + 94
                    rec = _record((100 << 16) | 7, 4096, 3)
                    blob = bytes(8) + rec
                    self.session._on_media_frame(_chunk0(seq, 1, total, blob, final=True))
            return 0

    link = FakeLink()
    sess = NeoSession(link=link)
    link.session = sess
    files = sess.request_media_list(timeout=1.0)
    assert len(files) == 1
    assert files[0].file_index == (100 << 16) | 7
    assert files[0].name == "DJI_100_0007.MP4"
    kinds = [(f.cmd_set, f.cmd_id) for raw in link.sent for f in parse_frames(raw)]
    assert (0x00, 0x26) in kinds, "debe enviar la query"
    assert (0x00, 0x27) in kinds, "debe liberar el transfer"
