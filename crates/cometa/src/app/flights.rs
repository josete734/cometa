//! The flights on this computer: the list, one of them in full and what can be done with it.
use super::*;
use crate::bridge::{slice, Answer, Args, Loan, Zone, DONE, REPLAY};
use crate::i18n::{fill, t};
use crate::mission::Mission;
use crate::player::Export;
use crate::report::ReportFile;
use cometa_core::file_set::check_path;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub(crate) const ZONE: Zone = Zone {
    open: |app| {
        let lent = app.flights.lent.clone();
        app.host.lend("flight", move |rest, _| lend(&lent, rest));
    },
    slices: &[slice("flights", 250, list), slice("review", 250, review)],
    command,
    #[cfg(test)]
    scenes,
};

/// What the threads of the server read: never the app itself.
#[derive(Default)]
struct Lent {
    /// Revision of the list and the history it is written from.
    rows: (u64, Arc<Vec<Arc<Mission>>>),
    /// The selection the next two belong to.
    selection: u64,
    detail: Arc<Value>,
    photos: Vec<PathBuf>,
}

#[derive(Default)]
pub(crate) struct Flights {
    /// One flight is open, not the list.
    pub(super) open: bool,
    /// The page was on screen in the last turn.
    here: bool,
    /// The history the rows were made from.
    listed: Vec<Arc<Mission>>,
    lent: Arc<Mutex<Lent>>,
    /// The selection whose PDF report is being written.
    pub(super) exporting: Option<u64>,
    /// The last file written from this page.
    saved: Option<(u64, PathBuf)>,
    /// The picture of the film already on its way to the page.
    pub(super) sent: (usize, usize),
}

impl Flights {
    fn saved_for(&self, selection: u64) -> Option<&Path> {
        self.saved
            .as_ref()
            .filter(|(id, _)| *id == selection)
            .map(|(_, path)| path.as_path())
    }

    /// A past flight is on screen: what is around now does not belong on it.
    pub(crate) fn reviewing(&self) -> bool {
        self.here && self.open
    }
}

fn lend(lent: &Mutex<Lent>, rest: &str) -> Option<Loan> {
    if let Some(rev) = rest
        .strip_prefix("rows-")
        .and_then(|r| r.strip_suffix(".json"))
    {
        let (now, history) = cometa_core::sync::lock(lent).rows.clone();
        // Written here: thousands of rows take longer than a turn of the flight thread.
        return (rev.parse() == Ok(now))
            .then(|| json_loan(&crate::missions_ui::rows(&history)))
            .flatten();
    }
    let (selection, what) = rest.split_once('/')?;
    let (detail, path) = {
        let lent = cometa_core::sync::lock(lent);
        if selection.parse() != Ok(lent.selection) {
            return None;
        }
        match what.split_once('/') {
            None if what == "data.json" => (Some(lent.detail.clone()), None),
            Some((size @ ("thumb" | "photo"), n)) => {
                let path = lent.photos.get(n.parse::<usize>().ok()?)?.clone();
                (None, Some((path, size == "thumb")))
            }
            _ => return None,
        }
    };
    if let Some(detail) = detail {
        return json_loan(&*detail);
    }
    let (path, thumb) = path?;
    Some(Loan::Bytes("image/jpeg", picture(&path, thumb)?.into()))
}

fn json_loan(value: &impl serde::Serialize) -> Option<Loan> {
    let bytes = serde_json::to_vec(value).ok()?;
    Some(Loan::Bytes("application/json", bytes.into()))
}

