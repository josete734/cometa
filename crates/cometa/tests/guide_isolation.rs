//! A/B dependency checks, in addition to the interaction tests in
//! app/interaction/lessons.rs. These guard direct paths in the source.
//! They cannot prove the behaviour of callees or expanded third-party macros.

const APP: &str = include_str!("../src/app.rs");
const LESSON: &str = include_str!("../src/app/lesson.rs");
const LAB: &str = include_str!("../src/app/lab.rs");
const URBAN: &str = include_str!("../../core/src/demo_sim/urban.rs");

// Keep identifiers and punctuation across lines, including inside cfg blocks.
// Ignore comments and UI text, even when they mention a forbidden identifier.
fn tokens(mut s: &str) -> Vec<&str> {
    let mut out = vec![];
    while !s.is_empty() {
        if s.starts_with("//") {
            s = s.split_once('\n').map_or("", |(_, tail)| tail);
        } else if s.starts_with("/*") {
            let mut depth = 1;
            s = &s[2..];
            while depth > 0 {
                if s.starts_with("/*") {
                    depth += 1;
                    s = &s[2..];
                } else if s.starts_with("*/") {
                    depth -= 1;
                    s = &s[2..];
                } else {
                    s = &s[s.chars().next().unwrap().len_utf8()..];
                }
            }
        } else if let Some(text) = s.strip_prefix('"') {
            let mut chars = text.chars();
            loop {
                match chars.next().expect("unclosed string") {
                    '\\' => {
                        chars.next();
                    }
                    '"' => break,
                    _ => {}
                }
            }
            s = chars.as_str();
        } else if s.starts_with("'\"'") {
            s = &s[3..];
        } else if s.starts_with("r#") && s[1..].trim_start_matches('#').starts_with('"') {
            let n = s[1..].bytes().take_while(|b| *b == b'#').count();
            let end = format!("\"{}", &s[1..=n]);
            s = s[n + 2..].split_once(&end).expect("unclosed raw string").1;
        } else {
            let c = s.chars().next().unwrap();
            let n = s
                .find(|c: char| !c.is_alphanumeric() && c != '_')
                .unwrap_or(s.len());
            let (token, rest) = s.split_at(n.max(c.len_utf8()));
            if !c.is_whitespace() {
                out.push(token);
            }
            s = rest;
        }
    }
    out
}

