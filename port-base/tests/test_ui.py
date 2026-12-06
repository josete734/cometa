"""Lógica de la ventana que se prueba sin abrir Tk."""

from pathlib import Path
from types import SimpleNamespace

import pytest

from ally_neo.display import VideoWindow
from ally_neo.telemetry import mode_label


def test_request_dry_confirms_only_when_arming_seguro_in_flight():
    calls = []

    def window(*, flying: bool, dry: bool) -> SimpleNamespace:
        return SimpleNamespace(
            dry_state=lambda: dry,
            _flying=lambda: flying,
            confirm=lambda *_a, danger=False: calls.append(("confirm", danger)),
            set_dry=lambda value: calls.append(("set", value)),
        )

    VideoWindow.request_dry(window(flying=True, dry=False))  # en el aire: un roce no corta los mandos
    VideoWindow.request_dry(window(flying=True, dry=True))  # desarmar SEGURO en el aire: directo
    # En tierra (también desde el interruptor del menú, que pasa el valor): directo.
    VideoWindow.request_dry(window(flying=False, dry=False), True)
    assert calls == [("confirm", True), ("set", False), ("set", True)]


def test_mode_label_splits_words_and_cuts_at_a_word():
    assert mode_label("Atti") == "ATTI"
    assert mode_label("AssistedTakeoff") == "DESPEGANDO"  # conocidos: nombre corto en español
    assert mode_label("FORCE_LANDING") == "ATERR. FORZADO"
    assert mode_label("GPS_NewMode") == "GPS NEW MODE"  # desconocido: troceado
    assert mode_label("SuperLongUnknownMode") == "SUPER LONG…"  # y cortado por palabra


def test_chip_summary_keeps_short_texts_and_falls_back_to_the_panel_text():
    from ally_neo.display import _CHIP_STAGE_TEXT

    def window(title: str) -> SimpleNamespace:
        return SimpleNamespace(
            connection_summary=lambda *_a: (title, "#fff", "texto largo del panel"), fps=17.0
        )

    snap = SimpleNamespace(link_age_s=0.012)
    assert VideoWindow.chip_summary(window("EN VIVO"), snap, "", "", True)[2] == "12 ms · 17 fps"
    assert VideoWindow.chip_summary(window("CONECTANDO"), None, "ble_pair", "", False)[2] == "Emparejando"
    assert VideoWindow.chip_summary(window("CONECTANDO"), None, "raro", "", False)[2] == "Abriendo el enlace"
    assert VideoWindow.chip_summary(window("OTRO"), None, "", "", False)[2] == "texto largo del panel"
    # El texto del chip tiene 178 px a 10 pt: con 24 caracteres cabe sin «…».
    assert max(len(t) for t in _CHIP_STAGE_TEXT.values()) <= 24


def test_running_gamepad_hogs_parses_tasklist(monkeypatch):
    import subprocess

    from ally_neo import sticks

    out = '"System","4","Services","0","24 K"\n"steam.exe","812","Console","1","90.000 K"\n'
    monkeypatch.setattr(sticks, "_IS_WIN", True)
    monkeypatch.setattr(subprocess, "run", lambda *_a, **_k: SimpleNamespace(stdout=out))
    assert sticks.running_gamepad_hogs() == ["Steam"]
    monkeypatch.setattr(subprocess, "run", lambda *_a, **_k: SimpleNamespace(stdout='"System","4"\n'))
    assert sticks.running_gamepad_hogs() == []

    def boom(*_a, **_k):
        raise OSError("sin tasklist")

    monkeypatch.setattr(subprocess, "run", boom)
    assert sticks.running_gamepad_hogs() == []
    monkeypatch.setattr(sticks, "_IS_WIN", False)
    assert sticks.running_gamepad_hogs() == []


def test_short_path_uses_tilde_and_splits_at_separators():
    import os
    from pathlib import Path

    from ally_neo.ui_menu import _short_path

    text = _short_path(Path.home() / "OneDrive" / "Documentos" / "ally-neo")
    assert text == f"~{os.sep}OneDrive{os.sep}Documentos\n{os.sep}ally-neo"
    assert all(len(line) <= 22 for line in text.splitlines())


def test_shutdown_steam_runs_steam_shutdown_from_the_registry(monkeypatch):
    import subprocess
    import sys

    from ally_neo import sticks

    class Key:
        def __enter__(self):
            return self

        def __exit__(self, *_a):
            return False

    fake_reg = SimpleNamespace(
        HKEY_CURRENT_USER=1,
        OpenKey=lambda *_a: Key(),
        QueryValueEx=lambda _k, name: ("c:/steam/steam.exe", 1) if name == "SteamExe" else None,
    )
    calls = []
    monkeypatch.setitem(sys.modules, "winreg", fake_reg)
    monkeypatch.setattr(sticks, "_IS_WIN", True)
    monkeypatch.setattr(subprocess, "Popen", lambda args, **_k: calls.append(args))
    assert sticks.shutdown_steam() is True
    assert calls == [["c:/steam/steam.exe", "-shutdown"]]

    def missing(*_a):
        raise FileNotFoundError("sin Steam")

    monkeypatch.setattr(fake_reg, "OpenKey", missing)
    assert sticks.shutdown_steam() is False
    monkeypatch.setattr(sticks, "_IS_WIN", False)
    assert sticks.shutdown_steam() is False


