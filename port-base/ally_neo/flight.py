"""DJI Neo 1 WLM 0x51 handshake, flight/camera/gimbal commands, and telemetry decoders.

Verified byte-for-byte against live DJI Neo 1 sessions (josete734/console@cab0abb)
and a01769810-svg/DJI.
"""

from __future__ import annotations

import math
import struct
import time

from .duml import DumlPacket, parse_frames

# Stick channel bounds: 11-bit per axis, center 1024, usable range 364..1684.
CH_MIN = 364
CH_CENTER = 1024
CH_MAX = 1684
NEUTRAL_STICKS = (CH_CENTER, CH_CENTER, CH_CENTER, CH_CENTER)
THROTTLE_MIN_STICKS = (CH_CENTER, CH_CENTER, CH_MIN, CH_CENTER)

# FunctionControl actions (0x03/0x2A, wrapped in 0x51/0x01).
AUTO_FLY = 0x01
AUTO_LANDING = 0x02  # Note: does NOT descend Neo 1; use sustained throttle=CH_MIN instead.
HOMEPOINT_NOW = 0x03
GOHOME = 0x06
DROP_GOHOME = 0x0C
CONFIRM_LANDING = 0x1E
FORCE_LANDING = 0x1F

# Flight modes (0x03/0xF9, wrapped in 0x51/0x01).
MODE_SPOTLIGHT = 0x01
MODE_DRONIE = 0x04
MODE_CIRCLE = 0x05
MODE_ROCKET = 0x06
MODE_MANUAL = 0x09

# Default 19-char client SN matching the captured INIT and WLM 0x51/0x06+0x13 frames.
DEFAULT_CLIENT_SN19 = "2020ee4d-6aca-466f-"


def wlm_device_hash(sn19: str = DEFAULT_CLIENT_SN19) -> int:
    """Compute the 32-bit WLM device hash used in the 22-byte 0x51/0x01 tunnel trailer.

    Verified against both a01769810-svg/DJI ('2020ee4d-6aca-466f-' -> 0xACD49900)
    and lslv1243/neo-control ('TESTVECTOR000000000' -> 0x3A2B1AE1). Both are the public
    test vectors published in those repos, not data from this project's drones.
    """
    v = 0
    for b in sn19.encode("ascii") + b"_0":
        v = (v * 256 + b) % 0xFFFFFFFB
    return v


DEFAULT_WLM_HASH = wlm_device_hash(DEFAULT_CLIENT_SN19)  # 0xACD49900 -> 00 99 d4 ac
OWN_WLM_DEVICE_ID = b"\x04\x02\x00" + DEFAULT_CLIENT_SN19.encode("ascii")[:19].ljust(20, b"\x00")
DEFAULT_WLM_MODES: tuple[int, int, int, int, int] = (4, 4, 4, 0, 0)
COMMITTED_WLM_MODES: tuple[int, int, int, int, int] = (5, 4, 4, 2, 1)


def wlm_serial_hash(serial: bytes) -> int:
    """Compute the 32-bit WLM routing hash for a 20-byte drone serial (NUL-stripped + '_0')."""
    prefix = bytes(serial).split(b"\x00", 1)[0]
    v = 0
    for b in prefix + b"_0":
        v = (v * 256 + b) % 0xFFFFFFFB
    return v


def apply_deadzone(value: float, deadzone: float = 0.08) -> float:
    """Rescale [-1, 1] with a clean deadzone around 0."""
    v = max(-1.0, min(1.0, float(value)))
    if abs(v) <= deadzone:
        return 0.0
    sign = 1.0 if v > 0 else -1.0
    return sign * (abs(v) - deadzone) / (1.0 - deadzone)


def axis(x: float) -> int:
    """Map normalized joystick value [-1.0, +1.0] to DJI 11-bit channel [364..1684]."""
    x = max(-1.0, min(1.0, float(x)))
    return round(CH_CENTER + x * (CH_MAX - CH_CENTER))