fn function<'a>(code: &'a [&'a str], name: &str) -> &'a [&'a str] {
    let start = code
        .windows(2)
        .position(|w| w == ["fn", name])
        .unwrap_or_else(|| panic!("missing function {name}"));
    let mut depth = 0;
    for (i, &token) in code.iter().enumerate().skip(start) {
        match token {
            "{" => depth += 1,
            "}" if depth == 1 => return &code[start..=i],
            "}" => depth -= 1,
            _ => {}
        }
    }
    panic!("missing body of {name}");
}

fn has(code: &[&str], fragment: &str) -> bool {
    let fragment = tokens(fragment);
    code.windows(fragment.len()).any(|w| w == fragment)
}

// Skip only the inline tests. The lab zone also has a cfg(test) field near
// the top of the file, before any of the command handlers.
fn production(source: &str) -> Vec<&str> {
    let mut code = tokens(source);
    let marker = tokens("#[cfg(test)] mod tests {");
    let start = code
        .windows(marker.len())
        .position(|w| w == marker)
        .expect("missing inline test module");
    let mut depth = 1;
    let end = (start + marker.len()..code.len())
        .find(|&i| {
            match code[i] {
                "{" => depth += 1,
                "}" => depth -= 1,
                _ => {}
            }
            depth == 0
        })
        .expect("unclosed inline test module");
    code.drain(start..=end);
    assert!(!code.contains(&"mod"), "review new lab submodule");
    code
}

// Restrict exceptions by location AND exact access, never by file alone.
fn forbidden<'a>(scope: &str, code: &[&'a str]) -> Option<&'a str> {
    const ROUTES: &str = "
        controller Controller ConnectKind Session SessionConfig DriverSession DroneDriver
        NeoDriver Shared drivers driver session shared keyboard gamepad sticks flight
        swudp crsf mavlink duml ble wifi serialport legion_hid ports socket2
        net UdpSocket TcpListener TcpStream process connect start_session
        open_port serial winrt_ble Win32 fs File OpenOptions
        set_gain set_control_profile set_safety set_gps_gate set_allow_no_gps_flight
        apply_settings apply_edits set_dry toggle_sport upload_mission write_keyboard
        send try_send send_to write_all arm disarm takeoff land force_land go_home
        sim_command gimbal_set inject_key include unsafe set_mode set_sticks manual_control";
    // The bridge has access to CometaApp via 'self'. New helper names here
    // need review even if they don't mention a transport or driver directly.
    const GUIDE_METHODS: &str = "
        current_detection finish finished has_lesson lesson_frame_ready lesson_source
        lesson_visible open_lesson_review prepare_guided_lesson progress recent_frame
        reference_lost scene_ready score
        set_lesson_review show_cockpit show_tab start_lesson stop_lesson toast toggle_demo
        video_image reviewing_lesson sim_note";
    const VISION_METHODS: &str = "
        apply_vision camera_frame current_detection edit_settings fill_video mark_sighting
        poll_sighting_saves process_sightings recent_frame reload_vision
        request_vision reset_detection_tracking set_vision_models show_tab toast
        update_blocked video_image held_detections";
    let routes: std::collections::BTreeSet<_> = ROUTES.split_whitespace().collect();
    for (i, &word) in code.iter().enumerate() {
        let tail = &code[i..];
        // A free function taking the entire app can bypass a method check.
        if scope == "lab" && word == "app" {
            let reviewed = match tail {
                ["app", ":" | ".", ..] => true,
                ["app", ")", ..] => matches!(
                    &code[..i],
                    [
                        ..,
                        "allowed" | "invalidate" | "can_rehearse" | "offline_for_maps",
                        "("
                    ]
                ),
                _ => false,
            };
            if !reviewed {
                return Some(word);
            }
        }
        if let [receiver, ".", method, "(", ..] = tail {
            let reviewed = match (scope, *receiver) {
                ("lab", "app") => Some("asking on_connect_page simulator_tab leave_lab"),
                ("lab", "self") => Some(""),
                ("urban", "self") => Some("frame"),
                // Only the shared, read-only gate used by F9 and the chooser.
                ("lesson", "self")
                    if tail.starts_with(&["self", ".", "can_start_demo", "(", ")"]) =>
                {
                    Some("can_start_demo")
                }
                ("can_start_demo", "self") => Some("maybe_flying"),
                ("maybe_flying", "self") => Some("is_elrs flying"),
                ("lesson" | "tick_demo_at", "self") => Some(GUIDE_METHODS),
                ("F2" | "store", "app") => Some(VISION_METHODS),
                (
                    "request_vision" | "set_vision_models" | "reload_vision" | "apply_vision"
                    | "tick_detection" | "process_sightings" | "current_detection",
                    "self",
                ) => Some(VISION_METHODS),
                _ => None,
            };
            if reviewed.is_some_and(|methods| !methods.split_whitespace().any(|m| m == *method)) {
                return Some(method);
            }
        }
        let allowed = match (scope, word) {
            ("can_start_demo", "controller") => matches!(
                tail,
                ["controller", ".", "idle_for_demo" | "closing", "(", ")", ..]
            ),
            ("tick_demo_at", "session") => tail.starts_with(&["session", ":", ":", "SPORT_GAIN"]),
            ("maybe_flying", "session") => {
                tail.starts_with(&["session", ":", ":", "LINK_LOST_TIMEOUT_S"])
            }
            ("process_sightings", "controller") => {
                tail.starts_with(&["controller", ".", "gamepad", ".", "rumble_pattern", "("])
            }
            ("process_sightings", "gamepad") => {
                tail.starts_with(&["gamepad", ".", "rumble_pattern", "("])
            }
            _ => false,
        };
        let request = word.starts_with("request_")
            && !matches!(
                word,
                "request_repaint" | "request_repaint_after" | "request_focus" | "request_vision"
            );
        let control_assignment = matches!(
            word,
            "gain"
                | "batt_land_soc"
                | "geofence_land"
                | "geofence_dist_m"
                | "geofence_alt_m"
                | "gps_takeoff_min"
                | "gps_stable_s"
                | "allow_no_gps_flight"
                | "expo"
                | "deadzone"
                | "mode"
                | "auto_connect"
                | "dry"
                | "pad_reading"
                | "capture_link"
        ) || word.starts_with("invert_");
        if control_assignment
            && i > 0
            && code[i - 1] == "."
            && tail.get(1) == Some(&"=")
            && !matches!(tail.get(2), Some(&"=" | &">"))
        {
            return Some(word);
        }
        if !allowed && (request || routes.contains(word)) {
            return Some(word);
        }
    }
    None
}

