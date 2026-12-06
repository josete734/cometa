"""Modo demo: muestra el HUD completo con una sesión simulada, sin dron ni Wi-Fi.

Sirve para comprobar el empaquetado y el aspecto de la interfaz sin tener el Neo
delante: `ally-neo.exe --demo`. No abre UDP ni toca la Wi-Fi.
"""

from __future__ import annotations

import os
import time

import numpy as np

from .logbuf import LogBuffer
from .loop import SessionSnapshot


def demo_snapshot() -> SessionSnapshot:
    return SessionSnapshot(
        stage="live",
        method="ble",
        status_text="Vídeo HEVC activo",
        serial_hex="1581f7f8248001234567",
        authority="granted",
        osd={
            "height_m": 12.4,
            "sats": 14,
            "motor_on": True,
            "start_fail_reason": 0,
            "start_fail_text": "OK",
            "flyc_state": 1,
            "flyc_state_name": "Atti",
            "pitch": -4.0,
            "roll": 9.0,
            "yaw": 275.0,
            "vgx": 2.2,
            "vgy": -1.4,
            "vgz": -0.3,  # NED: subiendo 0,3 m/s
            "lat": 40.4168,
            "lon": -3.7038,
        },
        batt={"soc": 62, "voltage_mv": 7650, "cells": 2},
        gimbal={"pitch": -18.0},
        home={"lat": 40.4172, "lon": -3.7040, "homepoint_set": True},
        video_synced=True,
        video_packets=1200,
        video_kept=300,
        video_decoded=298,
        pad_connected=True,
        gain=0.60,
        last_sticks=(1100, 1024, 1150, 950),
        speed_ms=2.6,
        vspeed_ms=0.3,
        dist_home_m=48.0,
        heading_deg=275.0,
        flight_time_s=83.0,
        link_age_s=0.012,
        session_age_s=83.0,
        osd_age_s=0.012,
        tx_packets=900,
        rx_packets=1500,
        recording=True,
    )


def _gradient_frame(w: int, h: int) -> bytes:
    yy, xx = np.mgrid[0:h, 0:w]
    frame = np.zeros((h, w, 3), dtype=np.uint8)
    frame[:, :, 0] = (xx * 255 // w).astype(np.uint8)
    frame[:, :, 1] = (yy * 255 // h).astype(np.uint8)
    frame[:, :, 2] = 90
    return frame.tobytes()


def run_demo(log_buffer: LogBuffer) -> int:
    """Abre la ventana con el HUD simulado hasta que el usuario la cierra."""
    from .detect import DetectionService, FakeDetector
    from .display import VideoWindow
    from .settings import load_settings
    from .sticks import AllySticks

    snap = demo_snapshot()
    raw = _gradient_frame(1920, 1080)
    win = VideoWindow(
        log_buffer=log_buffer,
        snapshot_provider=lambda: snap,
        on_takeoff=lambda: None,
        on_land=lambda: None,
        on_force_land=lambda: None,
        on_keyframe=lambda: None,
        on_toggle_dry=lambda _d: None,
        on_toggle_sport=lambda: None,
        on_toggle_record=lambda _on: None,
        on_set_gain=lambda _g: None,
        on_close=lambda: None,
        on_disconnect=lambda: None,
        on_connect_ble=lambda: None,
        on_connect_wifi=lambda _s, _p: None,
        on_connect_udp=lambda: None,
        initial_settings=load_settings(),
        gamepad=AllySticks(),  # la prueba de mandos funciona también en la demo
    )
    win.set_banner("demo", "DEMO: sesión simulada (sin dron)")
    win.detection = DetectionService(lambda: (b"", 1920, 1080), FakeDetector())
    win.detection.apply(win.settings)
    t0 = time.monotonic()

    # Mismo camino que el vídeo real: el decoder entrega ya escalado a lo que pide
    # la ventana, así el medidor de render de la demo es representativo.
    frames: dict = {}

    def pump() -> None:
        target = win.video_size_for(1920, 1080)
        key = target[:2] if target else (1920, 1080)
        if key not in frames:
            frames.clear()  # solo el tamaño actual: al arrastrar el borde se acumulaban varios MB por paso
            frames[key] = raw if key == (1920, 1080) else _gradient_frame(*key)
        win.push_frame(frames[key], *key)
        if not win._closed:
            win.root.after(33, pump)

    win.root.after(200, pump)
    # Para capturas/pruebas automáticas: ALLY_NEO_DEMO_CLOSE=segundos.
    auto_close = os.environ.get("ALLY_NEO_DEMO_CLOSE", "")
    if auto_close:
        win.root.after(int(float(auto_close) * 1000), win._handle_close)
    win.run()
    win.detection.stop()
    _ = t0
    return 0


if __name__ == "__main__":
    raise SystemExit(run_demo(LogBuffer()))