def mode2_to_channels(
    lx: float,
    ly: float,
    rx: float,
    ry: float,
    *,
    gain: float = 0.35,
    yaw_gain: float = 0.50,
    throttle_gain: float = 0.45,
    deadzone: float = 0.08,
) -> tuple[int, int, int, int]:
    """Map standard DJI Mode 2 gamepad sticks to (roll, pitch, throttle, yaw) channels.

    Mode 2:
      Left stick  X -> Yaw      | Left stick  Y (+up) -> Throttle
      Right stick X -> Roll     | Right stick Y (+up) -> Pitch
    """
    yaw = axis(apply_deadzone(lx, deadzone) * yaw_gain)
    throttle = axis(apply_deadzone(ly, deadzone) * throttle_gain)
    roll = axis(apply_deadzone(rx, deadzone) * gain)
    pitch = axis(apply_deadzone(ry, deadzone) * gain)
    return (roll, pitch, throttle, yaw)


# ---------------------------------------------------------------------------
# WLM 0x51 tunnel and subscription frames
# ---------------------------------------------------------------------------
def wrap_5101(
    outer_seq: int,
    inner: bytes,
    *,
    device_hash: int = DEFAULT_WLM_HASH,
    destination_hash: int = 0xFFFFFFFF,
) -> bytes:
    """Wrap an inner DUML frame in the 0x51/0x01 WLM forwarding tunnel (22 B trailer).

    Broadcast WLM frames (0x51/0x13, 0x51/0x1C, 0x51/0x41) use destination_hash=0xFFFFFFFF;
    peer-bound service-switch frames (0x51/0x02, 0x51/0x08, 0x51/0x06) require peer_hash.
    """
    tail = struct.pack(
        "<IBIIBB7x",
        device_hash & 0xFFFFFFFF,
        2,
        outer_seq & 0xFFFFFFFF,
        destination_hash & 0xFFFFFFFF,
        1,
        0x82,  # Wi-Fi link selector (2 | (4 << 5))
    )
    return DumlPacket(
        sender=0x3B,
        receiver=0xE9,
        seq=outer_seq & 0xFFFF,
        cmd_type=0x00,
        cmd_set=0x51,
        cmd_id=0x01,
        payload=inner + tail,
    ).encode()


# Verified 8-frame INIT sequence from live DJI Fly Neo 1 sessions.
INIT_FRAMES: tuple[bytes, ...] = tuple(
    bytes.fromhex(h)
    for h in (
        "550d0433020e95e5400001981f",
        "551204c7022899e54000b70101000c0094e0",
        "552204ea02039ee540114a00000000000088d3c0000000000088d3c05f3b546af603",
        "550e04660228aae54000510654fa",
        "552504840207cde5400793012b230032303230656534642d366163612d343636662d000e2f",
        "553304c2eee90200405134000402000032303230656534642d366163612d343636662d00000000000000000000000000006b21",
        "55430474cec80000001837010200000000000000000000000000010000000000000000000000000000000000000000000000000000000000000000000000000000b506",
        "553d041ecec8000040183c0d000400010500000000000000000102000000000000000000000000010100000000000000000000000000000000000033a4",
    )
)

# Verified camera liveview frames. NEVER send 0x02/0xB3 (kills Neo 1 stream).
CAM_D8 = bytes.fromhex("551604fc0201efc64002d801000000000000000009fb")
CAM_E8 = bytes.fromhex("550d04330201f2c64002e89f50")
CAM_B5 = bytes.fromhex("5511049202010eca4002b500000000bf4d")
CAM_EB = bytes.fromhex("551e048a0201cbc94002eb00ff0b112700000a00030008007517d10722a9")
CAM_ONESHOT: tuple[bytes, ...] = (CAM_B5,)
CAM_KEEPALIVE: tuple[bytes, ...] = (CAM_D8, CAM_E8, CAM_EB)