def test_forget_ble_identity_moves_the_file_aside_without_reading_it(tmp_path):
    from ally_neo.cred import forget_ble_identity

    ident = tmp_path / "ble_identity.json"
    assert forget_ble_identity(ident) is False  # no existía
    ident.write_text("{}", encoding="utf-8")
    assert forget_ble_identity(ident) is True
    assert not ident.exists() and (tmp_path / "ble_identity.json.old").exists()


@pytest.mark.parametrize(
    ("action", "title"),
    (
        ("connect_ble", "¿RECONECTAR EN VUELO?"),
        ("repair_ble", "¿REEMPAREJAR EN VUELO?"),
        ("disconnect", "¿DESCONECTAR EN VUELO?"),
        ("request_exit", "¿SALIR EN VUELO?"),
    ),
)
def test_in_flight_session_actions_ask_confirmation(action, title):
    calls: list = []
    win = SimpleNamespace(
        _maybe_flying=lambda: True,
        ui_log=lambda *_a, **_k: None,
        toast=lambda *_a, **_k: None,
        confirm=lambda t, *_a, **_k: calls.append(t),
        connect_ble=lambda: calls.append("connect"),
        _on_disconnect=lambda: calls.append("disconnect"),
        _handle_close=lambda: calls.append("close"),
    )
    win._reconnect = VideoWindow._reconnect.__get__(win)
    getattr(VideoWindow, action)(win)
    assert calls == [title]  # nada se ejecuta hasta confirmar


def _warn_snap(**kw):
    base = dict(
        batt={"soc": 80},
        osd={"motor_on": True, "sats": 12},
        stage="live",
        link_age_s=0.1,
        landing_active=False,
        dry=False,
        pad_connected=True,
        pilot_descent_age_s=None,
        descent_timeout_age_s=None,
    )
    base.update(kw)
    return SimpleNamespace(**base)


def test_warning_priorities():
    from ally_neo.display import warning_message
    from ally_neo.ui_theme import AMB, RED_HI

    assert warning_message(_warn_snap(), 12)[0] == ""
    msg, color, lost = warning_message(_warn_snap(link_age_s=6.0, batt={"soc": 10}), 12)
    assert lost and color == RED_HI and "6 s" in msg  # enlace perdido gana a batería baja
    assert warning_message(_warn_snap(batt={"soc": 17}), 12)[:2] == ("BATERÍA BAJA 17% — aterriza", RED_HI)
    assert warning_message(_warn_snap(batt={"soc": 27}), 12)[1] == AMB  # aviso temprano en ámbar
    assert warning_message(_warn_snap(batt={"soc": 27}, osd={"motor_on": False, "sats": 12}), 12)[0] == ""
    msg, color, _ = warning_message(_warn_snap(osd={"motor_on": True, "sats": 4}), 12)
    assert msg.startswith("GPS DÉBIL · 4 sat") and color == AMB
    assert warning_message(_warn_snap(osd={"motor_on": False, "sats": 4}), 12)[0] == ""  # en tierra, no


def test_fc_landing_or_rth_on_its_own_is_announced_neutrally():
    from ally_neo.display import warning_message
    from ally_neo.ui_theme import AMB

    def snap(mode: str, **kw):
        return _warn_snap(osd={"motor_on": True, "sats": 12, "flyc_state_name": mode}, **kw)

    for mode in ("AutoLanding", "AttiLanding", "FORCE_LANDING"):
        assert warning_message(snap(mode), 12) == (f"DRON ATERRIZANDO (modo {mode})", AMB, False)
    assert warning_message(snap("GoHome"), 12) == ("DRON VOLVIENDO A CASA", AMB, False)
    assert warning_message(snap("AutoLanding", pilot_descent_age_s=2.0), 12)[0] == ""  # lo pidió el piloto
    late = warning_message(snap("AutoLanding", pilot_descent_age_s=30.0), 12)[0]
    assert late.startswith("DRON ATERRIZANDO")
    msg = warning_message(snap("AutoLanding", landing_active=True), 12)[0]
    assert msg == "ATERRIZANDO — throttle arriba para cancelar"


def test_descent_window_ending_in_the_air_is_shown_for_a_while():
    """status_text no se ve en vuelo: el fin de los 15 s con motores en marcha va al aviso central."""
    from ally_neo.display import warning_message
    from ally_neo.ui_theme import AMB

    msg, color, _ = warning_message(_warn_snap(descent_timeout_age_s=3.0), 12)
    assert msg.startswith("DESCENSO SIN TERMINAR") and color == AMB
    assert warning_message(_warn_snap(descent_timeout_age_s=20.0), 12)[0] == ""
    ground = _warn_snap(descent_timeout_age_s=3.0, osd={"motor_on": False, "sats": 12})
    assert warning_message(ground, 12)[0] == ""


def test_low_battery_on_the_ground_says_charge_instead_of_land():
    from ally_neo.display import warning_message

    ground = _warn_snap(batt={"soc": 10}, osd={"motor_on": False, "sats": 12})
    assert warning_message(ground, 12)[0] == "BATERÍA BAJA 10% — carga antes de volar"
    assert warning_message(_warn_snap(batt={"soc": 10}), 12)[0] == "BATERÍA BAJA 10% — aterriza"