/// A photo of the flight as the page shows it: small in the grid, whole when opened.
fn picture(path: &Path, thumb: bool) -> Option<Vec<u8>> {
    check_path(path, false).ok()?;
    let frame = crate::models::open_image(path).ok()?;
    let image = image::RgbImage::from_raw(frame.width, frame.height, frame.rgb.into_vec())?;
    let image = image::DynamicImage::ImageRgb8(image);
    let image = if thumb {
        image.resize_to_fill(320, 180, image::imageops::FilterType::Triangle)
    } else if image.width() > 1920 || image.height() > 1080 {
        image.resize(1920, 1080, image::imageops::FilterType::Triangle)
    } else {
        image
    };
    let mut out = std::io::Cursor::new(Vec::new());
    image
        .into_rgb8()
        .write_to(&mut out, image::ImageFormat::Jpeg)
        .ok()?;
    Some(out.into_inner())
}

/// Every turn: what the page needs read, the film and what finished in the background.
pub(super) fn tick(app: &mut CometaApp) {
    let here = app.menu_open
        && app.menu_tab == Tab::Replay
        && !app.map_studio.open
        && !app.reviewing_lesson();
    // Coming to the list reads the folder again: nothing to press to see a new flight.
    if here && !app.flights.here && !app.flights.open {
        app.missions.refresh = true;
    }
    app.flights.here = here;
    if here {
        app.missions.poll();
    } else {
        app.missions.poll_selection();
    }
    if let Some(done) = app.player.poll_export(app.missions.selection) {
        match done {
            Ok(path) => {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                app.toast(fill("Guardado: ~", &[&name]), Tone::Ok);
                app.flights.saved = Some((app.missions.selection, path));
            }
            Err(why) => app.toast(t(why).to_owned(), Tone::Warn),
        }
    }
    super::film::tick(app, here && app.flights.open);
}

/// Sends the newest picture of the film once to each page.
pub(super) fn send_picture(app: &mut CometaApp) {
    let (Some(out), Some(picture)) = (&app.page.out, &app.player.picture) else {
        app.flights.sent = Default::default();
        return;
    };
    let now = (Arc::as_ptr(out) as usize, Arc::as_ptr(picture) as usize);
    if app.flights.sent != now {
        out.picture(REPLAY, picture.clone());
        app.flights.sent = now;
    }
}

fn list(app: &mut CometaApp) -> Value {
    let history = &app.missions.history;
    let same = app.flights.listed.len() == history.len()
        && app
            .flights
            .listed
            .iter()
            .zip(history)
            .all(|(a, b)| Arc::ptr_eq(a, b));
    let mut lent = cometa_core::sync::lock(&app.flights.lent);
    let loading = app.missions.reading_history();
    if !same || (lent.rows.0 == 0 && !loading) {
        app.flights.listed = history.clone();
        lent.rows = (lent.rows.0 + 1, Arc::new(history.clone()));
    }
    let rev = lent.rows.0;
    drop(lent);
    json!({
        "loading": loading,
        "rows": (rev > 0).then(|| format!("flight/rows-{rev}.json")),
        "open": app.flights.open,
        "journal": {
            "on": app.journal.enabled,
            "recording": app.journal.live.as_ref().map(|m| m.samples.len()),
        },
        "recovering": app.recovery.busy(),
    })
}

fn review(app: &mut CometaApp) -> Value {
    let center = &app.missions;
    let failed = if center.stale_recording.is_some() {
        Some("El vídeo ha cambiado. Vuelve a abrir la sesión.")
    } else if center.stale_csv {
        Some("El CSV ha cambiado. Ábrelo otra vez desde la lista.")
    } else if center.import_error {
        Some("El CSV está vacío o no tiene el formato esperado")
    } else {
        None
    };
    if let Some(why) = failed {
        return json!({"state": "failed", "message": t(why)});
    }
    let (Some(m), Some(detail)) = (&center.chosen, &center.detail) else {
        return json!({"state": "loading"});
    };
    let selection = center.selection;
    {
        let mut lent = cometa_core::sync::lock(&app.flights.lent);
        if lent.selection != selection || !Arc::ptr_eq(&lent.detail, detail) {
            lent.selection = selection;
            lent.detail = detail.clone();
            lent.photos = m.photos.iter().map(|p| p.path.clone()).collect();
        }
    }
    json!({
        "state": "ready",
        "data": format!("flight/{selection}/data.json"),
        "report": crate::missions_ui::selected_report(center).is_some(),
        "exporting": app.flights.exporting.is_some(),
        "saving": app.player.share.busy(),
        "saved": app
            .flights
            .saved_for(center.selection)
            .and_then(Path::file_name)
            .map(|name| name.to_string_lossy()),
    })
}

