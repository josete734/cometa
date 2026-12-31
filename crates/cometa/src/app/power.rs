//! ELRS inspection and per-pack accounting. This code never controls thrust.
//! A current counter is not a fuel gauge. A reserve estimate also requires a
//! full pack identified by the pilot, a working meter and sustained load.
use super::{CometaApp, ConfirmAction, Snapshot, Stage, Tone};
use crate::i18n::t;
use cometa_core::batteries::{BatteryPack, Charge, Run};
use cometa_core::drivers::crsf::{acknowledge_inspection, inspection_ready};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

/// Longer than this without the counter, and it may belong to another battery.
const PAUSE: Duration = Duration::from_secs(2);
/// Above this at rest a 1S LiHV pack keeps most of its charge.
const CHARGED_MV: u32 = 4000;

#[derive(Default)]
pub(super) struct Ledger {
    fuel: Option<Fuel>,
    session: Option<Session>,
    last: Option<Instant>,
    armed_at: Option<Instant>,
}

impl Ledger {
    /// What the pilot notes about a charge replaces what was being counted.
    pub(super) fn forget(&mut self, id: &str) {
        self.fuel = self.fuel.take().filter(|f| f.id != id);
    }
}

/// What is left in a pack that was full when it was first armed. It outlives a
/// disarm. A pause in the counter, a step back or another pack end it, because any
/// of them can be a new battery.
struct Fuel {
    id: String,
    cap: u32,
    start_mah: u32,
    drawn: u32,
    last: Instant,
    advanced: Instant,
    loaded: bool,
    loaded_s: f64,
    mean_ma: f64,
}

impl Fuel {
    fn new(p: &BatteryPack, now: Instant, mv: u32, mah: Option<u32>) -> Option<Self> {
        let cap = p
            .measurements
            .first()
            .map_or(p.capacity_mah, |m| m.mah.min(p.capacity_mah));
        let drawn = mah.filter(|n| *n <= cap / 5)?;
        ((100..=20_000).contains(&cap) && p.recent_full_mark() && mv >= CHARGED_MV).then(|| Self {
            id: p.id.clone(),
            cap,
            start_mah: drawn,
            drawn,
            last: now,
            advanced: now,
            loaded: false,
            loaded_s: 0.,
            mean_ma: 0.,
        })
    }
    /// False when the charge is no longer known.
    fn observe(&mut self, now: Instant, ma: i32, mah: Option<u32>, loaded: bool) -> bool {
        let dt = now.saturating_duration_since(self.last);
        let Some(mah) = mah.filter(|n| *n >= self.drawn && dt <= PAUSE) else {
            return false;
        };
        // Under 1 A a good counter can take longer than the check below to move.
        if mah > self.drawn || ma < 1000 {
            self.advanced = now;
        }
        self.last = now;
        self.drawn = mah;
        // The mean waits while the throttle is at its floor, it does not start again.
        self.loaded = loaded && ma >= 1000;
        if self.loaded {
            let dt = dt.as_secs_f64();
            self.loaded_s += dt;
            let ma = f64::from(ma);
            self.mean_ma = if self.mean_ma == 0. {
                ma
            } else {
                self.mean_ma + (1. - (-dt / 6.).exp()) * (ma - self.mean_ma)
            };
        }
        true
    }
    fn current_estimate(&self, now: Instant, mv: u32) -> Option<(u8, Option<u32>)> {
        if now.checked_duration_since(self.last)? > PAUSE {
            return None;
        }
        self.estimate(mv)
    }

    /// Percentage left, and seconds down to a 20 % reserve once the load is known.
    fn estimate(&self, mv: u32) -> Option<(u8, Option<u32>)> {
        // Never show a full pack when the counter is not advancing.
        if self.drawn < self.start_mah + 2
            || self.drawn > self.cap
            || mv <= 3500
            || self.last.saturating_duration_since(self.advanced) >= Duration::from_secs(5)
        {
            return None;
        }
        let time = (self.loaded && self.loaded_s >= 8.).then(|| {
            let budget = (self.cap * 4 / 5).saturating_sub(self.drawn);
            let seconds = (f64::from(budget) * 3600. / self.mean_ma).min(3590.) as u32;
            // The mean predicts the next current within some 20 %: seconds would be a lie.
            seconds / 10 * 10
        });
        Some((((self.cap - self.drawn) * 100 / self.cap) as u8, time))
    }
}

/// One arm, for the history of its pack.
struct Session {
    id: String,
    armed_at: Instant,
    last: Instant,
    start_mah: Option<u32>,
    drawn: Option<u32>,
    min_mv: u32,
    peak_ma: i32,
    charged: bool,
    // Slow voltage and current. What is left over them, multiplied, gives the
    // resistance without the drop of the discharge itself.
    slow: (f64, f64),
    volt_amps: f64,
    amps2: f64,
}

