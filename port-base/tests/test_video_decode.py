"""E2E tests: real HEVC (H.265) encode -> Neo 1 packetization -> PyAV decode + NeoSession loopback."""

from __future__ import annotations

import queue
import socket
import struct
import threading
import time
from fractions import Fraction

import av
import numpy as np
import pytest

from ally_neo.duml import DumlPacket, parse_frames
from ally_neo.flight import CH_MIN
from ally_neo.loop import NeoSession
from ally_neo.udp import T_CMD, T_STAT, T_SYN, T_VIDEO, parse_datagram, udp_header
from ally_neo.video import VIDEO_PAYLOAD_MAX, HevcDecoder, VideoStream, VideoWorker, to_rgb


def _generate_real_hevc_frames(width: int = 160, height: int = 120, count: int = 6) -> list[bytes]:
    """Encode synthetic frames into real Annex-B HEVC NAL bursts using PyAV."""
    enc = av.CodecContext.create("libx265", "w")
    enc.width = width
    enc.height = height
    enc.pix_fmt = "yuv420p"
    enc.time_base = Fraction(1, 30)
    enc.options = {"x265-params": "log-level=none:repeat-headers=1:keyint=3:bframes=0"}
    enc.open()

    encoded_chunks: list[bytes] = []
    for i in range(count):
        arr = np.zeros((height, width, 3), dtype=np.uint8)
        arr[:, :, 0] = (i * 40) % 255
        arr[:, :, 1] = 120
        arr[:, :, 2] = 200
        vf = av.VideoFrame.from_ndarray(arr, format="rgb24")
        encoded_chunks.extend(bytes(pkt) for pkt in enc.encode(vf))
    encoded_chunks.extend(bytes(pkt) for pkt in enc.encode(None))
    return encoded_chunks


def _packetize_neo_video(frame_num: int, es: bytes, seq_start: int) -> tuple[list[tuple[int, bytes]], int]:
    """Split Annex-B ES into Neo 1 type-0x02 bodies (2 MTU pkts per non-terminal part, short tail)."""
    # Force multi-packet parts by slicing in VIDEO_PAYLOAD_MAX pieces.
    chunks = [es[i : i + VIDEO_PAYLOAD_MAX] for i in range(0, len(es), VIDEO_PAYLOAD_MAX)]
    if not chunks or len(chunks[-1]) == VIDEO_PAYLOAD_MAX:
        chunks.append(b"\x00")
    out: list[tuple[int, bytes]] = []
    seq = seq_start
    for idx, ch in enumerate(chunks):
        part = idx // 2
        body = bytes(8) + bytes((frame_num & 0xFF, 0)) + struct.pack("<H", part) + ch
        out.append((seq & 0xFFFF, body))
        seq = (seq + 8) & 0xFFFF
    return out, seq


def test_e2e_real_hevc_packetize_reassemble_and_decode():
    chunks = _generate_real_hevc_frames(160, 120, count=6)
    assert len(chunks) >= 4

    vs = VideoStream(wait_keyframe=True)
    dec = HevcDecoder(codec="hevc", drop_sei=True)

    seq = 0x1000
    decoded_frames: list[tuple[bytes, int, int]] = []
    for fn, raw_es in enumerate(chunks):
        pkts, seq = _packetize_neo_video(fn, raw_es, seq)
        for pseq, body in pkts:
            out_es = vs.push(body, pseq)
            if out_es is not None:
                decoded_frames.extend(dec.decode(out_es))
    tail = vs.flush()
    if tail is not None:
        decoded_frames.extend(dec.decode(tail))
    decoded_frames.extend(dec.flush())

    assert vs.synced
    assert vs.kept >= 4
    assert len(decoded_frames) >= 4
    rgb, w, h = decoded_frames[0]
    assert (w, h) == (160, 120)
    assert len(rgb) == 160 * 120 * 3