_SUB08_PRE = bytes.fromhex("00001a")
_SUB13_TPL = bytes.fromhex(
    "0504020032303230656534642d366163612d343636662d000101010000000000000100000101010200"
    "0000b0a4180000008b2454000000"
)
_SUB13_CTR_OFFSET = 39


def sub_frame(cmd_id: int, dseq: int, cmd_type: int, payload: bytes) -> bytes:
    return DumlPacket(0xEE, 0xE9, dseq & 0xFFFF, cmd_type, 0x51, cmd_id, payload).encode()


def wlm_link_report_frame(
    dseq: int,
    *,
    port: int = 9003,
    sn19: str = DEFAULT_CLIENT_SN19,
) -> bytes:
    """0x07/0x93 link24 report (0x02 -> 0x07, 24 B) sent on Wi-Fi bootstrap and 0x07/0x94."""
    sn_bytes = sn19.encode("ascii")[:19].ljust(20, b"\x00")
    payload = b"\x01" + struct.pack("<H", port & 0xFFFF) + b"\x00" + sn_bytes
    return DumlPacket(0x02, 0x07, dseq & 0xFFFF, 0x40, 0x07, 0x93, payload).encode()


def wlm_wifi_report_frame(
    dseq: int,
    *,
    port: int = 9003,
    sn19: str = DEFAULT_CLIENT_SN19,
) -> bytes:
    """0x07/0x93 wifi31 report (0x02 -> 0x1B, 31 B) sent upon observing 0x07/0x94 from host 0x07."""
    sn_bytes = sn19.encode("ascii")[:19].ljust(24, b"\x00")
    payload = b"\x01" + struct.pack("<H", port & 0xFFFF) + b"\x04\x00\x00\x00" + sn_bytes
    return DumlPacket(0x02, 0x1B, dseq & 0xFFFF, 0x40, 0x07, 0x93, payload).encode()


def own_presence_frame(
    counter: int,
    *,
    nonce: int = 0x248B,
    modes: tuple[int, int, int, int, int] = DEFAULT_WLM_MODES,
    dseq: int = 0,
) -> bytes:
    """55-byte WLM v5 APP presence beacon (0xEE -> 0xE9, 0x51/0x13, flags=0x04 without V3/nego)."""
    if len(modes) != 5:
        raise ValueError("WLM modes must be a 5-tuple")
    nonce16 = (nonce & 0xFFFF) or 1
    payload = bytearray(55)
    payload[0] = 5
    payload[1:24] = OWN_WLM_DEVICE_ID
    payload[24:27] = bytes(modes[:3])
    payload[33:39] = b"\x00\x00\x01\x00\x00\x01"
    struct.pack_into("<I", payload, 39, counter & 0xFFFFFFFF)
    struct.pack_into("<H", payload, 49, nonce16)
    payload[51] = 0x04
    payload[52:54] = bytes(modes[3:5])
    return sub_frame(0x13, dseq, 0x00, bytes(payload))


def parse_mode_follow_request(
    payload: bytes,
) -> tuple[int, tuple[int, int, int, int, int]] | None:
    """Decode a 19-byte 0x51/0x1C ModeFollowRequest into (scene, 5-tuple modes)."""
    if len(payload) != 19:
        return None
    version, _dev_idx, dev_type = payload[0], payload[1], payload[2]
    dev_hash = struct.unpack_from("<I", payload, 3)[0]
    if dev_type != 0 or dev_hash == 0 or version not in (0, 1):
        return None
    scene = payload[7]
    cmd_m, lv_m, cd_m = payload[8], payload[9], payload[10]
    if version:
        lv_svc, dl_svc = payload[11], payload[12]
    else:
        lv_svc, dl_svc = int(lv_m == 3), int(cd_m == 4)
    if not (0 <= cmd_m <= 7 and 0 <= lv_m <= 7 and 0 <= cd_m <= 7 and 0 <= lv_svc <= 2 and 0 <= dl_svc <= 1):
        return None
    return scene, (cmd_m, lv_m, cd_m, lv_svc, dl_svc)


