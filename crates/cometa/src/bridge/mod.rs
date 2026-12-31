//! Link between the app and its interface.
//!
//! The page (`ui/`) draws named slices of state and asks for commands. Every
//! fact and every rule stays on this side: a command goes through the same
//! gates as a key or a gamepad button, whatever the page believes.
//!
//! Three kinds of threads: the window owns the main one (`shell`), the app has
//! its own (`run`) and each page has a reader and a writer (`server`). The app
//! never waits for the page or for a dialog.

#[cfg(test)]
mod contract;
mod input;
mod server;

pub(crate) use server::{Loan, Outbox, INSET, MAIN};
// The zone of the flights sends its film here.
#[allow(unused_imports)]
pub(crate) use server::REPLAY;

use crate::app::{AppOptions, CometaApp};
use crate::keys::Key;
use crate::shell::ShellEvent;
use crate::theme::Tone;
use cometa_core::awake::Awake;
use serde::{de::DeserializeOwned, Deserialize};
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tao::event_loop::EventLoopProxy;

/// The app advances at the pace of the screen.
const TURN: Duration = Duration::from_micros(16_667);
/// A page that comes back does it in a quarter of a second. One that has not
/// by now is dead, and the web view of Windows does not tell us.
const LOST: Duration = Duration::from_millis(1500);
/// What a page needs to load on a slow computer, before trying once more.
const RELOAD: Duration = Duration::from_secs(10);

type Job = Box<dyn FnOnce(&mut CometaApp) + Send>;

pub(crate) enum Msg {
    Open(u64, Arc<Outbox>),
    Page(u64, FromPage),
    Closed(u64),
    /// The close button of the window, or Quit in the menu.
    Quit,
    /// The window changed by itself (the green button on a Mac).
    Fullscreen(bool),
    Run(Job),
}

