"""Unit tests for the ALLY-POD v1 <-> ALLY-BASE v1 binary TLV sensor link."""

from ally_neo.sensor_link import (
    STATUS_DOWN_OK,
    STATUS_FRONT_OK,
    BatterySample,
    GatewayStreamDecoder,
    SensorStore,
    TofSample,
    crc16_ccitt,
    decode_pod_packet,
    encode_gateway_frame,
    encode_pod_packet,
)


def test_crc16_ccitt_standard_vector() -> None:
    assert crc16_ccitt(b"123456789") == 0x29B1


def test_pod_packet_roundtrip_dual_tof_battery_and_unknown_tlv() -> None:
    raw = encode_pod_packet(
        seq=42,
        t_pod_us=12_345_678,
        tof_front=TofSample(dist_mm=4320, strength=1850, temp_c=31.5),
        tof_down=TofSample(dist_mm=1850, strength=2100, temp_c=30.0),
        battery=BatterySample(vbat_mv=3940, soc_pct=78),
        status_flags=STATUS_FRONT_OK | STATUS_DOWN_OK,
        extra_tlvs=((0x20, b"\xDE\xAD"),),
    )
    pkt = decode_pod_packet(raw)
    assert pkt.seq == 42
    assert pkt.t_pod_us == 12_345_678
    assert pkt.tof_front is not None and pkt.tof_front.dist_mm == 4320 and pkt.tof_front.dist_m == 4.32
    assert pkt.tof_down is not None and pkt.tof_down.dist_mm == 1850 and pkt.tof_down.temp_c == 30.0
    assert pkt.battery is not None
    assert pkt.battery.vbat_mv == 3940 and pkt.battery.soc_pct == 78 and pkt.battery.voltage_v == 3.94
    assert pkt.status_flags == (STATUS_FRONT_OK | STATUS_DOWN_OK)
    assert pkt.unknown_tlvs == ((0x20, b"\xDE\xAD"),)


def test_pod_out_of_range_maps_to_none() -> None:
    raw = encode_pod_packet(
        seq=1,
        t_pod_us=100,
        tof_front=TofSample(dist_mm=None, strength=12, temp_c=25.0),
        tof_down=TofSample(dist_mm=900, strength=1400, temp_c=26.5),
        status_flags=STATUS_DOWN_OK,
    )
    pkt = decode_pod_packet(raw)
    assert pkt.tof_front is not None and pkt.tof_front.dist_mm is None and pkt.tof_front.dist_m is None
    assert pkt.tof_down is not None and pkt.tof_down.dist_mm == 900


def test_gateway_stream_decoder_recovers_from_noise_split_and_bad_crc() -> None:
    pod1 = encode_pod_packet(
        seq=10,
        t_pod_us=1000,
        tof_front=TofSample(dist_mm=3100, strength=1500, temp_c=28.0),
        tof_down=TofSample(dist_mm=1200, strength=1700, temp_c=27.5),
        status_flags=STATUS_FRONT_OK | STATUS_DOWN_OK,
    )
    pod2 = encode_pod_packet(
        seq=11,
        t_pod_us=51000,
        tof_front=TofSample(dist_mm=3050, strength=1520, temp_c=28.0),
        tof_down=TofSample(dist_mm=1180, strength=1710, temp_c=27.5),
        status_flags=STATUS_FRONT_OK | STATUS_DOWN_OK,
    )
    f1 = encode_gateway_frame(pod1, rssi_dbm=-68, t_gw_ms=5000, gateway_id=1)
    bad = bytearray(encode_gateway_frame(pod1, rssi_dbm=-70, t_gw_ms=5020, gateway_id=1))
    bad[-1] ^= 0xFF  # corrupt CRC
    f2 = encode_gateway_frame(pod2, rssi_dbm=-72, t_gw_ms=5050, gateway_id=2)

    stream = b"\x00\xFFgarbage" + f1 + bytes(bad) + f2
    dec = GatewayStreamDecoder()
    frames = []
    # Feed byte-by-byte / small chunks to verify incremental assembly
    for i in range(0, len(stream), 7):
        frames.extend(dec.feed(stream[i : i + 7], now=100.0))

    assert len(frames) == 2
    assert dec.frames_ok == 2
    assert dec.frames_bad_crc == 1
    assert frames[0].rssi_dbm == -68 and frames[0].pod.seq == 10
    assert frames[1].rssi_dbm == -72 and frames[1].gateway_id == 2 and frames[1].pod.seq == 11


def test_sensor_store_staleness() -> None:
    store = SensorStore(stale_after_s=1.0)
    pod = encode_pod_packet(
        seq=1,
        t_pod_us=0,
        tof_front=TofSample(2500, 1200, 25.0),
        status_flags=STATUS_FRONT_OK,
    )
    dec = GatewayStreamDecoder()
    frame = dec.feed(encode_gateway_frame(pod, rssi_dbm=-60, t_gw_ms=10), now=50.0)[0]
    store.update(frame)
    assert store.latest(now=50.5) is frame
    assert store.latest(now=51.5) is None
