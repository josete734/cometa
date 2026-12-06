"""CLI del sistema forestal: `python -m ally_neo.forest analizar ...`."""

from __future__ import annotations

import argparse
from pathlib import Path

from .analysis import analyze_flight
from .report import write_all


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        prog="python -m ally_neo.forest",
        description="Análisis forestal por árbol: copas, salud y georreferenciación.",
    )
    sub = parser.add_subparsers(dest="command", required=True)
    analyze = sub.add_parser("analizar", help="Analiza una ortofoto y genera el registro por árbol.")
    analyze.add_argument("--rgb", required=True, type=Path, help="Ortofoto RGB (PNG/TIF).")
    analyze.add_argument("--ir", type=Path, help="Ortofoto infrarroja en falso color (opcional).")
    analyze.add_argument("--world", type=Path, help="World file (.pgw/.jgw/.tfw). Se autodetecta.")
    analyze.add_argument("--predicciones", type=Path, help="JSON de detecciones de copas.")
    analyze.add_argument(
        "--detector",
        choices=("predicciones", "deepforest"),
        default="predicciones",
        help="Fuente de detecciones. deepforest requiere la dependencia opcional.",
    )
    analyze.add_argument("--salida", required=True, type=Path, help="Carpeta de salida.")
    analyze.add_argument("--nombre", help="Nombre del vuelo/análisis.")
    analyze.add_argument("--min-score", type=float, default=0.30, help="Umbral de detección.")
    return parser


def main(argv: list[str] | None = None) -> int:
    args = build_parser().parse_args(argv)
    if args.command == "analizar":
        analysis = analyze_flight(
            rgb_path=args.rgb,
            ir_path=args.ir,
            world_path=args.world,
            predictions_path=args.predicciones,
            min_score=args.min_score,
            name=args.nombre,
            detector=args.detector,
        )
        paths = write_all(analysis, args.salida)
        stats = analysis.stats
        index = stats["index_stats"]
        print(f"Analizados {stats['crowns']} árboles en {analysis.name}")
        print(
            f"Índice {stats['health_index'].upper()}: "
            f"min {index['min']:.3f} · mediana {index['median']:.3f} · max {index['max']:.3f}"
            if index["median"] is not None
            else "Sin valores de índice"
        )
        print(
            f"Vigor: {stats['vigor_counts']['bajo']} bajo · "
            f"{stats['vigor_counts']['medio']} medio · "
            f"{stats['vigor_counts']['alto']} alto"
        )
        for item in analysis.warnings:
            print(f"AVISO: {item}")
        print("Salidas:")
        for key, path in paths.items():
            print(f"  {key}: {path}")
    return 0
