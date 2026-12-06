"""DJI Neo 1 HEVC (H.265) video reassembly, SEI filtering, and PyAV live decoding.

Wire layout verified against live DJI Neo 1 sessions (josete734/console@cab0abb)
and a01769810-svg/DJI:
  UDP type-0x02 datagram = 8 B SWUDP header + 12 B video sub-header + HEVC Annex-B slice.
  With ``body = datagram[8:]``:
    - ``body[8]``     : frame number (uint8 cyclic)
    - ``body[10:12]`` : part index (uint16 LE)
    - ``body[12:]``   : elementary stream bytes (max 1452 B per packet)
  Complete frame rule:
    - Contiguous parts ``pmin..pmax``
    - Every non-terminal part (``p < pmax``) has >= 2 packets
    - Terminal part (``pmax``) contains a short packet (``< 1452`` payload bytes)
    - Start decoding on the first HEVC VPS (``00 00 00 01 40`` or ``00 00 01 40``)
"""

from __future__ import annotations

import logging
import queue
import threading
import time
from collections import OrderedDict
from collections.abc import Callable
from fractions import Fraction
from pathlib import Path

_log = logging.getLogger("ally_neo.video")

# (ancho, alto) de origen -> (ancho, alto, rápido) de salida, o None = tamaño nativo.
SizeFn = Callable[[int, int], "tuple[int, int, bool] | None"]

VIDEO_SUB = 12
VIDEO_PAYLOAD_MAX = 1452
# Roughly half a second of video traffic. Keep only packet IDs, never payloads.
_RECENT_VIDEO_PACKETS = 256
VPS_START = b"\x00\x00\x00\x01\x40"
_VPS3 = b"\x00\x00\x01\x40"
# HEVC access unit delimiter, pic_type 2 (I/P/B).
_HEVC_AUD = b"\x00\x00\x01\x46\x01\x50"
# Tope de lo pendiente de escribir en REC: con el disco atascado más de ~10 s
# se tiran chunks (rec_drops) antes que llenar la RAM.
REC_MAX_PENDING_BYTES = 64 * 1024 * 1024
REC_CLOSE_WAIT_S = 15.0  # lo que el remux espera al cierre del .hevc (64 MB pendientes en un disco lento)


def _part(body: bytes) -> int:
    return body[10] | (body[11] << 8)


def _seq_order(pkts: list[tuple[int, bytes]]) -> list[tuple[int, bytes]]:
    """Wrap-safe 16-bit sequence ordering relative to the first packet of the frame."""
    first = pkts[0][0]

    def _key(item: tuple[int, bytes]) -> int:
        d = (item[0] - first) & 0xFFFF
        return d - 0x10000 if d >= 0x8000 else d

    return sorted(pkts, key=_key)


def frame_payload(pkts: list[tuple[int, bytes]]) -> bytes | None:
    """Return reassembled HEVC Annex-B bytes if the frame is complete, else None."""
    if not pkts:
        return None
    count: dict[int, int] = {}
    for _, b in pkts:
        if len(b) <= VIDEO_SUB:
            return None
        p = _part(b)
        count[p] = count.get(p, 0) + 1
    pmin, pmax = min(count), max(count)
    if pmax - pmin + 1 != len(count):
        return None
    if any(count[p] < 2 for p in range(pmin, pmax)):
        return None
    if not any(len(b) - VIDEO_SUB < VIDEO_PAYLOAD_MAX for _, b in pkts if _part(b) == pmax):
        return None
    return b"".join(b[VIDEO_SUB:] for _, b in _seq_order(pkts))


