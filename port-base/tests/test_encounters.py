"""Seguidor de encuentros: 3 de 5, gracia 8 s y fusión 15 m/90 s (Tarea 6 de 1.7.0)."""

from __future__ import annotations

import pytest

from ally_neo.encounters import EncounterTracker, haversine_m


def box(x: float = 100.0, y: float = 100.0, conf: float = 0.9, size: float = 20.0):
    return (x, y, x + size, y + size, conf)


def feed(tracker: EncounterTracker, seq: int, boxes, *, pos=None, now: float, rgb: bytes = b"A"):
    return tracker.update(seq, boxes, pos, rgb, 100, 100, now=now)


def test_two_of_five_does_not_confirm():
    tracker = EncounterTracker()
    present = [True, False, True, False, False]
    events = []
    for i, has in enumerate(present, start=1):
        out, confirmed = feed(tracker, i, [box()] if has else [], now=i * 0.1)
        events.extend(out)
        conf = confirmed
    assert events == []
    assert conf == frozenset()


def test_three_of_five_confirms_once():
    tracker = EncounterTracker()
    present = [True, False, True, True, False]
    events = []
    confirmed_by_seq = []
    for i, has in enumerate(present, start=1):
        out, confirmed = feed(tracker, i, [box()] if has else [], now=i * 0.1)
        events.extend(out)
        confirmed_by_seq.append(confirmed)
    assert len(events) == 1 and events[0].kind == "new"
    assert confirmed_by_seq[2] == frozenset()  # seq 3: 2 de 5
    assert confirmed_by_seq[3] == frozenset({0})  # seq 4: 3 de 5


def test_continuous_detection_never_repeats():
    tracker = EncounterTracker()
    events = []
    for i in range(1, 11):
        out, confirmed = feed(tracker, i, [box()], now=i * 0.1)
        events.extend(out)
    assert len(events) == 1
    assert confirmed == frozenset({0})
    assert tracker._tracks[0].confirmed is True


def test_reappearing_within_8s_does_not_alert():
    tracker = EncounterTracker()
    events = []
    for i in range(1, 4):
        out, _ = feed(tracker, i, [box()], now=i * 0.1)
        events.extend(out)
    out, _ = feed(tracker, 4, [box()], now=7.0)  # 6,8 s desde la última: dentro de la gracia
    events.extend(out)
    assert len(events) == 1


def test_reappearing_after_8s_beyond_15m_is_new():
    tracker = EncounterTracker()
    events = []
    for i in range(1, 4):
        out, _ = feed(tracker, i, [box()], pos=(40.0, -3.0), now=i * 0.1)
        events.extend(out)
    feed(tracker, 4, [], pos=(40.0, -3.0), now=9.0)  # cierra el track
    for i in range(5, 8):
        out, _ = feed(tracker, i, [box()], pos=(40.001, -3.0), now=9.0 + i * 0.1)  # ~111 m
        events.extend(out)
    assert len(events) == 2
    assert events[0].kind == "new" and events[1].kind == "new"
    assert events[0].encounter_id != events[1].encounter_id


def test_reappearing_after_8s_within_15m_and_90s_merges():
    tracker = EncounterTracker()
    events = []
    for i in range(1, 4):
        out, _ = feed(tracker, i, [box()], pos=(40.0, -3.0), now=i * 0.1)
        events.extend(out)
    feed(tracker, 4, [], pos=(40.0, -3.0), now=9.0)
    for i in range(5, 8):
        out, _ = feed(tracker, i, [box()], pos=(40.00005, -3.0), now=9.0 + i * 0.1)  # ~5,6 m
        events.extend(out)
    assert len(events) == 2
    assert events[1].kind == "merge"
    assert events[1].encounter_id == events[0].encounter_id


def test_beyond_90s_within_15m_is_new():
    tracker = EncounterTracker()
    events = []
    for i in range(1, 4):
        out, _ = feed(tracker, i, [box()], pos=(40.0, -3.0), now=i * 0.1)
        events.extend(out)
    feed(tracker, 4, [], pos=(40.0, -3.0), now=9.0)
    for i in range(5, 8):
        out, _ = feed(tracker, i, [box()], pos=(40.00005, -3.0), now=100.0 + i * 0.1)
        events.extend(out)
    assert len(events) == 2 and events[1].kind == "new"


def test_two_simultaneous_tracks_come_out_together():
    tracker = EncounterTracker()
    events = []
    for i in range(1, 4):
        out, _ = feed(tracker, i, [box(100, 100), box(500, 500)], now=i * 0.1)
        events.extend(out)
    assert len(events) == 2
    assert {e.encounter_id for e in events} == {events[0].encounter_id, events[1].encounter_id}


def test_no_position_never_merges_by_distance():
    tracker = EncounterTracker()
    events = []
    for i in range(1, 4):
        out, _ = feed(tracker, i, [box()], pos=None, now=i * 0.1)
        events.extend(out)
    feed(tracker, 4, [], pos=None, now=9.0)
    for i in range(5, 8):
        out, _ = feed(tracker, i, [box()], pos=(40.0, -3.0), now=9.0 + i * 0.1)
        events.extend(out)
    assert len(events) == 2 and events[1].kind == "new"


def test_haversine_known_distance():
    assert haversine_m((0.0, 0.0), (0.001, 0.0)) == pytest.approx(111.19, abs=1.0)


def test_event_keeps_the_confirming_frame():
    tracker = EncounterTracker()
    frame_a = bytes([1, 2, 3])
    frame_b = bytes([4, 5, 6])
    events = []
    for i in range(1, 4):
        out, _ = tracker.update(i, [box()], None, frame_a, 100, 100, now=i * 0.1)
        events.extend(out)
    tracker.update(4, [box()], None, frame_b, 100, 100, now=0.4)
    assert len(events) == 1
    assert events[0].rgb is frame_a


def test_update_returns_confirmed_indices():
    tracker = EncounterTracker()
    events = []
    for i in range(1, 4):
        out, confirmed = feed(tracker, i, [box(100, 100)], now=i * 0.1)
        events.extend(out)
    out, confirmed = feed(tracker, 4, [box(100, 100), box(500, 500)], now=0.4)
    events.extend(out)
    assert confirmed == frozenset({0})  # la segunda caja acaba de nacer