fn check(scope: &str, code: &[&str]) {
    if let Some(word) = forbidden(scope, code) {
        panic!("{scope}: check new control or device dependency '{word}'");
    }
}

// Follow normal Rust submodules, including ones introduced after this test.
fn check_module(module: &std::path::Path) {
    let mut path = module.with_extension("rs");
    if !path.is_file() {
        path = module.join("mod.rs");
    }
    let src = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("uncovered module {}: {e}", path.display()));
    let code = tokens(&src);
    check(
        if module.ends_with("src/app/lesson") {
            "lesson"
        } else {
            path.to_str().unwrap()
        },
        &code,
    );
    assert!(
        !has(&code, "#[path ="),
        "review nonstandard module path in {}",
        path.display()
    );
    for w in code.windows(3).filter(|w| w[0] == "mod" && w[2] == ";") {
        check_module(&module.join(w[1]));
    }
}

#[test]
fn guide_planning_observation_and_replay_have_no_transmitter() {
    for module in [
        "../core/src/demo_guide",
        "src/autopilot",
        "src/app/lesson",
        "src/app/walker",
        "src/guide_replay",
    ] {
        check_module(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(module));
    }
    // The page that prepares an exercise: its own source, not its tests.
    check(
        "planner page",
        &tokens(include_str!("../src/app/training.rs")),
    );
    let wind = include_str!("../src/app/wind_trial.rs");
    check(
        "wind comparison",
        &tokens(wind.split("#[cfg(test)]").next().unwrap()),
    );
    check("lab", &production(LAB));
    check("urban", &production(URBAN));
    let incidents = production(include_str!("../src/app/training/incidents.rs"));
    check("incident comparison", &incidents);
    assert!(has(
        function(&incidents, "command"),
        "if !wind_trial::allowed(app) { return Ok(Some(Value::Null)); }"
    ));
    assert!(has(
        function(&incidents, "trial"),
        "let a = Run::upset(setup, from.clone(), &cfg, reference);
         let b = Run::upset(setup, from, &cfg, test);"
    ));
}

