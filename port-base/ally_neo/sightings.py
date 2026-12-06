"""Almacén de avistamientos en hilo aparte (Tarea 7 de 1.7.0).

Nunca bloquea Tk ni lanza: ``save`` devuelve un id al instante, un hilo escribe
PNG/miniatura/JSON con ficheros temporales + ``os.replace`` y publica el resultado
(``Sighting`` o ``SightingError``) en ``results``. La cola está acotada a 8.
"""

from __future__ import annotations

import json
import math
import os
import queue
import threading
from dataclasses import dataclass, replace
from datetime import datetime
from pathlib import Path

MAX_PENDING = 8
MINI_SIZE = (176, 112)
AMBER = "#ffb200"
WHITE = "#ededed"


@dataclass(frozen=True)
class Sighting:
    id: int
    session: str
    ts: str
    lat: float | None
    lon: float | None
    height_m: float | None
    conf: float
    threshold: float
    source: str
    png: Path
    mini: Path
    json: Path


@dataclass(frozen=True)
class SightingError:
    id: int | None
    message: str


def _clean_pos(pos) -> tuple[float | None, float | None]:
    if pos is None:
        return None, None
    try:
        lat, lon = float(pos[0]), float(pos[1])
    except (TypeError, ValueError, IndexError):
        return None, None
    if not (math.isfinite(lat) and math.isfinite(lon)):
        return None, None
    if abs(lat) < 1e-6 or abs(lon) < 1e-6 or abs(lat) > 90 or abs(lon) > 180:
        return None, None
    return round(lat, 6), round(lon, 6)


