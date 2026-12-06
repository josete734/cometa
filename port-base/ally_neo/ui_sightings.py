"""Dock de avistamientos: lista, detalle, GPS y carpeta (Tarea 12a de 1.7.0)."""

from __future__ import annotations

import os
import subprocess
import sys
import tkinter as tk
from collections.abc import Callable
from pathlib import Path

from . import ui_theme as th
from .sightings import Sighting

ROW_H = 84
MINI_W, MINI_H = 88, 56


def gps_text(lat: float | None, lon: float | None) -> str:
    """``40,123456 N · 3,123456 O`` (coma decimal, como el resto de la app)."""
    if lat is None or lon is None:
        return "sin GPS"
    ns = "N" if lat >= 0 else "S"
    ew = "E" if lon >= 0 else "O"
    return f"{abs(lat):.6f} {ns} · {abs(lon):.6f} {ew}".replace(".", ",")


def _default_opener(path: Path) -> None:
    if sys.platform == "win32":
        os.startfile(str(path))  # type: ignore[attr-defined]
    else:
        subprocess.Popen(["open", str(path)])


class SightingsDock(tk.Canvas):
    """Panel de avistamientos: filas de 84 px con miniatura y detalle con acciones."""

    def __init__(
        self,
        parent: tk.Misc,
        *,
        on_back: Callable[[], None] | None = None,
        on_error: Callable[[str], None] | None = None,
        opener: Callable[[Path], None] | None = None,
    ):
        super().__init__(parent, bg=th.G0, highlightthickness=0, bd=0)
        self._items: list[Sighting] = []
        self._index = 0
        self._detail = False
        self._offset = 0
        self._on_back = on_back
        self._on_error = on_error
        self._opener = opener or _default_opener
        self._mini_cache: dict[Path, tk.PhotoImage] = {}
        self._photo_cache: dict[tuple, tk.PhotoImage] = {}
        self._hit: dict[str, tuple[int, int, int, int]] = {}
        self.bind("<Button-1>", self._click)
        self.bind("<MouseWheel>", self._wheel)
        self.bind("<Button-4>", lambda _e: self.scroll(-1))
        self.bind("<Button-5>", lambda _e: self.scroll(1))
        self.bind("<Configure>", lambda _e: self._draw())
        self._draw()

    @property
    def row_height(self) -> int:
        return ROW_H

    @property
    def items(self) -> list[Sighting]:
        return list(self._items)

    @property
    def selected(self) -> Sighting | None:
        return self._items[self._index] if self._items else None

    @property
    def detail(self) -> bool:
        return self._detail

    def refresh(self, items: list[Sighting]) -> None:
        self._items = list(items)
        self._index = max(0, min(self._index, len(self._items) - 1))
        self._offset = max(0, min(self._offset, self._limit()))
        self._draw()

    def select(self, index: int) -> None:
        if not self._items:
            return
        self._index = max(0, min(index, len(self._items) - 1))
        top = self._index * ROW_H  # la fila elegida, siempre a la vista: la cruceta no mueve la rueda
        self._offset = max(top + ROW_H - self._room(), min(self._offset, top))
        self._draw()

    def select_id(self, sighting_id: int) -> None:
        for index, item in enumerate(self._items):
            if item.id == sighting_id:
                self.select(index)
                return

    def move(self, delta: int) -> None:
        if self._detail:
            return
        self.select(self._index + delta)

    def open_detail(self) -> None:
        if self._items:
            self._detail = True
            self._draw()

    def back(self) -> None:
        if self._detail:
            self._detail = False
            self._draw()
            return
        if self._on_back is not None:
            self._on_back()

    def scroll(self, steps: int) -> None:
        self._offset = max(0, min(self._limit(), self._offset + steps * ROW_H))
        self._draw()

    def copy_gps(self) -> str:
        item = self.selected
        text = gps_text(item.lat, item.lon) if item is not None else "sin GPS"
        try:
            self.clipboard_clear()
            self.clipboard_append(text)
        except tk.TclError:
            pass
        return text

    def open_folder(self) -> None:
        folder = self._items[0].png.parent if self._items else None
        if folder is None:
            return
        try:
            self._opener(folder)
        except Exception as exc:
            if self._on_error is not None:
                self._on_error(f"No se pudo abrir la carpeta: {exc}")

    # ---- dibujo -------------------------------------------------------------
    # Todo se dibuja en píxeles de diseño y al final se escala el lienzo entero (HiDPI).
    def _height(self) -> int:
        return round(self.winfo_height() / th.SCALE) if self.winfo_height() > 1 else 560

    def _room(self) -> int:
        """Alto útil de la lista: sin la cabecera (64) ni la banda de botones de abajo (64)."""
        return max(ROW_H, self._height() - 128)

    def _limit(self) -> int:
        return max(0, len(self._items) * ROW_H - self._room())

    def _width(self) -> int:
        return round(self.winfo_width() / th.SCALE) if self.winfo_width() > 1 else 420

    def _draw(self) -> None:
        self.delete("all")
        self._hit = {}
        w, h = self._width(), self._height()
        self.create_text(16, 22, text="AVISTAMIENTOS", anchor="w", fill=th.TXT, font=th.head(15))
        self.create_text(
            16, 46, text=f"{len(self._items)} guardados", anchor="w", fill=th.MUT, font=th.mono(11)
        )
        self._button(w - 104, 12, 88, 36, "CERRAR", "close")
        self.create_line(0, 64, w, 64, fill=th.G2)
        if self._detail:
            self._draw_detail(w, h)
        else:
            self._draw_list(w, h)
        if th.SCALE != 1.0:
            self.scale("all", 0, 0, th.SCALE, th.SCALE)

    def _draw_list(self, w: int, h: int) -> None:
        if not self._items:
            self.create_text(
                w / 2, h / 2, text="Sin avistamientos todavía", fill=th.MUT, font=th.ui(13), anchor="center"
            )
            self._button(w / 2 - 60, h / 2 + 30, 120, 44, "VOLVER", "back")
            return
        top = 64
        row_h = ROW_H
        first = self._offset // row_h
        visible = (h - top) // row_h + 1
        for index in range(first, min(len(self._items), first + visible)):
            item = self._items[index]
            y = top + index * row_h - self._offset
            if y + row_h <= top or y >= h:
                continue
            if item.id == self.selected.id:  # fila seleccionada
                self.create_rectangle(8, y + 4, w - 8, y + row_h - 4, fill=th.G4, outline="")
            self._mini(item, 16, y + 14)
            self.create_text(116, y + 24, anchor="w", text=f"#{item.id:03d}", fill=th.TXT, font=th.head(15))
            self.create_text(116, y + 46, anchor="w", text=item.ts, fill=th.MUT, font=th.mono(11))
            detail = f"{item.conf * 100:.0f} %"
            if item.height_m is not None:
                detail += f" · {item.height_m:.0f} m"
            if item.lat is not None:
                detail += " · GPS ✓"
            self.create_text(116, y + 64, anchor="w", text=detail, fill=th.MUT, font=th.mono(11))
            self._hit[f"row:{index}"] = (8, y + 4, w - 16, row_h - 8)
        self._button(w - 104, h - 56, 88, 40, "ABRIR", "open")
        self._button(16, h - 56, 88, 40, "CERRAR", "close")

    def _draw_detail(self, w: int, h: int) -> None:
        item = self.selected
        if item is None:
            self._draw_list(w, h)
            return
        self.create_text(
            16, 86, anchor="w", text=f"#{item.id:03d} · {item.ts}", fill=th.TXT, font=th.head(15)
        )
        self._photo(item, 16, 104, w - 32, max(120, h - 300))
        y = h - 190
        height = f"{item.height_m:.0f}" if item.height_m is not None else "—"
        self.create_text(16, y, anchor="w", text=gps_text(item.lat, item.lon), fill=th.TXT, font=th.mono(14))
        self.create_text(
            16,
            y + 24,
            anchor="w",
            text=f"{item.conf * 100:.0f} % · {height} m · {item.source}",
            fill=th.MUT,
            font=th.mono(12),
        )
        self._button(16, h - 56, 150, 40, "COPIAR GPS", "copy")
        self._button(176, h - 56, 170, 40, "ABRIR CARPETA", "folder")
        self._button(w - 104, h - 56, 88, 40, "VOLVER", "back")

    def _mini(self, item: Sighting, x: int, y: int) -> None:
        photo = self._mini_cache.get(item.mini)
        if photo is None:
            photo = self._load(item.mini, th.S(MINI_W), th.S(MINI_H))
            if photo is None:
                return
            self._mini_cache[item.mini] = photo
        self.create_image(x, y, image=photo, anchor="nw")

    def _load(self, path: Path, w: int, h: int):
        """Imagen reducida a w×h píxeles reales con Lanczos (el subsample de Tk pixela)."""
        try:
            from PIL import Image, ImageTk

            with Image.open(path) as src:
                im = src.convert("RGB")
                im.thumbnail((max(1, w), max(1, h)), Image.Resampling.LANCZOS)
                return ImageTk.PhotoImage(im, master=self)
        except Exception:
            return None

    def _photo(self, item: Sighting, x: int, y: int, w: int, h: int) -> None:
        key = (item.png, w, h)  # el hueco cambia con la ventana
        photo = self._photo_cache.get(key)
        if photo is None:
            photo = self._load(item.png, th.S(w), th.S(h))
            if photo is None:
                return
            self._photo_cache = {key: photo}  # solo la foto abierta: son varios MB
        self.create_image(x + w / 2, y + h / 2, image=photo, anchor="center")

    def _button(self, x: float, y: float, w: int, h: int, text: str, name: str) -> None:
        th.round_rect(self, x, y, x + w, y + h, th.RADIUS, fill=th.G1, outline=th.LINE)
        self.create_text(x + w / 2, y + h / 2, text=text, fill=th.TXT, font=th.head(12))
        self._hit[name] = (int(x), int(y), w, h)

    def _click(self, event) -> None:
        ex, ey = event.x / th.SCALE, event.y / th.SCALE
        for name, (x, y, w, h) in self._hit.items():
            if x <= ex <= x + w and y <= ey <= y + h:
                if name.startswith("row:"):
                    self.select(int(name.split(":")[1]))
                elif name == "close":
                    self.back()
                elif name == "open":
                    self.open_detail()
                elif name == "copy":
                    self.copy_gps()
                elif name == "folder":
                    self.open_folder()
                elif name == "back":
                    self.back()
                return

    def _wheel(self, event) -> None:
        self.scroll(-1 if event.delta > 0 else 1)
