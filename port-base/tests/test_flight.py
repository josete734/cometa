"""Tests for WLM 0x51 handshake/hash, flight/gimbal/keyframe commands, and telemetry decoders."""

from __future__ import annotations

import math
import struct
from pathlib import Path

from ally_neo.duml import DumlPacket, parse_frames
from ally_neo.flight import (
    CH_CENTER,
    CH_MAX,
    CH_MIN,
    DEFAULT_CLIENT_SN19,
    INIT_FRAMES,
    authority_frame,
    authority_state,
    axis,
    decode_battery,
    decode_gimbal,
    decode_home_point,
    decode_osd,
    drone_serial,
    gimbal_abs_angle_frame,
    gimbal_control_frame,
    mode2_to_channels,
    stick_payload,
    sub02_frame,
    sub06_frame,
    sub08_frame,
    sub13_frame,
    wifi_keyframe_request,
    wlm_device_hash,
    wrap_5101,
)


def test_wlm_device_hash_matches_both_real_captures():
    # a01769810-svg/DJI capture -> 00 99 d4 ac (LE) = 0xACD49900
    h1 = wlm_device_hash(DEFAULT_CLIENT_SN19)
    assert h1 == 0xACD49900
    assert struct.pack("<I", h1).hex() == "0099d4ac"

    # lslv1243/neo-control capture -> fe 91 02 55 (LE) = 0x3A2B1AE1
    h2 = wlm_device_hash("TESTVECTOR000000000")
    assert h2 == 0x3A2B1AE1
    assert struct.pack("<I", h2).hex() == "fe910255"


def test_stick_payload_28_bytes_centered_and_timestamp():
    p = stick_payload(CH_CENTER, CH_CENTER, CH_CENTER, CH_CENTER, 0x1234)
    assert len(p) == 28
    assert p[3:9] == bytes.fromhex("000420000108")
    assert p[9] == 0x40
    assert struct.unpack_from("<H", p, 20)[0] == 0x1234


def test_mode2_mapping_matches_dji_rc():
    # Left stick X -> Yaw, Left stick Y (+up) -> Throttle
    # Right stick X -> Roll, Right stick Y (+up) -> Pitch
    assert axis(-1.0) == CH_MIN
    assert axis(0.0) == CH_CENTER
    assert axis(1.0) == CH_MAX

    roll, pitch, throttle, yaw = mode2_to_channels(
        lx=1.0, ly=0.0, rx=0.0, ry=0.0, gain=0.5, yaw_gain=0.5, throttle_gain=0.5, deadzone=0.0
    )
    assert roll == CH_CENTER and pitch == CH_CENTER and throttle == CH_CENTER and yaw > CH_CENTER

    roll, pitch, throttle, yaw = mode2_to_channels(
        lx=0.0, ly=1.0, rx=0.0, ry=0.0, gain=0.5, yaw_gain=0.5, throttle_gain=0.5, deadzone=0.0
    )
    assert throttle > CH_CENTER and roll == CH_CENTER and pitch == CH_CENTER and yaw == CH_CENTER

    roll, pitch, throttle, yaw = mode2_to_channels(
        lx=0.0, ly=0.0, rx=1.0, ry=-1.0, gain=0.5, yaw_gain=0.5, throttle_gain=0.5, deadzone=0.0
    )
    assert roll > CH_CENTER and pitch < CH_CENTER and throttle == CH_CENTER and yaw == CH_CENTER


