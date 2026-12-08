//! Informe de vuelo en markdown, uno por sesión, al detenerla (run_engine).
//! Reutiliza las estadísticas ya acumuladas por el motor (State, Link y
//! VideoWorker.stats) — no recorre el CSV — y vuelca las incidencias del
//! buffer de log (nivel >= WARN).

use std::path::PathBuf;
use std::sync::atomic::Ordering;

use crate::cred::flights_dir;
use crate::logbuf::Level;
use crate::telemetry::fmt_clock;

#[cfg(test)]
#[path = "neo_flight_report_tests.rs"]
#[allow(clippy::module_inception)] // tests del módulo homónimo, en fichero propio
pub(crate) mod flight_report_tests;

/// Datos del informe; `FlightReport::from_engine` los saca del Engine ya parado.
pub struct FlightReport {
    dur: f64,
    flights: u32,
    flight_total_s: f64,
    max_alt_m: Option<f64>,
    max_dist_m: Option<f64>,
    max_speed_ms: Option<f64>,
    /// Batería final: soc0 del vuelo en curso si lo había, o la última vista.
    batt_end: Option<u8>,
    /// (nº avistamientos, conf media) de FAUNA en la sesión.
    sightings: Option<(usize, Option<f64>)>,
    tx: u64,
    rx: u64,
    rtx: u64,
    resyncs: u32,
    vid_packets: u64,
    vid_kept: u64,
    vid_dropped: u64,
    vid_skipped: u64,
    decoded: u64,
    decode_errors: u64,
    corrupt_frames: u64,
    queue_drops: u64,
    rec_drops: u64,
    /// Líneas de incidencia (WARN/ERROR/CRIT) del log de la sesión.
    incidents: Vec<String>,
    dir: PathBuf,
    started: chrono::DateTime<chrono::Local>,
}

impl FlightReport {
    /// Máximos de vuelo reutilizados del FlightStats del vuelo en curso; si no
    /// hay vuelo activo, del último OSD visto (aproximación de fin de sesión).
    pub(super) fn from_engine(
        eng: &crate::drivers::neo::Engine,
        sightings: Option<(usize, Option<f64>)>,
    ) -> Self {
        let st = &eng.st;
        let stats = &eng.sh.worker.stats;
        let batt_end = st
            .batt
            .map(|b| b.soc)
            .or_else(|| st.flight_stats.as_ref().and_then(|s| s.soc0));
        let (alt, dist, speed) = st
            .flight_stats
            .as_ref()
            .map(|s| (Some(s.alt), Some(s.dist), Some(s.speed)))
            .unwrap_or_else(|| {
                st.osd
                    .as_ref()
                    .map(|o| {
                        (
                            Some(o.height_m),
                            crate::telemetry::distance_to_home_m(Some(o), st.home.as_ref()),
                            crate::telemetry::horizontal_speed_ms(Some(o)),
                        )
                    })
                    .unwrap_or((None, None, None))
            });
        let incidents = eng
            .sh
            .log
            .buffer
            .recent(usize::MAX)
            .into_iter()
            .filter(|l| l.level >= Level::Warn)
            .map(|l| format!("{} {} {}", l.stamp, l.level.name(), l.text))
            .collect();
        Self {
            dir: flights_dir(),
            started: chrono::Local::now(),
            dur: st.session_t0.elapsed().as_secs_f64(),
            flights: st.flights,
            flight_total_s: st.flight_total_s,
            max_alt_m: alt,
            max_dist_m: dist,
            max_speed_ms: speed,
            batt_end,
            sightings,
            tx: eng.link.tx_packets,
            rx: eng.link.rx_packets,
            rtx: eng.link.retransmits,
            resyncs: st.resyncs,
            vid_packets: eng.vs.packets,
            vid_kept: eng.vs.kept,
            vid_dropped: eng.vs.dropped,
            vid_skipped: eng.vs.skipped,
            decoded: stats.frames_decoded.load(Ordering::Relaxed),
            decode_errors: stats.decode_errors.load(Ordering::Relaxed),
            corrupt_frames: stats.corrupt_frames.load(Ordering::Relaxed),
            queue_drops: eng.sh.worker.queue_drops.load(Ordering::Relaxed),
            rec_drops: eng.sh.worker.rec_drops.load(Ordering::Relaxed),
            incidents,
        }
    }

    pub fn render(&self) -> String {
        let md = &mut String::from("# Informe de vuelo\n\n");
        md.push_str(&format!(
            "- Fecha: {}\n",
            self.started.format("%Y-%m-%d %H:%M:%S")
        ));
        md.push_str(&format!("- Duración: {}\n", fmt_clock(Some(self.dur))));
        md.push_str(&format!("- Vuelos: {}\n", self.flights));
        if self.flight_total_s > 0.0 {
            md.push_str(&format!(
                "- Tiempo en el aire: {}\n",
                fmt_clock(Some(self.flight_total_s))
            ));
        }
        if let Some(a) = self.max_alt_m {
            md.push_str(&format!("- Altitud máxima: {a:.1} m\n"));
        }
        if let Some(d) = self.max_dist_m {
            md.push_str(&format!("- Distancia máxima (horizontal): {d:.0} m\n"));
        }
        if let Some(s) = self.max_speed_ms {
            md.push_str(&format!("- Velocidad máxima: {:.1} km/h\n", s * 3.6));
        }
        if let Some(b) = self.batt_end {
            md.push_str(&format!("- Batería al terminar: {b}%\n"));
        }
        if let Some((n, conf)) = self.sightings {
            let c = conf
                .map(|c| format!(" · conf media {c:.2}"))
                .unwrap_or_default();
            md.push_str(&format!("- Avistamientos FAUNA: {n}{c}\n"));
        }
        md.push_str("\n## Enlace\n\n");
        md.push_str(&format!(
            "- TX/RX: {}/{} paquetes · retransmisiones {}\n",
            self.tx, self.rx, self.rtx
        ));
        if self.resyncs > 0 {
            md.push_str(&format!("- Resyncs de sesión SWUDP: {}\n", self.resyncs));
        }
        md.push_str("\n## Vídeo\n\n");
        md.push_str(&format!(
            "- Paquetes {} · frames kept {} (dropped {}, skipped {})\n",
            self.vid_packets, self.vid_kept, self.vid_dropped, self.vid_skipped
        ));
        md.push_str(&format!(
            "- Decodificados: {} · errores: {} · corruptos: {}\n",
            self.decoded, self.decode_errors, self.corrupt_frames
        ));
        if self.queue_drops > 0 || self.rec_drops > 0 {
            md.push_str(&format!(
                "- Drops de cola: {} · drops de grabación: {}\n",
                self.queue_drops, self.rec_drops
            ));
        }
        if !self.incidents.is_empty() {
            md.push_str("\n## Incidencias\n\n```\n");
            for l in &self.incidents {
                md.push_str(l);
                md.push('\n');
            }
            md.push_str("```\n");
        }
        md.to_string()
    }

    /// Escribe informe-<ts>.md en la carpeta de datos y devuelve su path.
    pub fn write(&self) -> std::io::Result<PathBuf> {
        let path = self.dir.join(format!(
            "informe-{}.md",
            self.started.format("%Y%m%d-%H%M%S")
        ));
        std::fs::write(&path, self.render())?;
        Ok(path)
    }
}
