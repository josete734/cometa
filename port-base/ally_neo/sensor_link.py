"""Binary sensor-link protocol (ALLY-POD v1 <-> ALLY-BASE v1 Hub <-> Cometa).

Implements the exact wire format shared with:
  - ally-neo/firmware/pod_feather_c6/src/main.cpp (zero-solder v1)
  - ally-neo/firmware/pod_nanoc6/src/main.cpp (legacy compact)
  - ally-neo/firmware/hub_ally_base/src/main.cpp

Zero mandatory external dependencies: works standalone for framing/parsing/tests,
uses `pyserial` when available for COM-port reading from ALLY-BASE, or `bleak`
for direct BLE connection to the pod.
"""

from __future__ import annotations

import struct
import threading
import time
from dataclasses import dataclass

POD_MAGIC = 0x4C41  # "AL" little-endian
POD_VERSION = 1
GW_SYNC = b"\xAA\x55"

TLV_TOF_FRONT = 0x01
TLV_TOF_DOWN = 0x02
TLV_RADAR_TRACK = 0x03
TLV_BATTERY = 0x05
TLV_STATUS = 0x07

TOF_INVALID_MM = 0xFFFF
STATUS_FRONT_OK = 0x01
STATUS_DOWN_OK = 0x02
STATUS_LOW_BAT = 0x04

SERVICE_UUID = "6e400001-b5a3-f393-e0a9-e50e24dcca9e"
CHAR_TX_UUID = "6e400003-b5a3-f393-e0a9-e50e24dcca9e"


def crc16_ccitt(data: bytes | bytearray | memoryview) -> int:
    """CRC-16/CCITT-FALSE (poly 0x1021, init 0xFFFF), identical to C++ firmware."""
    crc = 0xFFFF
    for byte in data:
        crc ^= byte << 8
        for _ in range(8):
            crc = ((crc << 1) ^ 0x1021) & 0xFFFF if (crc & 0x8000) else (crc << 1) & 0xFFFF
    return crc


@dataclass(frozen=True)
class TofSample:
    dist_mm: int | None
    strength: int
    temp_c: float

    @property
    def dist_m(self) -> float | None:
        return None if self.dist_mm is None else self.dist_mm / 1000.0


@dataclass(frozen=True)
class BatterySample:
    vbat_mv: int
    soc_pct: int

    @property
    def voltage_v(self) -> float:
        return self.vbat_mv / 1000.0


@dataclass(frozen=True)
class PodPacket:
    version: int
    device_id: int
    seq: int
    t_pod_us: int
    tof_front: TofSample | None
    tof_down: TofSample | None
    status_flags: int
    battery: BatterySample | None = None
    unknown_tlvs: tuple[tuple[int, bytes], ...] = ()


@dataclass(frozen=True)
class GatewayFrame:
    flags: int
    rssi_dbm: int
    t_gw_ms: int
    gateway_id: int
    pod: PodPacket
    t_recv_monotonic: float


def encode_pod_packet(
    *,
    seq: int,
    t_pod_us: int,
    tof_front: TofSample | None = None,
    tof_down: TofSample | None = None,
    battery: BatterySample | None = None,
    status_flags: int = 0,
    device_id: int = 1,
    extra_tlvs: tuple[tuple[int, bytes], ...] = (),
) -> bytes:
    """Encode a Pod binary packet (useful for simulation, bench replay and unit tests)."""
    tlvs: list[tuple[int, bytes]] = []
    for tlv_type, sample in ((TLV_TOF_FRONT, tof_front), (TLV_TOF_DOWN, tof_down)):
        if sample is not None:
            dist = TOF_INVALID_MM if sample.dist_mm is None else sample.dist_mm
            temp_deci = round(sample.temp_c * 10)
            tlvs.append((tlv_type, struct.pack("<HHh", dist, sample.strength, temp_deci)))
    if battery is not None:
        tlvs.append((TLV_BATTERY, struct.pack("<HB", battery.vbat_mv, battery.soc_pct & 0xFF)))
    tlvs.append((TLV_STATUS, struct.pack("<H", status_flags)))
    tlvs.extend(extra_tlvs)

    header = struct.pack(
        "<HBBBIB", POD_MAGIC, POD_VERSION, device_id, seq & 0xFF, t_pod_us & 0xFFFFFFFF, len(tlvs)
    )
    body = bytearray(header)
    for tlv_type, payload in tlvs:
        body.append(tlv_type & 0xFF)
        body.append(len(payload) & 0xFF)
        body.extend(payload)
    body.extend(struct.pack("<H", crc16_ccitt(body)))
    return bytes(body)