def mode_follow_reply_frame(
    seq: int,
    scene: int,
    modes: tuple[int, int, int, int, int],
    *,
    result: int = 0,
    own_hash: int = DEFAULT_WLM_HASH,
) -> bytes:
    """33-byte 0x51/0x1C ModeFollowReply (0xEE -> 0xE9, cmd_type=0xC0, echoing seq)."""
    payload = (
        b"\x01\x02\x04"
        + struct.pack("<I", own_hash & 0xFFFFFFFF)
        + bytes((scene & 0xFF,))
        + struct.pack("<i", result)
        + bytes(modes)
        + bytes(16)
    )
    return sub_frame(0x1C, seq, 0xC0, payload)


def capability_query_frame(dseq: int, *, own_hash: int = DEFAULT_WLM_HASH) -> bytes:
    """13-byte 0x51/0x41 WLM module capability read (CAP6 + CAP10)."""
    body = b"\x20\x01\x00" + struct.pack("<I", own_hash & 0xFFFFFFFF) + b"\x04\x00\x06\x00\x0a\x00"
    return sub_frame(0x41, dseq, 0x40, body)


def switch_request_frame(
    dseq: int = 0x0072,
    modes: tuple[int, int, int, int, int] = DEFAULT_WLM_MODES,
) -> bytes:
    """11-byte 0x51/0x02 Wi-Fi service switch trigger (wrap with destination_hash=peer_hash)."""
    body = bytes((5, 4, 4, 0, 0, 0x00, 0x02, 0, 2, modes[3] & 0xFF, modes[4] & 0xFF))
    return sub_frame(0x02, dseq, 0x40, body)


def switch_ack_frame(cmd_id: int, seq: int, producer_id: bytes, *, status: int = 0) -> bytes:
    """24-byte 0x51/0x08 or 0x51/0x06 bilateral switch ACK (cmd_type=0xC0, echoing seq)."""
    if cmd_id not in (0x06, 0x08):
        raise ValueError(f"switch ACK cmd_id must be 0x06 or 0x08, got {cmd_id:#x}")
    if len(producer_id) != 23:
        raise ValueError(f"producer_id must be 23 bytes, got {len(producer_id)}")
    return sub_frame(cmd_id, seq, 0xC0, producer_id + bytes((status & 0xFF,)))


def switch_completion_frame(
    dseq: int,
    peer_id: bytes,
    *,
    own_id: bytes = OWN_WLM_DEVICE_ID,
    status: int = 0,
    detail: int = 0,
) -> bytes:
    """51-byte 0x51/0x06 bilateral switch completion (wrap with destination_hash=peer_hash)."""
    if len(peer_id) != 23 or len(own_id) != 23:
        raise ValueError("WLM switch completion requires 23-byte own_id and peer_id")
    body = own_id + peer_id + bytes((status & 0xFF,)) + struct.pack("<I", detail & 0xFFFFFFFF)
    return sub_frame(0x06, dseq, 0x40, body)


def sub02_frame() -> bytes:
    return switch_request_frame(0x0072)


def sub06_frame(serial: bytes) -> bytes:
    if len(serial) != 20:
        raise ValueError(f"drone serial must be 20 bytes, got {len(serial)}")
    return switch_completion_frame(0x0074, _SUB08_PRE + serial)


def sub08_frame(serial: bytes) -> bytes:
    if len(serial) != 20:
        raise ValueError(f"drone serial must be 20 bytes, got {len(serial)}")
    return switch_ack_frame(0x08, 0x0000, _SUB08_PRE + serial)


def sub13_frame(counter: int) -> bytes:
    tpl = bytearray(_SUB13_TPL)
    tpl[_SUB13_CTR_OFFSET] = counter & 0xFF
    return sub_frame(0x13, 0x0074, 0x00, bytes(tpl))


