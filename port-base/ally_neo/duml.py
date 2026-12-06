"""DUML v1 framing, CRCs, recursive tunnel parsing, and incremental stream decoder.

Matches the DJI Neo 1/2 wire format over both UDP 9003 (SWUDP) and BLE GATT 0xFFF0:
  [0]     0x55 SOF
  [1:3]   (version << 10) | length   (version = 1 -> bit 10 set; length = 13 + len(payload))
  [3]     CRC-8  (reflected poly 0x8C, init 0x77) over bytes [0:3]
  [4]     sender
  [5]     receiver
  [6:8]   seq    (uint16 LE)
  [8]     cmd_type / attr (0x00 push, 0x40 request, 0x80/0xC0 response)
  [9]     cmd_set
  [10]    cmd_id
  [11:-2] payload
  [-2:]   CRC-16 (reflected poly 0x8408, init 0x3692) over bytes [0:-2]
"""

from __future__ import annotations

from collections.abc import Iterator
from dataclasses import dataclass

SOF = 0x55


def _build_crc8_table() -> tuple[int, ...]:
    table: list[int] = []
    for i in range(256):
        c = i
        for _ in range(8):
            c = ((c >> 1) ^ 0x8C) if (c & 1) else (c >> 1)
        table.append(c & 0xFF)
    return tuple(table)


def _build_crc16_table() -> tuple[int, ...]:
    table: list[int] = []
    for i in range(256):
        v = i
        for _ in range(8):
            v = ((v >> 1) ^ 0x8408) if (v & 1) else (v >> 1)
        table.append(v & 0xFFFF)
    return tuple(table)


_CRC8_TABLE = _build_crc8_table()
_CRC16_TABLE = _build_crc16_table()


def crc8(data: bytes | bytearray | memoryview, seed: int = 0x77) -> int:
    """Reflected CRC-8 (poly 0x31 / 0x8C, seed 0x77) for DUML header [0:3]."""
    c = seed & 0xFF
    for b in data:
        c = _CRC8_TABLE[c ^ b]
    return c


def crc16(data: bytes | bytearray | memoryview, seed: int = 0x3692) -> int:
    """Reflected CRC-16 (poly 0x1021 / 0x8408, seed 0x3692) for DUML frame."""
    v = seed & 0xFFFF
    for b in data:
        v = ((v >> 8) ^ _CRC16_TABLE[(v ^ b) & 0xFF]) & 0xFFFF
    return v


@dataclass(frozen=True)
class DumlPacket:
    sender: int
    receiver: int
    seq: int
    cmd_type: int
    cmd_set: int
    cmd_id: int
    payload: bytes = b""
    version: int = 1

    def encode(self) -> bytes:
        length = 13 + len(self.payload)
        if length > 0x3FF:
            raise ValueError(f"DUML frame too long: {length} bytes")
        len_ver = ((self.version & 0x3F) << 10) | (length & 0x3FF)
        head = bytes((SOF, len_ver & 0xFF, (len_ver >> 8) & 0xFF))
        head += bytes((crc8(head),))
        body = (
            head
            + bytes(
                (
                    self.sender & 0xFF,
                    self.receiver & 0xFF,
                    self.seq & 0xFF,
                    (self.seq >> 8) & 0xFF,
                    self.cmd_type & 0xFF,
                    self.cmd_set & 0xFF,
                    self.cmd_id & 0xFF,
                )
            )
            + self.payload
        )
        c = crc16(body)
        return body + bytes((c & 0xFF, (c >> 8) & 0xFF))

    @classmethod
    def decode(cls, raw: bytes) -> DumlPacket:
        if len(raw) < 13 or raw[0] != SOF:
            raise ValueError("invalid DUML frame header")
        word = raw[1] | (raw[2] << 8)
        length = word & 0x3FF
        version = word >> 10
        if length != len(raw) or length < 13:
            raise ValueError(f"DUML length mismatch: header={length} actual={len(raw)}")
        if crc8(raw[:3]) != raw[3]:
            raise ValueError("DUML header CRC-8 mismatch")
        if crc16(raw[:-2]) != (raw[-2] | (raw[-1] << 8)):
            raise ValueError("DUML frame CRC-16 mismatch")
        return cls(
            sender=raw[4],
            receiver=raw[5],
            seq=raw[6] | (raw[7] << 8),
            cmd_type=raw[8],
            cmd_set=raw[9],
            cmd_id=raw[10],
            payload=bytes(raw[11:-2]),
            version=version,
        )

    def __str__(self) -> str:
        return (
            f"{self.sender:#04x}->{self.receiver:#04x} "
            f"set={self.cmd_set:#04x} id={self.cmd_id:#04x} "
            f"type={self.cmd_type:#04x} seq={self.seq} payload={self.payload.hex()}"
        )