def decode_pod_packet(raw: bytes | bytearray | memoryview) -> PodPacket:
    """Validate CRC16 and decode a binary Pod TLV packet."""
    if len(raw) < 12:
        raise ValueError(f"Pod packet too short: {len(raw)} bytes")
    expected_crc = struct.unpack_from("<H", raw, len(raw) - 2)[0]
    actual_crc = crc16_ccitt(memoryview(raw)[:-2])
    if expected_crc != actual_crc:
        raise ValueError(f"Pod CRC mismatch: expected 0x{expected_crc:04X}, got 0x{actual_crc:04X}")

    magic, version, device_id, seq, t_pod_us, count = struct.unpack_from("<HBBBIB", raw, 0)
    if magic != POD_MAGIC:
        raise ValueError(f"Bad pod magic: 0x{magic:04X}")
    if version != POD_VERSION:
        raise ValueError(f"Unsupported pod protocol version: {version}")

    pos = 10
    end = len(raw) - 2
    tof_front: TofSample | None = None
    tof_down: TofSample | None = None
    battery: BatterySample | None = None
    status_flags = 0
    unknown: list[tuple[int, bytes]] = []

    for _ in range(count):
        if pos + 2 > end:
            raise ValueError("Truncated TLV header")
        tlv_type, tlv_len = raw[pos], raw[pos + 1]
        pos += 2
        if pos + tlv_len > end:
            raise ValueError("Truncated TLV payload")
        val = bytes(raw[pos : pos + tlv_len])
        pos += tlv_len

        if tlv_type in (TLV_TOF_FRONT, TLV_TOF_DOWN) and tlv_len == 6:
            dist_raw, strength, temp_x10 = struct.unpack("<HHh", val)
            sample = TofSample(
                dist_mm=None if dist_raw == TOF_INVALID_MM else dist_raw,
                strength=strength,
                temp_c=temp_x10 / 10.0,
            )
            if tlv_type == TLV_TOF_FRONT:
                tof_front = sample
            else:
                tof_down = sample
        elif tlv_type == TLV_BATTERY and tlv_len == 3:
            vbat_mv, soc_pct = struct.unpack("<HB", val)
            battery = BatterySample(vbat_mv=vbat_mv, soc_pct=soc_pct)
        elif tlv_type == TLV_STATUS and tlv_len == 2:
            status_flags = struct.unpack("<H", val)[0]
        else:
            unknown.append((tlv_type, val))

    return PodPacket(
        version=version,
        device_id=device_id,
        seq=seq,
        t_pod_us=t_pod_us,
        tof_front=tof_front,
        tof_down=tof_down,
        status_flags=status_flags,
        battery=battery,
        unknown_tlvs=tuple(unknown),
    )


def encode_gateway_frame(
    pod_payload: bytes,
    *,
    rssi_dbm: int = -65,
    t_gw_ms: int = 0,
    gateway_id: int = 1,
    flags: int = 0x01,
) -> bytes:
    """Wrap a Pod payload into the ALLY-BASE USB serial frame (`AA 55 ... CRC16`)."""
    body_len = 7 + len(pod_payload)
    hdr = struct.pack(
        "<HBbIB", body_len, flags & 0xFF, rssi_dbm, t_gw_ms & 0xFFFFFFFF, gateway_id & 0xFF
    )
    inner = hdr + pod_payload
    return GW_SYNC + inner + struct.pack("<H", crc16_ccitt(inner))


class GatewayStreamDecoder:
    """Incremental resynchronising parser for USB serial byte streams from ALLY-BASE."""

    def __init__(self) -> None:
        self._buf = bytearray()
        self.frames_ok = 0
        self.frames_bad_crc = 0

    def feed(self, chunk: bytes | bytearray, now: float | None = None) -> list[GatewayFrame]:
        self._buf.extend(chunk)
        out: list[GatewayFrame] = []
        ts = time.monotonic() if now is None else now

        while True:
            idx = self._buf.find(GW_SYNC)
            if idx < 0:
                if len(self._buf) > 1:
                    del self._buf[:-1]
                break
            if idx > 0:
                del self._buf[:idx]
            if len(self._buf) < 4:
                break

            body_len = struct.unpack_from("<H", self._buf, 2)[0]
            if body_len < 19 or body_len > 256:
                del self._buf[:2]
                continue

            total_len = 2 + 2 + body_len + 2  # sync + len + body + crc16
            if len(self._buf) < total_len:
                break

            inner = bytes(self._buf[2 : 4 + body_len])
            expected_crc = struct.unpack_from("<H", self._buf, 4 + body_len)[0]
            if crc16_ccitt(inner) != expected_crc:
                self.frames_bad_crc += 1
                del self._buf[:2]
                continue

            flags, rssi, t_gw_ms, gw_id = struct.unpack_from("<BbIB", self._buf, 4)
            pod_bytes = bytes(self._buf[11 : 4 + body_len])
            del self._buf[:total_len]

            try:
                pod = decode_pod_packet(pod_bytes)
            except ValueError:
                self.frames_bad_crc += 1
                continue

            self.frames_ok += 1
            out.append(
                GatewayFrame(
                    flags=flags,
                    rssi_dbm=rssi,
                    t_gw_ms=t_gw_ms,
                    gateway_id=gw_id,
                    pod=pod,
                    t_recv_monotonic=ts,
                )
            )

        return out


class SensorStore:
    """Thread-safe latest sensor state for non-blocking Cometa HUD consumption."""

    def __init__(self, stale_after_s: float = 1.0) -> None:
        self._lock = threading.Lock()
        self._latest: GatewayFrame | None = None
        self._stale_after_s = stale_after_s

    def update(self, frame: GatewayFrame) -> None:
        with self._lock:
            self._latest = frame

    def latest(self, now: float | None = None) -> GatewayFrame | None:
        ts = time.monotonic() if now is None else now
        with self._lock:
            if self._latest is None:
                return None
            if ts - self._latest.t_recv_monotonic > self._stale_after_s:
                return None
            return self._latest
