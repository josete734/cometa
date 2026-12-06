"""Tests for DJI Neo 1 type-0x02 HEVC reassembly, VPS gating, and SEI stripping."""

from __future__ import annotations

import struct

from ally_neo.video import (
    VIDEO_PAYLOAD_MAX,
    VPS_START,
    VideoStream,
    VideoWorker,
    reassemble,
    strip_hevc_sei,
)


def _neo_body(fn: int, part: int, payload: bytes) -> bytes:
    return bytes(8) + bytes((fn & 0xFF, 0)) + struct.pack("<H", part) + payload


def test_incremental_reassembly_multi_part_in_order():
    full_a = b"A" * VIDEO_PAYLOAD_MAX
    full_b = b"B" * VIDEO_PAYLOAD_MAX
    tail = b"C" * 10

    vs = VideoStream(wait_keyframe=False)
    outs = [
        vs.push(_neo_body(1, 0, full_a), 0),
        vs.push(_neo_body(1, 0, full_b), 8),
        vs.push(_neo_body(1, 1, tail), 16),
        vs.push(_neo_body(2, 0, full_a), 24),
    ]
    assert outs[0] is None and outs[1] is None
    assert outs[2] == full_a + full_b + tail
    assert vs.kept == 1 and vs.dropped == 0


def test_incomplete_frame_dropped_when_part_has_only_one_mtu_packet():
    full_a = b"A" * VIDEO_PAYLOAD_MAX
    tail = b"C" * 10
    vs = VideoStream(wait_keyframe=False)
    vs.push(_neo_body(1, 0, full_a), 0)
    vs.push(_neo_body(1, 1, tail), 8)  # missing second packet of part 0
    vs.push(_neo_body(2, 0, full_a), 16)
    vs.flush()
    assert vs.kept == 0 and vs.dropped == 2


def test_duplicate_packet_cannot_fill_in_for_missing_packet():
    vs = VideoStream(wait_keyframe=False)
    packet = _neo_body(8, 0, b"A" * VIDEO_PAYLOAD_MAX)
    vs.push(packet, 8)
    vs.push(packet, 8)
    assert vs.push(_neo_body(8, 1, b"tail"), 24) is None
    assert vs.flush() is None
    assert vs.dropped == 1 and vs.kept == 0


def test_duplicates_across_frames_and_wrap_preserve_exact_payloads():
    vs = VideoStream(wait_keyframe=False)
    a, b = b"A" * VIDEO_PAYLOAD_MAX, b"B" * VIDEO_PAYLOAD_MAX
    tail = _neo_body(255, 1, b"tail")
    vs.push(_neo_body(255, 0, a), 0xFFE8)
    vs.push(_neo_body(255, 0, a), 0xFFE8)
    vs.push(_neo_body(255, 0, b), 0xFFF0)
    assert vs.push(tail, 0xFFF8) == a + b + b"tail"
    vs.push(_neo_body(0, 0, a), 0)
    assert vs.push(tail, 0xFFF8) is None
    vs.push(_neo_body(0, 0, b), 8)
    assert vs.push(_neo_body(0, 1, b"end"), 16) == a + b + b"end"
    assert vs.kept == 2 and vs.dropped == 0


def test_flush_allows_new_session_to_reuse_frame_and_sequence():
    vs = VideoStream()
    packet = _neo_body(3, 0, VPS_START + b"first")
    assert vs.push(packet, 16) == VPS_START + b"first"
    assert vs.flush() is None
    vs.synced = False  # Same reset as NeoSession after a new SWUDP handshake.
    assert vs.push(_neo_body(3, 0, VPS_START + b"second"), 16) == VPS_START + b"second"


def test_push_without_sequence_numbers_preserves_arrival_order():
    vs = VideoStream(wait_keyframe=False)
    a, b = b"A" * VIDEO_PAYLOAD_MAX, b"B" * VIDEO_PAYLOAD_MAX
    vs.push(_neo_body(1, 0, a))
    vs.push(_neo_body(1, 0, b))
    assert vs.push(_neo_body(1, 1, b"end")) == a + b + b"end"


def test_waits_for_first_vps_keyframe():
    vs = VideoStream(wait_keyframe=True)
    assert vs.push(_neo_body(1, 0, b"P" * 100), 0) is None
    assert not vs.synced and vs.skipped == 1
    out = vs.push(_neo_body(2, 0, b"\x99\x88" + VPS_START + b"vps_payload"), 8)
    assert vs.synced and vs.kept == 1
    assert out == VPS_START + b"vps_payload"
    assert vs.flush() is None


def test_reassemble_handles_16bit_seq_wrap():
    full_a = b"A" * VIDEO_PAYLOAD_MAX
    full_b = b"B" * VIDEO_PAYLOAD_MAX
    tail = b"Z" * 20
    pkts = [
        (0xFFF8, _neo_body(5, 0, full_a)),
        (0x0000, _neo_body(5, 0, full_b)),
        (0x0008, _neo_body(5, 1, tail)),
    ]
    es, kept, dropped = reassemble(pkts, wait_keyframe=False)
    assert es == full_a + full_b + tail
    assert kept == 1 and dropped == 0


def test_strip_hevc_sei_keeps_vps_sps_pps_idr_and_drops_39_40():
    vps = b"\x00\x00\x00\x01\x40\x01vps"  # type 32
    sps = b"\x00\x00\x00\x01\x42\x01sps"  # type 33
    pps = b"\x00\x00\x00\x01\x44\x01pps"  # type 34
    prefix_sei = b"\x00\x00\x00\x01\x4e\x01dji_sei_garbage"  # type 39
    idr = b"\x00\x00\x00\x01\x26\x01idr_slice"  # type 19
    suffix_sei = b"\x00\x00\x01\x50\x01suffix_sei"  # type 40

    cleaned = strip_hevc_sei(vps + sps + pps + prefix_sei + idr + suffix_sei)
    assert cleaned == vps + sps + pps + idr


def test_video_worker_record_toggle_writes_and_stops(tmp_path):
    """El botón REC cambia el destino en caliente sin parar el decodificador."""
    worker = VideoWorker(codec="hevc")
    worker.start()
    try:
        assert worker.recording is False
        target = tmp_path / "clip.hevc"
        worker.set_record_path(target)
        assert worker.recording is True
        worker.submit(b"\x00\x00\x00\x01\x40\x01recorded")
        worker.set_record_path(None)
        assert worker.recording is False
        worker.submit(b"NOT-RECORDED")
    finally:
        worker.stop(timeout=2.0)

    data = target.read_bytes()
    assert data == b"\x00\x00\x00\x01\x40\x01recorded"