fn command(app: &mut CometaApp, name: &str, args: &Args) -> Answer {
    match name {
        "flights.open" => {
            let id = args.str("id")?;
            let found = if id == "live" {
                // What has been flown so far: a copy, the journal goes on.
                app.journal.live.clone().map(Arc::new)
            } else {
                let history = &mut app.missions.history.iter();
                let found = history.find(|m| crate::report::report_id(m) == id);
                found.cloned()
            };
            app.missions.choose(found.ok_or("id")?);
            app.flights.open = true;
        }
        "flights.close" => {
            app.flights.open = false;
            app.missions.clear_selection();
            app.missions.refresh = true;
        }
        "flights.open_csv" => open_csv(app),
        "flights.recover" => recover(app),
        "flights.journal" => {
            let on = args.bool("on")?;
            if let Err(e) = app.journal.set(on) {
                app.toast(
                    fill("No se ha podido cambiar el registro: ~", &[&e]),
                    Tone::Warn,
                );
            }
        }
        "review.export" => export_report(app),
        "review.open" => {
            let n = args.num("n").unwrap_or_default() as usize;
            match target(app, args.str("what")?, n)? {
                Some(path) => open_path(&path),
                None => app.toast(t("El archivo ya no está disponible"), Tone::Warn),
            }
        }
        "review.save_json" => {
            let details = args.bool("readings")?;
            save(app, Export::Summary { details });
        }
        "review.save_srt" => {
            let index = args.num("clip")? as usize;
            let hud = args.bool("hud")?;
            save(app, Export::Subtitles { index, hud });
        }
        _ => return Ok(None),
    }
    DONE
}

fn open_csv(app: &CometaApp) {
    let title = t("Abrir un CSV de telemetría").to_owned();
    let folder = cred::flights_dir();
    app.host.dialog(
        move |d| {
            d.set_title(title)
                .set_directory(folder)
                .add_filter("CSV", &["csv"])
                .pick_file()
        },
        |app, path| opened_csv(app, &path),
    );
}

fn opened_csv(app: &mut CometaApp, path: &Path) {
    app.missions.select_csv(path);
    app.flights.open = true;
}

fn recover(app: &mut CometaApp) {
    if !crate::recovery::available(app) {
        app.toast(
            t("Desconecta el dron y la capturadora para recuperar vídeo."),
            Tone::Warn,
        );
        return;
    }
    let title = t("Recuperar un vídeo interrumpido").to_owned();
    let folder = cred::flights_dir();
    app.host.dialog(
        move |d| {
            d.set_title(title)
                .set_directory(folder)
                .add_filter("HEVC", &["hevc", "h265"])
                .pick_file()
        },
        |app, path| {
            let offline = crate::recovery::available(app);
            if let Some((message, tone)) = app.recovery.start(path, offline) {
                app.toast(t(message), tone);
            }
        },
    );
}

/// Writes the PDF and the GeoJSON of the chosen flight, once at a time.
fn export_report(app: &mut CometaApp) {
    if app.flights.exporting.is_some() || app.missions.is_loading() {
        return;
    }
    if let Some(m) = &app.missions.chosen {
        app.journal.export((**m).clone(), app.missions.selection);
        app.flights.exporting = Some(app.missions.selection);
    }
}

