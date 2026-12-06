"""Replay de la telemetría CSV: parser y ventana Tk con gráficas de vuelo."""

from __future__ import annotations

import csv
import sys
from pathlib import Path

_FIELDS = {
    "alt_m": "Altitud (m)",
    "batt_soc": "Batería (%)",
    "link_age_ms": "Enlace (ms)",
}


def load_csv(path: str | Path) -> dict[str, list[float]]:
    """Lee el CSV de telemetría y devuelve series numéricas listas para graficar."""
    data: dict[str, list[float]] = {"ts": [], "alt_m": [], "batt_soc": [], "link_age_ms": []}
    target = Path(path)
    try:
        with target.open(newline="", encoding="utf-8") as fh:
            for row in csv.DictReader(fh):
                ts = _num(row.get("ts"))
                if ts is None:
                    continue
                data["ts"].append(ts)
                data["alt_m"].append(_num(row.get("alt_m")) or 0.0)
                data["batt_soc"].append(_num(row.get("batt_soc")) or 0.0)
                data["link_age_ms"].append(_num(row.get("link_age_ms")) or 0.0)
    except (OSError, csv.Error):
        return {"ts": [], "alt_m": [], "batt_soc": [], "link_age_ms": []}
    return data


def _num(value) -> float | None:
    if value in (None, ""):
        return None
    try:
        return float(value)
    except (TypeError, ValueError):
        return None


def open_replay(parent) -> None:
    """Diálogo para elegir un CSV y abrir la ventana de replay."""
    from tkinter import filedialog, messagebox

    from .cred import user_dir

    path = filedialog.askopenfilename(
        parent=parent,
        title="Abrir telemetría CSV",
        initialdir=str(user_dir()),
        filetypes=[("CSV de telemetría", "*.csv"), ("Todos", "*.*")],
    )
    if not path:
        return
    data = load_csv(path)
    if not data["ts"]:
        messagebox.showerror("Replay", "El CSV está vacío o no tiene el formato esperado.")
        return
    ReplayWindow(parent, Path(path).name, data)


class ReplayWindow:
    """Ventana con tres gráficas apiladas (altitud, batería y enlace), con el tema de Cometa."""

    W, H = 900, 560

    def __init__(self, parent, title: str, data: dict[str, list[float]]):
        import tkinter as tk

        from . import ui_theme as th

        self.th = th
        self.top = tk.Toplevel(parent)
        self.top.title(f"Replay — {title}")
        self.top.configure(bg=th.G0)
        self.canvas = tk.Canvas(self.top, width=self.W, height=self.H, bg=th.G0, highlightthickness=0)
        self.canvas.pack()
        self._draw(data)
        th.TouchButton(
            self.top, "CERRAR", self.top.destroy, kind="ghost", width=140, height=44, size=11
        ).pack(pady=(0, 14))

    def _draw(self, data: dict[str, list[float]]) -> None:
        ts = data["ts"]
        if not ts:
            return
        x0, width = 30, self.W - 60
        h = 150
        gap = 22
        y = 30
        for field in ("alt_m", "batt_soc", "link_age_ms"):  # una sola tinta: el color no significa nada aquí
            self._series(x0, y, width, h, ts, data[field], self.th.BLU, _FIELDS[field])
            y += h + gap

    def _series(self, x0, y0, w, h, xs, ys, color, title) -> None:
        th = self.th
        c = self.canvas
        th.round_rect(c, x0, y0, x0 + w, y0 + h, 10, outline=th.G2, fill=th.G1)
        if not ys:
            c.create_text(x0 + w / 2, y0 + h / 2, text=f"{title}: sin datos", fill=th.MUT, font=th.ui(10))
            return
        lo, hi = min(ys), max(ys)
        if hi - lo < 1e-9:
            hi = lo + 1.0
        t0, t1 = xs[0], xs[-1] if xs[-1] > xs[0] else xs[0] + 1.0
        n = len(ys)
        points: list[float] = []
        step = max(1, n // 1200)  # no dibujar más de ~1200 puntos
        top, bottom = y0 + 26, y0 + h - 24  # deja sitio al título y al pie
        for i in range(0, n, step):
            px = x0 + 12 + (xs[i] - t0) / (t1 - t0) * (w - 24)
            py = bottom - (ys[i] - lo) / (hi - lo) * (bottom - top)
            points += [px, py]
        if len(points) >= 4:
            c.create_line(*points, fill=color, width=2)
        c.create_text(x0 + 14, y0 + 14, text=title, fill=th.TXT, anchor="w", font=th.head(11))
        c.create_text(
            x0 + w - 14,
            y0 + 14,
            text=f"máx {hi:.1f} · mín {lo:.1f}",
            fill=th.MUT,
            anchor="e",
            font=th.mono(10),
        )
        c.create_text(
            x0 + w - 14,
            y0 + h - 12,
            text=f"{t1 - t0:.1f} s · {n} muestras",
            fill=th.MUT,
            anchor="e",
            font=th.mono(10),
        )


if __name__ == "__main__":
    import tkinter as tk

    root = tk.Tk()
    root.withdraw()
    open_replay(root)
    root.mainloop()
    del sys
