"""Tests de detect.py: letterbox, postprocesado, detector sin onnxruntime y hilo de detección."""

from __future__ import annotations

import builtins
import sys
import threading
import time
from pathlib import Path

import numpy as np

from ally_neo import detect


def _out(rows):
    out = np.zeros((1, 300, 6), np.float32)
    for i, r in enumerate(rows):
        out[0, i] = r
    return out


def test_letterbox_shape_pad_and_roundtrip():
    frame = np.full((1080, 1920, 3), 255, np.uint8)
    x, r, dw, dh = detect.preprocess(frame)
    assert x.shape == (1, 3, 640, 640) and x.dtype == np.float32
    assert r == 1 / 3 and dw == 0 and dh == 140
    assert abs(x[0, 0, 0, 0] - 114 / 255) < 1e-6  # relleno gris
    assert abs(x[0, 0, 320, 320] - 1.0) < 1e-6
    # un punto del frame -> espacio letterbox -> de vuelta
    box = detect.postprocess(
        _out([(960 * r + dw - 10, 540 * r + dh - 10, 960 * r + dw + 10, 540 * r + dh + 10, 0.9, 0)]),
        r,
        dw,
        dh,
        1920,
        1080,
        0.25,
    )
    assert len(box) == 1 and np.allclose(box[0][:4], (930, 510, 990, 570), atol=1e-3)


def test_postprocess_threshold_and_clipping():
    r, dw, dh = 1 / 3, 0, 140
    rows = [(0, 140, 30, 170, 0.5, 0), (10, 150, 20, 160, 0.1, 0), (-50, 100, 700, 800, 0.8, 0)]
    boxes = detect.postprocess(_out(rows), r, dw, dh, 1920, 1080, 0.25)
    assert [round(b[4], 2) for b in boxes] == [0.5, 0.8]
    assert boxes[0][:4] == (0.0, 0.0, 90.0, 90.0)
    assert boxes[1][:4] == (0.0, 0.0, 1920.0, 1080.0)  # recortada al frame


def test_postprocess_drops_degenerate_boxes():
    # fuera por completo del frame: tras recortar queda vacía
    assert detect.postprocess(_out([(0, 0, 50, 100, 0.9, 0)]), 1 / 3, 0, 140, 1920, 1080, 0.25) == []


def test_onnx_detector_unavailable_without_onnxruntime(monkeypatch, tmp_path):
    model = tmp_path / "m.onnx"
    model.write_bytes(b"x")
    real = builtins.__import__

    def fake(name, *a, **k):
        if name == "onnxruntime":
            raise ImportError("no")
        return real(name, *a, **k)

    monkeypatch.setattr(builtins, "__import__", fake)
    d = detect.OnnxDetector(model)
    assert d.load() is False and not d.available and "onnxruntime" in d.reason


def test_onnx_detector_unavailable_without_model(tmp_path):
    d = detect.OnnxDetector(tmp_path / "nope.onnx")
    assert d.load() is False and "modelo" in d.reason


def test_model_path_env_override(monkeypatch):
    monkeypatch.setenv("ALLY_NEO_MODEL", "/x/y.onnx")
    assert detect.model_path() == Path("/x/y.onnx")  # Path, no str: Windows usa barras invertidas


class _Det:
    available = True
    reason = ""

    def __init__(self, delay=0.0):
        self.delay = delay
        self.seen = []

    def load(self):
        return True

    def detect(self, data, w, h, conf):
        self.seen.append(data)
        time.sleep(self.delay)
        return [(1.0, 2.0, 3.0, 4.0, 0.9)]


def test_worker_rate_and_latest():
    det = _Det()
    calls = []

    def provider():
        calls.append(1)
        return (b"x", 4, 4)

    w = detect.DetectionWorker(det, provider, hz=20)
    w.start()
    time.sleep(0.5)
    w.stop()
    assert 5 <= len(calls) <= 12  # ~10 a 20 Hz, con holgura
    boxes, ts, fps = w.latest()
    assert boxes == [(1.0, 2.0, 3.0, 4.0, 0.9)] and ts > 0 and fps > 0


