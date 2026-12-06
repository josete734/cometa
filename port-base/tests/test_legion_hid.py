"""Diagnóstico del mando de la Legion Go por su interfaz HID de fabricante (solo lectura)."""

from __future__ import annotations

from ally_neo import legion_hid as lh

# Informe real en reposo (Legion Go, PID 61EB, firmware con ID 0x04), 64 bytes.
REST_04 = bytes.fromhex("0400a1640464040101010202" + "7f808180" + "00000000" + "0000" + "0180") + bytes(40)


def _with(base: bytes, **at: int) -> bytes:
    data = bytearray(base)
    for key, value in at.items():
        data[int(key[1:])] = value
    return bytes(data)


def test_rest_report_parses_to_centered_sticks():
    assert lh.parse_sticks(REST_04) == (0x7F, 0x80, 0x81, 0x80)
    assert not lh.sticks_moved(REST_04)


def test_a_deflected_stick_counts_as_movement_but_drift_does_not():
    assert lh.sticks_moved(_with(REST_04, b12=0xFF))  # izquierdo a tope en X
    assert lh.sticks_moved(_with(REST_04, b15=0x10))  # derecho a tope en Y
    assert not lh.sticks_moved(_with(REST_04, b13=0x80 + lh.MOVE_THRESHOLD))  # justo en el umbral


def test_old_firmware_report_0x74_carries_the_sticks_two_bytes_later():
    old = bytes([0x74, 0, 0, 0, 0, 100, 0, 100, 0, 0, 0, 0, 0, 0, 0x80, 0x80, 0xFF, 0x80]) + bytes(46)
    assert lh.parse_sticks(old) == (0x80, 0x80, 0xFF, 0x80)
    assert lh.sticks_moved(old)


def test_unknown_or_short_reports_are_ignored():
    assert lh.parse_sticks(b"") is None
    assert lh.parse_sticks(bytes([0x04, 0, 0])) is None
    assert lh.parse_sticks(bytes([0x09]) + bytes(63)) is None
    assert not lh.sticks_moved(bytes([0x09]) + bytes([0xFF]) * 63)


def test_mute_needs_half_a_second_of_hid_movement_with_xinput_at_zero():
    watch = lh.MuteWatch()
    assert not watch.update(hid_moved=True, xinput_idle=True, now=10.0)
    assert not watch.update(hid_moved=True, xinput_idle=True, now=10.4)
    assert watch.update(hid_moved=True, xinput_idle=True, now=10.5)


def test_mute_never_triggers_while_xinput_follows_the_sticks():
    watch = lh.MuteWatch()
    for i in range(40):
        assert not watch.update(hid_moved=True, xinput_idle=False, now=10.0 + i * 0.1)


def test_mute_stays_readable_after_release_and_clears_when_xinput_moves():
    watch = lh.MuteWatch()
    watch.update(hid_moved=True, xinput_idle=True, now=0.0)
    assert watch.update(hid_moved=True, xinput_idle=True, now=1.0)
    assert watch.update(hid_moved=False, xinput_idle=True, now=5.0)  # suelta: el aviso sigue
    assert not watch.update(hid_moved=False, xinput_idle=True, now=1.0 + lh.MUTE_HOLD_S + 0.1)
    watch.update(hid_moved=True, xinput_idle=True, now=30.0)
    assert watch.update(hid_moved=True, xinput_idle=True, now=31.0)
    assert not watch.update(hid_moved=True, xinput_idle=False, now=31.1)  # XInput responde: no es mudo


def test_reader_is_inert_off_windows():
    reader = lh.LegionHid()
    assert reader.moved(now=0.0) is False
    assert reader.status() in {"no disponible", "sin interfaz"}


def _window(hid_moves: bool):
    from types import SimpleNamespace

    logs: list[str] = []
    toasts: list[str] = []
    win = SimpleNamespace(
        _legion_hid=SimpleNamespace(moved=lambda _now: hid_moves),
        _pad_watch=lh.MuteWatch(),
        _pad_mute=False,
        _pad_moved_logged=set(),
        _menu_visible=False,
        ui_log=lambda text, *_a: logs.append(text),
        toast=lambda text, *_a: toasts.append(text),
    )
    return win, logs, toasts


def test_window_flags_a_mute_pad_once_and_logs_it():
    from ally_neo.display import VideoWindow
    from ally_neo.sticks import GamepadReading

    win, logs, toasts = _window(hid_moves=True)
    idle = GamepadReading(0.0, 0.01, 0.0, 0.0)
    for t in (0.0, 0.3, 0.6, 0.9):
        VideoWindow._update_pad_mute(win, t, idle)
    assert win._pad_mute is True
    assert len(toasts) == 1 and "MANDO" in toasts[0]
    assert sum("XInput" in line for line in logs) == 1
    assert sum("HID" in line and "primer" in line for line in logs) == 1


def test_window_logs_the_first_xinput_stick_movement_and_never_calls_it_mute():
    from ally_neo.display import VideoWindow
    from ally_neo.sticks import GamepadReading

    win, logs, toasts = _window(hid_moves=True)
    for t in (0.0, 0.5, 1.0):
        VideoWindow._update_pad_mute(win, t, GamepadReading(0.6, 0.0, 0.0, 0.0))
    assert win._pad_mute is False and toasts == []
    assert logs.count("mando: los sticks llegan por XInput") == 1


def test_window_without_the_hid_reader_does_nothing():
    from types import SimpleNamespace

    from ally_neo.display import VideoWindow

    win = SimpleNamespace(_pad_mute=False)
    VideoWindow._update_pad_mute(win, 1.0, None)
    assert win._pad_mute is False


def test_selftest_line_names_the_interface_state():
    assert lh.selftest_line().startswith("HID Legion: ")


def _dry_window():
    from types import SimpleNamespace

    toasts: list[str] = []
    win = SimpleNamespace(
        _dry_hint_since=None, _dry_hint_next=0.0, toast=lambda text, *_a: toasts.append(text)
    )
    return win, toasts


def test_moving_the_sticks_in_seguro_explains_once_why_nothing_happens():
    from types import SimpleNamespace

    from ally_neo.display import VideoWindow
    from ally_neo.sticks import GamepadReading

    win, toasts = _dry_window()
    snap = SimpleNamespace(stage="live", dry=True)
    pushed = GamepadReading(0.0, 0.8, 0.0, 0.0)
    for t in (0.0, 0.5, 1.0, 1.5, 5.0):
        VideoWindow._hint_dry_sticks(win, t, pushed, snap)
    assert len(toasts) == 1 and "SEGURO" in toasts[0]


def test_no_seguro_hint_when_armed_unlinked_or_just_brushing_a_stick():
    from types import SimpleNamespace

    from ally_neo.display import VideoWindow
    from ally_neo.sticks import GamepadReading

    pushed = GamepadReading(0.0, 0.8, 0.0, 0.0)
    for snap, pad, times in (
        (SimpleNamespace(stage="live", dry=False), pushed, (0.0, 2.0)),  # armado
        (None, pushed, (0.0, 2.0)),  # sin enlace
        (SimpleNamespace(stage="live", dry=True), GamepadReading(0.0, 0.2, 0.0, 0.0), (0.0, 2.0)),  # roce
        (SimpleNamespace(stage="live", dry=True), pushed, (0.0, 0.4)),  # menos de 1 s
    ):
        win, toasts = _dry_window()
        for t in times:
            VideoWindow._hint_dry_sticks(win, t, pad, snap)
        assert toasts == []
