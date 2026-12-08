use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    Steam,
    Epic,
    Manual,
}

impl Source {
    pub fn label(&self) -> &'static str {
        match self {
            Source::Steam => "Steam",
            Source::Epic => "Epic",
            Source::Manual => "Local",
        }
    }
}

#[derive(Clone, Debug)]
pub enum LaunchTarget {
    SteamUri(String),
    Exe { path: PathBuf },
}

#[derive(Clone, Debug)]
pub enum Art {
    None,
    Cover(PathBuf),
    Icon(PathBuf),
}

#[derive(Clone, Debug)]
pub struct Game {
    pub name: String,
    pub source: Source,
    pub target: LaunchTarget,
    pub app_id: Option<String>,
    pub art: Art,
}

#[derive(Serialize, Deserialize, Clone)]
struct ManualEntry {
    name: String,
    path: PathBuf,
}

pub fn scan_all() -> Vec<Game> {
    let mut games = Vec::new();
    games.extend(scan_steam());
    games.extend(scan_epic());
    games.extend(load_manual());
    games.sort_by_key(|g| g.name.to_lowercase());
    crate::art::attach(&mut games);
    games
}

// ---------- Steam ----------

/// Parses a VDF line like:  "key"   "value"
pub fn kv(line: &str) -> Option<(String, String)> {
    let p: Vec<&str> = line.split('"').collect();
    if p.len() >= 4 {
        Some((p[1].to_string(), p[3].replace("\\\\", "\\")))
    } else {
        None
    }
}

pub fn steam_roots() -> Vec<PathBuf> {
    let mut v = Vec::new();
    for var in ["ProgramFiles(x86)", "ProgramFiles"] {
        if let Ok(pf) = std::env::var(var) {
            v.push(PathBuf::from(pf).join("Steam"));
        }
    }
    v.push(PathBuf::from(r"C:\Program Files (x86)\Steam"));
    v.into_iter().filter(|p| p.exists()).collect()
}

fn scan_steam() -> Vec<Game> {
    let mut libs: Vec<PathBuf> = Vec::new();
    for root in steam_roots() {
        let vdf = root.join("steamapps").join("libraryfolders.vdf");
        if let Ok(text) = fs::read_to_string(&vdf) {
            for line in text.lines() {
                if let Some((k, v)) = kv(line) {
                    if k == "path" {
                        libs.push(PathBuf::from(v));
                    }
                }
            }
        }
        libs.push(root);
    }
    libs.sort();
    libs.dedup();

    let mut games = Vec::new();
    for lib in libs {
        let apps = lib.join("steamapps");
        let Ok(entries) = fs::read_dir(&apps) else { continue };
        for e in entries.flatten() {
            let fname = e.file_name().to_string_lossy().to_string();
            if !(fname.starts_with("appmanifest_") && fname.ends_with(".acf")) {
                continue;
            }
            let Ok(text) = fs::read_to_string(e.path()) else { continue };
            let (mut appid, mut name) = (String::new(), String::new());
            for line in text.lines() {
                if let Some((k, v)) = kv(line) {
                    match k.as_str() {
                        "appid" => appid = v,
                        "name" => name = v,
                        _ => {}
                    }
                }
            }
            if appid.is_empty() || name.is_empty() || appid == "228980" || name.starts_with("Steamworks") {
                continue;
            }
            games.push(Game {
                name,
                source: Source::Steam,
                target: LaunchTarget::SteamUri(format!("steam://rungameid/{appid}")),
                app_id: Some(appid.clone()),
                art: Art::None,
            });
        }
    }
    games
}

// ---------- Epic ----------

#[derive(Deserialize, Default)]
#[serde(rename_all = "PascalCase", default)]
struct EpicItem {
    display_name: String,
    install_location: String,
    launch_executable: String,
}