def test_e2e_neo_session_loopback_wlm_telemetry_video_and_safe_land():
    """Full localhost UDP loopback simulating a real DJI Neo 1 responding to NeoSession."""
    hevc_chunks = _generate_real_hevc_frames(128, 96, count=4)
    serial = b"1581F7F8248001234567"

    srv = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    srv.bind(("127.0.0.1", 0))
    srv.settimeout(0.05)
    port = srv.getsockname()[1]

    stop_srv = threading.Event()
    seen_wlm: set[int] = set()
    seen_cam: set[int] = set()
    seen_throttle_min = False
    seen_keyframe_req = False
    saw_02_b3 = False

    def _drone_sim() -> None:
        nonlocal seen_throttle_min, seen_keyframe_req, saw_02_b3
        client_addr = None
        session_id = 0
        rx_next = 0
        vid_seq = 0x2000
        tel_seq = 0x3000
        sent_video = False

        while not stop_srv.is_set():
            try:
                data, addr = srv.recvfrom(65535)
            except TimeoutError:
                continue
            except OSError:
                break
            pkt = parse_datagram(data)
            if pkt is None:
                continue
            client_addr = addr
            session_id = pkt.session

            if pkt.ptype == T_SYN:
                seed = struct.unpack_from("<H", pkt.payload, 0)[0]
                if rx_next == 0:
                    rx_next = (seed + 8) & 0xFFFF
                # Send Neo 1 9-byte SYN ACK
                srv.sendto(udp_header(9, session_id, 0, T_SYN) + b"\x01", client_addr)
                # Push drone serial (0x51/0x08), battery (0x0D/0x02), and OSD (0x03/0x43)
                d_ser = DumlPacket(
                    0xE9, 0xEE, 1, 0x40, 0x51, 0x08, b"\x00\x00\x1a" + serial + b"\x00"
                ).encode()
                batt_pl = struct.pack("<BIiIIHBB", 0, 7750, -3000, 1435, 884, 310, 2, 64)
                d_batt = DumlPacket(0x0B, 0x02, 2, 0x00, 0x0D, 0x02, batt_pl).encode()
                osd_pl = bytearray(42)
                struct.pack_into("<h", osd_pl, 16, 12)  # 1.2 m
                struct.pack_into("<I", osd_pl, 32, 0x04 | 0x08)  # in_air + motor_on
                osd_pl[36] = 9
                d_osd = DumlPacket(0x03, 0x02, 3, 0x00, 0x03, 0x43, bytes(osd_pl)).encode()
                stat_body = bytearray(26)
                struct.pack_into("<HH", stat_body, 16, rx_next, rx_next)
                tel_seq = (tel_seq + 8) & 0xFFFF
                srv.sendto(
                    udp_header(8 + 26 + len(d_ser) + len(d_batt) + len(d_osd), session_id, tel_seq, T_STAT)
                    + bytes(stat_body)
                    + d_ser
                    + d_batt
                    + d_osd,
                    client_addr,
                )
            elif pkt.ptype == T_CMD:
                rx_next = (pkt.seq + 8) & 0xFFFF
                stat_body = bytearray(26)
                struct.pack_into("<HH", stat_body, 16, rx_next, rx_next)
                tel_seq = (tel_seq + 8) & 0xFFFF
                srv.sendto(
                    udp_header(34, session_id, tel_seq, T_STAT) + bytes(stat_body),
                    client_addr,
                )
                for f in parse_frames(data[20:]):
                    if f.cmd_set == 0x51 and f.cmd_id in (0x02, 0x06, 0x08, 0x13):
                        seen_wlm.add(f.cmd_id)
                    elif f.cmd_set == 0x02:
                        seen_cam.add(f.cmd_id)
                        if f.cmd_id == 0xB3:
                            saw_02_b3 = True
                    elif f.cmd_set == 0x18 and f.cmd_id == 0x47:
                        seen_keyframe_req = True
                    elif f.cmd_set == 0x01 and f.cmd_id == 0x0A and len(f.payload) == 28:
                        chans = int.from_bytes(f.payload[3:9], "little")
                        throttle = (chans >> 22) & 0x7FF
                        if throttle == CH_MIN:
                            seen_throttle_min = True

                # Once engaged + CAM_B5 seen, stream real HEVC frames back over type-0x02!
                if not sent_video and {0x02, 0x06, 0x08}.issubset(seen_wlm) and 0xB5 in seen_cam:
                    sent_video = True
                    for fn, raw_es in enumerate(hevc_chunks):
                        pkts, vid_seq = _packetize_neo_video(fn, raw_es, vid_seq)
                        for pseq, body in pkts:
                            srv.sendto(
                                udp_header(8 + len(body), session_id, pseq, T_VIDEO) + body,
                                client_addr,
                            )

    sim_thread = threading.Thread(target=_drone_sim, daemon=True)
    sim_thread.start()

    decoded_count = 0
    got_video = threading.Event()
    logs: list[str] = []

    def _on_frame(_rgb: bytes, w: int, h: int) -> None:
        nonlocal decoded_count
        assert (w, h) == (128, 96)
        decoded_count += 1
        got_video.set()

    def _on_log(msg: str) -> None:
        logs.append(msg)

    # bind_ip fija el origen a una IP concreta (aquí loopback): el simulador
    # comprueba que el datagrama llega desde ella.
    sess = NeoSession(
        ip="127.0.0.1",
        port=port,
        dry=False,
        bind_ip="127.0.0.1",
        on_frame=_on_frame,
        on_log=_on_log,
    )
    try:
        sess.start()
        assert got_video.wait(timeout=5.0), f"video did not decode; snap={sess.snapshot()}"
        neutral_deadline = time.monotonic() + 1.0
        while sess.snapshot().awaiting_neutral and time.monotonic() < neutral_deadline:
            time.sleep(0.01)  # los sticks simulados están neutros: se abre a los 250 ms
        assert not sess.snapshot().awaiting_neutral
        sess.request_keyframe()
        sess.request_land()
        time.sleep(0.35)
        snap = sess.snapshot()
        assert snap.serial_hex == serial.hex()
        assert snap.batt is not None and snap.batt["soc"] == 64
        assert snap.osd is not None and snap.osd["height_m"] == 1.2 and snap.osd["motor_on"]
        assert {0x02, 0x06, 0x08}.issubset(seen_wlm)
        assert 0xB5 in seen_cam
        assert not saw_02_b3, "MUST NEVER send 0x02/0xB3 (kills Neo 1 video stream)"
        assert seen_keyframe_req
        assert seen_throttle_min, "L land MUST send sustained throttle = CH_MIN (364)"
        assert decoded_count >= 1
        # El log en vivo recibe los hitos reales del motor (no solo la UI).
        for needle in (
            "primer STAT",
            "primer paquete 0x02",
            "sincronizado",
            "primer frame decodificado",
            "primera batería",
            "primer OSD",
        ):
            assert any(needle in line for line in logs), f"falta hito en log: {needle}"
    finally:
        sess.stop(timeout=2.0)
        stop_srv.set()
        sim_thread.join(timeout=1.0)
        srv.close()


