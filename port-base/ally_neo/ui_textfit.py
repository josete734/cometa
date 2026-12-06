"""Ajuste de texto medido: encoger, envolver y abreviar (Tarea 2 de 1.7.0).

Todo el módulo es puro: recibe un ``measure(texto, tamaño) -> ancho`` inyectable.
En producción se usa ``make_pil_measure`` sobre el TTF de Geist empaquetado, así
que la medida no depende de que Tk vea la fuente (Mac, CI) ni de la escala DPI.
"""

from __future__ import annotations

from collections.abc import Callable, Iterable
from dataclasses import dataclass
from functools import lru_cache
from pathlib import Path

Measure = Callable[[str, int], int]


@dataclass(frozen=True)
class Fit:
    lines: tuple[str, ...]
    size: int
    abbreviated: bool
    fits: bool


@lru_cache(maxsize=64)
def _font(path: str, size: int):
    from PIL import ImageFont

    return ImageFont.truetype(path, size)


def pil_measure(path: Path, size: int, text: str) -> int:
    """Anchura real de ``text`` con el TTF en ``size`` píxeles."""
    return int(_font(str(path), int(size)).getlength(text))


def make_pil_measure(path: Path, margin: float = 0.03) -> Measure:
    """Medidor inyectable con margen de seguridad (3 % por defecto)."""

    def measure(text: str, size: int) -> int:
        return int(pil_measure(path, size, text) * (1.0 + margin))

    return measure


def wrap_by_measure(measure: Measure, text: str, size: int, width: int) -> list[str]:
    """Corta por palabras usando la medida real; nunca por número de caracteres."""
    words = text.split()
    if not words:
        return []
    lines: list[str] = []
    current = ""
    for word in words:
        candidate = f"{current} {word}" if current else word
        if not current or measure(candidate, size) <= width:
            current = candidate
        else:
            lines.append(current)
            current = word
    if current:
        lines.append(current)
    return lines


def _single_line_size(measure: Measure, text: str, width: int, sizes: Iterable[int]) -> int | None:
    for size in sizes:
        if measure(text, size) <= width:
            return size
    return None


def _wrapped(measure: Measure, text: str, width: int, sizes: tuple[int, ...], max_lines: int) -> Fit | None:
    if max_lines <= 1:
        return None
    smallest = sizes[-1]
    lines = wrap_by_measure(measure, text, smallest, width)
    if len(lines) <= max_lines and all(measure(line, smallest) <= width for line in lines):
        return Fit(tuple(lines), smallest, False, True)
    return None


def fit_text(
    measure: Measure,
    text: str,
    *,
    width: int,
    sizes: tuple[int, ...],
    max_lines: int = 1,
    abbreviations: Iterable[tuple[str, str]] = (),
) -> Fit:
    """Mayor tamaño que cabe; luego dos líneas al mínimo; luego abreviaturas."""
    if not sizes:
        raise ValueError("sizes no puede estar vacío")
    size = _single_line_size(measure, text, width, sizes)
    if size is not None:
        return Fit((text,), size, False, True)
    wrapped = _wrapped(measure, text, width, sizes, max_lines)
    if wrapped is not None:
        return wrapped
    abbr = text
    for long, short in abbreviations:
        abbr = abbr.replace(long, short)
    if abbr != text:
        size = _single_line_size(measure, abbr, width, sizes)
        if size is not None:
            return Fit((abbr,), size, True, True)
        wrapped = _wrapped(measure, abbr, width, sizes, max_lines)
        if wrapped is not None:
            return Fit(wrapped.lines, wrapped.size, True, True)
    return Fit((text,), sizes[-1], False, False)