def test_link_lost_warning_does_not_promise_what_the_drone_will_do():
    from ally_neo.display import warning_message

    msg, _color, lost = warning_message(_warn_snap(link_age_s=6.0), 12)
    assert lost and "sin verificar" in msg and "sticks a neutro" not in msg


def test_only_udp_never_marks_bluetooth_as_paired():
    from ally_neo.loop import SessionSnapshot

    snap = SessionSnapshot(stage="live", method="udp")
    states = VideoWindow.pipeline_states(snap, "connecting", False)
    assert states["BLE"] is False
    assert states["WI-FI"] is True and states["UDP"] is True


def test_demo_snapshot_is_explicitly_ready_for_ui_validation():
    from ally_neo.demo import demo_snapshot

    assert demo_snapshot().control_ready


def test_neutral_gate_warning_and_takeoff_are_explicit():
    from ally_neo.display import warning_message
    from ally_neo.loop import SessionSnapshot
    from ally_neo.ui_theme import AMB

    snap = _warn_snap()
    snap.awaiting_neutral = True
    msg, color, _ = warning_message(snap, 12)
    assert "CENTRA STICKS" in msg and color == AMB

    calls: list[str] = []
    win = SimpleNamespace(
        _snap=SessionSnapshot(stage="live", dry=False, awaiting_neutral=True),
        dry_state=lambda: False,
        _link_up=lambda: True,
        toast=lambda msg, *_args: calls.append(msg),
        ui_log=lambda *_args: None,
        _on_takeoff=lambda: calls.append("takeoff"),
    )
    VideoWindow.takeoff(win)
    assert calls and "CENTRA STICKS" in calls[-1]
    assert "takeoff" not in calls


def test_link_lost_outranks_a_stale_preflight_failure():
    from ally_neo.display import warning_message

    stale = {"motor_on": False, "sats": 12, "start_fail_reason": 0x1D, "start_fail_text": "IMU"}
    assert warning_message(_warn_snap(osd=stale), 12)[0] == "PREVUELO: IMU"
    msg, _color, lost = warning_message(_warn_snap(osd=stale, link_age_s=6.0), 12)
    assert msg.startswith("ENLACE PERDIDO") and lost  # el PREVUELO es un dato de hace 6 s


def _ready_snap(**changes):
    from ally_neo.loop import SessionSnapshot

    snap = SessionSnapshot(
        stage="live",
        method="ble",
        serial_hex="1581F7F8248001234567",
        authority="granted",
        osd={"height_m": 0.0, "sats": 10, "start_fail_reason": 0},
        osd_age_s=0.01,
        session_age_s=7.0,
        link_age_s=0.01,
    )
    return SessionSnapshot(**{**snap.__dict__, **changes})


def _diagnostics(snapshot_provider) -> str:
    win = SimpleNamespace(
        config_dir_path=lambda: Path("cfg"),
        _snapshot_provider=snapshot_provider,
        settings={},
        _banner_stage="live",
        _banner_text="",
        _pad=None,
        fps=0.0,
        _frames_total=0,
        _video_res=(0, 0),
        log_buffer=None,
    )
    return VideoWindow._diagnostics_text(win)


def test_diagnostics_text_shows_only_the_tail_of_the_drone_serial():
    """El diagnóstico guardado viaja a otros agentes: del serial, solo los 4 últimos caracteres."""
    text = _diagnostics(_ready_snap)
    assert "serial: …4567 · enlace: Wi-Fi" in text and "1581F7F8" not in text


def test_diagnostics_text_leaves_out_the_drone_position():
    """Como el log desde la 1.6.1: la OSD del diagnóstico va sin latitud ni longitud."""
    osd = {"height_m": 1.5, "sats": 12, "lat": 12.345678, "lon": -98.765432}
    text = _diagnostics(lambda: _ready_snap(osd=osd))
    assert "12.345678" not in text and "98.765432" not in text
    assert "'sats': 12" in text  # el resto de la OSD sigue


def test_rejected_takeoff_shows_the_session_reason():
    """La sesión rechaza DESPEGAR (p. ej. batería baja): el piloto ve el motivo, no silencio."""
    reason = "Despegue bloqueado: batería insuficiente (10% ≤ 12%)"
    calls: list[str] = []
    win = SimpleNamespace(
        _snap=_ready_snap(dry=False),
        dry_state=lambda: False,
        _link_up=lambda: True,
        flight_actions_ready=VideoWindow.flight_actions_ready,
        toast=lambda msg, *_args: calls.append(msg),
        ui_log=lambda *_args: None,
        _on_takeoff=lambda: False,
        # el lazo ya ha sobrescrito status_text; el motivo del rechazo va aparte
        _snapshot_provider=lambda: _ready_snap(status_text="Vídeo HEVC activo", takeoff_refusal=reason),
    )
    VideoWindow.takeoff(win)
    assert calls == [reason]


def test_connection_summary_distinguishes_transport_partial_control_and_video():
    from ally_neo.loop import SessionSnapshot
    from ally_neo.ui_theme import AMB, GRN

    win = SimpleNamespace(fps=0.0)
    partial = SessionSnapshot(stage="live", session_age_s=7.0)
    title, color, text = VideoWindow.connection_summary(win, partial, "connecting", "", False)
    assert title == "DRON NO LISTO" and color == AMB
    assert "falta el enlace Wi-Fi del dron o datos" in text and "Enlace OK" not in text

    ready = _ready_snap()
    title, color, text = VideoWindow.connection_summary(win, ready, "", "", False)
    assert title == "CONTROL LISTO" and "Telemetría recibida; esperando vídeo" == text
    title, color, _text = VideoWindow.connection_summary(win, ready, "", "", True)
    assert title == "EN VIVO" and color == GRN


