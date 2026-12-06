"""Sonido y vibración del aviso de fauna (Tarea 7 de 1.7.0)."""

from __future__ import annotations

from ally_neo import alert_fx


def test_alert_sound_two_tones_180ms_gap_80ms():
    beeps: list[tuple[int, int]] = []
    sleeps: list[float] = []
    alert_fx.play_alert_sound(lambda freq, ms: beeps.append((freq, ms)), sleep=sleeps.append)
    alert_fx._last_thread[0].join(1.0)
    assert beeps == [(880, 180), (1175, 180)]
    assert sleeps == [0.08]


def test_alert_respects_sound_and_vibration_settings():
    class Sticks:
        def __init__(self):
            self.calls: list[tuple] = []

        def rumble_pattern(self, *args, **kwargs):
            self.calls.append((args, kwargs))

    sticks = Sticks()
    beeps: list[tuple[int, int]] = []
    alert_fx.alert(
        sticks, sound=False, vibration=True, beep=lambda f, m: beeps.append((f, m)), sleep=lambda _s: None
    )
    assert len(sticks.calls) == 1 and beeps == []
    assert sticks.calls[0][0] == (0.8, (180, 180), 120)

    alert_fx.alert(
        sticks, sound=True, vibration=False, beep=lambda f, m: beeps.append((f, m)), sleep=lambda _s: None
    )
    alert_fx._last_thread[0].join(1.0)
    assert len(sticks.calls) == 1  # no vibra cuando está apagado
    assert beeps == [(880, 180), (1175, 180)]
