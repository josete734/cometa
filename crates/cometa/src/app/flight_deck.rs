//! Inicio y cabina. Ninguna acción de navegación emite una orden de vuelo.
use super::*;
use crate::format::quantity;

pub(super) fn sample_age(seconds: Option<f64>) -> String {
    let seconds = seconds.filter(|s| *s >= 0.);
    match seconds {
        Some(s) if s >= 60. => quantity(Some((s / 60.).floor()), 0, "min"),
        Some(s) if s < 1. => quantity(Some(s * 1000.), 0, "ms"),
        _ => quantity(seconds, 1, "s"),
    }
}

impl CometaApp {
    pub(crate) fn at_start(&self) -> bool {
        self.demo.is_none()
            && self.capture.is_none()
            && self.controller.idle_for_demo()
            && self.auto_connect.is_none()
            && self.snapshot.stage == Stage::Idle
            && self.banner_stage == "idle"
    }

    pub(crate) fn show_start(&mut self) {
        if self.confirm.is_some() {
            return;
        }
        if self.demo.is_some() {
            self.toggle_demo();
        } else if self.at_start() {
            self.show_cockpit();
        } else {
            // En una conexión activa nunca se simula estar desconectado.
            self.show_tab(Tab::Connection);
        }
    }
    /// The only way to a page: the map would cover any other.
    pub(super) fn show_tab(&mut self, tab: Tab) {
        if tab != Tab::Pad {
            self.pad_check = None;
        }
        if tab == Tab::Connection {
            self.capture_devices.cancel_auto_open();
        }
        self.map_studio.open = false;
        self.menu_tab = tab;
        self.menu_open = true;
    }
    /// The only way out of all of them.
    pub(super) fn show_cockpit(&mut self) {
        self.pad_check = None;
        self.map_studio.open = false;
        self.menu_open = false;
    }
    pub(super) fn page_open(&self) -> bool {
        self.menu_open || self.map_studio.open
    }
    pub(super) fn toggle_menu(&mut self) {
        let open = self.page_open();
        self.show_cockpit();
        self.menu_open = !open;
    }
}
