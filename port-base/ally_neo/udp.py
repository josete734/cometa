"""DJI SWUDP reliable transport layer on 192.168.2.1:9003.

Exact wire format verified against live DJI Neo 1 sessions (josete734/console@cab0abb)
and a01769810-svg/DJI:
  Common 8-byte LE header:
    [0:2]  length | 0x8000
    [2:4]  session_id (random per connect, 0x1000..0xFFFE)
    [4:6]  seq        (step +8 mod 65536 on types 0x02/0x03/0x05; 0 on 0x00/0x01/0x04)
    [6]    ptype      (0x00 SYN, 0x01 STAT/Telem, 0x02 Video, 0x03 Data, 0x04 ACK, 0x05 Cmd)
    [7]    XOR(bytes[0:7])
"""

from __future__ import annotations

import random
import socket
import struct
import threading
import time
from collections import OrderedDict
from collections.abc import Callable
from dataclasses import dataclass
from pathlib import Path

DRONE_IP = "192.168.2.1"
DRONE_PORT = 9003

T_SYN = 0x00
T_STAT = 0x01
T_VIDEO = 0x02
T_DATA = 0x03
T_ACK = 0x04
T_CMD = 0x05
T_ACK_ALT = 0x06

# Captured 38-byte SYN tail (window sizes and MTU 1472).
HELLO_TAIL = bytes.fromhex("64006400c005140000640000019001c005140000640014006400c00514000064000101040102")
HELLO_CAPTURED = bytes.fromhex(
    "30804d6e00000093687264006400c005140000640000019001c005140000640014006400c00514000064000101040102"
)


# Tras un reenvío que hace avanzar la ventana del dron, el hueco siguiente de la
# misma ráfaga se reenvía a los 50 ms en vez de esperar otro umbral completo.
RTX_CHAIN_S = 0.05


def udp_header(length: int, session: int, seq: int, ptype: int) -> bytes:
    """Build the 8-byte SWUDP header with XOR checksum at byte 7."""
    h = bytearray(8)
    h[0] = length & 0xFF
    h[1] = 0x80 | ((length >> 8) & 0x7F)
    h[2] = session & 0xFF
    h[3] = (session >> 8) & 0xFF
    h[4] = seq & 0xFF
    h[5] = (seq >> 8) & 0xFF
    h[6] = ptype & 0xFF
    x = 0
    for b in h[:7]:
        x ^= b
    h[7] = x
    return bytes(h)


def hello(session: int, seed: int) -> bytes:
    """Type-0 SYN/HELLO (48 B). ``seed`` seeds the reliable seq space (multiple of 8)."""
    return udp_header(48, session, 0, T_SYN) + struct.pack("<H", seed & 0xFFFF) + HELLO_TAIL


def type5(session: int, seq: int, window_start: int, counter: int, duml: bytes) -> bytes:
    """Type-5 reliable uplink command: 20 B SWUDP header + DUML frame."""
    length = 0x14 + len(duml)
    h = udp_header(length, session, seq, T_CMD)
    fc = bytearray(12)
    fc[0] = window_start & 0xFF
    fc[1] = (window_start >> 8) & 0xFF
    fc[2] = seq & 0xFF
    fc[3] = (seq >> 8) & 0xFF
    fc[8] = counter & 0xFF
    fc[9] = 0x01
    return h + bytes(fc) + duml


def type4(session: int, vid_seq: int, tel_seq: int) -> bytes:
    """Type-4 downlink ACK (~30 Hz). Without it, the Neo stops video after ~460 ms."""

    def _win(v: int) -> bytes:
        v16 = v & 0xFFFF
        return struct.pack("<HH", v16, v16) + b"\x00\x00\x00\x00"

    body = _win(vid_seq) + _win(vid_seq) + _win(tel_seq) + b"\x00\x00"
    return udp_header(8 + len(body), session, 0, T_ACK) + body


@dataclass(frozen=True)
class SwudpPacket:
    length: int
    session: int
    seq: int
    ptype: int
    payload: bytes
    raw: bytes


