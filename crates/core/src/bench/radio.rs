//! What the receiver has given since the board was plugged in: how far each
//! channel has gone, where the sticks rest, how much they tremble there and
//! whether the link drops.
//!
//! Only channels read between two answers that say there is a link count:
//! without it Betaflight holds them and then makes them up.

use super::failsafe::Signal;
use super::proto::RxConfig;
use serde::Serialize;
use std::collections::VecDeque;

/// Readings of a stick that say whether it is at rest: about 2 s.
const REST_READS: usize = 24;
/// What it may move in that time, and how far apart the middles of its thirds
/// may be: a stick that drifts or starts to move is not at rest.
const REST_US: u16 = 40;
const DRIFT_US: u16 = 4;
/// Trembling from here on reaches the aircraft (its deadband is usually 0 to 5).
const TREMBLE_US: u16 = 8;
/// Resting further than this from the centre, the aircraft turns by itself.
const OFF_CENTRE_US: u16 = 10;
/// Further than this somebody is holding it.
const HELD_US: u16 = 60;
/// How much the throttle has to have moved to talk about its lowest point.
const MOVED_US: u16 = 300;
/// A loss that heals sooner is a dropout: no transmitter restarts that fast.
const DROPOUT_S: f32 = 2.5;

/// Where a stick rests and how much it moves there by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Rest {
    pub at_us: u16,
    pub tremble_us: u16,
}

/// The lowest and the highest.
fn span(reads: impl IntoIterator<Item = u16>) -> (u16, u16) {
    let widen = |(low, high): (u16, u16), us| (low.min(us), high.max(us));
    reads.into_iter().fold((u16::MAX, 0), widen)
}

