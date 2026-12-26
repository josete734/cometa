//! Keyboard and focus as the page reports them, turned into what the app reads
//! in one turn. The page says what is held; it never decides what it means.
//!
//! A page that stops talking holds nothing: the app keeps writing fresh axes
//! while it runs, so a frozen page would otherwise fly with its last key.

use crate::keys::{Key, Keys, Modifiers};
use std::time::{Duration, Instant};

/// Same bound the flight thread uses for a keyboard that stops writing.
const SILENCE: Duration = cometa_core::session::KEYBOARD_STALE;
/// An idle page beats once a second.
const GONE: Duration = Duration::from_secs(3);

#[derive(Default)]
pub(super) struct Input {
    keys: Keys,
    /// The focus was lost since the last turn, even if it is back.
    lapse: bool,
    /// The last thing the page said about its window. Silence does not change it.
    front: bool,
    typing: bool,
    /// The «land now» button.
    force: bool,
    heard: Option<Instant>,
}

impl Input {
    /// The user is writing in a field of the page.
    pub(super) fn typing(&self) -> bool {
        self.typing
    }

    pub(super) fn holding(&self) -> bool {
        self.force
    }

    /// `true` when the app should react now instead of at its next turn.
    pub(super) fn key(&mut self, now: Instant, key: super::KeyPress) -> bool {
        self.heard = Some(now);
        self.typing = key.typing;
        self.keys.modifiers = Modifiers {
            alt: key.alt,
            ctrl: key.ctrl,
            shift: key.shift,
            meta: key.meta,
        };
        if key.k == Key::Other {
            return false;
        }
        if key.d {
            // Auto-repeat of a key this side already released (focus came back,
            // the page woke up): it takes a new press, not an old finger.
            if key.r && !self.keys.down.contains(&key.k) {
                return false;
            }
            self.keys.focused = true;
            self.front = true;
            self.keys.press(key.k);
        } else {
            self.keys.release(key.k);
        }
        !key.r
    }

    pub(super) fn beat(&mut self, now: Instant, beat: super::Beat) {
        self.heard = Some(now);
        self.typing = beat.typing;
        self.front = beat.focus;
        if !beat.focus {
            self.release();
            return;
        }
        self.keys.focused = true;
        // A key up that never arrived (macOS eats some next to ⌘). A key the
        // page holds and this side does not still needs a new press.
        self.keys.down.retain(|key| beat.down.contains(key));
        self.force = beat.force;
    }

    /// The page closed, reloaded or was replaced.
    pub(super) fn lost(&mut self) {
        self.release();
        self.typing = false;
    }

    fn release(&mut self) {
        self.lapse |= self.keys.focused;
        self.keys = Keys::default();
        self.force = false;
    }

    /// What the app reads in its next turn.
    pub(super) fn turn(&mut self, now: Instant) -> Keys {
        let held = self.force || !self.keys.down.is_empty();
        let limit = if held { SILENCE } else { GONE };
        let silent = self
            .heard
            .is_none_or(|at| now.saturating_duration_since(at) > limit);
        // release() records a gap for the first turn and deliberately makes
        // both focused and front false. Preserve the reason, not the keys.
        let idle_timeout = silent && self.front && !held && !self.lapse;
        if silent {
            self.release();
        }
        let lapse = std::mem::take(&mut self.lapse);
        let keys = Keys {
            focused: self.keys.focused && !lapse,
            idle_timeout,
            front: self.front && !lapse,
            ..self.keys.clone()
        };
        self.keys.pressed.clear();
        keys
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Beat, KeyPress};
    use super::*;

    fn press(k: Key, d: bool, r: bool) -> KeyPress {
        KeyPress {
            k,
            d,
            r,
            ..Default::default()
        }
    }
    fn beat(down: &[Key], focus: bool) -> Beat {
        Beat {
            down: down.to_vec(),
            focus,
            ..Default::default()
        }
    }
    /// The keys the app sees held in a turn.
    fn held(input: &mut Input, now: Instant) -> Vec<Key> {
        let keys = input.turn(now);
        assert!(keys.focused || keys.down.is_empty(), "held without focus");
        keys.down.into_iter().collect()
    }

