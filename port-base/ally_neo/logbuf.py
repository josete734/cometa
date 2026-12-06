"""Thread-safe in-app log ring buffer + logging handler for the Tk log panel.

Background threads (BLE/Wi-Fi/NeoSession/HEVC) append here; the Tk main thread
drains it in its 60 Hz tick. No Tk call ever happens off the main thread.
"""

from __future__ import annotations

import logging
import threading
import time
from collections import deque

LEVEL_NAMES = {
    logging.DEBUG: "DEBUG",
    logging.INFO: "INFO",
    logging.WARNING: "WARN",
    logging.ERROR: "ERROR",
    logging.CRITICAL: "CRIT",
}


class LogBuffer:
    """Bounded ring of ``(seq, levelno, HH:MM:SS.mmm, text)`` lines."""

    def __init__(self, maxlen: int = 1200):
        if maxlen < 2:
            raise ValueError("maxlen too small")
        self._lock = threading.Lock()
        self._lines: deque[tuple[int, int, str, str]] = deque(maxlen=maxlen)
        self._seq = 0

    def append(self, levelno: int, text: str, created: float | None = None) -> None:
        when = time.time() if created is None else created
        stamp = f"{time.strftime('%H:%M:%S', time.localtime(when))}.{int(when % 1 * 1000):03d}"
        with self._lock:
            self._seq += 1
            self._lines.append((self._seq, int(levelno), stamp, text))

    def drain_since(self, since_seq: int) -> tuple[list[tuple[int, int, str, str]], int]:
        """Return lines with seq > since_seq and the latest seq (thread-safe)."""
        with self._lock:
            items = [line for line in self._lines if line[0] > since_seq]
            return items, self._seq

    def recent(self, limit: int = 200) -> list[tuple[int, int, str, str]]:
        with self._lock:
            return list(self._lines)[-limit:]

    def clear(self) -> None:
        with self._lock:
            self._lines.clear()


class BufferHandler(logging.Handler):
    """Logging handler that formats records into a :class:`LogBuffer`."""

    def __init__(self, buffer: LogBuffer):
        super().__init__()
        self.buffer = buffer

    def emit(self, record: logging.LogRecord) -> None:
        try:
            text = self.format(record)
        except Exception:
            self.handleError(record)
            return
        self.buffer.append(record.levelno, text, record.created)
