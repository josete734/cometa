"""Diagnóstico del mando de la Legion Go: lee su interfaz HID de fabricante, solo para mirar.

Los mandos de la Legion Go llegan a Windows dos veces: como mando XInput (lo que usa Cometa
para volar) y por una interfaz propia de Lenovo (usage page 0xFFA0) que informa siempre de los
sticks, también cuando Legion Space o el firmware los tienen haciendo de ratón o teclado y
XInput llega a cero. Comparar las dos dice si el mando está roto o «mudo».

Esto NUNCA es una entrada de vuelo: el mapa de bytes sale de la observación de un informe en
reposo y del proyecto hhd, y no se ha verificado stick a stick.
"""

from __future__ import annotations

import ctypes
import sys
import threading
import time

MOVE_THRESHOLD = 0x28  # desviación del centro (0x80) que cuenta como «lo está moviendo»: un 31 %
MUTE_AFTER_S = 0.5  # movimiento sostenido con XInput a cero antes de avisar
MUTE_HOLD_S = 10.0  # el aviso sigue este rato tras soltar: da tiempo a leerlo
_STICKS_AT = {0x04: 12, 0x74: 14}  # ID de informe → byte de ls_x (siguen ls_y, rs_x, rs_y)
_VENDOR_PAGE = 0xFFA0
_RETRY_S = 5.0


def parse_sticks(data: bytes) -> tuple[int, int, int, int] | None:
    """(ls_x, ls_y, rs_x, rs_y) en crudo, con el centro en 0x80; None si no es un informe conocido."""
    at = _STICKS_AT.get(data[0]) if data else None
    if at is None or len(data) < at + 4:
        return None
    return (data[at], data[at + 1], data[at + 2], data[at + 3])


def sticks_moved(data: bytes) -> bool:
    sticks = parse_sticks(data)
    return sticks is not None and any(abs(v - 0x80) > MOVE_THRESHOLD for v in sticks)


class MuteWatch:
    """«Mudo»: los sticks se mueven según el HID y XInput sigue a cero."""

    def __init__(self) -> None:
        self._since: float | None = None
        self._until = float("-inf")

    def update(self, *, hid_moved: bool, xinput_idle: bool, now: float) -> bool:
        if not xinput_idle:  # XInput responde: no hay nada que avisar
            self._since = None
            self._until = float("-inf")
            return False
        if hid_moved:
            if self._since is None:
                self._since = now
            if now - self._since >= MUTE_AFTER_S:
                self._until = now + MUTE_HOLD_S
        else:
            self._since = None
        return now < self._until


class LegionHid:
    """Hilo que lee la interfaz de fabricante y recuerda cuándo se movió un stick por última vez."""

    def __init__(self) -> None:
        self._last_move: float | None = None
        self._status = "no disponible"
        if sys.platform == "win32":
            self._status = "sin interfaz"
            threading.Thread(target=self._run, name="legion-hid", daemon=True).start()

    def moved(self, now: float | None = None, window: float = 0.3) -> bool:
        """¿Se ha movido algún stick en los últimos `window` segundos (reloj monotónico)?"""
        last = self._last_move
        return last is not None and (time.monotonic() if now is None else now) - last <= window

    def status(self) -> str:
        return self._status

    def _run(self) -> None:
        while True:
            try:
                self._read_until_gone()
            except Exception as exc:  # un diagnóstico no puede tumbar la app
                self._status = f"error: {type(exc).__name__}"
            time.sleep(_RETRY_S)

    def _read_until_gone(self) -> None:
        opened = _open_vendor_interface()
        if opened is None:
            self._status = "sin interfaz"
            return
        handle, size = opened
        kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
        kernel32.ReadFile.argtypes = [
            ctypes.c_void_p,
            ctypes.c_void_p,
            ctypes.c_uint32,
            ctypes.POINTER(ctypes.c_uint32),
            ctypes.c_void_p,
        ]
        kernel32.CloseHandle.argtypes = [ctypes.c_void_p]
        buf = ctypes.create_string_buffer(size)
        got = ctypes.c_uint32()
        try:
            while kernel32.ReadFile(handle, buf, size, ctypes.byref(got), None):
                data = buf.raw[: got.value]
                known = parse_sticks(data) is not None
                self._status = f"leyendo (informe 0x{data[0]:02X})" if known else "informe desconocido"
                if sticks_moved(data):
                    self._last_move = time.monotonic()
        finally:
            kernel32.CloseHandle(handle)
        self._status = "sin interfaz"


def selftest_line() -> str:
    """Estado de la interfaz para `--selftest`: se abre y se cierra, sin leer."""
    if sys.platform != "win32":
        return "HID Legion: n/d"
    try:
        opened = _open_vendor_interface()
        if opened is None:
            return "HID Legion: sin interfaz"
        ctypes.WinDLL("kernel32").CloseHandle(ctypes.c_void_p(opened[0]))
        return f"HID Legion: interfaz de {opened[1]} bytes"
    except Exception as exc:
        return f"HID Legion: error {type(exc).__name__}"