def test_worker_pulls_latest_frame_not_a_queue():
    # inferencia lenta: no se acumula cola, cada ciclo lee el frame vigente
    det = _Det(delay=0.1)
    n = [0]

    def provider():
        n[0] += 1
        return (n[0], 4, 4)

    w = detect.DetectionWorker(det, provider, hz=50)
    w.start()
    time.sleep(0.55)
    w.stop()
    assert det.seen == sorted(det.seen) and len(det.seen) <= 7
    assert n[0] - det.seen[-1] <= 1  # nada pendiente


def test_worker_stop_joins_and_survives_failure():
    class Bad(_Det):
        def detect(self, *a):
            raise RuntimeError("dml")

    w = detect.DetectionWorker(Bad(), lambda: (b"x", 4, 4), hz=50)
    w.start()
    time.sleep(0.2)
    assert not w.available and "dml" in w.reason
    assert w.latest()[0] == []
    w.stop()
    assert not any(t.name == "ally-neo-detect" and t.is_alive() for t in threading.enumerate())


class _FakeOrt:
    """onnxruntime falso: cuenta las sesiones creadas; con DirectML, run() puede fallar."""

    def __init__(self, dml_run_fails=False, delay=0.0, cpu_run_fails=False):
        self.created = []
        self.dml_run_fails = dml_run_fails
        self.cpu_run_fails = cpu_run_fails
        self.delay = delay

    def get_available_providers(self):
        return ["DmlExecutionProvider", "CPUExecutionProvider"]

    def InferenceSession(self, path, providers):  # el nombre de la API de onnxruntime
        ort = self
        ort.created.append(providers[0])
        time.sleep(ort.delay)

        class Sess:
            def get_providers(self):
                return list(providers)

            def run(self, _names, _feeds):
                if ort.dml_run_fails and providers[0] == "DmlExecutionProvider":
                    raise RuntimeError("DML: 887A0005")
                if ort.cpu_run_fails and providers[0] == "CPUExecutionProvider":
                    raise RuntimeError("modelo corrupto")
                return [np.zeros((1, 300, 6), np.float32)]

        return Sess()


def _model(tmp_path):
    m = tmp_path / "m.onnx"
    m.write_bytes(b"x")
    return m


def test_onnx_detector_falls_back_to_cpu_when_directml_fails_to_run(monkeypatch, tmp_path):
    """DirectML puede crear la sesión y fallar en el primer run (un op sin soporte): entonces, CPU."""
    ort = _FakeOrt(dml_run_fails=True)
    monkeypatch.setitem(sys.modules, "onnxruntime", ort)
    d = detect.OnnxDetector(_model(tmp_path))
    assert d.load() is True and d.available and d.provider == "CPUExecutionProvider"
    assert ort.created == ["DmlExecutionProvider", "CPUExecutionProvider"]


def test_onnx_detector_does_not_retry_cpu_when_directml_is_absent(monkeypatch, tmp_path):
    """Sin DirectML (Mac, Wine) el primer intento ya es CPU: si falla, no se repite ni se culpa a DirectML."""
    ort = _FakeOrt(cpu_run_fails=True)
    ort.get_available_providers = lambda: ["CPUExecutionProvider"]
    monkeypatch.setitem(sys.modules, "onnxruntime", ort)
    d = detect.OnnxDetector(_model(tmp_path))
    assert d.load() is False and "corrupto" in d.reason
    assert ort.created == ["CPUExecutionProvider"]


def test_onnx_detector_loads_once_when_two_workers_race(monkeypatch, tmp_path):
    """F6 dos veces seguidas deja dos hilos cargando el mismo detector: una sola sesión."""
    ort = _FakeOrt(delay=0.2)
    monkeypatch.setitem(sys.modules, "onnxruntime", ort)
    d = detect.OnnxDetector(_model(tmp_path))
    results = []
    threads = [threading.Thread(target=lambda: results.append(d.load())) for _ in range(2)]
    for t in threads:
        t.start()
    for t in threads:
        t.join()
    assert results == [True, True] and ort.created == ["DmlExecutionProvider"]


def test_worker_survives_a_transient_error():
    """Un fallo suelto (un frame raro) no apaga la detección; solo varios seguidos."""

    class Flaky(_Det):
        def detect(self, data, w, h, conf):
            if not self.seen:
                self.seen.append(data)
                raise RuntimeError("frame raro")
            return super().detect(data, w, h, conf)

    w = detect.DetectionWorker(Flaky(), lambda: (b"x", 4, 4), hz=50)
    w.start()
    time.sleep(0.3)
    w.stop()
    assert w.available and w.latest()[0] == [(1.0, 2.0, 3.0, 4.0, 0.9)]


