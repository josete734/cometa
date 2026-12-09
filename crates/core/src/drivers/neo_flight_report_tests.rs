#[cfg(test)]
mod flight_report_tests {
    use crate::drivers::neo::{
        flight_report::FlightReport, Battery, Controls, Engine, FlightStats, Level, Link, LogSink,
        MediaState, Shared, State, VideoStream, VideoWorker,
    };
    use crate::sticks::NullSticks;
    use std::sync::atomic::AtomicBool;
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    fn engine() -> Engine {
        let sh = Arc::new(Shared {
            controls: Mutex::new(Controls {
                dry: true,
                base_gain: 0.6,
                sport_mode: false,
                expo: 0.0,
                deadzone: 0.08,
                invert: [false; 4],
                control_mode: 2,
                batt_land_soc: 12,
                geofence_alt_m: 60.0,
                geofence_dist_m: 60.0,
                geofence_land: false,
                gps_takeoff_min: 12,
                gps_stable_s: 10.0,
                allow_no_gps_flight: false,
                ui_modal: false,
                pending: Vec::new(),
                csv_request: None,
                capture_request: None,
            }),
            snapshot: Mutex::new(Default::default()),
            log: Arc::new(LogSink::new(&std::env::temp_dir())),
            gamepad: Arc::new(NullSticks),
            keyboard: Arc::new(Mutex::new([0.0; 5])),
            worker: Arc::new(VideoWorker::new(
                |stats| Box::new(crate::video::NullDecoder { stats }),
                8,
            )),
            dpad: Mutex::new(Default::default()),
            rf: Mutex::new(None),
            media: Mutex::new(MediaState {
                seq: 0,
                chunks: Vec::new(),
                done: false,
                deadline: None,
                reply: None,
            }),
        });
        Engine {
            sh,
            stop: Arc::new(AtomicBool::new(false)),
            link: Link::new("127.0.0.1", 9003, Some(1), Some(8), None),
            vs: VideoStream::new(true),
            st: State::new(true),
            csv: None,
            method: String::new(),
            awake: false,
        }
    }

    #[test]
    fn informe_desde_sesion_simulada() {
        let mut eng = engine();
        eng.sh.log.log(Level::Warn, "[warn] prueba de incidencia");
        eng.sh.log.log(Level::Info, "[info] esto no es incidencia");
        eng.st.session_t0 = Instant::now() - Duration::from_secs(125);
        eng.st.flights = 2;
        eng.st.flight_total_s = 95.0;
        eng.st.flight_stats = Some(FlightStats {
            alt: 42.3,
            dist: 88.0,
            speed: 5.2,
            soc0: Some(88),
        });
        eng.st.batt = Some(Battery {
            voltage_mv: 7400,
            current_ma: 0,
            full_mah: 0,
            remain_mah: 0,
            temp_raw: 0,
            cells: 2,
            soc: 76,
        });
        eng.link.tx_packets = 1200;
        eng.link.rx_packets = 3400;
        eng.link.retransmits = 12;
        eng.st.resyncs = 1;

        let dir = std::env::temp_dir().join(format!("informe-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();

        let report = FlightReport::from_engine(&eng, Some((3, Some(0.87))));
        let md = report.render();
        for needle in [
            "# Informe de vuelo",
            "- Fecha: ",
            "Duración: 02:05",
            "Vuelos: 2",
            "Tiempo en el aire: 01:35",
            "Altitud máxima: 42.3 m",
            "Distancia máxima (horizontal): 88 m",
            "Velocidad máxima: 18.7 km/h",
            "Batería al terminar: 76%",
            "Avistamientos FAUNA: 3 · conf media 0.87",
            "TX/RX: 1200/3400 paquetes · retransmisiones 12",
            "Resyncs de sesión SWUDP: 1",
            "Decodificados: 0 · errores: 0 · corruptos: 0",
            "## Incidencias",
            "WARN [warn] prueba de incidencia",
        ] {
            assert!(md.contains(needle), "falta `{needle}` en:\n{md}");
        }
        assert!(
            !md.contains("no es incidencia"),
            "el Info se filtró, pero aparece en:\n{md}"
        );

        // write() respeta la carpeta y el nombre pedido.
        let report = FlightReport {
            dir: dir.clone(),
            ..report
        };
        let path = report.write().unwrap();
        assert!(path.starts_with(&dir));
        assert!(
            path.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("informe-2"),
            "nombre inesperado: {}",
            path.display()
        );
        let on_disk = std::fs::read_to_string(&path).unwrap();
        assert!(on_disk.starts_with("# Informe de vuelo"));
        assert!(on_disk.ends_with("```\n"));
    }

    #[test]
    fn informe_sin_datos_omite_lineas() {
        let eng = engine();
        // Un warn suelto en un engine limpio: sin incidencias (el ring arranca vacío).
        let report = FlightReport::from_engine(&eng, None);
        let md = report.render();
        for absent in [
            "Tiempo en el aire",
            "Altitud máxima",
            "Distancia máxima",
            "Velocidad máxima",
            "Batería",
            "FAUNA",
            "Resyncs",
            "Drops de cola",
            "Incidencias",
        ] {
            assert!(!md.contains(absent), "sobra `{absent}` en:\n{md}");
        }
        // Lo básico sí está.
        assert!(md.contains("# Informe de vuelo"));
        assert!(md.contains("Vuelos: 0"));
    }
}