impl Session {
    fn new(id: &str, now: Instant, mv: u32, ma: i32, mah: Option<u32>) -> Self {
        Self {
            id: id.to_owned(),
            armed_at: now,
            last: now,
            start_mah: mah,
            drawn: mah,
            min_mv: mv,
            peak_ma: ma,
            charged: mv >= CHARGED_MV,
            slow: (f64::from(mv), f64::from(ma) / 1000.),
            volt_amps: 0.,
            amps2: 0.,
        }
    }
    fn observe(&mut self, now: Instant, mv: u32, ma: i32, mah: Option<u32>) {
        let dt = now.saturating_duration_since(self.last);
        self.last = now;
        self.min_mv = self.min_mv.min(mv);
        self.peak_ma = self.peak_ma.max(ma);
        // The counter is a running total: a pause loses nothing, a step back loses it all.
        self.drawn = mah.filter(|n| self.drawn.is_some_and(|old| *n >= old));
        let (mv, amps, dt) = (f64::from(mv), f64::from(ma) / 1000., dt.as_secs_f64());
        if dt > PAUSE.as_secs_f64() {
            self.slow = (mv, amps);
            return;
        }
        let k = 1. - (-dt / 8.).exp();
        self.slow.0 += k * (mv - self.slow.0);
        self.slow.1 += k * (amps - self.slow.1);
        self.volt_amps += (mv - self.slow.0) * (amps - self.slow.1) * dt;
        self.amps2 += (amps - self.slow.1).powi(2) * dt;
    }
    /// Voltage lost per amp. A hover does not move the current enough to tell.
    fn mohm(&self) -> Option<u32> {
        let value = -self.volt_amps / self.amps2;
        (self.charged && self.amps2 >= 100. && (5. ..=300.).contains(&value))
            .then_some(value.round() as u32)
    }
    fn finish(&self, incident: bool) -> Run {
        Run {
            when: 0,
            seconds: self.last.saturating_duration_since(self.armed_at).as_secs() as u32,
            min_mv: self.min_mv,
            peak_ma: self.peak_ma,
            used_mah: self
                .drawn
                .zip(self.start_mah)
                .map(|(end, start)| end - start)
                .filter(|n| *n > 0),
            incident,
            mohm: self.mohm(),
        }
    }
}

/// The driver withdraws a battery reading after three seconds.
fn reading(s: &Snapshot) -> Option<(Instant, u32, i32, Option<u32>)> {
    if s.stage != Stage::Live || s.link_health.is_none() {
        return None;
    }
    let b = s.batt?;
    if !(2000..=4500).contains(&b.voltage_mv) || !(0..=80000).contains(&b.current_ma) {
        return None;
    }
    Some((
        s.crsf_power.at?,
        b.voltage_mv,
        b.current_ma,
        s.crsf_power.drawn_mah,
    ))
}

impl CometaApp {
    pub(super) fn inspection_needed(&self) -> bool {
        self.batteries.inspect_elrs || self.snapshot.crsf_power.inspect
    }
    pub(super) fn ask_inspection(&mut self) {
        if self.demo.is_some()
            || !self.inspection_needed()
            || !inspection_ready(&self.snapshot, Instant::now())
        {
            return;
        }
        self.open_confirm(t("Revisar motores"),t("Confirma que revisaste motores, hélices y batería sin alimentación. El dron seguirá desarmado."),t("He revisado el dron"),true,ConfirmAction::InspectElrs);
    }
    pub(super) fn confirm_inspection(&mut self) {
        if self.demo.is_some()
            || !self.inspection_needed()
            || !self.keys.focused
            || !inspection_ready(&self.snapshot, Instant::now())
            || !self
                .controller
                .shared
                .as_ref()
                .is_some_and(|s| acknowledge_inspection(s))
        {
            return;
        }
        self.snapshot.crsf_power.inspect = false;
        self.batteries.inspect_elrs = false;
        if self
            .batteries
            .save(&cometa_core::cred::config_dir())
            .is_err()
        {
            self.batteries.inspect_elrs = true;
            self.toast(t("No se pudo guardar la revisión"), Tone::Danger);
        }
    }