def test_worker_gives_up_on_persistent_failure_with_gaps_between_frames():
    """A pocos fps hay ciclos sin frame nuevo entre fallo y fallo: no reinician la cuenta."""

    class Bad(_Det):
        def detect(self, *a):
            raise RuntimeError("dml")

    n = [0]

    def provider():
        n[0] += 1
        return (b"x", 4, 4) if n[0] % 2 else None  # frame, nada, frame, nada...

    w = detect.DetectionWorker(Bad(), provider, hz=100)
    w.start()
    deadline = time.monotonic() + 2.0
    while w.available and time.monotonic() < deadline:
        time.sleep(0.01)
    w.stop()
    assert not w.available and "dml" in w.reason


def test_worker_unavailable_detector_spawns_no_loop():
    class No(_Det):
        available = False
        reason = "sin modelo"

        def load(self):
            return False

    w = detect.DetectionWorker(No(), lambda: None)
    w.start()
    w.stop()
    assert not w.available and w.reason == "sin modelo"


def test_fake_detector_moves_inside_frame():
    f = detect.FakeDetector()
    assert f.load()
    a = f.detect(b"", 1920, 1080, 0.25)
    assert 1 <= len(a) <= 2 and all(0 <= b[0] < b[2] <= 1920 and 0 <= b[1] < b[3] <= 1080 for b in a)


# --- F3: servicio (ajuste -> hilo), ajustes y selftest ------------------------------------------


class _SvcDet:
    available, reason = True, ""

    def __init__(self):
        self.loads = 0

    def load(self):
        self.loads += 1
        return True

    def detect(self, data, w, h, conf):
        return [(1.0, 2.0, 3.0, 4.0, conf)]


def _wait(cond, t=2.0):
    end = time.monotonic() + t
    while time.monotonic() < end and not cond():
        time.sleep(0.01)
    return cond()


def test_service_follows_the_detect_setting_and_conf():
    det = _SvcDet()
    svc = detect.DetectionService(lambda: (b"", 8, 8), det, hz=200)
    assert svc.latest()[0] == []  # apagado: nada
    svc.apply({"detect": True, "detect_conf": 0.4})
    assert _wait(lambda: svc.latest()[0] == [(1.0, 2.0, 3.0, 4.0, 0.4)])
    svc.apply({"detect": True, "detect_conf": 0.6})
    assert _wait(lambda: svc.latest()[0][0][4] == 0.6)
    svc.apply({"detect": False, "detect_conf": 0.6})
    assert svc.latest()[0] == []
    svc.apply({"detect": True, "detect_conf": 0.3})  # worker nuevo, mismo detector
    assert _wait(lambda: svc.latest()[0] != [] and svc.latest()[0][0][4] == 0.3)
    svc.stop()
    svc.stop()  # idempotente
    assert svc.latest()[0] == []


def test_service_reports_unavailable_and_never_raises():
    class Bad(_SvcDet):
        available, reason = False, "sin modelo"

        def load(self):
            return False

    svc = detect.DetectionService(lambda: (b"", 8, 8), Bad())
    assert svc.unavailable_reason() == ""
    svc.apply({"detect": True})
    assert _wait(lambda: svc.unavailable_reason() == "sin modelo")
    svc.stop()


def test_settings_detect_roundtrip(tmp_path):
    from ally_neo.settings import DEFAULTS, load_settings, save_settings

    assert DEFAULTS["detect"] is False and DEFAULTS["detect_conf"] == 0.25
    path = tmp_path / "s.json"
    save_settings({"detect": True, "detect_conf": 0.4}, path)
    got = load_settings(path)
    assert got["detect"] is True and got["detect_conf"] == 0.4
    path.write_text('{"detect": 1, "detect_conf": 9}')
    assert load_settings(path)["detect_conf"] == 0.95


def test_selftest_line_without_model(monkeypatch, tmp_path):
    monkeypatch.setenv("ALLY_NEO_MODEL", str(tmp_path / "nope.onnx"))
    assert detect.selftest_line().startswith("det no disponible (")


def test_selftest_line_reports_provider_and_time(monkeypatch):
    class Ok(_SvcDet):
        provider = "CPUExecutionProvider"

    monkeypatch.setattr(detect, "OnnxDetector", Ok)
    line = detect.selftest_line()
    assert line.startswith("det CPUExecutionProvider ") and line.endswith(" ms")


