//! Integración forestal con los datos reales de Almoster (si están en disco).
//! Oráculo: el Python original da 24 copas y vigor 6/12/6; CSV y GeoJSON coinciden.

use std::path::PathBuf;

use cometa_core::forest;

fn almoster() -> Option<PathBuf> {
    let dir = std::env::var_os("COMETA_FOREST_ALMOSTER")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("data/forestal/almoster"));
    dir.join("prueba-a/zona-a-color.png")
        .exists()
        .then_some(dir)
}

#[test]
fn almoster_zone_a_matches_the_python_original() {
    let Some(data) = almoster() else {
        eprintln!("sin datos de Almoster: test omitido");
        return;
    };
    let analysis = forest::analyze_flight(
        &data.join("prueba-a/zona-a-color.png"),
        Some(&data.join("prueba-infrarrojo/zona-a-infrarrojo.png")),
        None,
        &data.join("prueba-a/predicciones-x1.json"),
        0.30,
        Some("almoster-a"),
    )
    .expect("análisis de Almoster");

    assert_eq!(analysis.crowns_count, 24);
    assert_eq!(analysis.vigor_counts, (6, 12, 6));
    assert!(analysis.with_geo);
    assert!(analysis.crowns.iter().all(|c| c.polygon.is_some()));
    assert!((analysis.mean_detection_score - 0.3989).abs() < 0.01);

    let out = std::env::temp_dir().join(format!("cometa-forest-it-{}", std::process::id()));
    let paths = forest::report::write_all(&analysis, &out).expect("salidas");
    assert!(paths["csv"].exists());
    assert!(paths["geojson"].exists());
    assert!(paths["html"].exists());
    assert!(paths["vigor_png"].exists());

    let csv = std::fs::read_to_string(&paths["csv"]).unwrap();
    assert_eq!(csv.lines().count(), 25); // cabecera + 24 copas
    let geojson: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&paths["geojson"]).unwrap()).unwrap();
    assert_eq!(geojson["features"].as_array().unwrap().len(), 24);
    let html = std::fs::read_to_string(&paths["html"]).unwrap();
    assert!(html.to_lowercase().contains("salud"));
    std::fs::remove_dir_all(&out).ok();
}