def parse_datagram(data: bytes) -> SwudpPacket | None:
    """Validate and parse an incoming SWUDP datagram (len + bit15 + XOR checksum)."""
    if len(data) < 8:
        return None
    if (data[1] & 0x80) == 0:
        return None
    length = data[0] | ((data[1] & 0x7F) << 8)
    if length < 8 or length > len(data):
        return None
    x = 0
    for b in data[:7]:
        x ^= b
    if x != data[7]:
        return None
    session = data[2] | (data[3] << 8)
    seq = data[4] | (data[5] << 8)
    ptype = data[6]
    return SwudpPacket(
        length=length,
        session=session,
        seq=seq,
        ptype=ptype,
        payload=data[8:length],
        raw=data[:length],
    )


def is_syn_ack(datagram: bytes) -> bool:
    """True for both Neo 1 (9 B: 09 80 ...) and Neo 2 (15 B: 0f 80 ...) SYN ACKs."""
    pkt = parse_datagram(datagram)
    if pkt is None:
        return False
    return pkt.ptype == T_SYN and len(pkt.payload) >= 1 and pkt.payload[0] == 0x01


def stat_rx_window(datagram: bytes) -> tuple[int, int] | None:
    """Extract the drone's type-5 RX window ``(start, end/drone_next)`` from a type-1 STAT."""
    if len(datagram) < 0x1C or datagram[6] != T_STAT:
        return None
    start = datagram[0x18] | (datagram[0x19] << 8)
    end = datagram[0x1A] | (datagram[0x1B] << 8)
    return start, end


def stat_video_cursor(datagram: bytes) -> int | None:
    """Extract the drone's video downlink window end from a type-1 STAT datagram."""
    if len(datagram) < 0x0C or datagram[6] != T_STAT:
        return None
    return datagram[0x0A] | (datagram[0x0B] << 8)


def enlarge_rcvbuf(sock: socket.socket | None, size: int = 16 * 1024 * 1024) -> None:
    """Raise SO_RCVBUF to 16 MB so ~100-packet HEVC IDR bursts don't drop on Windows."""
    if sock is None:
        return
    try:
        sock.setsockopt(socket.SOL_SOCKET, socket.SO_RCVBUF, size)
    except (OSError, AttributeError):
        pass