fn scan_epic() -> Vec<Game> {
    let dir = Path::new(r"C:\ProgramData\Epic\EpicGamesLauncher\Data\Manifests");
    let Ok(entries) = fs::read_dir(dir) else { return vec![] };
    let mut games = Vec::new();
    for e in entries.flatten() {
        if e.path().extension().and_then(|x| x.to_str()) != Some("item") {
            continue;
        }
        let Ok(text) = fs::read_to_string(e.path()) else { continue };
        let Ok(item) = serde_json::from_str::<EpicItem>(&text) else { continue };
        if item.display_name.is_empty() || item.launch_executable.is_empty() {
            continue;
        }
        let exe = PathBuf::from(&item.install_location).join(&item.launch_executable);
        if exe.exists() {
            games.push(Game {
                name: item.display_name,
                source: Source::Epic,
                target: LaunchTarget::Exe { path: exe },
                app_id: None,
                art: Art::None,
            });
        }
    }
    games
}

// ---------- Manual (.exe) ----------

fn manual_file() -> Option<PathBuf> {
    let dir = dirs::config_dir()?.join("Kilonix");
    fs::create_dir_all(&dir).ok()?;
    Some(dir.join("manual_games.json"))
}

fn read_manual() -> Vec<ManualEntry> {
    manual_file()
        .and_then(|f| fs::read_to_string(f).ok())
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn load_manual() -> Vec<Game> {
    read_manual()
        .into_iter()
        .map(|m| Game {
            name: m.name,
            source: Source::Manual,
            target: LaunchTarget::Exe { path: m.path },
            app_id: None,
            art: Art::None,
        })
        .collect()
}

pub fn add_manual(path: PathBuf) {
    let name = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "Unknown".into());
    let mut list = read_manual();
    if list.iter().any(|m| m.path == path) {
        return;
    }
    list.push(ManualEntry { name, path });
    if let (Some(f), Ok(json)) = (manual_file(), serde_json::to_string_pretty(&list)) {
        let _ = fs::write(f, json);
    }
}

impl Game {
    /// Stable id used to store per-game settings and backups.
    pub fn id(&self) -> String {
        if let (Some(id), LaunchTarget::SteamUri(_)) = (&self.app_id, &self.target) {
            return format!("steam:{id}");
        }
        if let LaunchTarget::Exe { path } = &self.target {
            return format!("exe:{}", path.to_string_lossy().to_lowercase());
        }
        format!("name:{}", self.name)
    }
}

/// All Steam library folders (the main install plus extra drives).
pub fn steam_libraries() -> Vec<PathBuf> {
    let mut libs: Vec<PathBuf> = Vec::new();
    for root in steam_roots() {
        let vdf = root.join("steamapps").join("libraryfolders.vdf");
        if let Ok(text) = fs::read_to_string(&vdf) {
            for line in text.lines() {
                if let Some((k, v)) = kv(line) {
                    if k == "path" {
                        libs.push(PathBuf::from(v));
                    }
                }
            }
        }
        libs.push(root);
    }
    libs.sort();
    libs.dedup();
    libs
}

/// Install folders of Epic games.
pub fn epic_install_dirs() -> Vec<PathBuf> {
    let dir = Path::new(r"C:\ProgramData\Epic\EpicGamesLauncher\Data\Manifests");
    let Ok(entries) = fs::read_dir(dir) else { return vec![] };
    let mut out = Vec::new();
    for e in entries.flatten() {
        if e.path().extension().and_then(|x| x.to_str()) != Some("item") {
            continue;
        }
        let Ok(text) = fs::read_to_string(e.path()) else { continue };
        let Ok(item) = serde_json::from_str::<EpicItem>(&text) else { continue };
        if !item.install_location.is_empty() {
            out.push(PathBuf::from(item.install_location));
        }
    }
    out
}

/// Path to steam.exe, if Steam is installed in a standard location.
pub fn steam_exe() -> Option<PathBuf> {
    steam_roots()
        .into_iter()
        .map(|r| r.join("steam.exe"))
        .find(|p| p.exists())
}