def test_decode_last_only_converts_just_the_newest_frame():
    es = b"".join(_generate_real_hevc_frames(count=6))
    full = HevcDecoder()
    every = full.decode(es) + full.flush()
    lo = HevcDecoder()
    last = lo.decode(es, last_only=True)
    assert lo.frames_decoded >= 1
    assert len(last) <= 1
    if last:
        # El último devuelto coincide byte a byte con el mismo frame en modo completo.
        assert last[0] == every[lo.frames_decoded - 1]


def test_decoder_counts_frames_painted_with_lost_references():
    """Un P perdido emborrona los frames siguientes hasta el IDR (se pintan por +showall);
    FFmpeg los marca is_corrupt y el [hb] los cuenta: dato de campo para el vídeo."""
    enc = av.CodecContext.create("libx265", "w")
    enc.width, enc.height, enc.pix_fmt, enc.time_base = 160, 120, "yuv420p", Fraction(1, 30)
    enc.options = {"x265-params": "log-level=none:repeat-headers=1:bframes=0:keyint=6"}
    enc.open()
    yy, xx = np.mgrid[0:120, 0:160]
    chunks: list[bytes] = []
    for i in range(12):  # contenido en movimiento: los P referencian de verdad
        rgb = np.stack([(xx * 2 + i * 7) % 256, (yy * 3 + i * 5) % 256, (xx + yy + i * 3) % 256], -1)
        chunks += [bytes(p) for p in enc.encode(av.VideoFrame.from_ndarray(rgb.astype(np.uint8), "rgb24"))]
    chunks += [bytes(p) for p in enc.encode(None)]
    intact, lossy = HevcDecoder(), HevcDecoder()
    for i, chunk in enumerate(chunks):
        intact.decode(chunk)
        if i != 2:
            lossy.decode(chunk)
    assert intact.corrupt_frames == 0
    assert 1 <= lossy.corrupt_frames < lossy.frames_decoded  # tras el IDR vuelve a estar limpio