class Link:
    """Reliable SWUDP session to 192.168.2.1:9003 with 16-bit wrap-safe windowing."""

    WINDOW = 48
    MAX_UNACKED = 256

    def __init__(
        self,
        ip: str = DRONE_IP,
        port: int = DRONE_PORT,
        *,
        session: int | None = None,
        seed: int | None = None,
        bind_ip: str | None = None,
    ):
        rnd = random.SystemRandom()
        self.addr = (ip, port)
        # Fijar la IP de origen a la subred del dron (192.168.2.x) evita que
        # una VPN o una segunda NIC se lleve el tráfico.
        self.bind_ip = bind_ip
        self.session = session if session is not None else rnd.randrange(0x1000, 0xFFFE)
        raw_seed = seed if seed is not None else rnd.randrange(0x1000, 0xF000)
        self.seed = raw_seed & 0xFFF8
        self.seq = (self.seed + 8) & 0xFFFF
        self.ctr = 1
        self.send_start = self.seed
        self.drone_next = self.seed
        # FIFO order so pruning drops oldest entries even across 16-bit seq wrap.
        self.sent: OrderedDict[int, bytes] = OrderedDict()
        self.sock: socket.socket | None = None
        self._lock = threading.RLock()

        self.on_packet: Callable[[bytes], None] | None = None
        self.rx_window: tuple[int, int] | None = None
        self.tx_packets = 0
        self.rx_packets = 0
        self.tx_bytes = 0
        self.rx_bytes = 0
        self.dropped_tx = 0
        self.retransmits = 0
        self.hellos = 0
        self.tx_errors = 0
        self.rx_errors = 0
        # WSAECONNRESET (10054): en Windows un ICMP "port unreachable" de un envío
        # anterior aflora en el siguiente recvfrom; no es un error de envío.
        self.rx_resets = 0
        self.cb_errors = 0
        self.cb_last_error = ""
        self.last_rx_at = 0.0
        self._ack_video = 0
        self._ack_telemetry = 0
        # STAT con ventana (lo único que confirma los envíos) y su peor hueco: el
        # temporizador de reenvío depende de esta cadencia, sin medir aún en el Neo.
        self.stat_windows = 0
        # Diagnóstico del [hb]: datagramas por tipo y tamaño de STAT (34 B = el dron sin nada que contar).
        self.rx_types: dict[int, int] = {}
        self.stat_len_last = 0
        self.stat_len_max = 0
        self.stat_gap_max = 0.0
        self._stat_at = 0.0

        self._next_seen: int | None = None
        self._next_since = 0.0
        self._rtx_chain = False
        self._rtx_fast = False
        self.capture: PcapWriter | None = None
        self.capture_error = ""  # motivo por el que la captura se apagó sola; el lazo lo loguea una vez
        self._local_addr: tuple[str, int] = ("0.0.0.0", 0)

    def open(self, tries: int = 8, try_wait: float = 0.25, cancel: threading.Event | None = None) -> bool:
        """Open UDP socket, enlarge SO_RCVBUF, and wait for the drone's SYN ACK.

        ``cancel``: Desconectar durante el SYN (AP frío, hasta 5 s) sale en <50 ms en
        vez de congelar la UI en el join de stop().
        """
        self.close()
        sock = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        enlarge_rcvbuf(sock)
        try:
            sock.bind((self.bind_ip or "0.0.0.0", 0))
        except OSError:
            # La IP de la subred puede no estar asignada aún: mejor 0.0.0.0
            # que abortar el enlace.
            sock.bind(("0.0.0.0", 0))
            self.bind_ip = None
        sock.settimeout(0.05)
        self.sock = sock
        self._local_addr = sock.getsockname()[:2]
        for _ in range(tries):
            if cancel is not None and cancel.is_set():
                break
            try:
                self._send_raw(hello(self.session, self.seed))
                self.hellos += 1
            except OSError:
                self.tx_errors += 1
                time.sleep(try_wait)
                continue
            t0 = time.monotonic()
            while time.monotonic() - t0 < try_wait:
                if cancel is not None and cancel.is_set():
                    break
                try:
                    d, a = sock.recvfrom(4096)
                except (TimeoutError, BlockingIOError, ConnectionResetError):
                    continue
                except OSError:
                    break
                if a[0] == self.addr[0] and is_syn_ack(d):
                    self._cap(d, tx=False)
                    self.last_rx_at = time.monotonic()
                    return True
        self.close()
        return False

    def resync(self, tries: int = 4, try_wait: float = 0.25) -> bool:
        """Re-handshake with a fresh session/seed after the drone dropped ours.

        Keeps the traffic counters; resets the reliable-window state, since the
        new SYN restarts the drone's seq space.
        """
        rnd = random.SystemRandom()
        with self._lock:
            self.session = rnd.randrange(0x1000, 0xFFFE)
            self.seed = rnd.randrange(0x1000, 0xF000) & 0xFFF8
            self.seq = (self.seed + 8) & 0xFFFF
            self.ctr = 1
            self.send_start = self.seed
            self.drone_next = self.seed
            self.sent.clear()
            self.rx_window = None
            self._ack_video = 0
            self._ack_telemetry = 0
            self._next_seen = None
            self._next_since = 0.0
            self._rtx_chain = self._rtx_fast = False
        return self.open(tries=tries, try_wait=try_wait)

    def close(self) -> None:
        with self._lock:
            if self.sock is not None:
                try:
                    self.sock.close()
                except OSError:
                    pass
                self.sock = None

    def _cap(self, data: bytes, *, tx: bool) -> None:
        cap = self.capture
        if cap is not None:
            try:
                cap.write(data, self._local_addr, self.addr, tx=tx)
            except OSError as exc:  # disco lleno, OneDrive, antivirus: la captura nunca tumba el enlace
                self.capture = None
                self.capture_error = f"{cap.path.name}: {exc}"
                cap.close()

    def _send_raw(self, pkt: bytes) -> None:
        self.sock.sendto(pkt, self.addr)  # type: ignore[union-attr]
        self._cap(pkt, tx=True)

    def _note(self, datagram: bytes) -> None:
        self._cap(datagram, tx=False)
        with self._lock:
            self.rx_packets += 1
            self.rx_bytes += len(datagram)
            self.last_rx_at = time.monotonic()
            if len(datagram) >= 8:
                self.rx_types[datagram[6]] = self.rx_types.get(datagram[6], 0) + 1
                if datagram[6] == T_STAT:
                    self.stat_len_last = len(datagram)
                    self.stat_len_max = max(self.stat_len_max, len(datagram))
                if datagram[6] == T_VIDEO:
                    self._ack_video = struct.unpack_from("<H", datagram, 4)[0]
                elif datagram[6] == T_STAT:
                    self._ack_telemetry = struct.unpack_from("<H", datagram, 4)[0]
            win = stat_rx_window(datagram)
            if win is not None:
                start, end = win
                if 0 < ((start - self.send_start) & 0xFFFF) < 0x8000:
                    self.send_start = start
                self.drone_next = end
                self.rx_window = win
                if self._stat_at:
                    self.stat_gap_max = max(self.stat_gap_max, self.last_rx_at - self._stat_at)
                self._stat_at = self.last_rx_at
                self.stat_windows += 1
        if self.on_packet is not None:
            # Bytes del aire: un parser que falla no puede tumbar el loop de vuelo.
            try:
                self.on_packet(datagram)
            except Exception as exc:
                self.cb_errors += 1
                self.cb_last_error = f"{type(exc).__name__}: {exc}"

    def pump(self, budget: int = 256) -> int:
        """Non-blocking drain of up to ``budget`` datagrams from the drone."""
        sock = self.sock
        if sock is None:
            return 0
        sock.settimeout(0)
        count = 0
        for _ in range(budget):
            try:
                d, a = sock.recvfrom(65535)
            except (TimeoutError, BlockingIOError):
                break
            except ConnectionResetError:
                self.rx_resets += 1
                continue
            except OSError:
                self.rx_errors += 1
                break
            if a[0] == self.addr[0]:
                self._note(d)
                count += 1
        return count

    def _ahead(self) -> int:
        return (self.seq - self.drone_next) & 0xFFFF

    def retransmit_if_stuck(self, stuck: float = 0.3) -> bool:
        """Retransmit the oldest missing type-5 packet if the drone's RX window stalls."""
        with self._lock:
            if self.sock is None:
                return False
            now = time.monotonic()
            if self.drone_next != self._next_seen:
                self._next_seen = self.drone_next
                self._next_since = now
                # Solo acelera el hueco que destapa un reenvío; si el reenvío se pierde,
                # el mismo paquete vuelve a esperar el umbral normal (sin tormenta).
                self._rtx_fast = self._rtx_chain and 0 < self._ahead() <= 0x8000
                self._rtx_chain = False
                return False
            if now - self._next_since < (min(stuck, RTX_CHAIN_S) if self._rtx_fast else stuck):
                return False
            self._next_since = now
            self._rtx_fast = False
            gap = self._ahead()
            if 0 < gap <= 0x8000 and self.drone_next in self.sent:
                try:
                    self._send_raw(self.sent[self.drone_next])
                except OSError:
                    self.tx_errors += 1
                    return False
                self.retransmits += 1
                self._rtx_chain = True
                return True
            return False

    def send(self, duml: bytes, critical: bool = False) -> int | None:
        """Send one DUML frame inside a type-5 datagram respecting the drone's RX window."""
        with self._lock:
            if self.sock is None:
                return None
            if self._ahead() > self.WINDOW:
                if not critical:
                    self.dropped_tx += 1
                    return None
                # Mientras esperamos hueco, el ACK de vídeo (~30 Hz) y la
                # retransmisión siguen vivos: sin ACK el Neo corta el vídeo a ~460 ms.
                t0 = time.monotonic()
                next_ack = 0.0
                while self._ahead() > self.WINDOW and time.monotonic() - t0 < 0.5:
                    self.pump(32)
                    self.retransmit_if_stuck(0.05)
                    now = time.monotonic()
                    if now >= next_ack:
                        self.send_ack()
                        next_ack = now + 0.03
                    time.sleep(0.002)
            pkt = type5(self.session, self.seq, self.send_start, self.ctr, duml)
            try:
                self._send_raw(pkt)
            except OSError:
                self.tx_errors += 1
                return None
            seq = self.seq
            self.sent[seq] = pkt
            self.seq = (self.seq + 8) & 0xFFFF
            self.ctr = (self.ctr + 1) & 0xFF
            while len(self.sent) > self.MAX_UNACKED:
                self.sent.popitem(last=False)
            self.tx_packets += 1
            self.tx_bytes += len(pkt)
            return seq

    def send_ack(self, vid_seq: int | None = None, tel_seq: int | None = None) -> bool:
        """Send a type-4 downlink ACK."""
        with self._lock:
            if self.sock is None:
                return False
            if vid_seq is not None:
                self._ack_video = vid_seq
            if tel_seq is not None:
                self._ack_telemetry = tel_seq
            try:
                self._send_raw(type4(self.session, self._ack_video, self._ack_telemetry))
            except OSError:
                self.tx_errors += 1
                return False
            self.tx_packets += 1
            return True

    def keepalive(self) -> bool:
        """Re-send the session's HELLO packet (~2 Hz) to keep the link alive."""
        with self._lock:
            if self.sock is None:
                return False
            try:
                self._send_raw(hello(self.session, self.seed))
            except OSError:
                self.tx_errors += 1
                return False
            self.hellos += 1
            return True