def test_flight_actions_require_fresh_control_neutral_and_no_safe_mode():
    from ally_neo.loop import SessionSnapshot

    assert VideoWindow.flight_actions_ready(_ready_snap())
    assert not VideoWindow.flight_actions_ready(_ready_snap(awaiting_neutral=True))
    assert not VideoWindow.flight_actions_ready(_ready_snap(dry=True))
    assert not VideoWindow.flight_actions_ready(SessionSnapshot(stage="live"))
    assert not VideoWindow.flight_actions_ready(None)


def test_keyframe_without_session_does_not_claim_it_was_sent():
    from ally_neo.loop import SessionSnapshot

    calls: list[str] = []
    win = SimpleNamespace(
        _snap=SessionSnapshot(stage="idle"),
        _link_up=lambda: False,
        ui_log=lambda *_args: None,
        toast=lambda msg, *_args: calls.append(msg),
        _on_keyframe=lambda: calls.append("sent"),
    )
    VideoWindow.request_keyframe(win)
    assert "sent" not in calls
    assert calls and "Sin enlace" in calls[-1]


def test_recovery_appears_after_six_seconds_and_shows_the_iphone_workaround():
    from ally_neo.loop import SessionSnapshot

    early = SessionSnapshot(stage="live", session_age_s=5.9)
    assert not VideoWindow.cold_recovery_required(early)
    late = SessionSnapshot(stage="live", session_age_s=6.0)
    assert VideoWindow.cold_recovery_required(late)
    steps = VideoWindow.connection_checklist(late, "connecting")
    text = "\n".join(item for item, _state in steps)
    # El panel de recuperación solo tiene REINTENTAR BLUETOOTH y DESCONECTAR, y desconectar sobra
    # (connect_ble ya cierra la sesión): la guía solo nombra el botón que lleva a la solución.
    assert len(steps) == 5 and "DESCONECTAR" not in text
    assert "1. Con el Neo encendido, abre DJI Fly hasta ver imagen" in text
    assert "Apaga Wi-Fi y Bluetooth del móvil" in text
    assert "4. Pulsa REINTENTAR BLUETOOTH" in text


def _gimbal_win(osd, sent: list):
    from ally_neo.loop import SessionSnapshot

    toasts: list[tuple[str, str]] = []
    win = SimpleNamespace(
        _snap=SessionSnapshot(stage="live", osd=osd),
        _gimbal_target=0.0,
        _gimbal_lbl=SimpleNamespace(configure=lambda **_kw: None),
        _draw_gimbal=lambda force=False: None,
        ui_log=lambda *_args: None,
        _link_up=lambda: True,
        toast=lambda msg, color=None, *_args: toasts.append((msg, color)),
        _on_gimbal_abs=sent.append,
    )
    win._flying = lambda: VideoWindow._flying(win)
    return win, toasts


def test_gimbal_on_the_ground_is_explained_instead_of_sent():
    """pcap 122914/123714: con motores parados el Neo 1 ignora 0x04/0x14 y 0x04/0x01."""
    from ally_neo.ui_theme import AMB

    sent: list[float] = []
    win, toasts = _gimbal_win({"motor_on": False, "in_air": False}, sent)
    VideoWindow._gimbal_set(win, -90.0, "x")
    assert sent == []
    assert toasts == [("En tierra el Neo 1 no mueve el gimbal (motores parados). Despega y repite.", AMB)]


@pytest.mark.parametrize("osd", [{"motor_on": True, "in_air": False}, None])
def test_gimbal_is_sent_in_flight_or_with_unknown_telemetry(osd):
    sent: list[float] = []
    win, toasts = _gimbal_win(osd, sent)
    VideoWindow._gimbal_set(win, -90.0, "x")
    assert sent == [-90.0] and toasts == []


def test_land_and_force_land_stay_reachable_during_resync_and_safe_mode_in_flight():
    """Tras un resync no hay autoridad ni OSD fresco: DESPEGAR se apaga, ATERRIZAR y FORZAR no."""
    from ally_neo.loop import SessionSnapshot

    air = {"motor_on": True, "in_air": True, "height_m": 5.0}
    resync = _ready_snap(dry=False, authority=None, osd_age_s=5.0, osd=air)
    assert VideoWindow.land_actions_ready(resync) and not VideoWindow.flight_actions_ready(resync)
    assert VideoWindow.land_actions_ready(_ready_snap(dry=False, osd=None, awaiting_neutral=True))
    assert VideoWindow.land_actions_ready(_ready_snap(dry=True, osd=air))
    assert not VideoWindow.land_actions_ready(_ready_snap(dry=True))  # SEGURO en tierra
    assert not VideoWindow.land_actions_ready(_ready_snap(dry=True, osd=None))  # sin OSD positivo
    assert not VideoWindow.land_actions_ready(SessionSnapshot(stage="engaging", dry=False))
    assert not VideoWindow.land_actions_ready(None)