/// What the page says. Mirrors `ui/src/bridge/client.ts` and `keys.ts`.
#[derive(Deserialize)]
#[serde(tag = "t", rename_all = "lowercase")]
pub(crate) enum FromPage {
    Sub {
        k: HashSet<String>,
    },
    C {
        id: u64,
        n: String,
        #[serde(default)]
        a: Map<String, Value>,
    },
    Key(KeyPress),
    Hb(Beat),
    Ack {
        ch: u8,
        seq: u32,
    },
    See {
        ch: u8,
        w: u32,
        h: u32,
    },
    /// What the simulator's renderer in the page sends.
    #[serde(skip)]
    Pixels(Vec<u8>),
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub(crate) struct KeyPress {
    k: Key,
    d: bool,
    r: bool,
    shift: bool,
    ctrl: bool,
    alt: bool,
    meta: bool,
    typing: bool,
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub(crate) struct Beat {
    down: Vec<Key>,
    focus: bool,
    typing: bool,
    /// The «land now» button.
    force: bool,
}

/// One piece of state for the page.
pub(crate) struct Slice {
    name: &'static str,
    /// Shortest time between two looks. A command or a key looks at once.
    every: Duration,
    /// The rest are only computed while a screen shows them.
    always: bool,
    make: fn(&mut CometaApp) -> Value,
}

/// `every_ms` 0: on every turn.
pub(crate) const fn slice(
    name: &'static str,
    every_ms: u64,
    make: fn(&mut CometaApp) -> Value,
) -> Slice {
    Slice {
        name,
        every: Duration::from_millis(every_ms),
        always: false,
        make,
    }
}

pub(crate) const fn always(
    name: &'static str,
    every_ms: u64,
    make: fn(&mut CometaApp) -> Value,
) -> Slice {
    Slice {
        always: true,
        ..slice(name, every_ms, make)
    }
}

/// What a command answers. `Ok(None)`: it belongs to another zone. An error says
/// what was wrong with the order; the app itself tells the pilot why it said no.
pub(crate) type Answer = Result<Option<Value>, String>;
/// Done, with nothing to add.
pub(crate) const DONE: Answer = Ok(Some(Value::Null));

/// One part of the interface: what it shows and what it can ask for.
pub(crate) struct Zone {
    /// Before the first page: what this part lends by address (`Host::lend`).
    pub(crate) open: fn(&CometaApp),
    pub(crate) slices: &'static [Slice],
    pub(crate) command: fn(&mut CometaApp, &str, &Args) -> Answer,
    /// Situations that, together, show every shape its slices can take.
    #[cfg(test)]
    pub(crate) scenes: fn() -> Vec<CometaApp>,
}

const ZONES: &[Zone] = &[
    crate::app::cockpit::ZONE,
    crate::app::connect::ZONE,
    crate::app::bench::ZONE,
    crate::app::maps::ZONE,
    crate::app::lab::ZONE,
    crate::app::airspace::ZONE,
    crate::app::plan::ZONE,
    crate::app::flights::ZONE,
    crate::app::film::ZONE,
    crate::app::vision::ZONE,
    crate::app::models::ZONE,
    crate::app::world::ZONE,
    crate::app::training::ZONE,
    crate::app::assistant::ZONE,
    crate::app::broadcast::ZONE,
    crate::app::settings::ZONE,
    crate::app::system::ZONE,
    crate::app::pad::ZONE,
    crate::app::log::ZONE,
    crate::app::panel::ZONE,
    crate::basemap::ZONE,
];

/// The names of the tones in `ui/src/bridge/types.ts`.
pub(crate) fn tone(tone: Tone) -> &'static str {
    match tone {
        Tone::Ok => "ok",
        Tone::Info => "info",
        Tone::Warn => "warn",
        Tone::Danger => "danger",
        Tone::Neutral | Tone::Quiet => "idle",
    }
}

/// A control. `why`: what stops it, or what to know before pressing.
pub(crate) fn act(label: &str, can: bool, why: Option<String>) -> Value {
    json!({ "label": label, "can": can, "why": why })
}

/// The same control with something more to say about it.
pub(crate) fn act_with(label: &str, can: bool, why: Option<String>, more: Value) -> Value {
    let mut act = act(label, can, why);
    if let (Value::Object(act), Value::Object(more)) = (&mut act, more) {
        act.extend(more);
    }
    act
}

/// Arguments of a command. Whatever is missing or has another type is refused
/// before anything runs.
pub(crate) struct Args(Map<String, Value>);

impl Args {
    #[cfg(test)]
    pub(crate) fn of(args: Value) -> Self {
        Self(args.as_object().cloned().unwrap_or_default())
    }
    pub(crate) fn str(&self, name: &str) -> Result<&str, String> {
        self.0.get(name).and_then(Value::as_str).ok_or(name.into())
    }
    pub(crate) fn num(&self, name: &str) -> Result<f64, String> {
        self.0
            .get(name)
            .and_then(Value::as_f64)
            .filter(|n| n.is_finite())
            .ok_or(name.into())
    }
    pub(crate) fn bool(&self, name: &str) -> Result<bool, String> {
        self.0.get(name).and_then(Value::as_bool).ok_or(name.into())
    }
    /// Check a variable-size input before cloning its JSON for deserialization.
    pub(crate) fn list_len(&self, name: &str) -> Option<usize> {
        self.0.get(name)?.as_array().map(Vec::len)
    }
    /// Lists and structures.
    pub(crate) fn get<T: DeserializeOwned>(&self, name: &str) -> Result<T, String> {
        let value = self.0.get(name).cloned().ok_or(name)?;
        serde_json::from_value(value).map_err(|_| name.into())
    }
}

/// The open page as the app sees it.
#[derive(Default)]
pub(crate) struct Page {
    pub(crate) out: Option<Arc<Outbox>>,
    /// The user is writing in a field.
    pub(crate) typing: bool,
    /// The «land now» button is held.
    pub(crate) force: bool,
}

impl Page {
    /// Moves the focus of the page from the gamepad: `up`, `down`, `left`,
    /// `right`, `ok` or `back`.
    pub(crate) fn nav(&self, to: &str) {
        if let Some(out) = &self.out {
            out.say(format!(r#"{{"t":"nav","d":"{to}"}}"#));
        }
    }
}

/// What the app may ask of the window and of the page server. Cloneable, so a
/// worker can finish its job on the app's thread.
#[derive(Clone)]
pub(crate) struct Host {
    window: Option<EventLoopProxy<ShellEvent>>,
    app: Sender<Msg>,
    lent: server::Lent,
}

impl Host {
    /// Nobody on the other side: tests and headless sessions.
    pub(crate) fn idle() -> Self {
        Self {
            window: None,
            app: channel().0,
            lent: Default::default(),
        }
    }

    pub(crate) fn window(&self, event: ShellEvent) {
        if let Some(window) = &self.window {
            let _ = window.send_event(event);
        }
    }

    /// Runs on the app's thread, between two turns.
    pub(crate) fn on_app(&self, job: impl FnOnce(&mut CometaApp) + Send + 'static) {
        let _ = self.app.send(Msg::Run(Box::new(job)));
    }

    /// Answers `<name>/…` addresses of the page from any thread.
    pub(crate) fn lend(
        &self,
        name: &'static str,
        lender: impl Fn(&str, &str) -> Option<Loan> + Send + Sync + 'static,
    ) {
        cometa_core::sync::lock(&self.lent).insert(name, Arc::new(lender));
    }

    /// The macOS menu carries translated titles: built again after a change of language.
    pub(crate) fn rebuild_menu(&self) {
        #[cfg(target_os = "macos")]
        {
            let app = self.app.clone();
            self.window(ShellEvent::Main(Box::new(move |_| crate::shell::menu(app))));
        }
    }

    /// Native dialogs live on the window's thread: flight goes on meanwhile.
    pub(crate) fn dialog(
        &self,
        build: impl FnOnce(rfd::FileDialog) -> Option<PathBuf> + Send + 'static,
        done: impl FnOnce(&mut CometaApp, PathBuf) + Send + 'static,
    ) {
        let host = self.clone();
        self.window(ShellEvent::Main(Box::new(move |window| {
            if let Some(path) = build(rfd::FileDialog::new().set_parent(window)) {
                host.on_app(move |app| done(app, path));
            }
        })));
    }
}

/// Starts the server and the app's thread. Returns the address of the page.
pub(crate) fn start(
    window: EventLoopProxy<ShellEvent>,
    opts: AppOptions,
) -> std::io::Result<(String, Sender<Msg>)> {
    let (app, inbox) = channel();
    let host = Host {
        window: Some(window),
        app: app.clone(),
        lent: Default::default(),
    };
    let url = server::start(app.clone(), host.lent.clone())?;
    std::thread::Builder::new()
        .name("cometa-app".into())
        // The main thread this work used to live on has 8 MB on every system.
        .stack_size(8 << 20)
        .spawn(move || {
            let exit = host.clone();
            let run = std::panic::AssertUnwindSafe(|| run(opts, host, &inbox));
            // A broken app must not leave a live window behind: same exit code
            // as an unhandled panic, and the crash hook has already logged it.
            let code = std::panic::catch_unwind(run).map_or(101, |()| 0);
            exit.window(ShellEvent::Exit(code));
        })?;
    Ok((url, app))
}

fn run(opts: AppOptions, host: Host, inbox: &Receiver<Msg>) {
    let mut app = CometaApp::new(opts);
    app.host = host;
    for zone in ZONES {
        (zone.open)(&app);
    }
    let mut desk = Desk::new();
    let mut due = Instant::now();
    while !app.leaving {
        match inbox.recv_timeout(due.saturating_duration_since(Instant::now())) {
            Ok(message) => desk.receive(&mut app, message),
            Err(RecvTimeoutError::Timeout) => {
                // From the last due time and not from now: the system wakes this thread late,
                // and the delays would add up to a much slower rate.
                due = (due + TURN).max(Instant::now());
                desk.turn(&mut app);
            }
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    // Closing can take seconds: it gives the computer its Wi-Fi back.
    if let Some(page) = &app.page.out {
        page.say(r#"{"t":"bye"}"#.into());
    }
    app.shut_down();
}

/// The app's side of the open page.
struct Desk {
    input: input::Input,
    page: Option<u64>,
    asked: HashSet<String>,
    /// Last value sent of each slice and when it was computed.
    sent: HashMap<&'static str, (Instant, String)>,
    /// When to load the page again if nobody answers.
    reload: Option<Instant>,
    /// Since the app is up. None once the first page has said hello.
    born: Option<Instant>,
    zoom: f32,
    awake: Awake,
}

impl Desk {
    fn new() -> Self {
        Self {
            input: input::Input::default(),
            page: None,
            asked: HashSet::new(),
            sent: HashMap::new(),
            reload: None,
            born: Some(Instant::now()),
            zoom: 1.,
            awake: Awake::default(),
        }
    }

    fn receive(&mut self, app: &mut CometaApp, message: Msg) {
        match message {
            Msg::Open(id, out) => {
                self.input.lost();
                app.leave_lab();
                self.page = Some(id);
                self.asked.clear();
                self.sent.clear();
                app.page.out = Some(out);
                self.push(app, true);
                self.say(app, r#"{"t":"ready"}"#.into());
                self.reload = None;
                if let Some(born) = self.born.take() {
                    let ms = born.elapsed().as_millis();
                    cometa_core::logbuf::info("ui", &format!("page_ready ms={ms}"));
                    app.tell_lost_settings();
                }
            }
            Msg::Closed(id) if self.page == Some(id) => {
                self.input.lost();
                app.leave_lab();
                self.page = None;
                self.reload = Some(Instant::now() + LOST);
                app.page = Page::default();
                self.turn(app);
            }
            Msg::Page(id, message) if self.page == Some(id) => self.hear(app, message),
            // A page that already lost the link has nothing left to say.
            Msg::Closed(_) | Msg::Page(..) => {}
            Msg::Quit => {
                app.request_exit();
                self.turn(app);
            }
            Msg::Fullscreen(on) => app.window_is_fullscreen(on),
            Msg::Run(job) => {
                job(app);
                self.push(app, true);
            }
        }
    }

    fn hear(&mut self, app: &mut CometaApp, message: FromPage) {
        let now = Instant::now();
        match message {
            FromPage::Sub { k } => {
                // A screen that opens again starts from a fresh value.
                self.sent.retain(|name, _| k.contains(*name) || known(name));
                self.asked = k;
                self.push(app, true);
            }
            FromPage::C { id, n, a } => {
                let answer = obey(app, &n, a);
                crate::app::lab::invalidate(app);
                // A step only changes a private simulator. At display rates,
                // rebuilding every visible slice would stall the map camera.
                self.push(app, !crate::app::lab::is_step(&n));
                let reply = match answer {
                    Ok(value) => json!({"t": "r", "id": id, "ok": true, "v": value}),
                    Err(why) => json!({"t": "r", "id": id, "ok": false, "e": why}),
                };
                self.say(app, reply.to_string());
            }
            // Keys keep their order with the commands: each one gets its own turn.
            FromPage::Key(key) => {
                if self.input.key(now, key) {
                    self.turn(app);
                    self.push(app, true);
                }
            }
            FromPage::Hb(beat) => self.input.beat(now, beat),
            FromPage::Pixels(bytes) => crate::app::world::message(app, &bytes),
            FromPage::Ack { .. } | FromPage::See { .. } => {}
        }
    }

    fn turn(&mut self, app: &mut CometaApp) {
        let now = Instant::now();
        if self.reload.is_some_and(|at| at <= now) {
            app.host.window(ShellEvent::Reload);
            self.reload = Some(now + RELOAD);
        }
        app.keys = self.input.turn(now);
        app.page.typing = self.input.typing();
        app.page.force = self.input.holding();
        app.web_tick();
        let zoom = app.settings.ui_zoom;
        if zoom != self.zoom {
            self.zoom = zoom;
            app.host.window(ShellEvent::Zoom(zoom.into()));
        }
        self.awake.set(app.watched());
        self.push(app, false);
    }

    /// Sends the slices that are due and have changed.
    fn push(&mut self, app: &mut CometaApp, at_once: bool) {
        let Some(page) = app.page.out.clone() else {
            return;
        };
        let now = Instant::now();
        for slice in ZONES.iter().flat_map(|zone| zone.slices) {
            if !slice.always && !self.asked.contains(slice.name) {
                continue;
            }
            let last = self.sent.get(slice.name);
            if !at_once && last.is_some_and(|(at, _)| now.duration_since(*at) < slice.every) {
                continue;
            }
            let body = (slice.make)(app).to_string();
            let same = last.is_some_and(|(_, sent)| *sent == body);
            if !same {
                page.slice(
                    slice.name,
                    format!(r#"{{"t":"s","k":"{}","v":{body}}}"#, slice.name),
                );
            }
            self.sent.insert(slice.name, (now, body));
        }
    }

    fn say(&self, app: &CometaApp, body: String) {
        if let Some(page) = &app.page.out {
            page.say(body);
        }
    }
}

#[cfg(test)]
pub(crate) fn ask(app: &mut CometaApp, name: &str, args: Value) {
    obey(app, name, args.as_object().unwrap().clone()).unwrap();
}

/// Runs one command of the page.
fn obey(app: &mut CometaApp, name: &str, args: Map<String, Value>) -> Result<Value, String> {
    // A question on screen owns every order, as it owns every key: the button
    // was pressed on a page that had not shown it yet.
    if app.asking() && name != "confirm" {
        return Err("confirm".into());
    }
    let args = Args(args);
    for zone in ZONES {
        if let Some(value) = (zone.command)(app, name, &args)? {
            // A second command can uncover the cockpit before the next web tick.
            app.stop_covered_lesson();
            return Ok(value);
        }
    }
    Err(format!("{name}?"))
}

/// Slices sent whether or not a screen asked for them.
fn known(name: &str) -> bool {
    ZONES
        .iter()
        .flat_map(|zone| zone.slices)
        .any(|slice| slice.always && slice.name == name)
}
