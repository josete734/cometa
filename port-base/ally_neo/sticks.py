"""Gamepad input for Lenovo Legion Go / ROG Ally (Windows XInput) + macOS/Linux fallback.

Fixes critical XInput issues:
  - Uses ``ctypes.WinDLL`` (stdcall) instead of ``CDLL``.
  - Exact 12-byte ``XINPUT_GAMEPAD`` / 16-byte ``XINPUT_STATE`` layout (fixed-width
    integers so sizeof matches Windows x64 everywhere).
  - Does NOT invert ``sThumbLY`` / ``sThumbRY``: in XInput, +32767 is already UP.
"""

from __future__ import annotations

import ctypes
import sys
import threading
import time
from dataclasses import dataclass

_IS_WIN = sys.platform == "win32"

XUSER_MAX_COUNT = 4

# XInput wButtons bitmask constants
XINPUT_DPAD_UP = 0x0001
XINPUT_DPAD_DOWN = 0x0002
XINPUT_DPAD_LEFT = 0x0004
XINPUT_DPAD_RIGHT = 0x0008
XINPUT_START = 0x0010
XINPUT_BACK = 0x0020
XINPUT_LEFT_SHOULDER = 0x0100
XINPUT_RIGHT_SHOULDER = 0x0200
XINPUT_A = 0x1000
XINPUT_B = 0x2000
XINPUT_X = 0x4000
XINPUT_Y = 0x8000
XINPUT_LEFT_THUMB = 0x0040
XINPUT_RIGHT_THUMB = 0x0080

# Nombre corto de cada botón (orden de la pantalla de prueba del mando).
BUTTON_NAMES: tuple[tuple[int, str], ...] = (
    (XINPUT_A, "A"),
    (XINPUT_B, "B"),
    (XINPUT_X, "X"),
    (XINPUT_Y, "Y"),
    (XINPUT_LEFT_SHOULDER, "LB"),
    (XINPUT_RIGHT_SHOULDER, "RB"),
    (XINPUT_BACK, "Vista"),
    (XINPUT_START, "Menú"),
    (XINPUT_LEFT_THUMB, "L3"),
    (XINPUT_RIGHT_THUMB, "R3"),
    (XINPUT_DPAD_UP, "↑"),
    (XINPUT_DPAD_DOWN, "↓"),
    (XINPUT_DPAD_LEFT, "←"),
    (XINPUT_DPAD_RIGHT, "→"),
)
TRIGGER_DEADZONE = 0.06
# Sin mando, XInputGetState sobre ranuras vacías es lento: re-escanear como mucho 1 vez/s.
RESCAN_INTERVAL_S = 1.0


class XINPUT_GAMEPAD(ctypes.Structure):
    _fields_ = [
        ("wButtons", ctypes.c_uint16),
        ("bLeftTrigger", ctypes.c_uint8),
        ("bRightTrigger", ctypes.c_uint8),
        ("sThumbLX", ctypes.c_int16),
        ("sThumbLY", ctypes.c_int16),
        ("sThumbRX", ctypes.c_int16),
        ("sThumbRY", ctypes.c_int16),
    ]


class XINPUT_STATE(ctypes.Structure):
    _fields_ = [
        ("dwPacketNumber", ctypes.c_uint32),
        ("Gamepad", XINPUT_GAMEPAD),
    ]


class XINPUT_VIBRATION(ctypes.Structure):
    _fields_ = [
        ("wLeftMotorSpeed", ctypes.c_uint16),
        ("wRightMotorSpeed", ctypes.c_uint16),
    ]


@dataclass(frozen=True)
class GamepadReading:
    lx: float
    ly: float
    rx: float
    ry: float
    lt: float = 0.0
    rt: float = 0.0
    buttons: int = 0
    packet: int = 0  # dwPacketNumber: solo cambia cuando el mando manda algo nuevo
    slot: int | None = None  # ranura XInput: otra ranura es otro mando

    @property
    def gimbal_axis(self) -> float:
        """Gimbal pitch velocity [-1..+1]: RT/RB = tilt up, LT/LB = tilt down."""

        def dz(t: float) -> float:  # gatillos con holgura en reposo
            return 0.0 if t <= TRIGGER_DEADZONE else (t - TRIGGER_DEADZONE) / (1.0 - TRIGGER_DEADZONE)

        v = dz(self.rt) - dz(self.lt)
        if self.buttons & XINPUT_RIGHT_SHOULDER:
            v = max(v, 0.7)
        if self.buttons & XINPUT_LEFT_SHOULDER:
            v = min(v, -0.7)
        return max(-1.0, min(1.0, v))


def _norm_thumb(raw: int) -> float:
    return max(-1.0, min(1.0, raw / 32767.0))