def test_worker_presents_each_complete_burst_without_waiting_for_more_video(tmp_path):
    chunks = _generate_real_hevc_frames(count=6)
    reference = av.CodecContext.create("hevc", "r")
    expected_rgb = [
        to_rgb(frame).tobytes() for chunk in chunks for frame in reference.decode(av.Packet(chunk))
    ]
    assert len(expected_rgb) == len(chunks) == 6

    aud = b"\x00\x00\x01\x46\x01\x50"
    # Include existing delimiters and a two-frame burst from VideoStream.push().
    bursts = [chunks[0], aud + chunks[1], chunks[2] + aud + chunks[3], chunks[4], chunks[5]]
    output = queue.Queue()
    recording = tmp_path / "live.hevc"
    worker = VideoWorker(on_frame=lambda rgb, _w, _h: output.put(rgb), record_path=recording)
    worker.start()
    try:
        for burst, index in zip(bursts, (0, 1, 3, 4, 5), strict=True):
            worker.submit(burst)
            assert output.get(timeout=2) == expected_rgb[index]
    finally:
        worker.stop()
    assert worker.decoder.frames_decoded == 6 and worker.decoder.decode_errors == 0
    assert recording.read_bytes() == b"".join(bursts)


def _lossless_hevc(x265_params: str, yuv: list[tuple[int, int, int]], w: int = 1280, h: int = 720) -> bytes:
    """HEVC sin pérdidas de frames planos con Y/U/V conocidos (sin pasar por RGB)."""
    enc = av.CodecContext.create("libx265", "w")
    enc.width, enc.height, enc.pix_fmt = w, h, "yuv420p"
    enc.time_base = Fraction(1, 30)
    enc.options = {"x265-params": "log-level=none:repeat-headers=1:bframes=0:lossless=1:" + x265_params}
    enc.open()
    out = b""
    for i, vals in enumerate(yuv):
        f = av.VideoFrame(w, h, "yuv420p")
        for plane, v in zip(f.planes, vals, strict=True):
            plane.update(bytes([v]) * plane.buffer_size)
        f.pts = i
        out += b"".join(bytes(p) for p in enc.encode(f))
    return out + b"".join(bytes(p) for p in enc.encode(None))


