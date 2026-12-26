//! The keyboard as the app sees it in one turn. `bridge::input` fills it with
//! what the page reports.

use serde::Deserialize;
use std::collections::BTreeSet;

/// Keys that mean something here, by the name the page gives them.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Key {
    ArrowDown,
    ArrowLeft,
    ArrowRight,
    ArrowUp,
    Enter,
    Escape,
    Home,
    Space,
    Tab,
    #[serde(rename = "1")]
    Num1,
    #[serde(rename = "2")]
    Num2,
    #[serde(rename = "3")]
    Num3,
    A,
    C,
    D,
    E,
    F,
    H,
    K,
    L,
    M,
    P,
    Q,
    R,
    S,
    T,
    V,
    W,
    F1,
    F2,
    F3,
    F4,
    F5,
    F6,
    F7,
    F8,
    F9,
    F10,
    F11,
    F12,
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Modifiers {
    pub(crate) alt: bool,
    pub(crate) ctrl: bool,
    pub(crate) shift: bool,
    pub(crate) meta: bool,
}

impl Modifiers {
    pub(crate) const NONE: Self = Self {
        alt: false,
        ctrl: false,
        shift: false,
        meta: false,
    };
    pub(crate) const SHIFT: Self = Self {
        shift: true,
        ..Self::NONE
    };

    pub(crate) fn is_none(self) -> bool {
        self == Self::NONE
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Keys {
    /// The window has had the keyboard since the last turn, without a gap.
    pub(crate) focused: bool,
    /// The page stopped reporting while in front, with no control held.
    /// Only the simulator distinguishes this from a blur during initial load.
    pub(crate) idle_timeout: bool,
    /// The window is in front, even if its page died or froze: there is no
    /// keyboard then, but the pilot and the gamepad are still here.
    pub(crate) front: bool,
    pub(crate) down: BTreeSet<Key>,
    pub(crate) modifiers: Modifiers,
    /// What went down since the last turn, even if it is up again, with the
    /// modifiers held at that moment. Auto-repeat is not a new press.
    pub(crate) pressed: Vec<(Key, Modifiers)>,
}

impl Keys {
    pub(crate) fn press(&mut self, key: Key) {
        if self.down.insert(key) {
            self.pressed.push((key, self.modifiers));
        }
    }

    pub(crate) fn release(&mut self, key: Key) {
        self.down.remove(&key);
    }

    /// Pressed on its own since the last turn.
    pub(crate) fn hit(&self, key: Key) -> bool {
        self.pressed.contains(&(key, Modifiers::NONE))
    }
}