#[test]
fn lab_commands_are_exclusive_to_the_offline_zone() {
    let lab = production(LAB);
    let command = function(&lab, "command");
    assert!(has(&lab, "slices: &[], command,"));
    assert!(has(
        command,
        "let origin = match name {
        MAP => Origin::Map(maps_revision()), LOG => Origin::Log, _ => return Ok(None),
    }; invalidate(app); if !origin.allowed(app) { return DONE; }"
    ));
    let allowed = function(&lab, "allowed");
    assert!(has(
        allowed,
        "if app.asking() || app.capture_devices.open_after_scan { return false; }"
    ));
    assert!(has(
        allowed,
        "Self::Map(revision) => maps::can_rehearse(app) && revision == maps_revision(),"
    ));
    assert!(has(
        allowed,
        "Self::Log => {
        app.on_connect_page() && app.simulator_tab() && maps::offline_for_maps(app)
    }"
    ));
    // At home the same Connection page is visible with the menu closed.
    // The map still takes precedence, and a hidden page must never start a log.
    assert_eq!(lab.iter().filter(|&&w| w == "on_connect_page").count(), 1);
    let source = include_str!("../src/app/cockpit.rs")
        .replace("\"connect\"", "CONNECTION_PAGE")
        .replace("\"maps\"", "MAP_PAGE");
    let cockpit = tokens(&source);
    assert_eq!(
        function(&cockpit, "on_connect_page"),
        tokens("fn on_connect_page(&self) -> bool { self.page_shown() == Some(CONNECTION_PAGE) }")
    );
    let shown = function(&cockpit, "page_shown");
    assert!(has(
        shown,
        "if self.map_studio.open { return Some(MAP_PAGE); }
         if !self.menu_open { return self.at_home().then_some(CONNECTION_PAGE); }
         Some(match self.menu_tab { Tab::Connection => CONNECTION_PAGE,"
    ));
    assert_eq!(shown.iter().filter(|&&w| w == "CONNECTION_PAGE").count(), 2);
    let source = include_str!("../src/app/connect.rs").replace("\"idle\"", "IDLE_STAGE");
    let connection = tokens(&source);
    let tab = function(&connection, "simulator_tab");
    check("lab", tab);
    assert_eq!(
        tab,
        tokens(
            "fn simulator_tab(&self) -> bool {
            shown(self) == Family::Sim && stage(self, Family::Sim) == IDLE_STAGE
        }"
        )
    );
    let bridge = tokens(include_str!("../src/bridge/mod.rs"));
    assert!(has(&bridge, "crate::app::lab::ZONE,"));
    assert!(has(
        function(&bridge, "obey"),
        "if let Some(value) = (zone.command)(app, name, &args)? {
            app.stop_covered_lesson(); return Ok(value);
        }"
    ));

    // The bridge visits zones in order. Catch a second direct consumer,
    // including one registered before the lab. Keep comments out of the scan.
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let owner = root.join("src/app/lab.rs");
    let mut pending = vec![root.join("src"), root.join("../core/src")];
    let mut hits = [0; 2];
    while let Some(path) = pending.pop() {
        if path.is_dir() {
            pending.extend(std::fs::read_dir(path).unwrap().map(|e| e.unwrap().path()));
        } else if path.extension().is_some_and(|e| e == "rs") {
            let source = std::fs::read_to_string(&path).unwrap();
            for (i, (name, id)) in [("maps.meteor", "MAP"), ("blackbox.reference", "LOG")]
                .iter()
                .enumerate()
            {
                if !source.contains(name) {
                    continue;
                }
                let marked = source.replace(&format!("\"{name}\""), "LAB_COMMAND");
                let code = tokens(&marked);
                let count = code.iter().filter(|&&w| w == "LAB_COMMAND").count();
                if count > 0 {
                    assert_eq!(path, owner, "new consumer of {name}");
                    assert!(has(&code, &format!("const {id}: &str = LAB_COMMAND;")));
                    hits[i] += count;
                }
            }
        }
    }
    assert_eq!(hits, [1, 1]);
}

#[test]
fn map_and_log_inputs_only_advance_a_private_urban_model() {
    let lab = production(LAB);
    let command = function(&lab, "command");
    for window in command.windows(3).filter(|w| w[..2] == ["app", "."]) {
        assert!(
            matches!(window[2], "lab" | "leave_lab"),
            "new app access: {window:?}"
        );
    }
    let count = |code: &[&str], word: &str| code.iter().filter(|&&w| w == word).count();
    assert!(has(&lab, "model: Urban,"));
    assert_eq!(count(&lab, "advance"), 2);
    assert_eq!(count(command, "controls"), 2);
    assert!(has(command, "exercise.model.advance(dt, controls)"));
    assert!(has(
        command,
        "exercise.model.advance(dt, [yaw, stick_for_gas(gas), roll, pitch])"
    ));
    assert!(has(command, "out.push(instruments(next));"));
    assert!(has(
        function(&lab, "instruments"),
        "[f.t, f.roll, f.pitch, f.yaw, f.voltage, f.gx, f.gy, f.gz]"
    ));
    let urban = production(URBAN);
    assert!(has(
        &urban,
        "Sim::with_world(&Snapshot::default(), World::flat())"
    ));
    assert_eq!(count(&urban, "controls"), 2);
    assert_eq!(count(&urban, "SimInput"), 2);
    assert!(has(
        function(&urban, "advance"),
        "self.sim.step(seconds, &SimInput::from_axes(axes, 0.), &CONFIG);"
    ));
}