    /// True when the batteries changed and have to be written.
    #[must_use]
    pub(super) fn tick_power(&mut self) -> bool {
        if !self.is_elrs() || self.demo.is_some() {
            self.power = Ledger::default();
            return false;
        }
        let mut changed = false;
        let incident = self.inspection_needed();
        let s = &self.snapshot;
        if s.crsf_power.inspect && !self.batteries.inspect_elrs {
            self.batteries.inspect_elrs = true;
            changed = true;
            self.controller
                .log
                .warn("[crsf] high_current inspect_before_rearm=true");
        }
        // CTRL going low or the link disappearing does not end a session.
        // Wait for Betaflight to report disarmed after the successful write.
        if s.stage == Stage::Live
            && s.dry
            && s.fc_armed() == Some(false)
            && !s.crsf_gas.awaiting_disarm
        {
            self.power.armed_at = None;
            if let Some(run) = self.power.session.take() {
                if let Some(pack) = self.batteries.packs.iter_mut().find(|p| p.id == run.id) {
                    pack.record_use(run.finish(incident));
                    changed = true;
                }
            }
        }
        let armed = !s.dry && s.fc_armed() == Some(true) && s.crsf_gas.confirmed;
        if armed {
            self.power.armed_at.get_or_insert_with(Instant::now);
        }
        if let Some((at, mv, ma, mah)) = reading(s).filter(|r| self.power.last != Some(r.0)) {
            self.power.last = Some(at);
            let pack = self.batteries.active().filter(|p| p.cells == 1);
            let above = !s.dry && s.last_sticks[2] > cometa_core::crsf::axis_to_channel(-1.);
            self.power.fuel = self
                .power
                .fuel
                .take()
                .filter(|f| pack.is_some_and(|p| p.id == f.id));
            if self
                .power
                .fuel
                .as_mut()
                .is_some_and(|f| !f.observe(at, ma, mah, above))
            {
                self.power.fuel = None;
            }
            if armed {
                if let (None, Some(pack)) = (&self.power.session, pack) {
                    self.power.session = Some(Session::new(&pack.id, at, mv, ma, mah));
                    // Only here: a counter that starts again in flight is not a new charge.
                    if self.power.fuel.is_none() {
                        self.power.fuel = Fuel::new(pack, at, mv, mah);
                    }
                    // Spent already: closing Cometa in flight must not leave it as full.
                    if pack.charge != Charge::Unknown {
                        let id = pack.id.clone();
                        if let Some(pack) = self.batteries.packs.iter_mut().find(|p| p.id == id) {
                            pack.mark_charge(Charge::Unknown);
                            changed = true;
                        }
                    }
                }
                if let Some(run) = &mut self.power.session {
                    run.observe(at, mv, ma, mah);
                }
            }
        }
        changed
    }

    /// Betaflight does not say when it takes off, only when it arms.
    pub(super) fn armed_s(&self) -> Option<f64> {
        Some(self.power.armed_at?.elapsed().as_secs_f64())
    }

    /// Percentage and seconds left by the counter, if they are known right now.
    pub(super) fn fuel(&self) -> Option<(u8, Option<u32>)> {
        self.fuel_at(Instant::now())
    }

    pub(super) fn fuel_at(&self, now: Instant) -> Option<(u8, Option<u32>)> {
        let (at, mv, ..) = reading(&self.snapshot).filter(|_| self.is_elrs())?;
        let fuel = self.power.fuel.as_ref().filter(|f| f.last == at)?;
        fuel.current_estimate(now, mv)
    }