@pytest.mark.parametrize("matrix", [":colormatrix=bt709", ""])
@pytest.mark.parametrize("scaled", [True, False])
def test_hd_video_colors_are_exact_bt709(matrix, scaled):
    """720p de rango limitado: la ruta escalada no oscurece (antes 2 niveles menos
    al reducir a la mitad) y, sin matriz en el VUI, se usa BT.709 (la de HD), no BT.601."""
    yuv = [(32, 128, 128), (224, 128, 128), (128, 90, 200)]
    es = _lossless_hevc("range=limited" + matrix, yuv)
    dec = HevcDecoder()
    size_for = (lambda w, h: (w // 2, h // 2, False)) if scaled else None
    frames = dec.decode(es + b"\x00\x00\x01\x46\x01\x50", size_for=size_for)
    got = []
    for rgb, w, h in frames[-3:]:
        got.append(np.frombuffer(rgb, np.uint8).reshape(h, w, 3)[h // 2, w // 2].astype(int))
    # BT.709, rango limitado → RGB completo: (Y-16)·255/219 y croma con Kr=0,2126, Kb=0,0722.
    expected = [(19, 19, 19), (242, 242, 242), (255, 100, 50)]
    assert len(got) == 3
    for g, e in zip(got, expected, strict=True):
        assert np.abs(g - np.array(e)).max() <= 1, (g.tolist(), e)


# --- A12: REC honesto y remux a mp4 ----------------------------------------------------------


def test_record_open_failure_is_reported_and_not_shown_as_recording(tmp_path):
    blocker = tmp_path / "no-es-carpeta"
    blocker.write_text("x")
    worker = VideoWorker()
    worker.start()
    try:
        assert worker.set_record_path(blocker / "vuelo.hevc") is False
        assert not worker.recording and "no-es-carpeta" in worker.rec_error
        assert worker.set_record_path(tmp_path / "vuelo.hevc") is True and worker.recording
    finally:
        worker.stop()


def test_stopping_rec_does_not_wait_for_the_disk_and_signals_the_close(tmp_path):
    """M3: parar REC vuelve enseguida (lo llama la UI); el remux espera a rec_closed."""

    class _SlowFile:
        def write(self, _data: bytes) -> None:
            time.sleep(0.3)  # chunks pendientes por delante del cierre

    worker = VideoWorker()
    worker.start()
    try:
        assert worker.set_record_path(tmp_path / "vuelo.hevc") is True
        rec = worker._rec_file
        worker._rec_q.put((_SlowFile(), b"x"))
        t0 = time.monotonic()
        worker.set_record_path(None)
        assert time.monotonic() - t0 < 0.2 and not rec.closed
        assert worker.rec_closed.wait(2.0) and rec.closed
    finally:
        worker.stop()


def test_rec_close_still_closes_the_hevc_when_flushing_fails(tmp_path):
    """M8: con el disco lleno flush() falla y el .hevc quedaba abierto (bloqueado en Windows)."""

    class _FullDisk:
        closed = False

        def flush(self) -> None:
            raise OSError(28, "No space left on device")

        def close(self) -> None:
            self.closed = True

    worker = VideoWorker()
    worker.start()
    try:
        assert worker.set_record_path(tmp_path / "vuelo.hevc") is True  # arranca el hilo escritor
        f, done = _FullDisk(), threading.Event()
        worker._rec_q.put((f, done))
        assert done.wait(2.0) and f.closed
    finally:
        worker.stop()


def test_remux_writes_an_mp4_and_keeps_the_hevc_even_after_a_reconnect(tmp_path):
    from ally_neo.video import remux_to_mp4

    seg = b"".join(_generate_real_hevc_frames(count=90))  # 3 s a 30 fps
    rec = tmp_path / "vuelo.hevc"
    rec.write_bytes(seg + seg)  # el REC abre en 'ab': una reconexión concatena otro flujo entero
    mp4 = remux_to_mp4(rec)
    assert mp4 == tmp_path / "vuelo.mp4" and rec.read_bytes() == seg + seg
    assert not (tmp_path / "vuelo.mp4.part").exists()
    with av.open(str(mp4)) as c:
        stream = c.streams.video[0]
        frames = sum(1 for _ in c.decode(stream))
        seconds = float(stream.duration * stream.time_base)
    assert frames == 180 and abs(seconds - 6.0) < 0.1


def test_remux_of_a_broken_file_raises_and_leaves_no_part(tmp_path):
    from ally_neo.video import remux_to_mp4

    rec = tmp_path / "roto.hevc"
    rec.write_bytes(b"\x00" * 4096)
    with pytest.raises(Exception):  # noqa: B017 (PyAV lanza su propia jerarquía)
        remux_to_mp4(rec)
    assert not (tmp_path / "roto.mp4.part").exists() and not (tmp_path / "roto.mp4").exists()
