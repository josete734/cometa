"""Detección de fauna en vivo (solo informativa: nunca toca el vuelo ni el hilo de Tk).

El modelo (YOLO26m afinado en BAMBI, ONNX fp16, 1 clase) lo corre onnxruntime-directml en la Legion.
Un hilo propio lee el último frame completo a 12 Hz y publica (cajas, instante, fps) en latest().
Cualquier fallo (sin onnxruntime, sin modelo, error de DirectML) deja la detección "no disponible".
"""

from __future__ import annotations

import logging
import math
import os
import queue
import sys
import threading
import time
from dataclasses import dataclass
from pathlib import Path

import numpy as np
from PIL import Image

from .encounters import EncounterEvent, EncounterTracker

log = logging.getLogger("ally_neo.detect")

SIZE = 640
RATE_HZ = 12
MODEL_NAME = "poc-m640-fp16.onnx"
WARMUP_RUNS = 5
MAX_ERRORS = 5  # fallos seguidos antes de dar la detección por no disponible
PROVIDERS = ["DmlExecutionProvider", "CPUExecutionProvider"]

Box = tuple[float, float, float, float, float]  # x1, y1, x2, y2, conf (coordenadas del frame)


@dataclass(frozen=True)
class DetectionResult:
    """Una inferencia completa, atómica: cajas, confirmadas y el frame que las produjo."""

    seq: int
    boxes: list[Box]
    confirmed: frozenset[int]
    ts: float
    ips: float
    rgb: bytes
    w: int
    h: int


def model_path() -> Path:
    env = os.environ.get("ALLY_NEO_MODEL")
    if env:
        return Path(env)
    return Path(getattr(sys, "_MEIPASS", ".")) / "models" / MODEL_NAME


def preprocess(rgb: np.ndarray, size: int = SIZE) -> tuple[np.ndarray, float, int, int]:
    """Frame RGB uint8 HxWx3 -> tensor [1,3,size,size] float32 con letterbox 114: (x, ratio, dw, dh)."""
    h, w = rgb.shape[:2]
    r = min(size / h, size / w)
    nw, nh = round(w * r), round(h * r)
    dw, dh = (size - nw) // 2, (size - nh) // 2
    canvas = np.full((size, size, 3), 114, np.uint8)
    canvas[dh : dh + nh, dw : dw + nw] = np.asarray(Image.fromarray(rgb).resize((nw, nh), Image.BILINEAR))
    x = np.ascontiguousarray(canvas.transpose(2, 0, 1)[None], dtype=np.float32) / 255.0
    return x, r, dw, dh


def postprocess(out: np.ndarray, r: float, dw: int, dh: int, w: int, h: int, conf: float) -> list[Box]:
    """output0 [1,300,6] (x1,y1,x2,y2,conf,clase; sin NMS) -> cajas en el frame original, recortadas."""
    rows = out[0][out[0][:, 4] >= conf]
    boxes: list[Box] = []
    for x1, y1, x2, y2, c, _cls in rows:
        bx1, bx2 = (min(max((v - dw) / r, 0.0), w) for v in (x1, x2))
        by1, by2 = (min(max((v - dh) / r, 0.0), h) for v in (y1, y2))
        if bx2 > bx1 and by2 > by1:
            boxes.append((float(bx1), float(by1), float(bx2), float(by2), float(c)))
    return boxes


class OnnxDetector:
    """onnxruntime se importa aquí dentro: el Mac y los tests no lo necesitan."""

    def __init__(self, path: Path | None = None):
        self.path = path or model_path()
        self.available = False
        self.reason = "sin cargar"
        self.provider = ""
        self._sess = None
        self._load_lock = threading.Lock()  # F6 dos veces seguidas deja dos hilos cargando a la vez

    def _open(self, ort, providers: list[str]):
        """Sesión ya calentada: con DirectML también puede fallar el primer run (un op sin soporte)."""
        sess = ort.InferenceSession(str(self.path), providers=providers)
        blank = np.zeros((1, 3, SIZE, SIZE), np.float32)
        for _ in range(WARMUP_RUNS):
            sess.run(None, {"images": blank})
        return sess

    def load(self) -> bool:
        with self._load_lock:
            if self._sess is not None:
                return True  # reactivar la detección no vuelve a cargar ni a calentar el modelo
            try:
                if not self.path.is_file():
                    raise FileNotFoundError(f"modelo no encontrado: {self.path}")
                try:
                    import onnxruntime as ort
                except ImportError as e:
                    raise RuntimeError("onnxruntime no instalado") from e
                avail = ort.get_available_providers()
                providers = [p for p in PROVIDERS if p in avail]
                try:
                    sess = self._open(ort, providers)
                except Exception as e:
                    if "DmlExecutionProvider" not in providers:
                        raise  # ya era CPU: repetirlo igual no arregla nada
                    log.warning("[video] detección: DirectML falló (%s), uso CPU", e)
                    sess = self._open(ort, ["CPUExecutionProvider"])
                self.provider = sess.get_providers()[0]
                self._sess = sess
            except Exception as e:  # degradar siempre, nunca romper la app
                self._sess, self.available, self.reason = None, False, str(e)
                log.warning("[video] detección no disponible: %s", e)
                return False
            self.available, self.reason = True, ""
            log.info("[video] detección lista con %s", self.provider)
            return True

    def detect(self, data: bytes, w: int, h: int, conf: float) -> list[Box]:
        rgb = np.frombuffer(data, np.uint8).reshape(h, w, 3)
        x, r, dw, dh = preprocess(rgb)
        out = self._sess.run(None, {"images": x})[0]
        return postprocess(out, r, dw, dh, w, h, conf)