    pub(super) fn power_instrument(&self, source: &str) -> Value {
        let elrs = source == "elrs";
        let now = Instant::now();
        let temp = self.temperature(now);
        let still = self.repeated_hdmi(now);
        let offline = self.p1_offline(now);
        if self.demo.is_some() || !elrs && (source != "capture" || temp.is_none() && !offline) {
            return Value::Null;
        }
        let s = &self.snapshot;
        let data = reading(s).filter(|_| elrs);
        json!({"amps":data.map(|(_,_,ma,_)|f64::from(ma)/1000.),
               "mah":data.and_then(|(_,_,_,n)|n),
               "seconds":self.fuel().and_then(|v|v.1),"temp":temp.filter(|_| !still && !offline), "still":still, "offline":offline,
               "hot":temp.is_some_and(|c|c>=super::p1::WARN_C),
               "high":data.is_some() && s.crsf_power.high(now)})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cometa_core::batteries::Charge;

    fn full() -> BatteryPack {
        let mut p = BatteryPack::new("Test", 1, 680);
        p.mark_charge(Charge::Full);
        p
    }

    #[test]
    fn estimate_counts_pre_arm_draw_and_survives_the_throttle_floor() {
        let now = Instant::now();
        let after = |ms| now + Duration::from_millis(ms);
        let mut f = Fuel::new(&full(), now, 4200, Some(10)).unwrap();
        assert_eq!(f.estimate(4200), None);
        for i in 1..=34 {
            assert!(f.observe(after(250 * i), 6000, Some(10 + i as u32 / 2), true));
            if i == 30 {
                assert_eq!(f.estimate(3800), Some((96, None)));
            }
        }
        // (680 * 0.8 - 27) mAh at 6 A are 310 s.
        assert_eq!(f.estimate(3800), Some((96, Some(310))));
        assert_eq!(
            f.current_estimate(after(10500), 3800),
            Some((96, Some(310)))
        );
        assert_eq!(f.current_estimate(after(10501), 3800), None);
        assert_eq!(f.current_estimate(after(11501), 3800), None);
        assert_eq!(f.estimate(3500), None);
        assert!(f.observe(after(9000), 500, Some(28), false));
        assert_eq!(f.estimate(3900), Some((95, None)));
        // Disarmed for a while, under the current that would move the counter in time.
        for i in 0..20 {
            assert!(f.observe(after(10_000 + 1000 * i), 400, Some(28), false));
        }
        assert_eq!(f.estimate(3900), Some((95, None)));
        assert!(f.observe(after(29_500), 6000, Some(29), true));
        assert_eq!(f.estimate(3800), Some((95, Some(300))));
    }

    #[test]
    fn no_estimate_with_unknown_charge_stalled_or_discontinuous_counter() {
        let now = Instant::now();
        let after = |ms| now + Duration::from_millis(ms);
        for (pack, mv, start) in [
            (BatteryPack::new("Unknown", 1, 680), 4200, Some(0)),
            (full(), 3900, Some(0)),
            (full(), 4100, Some(150)),
            (full(), 4100, None),
        ] {
            assert!(Fuel::new(&pack, now, mv, start).is_none());
        }
        let mut f = Fuel::new(&full(), now, 4200, Some(0)).unwrap();
        for i in 1..=11 {
            assert!(f.observe(after(500 * i), 5000, Some(2), true));
        }
        assert_eq!(f.estimate(3800), None);
        for (delay, value) in [(6000, Some(1)), (6000, None), (9000, Some(4))] {
            let mut f = Fuel::new(&full(), after(5500), 4200, Some(2)).unwrap();
            assert!(!f.observe(after(delay), 5000, value, true));
        }
    }

    #[test]
    fn external_measurement_cannot_raise_the_budget() {
        let now = Instant::now();
        let mut p = full();
        for (value, budget) in [(590, 590), (701, 680)] {
            assert!(p.measure(value));
            assert_eq!(Fuel::new(&p, now, 4200, Some(0)).unwrap().cap, budget);
        }
    }

    #[test]
    fn a_session_keeps_its_draw_across_a_pause_but_not_a_reset() {
        let now = Instant::now();
        let at = |s| now + Duration::from_secs(s);
        let mut run = Session::new("a", now, 4100, 1500, Some(10));
        run.observe(at(1), 3900, 9000, Some(12));
        run.observe(at(8), 3700, 6000, Some(27));
        let done = run.finish(true);
        assert_eq!((done.used_mah, done.seconds), (Some(17), 8));
        assert_eq!((done.min_mv, done.peak_ma), (3700, 9000));
        assert!(done.incident);
        run.observe(at(9), 3700, 6000, Some(3));
        run.observe(at(10), 3700, 6000, Some(40));
        assert_eq!(run.finish(false).used_mah, None);
    }

    /// 32 mΩ seen through telemetry in tenths of a volt and of an amp, with the
    /// voltage also falling because the pack empties.
    #[test]
    fn resistance_needs_a_charged_pack_and_a_flight_that_moves_the_current() {
        let now = Instant::now();
        let fly = |start_mv: f64, swing: f64| {
            let mut run = Session::new("a", now, start_mv as u32, 5000, Some(0));
            for i in 1..600 {
                let t = f64::from(i) * 0.15;
                let amps = (5. + swing * (t * 0.9).sin() + 0.5 * swing * (t * 2.3).sin()).max(0.5);
                let mv = start_mv - 3. * t - 32. * (amps - 5.);
                let tenth = |v: f64| (v * 10.).round() / 10.;
                run.observe(
                    now + Duration::from_secs_f64(t),
                    (tenth(mv / 1000.) * 1000.) as u32,
                    (tenth(amps) * 1000.) as i32,
                    Some(i as u32 / 6),
                );
            }
            run.finish(false).mohm
        };
        let got = fly(4100., 3.).unwrap();
        assert!((28..=36).contains(&got), "{got} mΩ");
        assert_eq!(fly(3800., 3.), None);
        assert_eq!(fly(4100., 0.2), None);
    }
}
