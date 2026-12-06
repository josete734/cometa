"""Tests del ring buffer de log y del handler que alimenta el panel Tk."""

from __future__ import annotations

import logging

from ally_neo.logbuf import BufferHandler, LogBuffer


def test_ring_buffer_bounded_and_incremental_drain():
    buf = LogBuffer(maxlen=3)
    for i in range(5):
        buf.append(logging.INFO, f"m{i}")

    items, seq = buf.drain_since(0)
    assert [text for _, _, _, text in items] == ["m2", "m3", "m4"]
    assert seq == 5

    again, seq2 = buf.drain_since(seq)
    assert again == [] and seq2 == seq

    buf.append(logging.WARNING, "nuevo")
    fresh, seq3 = buf.drain_since(seq2)
    assert [text for _, _, _, text in fresh] == ["nuevo"] and seq3 == 6


def test_handler_formats_level_and_message():
    buf = LogBuffer()
    handler = BufferHandler(buf)
    handler.setFormatter(logging.Formatter("%(levelname)-5s %(name)s: %(message)s"))
    log = logging.getLogger("test.logbuf")
    log.handlers = [handler]
    log.setLevel(logging.INFO)
    log.propagate = False
    try:
        log.info("hola")
        log.warning("ojo")
        items, _ = buf.drain_since(0)
        assert "INFO  test.logbuf: hola" == items[0][3]
        assert "WARNING test.logbuf: ojo" == items[1][3]
        assert items[0][1] == logging.INFO and items[1][1] == logging.WARNING
        assert len(items[0][2].split(".")) == 2  # HH:MM:SS.mmm
    finally:
        log.handlers = []


def test_recent_returns_last_lines_in_order():
    buf = LogBuffer()
    for i in range(10):
        buf.append(logging.INFO, f"l{i}")
    recent = buf.recent(3)
    assert [text for _, _, _, text in recent] == ["l7", "l8", "l9"]


def test_clear_keeps_sequence_monotonic():
    buf = LogBuffer()
    buf.append(logging.INFO, "a")
    _, seq = buf.drain_since(0)
    buf.clear()
    fresh, seq2 = buf.drain_since(seq)
    assert fresh == [] and seq2 == seq
    buf.append(logging.INFO, "b")
    items, _ = buf.drain_since(seq2)
    assert [t for _, _, _, t in items] == ["b"]


if __name__ == "__main__":
    test_ring_buffer_bounded_and_incremental_drain()
    test_handler_formats_level_and_message()
    test_recent_returns_last_lines_in_order()
    test_clear_keeps_sequence_monotonic()
    print("logbuf tests OK")
