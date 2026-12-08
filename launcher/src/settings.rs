use serde::{Deserialize, Serialize};
use std::{fs, path::PathBuf};

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Settings {
    pub close_on_play: bool,
    /// Daily automatic update check. OFF by default.
    pub auto_check: bool,
    /// 24-hour "HH:MM" local time for the daily check.
    pub check_time: String,
    /// Date (YYYY-MM-DD) of the last successful check.
    pub last_check_date: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            close_on_play: true,
            auto_check: false,
            check_time: "18:00".to_string(),
            last_check_date: String::new(),
        }
    }
}

fn path() -> Option<PathBuf> {
    let dir = dirs::config_dir()?.join("Kilonix");
    fs::create_dir_all(&dir).ok()?;
    Some(dir.join("settings.json"))
}

pub fn load() -> Settings {
    path()
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

pub fn save(s: &Settings) {
    if let (Some(p), Ok(json)) = (path(), serde_json::to_string_pretty(s)) {
        let _ = fs::write(p, json);
    }
}

// ---------- per-game settings ----------
use std::collections::HashMap;

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct GameSettings {
    pub launch_args: String,
    /// 0 = use global setting, 1 = always close launcher, 2 = never
    pub close_mode: u8,
    pub profile_apps: Vec<String>,
    pub profile_close: bool,
    pub save_path: Option<PathBuf>,
    pub backup_on_play: bool,
}

fn games_path() -> Option<PathBuf> {
    let dir = dirs::config_dir()?.join("Kilonix");
    fs::create_dir_all(&dir).ok()?;
    Some(dir.join("game_settings.json"))
}

pub fn load_games() -> HashMap<String, GameSettings> {
    games_path()
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

pub fn save_games(m: &HashMap<String, GameSettings>) {
    if let (Some(p), Ok(json)) = (games_path(), serde_json::to_string_pretty(m)) {
        let _ = fs::write(p, json);
    }
}

// ---------- remembers which apps we put in Efficiency mode ----------
fn eff_path() -> Option<PathBuf> {
    let dir = dirs::config_dir()?.join("Kilonix");
    fs::create_dir_all(&dir).ok()?;
    Some(dir.join("efficiency_log.json"))
}

pub fn load_eff() -> Vec<String> {
    eff_path()
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn save_eff(v: &[String]) {
    if let (Some(p), Ok(json)) = (eff_path(), serde_json::to_string_pretty(v)) {
        let _ = fs::write(p, json);
    }
}

pub fn eff_add(keys: &[String]) {
    let mut v = load_eff();
    for k in keys {
        if !v.contains(k) {
            v.push(k.clone());
        }
    }
    save_eff(&v);
}

pub fn eff_remove(keys: &[String]) {
    let mut v = load_eff();
    v.retain(|k| !keys.contains(k));
    save_eff(&v);
}

pub fn eff_clear() {
    save_eff(&[]);
}
