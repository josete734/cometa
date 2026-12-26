//! Diario local de baterías (packs LiPo/LiHV): ciclos, tensión mínima por celda,
//! última fecha de uso y resumen seguro para el Asistente.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Only what the pilot has identified. Never infer a chemistry from cell count.
#[derive(Debug, Default, PartialEq, Eq, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Chemistry {
    #[default]
    Unknown,
    Lipo,
    Lihv,
}

/// A manual observation at rest, separate from the lowest *loaded* voltage.
#[derive(Debug, Default, PartialEq, Eq, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Charge {
    #[default]
    Unknown,
    Full,
    Storage,
    Empty,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BatteryHealth {
    Good,
    Watch,
    Retire,
}

impl BatteryHealth {
    pub fn label(self) -> &'static str {
        match self {
            Self::Good => "Bien",
            Self::Watch => "Vigílala",
            Self::Retire => "Revísala",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct BatteryPack {
    pub id: String,
    pub name: String,
    /// Número de celdas en serie (1S..6S).
    pub cells: u8,
    pub capacity_mah: u32,
    pub cycles: u32,
    /// Tensión mínima registrada por celda (mV).
    pub min_cell_mv: Option<u32>,
    /// Segundos UNIX del último vuelo registrado.
    pub last_used_unix: i64,
    #[serde(default)]
    pub chemistry: Chemistry,
    #[serde(default)]
    pub charge: Charge,
    #[serde(default)]
    charge_since: i64,
    #[serde(default)]
    pub notes: String,
}

impl BatteryPack {
    pub fn new(name: &str, cells: u8, capacity_mah: u32) -> Self {
        let now = unix_now();
        let id_src = format!("{name}|{cells}|{capacity_mah}|{now}");
        let id = crate::update::sha256_hex(id_src.as_bytes())[..10].to_string();
        Self {
            id,
            name: name.trim().to_string(),
            cells: cells.clamp(1, 6),
            capacity_mah: capacity_mah.max(100),
            cycles: 0,
            min_cell_mv: None,
            last_used_unix: 0,
            chemistry: Chemistry::Unknown,
            charge: Charge::Unknown,
            charge_since: 0,
            notes: String::new(),
        }
    }

    pub fn mark_charge(&mut self, charge: Charge) {
        if self.charge != charge {
            self.charge = charge;
            self.charge_since = if charge == Charge::Unknown {
                0
            } else {
                unix_now()
            };
        }
    }

    /// A passive reminder at 48 hours, never a command to a charger or motor.
    pub fn full_for_two_days(&self) -> bool {
        self.charge == Charge::Full
            && self.charge_since > 0
            && unix_now().saturating_sub(self.charge_since) >= 48 * 3600
    }

    pub fn health(&self) -> BatteryHealth {
        if self.min_cell_mv.is_some_and(|mv| mv < 3300) || self.cycles >= 200 {
            BatteryHealth::Retire
        } else if self.min_cell_mv.is_some_and(|mv| mv < 3500) || self.cycles >= 100 {
            BatteryHealth::Watch
        } else {
            BatteryHealth::Good
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BatteryStore {
    pub packs: Vec<BatteryPack>,
    pub active_id: Option<String>,
}

impl BatteryStore {
    pub fn path(config_dir: &Path) -> PathBuf {
        config_dir.join("batteries.json")
    }

    pub fn load(config_dir: &Path) -> Self {
        let p = Self::path(config_dir);
        // Bytes, not text: a file damaged into invalid UTF-8 must be kept too.
        let Ok(raw) = std::fs::read(&p) else {
            return Self::default();
        };
        serde_json::from_slice(&raw).unwrap_or_else(|_| {
            if !raw.trim_ascii().is_empty() {
                crate::cred::keep_unreadable_copy(&p);
            }
            Self::default()
        })
    }

    pub fn save(&self, config_dir: &Path) -> Result<(), String> {
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        crate::cred::atomic_write_text(&Self::path(config_dir), &text).map_err(|e| e.to_string())
    }

    pub fn add_pack(&mut self, name: &str, cells: u8, capacity_mah: u32) -> String {
        let mut pack = BatteryPack::new(name, cells, capacity_mah);
        if self.packs.iter().any(|p| p.id == pack.id) {
            // Two identical packs added in the same second must not share an id.
            for n in 1u64.. {
                let seed = format!("{}|{}|{}|{}", pack.name, pack.cells, pack.capacity_mah, n);
                let id = crate::update::sha256_hex(seed.as_bytes())[..10].to_string();
                if !self.packs.iter().any(|p| p.id == id) {
                    pack.id = id;
                    break;
                }
            }
        }
        let id = pack.id.clone();
        self.packs.push(pack);
        if self.active_id.is_none() {
            self.active_id = Some(id.clone());
        }
        id
    }

    pub fn remove_pack(&mut self, id: &str) -> bool {
        let before = self.packs.len();
        self.packs.retain(|p| p.id != id);
        if self.active_id.as_deref() == Some(id) {
            self.active_id = self.packs.first().map(|p| p.id.clone());
        }
        self.packs.len() != before
    }

    pub fn active(&self) -> Option<&BatteryPack> {
        let id = self.active_id.as_deref()?;
        self.packs.iter().find(|p| p.id == id)
    }

    /// Registra un ciclo al cerrar un vuelo real y actualiza la mínima por celda.
    pub fn log_cycle(&mut self, id: &str, min_cell_mv: Option<u32>) -> bool {
        let Some(p) = self.packs.iter_mut().find(|p| p.id == id) else {
            return false;
        };
        p.cycles = p.cycles.saturating_add(1);
        p.last_used_unix = unix_now();
        p.mark_charge(Charge::Unknown);
        if let Some(mv) = min_cell_mv.filter(|&v| v > 1500 && v < 4600) {
            p.min_cell_mv = Some(p.min_cell_mv.map_or(mv, |prev| prev.min(mv)));
        }
        true
    }

    /// Línea breve para el contexto del Asistente (sin datos sensibles).
    pub fn summary_for_assistant(&self) -> Option<String> {
        let p = self.active()?;
        let min_txt = p
            .min_cell_mv
            .map(|mv| format!(", mín. {:.2} V/celda", mv as f64 / 1000.0))
            .unwrap_or_default();
        Some(format!(
            "Pack activo: {} ({}S {} mAh, {} ciclos{}, estado {})",
            p.name,
            p.cells,
            p.capacity_mah,
            p.cycles,
            min_txt,
            p.health().label()
        ))
    }
}

fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_legacy_pack_keeps_its_history_and_does_not_infer_resting_charge() {
        let json = r#"{"id":"old","name":"A","cells":1,"capacity_mah":680,"cycles":12,"min_cell_mv":3440,"last_used_unix":45}"#;
        let old: BatteryPack = serde_json::from_str(json).unwrap();
        assert_eq!(old.chemistry, Chemistry::Unknown);
        assert_eq!(old.charge, Charge::Unknown);
        assert_eq!(old.cycles, 12);
        assert!(!old.full_for_two_days());
    }

    #[test]
    fn pack_reminders_are_manual_independent_and_survive_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = BatteryStore::default();
        let a = store.add_pack("A", 1, 680);
        store.add_pack("B", 1, 680);
        let pack = &mut store.packs[0];
        pack.chemistry = Chemistry::Lihv;
        pack.mark_charge(Charge::Full);
        assert!(!pack.full_for_two_days());
        pack.charge_since -= 48 * 3600;
        pack.mark_charge(Charge::Full);
        assert!(
            pack.full_for_two_days(),
            "replaying a click must not extend the timer"
        );
        store.packs[1].mark_charge(Charge::Storage);
        store.save(dir.path()).unwrap();
        let mut restored = BatteryStore::load(dir.path());
        assert!(restored.packs[0].full_for_two_days());
        assert!(!restored.packs[1].full_for_two_days());
        assert_eq!(restored.packs[0].chemistry, Chemistry::Lihv);
        assert!(restored.log_cycle(&a, Some(3420)));
        assert_eq!(restored.packs[0].charge, Charge::Unknown);
        assert_eq!(restored.packs[1].charge, Charge::Storage);
        assert!(!restored.packs[0].full_for_two_days());
        restored.packs[0].mark_charge(Charge::Empty);
        assert_eq!(restored.packs[0].cycles, 1);
        assert_eq!(restored.packs[0].min_cell_mv, Some(3420));
    }

    #[test]
    fn unreadable_store_is_set_aside_before_the_next_save_overwrites_it() {
        let dir = std::env::temp_dir().join(format!("cometa-batt-bad-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(BatteryStore::path(&dir), "{\"packs\": [truncated").unwrap();
        let mut store = BatteryStore::load(&dir);
        assert!(store.packs.is_empty());
        store.add_pack("Neo #2", 2, 1435);
        store.save(&dir).unwrap();
        let bak = std::fs::read_to_string(dir.join("batteries.json.bak"))
            .expect("the damaged file must be kept");
        assert!(bak.contains("truncated"));
        assert_eq!(BatteryStore::load(&dir).packs.len(), 1);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn store_with_invalid_utf8_is_set_aside_too() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(BatteryStore::path(dir.path()), b"{\"packs\": [\"Bater\xc3").unwrap();
        assert!(BatteryStore::load(dir.path()).packs.is_empty());
        assert!(dir.path().join("batteries.json.bak").is_file());
    }

    #[test]
    fn battery_store_roundtrip_and_cycle_health() {
        let dir = std::env::temp_dir().join(format!("cometa-batt-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let mut store = BatteryStore::default();
        let id = store.add_pack("Neo #1", 2, 1435);
        let twin = store.add_pack("Neo #1", 2, 1435);
        assert_ne!(id, twin, "identical packs need distinct ids");
        assert!(store.remove_pack(&twin));
        assert_eq!(store.packs.len(), 1);
        assert_eq!(store.active().unwrap().health(), BatteryHealth::Good);
        assert!(store.log_cycle(&id, Some(3620)));
        assert_eq!(store.active().unwrap().cycles, 1);
        assert_eq!(store.active().unwrap().min_cell_mv, Some(3620));
        assert!(store.log_cycle(&id, Some(3250)));
        assert_eq!(store.active().unwrap().health(), BatteryHealth::Retire);
        store.save(&dir).unwrap();

        let loaded = BatteryStore::load(&dir);
        assert_eq!(loaded.packs.len(), 1);
        assert_eq!(loaded.packs[0].cycles, 2);
        assert!(loaded.summary_for_assistant().unwrap().contains("Neo #1"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