#[test]
fn simulator_output_goes_only_to_the_virtual_vehicle() {
    let app = tokens(APP);
    let step = function(&app, "tick_demo_at");
    check("tick_demo_at", step);
    assert!(has(
        step,
        "d.input = d.lesson.input(&d.sim, dt, input, blocked, idle);
         notes.extend(d.sim.step(dt, &d.input, &cfg));"
    ));
    // The picture between two steps is flown on a copy of the simulator.
    assert!(has(step, "let mut ahead = d.sim.clone();"));
    assert!(has(
        step,
        "ahead.step(d.pending.as_secs_f64(), &d.input, &cfg);"
    ));
    // The output is kept in a field: count every access, whoever holds it,
    // here and in the modules that can see it.
    let reads = |code: &[&str]| {
        code.windows(3)
            .filter(|w| w[0] == "." && w[1] == "input" && w[2] != "(")
            .count()
    };
    // Every cut clears interpolation input. This one extra write must
    // be a neutral constant. All three original accesses stay in tick_demo_at.
    let cut = function(&app, "cut");
    assert!(has(cut, "self.input = SimInput::neutral();"));
    assert_eq!(reads(cut), 1);
    assert_eq!(reads(step), 3);
    assert_eq!(
        reads(&app),
        reads(step) + reads(cut),
        "review additional guide consumers"
    );
    let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut pending = vec![manifest.join("src/app")];
    while let Some(path) = pending.pop() {
        if path.is_dir() {
            pending.extend(std::fs::read_dir(path).unwrap().map(|e| e.unwrap().path()));
        } else if path.extension().is_some_and(|e| e == "rs") {
            let src = std::fs::read_to_string(&path).unwrap();
            assert_eq!(
                reads(&tokens(&src)),
                0,
                "review the guide output in {}",
                path.display()
            );
        }
    }
    let lesson = tokens(LESSON);
    let source = function(&lesson, "lesson_source");
    assert!(has(source, "if !self.can_start_demo()"));
    assert!(has(
        function(&app, "toggle_demo"),
        "if !self.can_start_demo()"
    ));
    assert_eq!(lesson.iter().filter(|&&w| w == "can_start_demo").count(), 1);
    let gate = function(&app, "can_start_demo");
    check("can_start_demo", gate);
    assert!(has(
        gate,
        "fn can_start_demo(&self) -> bool {
        !self.maybe_flying() && self.capture.is_none()
        && !self.capture_devices.open_after_scan && !self.banco.active()
        && self.controller.idle_for_demo() && !self.controller.closing()
        && self.auto_connect.is_none() && self.interrupted_flights.is_empty()"
    ));
    assert!(has(gate, "&& self.ground_disconnect"));
    let guard = function(&app, "maybe_flying");
    assert!(has(guard, "fn maybe_flying(&self) -> bool"));
    check("maybe_flying", guard);
    let prepare = function(&lesson, "prepare_guided_lesson");
    assert!(has(
        prepare,
        "if matches!(self.lesson_source(), Source::Offline) { self.toggle_demo(); }"
    ));
    assert!(has(prepare, "self.key_axes = [0.; 5];"));
    assert!(has(
        function(&lesson, "start_lesson"),
        "self.key_axes.iter()"
    ));
    assert_eq!(
        lesson.iter().filter(|&&w| w == "key_axes").count(),
        2,
        "review keyboard access"
    );
}

