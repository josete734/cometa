//! Salud del enlace para piloto y diagnóstico: deriva métricas del transporte que
//! ya existen (`Link`) en una evaluación única, sin inventar ceros.
//!
//! Regla de UX: sin datos = None (la UI pinta «—»), nunca un valor falso. La salud
//! compuesta solo se calcula cuando hay enlace vivo y datos suficientes.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LinkQuality {
    Unknown,
    Good,
    Fair,
    Poor,
}

impl LinkQuality {
    pub fn label_es(self) -> &'static str {
        match self {
            LinkQuality::Unknown => "SIN DATOS",
            LinkQuality::Good => "BUENO",
            LinkQuality::Fair => "REGULAR",
            LinkQuality::Poor => "MALO",
        }
    }
}

/// Métricas de red/video disponibles para el HUD y el diagnóstico.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LinkHealth {
    pub quality: LinkQuality,
    /// edad del último datagrama del dron (segundos)
    pub age_s: Option<f64>,
    /// STAT por segundo (ventana RX confirmada)
    pub stat_hz: Option<f32>,
    /// peor hueco entre STAT en ms
    pub stat_gap_ms: Option<f64>,
    /// paquetes de vídeo recibidos (acumulado)
    pub video_packets: u64,
    /// frames HEVC incompletos (acumulado)
    pub video_dropped: u64,
    /// chunks tirados por cola de decode saturada
    pub queue_drops: u64,
    /// retransmisiones type-5 por ventana del dron
    pub retransmits: u64,
    /// envíos descartados por ventana llena
    pub dropped_tx: u64,
    /// segundos desde el último frame decodificado (stall de vídeo)
    pub video_stall_s: Option<f64>,
    /// segundos desde la última petición de keyframe
    pub keyframe_age_s: Option<f64>,
}

impl LinkHealth {
    /// Evalúa la salud con lo que hay; `None` en campos sin base suficiente.
    #[allow(clippy::too_many_arguments)]
    pub fn evaluate(
        age_s: Option<f64>,
        stat_hz: Option<f32>,
        stat_gap_ms: Option<f64>,
        video_packets: u64,
        video_dropped: u64,
        queue_drops: u64,
        retransmits: u64,
        dropped_tx: u64,
        video_stall_s: Option<f64>,
        keyframe_age_s: Option<f64>,
    ) -> Self {
        let quality = match age_s {
            None => LinkQuality::Unknown,
            Some(age) if age > 4.0 => LinkQuality::Poor,
            Some(age) => {
                let mut score = 0u8;
                if age > 1.0 {
                    score += 2;
                } else if age > 0.25 {
                    score += 1;
                }
                if let Some(hz) = stat_hz {
                    if hz < 2.0 {
                        score += 2;
                    } else if hz < 10.0 {
                        score += 1;
                    }
                }
                if let Some(gap) = stat_gap_ms {
                    if gap > 500.0 {
                        score += 2;
                    } else if gap > 150.0 {
                        score += 1;
                    }
                }
                if dropped_tx > 0 || retransmits > 5 {
                    score += 1;
                }
                if video_packets == 0 && age > 1.0 {
                    score += 1;
                }
                let q = match score {
                    0 => LinkQuality::Good,
                    1..=2 => LinkQuality::Fair,
                    _ => LinkQuality::Poor,
                };
                if queue_drops > 0 || video_stall_s.map(|s| s > 2.0).unwrap_or(false) {
                    LinkQuality::Poor
                } else {
                    q
                }
            }
        };
        Self {
            quality,
            age_s,
            stat_hz,
            stat_gap_ms,
            video_packets,
            video_dropped,
            queue_drops,
            retransmits,
            dropped_tx,
            video_stall_s,
            keyframe_age_s,
        }
    }

    /// Texto corto para el chip del HUD (nunca inventa ceros).
    pub fn chip_es(&self, fps: f32) -> String {
        let mut parts = Vec::new();
        if let Some(age) = self.age_s {
            parts.push(format!("{:.0} ms", age * 1000.0));
        }
        if let Some(hz) = self.stat_hz {
            parts.push(format!("{hz:.0} Hz"));
        }
        if fps > 0.0 {
            parts.push(format!("{fps:.0} fps"));
        }
        if parts.is_empty() {
            "—".into()
        } else {
            parts.join(" · ")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_without_data() {
        let h = LinkHealth::evaluate(None, None, None, 0, 0, 0, 0, 0, None, None);
        assert_eq!(h.quality, LinkQuality::Unknown);
        assert_eq!(h.chip_es(0.0), "—");
    }

    #[test]
    fn good_link_metrics() {
        let h = LinkHealth::evaluate(
            Some(0.02),
            Some(50.0),
            Some(20.0),
            1200,
            0,
            0,
            0,
            0,
            Some(0.02),
            Some(5.0),
        );
        assert_eq!(h.quality, LinkQuality::Good);
        assert_eq!(h.chip_es(30.0), "20 ms · 50 Hz · 30 fps");
        assert_eq!(h.quality.label_es(), "BUENO");
    }

    #[test]
    fn poor_link_by_silence_or_queue_drop() {
        let h = LinkHealth::evaluate(
            Some(5.0),
            Some(0.0),
            Some(0.0),
            10,
            0,
            0,
            0,
            0,
            Some(5.0),
            None,
        );
        assert_eq!(h.quality, LinkQuality::Poor);
        let h = LinkHealth::evaluate(
            Some(0.02),
            Some(50.0),
            Some(20.0),
            10,
            0,
            3,
            0,
            0,
            Some(0.1),
            None,
        );
        assert_eq!(h.quality, LinkQuality::Poor);
    }

    #[test]
    fn fair_link_by_one_weak_metric() {
        let h = LinkHealth::evaluate(
            Some(0.3),
            Some(50.0),
            Some(20.0),
            10,
            0,
            0,
            0,
            0,
            Some(0.1),
            None,
        );
        assert_eq!(h.quality, LinkQuality::Fair);
    }
}