def drone_device_id(datagram: bytes) -> bytes | None:
    """Extract the 23-byte WLM peer device_id (type/index/model + 20B serial) from 0x51 frames."""
    for f in parse_frames(datagram):
        if f.cmd_set == 0x51 and f.sender == 0xE9:
            if f.cmd_id == 0x13 and len(f.payload) >= 24:
                return f.payload[1:24]
            if f.cmd_id in (0x08, 0x06) and f.cmd_type == 0x40 and len(f.payload) >= 23:
                return f.payload[:23]
    return None


def drone_serial(datagram: bytes) -> bytes | None:
    """Extract the live 20-byte drone serial from 0x51/0x08 or 0x51/0x13 (sender=0xE9)."""
    for f in parse_frames(datagram):
        if f.cmd_set == 0x51 and f.sender == 0xE9:
            if f.cmd_id == 0x08 and len(f.payload) >= 23:
                return f.payload[3:23]
            if f.cmd_id == 0x13 and len(f.payload) >= 24:
                return f.payload[4:24]
    return None


def drone_peer_hash(datagram: bytes, serial: bytes | None = None) -> int | None:
    """Extract the drone's 32-bit WLM routing hash from its 0x51/0x01 trailer or 20-byte serial."""
    for outer in parse_frames(datagram, recurse_tunnel=False):
        if (
            (outer.sender, outer.receiver, outer.cmd_set, outer.cmd_id) == (0x27, 0xEE, 0x51, 0x01)
            and len(outer.payload) >= 35
        ):
            if any(inner.sender == 0xE9 for inner in parse_frames(outer.payload[:-22], recurse_tunnel=False)):
                h = struct.unpack_from("<I", outer.payload, len(outer.payload) - 22)[0]
                if h not in (0, 0xFFFFFFFF):
                    return h
    if serial is not None and any(serial):
        return wlm_serial_hash(serial)
    dev_id = drone_device_id(datagram)
    if dev_id is not None and any(dev_id[3:23]):
        return wlm_serial_hash(dev_id[3:23])
    return None


def beacon_modes(datagram: bytes) -> bytes | None:
    """payload[24:27] of the drone's own 0x51/0x13 beacon (sender 0xE9): its WLM link mode per path."""
    for f in parse_frames(datagram):
        if f.cmd_set == 0x51 and f.cmd_id == 0x13 and f.sender == 0xE9 and len(f.payload) >= 27:
            return f.payload[24:27]
    return None


def beacon_flags(datagram: bytes) -> int | None:
    """payload[51] of the drone's own 55-byte 0x51/0x13 beacon (bit 0x40 = ability negotiation)."""
    for f in parse_frames(datagram):
        if f.cmd_set == 0x51 and f.cmd_id == 0x13 and f.sender == 0xE9 and len(f.payload) >= 52:
            return f.payload[51]
    return None


def link_state(modes: bytes) -> str | None:
    """'granted' = Wi-Fi (04 04 04: 761/761 beacons on 2026-12-05), 'denied' = SDR (01 01 01, unseen),
    else None.

    It is the drone's link mode, not a control permission: the proof that it obeys is the AUTO_FLY ACK
    and the flight mode in the telemetry.
    """
    return {b"\x04\x04\x04": "granted", b"\x01\x01\x01": "denied"}.get(bytes(modes))


def authority_state(datagram: bytes) -> str | None:
    """Link state from the drone's beacon in ``datagram``; None without a beacon or with an unknown mode."""
    modes = beacon_modes(datagram)
    return None if modes is None else link_state(modes)


