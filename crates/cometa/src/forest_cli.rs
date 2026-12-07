//! `cometa forest analizar`: análisis forestal offline (port de `python -m ally_neo.forest`).

use std::path::PathBuf;

use cometa_core::forest;

const USAGE: &str = "\
Uso: cometa forest analizar --rgb <ortofoto> --predicciones <json> --salida <carpeta>
       [--ir <infrarrojo>] [--world <worldfile>] [--nombre <vuelo>] [--min-score 0.30]

Copas, salud (NDVI/ExG relativo) y georreferenciación. Salidas: crowns.csv, summary.json,
vigor.png, analysis.html y crowns.geojson (si hay world file).";

pub fn run(args: &[String]) -> i32 {
    let mut rgb: Option<PathBuf> = None;
    let mut ir: Option<PathBuf> = None;
    let mut world: Option<PathBuf> = None;
    let mut predicciones: Option<PathBuf> = None;
    let mut salida: Option<PathBuf> = None;
    let mut nombre: Option<String> = None;
    let mut min_score = 0.30;
    let mut command = String::new();

    let mut it = args.iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "analizar" => command = "analizar".into(),
            "--rgb" => rgb = it.next().map(PathBuf::from),
            "--ir" => ir = it.next().map(PathBuf::from),
            "--world" => world = it.next().map(PathBuf::from),
            "--predicciones" => predicciones = it.next().map(PathBuf::from),
            "--salida" => salida = it.next().map(PathBuf::from),
            "--nombre" => nombre = it.next().cloned(),
            "--min-score" => {
                min_score = it.next().and_then(|v| v.parse().ok()).unwrap_or(min_score)
            }
            other => {
                eprintln!("forest: opción desconocida: {other}\n{USAGE}");
                return 2;
            }
        }
    }
    if command != "analizar" {
        eprintln!("{USAGE}");
        return 2;
    }
    let (Some(rgb), Some(predicciones), Some(salida)) = (rgb, predicciones, salida) else {
        eprintln!("{USAGE}");
        return 2;
    };
    match forest::analyze_flight(
        &rgb,
        ir.as_deref(),
        world.as_deref(),
        &predicciones,
        min_score,
        nombre.as_deref(),
    ) {
        Ok(analysis) => {
            let stats = &analysis.index_stats;
            println!(
                "Analizados {} árboles en {}",
                analysis.crowns_count, analysis.name
            );
            if let (Some(min), Some(median), Some(max)) = (stats.min, stats.median, stats.max) {
                println!(
                    "Índice {}: min {min:.3} · mediana {median:.3} · max {max:.3}",
                    analysis.health_index.to_uppercase()
                );
            } else {
                println!("Sin valores de índice");
            }
            println!(
                "Vigor: {} bajo · {} medio · {} alto",
                analysis.vigor_counts.0, analysis.vigor_counts.1, analysis.vigor_counts.2
            );
            for item in &analysis.warnings {
                println!("AVISO: {item}");
            }
            match forest::report::write_all(&analysis, &salida) {
                Ok(paths) => {
                    println!("Salidas:");
                    for (key, path) in paths {
                        println!("  {key}: {}", path.display());
                    }
                    0
                }
                Err(e) => {
                    eprintln!("forest: no se pudieron escribir las salidas: {e}");
                    1
                }
            }
        }
        Err(e) => {
            eprintln!("forest: {e}");
            1
        }
    }
}
