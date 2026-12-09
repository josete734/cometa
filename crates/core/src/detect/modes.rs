//! Modos de detección: agrupan qué se busca y qué motor lo hace.
//!
//! Investigación de UX (Frigate, Blue Iris, Axis, DeepStack, Scrypted): todos
//! ponen **la tarea delante y el modelo detrás**. Ninguno expone "modelo ONNX"
//! en primera línea, y Scrypted probó detector-por-cámara y lo retiró por
//! confuso. Por eso aquí el piloto elige un MODO (qué busca) y el motor queda
//! en «Avanzado».

/// Qué busca el piloto. El modo predefine clases mostradas y motor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum DetectMode {
    /// Fauna, personas y vehículos: lo de volar.
    #[default]
    Surveillance,
    /// Inventario de árboles (copas y especie).
    Census,
    /// Fuego y humo.
    Fire,
}

impl DetectMode {
    pub const ALL: [DetectMode; 3] = [
        DetectMode::Surveillance,
        DetectMode::Census,
        DetectMode::Fire,
    ];

    pub fn label(self) -> &'static str {
        match self {
            DetectMode::Surveillance => "Vigilancia",
            DetectMode::Census => "Censo",
            DetectMode::Fire => "Incendio",
        }
    }

    /// Una línea de qué detecta, en lenguaje de piloto.
    pub fn hint(self) -> &'static str {
        match self {
            DetectMode::Surveillance => "Personas, animales y vehículos",
            DetectMode::Census => "Copas de árbol y especie",
            DetectMode::Fire => "Fuego y humo",
        }
    }

    /// Modelo por defecto del modo (el `id` del manifest).
    pub fn default_model(self) -> &'static str {
        match self {
            DetectMode::Surveillance | DetectMode::Fire => "m1-vigilancia",
            DetectMode::Census => "m2-copas",
        }
    }

    /// Clases que este modo muestra (si el motor las tiene).
    pub fn classes(self) -> &'static [&'static str] {
        match self {
            DetectMode::Surveillance => &["persona", "animal", "vehiculo"],
            DetectMode::Census => &["copa", "pino", "encina", "roble", "alcornoque"],
            DetectMode::Fire => &["fuego", "humo"],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Cada modo debe apuntar a un modelo del manifest real. Si alguien lo
    /// renombra, esto falla antes que la UI en la Legion.
    #[test]
    fn every_mode_points_to_a_shipped_model() {
        let raw = include_str!("../../../../models/manifest.json");
        for mode in DetectMode::ALL {
            let id = mode.default_model();
            assert!(
                raw.contains(&format!("\"{id}\"")),
                "el modo {mode:?} apunta a {id}, que no está en el manifest"
            );
            assert!(!mode.classes().is_empty(), "{mode:?} sin clases");
            assert!(!mode.label().is_empty());
            assert!(!mode.hint().is_empty());
        }
    }

    /// Vigilancia e Incendio comparten motor pero NO las clases mostradas.
    #[test]
    fn fire_and_surveillance_share_engine_but_not_classes() {
        assert_eq!(
            DetectMode::Fire.default_model(),
            DetectMode::Surveillance.default_model()
        );
        assert!(!DetectMode::Fire.classes().contains(&"persona"));
        assert!(DetectMode::Surveillance.classes().contains(&"persona"));
    }
}