def test_app_selftest_includes_detection_line(monkeypatch, capsys):
    import logging

    from ally_neo import __main__ as app

    monkeypatch.setenv("ALLY_NEO_MODEL", "/nonexistent.onnx")
    assert app._selftest(logging.getLogger("t")) == 0
    assert "det no disponible" in capsys.readouterr().out


def test_build_selftest_runs_without_the_model_env_override():
    # ALLY_NEO_MODEL (obligatoria en build.sh) ganaría a sys._MEIPASS/models: no se probaría el bundle
    from pathlib import Path

    sh = (Path(__file__).parents[1] / "packaging" / "build.sh").read_text(encoding="utf-8")
    line = next(ln for ln in sh.splitlines() if "--selftest" in ln and "WINE" in ln)
    assert "env -u ALLY_NEO_MODEL" in line


# --- A15: resultado atómico con seq/confirmadas/frame y eventos de encuentro -----------------


def test_worker_publishes_seq_confirmed_and_frame():
    from ally_neo.encounters import EncounterTracker

    frame = bytes([7]) * (4 * 4 * 3)
    worker = detect.DetectionWorker(_Det(), lambda: (frame, 4, 4), hz=200, tracker=EncounterTracker())
    worker.start()
    try:
        assert _wait(lambda: worker.latest_result() is not None and worker.latest_result().seq >= 3, 2.0)
        result = worker.latest_result()
        assert result.seq >= 3
        assert result.confirmed == frozenset({0})
        assert result.rgb == frame and (result.w, result.h) == (4, 4)
        assert len(worker.latest()) == 3  # la tupla clásica no cambia
    finally:
        worker.stop()


def test_worker_stop_before_publish_does_not_emit_stale_encounter():
    holder = {}

    class StopDuringDetect(_Det):
        def detect(self, *args):
            holder["worker"]._stop.set()
            return [(1.0, 2.0, 3.0, 4.0, 0.9)]

    from ally_neo.encounters import EncounterTracker

    worker = detect.DetectionWorker(
        StopDuringDetect(), lambda: (b"x", 4, 4), hz=50, tracker=EncounterTracker()
    )
    holder["worker"] = worker
    worker.start()
    time.sleep(0.15)
    worker.stop()
    assert worker.latest_result() is None


def test_encounter_failure_does_not_stop_detection():
    class BoomTracker:
        def update(self, *_args, **_kwargs):
            raise RuntimeError("tracker roto")

    worker = detect.DetectionWorker(_Det(), lambda: (b"x", 4, 4), hz=50, tracker=BoomTracker())
    worker.start()
    try:
        assert _wait(lambda: worker.latest()[0] != [], 2.0)
        assert worker.available
        assert worker.latest_result() is not None
        assert worker.latest_result().confirmed == frozenset()
    finally:
        worker.stop()


def test_service_events_queue_receives_new_encounter():
    svc = detect.DetectionService(lambda: (b"", 8, 8), _SvcDet(), hz=200)
    svc.apply({"detect": True, "detect_conf": 0.4})
    try:
        assert _wait(lambda: not svc.events.empty(), 2.0)
        event = svc.events.get()
        assert event.kind == "new" and event.boxes
        assert (event.w, event.h) == (8, 8) and event.rgb == b""
    finally:
        svc.stop()


def test_service_latest_result_is_none_when_off():
    svc = detect.DetectionService(lambda: (b"", 8, 8), _SvcDet())
    assert svc.latest_result() is None
    svc.apply({"detect": True, "detect_conf": 0.4})
    try:
        assert _wait(lambda: svc.latest_result() is not None, 2.0)
        assert svc.latest_result().boxes
    finally:
        svc.stop()
    assert svc.latest_result() is None


def test_service_preload_loads_the_model_once_before_detection_is_switched_on():
    # 2026-12-06: cargar el modelo al pulsar YOLO paró el enlace 1,4 s con el dron conectado.
    det = _SvcDet()
    svc = detect.DetectionService(lambda: None, det, hz=200)
    svc.preload()
    svc.preload()
    assert _wait(lambda: det.loads >= 1)
    time.sleep(0.05)
    assert det.loads == 1
    svc.stop()