class VideoStream:
    """Incremental DJI Neo type-0x02 reassembler emitting complete HEVC Annex-B frames."""

    def __init__(self, *, wait_keyframe: bool = True):
        self.synced = not wait_keyframe
        self.kept = 0
        self.dropped = 0
        self.skipped = 0
        self.packets = 0
        self.last_frame_at = 0.0
        self._fn: int | None = None
        self._done = False
        self._pkts: list[tuple[int, bytes]] = []
        self._recent: OrderedDict[int, None] = OrderedDict()

    def push(self, body: bytes, seq: int | None = None) -> bytes | None:
        if len(body) <= VIDEO_SUB:
            return None
        self.packets += 1
        fn = body[8]
        if seq is not None:
            seq &= 0xFFFF
            packet_id = (fn << 16) | seq
            # Check before changing frames: an old duplicate can arrive mid-frame.
            if packet_id in self._recent:
                return None
            self._recent[packet_id] = None
            if len(self._recent) > _RECENT_VIDEO_PACKETS:
                self._recent.popitem(last=False)
        out: bytes | None = None
        if fn != self._fn:
            _, out = self._close(final=True)
            self._fn = fn
            self._done = False
        if self._done:
            return out
        self._pkts.append((seq if seq is not None else 0, body))
        if len(body) - VIDEO_SUB < VIDEO_PAYLOAD_MAX:
            complete, early = self._close(final=False)
            if complete:
                self._done = True
            if early is not None:
                out = early if out is None else out + early
        return out

    def flush(self) -> bytes | None:
        _, out = self._close(final=True)
        self._fn = None
        self._done = False
        self._recent.clear()
        return out

    def _close(self, *, final: bool) -> tuple[bool, bytes | None]:
        if not self._pkts:
            return False, None
        es = frame_payload(self._pkts)
        if es is None:
            if final:
                self.dropped += 1
                self._pkts = []
            return False, None
        self._pkts = []
        return True, self._gate(es)

    def _gate(self, es: bytes) -> bytes | None:
        if not self.synced:
            k = es.find(_VPS3)
            if k < 0:
                self.skipped += 1
                return None
            if k > 0 and es[k - 1] == 0:
                k -= 1
            es = es[k:]
            self.synced = True
        self.kept += 1
        self.last_frame_at = time.monotonic()
        return es


def _unwrap_seq(pkts: list[tuple[int, bytes]]) -> list[tuple[int, bytes]]:
    out: list[tuple[int, bytes]] = []
    ext = 0
    last: int | None = None
    for seq, body in pkts:
        if last is None:
            ext = seq
        else:
            d = (seq - last) & 0xFFFF
            ext += d - 0x10000 if d >= 0x8000 else d
        last = seq
        out.append((ext, body))
    return out


def reassemble(
    pkts: list[tuple[int, bytes]],
    *,
    wait_keyframe: bool = False,
) -> tuple[bytes, int, int]:
    """Batch-reassemble ``[(seq, body)]`` into ``(es_bytes, frames_kept, frames_dropped)``."""
    vs = VideoStream(wait_keyframe=wait_keyframe)
    out = bytearray()
    for ext, body in sorted(_unwrap_seq(pkts), key=lambda p: p[0]):
        chunk = vs.push(body, ext & 0xFFFF)
        if chunk:
            out.extend(chunk)
    tail = vs.flush()
    if tail:
        out.extend(tail)
    return bytes(out), vs.kept, vs.dropped


def to_rgb(frame, size: tuple[int, int] | None = None, *, fast: bool = False):
    """YUV→RGB24 (y escalado opcional) en una sola pasada de swscale → ndarray."""
    from av.video.reformatter import Interpolation as Interp  # type: ignore[import-not-found]

    # Sin matriz en el VUI (2 = sin especificar) swscale aplica BT.601; en HD la
    # convención (mpv, navegadores) es BT.709. Si el stream la declara, se respeta.
    hd = frame.width >= 1280 or frame.height > 576
    cs = "ITU709" if hd and frame.colorspace == 2 else None
    if fast:
        interp = Interp.FAST_BILINEAR
    else:
        # Sin FULL_CHR_H_INT|ACCURATE_RND, al reducir ~0,5x swscale oscurece ~2 niveles
        # y emborrona la croma. BICUBIC: más nítido que BILINEAR por décimas de ms.
        interp = Interp.BICUBIC | Interp.FULL_CHR_H_INT | Interp.ACCURATE_RND
    w, h = size if size else (None, None)
    out = frame.reformat(width=w, height=h, format="rgb24", src_colorspace=cs, interpolation=interp)
    return out.to_ndarray()


def video_convert_check() -> str:
    """Selftest: coste de pasar un 1080p a RGB a tamaño de canvas (normal y rápido)."""
    import av  # type: ignore[import-not-found]

    frame = av.VideoFrame(1920, 1080, "yuv420p")
    times = {}
    for fast in (False, True):
        to_rgb(frame, (1030, 579), fast=fast)
        t0 = time.perf_counter()
        for _ in range(10):
            to_rgb(frame, (1030, 579), fast=fast)
        times[fast] = (time.perf_counter() - t0) * 100  # ms por frame (10 frames)
    return f"rgb 1080p->1030x579 {times[False]:.1f} ms (rapido {times[True]:.1f} ms)"