def test_safe_mode_in_flight_and_gated_landing_warnings_say_what_to_do():
    from ally_neo.display import warning_message

    snap = _warn_snap(dry=True)
    assert warning_message(snap, 12)[0] == "SEGURO ACTIVO CON MOTORES EN MARCHA — pulsa ATERRIZAR"
    snap.dry, snap.landing_active, snap.awaiting_neutral = False, True, True
    assert "centra sticks 0,25 s" in warning_message(snap, 12)[0]


class _FakeKernel32:
    """CreateMutexW con nombre: la segunda creación devuelve un handle y ERROR_ALREADY_EXISTS (183)."""

    def __init__(self):
        self.names: dict[str, int] = {}
        self.err = 0

    def CreateMutexW(self, _security, _owner, name):
        self.err = 183 if name in self.names else 0
        return self.names.setdefault(name, len(self.names) + 1)


def test_second_instance_is_refused_by_the_named_mutex():
    from ally_neo import __main__ as app

    k32 = _FakeKernel32()
    assert app.acquire_single_instance(k32, lambda: k32.err)
    assert not app.acquire_single_instance(k32, lambda: k32.err)
    assert list(k32.names) == ["Local\\ally-neo"]


def test_second_instance_exits_with_3_before_touching_the_wifi_profiles(monkeypatch):
    import logging

    from ally_neo import __main__ as app

    alerts: list[str] = []
    restored: list[int] = []
    monkeypatch.setattr(app.sys, "platform", "win32")
    monkeypatch.setattr(app, "_setup_logger", lambda _buf=None: logging.getLogger("test-a10"))
    monkeypatch.setattr(app, "acquire_single_instance", lambda: False)
    monkeypatch.setattr(app, "_alert", lambda _title, text: alerts.append(text))
    monkeypatch.setattr(app, "restore_orphaned_profiles", lambda *_a: restored.append(1) or [])
    assert app.main([]) == 3
    assert restored == [] and "Administrador de tareas" in alerts[0]


def test_mutex_of_an_elevated_cometa_still_refuses_the_second_instance():
    from ally_neo import __main__ as app

    no_handle = SimpleNamespace(CreateMutexW=lambda *_a: None)
    assert not app.acquire_single_instance(no_handle, lambda: 5)  # ERROR_ACCESS_DENIED
    assert app.acquire_single_instance(no_handle, lambda: 0)  # otro fallo de la API: arranca


# --- B1: el selftest del exe exige leer «granted» de la baliza real ------------------------------


def test_selftest_beacon_is_the_anonymized_fixture_and_reads_granted(capsys):
    import logging

    from ally_neo import __main__ as app

    fixture = Path(__file__).parent / "fixtures" / "beacon_0x51_13.hex"
    assert app.SELFTEST_BEACON == bytes.fromhex(fixture.read_text().strip())
    assert app._selftest(logging.getLogger("test-b1")) == 0
    assert "baliza granted" in capsys.readouterr().out


def test_selftest_reports_the_bundled_fonts(capsys):
    import logging

    from ally_neo import __main__ as app

    assert app._selftest(logging.getLogger("test-fonts")) == 0
    assert "fuentes: Geist" in capsys.readouterr().out


def test_selftest_reports_the_fallback_when_geist_is_missing(monkeypatch, capsys):
    import logging

    from ally_neo import __main__ as app
    from ally_neo import ui_fonts

    monkeypatch.setattr(ui_fonts, "font_files", lambda: [])
    assert app._selftest(logging.getLogger("test-fonts")) == 0
    assert "fuentes: respaldo" in capsys.readouterr().out


def test_selftest_fails_when_the_beacon_parser_breaks(monkeypatch, capsys):
    import logging

    from ally_neo import __main__ as app
    from ally_neo import flight

    monkeypatch.setattr(flight, "authority_state", lambda _datagram: None)
    assert app._selftest(logging.getLogger("test-b1")) == 1
    assert "baliza" in capsys.readouterr().out


# --- A11: guía fría tras volar, ARMADO y avisos de Steam ----------------------------------------


def test_cold_guide_never_shows_after_the_drone_flew_this_session():
    from ally_neo.loop import SessionSnapshot

    assert not VideoWindow.cold_recovery_required(
        SessionSnapshot(stage="live", session_age_s=30.0, flew_this_session=True)
    )


def _after_flight_win(calls: list):
    from ally_neo.loop import SessionSnapshot

    win = SimpleNamespace(
        _snap=SessionSnapshot(stage="live", flew_this_session=True, osd=None),  # resync en vuelo
        ui_log=lambda *_args: None,
        toast=lambda msg, *_args: calls.append(("toast", msg)),
        confirm=lambda title, *_args, **_kw: calls.append(("confirm", title)),
        connect_ble=lambda: calls.append(("connect", "")),
        _on_disconnect=lambda: calls.append(("disconnect", "")),
    )
    win._flying = lambda: VideoWindow._flying(win)
    win._maybe_flying = lambda: VideoWindow._maybe_flying(win)
    return win


def test_repair_after_flight_without_telemetry_asks_first(monkeypatch):
    from ally_neo import display

    calls: list = []
    monkeypatch.setattr(display, "forget_ble_identity", lambda: calls.append(("forget", "")))
    VideoWindow.repair_ble(_after_flight_win(calls))
    assert [kind for kind, _ in calls] == ["confirm"]


