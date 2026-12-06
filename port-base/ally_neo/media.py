"""QuickTransfer de medios del dron: lista DUML 0x00/0x26/0x27 y descarga HTTP /v1.

Protocolo verificado contra `KonradIT/osmosis` (MEDIA_PROTOCOL §27-29 y
DroneManifest.kt):
  * query 0x00/0x26 (33 B) con envelope 0x4a subtype 0x00, seq y cursor.
  * reply 0x00/0x27 subtype 0x01, chunk index; chunk 0 lleva count+totalBytes
    en +10/+14 y los datos empiezan en +18; el resto en +10.
  * state subtype 0x03 antes/después de los datos -> responder "proceed" (0x02).
  * release subtype 0x04 al terminar (si no, se filtran slots).
  * descarga: http://192.168.2.1/v1?file_index=<u32>&file_subtype=0
"""

from __future__ import annotations

import struct
from dataclasses import dataclass

HEADER = 10
CHUNK0_EXTRA = 8
FINAL_FLAG = 0x1000

SUB_QUERY = 0x00
SUB_REPLY = 0x01
SUB_PROCEED = 0x02
SUB_STATE = 0x03
SUB_RELEASE = 0x04

# Captura de referencia (osmosis §28), seq y cursor se sobrescriben.
_QUERY = bytes.fromhex("4a0021100c0000000000010000002d000d0100ffffffffffffffff000100000000")


@dataclass(frozen=True)
class MediaFile:
    file_index: int
    size: int
    duration_s: int
    mtime_raw: int
    fps_code: int
    res_code: int

    @property
    def is_video(self) -> bool:
        return self.duration_s > 0

    @property
    def name(self) -> str:
        folder = (self.file_index >> 16) & 0x3FFF
        number = self.file_index & 0xFFFF
        ext = "MP4" if self.is_video else "JPG"
        return f"DJI_{folder:03d}_{number:04d}.{ext}"


@dataclass(frozen=True)
class Chunk:
    seq: int
    index: int
    final: bool
    count: int
    total_bytes: int
    data: bytes


def build_list_query(seq: int, cursor: int = 1, page_size: int = 45) -> bytes:
    p = bytearray(_QUERY)
    p[4] = seq & 0xFF
    p[5] = (seq >> 8) & 0xFF
    struct.pack_into("<I", p, 10, cursor & 0xFFFFFFFF)
    p[14] = page_size & 0xFF
    return bytes(p)


def build_proceed(seq: int) -> bytes:
    p = bytearray(15)
    p[0] = 0x4A
    p[1] = SUB_PROCEED
    p[2] = 0x0F
    p[3] = 0x10
    struct.pack_into("<H", p, 4, seq & 0xFFFF)
    return bytes(p)


def build_release(seq: int) -> bytes:
    p = bytearray(14)
    p[0] = 0x4A
    p[1] = SUB_RELEASE
    p[2] = 0x0E
    p[3] = 0x10
    struct.pack_into("<H", p, 4, seq & 0xFFFF)
    p[10] = 0x01
    return bytes(p)


def envelope_subtype(payload: bytes) -> tuple[int, int] | None:
    """(subtype, seq) de un payload 0x4a, o None si no lo es."""
    if len(payload) < 6 or payload[0] != 0x4A:
        return None
    return payload[1], payload[4] | (payload[5] << 8)


def parse_chunk(payload: bytes) -> Chunk | None:
    """Parsea un reply de lista (subtype 0x01); valida la longitud declarada."""
    if len(payload) < HEADER or payload[0] != 0x4A or payload[1] != SUB_REPLY:
        return None
    raw = payload[2] | (payload[3] << 8)
    if (raw & 0x0FFF) != len(payload):
        return None
    seq = payload[4] | (payload[5] << 8)
    index = struct.unpack_from("<I", payload, 6)[0]
    final = bool(raw & FINAL_FLAG)
    if index == 0:
        if len(payload) < HEADER + CHUNK0_EXTRA:
            return None
        count = struct.unpack_from("<I", payload, 10)[0]
        total = struct.unpack_from("<I", payload, 14)[0]
        return Chunk(seq, 0, final, count, total, payload[HEADER + CHUNK0_EXTRA :])
    return Chunk(seq, index, final, -1, -1, payload[HEADER:])


def assemble(chunks: list[Chunk]) -> tuple[bytes, int, int]:
    """Concatena chunks por índice (dedup) -> (blob, count, total_bytes)."""
    by_index: dict[int, bytes] = {}
    count = total = 0
    for c in chunks:
        by_index.setdefault(c.index, c.data)
        if c.index == 0 and c.count >= 0:
            count, total = c.count, c.total_bytes
    blob = b"".join(by_index[i] for i in sorted(by_index))
    return blob, count, total


DRONE_STRIDE = 94


def stride_of(count: int, total_bytes: int) -> int | None:
    if count <= 0:
        return None
    stride = (total_bytes - 8) // count
    return stride if 20 <= stride <= 512 else None


def decode_records(blob: bytes, count: int, total_bytes: int) -> list[MediaFile]:
    """Decodifica el manifiesto (8 B de cabecera + count * stride)."""
    stride = stride_of(count, total_bytes)
    if stride is None:
        return []
    body = blob[8:]
    if len(body) < stride * count:
        return []
    files: list[MediaFile] = []
    for i in range(count):
        rec = body[i * stride : (i + 1) * stride]
        if len(rec) < 16:
            break
        mtime = struct.unpack_from("<I", rec, 0)[0]
        size = struct.unpack_from("<I", rec, 4)[0]
        index = struct.unpack_from("<I", rec, 8)[0]
        duration = struct.unpack_from("<H", rec, 12)[0]
        fps = rec[14] if len(rec) > 14 else 0
        res = rec[15] if len(rec) > 15 else 0
        if index == 0:
            continue
        files.append(MediaFile(index, size, duration, mtime, fps, res))
    return files


def http_url(file_index: int, *, host: str = "192.168.2.1", subtype: int = 0) -> str:
    return f"http://{host}/v1?file_index={file_index & 0xFFFFFFFF}&file_subtype={subtype}"
