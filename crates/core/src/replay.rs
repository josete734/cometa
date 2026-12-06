//! Replay de la telemetría CSV: parser de series para las gráficas de vuelo.
//! Port de la parte pura de `ally_neo/replay.py` (la ventana Tk la pone la UI egui).

use std::path::Path;

#[derive(Debug, Default, Clone)]
pub struct ReplayData {
    pub ts: Vec<f64>,
    pub alt_m: Vec<f64>,
    pub batt_soc: Vec<f64>,
    pub link_age_ms: Vec<f64>,
}

impl ReplayData {
    pub fn is_empty(&self) -> bool {
        self.ts.is_empty()
    }
}

fn num(value: Option<&str>) -> Option<f64> {
    let v = value?.trim();
    if v.is_empty() {
        return None;
    }
    v.parse::<f64>().ok()
}

/// Lee el CSV de telemetría y devuelve series numéricas listas para graficar.
pub fn load_csv(path: impl AsRef<Path>) -> ReplayData {
    let mut data = ReplayData::default();
    let Ok(text) = std::fs::read_to_string(path.as_ref()) else {
        return data;
    };
    let mut lines = text.lines();
    let Some(header) = lines.next() else {
        return data;
    };
    let cols: Vec<&str> = header.split(',').collect();
    let idx = |name: &str| cols.iter().position(|c| c.trim() == name);
    let (i_ts, i_alt, i_soc, i_link) =
        (idx("ts"), idx("alt_m"), idx("batt_soc"), idx("link_age_ms"));
    let Some(i_ts) = i_ts else { return data };
    for line in lines {
        let fields: Vec<&str> = line.split(',').collect();
        let get = |i: Option<usize>| i.and_then(|i| fields.get(i)).copied();
        let Some(ts) = num(get(Some(i_ts))) else {
            continue;
        };
        data.ts.push(ts);
        data.alt_m.push(num(get(i_alt)).unwrap_or(0.0));
        data.batt_soc.push(num(get(i_soc)).unwrap_or(0.0));
        data.link_age_ms.push(num(get(i_link)).unwrap_or(0.0));
    }
    data
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_series_with_gaps() {
        let dir = std::env::temp_dir().join(format!("cometa-replay-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("t.csv");
        std::fs::write(
            &p,
            "ts,alt_m,batt_soc,link_age_ms\n100.0,12.4,62,12\n100.2,,61,\n100.4,13.0,60,20\nbasura\n",
        )
        .unwrap();
        let d = load_csv(&p);
        assert_eq!(d.ts, vec![100.0, 100.2, 100.4]);
        assert_eq!(d.alt_m, vec![12.4, 0.0, 13.0]);
        assert_eq!(d.batt_soc, vec![62.0, 61.0, 60.0]);
        assert_eq!(d.link_age_ms, vec![12.0, 0.0, 20.0]);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn missing_file_is_empty() {
        assert!(load_csv("/no/existe.csv").is_empty());
    }
}