def test_disconnect_after_flight_without_telemetry_asks_first():
    calls: list = []
    VideoWindow.disconnect(_after_flight_win(calls))
    assert calls == [("confirm", "¿DESCONECTAR EN VUELO?")]


def test_armed_button_is_amber_only_with_a_link_and_its_label_fits():
    look = VideoWindow.safe_button_look
    seguro = {"text": "SEGURO", "sub": "toca para armar", "selected": True, "kind": "normal"}
    assert look(True, True) == seguro
    assert look(False, True)["kind"] == "warn" and look(False, True)["sub"] == "mandos activos"
    assert look(False, False)["kind"] == "normal"


def test_disconnect_in_flight_does_not_promise_a_descent():
    bodies: list[str] = []
    win = _after_flight_win([])
    win.confirm = lambda _title, body, *_a, **_kw: bodies.append(body)
    VideoWindow.disconnect(win)
    assert "descender" not in bodies[0] and "sin verificar" in bodies[0]


def test_securing_in_flight_says_a_landing_in_progress_continues():
    bodies: list[str] = []
    win = SimpleNamespace(
        dry_state=lambda: False,
        _flying=lambda: True,
        confirm=lambda _title, body, *_a, **_kw: bodies.append(body),
        set_dry=lambda _value: None,
    )
    VideoWindow.request_dry(win)
    assert "continúa" in bodies[0] and "se cancela" not in bodies[0]


@pytest.mark.parametrize(("menu_visible", "tab", "toasts"), [(True, "mando", 0), (False, "mando", 1)])
def test_steam_warning_is_not_toasted_over_the_mando_menu(menu_visible, tab, toasts):
    shown: list = []
    win = SimpleNamespace(
        _pad_next=0.0,
        _gamepad=None,
        _pad=None,
        _pad_seen=False,
        _pad_buttons=0,
        _pad_hogs=["Steam"],
        _pad_hogs_shown=[],
        _menu_visible=menu_visible,
        menu=SimpleNamespace(current=tab, refresh_pad=lambda *_args: None),
        toast=lambda *args: shown.append(args),
        ui_log=lambda *_args: None,
    )
    VideoWindow._poll_gamepad(win, 1.0, None)
    assert len(shown) == toasts and win._pad_hogs_shown == ["Steam"]


def test_buttons_held_when_the_pad_reappears_do_not_fire_photo_or_rec():
    """M5: A (foto) y X (REC) ya pulsados al volver el mando, o en otra ranura, no son un flanco."""
    from ally_neo.sticks import XINPUT_A, XINPUT_X, GamepadReading

    fired: list[str] = []
    reading = [None]
    win = SimpleNamespace(
        _pad_next=0.0,
        _gamepad=SimpleNamespace(read_full=lambda: reading[0]),
        _pad=None,
        _pad_seen=True,
        _pad_slot=0,
        _pad_buttons=0,
        _pad_hogs=[],
        _pad_hogs_shown=[],
        _menu_visible=False,
        take_photo=lambda _src: fired.append("foto"),
        toggle_record=lambda _src: fired.append("rec"),
        ui_log=lambda *_args: None,
    )

    def poll(t: float, buttons: int | None, slot: int = 0) -> None:
        reading[0] = None if buttons is None else GamepadReading(0, 0, 0, 0, buttons=buttons, slot=slot)
        VideoWindow._poll_gamepad(win, t, None)

    poll(1.0, None)  # se va el mando…
    poll(2.0, XINPUT_A | XINPUT_X)  # …y vuelve con A y X pulsados
    poll(3.0, 0)
    poll(4.0, XINPUT_A | XINPUT_X, slot=1)  # otro mando, en otra ranura, también pulsados
    assert fired == []
    poll(5.0, 0, slot=1)
    poll(6.0, XINPUT_A, slot=1)  # un flanco de verdad sí dispara
    assert fired == ["foto"]


def test_neutral_gate_warning_names_the_culprit_and_the_action():
    from ally_neo.display import warning_message

    snap = _warn_snap(awaiting_neutral=True, neutral_culprit="suelta B")
    assert warning_message(snap, 12)[0] == "SUELTA B — 0,25 s en neutro para activar los controles"


def test_tk_callback_errors_go_to_the_log(caplog):
    """Con el .exe sin consola, un fallo en un botón o en un after() solo se ve en ally-neo.log."""
    import logging
    import sys

    from ally_neo.display import report_tk_error

    try:
        raise ValueError("boom")
    except ValueError:
        with caplog.at_level(logging.ERROR, logger="ally_neo.ui"):
            report_tk_error(*sys.exc_info())
    (rec,) = caplog.records
    assert rec.levelno >= logging.ERROR and rec.exc_info[1].args == ("boom",)


# --- Detección de fauna: HUD y mando ---------------------------------------------------------


def test_video_rect_fits_or_fills_and_centres():
    from ally_neo.display import video_rect

    assert video_rect(1920, 1080, 1280, 800, False) == pytest.approx((2 / 3, 0.0, 40.0))
    s, ox, oy = video_rect(1920, 1080, 1280, 800, True)  # recorta los lados
    assert s == pytest.approx(800 / 1080) and oy == 0.0 and ox == pytest.approx(1280 / 2 - 1920 * s / 2)
    assert video_rect(0, 0, 1280, 800, False) is None


