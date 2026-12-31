//! Automatic USB level check. Only the single-use consent path can change
//! the board. No command is persisted, retried or carried across sessions.
use super::{link::FcLink, proto, Reading, REPLY_TIMEOUT};
use proto::cmd;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

static NEXT: AtomicU64 = AtomicU64::new(1);
const STABLE: Duration = Duration::from_secs(2);
const GAP: Duration = Duration::from_millis(180);
const LIMIT: f32 = 3.0;
const TOLERANCE: f32 = 0.3;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum LevelState {
    #[default]
    Checking,
    Unsupported,
    Unsafe,
    Busy,
    ReviewSensor,
    Ready,
    Level,
    Pending,
    Verified,
    Review,
    Unknown,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Level {
    pub state: LevelState,
    pub angles: Option<[f32; 2]>,
    pub ticket: Option<u64>,
}

impl Level {
    pub(super) fn invalidate(&mut self) {
        *self = Self {
            state: if self.state == LevelState::Pending || self.state == LevelState::Unknown {
                LevelState::Unknown
            } else {
                LevelState::Checking
            },
            ..Self::default()
        };
    }
}

// Private constructor. The link needs this non-Clone token for exactly one 205.
pub(super) struct Permit(());

#[derive(Default)]
pub(super) struct Monitor {
    pub level: Level,
    first: Option<(Instant, [f32; 2])>,
    last: Option<Instant>,
    pub sent: Option<Instant>,
    terminal: bool,
    count: u32,
}

fn supported(r: &Reading) -> bool {
    r.v2 == Some(true)
        && r.api == Some((1, 46))
        && r.version == Some((4, 5, 3))
        && r.variant.as_deref() == Some("BTFL")
        && r.board
            .as_ref()
            .is_some_and(|b| b.board_id == "SG47" && b.board_name == "BETAFPVG473")
        && r.uid_hash.is_some()
        && r.box_ids.as_ref().and_then(|v| v.first()) == Some(&0)
}

fn safe(r: &Reading) -> bool {
    use proto::sensor::{ACC, GYRO};
    // For API 1.46 only. With no battery the ESCs may be silent. Require
    // RXLOSS and reject every other arming inhibitor, including CLI and CALIB.
    const RXLOSS: u32 = 1 << 2;
    const NO_ESC: u32 = 1 << 20;
    r.status.as_ref().is_some_and(|s| {
        !s.armed()
            && s.arming_flag_count == 26
            && s.cpu_temp_c.is_some()
            && s.i2c_errors == 0
            && (s.arming_flags & !NO_ESC) == RXLOSS
            && !s.reboot_required
            && (s.sensors & (ACC | GYRO)) == (ACC | GYRO)
    }) && r.power_age_s < 0.65
        && r.battery
            .is_some_and(|b| b.cells == 0 && b.state == 3 && (0.0..1.0).contains(&b.vbat_v))
}

fn pose(r: &Reading) -> Option<[f32; 2]> {
    let a = r.attitude?;
    let imu = r.imu?;
    let [x, y, z] = imu.acc_g();
    let g = x.hypot(y).hypot(z);
    let pose = [a.roll_deg, a.pitch_deg];
    if z < 0.90
        || !(0.95..=1.05).contains(&g)
        || !pose.iter().all(|v| v.is_finite() && v.abs() <= LIMIT)
        || (y.atan2(z).to_degrees() - pose[0]).abs() > 0.6
        || (x.atan2(y.hypot(z)).to_degrees() - pose[1]).abs() > 0.6
        || imu.gyro_dps().iter().any(|v| v.abs() > 2.0)
    {
        return None;
    }
    Some(pose)
}

fn close(a: [f32; 2], b: [f32; 2]) -> bool {
    a.into_iter()
        .zip(b)
        .all(|(x, y)| (x - y).abs() <= TOLERANCE)
}

impl Monitor {
    pub fn new(previous: Level) -> Self {
        let mut m = Self::default();
        if matches!(previous.state, LevelState::Pending | LevelState::Unknown) {
            m.finish(LevelState::Unknown, None);
        }
        m
    }

    pub fn reset(&mut self, reason: LevelState) {
        self.count = 0;
        self.first = None;
        self.last = None;
        if !self.terminal {
            self.level = Level {
                state: if self.sent.is_some() {
                    LevelState::Pending
                } else {
                    reason
                },
                ..Level::default()
            };
        }
    }

    fn finish(&mut self, state: LevelState, angles: Option<[f32; 2]>) {
        self.terminal = true;
        self.level = Level {
            state,
            angles,
            ticket: None,
        };
    }

    pub fn observe(&mut self, r: &Reading, now: Instant) {
        use LevelState::*;
        if self.terminal {
            return;
        }
        if let Some(sent) = self.sent {
            if now.duration_since(sent) > Duration::from_secs(12)
                || !supported(r)
                || r.status.as_ref().is_none_or(|s| s.armed())
                || r.battery
                    .is_none_or(|b| b.cells != 0 || b.state != 3 || b.vbat_v >= 1.0)
                || r.imu
                    .is_none_or(|i| i.gyro_dps().iter().any(|v| v.abs() > 2.0))
            {
                self.finish(Unknown, None);
                return;
            }
            // Betaflight takes 400 samples and then saves. Its immediate ACK
            // says nothing about completion. Discard the settling interval.
            if now.duration_since(sent) < Duration::from_secs(2) {
                return;
            }
        }
        if !supported(r) {
            self.reset(Unsupported);
            return;
        }
        if r.axis_test.is_running() || r.failsafe_test.is_running() {
            self.reset(Busy);
            return;
        }
        if !safe(r) {
            self.reset(Unsafe);
            return;
        }
        let Some(a) = pose(r) else {
            self.reset(ReviewSensor);
            return;
        };
        let flat = |angles: [f32; 2]| angles.iter().all(|v| v.abs() < 1.0);
        if self.last.is_none_or(|t| now.duration_since(t) > GAP)
            || self
                .first
                .is_none_or(|(_, base)| !close(base, a) || flat(base) != flat(a))
        {
            self.reset(Checking);
            self.first = Some((now, a));
        }
        self.last = Some(now);
        self.count = self.count.saturating_add(1);
        self.level.angles = Some(a);
        let Some((since, _)) = self.first else {
            return;
        };
        if now.duration_since(since) < STABLE || self.count < 36 {
            return;
        }
        let flat = flat(a);
        if self.sent.is_some() {
            self.finish(if flat { Verified } else { Review }, Some(a));
        } else if flat {
            self.level.state = Level;
            self.level.ticket = None;
        } else {
            self.level.state = Ready;
            self.level
                .ticket
                .get_or_insert_with(|| NEXT.fetch_add(1, Ordering::Relaxed));
        }
    }

    // Recheck identity, trims, power, motion and arm status on this very
    // transport. Never accept a cached successful reading on timeout.
    fn recheck(&self, link: &mut FcLink, base: &Reading) -> bool {
        let read = |l: &mut FcLink, code| l.request(code, REPLY_TIMEOUT).ok();
        if !link.v2 {
            return false;
        }
        let mut r = Reading {
            uid_hash: read(link, cmd::UID)
                .and_then(|d| proto::uid(&d))
                .filter(|uid| *uid != [0; 12] && *uid != [255; 12])
                .map(|u| super::link::short_hash(&u)),
            ..Reading::default()
        };
        if r.uid_hash.is_none() || r.uid_hash != base.uid_hash {
            return false;
        }
        r.battery = read(link, cmd::BATTERY_STATE).and_then(|d| proto::battery_state(&d));
        r.attitude = read(link, cmd::ATTITUDE).and_then(|d| proto::attitude(&d));
        r.imu = read(link, cmd::RAW_IMU).and_then(|d| proto::raw_imu(&d));
        r.status = read(link, cmd::STATUS_EX).and_then(|d| proto::status(&d));
        safe(&r)
            && pose(&r)
                .zip(self.level.angles)
                .is_some_and(|(a, b)| close(a, b) && a.iter().any(|v| v.abs() >= 1.0))
    }

    pub fn confirm(
        &mut self,
        link: &mut FcLink,
        r: &Reading,
        ticket: u64,
        requested: Instant,
        stop: &AtomicBool,
    ) {
        if self.terminal
            || self.level.ticket != Some(ticket)
            || self.level.state != LevelState::Ready
        {
            return;
        }
        let fresh = || {
            let recent = |t| super::level_time().saturating_duration_since(t) < GAP;
            recent(requested) && self.last.is_some_and(recent) && !stop.load(Ordering::Acquire)
        };
        if !fresh()
            || !supported(r)
            || !safe(r)
            || r.axis_test.is_running()
            || r.failsafe_test.is_running()
        {
            self.reset(LevelState::Checking);
            return;
        }
        if !link.zero_trims() {
            self.finish(LevelState::ReviewSensor, None);
            return;
        }
        if !self.recheck(link, r) || !fresh() {
            self.reset(LevelState::ReviewSensor);
            return;
        }
        self.sent = Some(super::level_time());
        self.reset(LevelState::Pending);
        if !link.calibrate(Permit(())) {
            self.finish(LevelState::Unknown, None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bench::{
        mock::{MockFc, Scenario},
        mock_state,
    };

    fn tilted() -> Scenario {
        Scenario {
            attitude: [21, 3, 87],
            acc: [-14, 75, 2119],
            ..Scenario::usb_only()
        }
    }

    fn window(m: &mut Monitor, r: &Reading, end: Instant) {
        for i in (0..=50).rev() {
            m.observe(r, end - Duration::from_millis(i * 40));
        }
    }

    fn ready() -> (Monitor, Reading, u64) {
        let r = mock_state(tilted()).reading;
        let mut m = Monitor::default();
        window(&mut m, &r, Instant::now());
        assert_eq!(m.level.state, LevelState::Ready);
        let ticket = m.level.ticket.unwrap();
        (m, r, ticket)
    }

    #[test]
    fn needs_a_continuous_still_window_with_known_status_and_usb_only_power() {
        let (mut m, r, ticket) = ready();
        let mut now = Instant::now();
        for change in [
            (|r: &mut Reading| r.version = Some((4, 5, 4))) as fn(&mut Reading),
            |r| r.v2 = Some(false),
            |r| r.uid_hash = None,
            |r| r.box_ids = None,
            |r| r.battery = None,
            |r| r.power_age_s = 1.,
            |r| r.status = None,
            |r| r.imu = None,
            |r| r.attitude = None,
            |r| r.status.as_mut().unwrap().sensors = 0,
            |r| r.status.as_mut().unwrap().mode_flags |= 1,
            |r| r.status.as_mut().unwrap().arming_flags = 0,
            |r| r.status.as_mut().unwrap().arming_flags |= 1 << 13,
            |r| r.battery.as_mut().unwrap().cells = 1,
            |r| r.battery.as_mut().unwrap().vbat_v = 3.9,
            |r| r.imu.as_mut().unwrap().gyro[2] = 65,
            |r| r.imu.as_mut().unwrap().acc[2] *= -1,
            |r| r.imu.as_mut().unwrap().acc[1] = 0,
            |r| r.attitude.as_mut().unwrap().roll_deg = 3.1,
            |r| r.axis_test.start(Default::default()),
            |r| r.failsafe_test.start(),
        ] {
            let mut bad = r.clone();
            change(&mut bad);
            m.observe(&bad, now);
            assert!(m.level.ticket.is_none());
            now += Duration::from_millis(40);
            m.observe(&r, now);
            assert_eq!(m.level.state, LevelState::Checking);
            now += Duration::from_secs(2);
            window(&mut m, &r, now);
            assert_ne!(m.level.ticket, Some(ticket));
            assert_eq!(m.level.state, LevelState::Ready);
        }
        m.observe(&r, now + Duration::from_secs(1));
        assert!(m.level.ticket.is_none());
    }

    #[test]
    fn rechecks_the_wire_after_consent_and_refuses_a_moved_or_changed_board() {
        for scenario in [
            Scenario {
                armed: true,
                ..tilted()
            },
            Scenario {
                arming_flags: 0,
                ..tilted()
            },
            Scenario {
                acc_trim: [0, 1],
                ..tilted()
            },
            Scenario {
                uid: [8; 12],
                ..tilted()
            },
            Scenario {
                gyro: [40, 0, 0],
                ..tilted()
            },
            Scenario {
                vbat_cv: 415,
                ..tilted()
            },
            Scenario {
                attitude: [25, 3, 87],
                acc: [-14, 92, 2119],
                ..tilted()
            },
        ] {
            let (mut m, r, t) = ready();
            let fc = MockFc::new(scenario);
            let log = fc.log();
            let mut link = FcLink::new(Box::new(fc));
            m.confirm(&mut link, &r, t, Instant::now(), &AtomicBool::new(false));
            assert!(!log.lock().unwrap().received.contains(&205));
            assert!(m.level.ticket.is_none());
        }
    }

    #[test]
    fn stale_cancelled_and_previous_session_consent_cannot_be_replayed() {
        let (mut m, r, t) = ready();
        let fc = MockFc::new(tilted());
        let log = fc.log();
        let mut link = FcLink::new(Box::new(fc));
        let stop = AtomicBool::new(false);
        m.confirm(
            &mut link,
            &r,
            t,
            Instant::now() - Duration::from_secs(1),
            &stop,
        );
        window(&mut m, &r, Instant::now());
        m.confirm(&mut link, &r, t, Instant::now(), &stop);
        let next = m.level.ticket.unwrap();
        m.confirm(&mut link, &r, next, Instant::now(), &AtomicBool::new(true));
        let mut other = Monitor::new(m.level);
        window(&mut other, &r, Instant::now());
        other.confirm(&mut link, &r, next, Instant::now(), &stop);
        assert!(log.lock().unwrap().received.is_empty());
    }

    fn send(rejected: bool) -> (Monitor, Reading) {
        let (mut m, r, t) = ready();
        let fc = MockFc::new(Scenario {
            reject_calibration: rejected,
            ..tilted()
        });
        let log = fc.log();
        let mut link = FcLink::new(Box::new(fc));
        for _ in 0..2 {
            m.confirm(&mut link, &r, t, Instant::now(), &AtomicBool::new(false));
        }
        assert!(m.level.ticket.is_none());
        assert_eq!(
            log.lock().unwrap().received,
            [
                240,
                cmd::UID,
                cmd::BATTERY_STATE,
                cmd::ATTITUDE,
                cmd::RAW_IMU,
                cmd::STATUS_EX,
                205
            ]
        );
        (m, r)
    }

    #[test]
    fn no_retry_after_rejection_interruption_motion_or_timeout() {
        let (rejected, _) = send(true);
        assert_eq!(rejected.level.state, LevelState::Unknown);
        let (mut m, r) = send(false);
        let mut old = m.level;
        old.invalidate();
        let mut new = Monitor::new(old);
        window(&mut new, &r, Instant::now());
        assert_eq!(new.level.state, LevelState::Unknown);
        m.observe(&r, Instant::now() + Duration::from_secs(13));
        assert_eq!(m.level.state, LevelState::Unknown);
        let (mut m, mut moved) = send(false);
        moved.imu.as_mut().unwrap().gyro[0] = 100;
        m.observe(&moved, Instant::now());
        assert_eq!(m.level.state, LevelState::Unknown);
    }

    #[test]
    fn an_ack_alone_cannot_verify_level() {
        let (mut m, r) = send(false);
        assert_eq!(m.level.state, LevelState::Pending);
        let post = Instant::now() + Duration::from_secs(4);
        window(&mut m, &r, post);
        assert_eq!(m.level.state, LevelState::Review);
        let (mut m, _) = send(false);
        let flat = mock_state(Scenario {
            acc: [0, 0, 2048],
            attitude: [0, 0, 87],
            ..tilted()
        })
        .reading;
        let end = Instant::now() + Duration::from_secs(4);
        m.observe(&flat, end - Duration::from_secs(3));
        assert_eq!(m.level.state, LevelState::Pending);
        window(&mut m, &flat, end);
        assert_eq!(m.level.state, LevelState::Verified);
        assert!(m.level.ticket.is_none());
        let mut plugged = Monitor::default();
        window(&mut plugged, &flat, end);
        assert_eq!(plugged.level.state, LevelState::Level);
        assert!(plugged.level.ticket.is_none());
    }
}