# ---------------------------------------------------------------------------
# Flight, gimbal, and camera commands
# ---------------------------------------------------------------------------
def stick_payload(
    roll: int,
    pitch: int,
    throttle: int,
    yaw: int,
    counter_ms: int,
) -> bytes:
    """28-byte payload for 0x01/0x0A sticks (4x11-bit LE + uint16 ms timestamp)."""
    chans = (
        (roll & 0x7FF)
        | ((pitch & 0x7FF) << 11)
        | ((throttle & 0x7FF) << 22)
        | ((yaw & 0x7FF) << 33)
    )
    return (
        b"\x01\x0d\x00"
        + chans.to_bytes(6, "little")
        + b"\x40\x00\x02\x00\x00\x06\x55\x01\x04\x56\x08"
        + struct.pack("<H", counter_ms & 0xFFFF)
        + b"\x00" * 6
    )


def stick_frame(
    dseq: int,
    roll: int,
    pitch: int,
    throttle: int,
    yaw: int,
    counter_ms: int | None = None,
) -> bytes:
    if counter_ms is None:
        counter_ms = int(time.time() * 1000) & 0xFFFF
    return DumlPacket(
        0x02,
        0xA9,
        dseq,
        0x00,
        0x01,
        0x0A,
        stick_payload(roll, pitch, throttle, yaw, counter_ms),
    ).encode()


def authority_frame(
    dseq: int,
    state: int = 0x02,
    lat_e6: int = 0,
    lon_e6: int = 0,
    ts: int | None = None,
) -> bytes:
    """0x03/0x20 SendGpsToFlyc (raw, 1 Hz). state=0x02 without GPS, 0x03 with GPS."""
    if state == 0x02:
        lat_e6 = lon_e6 = 0
    ts = int(time.time()) if ts is None else ts
    payload = bytes((state,)) + struct.pack("<iiI", lat_e6, lon_e6, ts & 0xFFFFFFFF)
    return DumlPacket(0x02, 0x03, dseq, 0x40, 0x03, 0x20, payload).encode()


def mode_frame(dseq: int, mode: int = MODE_MANUAL) -> bytes:
    """0x03/0xF9 set flight mode (0x09 = Manual). Send wrapped in 0x51/0x01 at 10 Hz."""
    return DumlPacket(
        0x02,
        0x17,
        dseq,
        0x40,
        0x03,
        0xF9,
        bytes.fromhex("878867a3") + bytes((mode & 0xFF, 0, 0, 0)),
    ).encode()


def funcctrl_frame(dseq: int, action: int) -> bytes:
    """0x03/0x2A FunctionControl (AUTO_FLY=1, FORCE_LANDING=0x1F). Send wrapped in 0x51/0x01."""
    return DumlPacket(0x02, 0x03, dseq, 0x40, 0x03, 0x2A, bytes((action & 0xFF,))).encode()


def gimbal_control_frame(
    dseq: int,
    v_pitch: int,
    v_roll: int = CH_CENTER,
    v_yaw: int = CH_CENTER,
) -> bytes:
    """0x04/0x01 Gimbal velocity control (verified on Neo 1). 1024 = stop; wrapped in 0x51/0x01."""
    body = struct.pack("<HHH", v_pitch & 0xFFFF, v_roll & 0xFFFF, v_yaw & 0xFFFF)
    return DumlPacket(0x02, 0x04, dseq, 0x40, 0x04, 0x01, body).encode()


def gimbal_seek_speed(target_deg: float, pitch_deg: float) -> float:
    """Velocidad de gimbal [-0.5..+0.5] (+ = arriba) para llevar el pitch medido al objetivo; 0 = llegado.

    Neo 1 (pcap 2026-12-05): en tierra ignora 0x04/0x14 y 0x04/0x01; en vuelo 0x04/0x01 (LT/RT) sí mueve.
    """
    err = target_deg - pitch_deg
    if abs(err) <= 1.5:
        return 0.0
    v = err / 40.0
    return max(-0.5, min(0.5, v if abs(v) >= 0.12 else math.copysign(0.12, v)))