def test_boxes_map_from_frame_pixels_to_the_canvas():
    from ally_neo.display import boxes_to_canvas

    out = boxes_to_canvas([(960.0, 540.0, 1920.0, 1080.0, 0.8)], 1920, 1080, 1280, 800, False)
    assert out == [pytest.approx((640.0, 400.0, 1280.0, 760.0, 0.8))]
    assert boxes_to_canvas([(0, 0, 1, 1, 0.5)], 0, 0, 1280, 800, False) == []


def test_detections_are_held_half_a_second_then_dropped():
    from ally_neo.display import hold_detections

    a = [(0.0, 0.0, 10.0, 10.0, 0.9)]
    state, shown = hold_detections(([], 0.0), a, 10.0, 10.1)
    assert shown == a
    state, shown = hold_detections(state, [], 10.1, 10.4)  # un ciclo sin cajas no parpadea
    assert shown == a
    state, shown = hold_detections(state, [], 10.6, 10.6)  # ya pasó el medio segundo
    assert shown == []
    b = [(1.0, 1.0, 5.0, 5.0, 0.7)]
    assert hold_detections(state, b, 11.0, 11.0)[1] == b


def test_f6_toggles_detection_through_update_setting():
    seen = []
    win = SimpleNamespace(settings={"detect": False}, update_setting=lambda k, v: seen.append((k, v)))
    VideoWindow.toggle_detection(win)
    win.settings["detect"] = True
    VideoWindow.toggle_detection(win)
    assert seen == [("detect", True), ("detect", False)]


def test_shortcuts_list_f6():
    from ally_neo.ui_menu import SHORTCUTS

    assert "F6" in SHORTCUTS
    assert "YOLO" in SHORTCUTS and "fauna" not in SHORTCUTS.lower()  # la función se llama YOLO en pantalla


def test_detection_boxes_show_then_hide_on_a_real_canvas():
    """Tres cajas, luego una, luego ninguna (menú abierto): solo se ven las vigentes."""
    import time
    import tkinter as tk

    try:
        root = tk.Tk()
    except tk.TclError:
        pytest.skip("sin display")
    try:
        c = tk.Canvas(root, width=1280, height=720)
        boxes = [(100.0 * i, 100.0, 100.0 * i + 50, 150.0, 0.9) for i in range(1, 4)]
        det = SimpleNamespace(
            latest=lambda: (list(boxes), time.monotonic(), 12.0),
            frame_wh=(1280, 720),
            unavailable_reason=lambda: "",
        )
        win = SimpleNamespace(
            canvas=c,
            detection=det,
            settings={"detect": True, "video_fill": False},
            _canvas_wh=(1280, 720),
            _det_held=([], 0.0),
            _det_items=[],
            _det_shown=0,
            _det_chip=None,
            _det_unavail=None,
        )

        def visible():
            return sum(c.itemcget(box, "state") != "hidden" for box, _bg, _lbl in win._det_items)

        VideoWindow._draw_detections(win, True, time.monotonic())
        assert visible() == 3
        del boxes[1:]
        VideoWindow._draw_detections(win, True, time.monotonic())
        assert visible() == 1 and len(win._det_items) == 3, "los items se reutilizan, no se crean de nuevo"

        # `confirmed` atómico: la primera caja confirmada va ámbar; la otra, blanca.
        from ally_neo.detect import DetectionResult
        from ally_neo.ui_theme import AMB, TXT

        boxes.extend([(100.0, 100.0, 150.0, 150.0, 0.9), (300.0, 100.0, 350.0, 150.0, 0.9)])
        now = time.monotonic()
        win.detection = SimpleNamespace(
            latest=lambda: (list(boxes), now, 12.0),
            frame_wh=(1280, 720),
            unavailable_reason=lambda: "",
            latest_result=lambda: DetectionResult(9, list(boxes), frozenset({0}), now, 12.0, b"", 1280, 720),
        )
        win._det_held = ([], 0.0)
        VideoWindow._draw_detections(win, True, time.monotonic())
        assert c.itemcget(win._det_items[0][0], "outline") == AMB
        assert c.itemcget(win._det_items[1][0], "outline") == TXT

        VideoWindow._draw_detections(win, False, time.monotonic())
        assert visible() == 0
    finally:
        root.destroy()


# --- A13: ATERRIZAR YA con F exige mantener 1 s ------------------------------------------


def _f_holder():
    import threading
    from types import SimpleNamespace

    fake = SimpleNamespace(
        _action_keys=set(),
        _held_keys=set(),
        _f_hold_t0=0.0,
        _f_fired=False,
        _f_hold_job=None,
        _f_jobs=[],
        _f_calls=[],
        _f_toasts=[],
    )
    fake._lock = threading.Lock()
    fake.after = lambda ms, fn: fake._f_jobs.append(fn) or len(fake._f_jobs)
    fake.after_cancel = lambda job: None
    fake.force_land = lambda source="": fake._f_calls.append(source)
    fake.toast = lambda text, color=None: fake._f_toasts.append(text)
    for name in ("_f_hold_start", "_f_hold_tick", "_f_hold_cancel", "_f_hold_progress"):
        setattr(fake, name, getattr(VideoWindow, name).__get__(fake))
    return fake


def _f_press(fake) -> None:
    from types import SimpleNamespace

    VideoWindow._on_key_press(fake, SimpleNamespace(keysym="f", widget=None))


