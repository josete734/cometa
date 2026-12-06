"""Persistencia de ajustes de mando/seguridad en ``~/.ally-neo/settings.json``."""

from __future__ import annotations

import json
import math
from pathlib import Path

DEFAULTS: dict = {
    "gain": 0.6,
    "expo": 0.2,
    "mode": 2,
    "invert_throttle": False,
    "invert_yaw": False,
    "invert_pitch": False,
    "invert_roll": False,
    "batt_land_soc": 12,
    "geofence_alt_m": 60.0,
    "geofence_dist_m": 60.0,
    "geofence_land": False,
    "fast_render": False,
    "deadzone": 0.08,
    "video_fill": False,
    "hud": True,
    "capture_link": False,
    "detect": False,  # detección de fauna en vivo (solo informativa), apagada por defecto
    "detect_conf": 0.25,
    "detect_sound": True,
    "detect_vibration": True,
    "settings_v": 2,  # 2: ganancia 60 % + expo 20 % por defecto (antes 35 % sin expo)
}


def _clamp(value, lo, hi, default):
    try:
        v = float(value)
    except (TypeError, ValueError):
        return default
    if not math.isfinite(v):
        return default  # NaN o infinito: min/max los convertirían en el tope (ganancia al 100 %)
    return max(lo, min(hi, v))


def _settings_file() -> Path:
    from .cred import config_dir

    return config_dir() / "settings.json"


def load_settings(path: Path | None = None) -> dict:
    target = path or _settings_file()
    data = dict(DEFAULTS)
    try:
        raw = json.loads(target.read_text(encoding="utf-8"))
        if not isinstance(raw, dict):
            return data
    except (OSError, ValueError, TypeError):
        return data
    data["gain"] = _clamp(raw.get("gain", data["gain"]), 0.1, 1.0, DEFAULTS["gain"])
    data["expo"] = _clamp(raw.get("expo", DEFAULTS["expo"]), 0.0, 0.6, DEFAULTS["expo"])
    # Ajustes de antes de la v2 con el perfil por defecto de entonces (35 %, sin expo): los sticks
    # iban "super lentos", así que suben al perfil nuevo. Uno elegido a mano se respeta.
    old = _clamp(raw.get("settings_v", 1), 1, 99, 1) < 2
    if old and abs(data["gain"] - 0.35) < 1e-6 and data["expo"] == 0.0:
        data["gain"], data["expo"] = DEFAULTS["gain"], DEFAULTS["expo"]
    try:
        data["mode"] = 1 if int(raw.get("mode", 2)) == 1 else 2
    except (TypeError, ValueError):
        data["mode"] = 2
    for key in (
        "invert_throttle",
        "invert_yaw",
        "invert_pitch",
        "invert_roll",
        "geofence_land",
        "fast_render",
        "video_fill",
        "hud",
        "capture_link",
        "detect",
        "detect_sound",
        "detect_vibration",
    ):
        data[key] = bool(raw.get(key, DEFAULTS[key]))
    data["batt_land_soc"] = int(_clamp(raw.get("batt_land_soc", 12), 5, 40, 12))
    data["geofence_alt_m"] = _clamp(raw.get("geofence_alt_m", 60.0), 10.0, 120.0, 60.0)
    data["geofence_dist_m"] = _clamp(raw.get("geofence_dist_m", 60.0), 10.0, 200.0, 60.0)
    data["detect_conf"] = _clamp(raw.get("detect_conf", 0.25), 0.05, 0.95, 0.25)
    data["deadzone"] = _clamp(raw.get("deadzone", 0.08), 0.03, 0.25, 0.08)
    return data


def save_settings(data: dict, path: Path | None = None) -> Path:
    target = path or _settings_file()
    merged = dict(DEFAULTS)
    merged.update({k: v for k, v in data.items() if k in DEFAULTS})
    target.parent.mkdir(parents=True, exist_ok=True)
    from .cred import atomic_write_text

    atomic_write_text(target, json.dumps(merged, indent=2) + "\n")
    return target


def settings_summary(data: dict) -> str:
    """Línea del registro de arranque: lo que explica cómo se ve y cómo responde, sin datos privados."""

    def yn(key: str) -> str:
        return "sí" if data.get(key) else "no"

    inverted = [n for n in ("throttle", "yaw", "pitch", "roll") if data.get(f"invert_{n}")]
    return (
        f"render rápido={yn('fast_render')} · vídeo a toda pantalla={yn('video_fill')} · HUD={yn('hud')} · "
        f"YOLO={yn('detect')} (umbral {float(data.get('detect_conf', 0.25)):.2f}) · "
        f"ganancia={round(float(data.get('gain', 0.6)) * 100)}% · "
        f"expo={round(float(data.get('expo', 0.0)) * 100)}% · "
        f"zona muerta={round(float(data.get('deadzone', 0.08)) * 100)}% · modo {data.get('mode', 2)} · "
        f"invertidos: {', '.join(inverted) or 'ninguno'}"
    )
