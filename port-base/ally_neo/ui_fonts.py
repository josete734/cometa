"""Carga privada de Geist y elección de familias con respaldo.

Los TTF viajan en el paquete (``src/ally_neo/fonts`` o ``_MEIPASS/ally_neo/fonts``),
así que la app usa Geist en Windows sin instalarla y los tests pueden medir con PIL
aunque Tk no la vea (Mac, CI).
"""

from __future__ import annotations

import ctypes
import sys
from pathlib import Path

GEIST_REGULAR = "Geist-Regular.ttf"
GEIST_FILES = (
    "Geist-Regular.ttf",
    "Geist-Medium.ttf",
    "Geist-SemiBold.ttf",
    "Geist-Bold.ttf",
)
MONO_FILES = (
    "GeistMono-Regular.ttf",
    "GeistMono-Medium.ttf",
    "GeistMono-SemiBold.ttf",
)
LICENCE = "OFL.txt"
FR_PRIVATE = 0x10


def font_dir() -> Path:
    """Carpeta de fuentes, también dentro del `.exe` de PyInstaller."""
    base = getattr(sys, "_MEIPASS", None)
    if base:
        bundled = Path(base) / "ally_neo" / "fonts"
        if bundled.is_dir():
            return bundled
    return Path(__file__).with_name("fonts")


def font_files() -> list[Path]:
    """TTF y licencia que deberían existir; solo devuelve los presentes."""
    directory = font_dir()
    names = (*GEIST_FILES, *MONO_FILES, LICENCE)
    return [directory / name for name in names if (directory / name).is_file()]


def load_private(add=None) -> int:
    """Registra los TTF solo para el proceso actual (FR_PRIVATE).

    ``add`` es ``AddFontResourceExW`` inyectable para los tests. Fuera de Windows
    devuelve 0 sin tocar ctypes.
    """
    if sys.platform != "win32":
        return 0
    if add is None:
        try:
            add = ctypes.windll.gdi32.AddFontResourceExW
        except Exception:
            return 0
    loaded = 0
    for path in font_files():
        if path.suffix.lower() != ".ttf":
            continue
        try:
            if add(str(path), FR_PRIVATE, None):
                loaded += 1
        except Exception:
            continue
    return loaded


def pick(families: set[str]) -> dict:
    """Familia efectiva para UI, semibold y mono, con respaldo en el sistema."""

    def first(*names: str) -> str | None:
        return next((name for name in names if name in families), None)

    ui = first("Geist", "Segoe UI Variable", "Segoe UI", "Helvetica Neue", "Helvetica", "DejaVu Sans")
    ui = ui or "TkDefaultFont"
    if ui == "Geist":
        # En Windows Tk puede exponer los pesos como estilos de «Geist», no como familias.
        semibold = first("Geist SemiBold", "Geist") or ui
    else:
        semibold = first("Segoe UI Semibold") or ui
    mono = first("Geist Mono", "Cascadia Mono", "Cascadia Code", "Consolas", "Menlo", "DejaVu Sans Mono")
    mono = mono or "TkFixedFont"
    path = font_dir() / GEIST_REGULAR
    return {
        "ui": ui,
        "ui_semibold": semibold,
        "mono": mono,
        "geist": ui == "Geist",
        "path": str(path) if path.is_file() else None,
    }