class SightingStore:
    """Sesión = carpeta ``<root>/avistamientos/<AAAA-MM-DD_HHMMSS>/``; ids desde 001."""

    def __init__(self, root: Path | None = None, *, session: str | None = None, clock=datetime.now):
        self._clock = clock
        self._session = session or clock().strftime("%Y-%m-%d_%H%M%S")
        base = Path(root) if root is not None else self._default_root()
        self.folder = self._unique_folder(base / "avistamientos", self._session)
        self.folder.mkdir(parents=True, exist_ok=True)
        self.results: queue.SimpleQueue[Sighting | SightingError] = queue.SimpleQueue()
        self._jobs: queue.Queue = queue.Queue(maxsize=MAX_PENDING)
        self._known: dict[int, Sighting] = {}
        self._next_id = 1
        self._lock = threading.Lock()
        self._closed = False
        self._thread = threading.Thread(target=self._run, name="ally-neo-sightings", daemon=True)
        self._thread.start()

    @staticmethod
    def _default_root() -> Path:
        from .cred import user_dir

        return user_dir()

    @staticmethod
    def _unique_folder(base: Path, name: str) -> Path:
        candidate = base / name
        suffix = 2
        while candidate.exists():
            candidate = base / f"{name}-{suffix}"
            suffix += 1
        return candidate

    def save(
        self,
        rgb: bytes,
        w: int,
        h: int,
        boxes: list,
        *,
        conf: float = 0.0,
        threshold: float = 0.0,
        pos=None,
        height_m: float | None = None,
        source: str = "auto",
    ) -> int:
        with self._lock:
            sid = self._next_id
            self._next_id += 1
        lat, lon = _clean_pos(pos)
        sighting = Sighting(
            id=sid,
            session=self._session,
            ts=self._clock().strftime("%Y-%m-%d %H:%M:%S"),
            lat=lat,
            lon=lon,
            height_m=None if height_m is None else round(float(height_m), 2),
            conf=round(float(conf), 4),
            threshold=round(float(threshold), 4),
            source=source,
            png=self.folder / f"{sid:03d}.png",
            mini=self.folder / f"{sid:03d}-mini.png",
            json=self.folder / f"{sid:03d}.json",
        )
        self._enqueue(("save", sighting, rgb, int(w), int(h), list(boxes)))
        return sid

    def update_best(self, sid: int, rgb: bytes, w: int, h: int, boxes: list, conf: float) -> None:
        self._enqueue(("update", int(sid), rgb, int(w), int(h), list(boxes), round(float(conf), 4)))

    def _enqueue(self, job) -> None:
        try:
            self._jobs.put_nowait(job)
        except queue.Full:
            sid = job[1].id if job[0] == "save" else job[1]
            self.results.put(SightingError(sid, "cola de guardado llena"))

    def list(self) -> list[Sighting]:
        items: list[Sighting] = []
        for path in sorted(self.folder.glob("*.json")):
            try:
                data = json.loads(path.read_text(encoding="utf-8"))
                sid = int(data["id"])
                items.append(
                    Sighting(
                        id=sid,
                        session=str(data["session"]),
                        ts=str(data["ts"]),
                        lat=data.get("lat"),
                        lon=data.get("lon"),
                        height_m=data.get("height_m"),
                        conf=float(data.get("conf", 0.0)),
                        threshold=float(data.get("threshold", 0.0)),
                        source=str(data.get("source", "auto")),
                        png=self.folder / f"{sid:03d}.png",
                        mini=self.folder / f"{sid:03d}-mini.png",
                        json=path,
                    )
                )
            except (OSError, ValueError, TypeError, KeyError):
                continue
        items.sort(key=lambda s: s.id)
        return items

    def close(self) -> None:
        if self._closed:
            return
        self._closed = True
        try:
            self._jobs.put(None, timeout=2.0)
        except queue.Full:
            pass
        self._thread.join(2.0)
        try:
            self.folder.rmdir()  # sesión sin avistamientos: no dejar una carpeta vacía por arranque
        except OSError:
            pass  # con contenido (o ya borrada): se queda como está

    def _run(self) -> None:
        while True:
            job = self._jobs.get()
            if job is None:
                return
            if job[0] == "save":
                _, sighting, rgb, w, h, boxes = job
                try:
                    self._write(sighting, rgb, w, h, boxes)
                except Exception as exc:
                    self.results.put(SightingError(sighting.id, str(exc)))
                    continue
                self._known[sighting.id] = sighting
                self.results.put(sighting)
            else:
                _, sid, rgb, w, h, boxes, conf = job
                known = self._known.get(sid)
                if known is None:
                    self.results.put(SightingError(sid, "avistamiento desconocido"))
                    continue
                if conf <= known.conf:
                    self.results.put(known)
                    continue
                updated = replace(known, conf=conf)
                try:
                    self._write(updated, rgb, w, h, boxes)
                except Exception as exc:
                    self.results.put(SightingError(sid, str(exc)))
                    continue
                self._known[sid] = updated
                self.results.put(updated)

    def _write(self, sighting: Sighting, rgb: bytes, w: int, h: int, boxes: list) -> None:
        from PIL import Image, ImageDraw

        image = Image.frombytes("RGB", (w, h), rgb)
        draw = ImageDraw.Draw(image)
        color = AMBER if sighting.source == "auto" else WHITE
        for box in boxes:
            x1, y1, x2, y2 = box[:4]
            draw.rectangle([x1, y1, x2, y2], outline=color, width=3)
        self._atomic_image(image, sighting.png)
        mini = Image.new("RGB", MINI_SIZE, (10, 10, 10))
        thumb = image.copy()
        thumb.thumbnail(MINI_SIZE)
        mini.paste(thumb, ((MINI_SIZE[0] - thumb.width) // 2, (MINI_SIZE[1] - thumb.height) // 2))
        self._atomic_image(mini, sighting.mini)
        payload = {
            "id": sighting.id,
            "session": sighting.session,
            "ts": sighting.ts,
            "lat": sighting.lat,
            "lon": sighting.lon,
            "height_m": sighting.height_m,
            "conf": sighting.conf,
            "threshold": sighting.threshold,
            "source": sighting.source,
            # Cajas en píxeles del frame original: sirven para reentrenar sin releer el PNG pintado.
            "frame": [w, h],
            "boxes": [[round(float(v), 4) for v in box[:5]] for box in boxes],
        }
        tmp = sighting.json.with_name(sighting.json.name + ".tmp")
        tmp.write_text(json.dumps(payload, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
        os.replace(tmp, sighting.json)

    @staticmethod
    def _atomic_image(image, target: Path) -> None:
        tmp = target.with_name(target.name + ".tmp")
        image.save(tmp, format="PNG")
        os.replace(tmp, target)
