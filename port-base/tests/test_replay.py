"""Tests del parser de telemetría CSV del replay."""

from __future__ import annotations

from ally_neo.replay import load_csv
from ally_neo.telemetry import CSV_HEADER, TelemetryCsv


def test_load_csv_from_telemetry_writer(tmp_path):
    from ally_neo.loop import SessionSnapshot

    path = tmp_path / "vuelo.csv"
    writer = TelemetryCsv(path)
    writer.write(
        SessionSnapshot(
            osd={
                "height_m": 5.0,
                "vgx": 1.0,
                "vgy": 0.0,
                "vgz": 0.1,
                "pitch": 0.0,
                "roll": 0.0,
                "yaw": 90.0,
                "sats": 8,
                "motor_on": True,
                "lat": 40.0,
                "lon": -3.0,
            },
            batt={"soc": 77, "voltage_mv": 7600},
            speed_ms=1.0,
            dist_home_m=10.0,
            link_age_s=0.05,
            video_decoded=30,
        )
    )
    writer.close()
    data = load_csv(path)
    assert len(data["ts"]) == 1
    assert data["alt_m"] == [5.0]
    assert data["batt_soc"] == [77.0]
    assert data["link_age_ms"] == [50.0]


def test_load_csv_ignores_bad_rows_and_empty_file(tmp_path):
    path = tmp_path / "x.csv"
    path.write_text(
        CSV_HEADER + '"abc",1,2\n' + "1700000000.5,10,80,,,0,0,0,9,1,55,7500,40,-3,2,5,12,100\n",
        encoding="utf-8",
    )
    data = load_csv(path)
    assert len(data["ts"]) == 1
    assert data["alt_m"] == [10.0]
    assert data["batt_soc"] == [55.0]
    assert data["link_age_ms"] == [12.0]

    empty = tmp_path / "empty.csv"
    empty.write_text(CSV_HEADER, encoding="utf-8")
    assert load_csv(empty)["ts"] == []

    missing = tmp_path / "nope.csv"
    assert load_csv(missing)["ts"] == []