# Backward-compatible aliases used by tests/callers.
Frame = DumlPacket


def encode(
    sender: int,
    receiver: int,
    seq: int,
    cmd_type: int,
    cmd_set: int,
    cmd_id: int,
    payload: bytes = b"",
) -> bytes:
    return DumlPacket(sender, receiver, seq, cmd_type, cmd_set, cmd_id, payload).encode()


def parse_frames(buf: bytes, *, recurse_tunnel: bool = True, depth: int = 0) -> Iterator[DumlPacket]:
    """Yield every valid DUML v1 frame in ``buf``, optionally recursing into 0x51/0x01 tunnels."""
    i = 0
    n = len(buf)
    while i < n:
        if buf[i] != SOF:
            i += 1
            continue
        if i + 4 > n:
            break
        word = buf[i + 1] | (buf[i + 2] << 8)
        length = word & 0x3FF
        version = word >> 10
        if length < 13 or i + length > n or crc8(buf[i : i + 3]) != buf[i + 3]:
            i += 1
            continue
        chunk = buf[i : i + length]
        if crc16(chunk[:-2]) != (chunk[-2] | (chunk[-1] << 8)):
            i += 1
            continue
        pkt = DumlPacket(
            sender=chunk[4],
            receiver=chunk[5],
            seq=chunk[6] | (chunk[7] << 8),
            cmd_type=chunk[8],
            cmd_set=chunk[9],
            cmd_id=chunk[10],
            payload=bytes(chunk[11:-2]),
            version=version,
        )
        yield pkt
        if recurse_tunnel and pkt.cmd_set == 0x51 and pkt.cmd_id == 0x01 and depth < 2:
            yield from parse_frames(pkt.payload, recurse_tunnel=True, depth=depth + 1)
        i += length


def parse_all(buf: bytes) -> list[DumlPacket]:
    return list(parse_frames(buf))


class DumlStreamDecoder:
    """Incremental, bounded DUML v1 stream decoder (for fragmented BLE notifications)."""

    def __init__(self, max_buffer: int = 4096):
        if max_buffer < 1024:
            raise ValueError("max_buffer must hold at least one max DUML frame")
        self.max_buffer = max_buffer
        self.buffer = bytearray()
        self.discarded_bytes = 0

    def feed(self, data: bytes) -> list[DumlPacket]:
        if len(self.buffer) + len(data) > self.max_buffer:
            # Drop stale prefix rather than wedging the BLE receiver.
            overflow = len(self.buffer) + len(data) - self.max_buffer
            self.discarded_bytes += overflow
            del self.buffer[:overflow]
        self.buffer.extend(data)
        frames: list[DumlPacket] = []
        while self.buffer:
            marker = self.buffer.find(SOF)
            if marker < 0:
                self.discarded_bytes += len(self.buffer)
                self.buffer.clear()
                break
            if marker > 0:
                self.discarded_bytes += marker
                del self.buffer[:marker]
            if len(self.buffer) < 4:
                break
            word = self.buffer[1] | (self.buffer[2] << 8)
            length = word & 0x3FF
            version = word >> 10
            if length < 13 or crc8(self.buffer[:3]) != self.buffer[3]:
                del self.buffer[0]
                self.discarded_bytes += 1
                continue
            if len(self.buffer) < length:
                break
            try:
                if version != 1:
                    raise ValueError("versión DUML desconocida")
                frames.append(DumlPacket.decode(bytes(self.buffer[:length])))
            except ValueError:
                # Falso inicio: se suelta solo ese byte, o se llevaría por delante la trama buena de detrás.
                del self.buffer[0]
                self.discarded_bytes += 1
                continue
            del self.buffer[:length]
        return frames