class FakeDetector:
    """Una o dos cajas sintéticas que se mueven despacio, para revisar el HUD en --demo."""

    available = True
    reason = ""

    def load(self) -> bool:
        return True

    def detect(self, data: bytes, w: int, h: int, conf: float) -> list[Box]:
        t = time.monotonic()
        bw, bh = w * 0.12, h * 0.15
        boxes = []
        for i, (ph, sp) in enumerate(((0.0, 0.3), (2.0, 0.2))):
            if i and int(t / 8) % 2:  # la segunda aparece a ratos
                continue
            cx = w * (0.5 + 0.3 * math.sin(t * sp + ph))
            cy = h * (0.5 + 0.2 * math.cos(t * sp * 0.7 + ph))
            boxes.append((cx - bw / 2, cy - bh / 2, cx + bw / 2, cy + bh / 2, 0.8 - 0.1 * i))
        return boxes


class DetectionWorker:
    """Hilo demonio: cada ciclo lee el frame vigente (sin cola, así el retraso no se acumula) y lo detecta.

    frame_provider() -> (rgb_bytes, w, h) | None. Se llama en cada ciclo, nunca se cachea el resultado.
    """

    def __init__(
        self,
        detector,
        frame_provider,
        hz: float = RATE_HZ,
        conf: float = 0.25,
        *,
        tracker: EncounterTracker | None = None,
        events: queue.SimpleQueue | None = None,
        position_provider=None,
    ):
        self.detector = detector
        self.frame_provider = frame_provider
        self.period = 1.0 / hz
        self.conf = conf
        self.available = True
        self.reason = ""
        self.frame_wh = (0, 0)  # tamaño del frame al que se refieren las cajas de latest()
        self.tracker = tracker
        self.events = events
        self.position_provider = position_provider
        self._seq = 0
        self._lock = threading.Lock()
        self._latest: tuple[list[Box], float, float] = ([], 0.0, 0.0)
        self._latest_result: DetectionResult | None = None
        self._stop = threading.Event()
        self._thread: threading.Thread | None = None

    def start(self) -> None:
        if self._thread is None:
            self._thread = threading.Thread(target=self._run, name="ally-neo-detect", daemon=True)
            self._thread.start()

    def stop(self, timeout: float = 2.0) -> None:
        self._stop.set()
        if self._thread is not None:
            self._thread.join(timeout)

    def latest(self) -> tuple[list[Box], float, float]:
        with self._lock:
            return self._latest

    def latest_result(self) -> DetectionResult | None:
        with self._lock:
            return self._latest_result

    def _fail(self, reason: str) -> None:
        self.available, self.reason = False, reason
        with self._lock:
            self._latest = ([], 0.0, 0.0)
            self._latest_result = None

    def _run(self) -> None:
        if not self.detector.load():
            return self._fail(self.detector.reason)
        fps, last_done, errors = 0.0, None, 0
        while not self._stop.is_set():
            t0 = time.monotonic()
            try:
                frame = self.frame_provider()
                if frame is not None:
                    data, w, h = frame
                    boxes = self.detector.detect(data, w, h, self.conf)
                    if self._stop.is_set():
                        return  # FAUNA apagada durante la inferencia: no publicar ni avisar
                    self._seq += 1
                    seq = self._seq
                    pos = None
                    if self.position_provider is not None:
                        try:
                            pos = self.position_provider()
                        except Exception:
                            pos = None
                    events: list[EncounterEvent] = []
                    confirmed: frozenset[int] = frozenset()
                    if self.tracker is not None:
                        try:
                            events, confirmed = self.tracker.update(seq, boxes, pos, data, w, h)
                        except Exception as e:
                            log.warning("[video] seguidor de encuentros: %s", e)
                    now = time.monotonic()
                    if last_done is not None:
                        inst = 1.0 / max(now - last_done, 1e-6)
                        fps = inst if fps == 0.0 else 0.8 * fps + 0.2 * inst
                    last_done = now
                    with self._lock:
                        self._latest = (boxes, now, fps)
                        self._latest_result = DetectionResult(
                            seq, list(boxes), confirmed, now, fps, data, w, h
                        )
                        self.frame_wh = (w, h)
                    if self.events is not None:
                        for event in events:
                            self.events.put(event)
                    errors = 0  # solo un frame detectado corta la racha: un ciclo sin frame nuevo, no
            except Exception as e:  # un frame raro no apaga la detección; varios seguidos, sí
                errors += 1
                if errors >= MAX_ERRORS:
                    log.warning("[video] detección no disponible: %s", e)
                    return self._fail(str(e))
                log.debug("[video] detección: fallo puntual %d/%d (%s)", errors, MAX_ERRORS, e)
            self._stop.wait(max(0.0, self.period - (time.monotonic() - t0)))