def strip_hevc_sei(es: bytes) -> bytes:
    """Remove HEVC prefix/suffix SEI NALs (types 39 & 40) from an Annex-B buffer.

    Certain DJI proprietary SEI messages can trigger FFmpeg parser errors that
    break subsequent P-frame decoding. VPS/SPS/PPS/VCL NALs are preserved verbatim.
    """
    if not es:
        return es
    starts: list[tuple[int, int]] = []  # (start_offset, header_offset)
    pos = 0
    n = len(es)
    while pos < n:
        idx = es.find(b"\x00\x00\x01", pos)
        if idx < 0:
            break
        start = idx - 1 if idx > 0 and es[idx - 1] == 0 else idx
        hdr = idx + 3
        starts.append((start, hdr))
        pos = hdr
    if not starts:
        return es

    out = bytearray()
    if starts[0][0] > 0:
        out.extend(es[: starts[0][0]])
    for i, (start, hdr) in enumerate(starts):
        end = starts[i + 1][0] if i + 1 < len(starts) else n
        if hdr < end:
            nal_type = (es[hdr] >> 1) & 0x3F
            if nal_type in (39, 40):
                continue
        out.extend(es[start:end])
    return bytes(out)


class HevcDecoder:
    """PyAV live HEVC decoder configured with ``flags2=+showall`` and ``ignore_err``."""

    def __init__(self, *, codec: str = "hevc", drop_sei: bool = True):
        self.codec = codec
        self.drop_sei = drop_sei
        self.frames_decoded = 0
        self.decode_errors = 0
        self.last_error = ""
        # Con +showall se pintan aunque falte una referencia (emborronados hasta el IDR).
        self.corrupt_frames = 0
        self.last_frame = None  # último av.VideoFrame a resolución nativa (fotos)
        self._ctx = None

    def _ensure_ctx(self):
        if self._ctx is None:
            import av  # type: ignore[import-not-found]

            ctx = av.CodecContext.create(self.codec, "r")
            ctx.options = {"flags2": "+showall", "err_detect": "ignore_err"}
            self._ctx = ctx
        return self._ctx

    def decode(
        self, es: bytes, *, last_only: bool = False, size_for: SizeFn | None = None
    ) -> list[tuple[bytes, int, int]]:
        """Decode Annex-B bytes into a list of ``(rgb24_bytes, width, height)`` frames.

        ``last_only``: todos se decodifican (la cadena de referencias lo exige), pero
        solo el último se convierte a RGB; el resto se pintaría y se tiraría.
        ``size_for``: escala en swscale (YUV→RGB y tamaño en una pasada, fuera del
        hilo de la UI). En la Legion, PIL a 1080p costaba ~40 ms por frame en Tk.
        """
        if not es:
            return []
        data = strip_hevc_sei(es) if (self.drop_sei and self.codec == "hevc") else es
        if not data:
            return []
        ctx = self._ensure_ctx()
        try:
            packets = ctx.parse(data)
        except Exception as exc:
            self._error(exc)
            return []
        frames = []
        for pkt in packets:
            try:
                for frame in ctx.decode(pkt):
                    self.frames_decoded += 1
                    self.corrupt_frames += frame.is_corrupt
                    frames.append(frame)
            except Exception as exc:
                self._error(exc)
        results: list[tuple[bytes, int, int]] = []
        # Del más nuevo al más viejo: con last_only basta el primero que convierta.
        for frame in reversed(frames):
            try:
                target = size_for(frame.width, frame.height) if size_for else None
                arr = to_rgb(frame, target[:2], fast=target[2]) if target else to_rgb(frame)
            except Exception as exc:
                self._error(exc)
                continue
            self.last_frame = frame
            results.append((arr.tobytes(), int(arr.shape[1]), int(arr.shape[0])))
            if last_only:
                break
        results.reverse()
        return results

    def _error(self, exc: Exception) -> None:
        self.decode_errors += 1
        self.last_error = f"{type(exc).__name__}: {exc}"[:120]

    def flush(self) -> list[tuple[bytes, int, int]]:
        if self._ctx is None:
            return []
        results: list[tuple[bytes, int, int]] = []
        try:
            for frame in self._ctx.decode(None):
                arr = to_rgb(frame)
                self.frames_decoded += 1
                results.append((arr.tobytes(), int(arr.shape[1]), int(arr.shape[0])))
        except Exception:
            pass
        return results