def _f_release(fake) -> None:
    from types import SimpleNamespace

    VideoWindow._on_key_release(fake, SimpleNamespace(keysym="f"))


def test_f_key_hold_one_second_fires_once():
    fake = _f_holder()
    _f_press(fake)
    t0 = fake._f_hold_t0
    VideoWindow._f_hold_tick(fake, now=t0 + 1.0)
    assert fake._f_calls == ["tecla F"]
    VideoWindow._f_hold_tick(fake, now=t0 + 3.0)
    assert fake._f_calls == ["tecla F"]
    _f_release(fake)
    assert fake._f_toasts == []


def test_f_key_released_at_0_9_s_cancels_with_toast():
    fake = _f_holder()
    _f_press(fake)
    t0 = fake._f_hold_t0
    VideoWindow._f_hold_tick(fake, now=t0 + 0.9)
    assert fake._f_calls == []
    _f_release(fake)
    assert fake._f_toasts == ["Mantén F 1 s para aterrizar ya"]


def test_f_autorepeat_does_not_restart_the_hold():
    fake = _f_holder()
    _f_press(fake)
    t0 = fake._f_hold_t0
    VideoWindow._f_hold_tick(fake, now=t0 + 0.6)
    _f_press(fake)  # autorepeat de Windows
    assert fake._f_hold_t0 == t0
    VideoWindow._f_hold_tick(fake, now=t0 + 1.0)
    assert fake._f_calls == ["tecla F"]


def test_f_focus_out_does_not_refire_while_the_key_is_still_down():
    fake = _f_holder()
    _f_press(fake)
    t0 = fake._f_hold_t0
    VideoWindow._f_hold_tick(fake, now=t0 + 1.0)
    assert fake._f_calls == ["tecla F"]
    VideoWindow._on_focus_out(fake, None)
    assert fake._f_toasts == []
    _f_press(fake)  # el autorepeat llega después del FocusOut
    assert fake._f_hold_t0 == 0.0
    VideoWindow._f_hold_tick(fake, now=t0 + 2.0)
    assert fake._f_calls == ["tecla F"]
    _f_release(fake)


def test_force_hold_progress_takes_the_max_of_touch_f_and_back():
    import time as _time
    from types import SimpleNamespace

    fake = _f_holder()
    fake._btn_force = SimpleNamespace(progress=lambda: 0.2)
    fake._snap = SimpleNamespace(back_hold=0.5)
    assert VideoWindow.force_hold_progress(fake) == 0.5
    fake._f_hold_t0 = _time.monotonic() - 0.8
    assert VideoWindow.force_hold_progress(fake) > 0.75
    fake._f_hold_t0 = 0.0
    fake._snap = SimpleNamespace(back_hold=0.0)
    assert VideoWindow.force_hold_progress(fake) == 0.2


def test_dpad_moves_the_ui_without_a_drone_session_and_not_twice_with_one():
    """Sin sesión nadie leía la cruceta: el menú no se podía recorrer con el mando antes de conectar."""
    from ally_neo.sticks import XINPUT_DPAD_DOWN, XINPUT_DPAD_UP, GamepadReading

    moves: list[str] = []
    reading = [None]
    win = SimpleNamespace(
        _pad_next=0.0,
        _gamepad=SimpleNamespace(read_full=lambda: reading[0]),
        _pad=None,
        _pad_seen=True,
        _pad_slot=0,
        _pad_buttons=0,
        _pad_hogs=[],
        _pad_hogs_shown=[],
        _menu_visible=False,
        _dispatch_dpad=moves.append,
        ui_log=lambda *_args: None,
    )

    def poll(t: float, buttons: int, snap=None) -> None:
        reading[0] = GamepadReading(0, 0, 0, 0, buttons=buttons, slot=0)
        VideoWindow._poll_gamepad(win, t, snap)

    poll(1.0, XINPUT_DPAD_DOWN)
    poll(2.0, XINPUT_DPAD_DOWN)  # sigue pulsada: no repite
    poll(3.0, 0)
    poll(4.0, XINPUT_DPAD_UP)
    assert moves == ["down", "up"]
    live = SimpleNamespace(stage="live", dry=True)
    poll(5.0, 0, live)
    poll(6.0, XINPUT_DPAD_DOWN, live)  # con sesión la cruceta llega por la cola de la sesión
    assert moves == ["down", "up"]


def test_diagnostics_text_describes_the_gamepad_slot_rivals_and_hid_reader():
    """«Mando: conectado» no bastaba para diagnosticar unos sticks que no responden."""
    from ally_neo.sticks import GamepadReading

    win = SimpleNamespace(
        config_dir_path=lambda: Path("cfg"),
        _snapshot_provider=None,
        settings={},
        _banner_stage="idle",
        _banner_text="",
        _pad=GamepadReading(0, 0, 0, 0, slot=1),
        _pad_others=[0],
        _pad_hogs=["Steam"],
        _legion_hid=SimpleNamespace(status=lambda: "leyendo"),
        fps=0.0,
        _frames_total=0,
        _video_res=(0, 0),
        log_buffer=None,
    )
    text = VideoWindow._diagnostics_text(win)
    assert "mando: conectado (ranura XInput 1)" in text
    assert "otras ranuras: 0" in text and "lo retiene: Steam" in text and "HID Legion: leyendo" in text