def test_wlm_subscription_and_serial_extraction():
    serial = b"1581F7F8248001234567"
    assert len(serial) == 20

    # Simulate drone 0x51/0x08 push wrapped inside 0x51/0x01
    drone_08 = DumlPacket(0xE9, 0xEE, 1, 0x40, 0x51, 0x08, b"\x00\x00\x1a" + serial + b"\x00").encode()
    assert drone_serial(wrap_5101(5, drone_08)) == serial

    f02 = DumlPacket.decode(sub02_frame())
    f06 = DumlPacket.decode(sub06_frame(serial))
    f08 = DumlPacket.decode(sub08_frame(serial))
    f13 = DumlPacket.decode(sub13_frame(42))
    assert (f02.cmd_set, f02.cmd_id) == (0x51, 0x02)
    assert (f06.cmd_set, f06.cmd_id) == (0x51, 0x06) and serial in f06.payload
    assert (f08.cmd_set, f08.cmd_id, f08.cmd_type) == (0x51, 0x08, 0xC0) and serial in f08.payload
    assert (f13.cmd_set, f13.cmd_id) == (0x51, 0x13) and f13.payload[39] == 42
    assert len(INIT_FRAMES) == 8
    for fr in INIT_FRAMES:
        DumlPacket.decode(fr)


FIXTURES = Path(__file__).parent / "fixtures"


def _fixture(name: str) -> bytes:
    return bytes.fromhex((FIXTURES / name).read_text().strip())


def _beacon_variant(modes: bytes = b"\x04\x04\x04", sender: int = 0xE9) -> bytes:
    """El datagrama real de la baliza con otro modo de enlace o emisor (CRC recalculado)."""
    real = _fixture("beacon_0x51_13.hex")
    b = next(f for f in parse_frames(real) if (f.cmd_set, f.cmd_id) == (0x51, 0x13))
    payload = b.payload[:24] + modes + b.payload[27:]
    return real[:8] + DumlPacket(sender, b.receiver, b.seq, b.cmd_type, 0x51, 0x13, payload).encode()


def test_authority_state_reads_the_real_drone_beacon():
    real = _fixture("beacon_0x51_13.hex")
    beacon = next(f for f in parse_frames(real) if (f.cmd_set, f.cmd_id) == (0x51, 0x13))
    assert beacon.sender == 0xE9 and beacon.payload[4:24] == b"\x00" * 20  # serial anonimizado
    assert authority_state(real) == "granted"


def test_authority_state_maps_sdr_and_ignores_unknown_or_foreign_beacons():
    assert authority_state(_beacon_variant(b"\x01\x01\x01")) == "denied"
    assert authority_state(_beacon_variant(b"\x04\x04\x01")) is None
    assert authority_state(_beacon_variant(b"\x05\x05\x05")) is None
    assert authority_state(_beacon_variant(sender=0xEE)) is None  # nuestra propia baliza no cuenta
    assert authority_state(sub13_frame(5)) is None
    assert authority_state(_fixture("osd_0x03_43.hex")) is None


def test_authority_gimbal_and_keyframe_frames():
    af = DumlPacket.decode(authority_frame(10, state=0x02, ts=1700000000))
    assert (af.cmd_set, af.cmd_id) == (0x03, 0x20)
    assert af.payload[0] == 0x02 and struct.unpack_from("<iiI", af.payload, 1) == (0, 0, 1700000000)

    gc = DumlPacket.decode(gimbal_control_frame(11, 700))
    assert (gc.cmd_set, gc.cmd_id) == (0x04, 0x01)
    assert struct.unpack("<HHH", gc.payload) == (700, CH_CENTER, CH_CENTER)

    ga = DumlPacket.decode(gimbal_abs_angle_frame(12, -30.0))
    assert (ga.cmd_set, ga.cmd_id) == (0x04, 0x14)
    assert struct.unpack_from("<hhhBB", ga.payload, 0) == (-300, 0, 0, 1, 5)

    kf = DumlPacket.decode(wifi_keyframe_request(13, ssfn=9))
    assert (kf.sender, kf.receiver, kf.cmd_set, kf.cmd_id) == (0x02, 0xE9, 0x18, 0x47)
    assert kf.payload == b"\x00\x08\x09\x00\x00\x00\x01\x00\x00\x00"


