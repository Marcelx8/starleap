//! Counts how often each part of the app is opened and really used, a day at
//! a time, so it's clear what earns its place. Only the names below and
//! numbers can get into the file: no names, folders, words, window titles or
//! addresses. It stays on this computer.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::{AppHandle, Manager};

use crate::{Core, CoreState};

const DAY: u64 = 24 * 60 * 60 * 1000;
/// How many days are kept.
const KEEP: u32 = 90;

/// The parts that are counted: the main ones, then the extras.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Part {
    Main,
    Sessions,
    Studio,
    Methods,
    Screen,
    Voice,
    ThreeD,
    Comfy,
    Design,
    Phone,
    Beats,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Opened,
    Used,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
struct Count {
    opened: u32,
    used: u32,
}

/// By day, numbered from 1 January 1970 where the user is.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Usage {
    days: BTreeMap<u32, BTreeMap<Part, Count>>,
}

static GATE: Mutex<()> = Mutex::new(());
/// Minutes from local time to UTC, as the page says it.
static ZONE: AtomicI32 = AtomicI32::new(0);

pub fn set_zone(minutes: i32) {
    ZONE.store(minutes, Ordering::Relaxed);
}

fn day_at(ms: u64, zone: i32) -> u32 {
    let local = ms as i64 - i64::from(zone) * 60_000;
    (local.max(0) as u64 / DAY) as u32
}

fn today() -> u32 {
    day_at(agent_store::now_ms(), ZONE.load(Ordering::Relaxed))
}

fn file(dir: &Path) -> PathBuf {
    dir.join("usage.json")
}

fn read(dir: &Path) -> Usage {
    std::fs::read(file(dir))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

fn add(dir: &Path, day: u32, part: Part, kind: Kind) -> Result<(), String> {
    let _gate = GATE.lock().unwrap_or_else(|e| e.into_inner());
    let mut u = read(dir);
    let c = u.days.entry(day).or_default().entry(part).or_default();
    let n = match kind {
        Kind::Opened => &mut c.opened,
        Kind::Used => &mut c.used,
    };
    *n = n.saturating_add(1);
    u.days.retain(|d, _| d + KEEP > day);
    let text = serde_json::to_vec(&u).map_err(|e| e.to_string())?;
    agent_store::write_private(&file(dir), &text).map_err(|e| e.to_string())
}

fn clear(dir: &Path) -> Result<(), String> {
    let _gate = GATE.lock().unwrap_or_else(|e| e.into_inner());
    match std::fs::remove_file(file(dir)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
        _ => Ok(()),
    }
}

fn folder(core: &Core) -> PathBuf {
    core.store.lock().unwrap().dir().to_path_buf()
}

/// Count one, unless counting is off. Never gets in the way of the work
/// itself: a count that can't be saved is lost.
pub fn count(app: &AppHandle, part: Part, kind: Kind) {
    let core = app.state::<Arc<Core>>();
    if core.settings().count_use {
        let _ = add(&folder(&core), today(), part, kind);
    }
}

pub fn used(app: &AppHandle, part: Part) {
    count(app, part, Kind::Used);
}

#[tauri::command]
pub fn usage_count(app: AppHandle, part: Part, kind: Kind) {
    count(&app, part, kind);
}

/// Today's number, and what was counted on each day.
#[tauri::command]
pub fn usage_read(core: CoreState<'_>) -> Value {
    json!({ "today": today(), "days": read(&folder(&core)).days })
}

#[tauri::command]
pub fn usage_clear(core: CoreState<'_>) -> Result<(), String> {
    clear(&folder(&core))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("usage-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn opening_and_using_are_counted_apart_for_each_day() {
        let d = temp("apart");
        add(&d, 100, Part::Studio, Kind::Opened).unwrap();
        add(&d, 100, Part::Studio, Kind::Used).unwrap();
        add(&d, 100, Part::Studio, Kind::Used).unwrap();
        add(&d, 101, Part::Phone, Kind::Opened).unwrap();
        let days = read(&d).days;
        assert_eq!(days[&100][&Part::Studio], Count { opened: 1, used: 2 });
        assert_eq!(days[&101][&Part::Phone], Count { opened: 1, used: 0 });
        assert_eq!(days.len(), 2);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn the_file_holds_part_names_and_numbers_only() {
        let d = temp("plain");
        add(&d, 100, Part::ThreeD, Kind::Used).unwrap();
        let text = std::fs::read_to_string(file(&d)).unwrap();
        assert_eq!(text, r#"{"days":{"100":{"threeD":{"opened":0,"used":1}}}}"#);
        // A name that isn't one of the parts never gets this far.
        assert!(serde_json::from_str::<Part>("\"C:\\\\Users\"").is_err());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn days_older_than_ninety_are_dropped() {
        let d = temp("old");
        add(&d, 100, Part::Main, Kind::Used).unwrap();
        add(&d, 100 + KEEP - 1, Part::Main, Kind::Used).unwrap();
        assert_eq!(read(&d).days.len(), 2);
        add(&d, 100 + KEEP, Part::Main, Kind::Used).unwrap();
        assert!(!read(&d).days.contains_key(&100));
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_damaged_file_starts_over_and_clearing_removes_it() {
        let d = temp("clear");
        std::fs::write(file(&d), "{\"days\":{\"1\":").unwrap();
        assert!(read(&d).days.is_empty());
        add(&d, 100, Part::Beats, Kind::Used).unwrap();
        assert_eq!(read(&d).days.len(), 1);
        clear(&d).unwrap();
        assert!(!file(&d).exists());
        // Nothing to clear is fine too.
        clear(&d).unwrap();
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_day_starts_at_midnight_where_the_user_is() {
        const HOUR: u64 = 3_600_000;
        let midnight = 20_000 * DAY;
        // Two hours ahead of UTC, as the browser puts it: -120.
        assert_eq!(day_at(midnight - 3 * HOUR, -120), 19_999);
        assert_eq!(day_at(midnight - HOUR, -120), 20_000);
        // Five hours behind.
        assert_eq!(day_at(midnight + 4 * HOUR, 300), 19_999);
        assert_eq!(day_at(midnight + 5 * HOUR, 300), 20_000);
    }
}