/// What «open» would hand to the system. Nothing of it comes from the page.
fn target(app: &CometaApp, what: &str, n: usize) -> Result<Option<PathBuf>, String> {
    let center = &app.missions;
    let report = |file: ReportFile| {
        let folder = crate::missions_ui::selected_report(center)?;
        file.open_target(&cred::flights_dir(), folder)
    };
    let chosen = center.chosen.as_deref();
    let path = match what {
        "pdf" => report(ReportFile::Pdf),
        "geojson" => report(ReportFile::GeoJson),
        "folder" => chosen.map(|m| {
            let beside = m.csv_path.as_deref().and_then(Path::parent);
            beside.map_or_else(cred::flights_dir, Path::to_owned)
        }),
        "video" => chosen
            .and_then(|m| m.videos.get(n)?.primary())
            .filter(|track| track.is_current())
            .map(|track| track.path.clone()),
        // The folder may come from someone else: a link is never followed.
        "photo" => chosen
            .and_then(|m| Some(m.photos.get(n)?.path.clone()))
            .filter(|path| check_path(path, false).is_ok()),
        "saved" => app
            .flights
            .saved_for(center.selection)
            .and_then(Path::parent)
            .map(Path::to_owned),
        other => return Err(other.into()),
    };
    Ok(path.filter(|p| p.exists()))
}

/// Asks where, then writes the flight that was on screen when asked.
fn save(app: &mut CometaApp, what: Export) {
    let Some((m, review)) = app.missions.chosen.clone().zip(app.missions.review.clone()) else {
        return;
    };
    if app.player.share.busy() {
        return;
    }
    let selection = app.missions.selection;
    let title = t("Guardar con un nombre nuevo").to_owned();
    let file = what.file_name();
    let ext = what.extension();
    app.host.dialog(
        move |d| {
            d.set_title(title)
                .set_file_name(file)
                .add_filter(ext, &[ext])
                .save_file()
        },
        move |app, path| write(app, selection, what, m, review, path),
    );
}

fn write(
    app: &mut CometaApp,
    selection: u64,
    what: Export,
    m: Arc<Mission>,
    review: Arc<crate::player::Review>,
    path: PathBuf,
) {
    // Another flight was opened while the dialog was up: the choice was for the old one.
    if app.missions.selection == selection {
        app.player.select(&m, selection);
        app.player.share.write(what, m, review, path);
    }
}