def _open_vendor_interface() -> tuple[int, int] | None:
    """(handle, tamaño del informe) de la interfaz 0xFFA0 de un mando Lenovo 17EF:61Ex, o None."""
    from ctypes import wintypes

    class Guid(ctypes.Structure):
        _fields_ = (
            ("d1", ctypes.c_uint32),
            ("d2", ctypes.c_uint16),
            ("d3", ctypes.c_uint16),
            ("d4", ctypes.c_ubyte * 8),
        )

    class Interface(ctypes.Structure):
        _fields_ = (
            ("size", wintypes.DWORD),
            ("guid", Guid),
            ("flags", wintypes.DWORD),
            ("reserved", ctypes.c_void_p),
        )

    hid = ctypes.WinDLL("hid")
    setupapi = ctypes.WinDLL("setupapi")
    kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
    setupapi.SetupDiGetClassDevsW.restype = ctypes.c_void_p
    setupapi.SetupDiGetClassDevsW.argtypes = [
        ctypes.POINTER(Guid),
        ctypes.c_wchar_p,
        ctypes.c_void_p,
        wintypes.DWORD,
    ]
    setupapi.SetupDiEnumDeviceInterfaces.argtypes = [
        ctypes.c_void_p,
        ctypes.c_void_p,
        ctypes.POINTER(Guid),
        wintypes.DWORD,
        ctypes.POINTER(Interface),
    ]
    setupapi.SetupDiGetDeviceInterfaceDetailW.argtypes = [
        ctypes.c_void_p,
        ctypes.POINTER(Interface),
        ctypes.c_void_p,
        wintypes.DWORD,
        ctypes.POINTER(wintypes.DWORD),
        ctypes.c_void_p,
    ]
    setupapi.SetupDiDestroyDeviceInfoList.argtypes = [ctypes.c_void_p]
    kernel32.CreateFileW.restype = ctypes.c_void_p
    kernel32.CreateFileW.argtypes = [
        ctypes.c_wchar_p,
        wintypes.DWORD,
        wintypes.DWORD,
        ctypes.c_void_p,
        wintypes.DWORD,
        wintypes.DWORD,
        ctypes.c_void_p,
    ]
    kernel32.CloseHandle.argtypes = [ctypes.c_void_p]
    hid.HidD_GetPreparsedData.argtypes = [ctypes.c_void_p, ctypes.POINTER(ctypes.c_void_p)]
    hid.HidD_FreePreparsedData.argtypes = [ctypes.c_void_p]
    hid.HidP_GetCaps.argtypes = [ctypes.c_void_p, ctypes.c_void_p]
    invalid = ctypes.c_void_p(-1).value

    guid = Guid()
    hid.HidD_GetHidGuid(ctypes.byref(guid))
    devices = setupapi.SetupDiGetClassDevsW(ctypes.byref(guid), None, None, 0x12)  # PRESENT | INTERFACE
    if devices in (None, invalid):
        return None
    try:
        index = 0
        while True:
            iface = Interface()
            iface.size = ctypes.sizeof(Interface)
            if not setupapi.SetupDiEnumDeviceInterfaces(devices, None, ctypes.byref(guid), index, iface):
                return None
            index += 1
            needed = wintypes.DWORD()
            setupapi.SetupDiGetDeviceInterfaceDetailW(devices, iface, None, 0, ctypes.byref(needed), None)
            if needed.value < 8:
                continue
            detail = ctypes.create_string_buffer(needed.value)
            # cbSize de SP_DEVICE_INTERFACE_DETAIL_DATA_W: 8 en 64 bits, 6 en 32.
            cb_size = 8 if ctypes.sizeof(ctypes.c_void_p) == 8 else 6
            ctypes.cast(detail, ctypes.POINTER(wintypes.DWORD))[0] = cb_size
            if not setupapi.SetupDiGetDeviceInterfaceDetailW(devices, iface, detail, needed, None, None):
                continue
            path = ctypes.wstring_at(ctypes.addressof(detail) + 4)
            if "vid_17ef&pid_61e" not in path.lower():
                continue
            handle = kernel32.CreateFileW(path, 0x80000000, 3, None, 3, 0, None)  # lectura, compartido
            if handle in (None, invalid):
                continue
            caps = (ctypes.c_ushort * 32)()  # HIDP_CAPS: Usage, UsagePage, InputReportByteLength…
            parsed = ctypes.c_void_p()
            if hid.HidD_GetPreparsedData(handle, ctypes.byref(parsed)):
                hid.HidP_GetCaps(parsed, caps)
                hid.HidD_FreePreparsedData(parsed)
            if caps[1] == _VENDOR_PAGE and caps[2] > 0:
                return handle, int(caps[2])
            kernel32.CloseHandle(handle)
    finally:
        setupapi.SetupDiDestroyDeviceInfoList(devices)