class PcapWriter:
    """Captura del enlace para Wireshark: IPv4/UDP sintéticos sobre LINKTYPE_RAW.

    El vídeo se trunca a 64 B (cabecera y seq): el flujo ya se graba en .hevc y así
    un vuelo de 10 min ocupa decenas de MB, no GB. Tope duro de 200 MB.
    """

    VIDEO_SNAP = 64
    MAX_BYTES = 200 * 1024 * 1024

    def __init__(self, path: str | Path):
        self.path = Path(path)
        self._f = self.path.open("wb")
        self._f.write(struct.pack("<IHHiIII", 0xA1B2C3D4, 2, 4, 0, 0, 65535, 101))
        self._lock = threading.Lock()
        self.packets = 0
        self.bytes = 24
        self.full = False

    def write(self, data: bytes, local: tuple[str, int], drone: tuple[str, int], *, tx: bool) -> None:
        src, dst = (local, drone) if tx else (drone, local)
        orig = 28 + len(data)
        if len(data) >= 8 and data[6] == T_VIDEO:
            data = data[: self.VIDEO_SNAP]
        ip = bytearray(
            struct.pack(
                "!BBHHHBBH4s4s",
                0x45,
                0,
                orig,
                0,
                0,
                64,
                17,
                0,
                socket.inet_aton(src[0]),
                socket.inet_aton(dst[0]),
            )
        )
        csum = sum(struct.unpack("!10H", ip))
        csum = (csum & 0xFFFF) + (csum >> 16)
        struct.pack_into("!H", ip, 10, ~((csum & 0xFFFF) + (csum >> 16)) & 0xFFFF)
        rec = bytes(ip) + struct.pack("!HHHH", src[1], dst[1], orig - 20, 0) + data
        t = time.time()
        with self._lock:
            if self._f is None or self.full:
                return
            if self.bytes + 16 + len(rec) > self.MAX_BYTES:
                self.full = True
                return
            self._f.write(struct.pack("<IIII", int(t), int((t % 1) * 1e6), len(rec), orig) + rec)
            self.packets += 1
            self.bytes += 16 + len(rec)

    def close(self) -> None:
        with self._lock:
            f, self._f = self._f, None
            if f is not None:
                try:
                    f.close()
                except OSError:
                    pass  # disco lleno al vaciar el búfer: lo ya escrito se queda


def udp_loopback_check() -> str:
    """Prueba con sockets reales para ``--selftest``: en Windows, enviar a un puerto
    cerrado deja un WSAECONNRESET (10054) pendiente; ``pump`` debe absorberlo y
    seguir recibiendo. En macOS/Linux no hay reset y solo valida la recepción."""
    peer = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    probe = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    sock = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    try:
        peer.bind(("127.0.0.1", 0))
        probe.bind(("127.0.0.1", 0))
        closed_port = probe.getsockname()[1]
        probe.close()
        sock.bind(("127.0.0.1", 0))
        link = Link("127.0.0.1", peer.getsockname()[1])
        link.sock = sock
        sock.sendto(b"x", ("127.0.0.1", closed_port))
        time.sleep(0.05)
        peer.sendto(b"\x00" * 20, sock.getsockname())
        time.sleep(0.05)
        got = link.pump(8)
        if got != 1:
            raise RuntimeError(f"udp loopback: {got} datagramas (esperado 1), resets={link.rx_resets}")
        return f"udp ok (resets 10054={link.rx_resets})"
    finally:
        for s in (peer, probe, sock):
            s.close()