#[test]
fn vision_stays_informational_and_demo_settings_are_local() {
    let app = tokens(APP);
    for name in [
        "request_vision",
        "set_vision_models",
        "reload_vision",
        "apply_vision",
        "tick_detection",
        "process_sightings",
        "current_detection",
    ] {
        check(name, function(&app, name));
    }
    check("F2", &tokens(include_str!("../src/app/vision.rs")));
    check("store", &tokens(include_str!("../src/app/models.rs")));
    check("store", &tokens(include_str!("../src/models.rs")));
    let edit = function(&app, "edit_settings");
    assert!(has(edit, "if self.demo.is_some() { return; }"));
    assert!(has(
        edit,
        "self.controller.apply_edits(&before, &self.settings)"
    ));
    assert!(!edit.contains(&"apply_settings"));
}

#[test]
fn guards_reject_aliases_multiline_calls_and_writes_next_to_allowed_reads() {
    for (scope, source) in [
        ("lab", "app.simulator_tab(); app.forward_controls();"),
        ("lab", "app.on_connect_page(); app.start_link();"),
        ("lab", "app.leave_lab(); app.controller.send(value);"),
        ("lab", "invalidate(app); other_module::forward(app);"),
        ("lab", "let alias = app; alias.write_controls();"),
        ("urban", "use crate::sticks as alias;"),
        ("urban", "self.frame(); self.start_link();"),
        ("lesson", "self.can_start_demo(); self.arm();"),
        ("lesson", "self.can_start_demo(false);"),
        ("lesson", "self.controller.idle_for_demo();"),
        ("can_start_demo", "self.controller.closing(); self.arm();"),
        (
            "can_start_demo",
            "self.controller.closing(); self.controller.land();",
        ),
        ("tick_demo_at", "self.maybe_flying();"),
        ("maybe_flying", "self.flying(); self.controller.land();"),
        ("planner", "use cometa_core::{drivers::neo as other};"),
        ("guide", "use std :: net :: UdpSocket as Link;"),
        (
            "can_start_demo",
            "self.controller.idle_for_demo(); let c = &self.controller;",
        ),
        (
            "lesson",
            "self /* local */ .controller\n.shared().unwrap();",
        ),
        ("lesson", "dispatch /* a */ .request_land();"),
        ("lesson", "self.relay_to_new_adapter();"),
        ("lesson", "self.auto_connect = Some(AutoConnect::Udp);"),
        ("F2", "app.edit_settings(|s| s.gain = 0.6);"),
        ("F2", "app.run_other_operation();"),
        (
            "tick_demo_at",
            "use cometa_core::session::{SPORT_GAIN, Session};",
        ),
        (
            "process_sightings",
            "self.controller.gamepad.rumble_pattern(&[]); self.land();",
        ),
        ("F10", "#[cfg(windows)] fn extra() { tx\n .send(action); }"),
        ("F4", "use serialport as port;"),
    ] {
        assert!(
            forbidden(scope, &tokens(source)).is_some(),
            "{scope}: {source}"
        );
    }
    check(
        "can_start_demo",
        &tokens("self.controller.idle_for_demo(); // controller.shared()\n /* a /* send */ b */"),
    );
    check(
        "F10",
        &tokens(r##"label("controller.send()"); label(r#"request_takeoff"#);"##),
    );
}

#[test]
fn lab_guards_keep_production_on_both_sides_of_the_test_module() {
    let code = production(
        "struct Page { #[cfg(test)] scenes: u8 }
         fn first() { app.controller.start(); }
         #[cfg(test)] mod tests { fn fixture() { if ready { use drivers::neo; } } }
         fn last() { app.forward(); }",
    );
    assert!(!code.contains(&"drivers"));
    assert_eq!(
        forbidden("lab", function(&code, "first")),
        Some("controller")
    );
    assert_eq!(forbidden("lab", function(&code, "last")), Some("forward"));
}