def test_telemetry_decoders_and_home_sentinel():
    # OSD 0x03/0x43
    osd_pl = bytearray(42)
    struct.pack_into("<dd", osd_pl, 0, math.radians(2.17), math.radians(41.38))
    struct.pack_into("<hhhhhhh", osd_pl, 16, 15, 2, -1, 0, 10, -20, 900)
    osd_pl[30] = 0x06  # GPS_Atti
    struct.pack_into("<I", osd_pl, 32, 0x04 | 0x08 | 0x100)  # in_air + motor_on + mvo_used
    osd_pl[36] = 11
    osd_pl[38] = 0x00
    osd_pl[41] = 14
    osd = decode_osd(bytes(osd_pl))
    assert osd is not None
    assert abs(osd["lat"] - 41.38) < 1e-4 and abs(osd["lon"] - 2.17) < 1e-4
    assert osd["height_m"] == 1.5 and osd["motor_on"] and osd["in_air"] and osd["sats"] == 11
    assert osd["ultrasonic_m"] == 1.4

    # Battery 0x0D/0x02
    batt_pl = struct.pack("<BIiIIHBB", 0, 7750, -3200, 1435, 884, 310, 2, 64)
    batt = decode_battery(batt_pl)
    assert batt is not None and batt["soc"] == 64 and batt["voltage_mv"] == 7750

    # Gimbal 0x04/0x05
    gim = decode_gimbal(struct.pack("<hhh", -450, 0, 10))
    assert gim is not None and gim["pitch"] == -45.0

    # Home point empty sentinel 800000.0 rejected
    bad_home = struct.pack("<ddfHH", 800000.0, 800000.0, 0.0, 0, 0)
    assert decode_home_point(bad_home) is None
    good_home = struct.pack("<ddfHH", math.radians(2.17), math.radians(41.38), 12.5, 0x81, 30)
    hp = decode_home_point(good_home)
    assert hp is not None and hp["homepoint_set"] and hp["go_home_height"] == 30


# Muestra real `osd_aire_hover` (golden.txt, pcap 2026-12-05, t=44,0 s), lat/lon a cero.
_OSD_HOVER = bytes.fromhex(
    "000000000000000000000000000000000500000000000000f7ffe7ff060106011c518000010000109e053400010f8a20"
    "680000000000000000000000010000040800010000070000000068fcbbbc70685c3d0000"
)


def test_decode_osd_reads_battery_alarms_and_landing_reason():
    osd = decode_osd(_OSD_HOVER)
    assert (osd["bat_alarm1_pct"], osd["bat_alarm2_pct"], osd["gohome_landing_reason"]) == (15, 10, 0)


def test_decode_osd_tolerates_payloads_without_the_alarm_bytes():
    short = decode_osd(_OSD_HOVER[:46])
    assert short is not None and short["height_m"] == 0.5
    assert "bat_alarm1_pct" not in short and "gohome_landing_reason" not in short