def gimbal_abs_angle_frame(
    dseq: int,
    pitch_deg: float,
    *,
    flags: int = 0x01,
    duration_ds: int = 5,
) -> bytes:
    """0x04/0x14 Gimbal absolute angle (tenths of degree, negative=down). Wrapped in 0x51/0x01."""
    pitch10 = max(-900, min(600, round(pitch_deg * 10)))
    body = struct.pack("<hhhBB", pitch10, 0, 0, flags & 0xFF, duration_ds & 0xFF)
    return DumlPacket(0x02, 0x04, dseq, 0x40, 0x04, 0x14, body).encode()


def wifi_keyframe_request(dseq: int, ssfn: int = 0) -> bytes:
    """0x18/0x47 SDK Wi-Fi keyframe request (0x02 -> 0xE9). Safe alternative to 0x02/0xB3."""
    payload = b"\x00\x08" + struct.pack("<I", ssfn & 0xFFFFFFFF) + b"\x01\x00\x00\x00"
    return DumlPacket(0x02, 0xE9, dseq, 0x00, 0x18, 0x47, payload).encode()


# ---------------------------------------------------------------------------
# Telemetry decoders (OSD 0x03/0x43, Battery 0x0D/0x02, Gimbal 0x04/0x05, Home 0x03/0x44)
# ---------------------------------------------------------------------------
FLYC_STATE: dict[int, str] = {
    0x00: "Manual",
    0x01: "Atti",
    0x02: "Atti_CL",
    0x03: "Atti_Hover",
    0x04: "Hover",
    0x05: "GPS_Brake",
    0x06: "GPS_Atti",
    0x07: "GPS_CL",
    0x08: "GPS_HomeLock",
    0x09: "GPS_HotPoint",
    0x0A: "AssistedTakeoff",
    0x0B: "AutoTakeoff",
    0x0C: "AutoLanding",
    0x0D: "AttiLanding",
    0x0E: "NaviGo",
    0x0F: "GoHome",
    0x10: "ClickGo",
    0x11: "Joystick",
    0x1E: "FPV",
    0x1F: "SPORT",
    0x20: "NOVICE",
    0x21: "FORCE_LANDING",
}

# gohome_state (bits 5-7 del estado del OSD): nombres del disector de dji-firmware-tools.
# Hipótesis: ninguno distinto de 0 visto aún en el Neo.
GOHOME_STATE: dict[int, str] = {
    0: "STANDBY", 1: "PREASCENDING", 2: "ALIGN", 3: "ASCENDING",
    4: "CRUISE", 5: "BRAKING", 6: "BYPASSING", 7: "OTHER",
}

START_FAIL: dict[int, str] = {
    0x00: "OK",
    0x01: "Compass error",
    0x02: "Assistant protected",
    0x03: "Device lock protect",
    0x04: "Off radius limit landed",
    0x05: "IMU need calib",
    0x09: "Attitude error",
    0x0A: "Novice mode sin GPS",
    0x0D: "Batería muy baja",
    0x12: "Batería no lista",
    0x16: "Producto sin activar",
    0x17: "Zona restringida",
    0x19: "Error ESC",
    0x1A: "IMU iniciando",
    0x1B: "Actualización en curso",
    0x1E: "Inclinación excesiva",
    0x29: "SN inválido",
    0x2D: "GPS desconectado",
}


