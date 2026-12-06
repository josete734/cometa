"""Pure telemetry helpers for the HUD (no Tk, no sockets): speed, distance, heading."""

from __future__ import annotations

import math
import re
import time
from pathlib import Path
from typing import TextIO

EARTH_RADIUS_M = 6_371_000.0


def haversine_m(lat1: float, lon1: float, lat2: float, lon2: float) -> float:
    """Great-circle distance in metres between two WGS84 points (degrees)."""
    p1, p2 = math.radians(lat1), math.radians(lat2)
    dp = p2 - p1
    dl = math.radians(lon2 - lon1)
    a = math.sin(dp / 2) ** 2 + math.cos(p1) * math.cos(p2) * math.sin(dl / 2) ** 2
    return 2 * EARTH_RADIUS_M * math.asin(min(1.0, math.sqrt(a)))


def horizontal_speed_ms(osd: dict | None) -> float | None:
    """Ground speed from OSD vgx/vgy (m/s)."""
    if not osd:
        return None
    vx, vy = osd.get("vgx"), osd.get("vgy")
    if vx is None or vy is None:
        return None
    return math.hypot(float(vx), float(vy))


def vertical_speed_ms(osd: dict | None) -> float | None:
    """Positiva al subir: el `vgz` del OSD es NED (hacia abajo; pcap 2026-12-05, AutoTakeoff)."""
    if not osd:
        return None
    vz = osd.get("vgz")
    return None if vz is None else -float(vz)


def distance_to_home_m(osd: dict | None, home: dict | None) -> float | None:
    """Distance to the recorded home point; None if either side is unusable."""
    if not osd or not home:
        return None
    lat, lon = osd.get("lat"), osd.get("lon")
    hlat, hlon = home.get("lat"), home.get("lon")
    if None in (lat, lon, hlat, hlon):
        return None
    if not (-90.0 <= lat <= 90.0 and -180.0 <= lon <= 180.0):
        return None
    if not (-90.0 <= hlat <= 90.0 and -180.0 <= hlon <= 180.0):
        return None
    if abs(lat) < 1e-6 and abs(lon) < 1e-6:
        return None  # sin fix
    return haversine_m(lat, lon, hlat, hlon)


def heading_deg(osd: dict | None) -> float | None:
    """Yaw normalised to 0..359.9 degrees."""
    if not osd:
        return None
    yaw = osd.get("yaw")
    if yaw is None:
        return None
    return float(yaw) % 360.0


def compass_label(deg: float | None) -> str:
    if deg is None:
        return "—"
    names = ("N", "NE", "E", "SE", "S", "SO", "O", "NO")
    return names[int((deg % 360.0) / 45.0 + 0.5) % 8]


# Nombre corto en español de cada estado del controlador (flight.FLYC_STATE), ≤ 13 letras.
MODE_ES = {
    "Manual": "MANUAL",
    "Atti": "ATTI",
    "Atti_CL": "ATTI CL",
    "Atti_Hover": "ATTI FIJO",
    "Hover": "ESTÁTICO",
    "GPS_Brake": "GPS FRENO",
    "GPS_Atti": "GPS",
    "GPS_CL": "GPS CL",
    "GPS_HomeLock": "GPS HOME",
    "GPS_HotPoint": "ÓRBITA",
    "AssistedTakeoff": "DESPEGANDO",
    "AutoTakeoff": "DESPEGANDO",
    "AutoLanding": "ATERRIZANDO",
    "AttiLanding": "ATERRIZANDO",
    "NaviGo": "RUTA",
    "GoHome": "VOLVIENDO",
    "ClickGo": "IR A PUNTO",
    "Joystick": "JOYSTICK",
    "FPV": "FPV",
    "SPORT": "SPORT",
    "NOVICE": "PRINCIPIANTE",
    "FORCE_LANDING": "ATERR. FORZADO",
}


def mode_label(name: str, limit: int = 14) -> str:
    """Estado del controlador para el chip: 'GoHome' → 'VOLVIENDO'; uno desconocido se
    trocea ('GPS_NewMode' → 'GPS NEW MODE') y se corta por palabra si es largo."""
    if name in MODE_ES:
        return MODE_ES[name]
    label = re.sub(r"(?<=[a-z])(?=[A-Z])", " ", name).replace("_", " ").upper()
    if len(label) > limit:  # corta por palabra: 'ASSISTED TA…' no se lee
        label = label[:limit].rsplit(" ", 1)[0] + "…"
    return label


def fmt_clock(seconds: float | None) -> str:
    """mm:ss (or h:mm:ss) for flight time."""
    if seconds is None or seconds < 0:
        return "—"
    s = int(seconds)
    h, m, sec = s // 3600, (s % 3600) // 60, s % 60
    return f"{h}:{m:02d}:{sec:02d}" if h else f"{m:02d}:{sec:02d}"


def battery_state(soc: int | None) -> str:
    """'ok' | 'warn' | 'crit' for colour coding."""
    if soc is None:
        return "unknown"
    if soc <= 15:
        return "crit"
    if soc <= 30:
        return "warn"
    return "ok"


CSV_HEADER = (
    "ts,alt_m,vgx,vgy,vgz,pitch,roll,yaw,sats,motor_on,batt_soc,batt_mv,"
    "lat,lon,speed_ms,dist_home_m,link_age_ms,video_decoded,"
    "stick_roll,stick_pitch,stick_thr,stick_yaw,flyc_state,vs,batt_ma,gimbal_pitch,gohome_state\n"
)


class TelemetryCsv:
    """Escritor de telemetría a CSV (una fila por muestra, ~5 Hz)."""

    def __init__(self, path: str | Path):
        self.path = Path(path)
        self.path.parent.mkdir(parents=True, exist_ok=True)
        new = not self.path.exists() or self.path.stat().st_size == 0
        self._fh: TextIO = self.path.open("a", encoding="utf-8", newline="")
        if new:
            self._fh.write(CSV_HEADER)
            self._fh.flush()

    def write(self, snap) -> None:
        osd = snap.osd or {}
        batt = snap.batt or {}
        row = [
            f"{time.time():.3f}",
            _num(osd.get("height_m")),
            _num(osd.get("vgx")),
            _num(osd.get("vgy")),
            _num(osd.get("vgz")),
            _num(osd.get("pitch")),
            _num(osd.get("roll")),
            _num(osd.get("yaw")),
            _num(osd.get("sats")),
            int(bool(osd.get("motor_on"))),
            _num(batt.get("soc")),
            _num(batt.get("voltage_mv")),
            f"{osd.get('lat', '')}",
            f"{osd.get('lon', '')}",
            _num(snap.speed_ms),
            _num(snap.dist_home_m),
            _num(None if snap.link_age_s is None else snap.link_age_s * 1000.0),
            snap.video_decoded,
            # shortcut: canales enviados en el instante de la fila (CSV a ~5 Hz, sticks a 20 Hz), no el pico
            # entre filas; si hace falta para la ganancia (MAN-2), guardar el máximo desde la última fila.
            *snap.last_sticks,
            osd.get("flyc_state_name", ""),
            _num(snap.vspeed_ms),
            _num(batt.get("current_ma")),
            _num((snap.gimbal or {}).get("pitch")),
            _num(osd.get("gohome_state")),
        ]
        self._fh.write(",".join(str(v) for v in row) + "\n")
        self._fh.flush()

    def close(self) -> None:
        try:
            self._fh.close()
        except OSError:
            pass


def _num(value) -> object:
    return "" if value is None else value