    #[test]
    fn keys_have_the_names_the_page_gives_them() {
        let press: KeyPress = serde_json::from_str(r#"{"k":"1","d":true}"#).unwrap();
        assert_eq!(press.k, Key::Num1);
        let beat: Beat =
            serde_json::from_str(r#"{"down":["ArrowUp","W","Shift"],"focus":true}"#).unwrap();
        assert_eq!(beat.down, [Key::ArrowUp, Key::W, Key::Other]);
    }

    #[test]
    fn a_page_that_stops_talking_lets_go_of_every_key() {
        let mut input = Input::default();
        let t0 = Instant::now();
        input.beat(t0, beat(&[], true));
        input.key(t0, press(Key::W, true, false));
        assert_eq!(held(&mut input, t0), [Key::W]);
        // Heartbeats keep it: the key is really held.
        let alive = t0 + SILENCE;
        input.beat(alive, beat(&[Key::W], true));
        assert_eq!(held(&mut input, alive), [Key::W]);
        let frozen = alive + SILENCE + Duration::from_millis(1);
        assert!(held(&mut input, frozen).is_empty());
        // The page wakes up with the finger still on the key: neutral until a new press.
        input.beat(frozen, beat(&[Key::W], true));
        assert!(!input.key(frozen, press(Key::W, true, true)));
        assert!(held(&mut input, frozen).is_empty());
        input.key(frozen, press(Key::W, false, false));
        input.key(frozen, press(Key::W, true, false));
        assert_eq!(held(&mut input, frozen), [Key::W]);
    }

    #[test]
    fn losing_the_window_or_a_key_up_releases_what_was_held() {
        let mut input = Input::default();
        let now = Instant::now();
        // Nothing heard at all: there is no focus to fly with.
        assert!(!input.turn(now).focused);
        input.beat(now, beat(&[], true));
        input.key(now, press(Key::ArrowUp, true, false));
        input.key(now, press(Key::D, true, false));
        // ⌘ swallowed the key up of D.
        input.beat(now, beat(&[Key::ArrowUp], true));
        assert_eq!(held(&mut input, now), [Key::ArrowUp]);
        input.beat(now, beat(&[Key::ArrowUp], false));
        assert!(held(&mut input, now).is_empty());
        input.beat(now, beat(&[], true));
        input.key(now, press(Key::S, true, false));
        input.lost();
        assert!(held(&mut input, now).is_empty());
    }

    #[test]
    fn a_page_that_dies_takes_the_keyboard_and_not_the_window() {
        let mut input = Input::default();
        let now = Instant::now();
        assert!(!input.turn(now).front);
        input.beat(now, beat(&[], true));
        assert!(input.turn(now).front);
        let silent = now + GONE + Duration::from_millis(1);
        // The turn that notices is a gap, like any other lost focus.
        assert!(!input.turn(silent).front);
        let keys = input.turn(silent);
        assert!(keys.front && !keys.focused);
        input.lost();
        assert!(input.turn(silent).front);
        input.beat(silent, beat(&[], false));
        assert!(!input.turn(silent).front, "another window is in front");
    }

    #[test]
    fn a_quiet_page_is_distinct_from_a_blur_or_a_stale_control() {
        let mut input = Input::default();
        let now = Instant::now();
        let late = now + GONE + Duration::from_millis(5);
        input.beat(now, beat(&[], true));
        assert!(input.turn(now).focused);
        let expired = input.turn(late);
        assert!(expired.idle_timeout && !expired.focused && !expired.front);
        assert!(input.turn(late).idle_timeout);
        input.beat(late, beat(&[], true));
        assert!(!input.turn(late).idle_timeout);
        input.key(late, press(Key::W, true, false));
        let stalled = late + GONE + Duration::from_millis(5);
        let expired = input.turn(stalled);
        assert!(!expired.idle_timeout && !expired.focused && expired.down.is_empty());
        input.beat(stalled, beat(&[], false));
        assert!(
            !input
                .turn(stalled + GONE + Duration::from_secs(1))
                .idle_timeout
        );
    }

    #[test]
    fn the_app_hears_of_a_focus_that_left_and_came_back_between_two_turns() {
        let mut input = Input::default();
        let now = Instant::now();
        input.beat(now, beat(&[], true));
        assert!(input.turn(now).focused);
        input.beat(now, beat(&[], false));
        input.beat(now, beat(&[], true));
        assert!(!input.turn(now).focused);
        assert!(input.turn(now).focused);
    }

    #[test]
    fn a_tap_shorter_than_a_turn_counts_once_and_repeats_do_not() {
        let mut input = Input::default();
        let now = Instant::now();
        assert!(input.key(now, press(Key::L, true, false)));
        assert!(!input.key(now, press(Key::L, true, true)));
        assert!(input.key(now, press(Key::L, false, false)));
        assert!(!input.key(now, press(Key::Other, true, false)));
        let keys = input.turn(now);
        assert!(keys.down.is_empty());
        assert_eq!(keys.pressed, [(Key::L, Modifiers::NONE)]);
        assert!(input.turn(now).pressed.is_empty());
    }

    #[test]
    fn the_held_button_expires_too() {
        let mut input = Input::default();
        let now = Instant::now();
        let mut hold = beat(&[], true);
        hold.force = true;
        input.beat(now, hold);
        input.turn(now);
        assert!(input.holding());
        input.turn(now + SILENCE + Duration::from_millis(1));
        assert!(!input.holding());
    }
}
