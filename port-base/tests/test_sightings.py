"""Almacén de avistamientos en hilo aparte (Tarea 7 de 1.7.0)."""

from __future__ import annotations

import json
import time
from datetime import datetime

from PIL import Image

from ally_neo.sightings import Sighting, SightingError, SightingStore

FIXED = datetime(2026, 12, 6, 10, 42, 18)


def _store(tmp_path, **kw):
    kw.setdefault("session", "2026-12-06_104218")
    kw.setdefault("clock", lambda: FIXED)
    return SightingStore(tmp_path, **kw)


def _frame(w: int = 8, h: int = 8, color=(200, 30, 30)) -> bytes:
    return bytes(color) * (w * h)


def _wait(store: SightingStore, timeout: float = 3.0):
    return store.results.get(timeout=timeout)


def test_save_writes_png_mini_and_json(tmp_path):
    store = _store(tmp_path)
    sid = store.save(
        _frame(),
        8,
        8,
        [(1, 1, 5, 5, 0.9)],
        conf=0.9,
        threshold=0.25,
        pos=(40.4168, -3.7038),
        height_m=12.345,
        source="auto",
    )
    assert sid == 1
    result = _wait(store)
    assert isinstance(result, Sighting)
    folder = store.folder
    assert (folder / "001.png").is_file()
    assert (folder / "001-mini.png").is_file()
    assert (folder / "001.json").is_file()
    assert Image.open(folder / "001-mini.png").size == (176, 112)
    data = json.loads((folder / "001.json").read_text(encoding="utf-8"))
    assert data["lat"] == 40.4168 and data["lon"] == -3.7038
    assert data["source"] == "auto" and data["conf"] == 0.9
    assert data["session"] == "2026-12-06_104218"
    store.close()


def test_ids_restart_at_001_per_session_and_never_collide(tmp_path):
    first = _store(tmp_path)
    second = _store(tmp_path)
    assert first.folder != second.folder
    assert first.save(_frame(), 8, 8, []) == 1
    assert second.save(_frame(), 8, 8, []) == 1
    _wait(first)
    _wait(second)
    assert (first.folder / "001.png").is_file()
    assert (second.folder / "001.png").is_file()
    first.close()
    second.close()


def test_ids_beyond_999_do_not_overflow(tmp_path):
    store = _store(tmp_path)
    store._next_id = 1000
    sid = store.save(_frame(), 8, 8, [])
    assert sid == 1000
    _wait(store)
    assert (store.folder / "1000.png").is_file()
    store.close()


def test_no_position_saves_null_gps(tmp_path):
    for index, pos in enumerate((None, (0, 0), (float("nan"), float("nan")))):
        store = _store(tmp_path / str(index))
        store.save(_frame(), 8, 8, [], pos=pos)
        _wait(store)
        data = json.loads((store.folder / "001.json").read_text(encoding="utf-8"))
        assert data["lat"] is None and data["lon"] is None
        store.close()


def test_disk_failure_reports_error_and_never_raises(tmp_path, monkeypatch):
    store = _store(tmp_path)
    monkeypatch.setattr(store, "_write", lambda *_a, **_k: (_ for _ in ()).throw(OSError("disco lleno")))
    sid = store.save(_frame(), 8, 8, [])
    assert sid == 1
    result = _wait(store)
    assert isinstance(result, SightingError)
    assert "disco" in result.message
    store.close()


def test_save_does_not_block_the_caller(tmp_path):
    store = _store(tmp_path)
    original = store._write

    def slow(*args, **kwargs):
        time.sleep(0.3)
        original(*args, **kwargs)

    store._write = slow
    start = time.monotonic()
    store.save(_frame(), 8, 8, [])
    assert time.monotonic() - start < 0.05
    _wait(store)
    store.close()


def test_merge_replaces_photo_only_when_more_confident(tmp_path):
    store = _store(tmp_path)
    red = _frame(color=(200, 30, 30))
    blue = _frame(color=(30, 30, 200))
    sid = store.save(red, 8, 8, [], conf=0.8)
    _wait(store)
    png = store.folder / "001.png"
    before = png.read_bytes()

    store.update_best(sid, blue, 8, 8, [], 0.7)
    _wait(store)
    assert png.read_bytes() == before
    data = json.loads((store.folder / "001.json").read_text(encoding="utf-8"))
    assert data["conf"] == 0.8

    store.update_best(sid, blue, 8, 8, [], 0.9)
    _wait(store)
    assert png.read_bytes() != before
    data = json.loads((store.folder / "001.json").read_text(encoding="utf-8"))
    assert data["conf"] == 0.9
    store.close()


def test_queue_overflow_reports_error_instead_of_growing(tmp_path):
    store = _store(tmp_path)
    original = store._write

    def slow(*args, **kwargs):
        time.sleep(0.1)
        original(*args, **kwargs)

    store._write = slow
    for _ in range(12):
        store.save(_frame(), 8, 8, [])
    results = [_wait(store) for _ in range(12)]
    assert any(isinstance(r, SightingError) for r in results)
    assert store._jobs.qsize() <= 8
    store.close()


def test_list_ignores_corrupt_json_and_png(tmp_path):
    store = _store(tmp_path)
    store.save(_frame(), 8, 8, [])
    _wait(store)
    (store.folder / "999.json").write_text("no json", encoding="utf-8")
    (store.folder / "998.json").write_text('{"id": "x"}', encoding="utf-8")
    items = store.list()
    assert [item.id for item in items] == [1]
    store.close()


def test_close_waits_with_timeout(tmp_path):
    store = _store(tmp_path)
    store.save(_frame(), 8, 8, [])
    store.close()
    assert not store._thread.is_alive()
    assert isinstance(store.results.get(timeout=1.0), Sighting)


def test_manual_without_boxes_is_allowed(tmp_path):
    store = _store(tmp_path)
    store.save(_frame(), 8, 8, [], source="manual", conf=0.0)
    result = _wait(store)
    assert isinstance(result, Sighting) and result.source == "manual"
    store.close()


def test_a_session_without_sightings_leaves_no_empty_folder(tmp_path):
    store = _store(tmp_path)
    assert store.folder.is_dir()
    store.close()
    assert not store.folder.exists()


def test_json_keeps_the_boxes_and_frame_size_for_later_training(tmp_path):
    store = _store(tmp_path)
    store.save(_frame(), 8, 8, [(1, 1, 5, 5, 0.9)], conf=0.9, threshold=0.25)
    _wait(store)
    data = json.loads((store.folder / "001.json").read_text(encoding="utf-8"))
    assert data["frame"] == [8, 8]
    assert data["boxes"] == [[1.0, 1.0, 5.0, 5.0, 0.9]]
    store.close()
    assert store.folder.is_dir()
