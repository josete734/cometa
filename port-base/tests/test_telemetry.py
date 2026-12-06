"""Tests de telemetry.py: distancia, velocidad, rumbo y formateo del HUD."""

from __future__ import annotations

import math

from ally_neo.flight import decode_osd
from ally_neo.telemetry import (
    battery_state,
    compass_label,
    distance_to_home_m,
    fmt_clock,
    haversine_m,
    heading_deg,
    horizontal_speed_ms,
    vertical_speed_ms,
)


def test_haversine_known_distance():
    # 1 grado de latitud ~ 111,2 km
    d = haversine_m(0.0, 0.0, 1.0, 0.0)
    assert 111_100 < d < 111_300
    assert haversine_m(40.0, -3.0, 40.0, -3.0) == 0.0


def test_speeds_from_osd():
    osd = {"vgx": 3.0, "vgy": 4.0, "vgz": -0.5}
    assert horizontal_speed_ms(osd) == 5.0
    assert vertical_speed_ms(osd) == 0.5  # vgz es NED (hacia abajo): -0,5 = subiendo
    assert horizontal_speed_ms(None) is None
    assert vertical_speed_ms({"vgx": 1.0}) is None


# OSD real del despegue (pcap 2026-12-05 12:25:16, t=42,0 s, AutoTakeoff): sube a +0,5 m/s
# (dh/dt) con vgz=-0,5. Lat/lon a cero.
_OSD_CLIMBING = bytes.fromhex(
    "00000000000000000000000000000000030000000000fbfffbff080006010b011c518000000000103a032000010f8a20"
    "6800000000090000000000000100000000000000000700000000b71858bb60a6c33b0000"
)


def test_vertical_speed_is_positive_while_climbing_on_the_real_takeoff():
    osd = decode_osd(_OSD_CLIMBING)
    assert osd["flyc_state_name"] == "AutoTakeoff" and osd["vgz"] == -0.5  # NED crudo
    assert vertical_speed_ms(osd) == 0.5


def test_distance_to_home_requires_valid_points():
    osd = {"lat": 40.4168, "lon": -3.7038}
    home = {"lat": 40.4178, "lon": -3.7038}
    d = distance_to_home_m(osd, home)
    assert d is not None and 100 < d < 120  # ~111 m por 0,001° de latitud
    assert distance_to_home_m(osd, None) is None
    assert distance_to_home_m({"lat": 0.0, "lon": 0.0}, home) is None
    assert distance_to_home_m({"lat": 999.0, "lon": 0.0}, home) is None


def test_heading_and_compass():
    assert heading_deg({"yaw": 0.0}) == 0.0
    assert heading_deg({"yaw": -90.0}) == 270.0
    assert heading_deg({"yaw": 450.0}) == 90.0
    assert heading_deg(None) is None
    assert compass_label(0.0) == "N"
    assert compass_label(45.0) == "NE"
    assert compass_label(90.0) == "E"
    assert compass_label(180.0) == "S"
    assert compass_label(270.0) == "O"
    assert compass_label(359.0) == "N"
    assert compass_label(None) == "—"


def test_fmt_clock_and_battery_state():
    assert fmt_clock(0) == "00:00"
    assert fmt_clock(65) == "01:05"
    assert fmt_clock(3725) == "1:02:05"
    assert fmt_clock(None) == "—"
    assert battery_state(80) == "ok"
    assert battery_state(25) == "warn"
    assert battery_state(10) == "crit"
    assert battery_state(None) == "unknown"


def test_haversine_symmetry_and_antipodes():
    a = haversine_m(41.0, 2.0, 41.5, 2.5)
    b = haversine_m(41.5, 2.5, 41.0, 2.0)
    assert math.isclose(a, b, rel_tol=1e-9)
    assert haversine_m(0.0, 0.0, 0.0, 180.0) > 20_000_000


if __name__ == "__main__":
    test_haversine_known_distance()
    test_speeds_from_osd()
    test_distance_to_home_requires_valid_points()
    test_heading_and_compass()
    test_fmt_clock_and_battery_state()
    test_haversine_symmetry_and_antipodes()
    print("telemetry tests OK")


def test_telemetry_csv_writes_header_and_row(tmp_path):
    from ally_neo.loop import SessionSnapshot
    from ally_neo.telemetry import CSV_HEADER, TelemetryCsv

    path = tmp_path / "telemetria.csv"
    writer = TelemetryCsv(path)
    snap = SessionSnapshot(
        osd={
            "height_m": 1.2, "vgx": 1.0, "vgy": 0.5, "vgz": -0.1,
            "pitch": 2.0, "roll": -1.0, "yaw": 90.0, "sats": 9,
            "motor_on": True, "lat": 40.0, "lon": -3.0,
        },
        batt={"soc": 80, "voltage_mv": 7600},
        speed_ms=1.1, dist_home_m=42.0, link_age_s=0.02, video_decoded=100,
    )
    writer.write(snap)
    writer.close()
    lines = path.read_text().splitlines()
    assert lines[0] == CSV_HEADER.strip()
    assert len(lines) == 2
    assert len(lines[1].split(",")) == len(CSV_HEADER.strip().split(","))
    assert "1.2" in lines[1] and "80" in lines[1] and "42.0" in lines[1]
    assert lines[1].split(",")[lines[0].split(",").index("video_decoded")] == "100"


def test_telemetry_csv_appends_sticks_mode_and_vertical_speed_at_the_end(tmp_path):
    import csv

    from ally_neo.loop import SessionSnapshot
    from ally_neo.telemetry import CSV_HEADER, TelemetryCsv

    new_cols = "stick_roll,stick_pitch,stick_thr,stick_yaw,flyc_state,vs,batt_ma,gimbal_pitch,gohome_state"
    assert CSV_HEADER.strip().endswith(",video_decoded," + new_cols)
    path = tmp_path / "t.csv"
    writer = TelemetryCsv(path)
    writer.write(
        SessionSnapshot(
            osd={"flyc_state_name": "AutoTakeoff", "gohome_state": 0, "vgz": -0.5},
            batt={"soc": 80, "current_ma": -4200},
            gimbal={"pitch": -18.0},
            last_sticks=(1024, 1030, 1684, 1000),
            vspeed_ms=0.5,
        )
    )
    writer.close()
    (row,) = csv.DictReader(path.open(encoding="utf-8"))
    got = [row[k] for k in new_cols.split(",")]
    assert got == ["1024", "1030", "1684", "1000", "AutoTakeoff", "0.5", "-4200", "-18.0", "0"]
    assert row["vgz"] == "-0.5"  # la columna cruda sigue en NED
