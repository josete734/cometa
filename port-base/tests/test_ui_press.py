"""Pulsa todos los botones, interruptores y selectores de la pantalla y del menú (Tk real)."""

from __future__ import annotations

import dataclasses
import os
import subprocess
import sys
import tempfile
import tkinter as tk
import traceback

import pytest

from ally_neo.demo import demo_snapshot
from ally_neo.logbuf import LogBuffer
from ally_neo.ui_theme import Segmented, Stepper, Switch, TouchButton

NO_DISPLAY = 77

TABS = ("conexion", "vuelo", "mando", "seguridad", "camara", "registro", "sistema")


def _walk(w):
    for ch in w.winfo_children():
        yield ch
        yield from _walk(ch)


@pytest.mark.parametrize("flying", [False, True])
def test_every_control_presses_without_errors(flying):
    # Un proceso por ventana: Tk en macOS no aguanta varias instancias en el mismo proceso.
    r = subprocess.run(
        [sys.executable, __file__, "flying" if flying else "ground"],
        capture_output=True,
        text=True,
        timeout=120,
        check=False,
    )
    if r.returncode == NO_DISPLAY:
        pytest.skip("sin pantalla para Tk")
    assert r.returncode == 0, r.stdout[-3000:] + r.stderr[-3000:]


def _press_everything(flying: bool) -> None:
    os.environ["ALLY_NEO_HOME"] = tempfile.mkdtemp(prefix="cometa-press-")
    import ally_neo.replay as replay
    from ally_neo.display import VideoWindow

    calls: list[str] = []
    replay.open_replay = lambda parent: calls.append("replay")
    snap = demo_snapshot()
    snap = dataclasses.replace(snap, osd={**snap.osd, "motor_on": flying})
    cb = {
        n: (lambda *_a, n=n: calls.append(n))
        for n in (
            "takeoff land force_land keyframe toggle_dry toggle_sport toggle_record go_home gimbal_abs "
            "toggle_csv settings_changed media_download disconnect connect_ble connect_wifi connect_udp close"
        ).split()
    }
    # Pantalla de diseño (la Legion, 1280x800) aunque la real sea menor (el runner de Windows trae
    # 1024x768 y REGISTRO pierde ▼ FINAL): ventana normal de ese tamaño y pantalla completa solo como estado.
    VideoWindow.set_fullscreen = lambda self, on: setattr(self, "_fullscreen", bool(on))
    try:
        win = VideoWindow(
            log_buffer=LogBuffer(), snapshot_provider=lambda: snap, **{f"on_{k}": v for k, v in cb.items()}
        )
    except tk.TclError:
        sys.exit(NO_DISPLAY)
    win.root.maxsize(1280, 800)
    win.root.geometry("1280x800+0+0")
    from ally_neo.display import report_tk_error

    assert win.root.report_callback_exception is report_tk_error  # sin consola, al log
    errors: list[str] = []
    win.root.report_callback_exception = lambda *exc: errors.append("".join(traceback.format_exception(*exc)))
    win._open_path = lambda p: calls.append("open")
    pressed = 0
    names: set[str] = set()

    def press(wid) -> None:
        nonlocal pressed
        if isinstance(wid, TouchButton):
            if "SALIR" in wid.text or not wid.winfo_ismapped():
                return
            names.add(wid.text)
            wid.command()
            if win._confirm_frame is not None:
                ok = [
                    b
                    for b in _walk(win._confirm_frame)
                    if isinstance(b, TouchButton) and b.text != "CANCELAR"
                ]
                ok[0].command()
        elif isinstance(wid, Switch):
            wid._toggle()
        elif isinstance(wid, Segmented):
            wid._pick(wid.value)
        elif isinstance(wid, Stepper):
            wid._bump(1)
            wid._bump(-1)
        else:
            return
        pressed += 1
        win.root.update()

    try:
        win.root.update()
        # Escena inicial real: sin esta, la demo conectada nunca pulsa la portada.
        win._snapshot_provider = lambda: None
        win._hud_next = 0.0
        win._refresh_ui()
        win.root.update()
        for wid in list(_walk(win._cp_sets["idle"])):
            press(wid)
        from ally_neo.loop import SessionSnapshot

        win._snapshot_provider = lambda: SessionSnapshot(stage="live", session_age_s=6.0)
        win._hud_next = 0.0
        win._refresh_ui()
        win.root.update()
        win.close_menu()  # AVANZADO dejó abierto CONEXIÓN; la tarjeta solo se ve sin panel
        win._hud_next = 0.0
        win._refresh_ui()
        win.root.update()
        assert win._cp_mode == "recovery"
        for wid in list(_walk(win._cp_sets["recovery"])):
            press(wid)
        win._snapshot_provider = lambda: snap
        win.close_menu()
        win.open_menu("mando")
        win._hud_next = 0.0
        win._pad_next = 0.0
        win._refresh_ui()
        effective = win.menu._pad_effective.cget("text")
        assert "SALIDA · roll 1100 · pitch 1024 · gas 1150 · yaw 950" in effective
        assert "NORMAL 60 %" in effective and "expo 20 %" in effective and "MODO 2" in effective
        assert "NEUTRO CORRECTO" in effective
        win._hud_next = 0.0
        win._refresh_ui()
        win.root.update()
        for wid in list(_walk(win.root)):
            press(wid)
        for tab in TABS:
            for wid in list(_walk(win.menu.pages[tab])):
                if win.menu.current != tab or not win._menu_visible:
                    win.open_menu(tab)
                    win.root.update()
                press(wid)
    finally:
        win._handle_close()
    assert not errors, errors[0]
    assert pressed > 90, pressed
    # Barras al pie de página: un Text o lista expandible no puede taparlas (pasó en REGISTRO).
    required = {
        "COPIAR",
        "GUARDAR",
        "LIMPIAR",
        "▼ FINAL",
        "SOLO UDP",
        "DESCONECTAR",
        "CARPETA DE VUELOS",
        "CONECTAR",
        "AVANZADO",
        "REINTENTAR BLUETOOTH",
    }
    assert required <= names, f"faltan: {sorted(required - names)}"
    assert "MEDIOS" not in names and "DESCARGAR MEDIOS" not in names
    assert {"takeoff", "land", "force_land", "go_home", "connect_ble", "connect_udp", "disconnect"} <= set(
        calls
    )


if __name__ == "__main__":
    _press_everything(sys.argv[1] == "flying")