class VideoWorker:
    """Dedicated HEVC decode thread decoupled from the UDP RX loop.

    Uses a bounded queue and drops the oldest unprocessed ES chunk if decode falls
    behind, keeping live glass-to-glass latency low without ever stalling SWUDP ACKs.
    """

    def __init__(
        self,
        on_frame: Callable[[bytes, int, int], None] | None = None,
        *,
        codec: str = "hevc",
        drop_sei: bool = True,
        record_path: str | Path | None = None,
        max_queue: int = 8,
    ):
        self.on_frame = on_frame
        # La ventana dice a qué tamaño quiere el vídeo (escalado aquí, no en Tk).
        self.size_provider: SizeFn | None = None
        self.decoder = HevcDecoder(codec=codec, drop_sei=drop_sei)
        self._detect_seen = None  # último frame entregado a fresh_full_frame
        self.record_path = Path(record_path) if record_path else None
        self.queue_drops = 0
        self.rec_drops = 0
        self.rec_error = ""  # por qué no se abrió la última grabación pedida
        self._queue: queue.Queue[bytes | None] = queue.Queue(maxsize=max_queue)
        self._stop = threading.Event()
        self._thread: threading.Thread | None = None
        # REC: submit() corre en el hilo RX del enlace; el disco (o el antivirus)
        # no puede frenar el ACK a 30 Hz, así que escribe un hilo aparte, en orden.
        self._rec_file = None
        self._rec_lock = threading.Lock()
        self._rec_q: queue.SimpleQueue = queue.SimpleQueue()
        self._rec_pending = 0
        self._rec_thread: threading.Thread | None = None
        self.rec_closed = threading.Event()  # se activa cuando el escritor cierra el último .hevc
        self.rec_closed.set()

    def start(self) -> None:
        if self._thread is not None and self._thread.is_alive():
            return
        self._stop.clear()
        self._open_recording()
        self._thread = threading.Thread(target=self._run, name="ally-neo-hevc", daemon=True)
        self._thread.start()

    def _open_recording(self) -> bool:
        """Abre el fichero del REC; False (y rec_error) si no se pudo: la UI no debe decir «Grabando»."""
        new = None
        if self.record_path is not None:
            try:
                self.record_path.parent.mkdir(parents=True, exist_ok=True)
                new = self.record_path.open("ab")  # reconectar no trunca: HEVC crudo se concatena
            except OSError as exc:
                self.rec_error = f"{self.record_path}: {exc}"
                _log.error("[video] no se pudo abrir la grabación %s", self.rec_error)
        self._swap_recording(new)
        return self.record_path is None or new is not None

    def _swap_recording(self, new) -> None:
        """Cambia de fichero; el escritor cierra el viejo tras sus chunks pendientes (y activa rec_closed)."""
        with self._rec_lock:
            old, self._rec_file = self._rec_file, new
            if old is not None:
                self.rec_closed = threading.Event()
                self._rec_q.put((old, self.rec_closed))
            if new is not None and (self._rec_thread is None or not self._rec_thread.is_alive()):
                self._rec_thread = threading.Thread(target=self._rec_run, name="ally-neo-rec", daemon=True)
                self._rec_thread.start()

    def _rec_run(self) -> None:
        while True:
            item = self._rec_q.get()
            if item is None:
                return
            f, es = item
            if isinstance(es, threading.Event):  # cierre: avisa aunque falle, quien espera no se cuelga
                try:
                    f.close()  # vacía el búfer y cierra aunque el vaciado falle (disco lleno)
                except (OSError, ValueError):
                    pass
                finally:
                    es.set()
                continue
            try:
                f.write(es)
            except (OSError, ValueError) as exc:
                # Disco lleno o USB fuera: parar la grabación para que la UI no siga marcando REC.
                with self._rec_lock:
                    if self._rec_file is f:
                        self._rec_file = None
                        _log.error("[video] grabación detenida por error de escritura: %s", exc)
                try:
                    f.close()
                except (OSError, ValueError):
                    pass
            with self._rec_lock:
                self._rec_pending -= len(es)

    def set_record_path(self, path: str | Path | None) -> bool:
        """Cambia el destino de grabación en caliente (botón REC). None = parar. False si no abrió.

        Parar no espera al disco (lo llama la UI): quien lea el .hevc espera a rec_closed.
        """
        self.record_path = Path(path) if path else None
        if self._thread is not None and self._thread.is_alive():
            return self._open_recording()
        self._swap_recording(None)
        return True

    def last_full_frame(self) -> tuple[bytes, int, int] | None:
        """Último frame a resolución nativa (foto PNG); se convierte solo al pedirlo."""
        frame = self.decoder.last_frame
        if frame is None:
            return None
        arr = to_rgb(frame)
        return arr.tobytes(), int(arr.shape[1]), int(arr.shape[0])

    def fresh_full_frame(self) -> tuple[bytes, int, int] | None:
        """Como last_full_frame, pero None si no hay un frame nuevo desde la última llamada."""
        frame = self.decoder.last_frame
        if frame is None or frame is self._detect_seen:
            return None
        self._detect_seen = frame  # la referencia evita que id() se reutilice
        arr = to_rgb(frame)  # el comprobado: releer el decoder podría dar ya otro
        return arr.tobytes(), int(arr.shape[1]), int(arr.shape[0])

    @property
    def recording(self) -> bool:
        with self._rec_lock:
            return self._rec_file is not None

    def submit(self, es: bytes) -> None:
        if not es or self._stop.is_set():
            return
        with self._rec_lock:
            if self._rec_file is not None:
                if self._rec_pending + len(es) > REC_MAX_PENDING_BYTES:
                    self.rec_drops += 1
                else:
                    self._rec_pending += len(es)
                    self._rec_q.put((self._rec_file, es))
        try:
            self._queue.put_nowait(es)
        except queue.Full:
            try:
                self._queue.get_nowait()
                self.queue_drops += 1
            except queue.Empty:
                pass
            try:
                self._queue.put_nowait(es)
            except queue.Full:
                self.queue_drops += 1

    def stop(self, timeout: float = 1.5) -> None:
        self._stop.set()
        try:
            self._queue.put_nowait(None)
        except queue.Full:
            try:
                self._queue.get_nowait()
                self._queue.put_nowait(None)
            except Exception:
                pass
        if self._thread is not None:
            self._thread.join(timeout=timeout)
            self._thread = None
        self._swap_recording(None)
        rec = self._rec_thread
        if rec is not None:
            # Drena lo pendiente y cierra el .hevc antes de volver (la UI lo abre después).
            self._rec_q.put(None)
            rec.join(timeout=timeout)
            self._rec_thread = None

    def _run(self) -> None:
        while not self._stop.is_set():
            try:
                item = self._queue.get(timeout=0.1)
            except queue.Empty:
                continue
            if item is None:
                break
            try:
                # The reassembler emits whole frames. Mark the boundary for FFmpeg
                # so its parser can release the last picture in this burst now.
                if self.decoder.codec == "hevc":
                    item += _HEVC_AUD
                frames = self.decoder.decode(item, last_only=True, size_for=self.size_provider)
            except Exception as exc:
                # El hilo de vídeo no puede morir por un frame raro: sin él no hay vídeo.
                self.decoder._error(exc)
                continue
            if self.on_frame is not None and frames:
                # Present only the newest frame if multiple decoded in one burst.
                rgb, w, h = frames[-1]
                try:
                    self.on_frame(rgb, w, h)
                except Exception:
                    pass


def remux_to_mp4(src: str | Path, fps: int = 30) -> Path:
    """Copia el HEVC crudo del REC a un .mp4 al lado, sin recodificar; el .hevc se conserva.

    shortcut: pts sintéticos a ritmo fijo en orden de decodificación (sin B-frames); no probado
    aún con un .hevc real del Neo: verificar con una grabación de campo.
    """
    import av  # type: ignore[import-not-found]

    src = Path(src)
    dst = src.with_suffix(".mp4")
    part = dst.with_name(dst.name + ".part")
    step = 90000 // fps
    try:
        with av.open(str(src), format="hevc") as inp, av.open(str(part), "w", format="mp4") as out:
            vin = inp.streams.video[0]
            vout = out.add_stream_from_template(vin)
            n = 0
            for pkt in inp.demux(vin):
                if pkt.size == 0:  # paquete de vaciado del demuxer
                    continue
                pkt.stream = vout
                pkt.time_base = Fraction(1, 90000)
                pkt.pts = pkt.dts = n * step
                pkt.duration = step
                out.mux(pkt)
                n += 1
        part.replace(dst)
    except BaseException:
        part.unlink(missing_ok=True)
        raise
    return dst