def _load_xinput():
    if not _IS_WIN:
        return None
    for dll_name in ("xinput1_4.dll", "xinput1_3.dll", "xinput9_1_0.dll"):
        try:
            dll = ctypes.WinDLL(dll_name)
            fn = dll.XInputGetState
            fn.argtypes = [ctypes.c_uint32, ctypes.POINTER(XINPUT_STATE)]
            fn.restype = ctypes.c_uint32
            return fn
        except OSError:
            continue
    return None


_XINPUT_GET_STATE = _load_xinput()


def _load_set_state():
    if not _IS_WIN:
        return None
    for dll_name in ("xinput1_4.dll", "xinput1_3.dll", "xinput9_1_0.dll"):
        try:
            fn = ctypes.WinDLL(dll_name).XInputSetState
        except (OSError, AttributeError):
            continue
        fn.argtypes = [ctypes.c_uint32, ctypes.POINTER(XINPUT_VIBRATION)]
        fn.restype = ctypes.c_uint32
        return fn
    return None


_XINPUT_SET_STATE = _load_set_state()


class AllySticksWin:
    """Windows XInput controller reader (Legion Go / ROG Ally built-in controllers)."""

    def __init__(self, get_state_fn=None, set_state_fn=None):
        self._get_state = get_state_fn if get_state_fn is not None else _XINPUT_GET_STATE
        self._set_state = set_state_fn if set_state_fn is not None else _XINPUT_SET_STATE
        self._state = XINPUT_STATE()
        self._index: int | None = None
        self._next_scan = 0.0
        # La sesión (50 Hz) y la UI (prueba del mando) leen a la vez: un solo buffer.
        self._lock = threading.Lock()
        self._rumble_gen = 0
        self._rumble_thread: threading.Thread | None = None

    @property
    def index(self) -> int | None:
        return self._index

    def _poll(self) -> XINPUT_GAMEPAD | None:
        if self._get_state is None:
            return None
        if self._index is None:
            now = time.monotonic()
            if now < self._next_scan:
                return None
            self._next_scan = now + RESCAN_INTERVAL_S
        indices = (self._index,) if self._index is not None else range(XUSER_MAX_COUNT)
        for i in indices:
            if self._get_state(i, ctypes.byref(self._state)) == 0:
                self._index = i
                return self._state.Gamepad
        if self._index is not None:
            self._index = None
            for i in range(XUSER_MAX_COUNT):
                if self._get_state(i, ctypes.byref(self._state)) == 0:
                    self._index = i
                    return self._state.Gamepad
        return None

    def other_slots(self) -> list[tuple[int, bool]]:
        """Diagnóstico: (ranura, ¿se mueve?) de los demás mandos XInput conectados.

        Solo mira: la ranura que se lee para volar no cambia. Usa su propio buffer, así
        que puede llamarse desde otro hilo (las ranuras vacías tardan en responder)."""
        current = self._index
        if self._get_state is None or current is None:
            return []
        state = XINPUT_STATE()
        found = []
        for i in range(XUSER_MAX_COUNT):
            if i == current or self._get_state(i, ctypes.byref(state)) != 0:
                continue
            g = state.Gamepad
            thumbs = (g.sThumbLX, g.sThumbLY, g.sThumbRX, g.sThumbRY)
            found.append((i, bool(g.wButtons) or any(abs(_norm_thumb(v)) > 0.3 for v in thumbs)))
        return found

    def read_full(self) -> GamepadReading | None:
        with self._lock:
            g = self._poll()
            if g is None:
                return None
            return GamepadReading(
                lx=_norm_thumb(g.sThumbLX),
                ly=_norm_thumb(g.sThumbLY),  # XInput +32767 is already UP
                rx=_norm_thumb(g.sThumbRX),
                ry=_norm_thumb(g.sThumbRY),  # XInput +32767 is already UP
                lt=g.bLeftTrigger / 255.0,
                rt=g.bRightTrigger / 255.0,
                buttons=int(g.wButtons),
                packet=int(self._state.dwPacketNumber),
                slot=self._index,
            )

    def read(self) -> tuple[float, float, float, float] | None:
        r = self.read_full()
        if r is None:
            return None
        return (r.lx, r.ly, r.rx, r.ry)

    def connected(self) -> bool:
        return self.read_full() is not None

    def _set_level(self, idx: int, level: float) -> None:
        if self._set_state is None:
            return
        v = int(max(0.0, min(1.0, level)) * 65535)
        try:
            self._set_state(idx, ctypes.byref(XINPUT_VIBRATION(v, v)))
        except Exception:
            pass

    def rumble(self, strength: float = 0.6, ms: int = 160) -> None:
        """Vibración corta de confirmación (despegue, aterrizaje, avisos)."""
        idx = self._index if self._index is not None else 0
        self._set_level(idx, strength)
        timer = threading.Timer(ms / 1000.0, self._set_level, args=(idx, 0.0))
        timer.daemon = True
        timer.start()

    def rumble_pattern(
        self,
        strength: float = 0.8,
        pulses_ms: tuple[int, ...] = (180, 180),
        gap_ms: int = 120,
        *,
        sleep=None,
    ) -> None:
        """Secuencia de pulsos en un hilo daemon; el patrón anterior se cancela."""
        self._rumble_gen += 1
        token = self._rumble_gen
        idx = self._index if self._index is not None else 0
        wait = sleep or time.sleep
        pulses = tuple(max(0, int(ms)) for ms in pulses_ms)
        if not pulses:
            self._set_level(idx, 0.0)
            return

        def run() -> None:
            try:
                for i, ms in enumerate(pulses):
                    if token != self._rumble_gen:
                        return
                    self._set_level(idx, strength)
                    wait(ms / 1000.0)
                    if token != self._rumble_gen:
                        return
                    if i + 1 < len(pulses):
                        self._set_level(idx, 0.0)
                        wait(gap_ms / 1000.0)
            finally:
                if token == self._rumble_gen:
                    self._set_level(idx, 0.0)

        thread = threading.Thread(target=run, daemon=True, name="rumble-pattern")
        self._rumble_thread = thread
        thread.start()

    def close(self) -> None:
        """Cancela cualquier patrón y deja el motor a cero."""
        self._rumble_gen += 1
        self._set_level(self._index if self._index is not None else 0, 0.0)