class DetectionService:
    """Une el ajuste «detect» con el hilo: crea/para el DetectionWorker y lo lee la UI sin tocar Tk.

    frame_provider se llama en cada ciclo (la ventana cambia de proveedor con cada sesión).
    """

    def __init__(self, frame_provider, detector=None, hz: float = RATE_HZ):
        self._provider = frame_provider
        self._detector = detector if detector is not None else OnnxDetector()
        self._hz = hz
        self._worker: DetectionWorker | None = None
        self._lock = threading.Lock()
        self._tracker = EncounterTracker()  # vive aquí: apagar FAUNA no pierde la fusión
        self.events: queue.SimpleQueue[EncounterEvent] = queue.SimpleQueue()
        self.position_provider = None  # callable asignable: devuelve (lat, lon) o None
        self._preload: threading.Thread | None = None

    def preload(self) -> None:
        """Carga el modelo en segundo plano al abrir la app: hacerlo al pulsar YOLO paró el enlace 1,4 s."""
        with self._lock:
            if self._preload is None:
                self._preload = threading.Thread(
                    target=self._detector.load, name="ally-neo-detect-preload", daemon=True
                )
                self._preload.start()

    def _position(self):
        provider = self.position_provider
        if provider is None:
            return None
        try:
            return provider()
        except Exception:
            return None

    def apply(self, settings: dict) -> None:
        on, conf = bool(settings.get("detect")), float(settings.get("detect_conf", 0.25))
        with self._lock:
            w = self._worker
            if on and w is None:
                w = DetectionWorker(
                    self._detector,
                    self._provider,
                    self._hz,
                    conf,
                    tracker=self._tracker,
                    events=self.events,
                    position_provider=self._position,
                )
                self._worker = w
                w.start()
            elif not on and w is not None:
                self._worker = None
                w.stop(0.0)  # no bloquea Tk: el hilo acaba su ciclo y sale
            if w is not None:
                w.conf = conf

    def latest(self) -> tuple[list[Box], float, float]:
        w = self._worker
        return w.latest() if w is not None else ([], 0.0, 0.0)

    def latest_result(self) -> DetectionResult | None:
        w = self._worker
        return w.latest_result() if w is not None else None

    @property
    def frame_wh(self) -> tuple[int, int]:
        w = self._worker
        return w.frame_wh if w is not None else (0, 0)

    def unavailable_reason(self) -> str:
        """Vacío si va bien o está apagada; el motivo si el hilo degradó (solo válido tras arrancar)."""
        w = self._worker
        return "" if w is None or w.available else w.reason

    def stop(self, timeout: float = 2.0) -> None:
        with self._lock:
            w, self._worker = self._worker, None
        if w is not None:
            w.stop(timeout)


def selftest_line() -> str:
    """Una inferencia sobre un frame sintético para --selftest; nunca falla (dev sin modelo/onnxruntime)."""
    try:
        det = OnnxDetector()
        if not det.load():
            return f"det no disponible ({det.reason})"
        frame = bytes(1920 * 1080 * 3)
        t0 = time.monotonic()
        det.detect(frame, 1920, 1080, 0.25)
        return f"det {det.provider} {(time.monotonic() - t0) * 1000:.0f} ms"
    except Exception as e:
        return f"det no disponible ({e})"