def decode_osd(payload: bytes) -> dict | None:
    """Decode OSD General 0x03/0x43. Note: on_ground & batt_remain are unreliable on Neo 1."""
    if len(payload) < 39:
        return None
    cs = struct.unpack_from("<I", payload, 32)[0]
    lon = struct.unpack_from("<d", payload, 0)[0]
    lat = struct.unpack_from("<d", payload, 8)[0]
    if abs(lat) <= 1.6:
        lat = math.degrees(lat)
        lon = math.degrees(lon)
    d: dict = {
        "lat": lat,
        "lon": lon,
        "flyc_state": payload[30] & 0x7F,
        "flyc_state_name": FLYC_STATE.get(payload[30] & 0x7F, f"0x{payload[30] & 0x7F:02x}"),
        "latest_cmd": payload[31],
        "on_ground": bool(cs & 0x02),
        "in_air": bool(cs & 0x04),
        "motor_on": bool(cs & 0x08),
        "usonic_on": bool(cs & 0x10),
        "gohome_state": (cs >> 5) & 0x7,
        "mvo_used": bool(cs & 0x100),
        "batt_req_land": bool(cs & 0x400),
        "gps_used": bool(cs & 0x8000),
        "gps_level": (cs >> 18) & 0xF,
        "start_fail_reason": payload[38] & 0x7F,
        "start_fail_text": START_FAIL.get(payload[38] & 0x7F, f"0x{payload[38] & 0x7F:02x}"),
        "start_fail_happened": bool(payload[38] & 0x80),
        "height_m": struct.unpack_from("<h", payload, 16)[0] / 10.0,
        "vgx": struct.unpack_from("<h", payload, 18)[0] / 10.0,
        "vgy": struct.unpack_from("<h", payload, 20)[0] / 10.0,
        "vgz": struct.unpack_from("<h", payload, 22)[0] / 10.0,
        "pitch": struct.unpack_from("<h", payload, 24)[0] / 10.0,
        "roll": struct.unpack_from("<h", payload, 26)[0] / 10.0,
        "yaw": struct.unpack_from("<h", payload, 28)[0] / 10.0,
        "sats": payload[36],
    }
    if len(payload) >= 42:
        d["ultrasonic_m"] = payload[41] / 10.0
    if len(payload) >= 47:
        d["gohome_landing_reason"] = payload[37]
        d["bat_alarm1_pct"] = payload[45] & 0x7F
        d["bat_alarm2_pct"] = payload[46] & 0x7F
    return d


def decode_battery(payload: bytes) -> dict | None:
    """Decode Battery Dynamic Data 0x0D/0x02 (real SoC % and voltage mV on Neo 1)."""
    if len(payload) < 21:
        return None
    return {
        "voltage_mv": struct.unpack_from("<I", payload, 1)[0],
        "current_ma": struct.unpack_from("<i", payload, 5)[0],
        "full_mah": struct.unpack_from("<I", payload, 9)[0],
        "remain_mah": struct.unpack_from("<I", payload, 13)[0],
        "temp_raw": struct.unpack_from("<H", payload, 17)[0],
        "cells": payload[19],
        "soc": payload[20],
    }


def decode_gimbal(payload: bytes) -> dict | None:
    """Decode Gimbal Push Position 0x04/0x05 (tenths of degree)."""
    if len(payload) < 6:
        return None
    return {
        "pitch": struct.unpack_from("<h", payload, 0)[0] / 10.0,
        "roll": struct.unpack_from("<h", payload, 2)[0] / 10.0,
        "yaw": struct.unpack_from("<h", payload, 4)[0] / 10.0,
    }


def decode_home_point(payload: bytes) -> dict | None:
    """Decode Home Point 0x03/0x44, rejecting DJI's 800000.0 empty sentinel."""
    if len(payload) < 24:
        return None
    lon = struct.unpack_from("<d", payload, 0)[0]
    lat = struct.unpack_from("<d", payload, 8)[0]
    if abs(lat) <= 1.6:
        lat = math.degrees(lat)
        lon = math.degrees(lon)
    if not (-90.0 <= lat <= 90.0 and -180.0 <= lon <= 180.0):
        return None
    state = struct.unpack_from("<H", payload, 20)[0]
    return {
        "lat": lat,
        "lon": lon,
        "alt": struct.unpack_from("<f", payload, 16)[0],
        "homepoint_set": bool(state & 0x01),
        "has_go_home": bool(state & 0x80),
        "go_home_height": struct.unpack_from("<H", payload, 22)[0],
    }