def test_wlm_serial_hash_peer_hash_and_destination_routing():
    from ally_neo.flight import (
        COMMITTED_WLM_MODES,
        OWN_WLM_DEVICE_ID,
        capability_query_frame,
        drone_device_id,
        drone_peer_hash,
        link_state,
        mode_follow_reply_frame,
        own_presence_frame,
        parse_mode_follow_request,
        switch_ack_frame,
        switch_completion_frame,
        switch_request_frame,
        wlm_link_report_frame,
        wlm_serial_hash,
        wlm_wifi_report_frame,
    )

    real = _fixture("beacon_0x51_13.hex")
    assert drone_peer_hash(real) == 0x99061E3D
    assert drone_device_id(real) == b"\x00\x00\x1a" + b"\x00" * 20
    assert link_state(b"\x05\x04\x04") is None  # nunca visto en el dron: no da permiso de vuelo

    serial = b"TESTVECTOR000000000\x00"
    assert wlm_serial_hash(serial) == 0x3A2B1AE1

    wrapped_default = DumlPacket.decode(wrap_5101(7, sub02_frame()))
    assert (
        struct.unpack_from("<I", wrapped_default.payload, len(wrapped_default.payload) - 13)[0] == 0xFFFFFFFF
    )

    wrapped_peer = DumlPacket.decode(wrap_5101(7, sub02_frame(), destination_hash=0x99061E3D))
    assert struct.unpack_from("<I", wrapped_peer.payload, len(wrapped_peer.payload) - 13)[0] == 0x99061E3D

    pres = DumlPacket.decode(own_presence_frame(9, nonce=0x4321, modes=COMMITTED_WLM_MODES))
    assert len(pres.payload) == 55
    assert pres.payload[1:24] == OWN_WLM_DEVICE_ID
    assert pres.payload[24:27] == b"\x05\x04\x04"
    assert pres.payload[52:54] == b"\x02\x01"
    assert pres.payload[51] == 0x04
    assert struct.unpack_from("<I", pres.payload, 39)[0] == 9
    assert struct.unpack_from("<H", pres.payload, 49)[0] == 0x4321

    follow_req = b"\x01\x00\x00" + struct.pack("<I", 0x99061E3D) + b"\x02\x01\x01\x01\x00\x00" + bytes(6)
    parsed = parse_mode_follow_request(follow_req)
    assert parsed == (2, (1, 1, 1, 0, 0))
    follow_rep = DumlPacket.decode(mode_follow_reply_frame(0x9050, 2, (1, 1, 1, 0, 0)))
    assert (follow_rep.cmd_set, follow_rep.cmd_id, follow_rep.cmd_type, follow_rep.seq) == (
        0x51,
        0x1C,
        0xC0,
        0x9050,
    )
    assert len(follow_rep.payload) == 33 and follow_rep.payload[12:17] == b"\x01\x01\x01\x00\x00"

    q41 = DumlPacket.decode(capability_query_frame(0x1111))
    assert (q41.cmd_set, q41.cmd_id, q41.cmd_type, q41.seq) == (0x51, 0x41, 0x40, 0x1111)
    assert q41.payload[9:] == b"\x06\x00\x0a\x00"

    peer_id = b"\x00\x00\x1a1581F7F8248001234567"
    s02 = DumlPacket.decode(switch_request_frame(0x2222))
    s08 = DumlPacket.decode(switch_ack_frame(0x08, 0x9123, peer_id))
    s06 = DumlPacket.decode(switch_completion_frame(0x3333, peer_id))
    s06_ack = DumlPacket.decode(switch_ack_frame(0x06, 0x9234, peer_id))
    assert s02.payload == bytes.fromhex("0504040000000200020000")
    assert (s08.cmd_id, s08.cmd_type, s08.seq, s08.payload) == (0x08, 0xC0, 0x9123, peer_id + b"\x00")
    assert (s06.cmd_id, s06.cmd_type, s06.seq, s06.payload) == (
        0x06,
        0x40,
        0x3333,
        OWN_WLM_DEVICE_ID + peer_id + bytes(5),
    )
    assert (s06_ack.cmd_id, s06_ack.cmd_type, s06_ack.seq, s06_ack.payload) == (
        0x06,
        0xC0,
        0x9234,
        peer_id + b"\x00",
    )

    r24 = DumlPacket.decode(wlm_link_report_frame(0x4444, port=9003))
    r31 = DumlPacket.decode(wlm_wifi_report_frame(0x4445, port=9003))
    assert (r24.sender, r24.receiver, r24.cmd_set, r24.cmd_id, len(r24.payload)) == (
        0x02,
        0x07,
        0x07,
        0x93,
        24,
    )
    assert (r31.sender, r31.receiver, r31.cmd_set, r31.cmd_id, len(r31.payload)) == (
        0x02,
        0x1B,
        0x07,
        0x93,
        31,
    )
    assert r31.payload[:4] == b"\x01\x2b\x23\x04"
