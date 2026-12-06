"""Seguidor de encuentros con fauna (Tarea 6 de 1.7.0).

Puro y sin Tk: recibe cajas por inferencia y devuelve eventos (``new``/``merge``)
y los índices de cajas confirmadas, siempre en la misma llamada. El servicio de
detección lo posee (no se recrea al apagar/encender FAUNA) y el worker lo llama
fuera del hilo de Tk.
"""

from __future__ import annotations

import math
import time
from dataclasses import dataclass

Box = tuple[float, float, float, float, float]  # x1, y1, x2, y2, conf

CONFIRM_WINDOW = 5  # inferencias
CONFIRM_HITS = 3  # 3 de las últimas 5


@dataclass(frozen=True)
class EncounterEvent:
    kind: str  # "new" | "merge"
    encounter_id: int
    seq: int
    boxes: list[Box]
    best_conf: float
    pos: tuple[float, float] | None
    ts: float
    rgb: bytes
    w: int
    h: int


@dataclass
class _Track:
    id: int
    last_box: Box
    seqs: list[int]
    confirmed: bool
    best_conf: float
    last_ts: float
    pos: tuple[float, float] | None
    rgb: bytes
    w: int
    h: int


@dataclass
class _Closed:
    id: int
    pos: tuple[float, float] | None
    ts: float


def haversine_m(a: tuple[float, float], b: tuple[float, float]) -> float:
    """Distancia en metros entre dos (lat, lon) en grados."""
    lat1, lon1 = math.radians(a[0]), math.radians(a[1])
    lat2, lon2 = math.radians(b[0]), math.radians(b[1])
    dlat, dlon = lat2 - lat1, lon2 - lon1
    h = math.sin(dlat / 2) ** 2 + math.cos(lat1) * math.cos(lat2) * math.sin(dlon / 2) ** 2
    return 2 * 6371000.0 * math.asin(min(1.0, math.sqrt(h)))


def _iou(a: Box, b: Box) -> float:
    ax1, ay1, ax2, ay2 = a[:4]
    bx1, by1, bx2, by2 = b[:4]
    ix1, iy1 = max(ax1, bx1), max(ay1, by1)
    ix2, iy2 = min(ax2, bx2), min(ay2, by2)
    if ix2 <= ix1 or iy2 <= iy1:
        return 0.0
    inter = (ix2 - ix1) * (iy2 - iy1)
    area_a = (ax2 - ax1) * (ay2 - ay1)
    area_b = (bx2 - bx1) * (by2 - by1)
    union = area_a + area_b - inter
    return inter / union if union > 0 else 0.0


def _center(box: Box) -> tuple[float, float]:
    return ((box[0] + box[2]) / 2, (box[1] + box[3]) / 2)


def _center_dist(a: Box, b: Box) -> float:
    ax, ay = _center(a)
    bx, by = _center(b)
    return math.hypot(ax - bx, ay - by)


def _diag(box: Box) -> float:
    return math.hypot(box[2] - box[0], box[3] - box[1])


class EncounterTracker:
    """3 de 5 por ``seq``, gracia 8 s y fusión a < 15 m y < 90 s de un encuentro cerrado."""

    def __init__(
        self,
        *,
        clock=time.monotonic,
        grace_s: float = 8.0,
        merge_m: float = 15.0,
        merge_s: float = 90.0,
    ):
        self.clock = clock
        self.grace_s = grace_s
        self.merge_m = merge_m
        self.merge_s = merge_s
        self._tracks: list[_Track] = []
        self._closed: list[_Closed] = []
        self._next_id = 1

    def update(
        self,
        seq: int,
        boxes: list[Box],
        pos: tuple[float, float] | None = None,
        rgb: bytes = b"",
        w: int = 0,
        h: int = 0,
        now: float | None = None,
    ) -> tuple[list[EncounterEvent], frozenset[int]]:
        t = self.clock() if now is None else now
        used: set[int] = set()
        matched: list[tuple[int, _Track]] = []
        for bi, box in enumerate(boxes):
            track = self._associate(box, used)
            if track is None:
                track = _Track(
                    id=self._next_id,
                    last_box=box,
                    seqs=[seq],
                    confirmed=False,
                    best_conf=box[4],
                    last_ts=t,
                    pos=pos,
                    rgb=rgb,
                    w=w,
                    h=h,
                )
                self._next_id += 1
                self._tracks.append(track)
            else:
                used.add(track.id)
                track.last_box = box
                track.seqs = [*track.seqs, seq][-CONFIRM_WINDOW:]
                track.best_conf = max(track.best_conf, box[4])
                track.last_ts = t
                if pos is not None:
                    track.pos = pos
                track.rgb, track.w, track.h = rgb, w, h
            matched.append((bi, track))

        events: list[EncounterEvent] = []
        confirmed_idx: set[int] = set()
        for bi, track in matched:
            if not track.confirmed and self._hits(track, seq) >= CONFIRM_HITS:
                track.confirmed = True
                kind, encounter_id = "new", track.id
                if track.pos is not None:
                    for closed in self._closed:
                        if closed.pos is None:
                            continue
                        if (
                            t - closed.ts <= self.merge_s
                            and haversine_m(track.pos, closed.pos) <= self.merge_m
                        ):
                            kind, encounter_id = "merge", closed.id
                            closed.ts, closed.pos = t, track.pos
                            break
                events.append(
                    EncounterEvent(
                        kind=kind,
                        encounter_id=encounter_id,
                        seq=seq,
                        boxes=[boxes[bi]],
                        best_conf=boxes[bi][4],
                        pos=track.pos,
                        ts=t,
                        rgb=rgb,
                        w=w,
                        h=h,
                    )
                )
            if track.confirmed:
                confirmed_idx.add(bi)

        alive: list[_Track] = []
        for track in self._tracks:
            if t - track.last_ts > self.grace_s:
                if track.confirmed:
                    self._closed.append(_Closed(track.id, track.pos, track.last_ts))
                continue
            alive.append(track)
        self._tracks = alive
        self._closed = [c for c in self._closed if t - c.ts <= self.merge_s * 2]
        return events, frozenset(confirmed_idx)

    def _hits(self, track: _Track, seq: int) -> int:
        return sum(1 for s in track.seqs if s >= seq - (CONFIRM_WINDOW - 1))

    def _associate(self, box: Box, used: set[int]) -> _Track | None:
        best: _Track | None = None
        best_iou = 0.3
        for track in self._tracks:
            if track.id in used:
                continue
            iou = _iou(box, track.last_box)
            if iou >= best_iou:
                best, best_iou = track, iou
        if best is not None:
            return best
        best_dist = math.inf
        for track in self._tracks:
            if track.id in used:
                continue
            dist = _center_dist(box, track.last_box)
            if dist <= 0.75 * _diag(track.last_box) and dist < best_dist:
                best, best_dist = track, dist
        return best