# Programas que se quedan el mando de la Legion: Steam Input lo convierte en ratón y
# teclado (el XInput que ve Cometa se queda a cero) y Legion Space tiene modos ratón/FPS.
GAMEPAD_HOGS = {"steam.exe": "Steam"}


def running_gamepad_hogs() -> list[str]:
    """Nombres de los programas de GAMEPAD_HOGS en marcha (vacío fuera de Windows o si falla).

    Tarda ~0,1 s (tasklist): llamar fuera del hilo de la UI."""
    if not _IS_WIN:
        return []
    import subprocess

    try:
        out = subprocess.run(
            ["tasklist", "/FO", "CSV", "/NH"],
            check=False,
            capture_output=True,
            text=True,
            errors="replace",  # un nombre raro en la codepage OEM no debe tapar a Steam
            timeout=5,
            creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0),
        ).stdout.lower()
    except Exception:
        return []
    return [name for exe, name in GAMEPAD_HOGS.items() if f'"{exe}"' in out]


def shutdown_steam() -> bool:
    """Pide a Steam que se cierre (``steam.exe -shutdown``, ruta del registro). False si no se pudo."""
    if not _IS_WIN:
        return False
    import subprocess
    import winreg

    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, r"Software\Valve\Steam") as key:
            exe = str(winreg.QueryValueEx(key, "SteamExe")[0])
        subprocess.Popen([exe, "-shutdown"], creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0))
    except OSError:
        return False
    return True


class NullSticks:
    """Safe no-op stick provider for macOS/headless environments without XInput."""

    index = None

    def other_slots(self) -> list[tuple[int, bool]]:
        return []

    def read_full(self) -> GamepadReading | None:
        return None

    def read(self) -> tuple[float, float, float, float] | None:
        return None

    def connected(self) -> bool:
        return False

    def rumble(self, strength: float = 0.6, ms: int = 160) -> None:
        return

    def rumble_pattern(
        self,
        strength: float = 0.8,
        pulses_ms: tuple[int, ...] = (180, 180),
        gap_ms: int = 120,
        *,
        sleep=None,
    ) -> None:
        return

    def close(self) -> None:
        return


class AllySticks:
    """Cross-platform gamepad wrapper."""

    def __init__(self):
        self._impl = AllySticksWin() if _IS_WIN else NullSticks()

    def read_full(self) -> GamepadReading | None:
        return self._impl.read_full()

    def read(self) -> tuple[float, float, float, float] | None:
        return self._impl.read()

    def connected(self) -> bool:
        return self._impl.connected()

    @property
    def index(self) -> int | None:
        return self._impl.index

    def other_slots(self) -> list[tuple[int, bool]]:
        return self._impl.other_slots()

    def rumble(self, strength: float = 0.6, ms: int = 160) -> None:
        self._impl.rumble(strength, ms)

    def rumble_pattern(
        self,
        strength: float = 0.8,
        pulses_ms: tuple[int, ...] = (180, 180),
        gap_ms: int = 120,
        *,
        sleep=None,
    ) -> None:
        self._impl.rumble_pattern(strength, pulses_ms, gap_ms, sleep=sleep)

    def close(self) -> None:
        self._impl.close()
