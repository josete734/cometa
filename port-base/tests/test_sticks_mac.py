"""Tests for Windows XInput struct layout (exact 12B/16B), non-inverted Y axis, and gimbal triggers."""

from __future__ import annotations

import ctypes
import time

from ally_neo.sticks import (
    XINPUT_GAMEPAD,
    XINPUT_LEFT_SHOULDER,
    XINPUT_RIGHT_SHOULDER,
    XINPUT_STATE,
    XINPUT_VIBRATION,
    AllySticks,
    AllySticksWin,
)


def test_xinput_struct_sizes_exact():
    assert ctypes.sizeof(XINPUT_GAMEPAD) == 12
    assert ctypes.sizeof(XINPUT_STATE) == 16
    assert ctypes.sizeof(XINPUT_VIBRATION) == 4


def test_rumble_is_safe_without_pad_and_calls_xinput_set_state():
    calls: list[tuple[int, tuple[int, int]]] = []

    def fake_set_state(index: int, vib_ptr) -> int:
        vib = ctypes.cast(vib_ptr, ctypes.POINTER(XINPUT_VIBRATION)).contents
        calls.append((index, (vib.wLeftMotorSpeed, vib.wRightMotorSpeed)))
        return 0

    win = AllySticksWin(get_state_fn=lambda *_a: 1167, set_state_fn=fake_set_state)
    win.rumble(1.0, ms=1)
    time.sleep(0.05)
    assert calls[0] == (0, (65535, 65535))  # encendido
    assert calls[-1] == (0, (0, 0))  # apagado tras ms

    # Sin backend (macOS/Linux) no debe lanzar.
    AllySticks().rumble()
    AllySticksWin(get_state_fn=lambda *_a: 1167).rumble()


def test_xinput_axes_are_not_inverted_and_gimbal_triggers_work():
    def fake_get_state(index: int, state_ptr) -> int:
        if index != 0:
            return 1167  # ERROR_DEVICE_NOT_CONNECTED
        st = ctypes.cast(state_ptr, ctypes.POINTER(XINPUT_STATE)).contents
        st.dwPacketNumber = 1
        st.Gamepad.sThumbLX = 16384
        st.Gamepad.sThumbLY = 32767  # UP in XInput -> MUST stay +1.0 (throttle UP)
        st.Gamepad.sThumbRX = -32768  # LEFT -> -1.0
        st.Gamepad.sThumbRY = 32767  # UP -> +1.0 (pitch FORWARD)
        st.Gamepad.bLeftTrigger = 0
        st.Gamepad.bRightTrigger = 255
        st.Gamepad.wButtons = 0
        return 0

    sticks = AllySticksWin(get_state_fn=fake_get_state)
    assert sticks.connected()
    reading = sticks.read_full()
    assert reading is not None
    assert reading.ly == 1.0
    assert reading.ry == 1.0
    assert reading.rx == -1.0
    assert 0.49 < reading.lx < 0.51
    assert reading.gimbal_axis == 1.0

    # Test shoulder button gimbal tilt down
    def fake_lb(index: int, state_ptr) -> int:
        if index != 0:
            return 1167
        st = ctypes.cast(state_ptr, ctypes.POINTER(XINPUT_STATE)).contents
        st.Gamepad.wButtons = XINPUT_LEFT_SHOULDER
        st.Gamepad.bLeftTrigger = 0
        st.Gamepad.bRightTrigger = 0
        return 0

    lb = AllySticksWin(get_state_fn=fake_lb).read_full()
    assert lb is not None and lb.gimbal_axis < -0.5

    def fake_rb(index: int, state_ptr) -> int:
        if index != 0:
            return 1167
        st = ctypes.cast(state_ptr, ctypes.POINTER(XINPUT_STATE)).contents
        st.Gamepad.wButtons = XINPUT_RIGHT_SHOULDER
        return 0

    rb = AllySticksWin(get_state_fn=fake_rb).read_full()
    assert rb is not None and rb.gimbal_axis > 0.5


def test_reading_carries_the_xinput_slot_it_came_from():
    connected = {2}

    def fake_get_state(index: int, state_ptr) -> int:
        return 0 if index in connected else 1167  # ERROR_DEVICE_NOT_CONNECTED

    sticks = AllySticksWin(get_state_fn=fake_get_state)
    first = sticks.read_full()
    assert first is not None and first.slot == 2
    connected.clear()
    connected.add(1)  # la ranura 2 cae y el mismo sondeo encuentra otro mando
    second = sticks.read_full()
    assert second is not None and second.slot == 1


def test_cross_platform_wrapper_safe_when_no_pad():
    s = AllySticks()
    assert isinstance(s.connected(), bool)