impl Rest {
    fn of(last: &VecDeque<u16>) -> Option<Self> {
        let third = last.len() / 3;
        let thirds = [0, 1, 2].map(|i| span(last.iter().skip(i * third).take(third).copied()));
        let middles = thirds.map(|(low, high)| low.midpoint(high));
        let width = |(low, high): (u16, u16)| high - low;
        let still =
            width(span(last.iter().copied())) <= REST_US && width(span(middles)) <= DRIFT_US;
        // The last third may be the start of a movement, and a touch never
        // shakes the three of them. A bad stick does.
        still.then(|| Self {
            at_us: middles[0],
            tremble_us: span(thirds.map(width)).0,
        })
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Travel {
    pub min_us: u16,
    pub max_us: u16,
    /// Only the four sticks have one, and only once they have been let go.
    pub rest: Option<Rest>,
    #[serde(skip)]
    last: VecDeque<u16>,
}

/// Something worth looking at in the transmitter or its link.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RadioAlert {
    OffCentre {
        stick: usize,
        at_us: u16,
        centre_us: u16,
    },
    Trembles {
        stick: usize,
        by_us: u16,
    },
    /// The lowest throttle seen: over `limit_us` Betaflight does not arm.
    ThrottleHigh {
        lowest_us: u16,
        limit_us: u16,
    },
    Dropouts(u32),
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Radio {
    /// Readings of the channels with a link, and those that got no answer.
    pub reads: u32,
    pub missed: u32,
    /// Times the link went and came back by itself.
    pub dropouts: u32,
    pub channels: Vec<Travel>,
    #[serde(skip)]
    signal: Option<Signal>,
    #[serde(skip)]
    lost_s: Option<f32>,
}

impl Radio {
    /// A new status answer and the channels read since the one before. While
    /// the failsafe check runs (`testing`) the losses are the pilot's doing.
    pub(crate) fn observe(
        &mut self,
        signal: Option<Signal>,
        channels: &[Vec<u16>],
        centre_us: u16,
        testing: bool,
        dt_s: f32,
    ) {
        let live = Some(Signal::Live);
        let before = std::mem::replace(&mut self.signal, signal);
        if signal == live && before == live {
            channels.iter().for_each(|c| self.add(c, centre_us));
            return;
        }
        // A hand can do anything while nobody looks.
        self.channels.iter_mut().for_each(|c| c.last.clear());
        self.lost_s = self.lost_s.filter(|_| !testing).map(|s| s + dt_s);
        if signal == Some(Signal::Lost) && before == live && !testing {
            self.lost_s = Some(0.0);
        } else if signal == live && self.lost_s.take().is_some_and(|s| s < DROPOUT_S) {
            self.dropouts += 1;
        }
    }

    fn add(&mut self, channels: &[u16], centre_us: u16) {
        self.reads += 1;
        if self.channels.len() < channels.len() {
            self.channels.resize_with(channels.len(), Travel::default);
        }
        for (i, (seen, &us)) in self.channels.iter_mut().zip(channels).enumerate() {
            // A channel never seen starts at zero, which no channel can be.
            seen.min_us = if seen.max_us == 0 {
                us
            } else {
                seen.min_us.min(us)
            };
            seen.max_us = seen.max_us.max(us);
            if i >= 4 {
                continue;
            }
            seen.last.push_back(us);
            if seen.last.len() < REST_READS {
                continue;
            }
            // The throttle rests anywhere; the other three, only at the centre.
            let rest = Rest::of(&seen.last)
                .filter(|rest| i == 3 || rest.at_us.abs_diff(centre_us) <= HELD_US);
            seen.rest = rest.or(seen.rest);
            seen.last.pop_front();
        }
    }

    /// What is wrong, with the readings to say so. An untouched or unread stick
    /// is not a fault: it is not here.
    pub fn alerts(&self, rx: Option<&RxConfig>) -> Vec<RadioAlert> {
        let centre_us = centre(rx);
        let mut found = Vec::new();
        for (stick, seen) in self.channels.iter().take(4).enumerate() {
            let Some(rest) = seen.rest else { continue };
            let at_us = rest.at_us;
            if stick < 3 && at_us.abs_diff(centre_us) > OFF_CENTRE_US {
                found.push(RadioAlert::OffCentre {
                    stick,
                    at_us,
                    centre_us,
                });
            }
            if rest.tremble_us >= TREMBLE_US {
                let by_us = rest.tremble_us;
                found.push(RadioAlert::Trembles { stick, by_us });
            }
            // Only a throttle that has been moved, and rests as low as it has been.
            let lowest_us = seen.min_us;
            let down = seen.max_us - lowest_us >= MOVED_US && at_us - lowest_us <= REST_US;
            let limit_us = rx.map(|rx| rx.mincheck).filter(|_| stick == 3 && down);
            if let Some(limit_us) = limit_us.filter(|&limit| lowest_us >= limit) {
                found.push(RadioAlert::ThrottleHigh {
                    lowest_us,
                    limit_us,
                });
            }
        }
        if self.dropouts > 0 {
            found.push(RadioAlert::Dropouts(self.dropouts));
        }
        found
    }
}

/// Where the board says the sticks rest.
pub fn centre(rx: Option<&RxConfig>) -> u16 {
    rx.map_or(1500, |rx| rx.midrc)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIVE: Option<Signal> = Some(Signal::Live);
    const LOST: Option<Signal> = Some(Signal::Lost);
    const DT: f32 = 0.12;

    fn rx() -> RxConfig {
        RxConfig {
            serialrx_provider: 9,
            maxcheck: 1900,
            midrc: 1500,
            mincheck: 1050,
        }
    }

    fn feed(radio: &mut Radio, signal: Option<Signal>, sticks: impl Fn(u16) -> [u16; 5], n: u16) {
        for i in 0..n {
            radio.observe(signal, &[sticks(i).to_vec()], 1500, false, DT);
        }
    }

    fn still(roll: u16, throttle: u16) -> impl Fn(u16) -> [u16; 5] {
        move |_| [roll, 1500, 1500, throttle, 1000]
    }

    #[test]
    fn travel_and_rest_come_only_from_a_live_link() {
        let mut radio = Radio::default();
        // What was read before the first answer may come from no radio at all.
        feed(&mut radio, LIVE, still(885, 885), 1);
        feed(
            &mut radio,
            LIVE,
            |i| [1000 + i * 20, 1500, 1500, 1000, 1000],
            51,
        );
        feed(&mut radio, LIVE, still(1501, 1000), 30);
        // Switched off: held, then made up. The first reading may be either.
        feed(&mut radio, LOST, |_| [1500, 1500, 1500, 885, 2000], 40);
        let roll = &radio.channels[0];
        assert_eq!((roll.min_us, roll.max_us), (1000, 2000));
        assert_eq!(roll.rest.unwrap().at_us, 1501);
        assert_eq!(radio.channels[3].min_us, 1000);
        assert_eq!(
            (radio.channels[4].max_us, radio.channels[4].rest),
            (1000, None)
        );
        assert_eq!((radio.reads, radio.dropouts), (81, 0));
        assert!(radio.alerts(Some(&rx())).is_empty());
    }

    #[test]
    fn a_stick_that_rests_off_centre_or_trembles_is_named() {
        let mut radio = Radio::default();
        let sticks = |i: u16| [1524, 1496 + (i % 2) * 9, 1500, 1000, 1000];
        feed(&mut radio, LIVE, sticks, 20);
        assert!(radio.alerts(Some(&rx())).is_empty(), "too few readings yet");
        feed(&mut radio, LIVE, sticks, 20);
        assert_eq!(
            radio.alerts(Some(&rx())),
            [
                RadioAlert::OffCentre {
                    stick: 0,
                    at_us: 1524,
                    centre_us: 1500
                },
                RadioAlert::Trembles { stick: 1, by_us: 9 },
            ]
        );
        // Trimmed on the transmitter, it goes away by itself.
        feed(&mut radio, LIVE, still(1500, 1000), 40);
        assert!(radio.alerts(Some(&rx())).is_empty());
    }

    #[test]
    fn a_moving_or_held_stick_is_not_a_fault() {
        let mut radio = Radio::default();
        feed(
            &mut radio,
            LIVE,
            |i| [1500 + (i % 9) * 10, 1500, 1500, 1000, 1000],
            90,
        );
        feed(&mut radio, LIVE, still(1900, 1000), 60);
        assert_eq!(radio.channels[0].rest, None);
        assert!(radio.alerts(Some(&rx())).is_empty());
    }

    #[test]
    fn starting_to_move_or_touching_a_stick_is_not_trembling() {
        let rest = Some(Rest {
            at_us: 1500,
            tremble_us: 0,
        });
        // Slowly away from the centre, and held there.
        let mut radio = Radio::default();
        feed(&mut radio, LIVE, still(1500, 1000), 40);
        feed(
            &mut radio,
            LIVE,
            |i| [1500 + i * 2, 1500, 1500, 1000, 1000],
            100,
        );
        assert_eq!(radio.channels[0].rest, rest);
        // A finger on it for a moment. It never shows, not even in passing.
        for touch in 1..=6 {
            let mut radio = Radio::default();
            feed(&mut radio, LIVE, still(1500, 1000), 40);
            feed(&mut radio, LIVE, still(1512, 1000), touch);
            for _ in 0..40 {
                feed(&mut radio, LIVE, still(1500, 1000), 1);
                assert!(radio.alerts(Some(&rx())).is_empty(), "{touch}");
            }
            assert_eq!(radio.channels[0].rest, rest);
        }
    }

    #[test]
    fn a_throttle_that_cannot_reach_the_bottom_is_named() {
        let mut radio = Radio::default();
        // Never moved: nobody knows where its bottom is.
        feed(&mut radio, LIVE, still(1500, 1080), 60);
        assert!(radio.alerts(Some(&rx())).is_empty());
        feed(&mut radio, LIVE, still(1500, 1500), 10);
        feed(&mut radio, LIVE, still(1500, 1080), 60);
        assert_eq!(
            radio.alerts(Some(&rx())),
            [RadioAlert::ThrottleHigh {
                lowest_us: 1080,
                limit_us: 1050
            }]
        );
        feed(&mut radio, LIVE, still(1500, 990), 60);
        assert!(radio.alerts(Some(&rx())).is_empty());
    }

    #[test]
    fn only_a_loss_that_heals_by_itself_is_a_dropout() {
        let mut radio = Radio::default();
        feed(&mut radio, LIVE, still(1500, 1000), 10);
        feed(&mut radio, LOST, still(1500, 885), 8);
        feed(&mut radio, LIVE, still(1500, 1000), 10);
        assert_eq!(radio.dropouts, 1);
        assert_eq!(radio.alerts(None), [RadioAlert::Dropouts(1)]);
        // Switched off and on.
        feed(&mut radio, LOST, still(1500, 885), 60);
        feed(&mut radio, LIVE, still(1500, 1000), 10);
        assert_eq!(radio.dropouts, 1);
        // Asked for by the failsafe check, or a board that does not answer.
        for signal in [LOST, None] {
            for _ in 0..5 {
                radio.observe(signal, &[], 1500, signal.is_some(), DT);
            }
            feed(&mut radio, LIVE, still(1500, 1000), 10);
        }
        assert_eq!(radio.dropouts, 1);
    }
}
