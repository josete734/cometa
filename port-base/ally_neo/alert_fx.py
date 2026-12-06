"""Sonido y vibración del aviso de fauna, sin bloquear Tk (Tarea 7 de 1.7.0)."""

from __future__ import annotations

import sys
import threading
import time

_last_thread: list[threading.Thread | None] = [None]


def play_alert_sound(beep=None, *, sleep=None) -> None:
    """Dos tonos de 180 ms (880 y 1175 Hz) separados por 80 ms, en un hilo daemon."""

    def run() -> None:
        if beep is None:
            if sys.platform != "win32":
                return
            try:
                import winsound

                tone = winsound.Beep
            except Exception:
                return
        else:
            tone = beep
        wait = sleep or time.sleep
        try:
            tone(880, 180)
            wait(0.08)
            tone(1175, 180)
        except Exception:
            pass

    thread = threading.Thread(target=run, daemon=True, name="alert-sound")
    _last_thread[0] = thread
    thread.start()


def alert(sticks, *, sound: bool = True, vibration: bool = True, beep=None, sleep=None) -> None:
    """Vibración de dos pulsos y sonido según los ajustes; nunca lanza."""
    if vibration and sticks is not None:
        try:
            sticks.rumble_pattern(0.8, (180, 180), 120)
        except Exception:
            pass
    if sound:
        play_alert_sound(beep, sleep=sleep)