def test_no_pad_rescans_at_most_once_per_interval_and_triggers_have_deadzone():
    calls: list[int] = []

    def absent(index: int, _state_ptr) -> int:
        calls.append(index)
        return 1167

    sticks = AllySticksWin(get_state_fn=absent)
    for _ in range(50):
        assert sticks.read_full() is None
    assert len(calls) == 4  # un solo barrido de las 4 ranuras, no 200 llamadas

    from ally_neo.sticks import GamepadReading

    assert GamepadReading(0, 0, 0, 0, lt=0.05, rt=0.0).gimbal_axis == 0.0  # ruido en reposo
    assert GamepadReading(0, 0, 0, 0, lt=0.0, rt=1.0).gimbal_axis == 1.0


# --- A14: vibración de dos pulsos -------------------------------------------------------


def _rumble_stick():
    from ally_neo.sticks import AllySticksWin

    stick = AllySticksWin(get_state_fn=None, set_state_fn=lambda *_a: 0)
    levels: list[float] = []
    stick._set_level = lambda idx, level: levels.append(level)
    return stick, levels


def test_rumble_pattern_two_pulses_180_gap_120():
    stick, levels = _rumble_stick()
    sleeps: list[float] = []
    stick.rumble_pattern(0.8, (180, 180), 120, sleep=sleeps.append)
    stick._rumble_thread.join(1.0)
    assert levels == [0.8, 0.0, 0.8, 0.0]
    assert sleeps == [0.18, 0.12, 0.18]


def test_second_pattern_cancels_the_first():
    import threading
    import time

    stick, levels = _rumble_stick()
    gate = threading.Event()
    started = threading.Event()

    def slow_sleep(_seconds: float) -> None:
        started.set()
        gate.wait(1.0)

    stick.rumble_pattern(0.8, (180, 180), 120, sleep=slow_sleep)
    assert started.wait(1.0)
    stick.rumble_pattern(0.8, (180, 180), 120, sleep=lambda _s: None)
    stick._rumble_thread.join(1.0)
    assert levels[-1] == 0.0
    gate.set()
    time.sleep(0.05)  # el primer hilo despierta, ve el token viejo y no toca el motor
    assert levels[-1] == 0.0


def test_close_stops_any_pattern_at_zero():
    import threading

    stick, levels = _rumble_stick()
    gate = threading.Event()

    def slow_sleep(_seconds: float) -> None:
        gate.wait(1.0)

    stick.rumble_pattern(0.8, (180, 180), 120, sleep=slow_sleep)
    stick.close()
    assert levels[-1] == 0.0
    gate.set()


def test_rumble_pattern_is_safe_without_pad():
    from ally_neo.sticks import AllySticksWin, NullSticks

    stick = AllySticksWin(get_state_fn=None, set_state_fn=None)
    stick.rumble_pattern(0.8, (180, 180), 120, sleep=lambda _s: None)
    stick._rumble_thread.join(1.0)
    stick.close()
    NullSticks().rumble_pattern()
    NullSticks().close()


def test_other_slots_reports_extra_pads_and_whether_they_move():
    """Diagnóstico: un mando «fantasma» en la ranura leída y el de verdad en otra."""
    moving = {1: 20000}

    def fake_get_state(index: int, state_ptr) -> int:
        if index not in (0, 1):
            return 1167
        st = ctypes.cast(state_ptr, ctypes.POINTER(XINPUT_STATE)).contents
        st.Gamepad.wButtons = 0
        st.Gamepad.sThumbLX = moving.get(index, 0)
        return 0

    sticks = AllySticksWin(get_state_fn=fake_get_state)
    reading = sticks.read_full()
    assert reading is not None and reading.slot == 0 and reading.lx == 0.0
    assert sticks.other_slots() == [(1, True)]
    moving.clear()
    assert sticks.other_slots() == [(1, False)]
    assert sticks.read_full().slot == 0, "mirar otras ranuras no cambia la que se lee"


def test_other_slots_is_empty_when_there_is_no_pad_at_all():
    sticks = AllySticksWin(get_state_fn=lambda _index, _ptr: 1167)
    assert sticks.read_full() is None
    assert sticks.other_slots() == []


def test_window_logs_extra_pads_once_and_warns_when_another_slot_moves():
    from types import SimpleNamespace

    from ally_neo.display import VideoWindow

    logs: list[str] = []
    win = SimpleNamespace(
        _pad_others=None, _pad_slot=0, _pad_other_warned=False, ui_log=lambda text, *_a: logs.append(text)
    )
    VideoWindow._note_other_pads(win, [])
    assert logs == []
    VideoWindow._note_other_pads(win, [(1, False)])
    VideoWindow._note_other_pads(win, [(1, False)])
    assert len(logs) == 1 and "ranura" in logs[0]
    VideoWindow._note_other_pads(win, [(1, True)])
    VideoWindow._note_other_pads(win, [(1, True)])
    assert len(logs) == 2 and "se mueve" in logs[1]