#[cfg(test)]
fn scenes() -> Vec<CometaApp> {
    let mut apps = vec![super::interaction::isolated_app()];
    let mut list_app = super::interaction::isolated_app();
    list_app.missions.refresh = false;
    list_app.journal.live = Some(tests::flight(3));
    apps.push(list_app);
    let mut ready = super::interaction::isolated_app();
    tests::open(&mut ready, tests::flight(8));
    ready.flights.saved = Some((
        ready.missions.selection,
        PathBuf::from("vuelo/cometa-review.json"),
    ));
    apps.push(ready);
    let mut failed = super::interaction::isolated_app();
    failed.missions.refresh = false;
    failed.missions.import_error = true;
    apps.push(failed);
    apps
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::app::interaction::isolated_app;
    use crate::mission::Sample;

    pub(crate) fn flight(seconds: u32) -> Mission {
        Mission {
            id: "flight-test".into(),
            source: "Wi-Fi".into(),
            samples: (0..seconds)
                .map(|s| Sample {
                    time: 1_791_794_520. + f64::from(s),
                    altitude: Some(f64::from(s)),
                    battery: Some(90.),
                    speed: Some(2.),
                    link_age_ms: Some(20.),
                    gps: Some([40.62 + f64::from(s) * 1e-5, -3.64]),
                    sats: Some(14),
                    yaw: Some(10.),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }
    }

    fn photo(path: &Path, m: &Mission) -> crate::mission::Photo {
        crate::mission::Photo {
            path: path.to_owned(),
            gps: None,
            model: String::new(),
            confidence: None,
            time: m.samples[1].time,
        }
    }

    /// The flight as the page leaves it after opening it: analysed and on screen.
    pub(crate) fn open(app: &mut CometaApp, m: Mission) {
        let review = Arc::new(crate::player::Review::new(&m));
        app.missions.refresh = false;
        app.missions.detail = Some(Arc::new(crate::missions_ui::detail(
            &m,
            &review,
            "flight/0/",
        )));
        app.missions.history = vec![Arc::new(m.clone())];
        app.missions.chosen = Some(Arc::new(m));
        app.missions.review = Some(review);
        app.menu_open = true;
        app.menu_tab = Tab::Replay;
        app.flights.open = true;
    }

    fn run(app: &mut CometaApp, name: &str, args: Value) -> Answer {
        command(app, name, &Args::of(args))
    }

    #[test]
    fn closing_a_review_invalidates_both_the_saved_name_and_its_folder() {
        let mut app = isolated_app();
        open(&mut app, flight(4));
        let root = tempfile::tempdir().unwrap();
        app.flights.saved = Some((app.missions.selection, root.path().join("first.json")));
        assert_eq!(review(&mut app)["saved"], "first.json");
        assert_eq!(
            target(&app, "saved", 0).unwrap().as_deref(),
            Some(root.path())
        );
        run(&mut app, "flights.close", json!({})).unwrap();
        open(&mut app, flight(7));
        assert!(review(&mut app)["saved"].is_null());
        assert_eq!(target(&app, "saved", 0).unwrap(), None);
    }

    #[test]
    fn a_flight_opens_by_its_opaque_id_and_nothing_else() {
        let mut app = isolated_app();
        app.missions.history = vec![Arc::new(flight(4))];
        app.missions.refresh = false;
        for bad in [json!({}), json!({"id": "../secret"}), json!({"id": 3})] {
            assert!(run(&mut app, "flights.open", bad).is_err());
        }
        assert!(!app.flights.open);
        let shown = list(&mut app);
        let address = shown["rows"].as_str().unwrap().to_owned();
        let Some(Loan::Bytes(_, rows)) = lend(&app.flights.lent, &address[7..]) else {
            panic!("the rows are lent");
        };
        let rows: Value = serde_json::from_slice(&rows).unwrap();
        run(&mut app, "flights.open", json!({"id": rows[0]["id"]})).unwrap();
        assert!(app.flights.open && app.missions.is_loading());
        run(&mut app, "flights.close", json!({})).unwrap();
        assert!(!app.flights.open && app.missions.chosen.is_none());
        // An old revision of the list is not served as the new one.
        assert!(lend(&app.flights.lent, "rows-99.json").is_none());
    }

    #[test]
    fn the_flight_under_way_opens_as_a_copy_and_goes_on() {
        let mut app = isolated_app();
        let live = || json!({"id": "live"});
        assert!(run(&mut app, "flights.open", live()).is_err());
        app.missions.refresh = false;
        app.journal.live = Some(flight(3));
        run(&mut app, "flights.open", live()).unwrap();
        while app.missions.is_loading() {
            app.missions.poll();
            std::thread::yield_now();
        }
        assert_eq!(app.missions.chosen.as_ref().unwrap().samples.len(), 3);
        assert_eq!(app.journal.live.as_ref().unwrap().samples.len(), 3);
    }

    #[test]
    fn photos_are_only_lent_for_the_flight_on_screen() {
        let mut app = isolated_app();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("foto.png");
        image::RgbImage::from_pixel(8, 8, image::Rgb([200, 10, 10]))
            .save(&path)
            .unwrap();
        let mut m = flight(4);
        m.photos = vec![photo(&path, &m)];
        open(&mut app, m);
        app.missions.selection = 7;
        assert_eq!(review(&mut app)["data"], "flight/7/data.json");
        let served = |rest: &str| lend(&app.flights.lent, rest).is_some();
        assert!(served("7/data.json") && served("7/thumb/0") && served("7/photo/0"));
        for refused in [
            "6/data.json",
            "7/thumb/1",
            "7/thumb/-1",
            "7/other/0",
            "7/../data.json",
            "7",
        ] {
            assert!(!served(refused), "{refused}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_photo_that_is_a_link_is_neither_shown_nor_opened() {
        let mut app = isolated_app();
        let dir = tempfile::tempdir().unwrap();
        let [real, link] = ["real.png", "link.png"].map(|name| dir.path().join(name));
        image::RgbImage::new(8, 8).save(&real).unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let mut m = flight(4);
        m.photos = [&real, &link].map(|path| photo(path, &m)).to_vec();
        open(&mut app, m);
        assert!(picture(&real, true).is_some() && picture(&link, true).is_none());
        assert_eq!(target(&app, "photo", 0), Ok(Some(real)));
        assert_eq!(target(&app, "photo", 1), Ok(None));
    }

    #[test]
    fn a_report_is_offered_and_opened_only_for_its_own_flight() {
        let mut app = isolated_app();
        // Its own id: other tests write the report of the same flight at the same time.
        let mut own = flight(4);
        own.id = "flight-report".into();
        open(&mut app, own);
        let root = cred::flights_dir();
        let folder = crate::report::export(app.missions.chosen.as_ref().unwrap(), &root).unwrap();
        assert_eq!(target(&app, "pdf", 0), Ok(None));
        app.missions.report = Some(folder.clone());
        assert_eq!(review(&mut app)["report"], true);
        let pdf = target(&app, "pdf", 0).unwrap().unwrap();
        assert!(pdf.ends_with("report.pdf"));
        assert!(target(&app, "anything", 0).is_err());
        assert!(run(&mut app, "review.open", json!({"what": "/etc/passwd"})).is_err());
        // The report of another flight is never this one's.
        let mut other = flight(4);
        other.id = "flight-other".into();
        open(&mut app, other);
        app.missions.report = Some(folder);
        assert_eq!(review(&mut app)["report"], false);
        assert_eq!(target(&app, "geojson", 0), Ok(None));
    }

    #[test]
    fn a_report_is_asked_for_once_however_often_it_is_pressed() {
        let mut app = isolated_app();
        open(&mut app, flight(4));
        for _ in 0..3 {
            run(&mut app, "review.export", json!({})).unwrap();
        }
        app.journal.close();
        assert_eq!(app.flights.exporting, Some(app.missions.selection));
        assert_eq!(std::iter::from_fn(|| app.journal.poll()).count(), 1);
    }

    #[test]
    fn a_save_dialog_answered_after_changing_flight_writes_nothing() {
        let mut app = isolated_app();
        open(&mut app, flight(4));
        let dir = tempfile::tempdir().unwrap();
        let (m, review) = (
            app.missions.chosen.clone().unwrap(),
            app.missions.review.clone().unwrap(),
        );
        let chosen_for = app.missions.selection;
        app.missions.clear_selection();
        let path = dir.path().join("late.json");
        let what = Export::Summary { details: false };
        write(
            &mut app,
            chosen_for,
            what,
            m.clone(),
            review.clone(),
            path.clone(),
        );
        app.player.finish_export();
        assert!(!path.exists());
        let what = Export::Summary { details: false };
        let now = app.missions.selection;
        write(&mut app, now, what, m, review, path.clone());
        app.player.finish_export();
        assert!(std::fs::read_to_string(path)
            .unwrap()
            .contains("cometa.review.v1"));
    }

    #[test]
    fn the_journal_switch_says_what_it_will_do() {
        let mut app = isolated_app();
        for on in [false, true] {
            run(&mut app, "flights.journal", json!({"on": on})).unwrap();
            assert_eq!(list(&mut app)["journal"]["on"], on);
        }
        assert!(run(&mut app, "flights.journal", json!({})).is_err());
    }
}
