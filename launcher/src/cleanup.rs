//! Cleanup: find duplicate redistributable installers and leftover files.
//! RULES: this module only READS and REPORTS. The one action it can perform is
//! moving user-selected items to the Recycle Bin (never permanent deletion).
use crate::scanner;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::io::Read;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct CleanItem {
    pub path: PathBuf,
    pub size: u64,
    pub kind: String,
    pub note: String,
    pub group: u64,
    pub copies: usize,
    pub warning: Option<String>,
}

const MAX_HASH: u64 = 400 * 1024 * 1024;
const SAVE_WARN: &str = "Warning: may contain save games or settings. Check before removing.";

fn dir_size(p: &Path, cap: u64) -> u64 {
    let mut total = 0u64;
    if let Ok(rd) = fs::read_dir(p) {
        for e in rd.flatten() {
            if total > cap {
                return total;
            }
            if let Ok(ft) = e.file_type() {
                if ft.is_dir() {
                    total += dir_size(&e.path(), cap);
                } else if ft.is_file() {
                    total += e.metadata().map(|m| m.len()).unwrap_or(0);
                }
            }
        }
    }
    total
}

fn path_size(p: &Path) -> u64 {
    if p.is_dir() {
        dir_size(p, 200 * 1024 * 1024 * 1024)
    } else {
        fs::metadata(p).map(|m| m.len()).unwrap_or(0)
    }
}

// =============== duplicate redistributables ===============

const REDIST_DIRS: &[&str] = &[
    "_commonredist", "commonredist", "redist", "redistributable", "redistributables",
    "directx", "vcredist", "dotnet", "dotnetfx", "_redist",
];

fn is_redist_file(name: &str) -> bool {
    ["vcredist", "vc_redist", "dxsetup", "dxwebsetup", "dotnetfx", "ndp4", "oalinst", "xnafx"]
        .iter()
        .any(|p| name.starts_with(p))
}

fn classify(p: &Path) -> String {
    let s = p.to_string_lossy().to_lowercase();
    let name = p
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let k = if name.contains("vcredist") || name.contains("vc_redist") {
        "Visual C++ Redistributable"
    } else if name.starts_with("dxsetup")
        || name.starts_with("dxwebsetup")
        || s.contains("directx")
        || name.ends_with(".cab")
    {
        "DirectX"
    } else if s.contains("dotnet") || name.starts_with("ndp") {
        ".NET Framework"
    } else if name.starts_with("oalinst") {
        "OpenAL"
    } else if name.starts_with("xnafx") {
        "XNA"
    } else {
        "Redistributable installer"
    };
    k.to_string()
}

fn walk(dir: &Path, depth: u32, in_redist: bool, out: &mut Vec<PathBuf>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        let name = e.file_name().to_string_lossy().to_lowercase();
        let Ok(ft) = e.file_type() else { continue };
        if ft.is_dir() {
            if depth < 4 {
                walk(&p, depth + 1, in_redist || REDIST_DIRS.contains(&name.as_str()), out);
            }
        } else if ft.is_file() {
            let ext = p
                .extension()
                .map(|x| x.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            let installer = matches!(ext.as_str(), "exe" | "msi" | "cab");
            if installer && (in_redist || is_redist_file(&name)) {
                out.push(p);
            }
        }
    }
}

fn sha256_file(p: &Path) -> Option<String> {
    let mut f = fs::File::open(p).ok()?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Some(format!("{:x}", h.finalize()))
}

pub fn find_duplicates() -> Vec<CleanItem> {
    // Game folders: every folder inside steamapps\common, plus Epic install folders.
    let mut game_dirs: Vec<PathBuf> = Vec::new();
    for lib in scanner::steam_libraries() {
        let common = lib.join("steamapps").join("common");
        if let Ok(rd) = fs::read_dir(&common) {
            for e in rd.flatten() {
                if e.path().is_dir() {
                    game_dirs.push(e.path());
                }
            }
        }
    }
    game_dirs.extend(scanner::epic_install_dirs());

    let mut found: Vec<(PathBuf, String, String)> = Vec::new();
    for gd in &game_dirs {
        let game = gd
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let mut v = Vec::new();
        walk(gd, 0, false, &mut v);
        for p in v {
            let kind = classify(&p);
            found.push((p, kind, game.clone()));
        }
    }

    let sizes: Vec<u64> = found
        .iter()
        .map(|(p, _, _)| fs::metadata(p).map(|m| m.len()).unwrap_or(0))
        .collect();
    // Only files with the same size can be identical, so hash only those.
    let mut by_size: HashMap<u64, Vec<usize>> = HashMap::new();
    for (i, s) in sizes.iter().enumerate() {
        by_size.entry(*s).or_default().push(i);
    }
    let mut hashes: Vec<Option<String>> = vec![None; found.len()];
    for (s, idxs) in &by_size {
        if idxs.len() > 1 && *s > 0 && *s <= MAX_HASH {
            for &i in idxs {
                hashes[i] = sha256_file(&found[i].0);
            }
        }
    }
    let mut count: HashMap<String, usize> = HashMap::new();
    for h in hashes.iter().flatten() {
        *count.entry(h.clone()).or_default() += 1;
    }

    let mut items: Vec<CleanItem> = Vec::new();
    for (i, (path, kind, game)) in found.into_iter().enumerate() {
        let (copies, group) = match &hashes[i] {
            Some(h) => (
                count.get(h).copied().unwrap_or(1),
                u64::from_str_radix(&h[..16], 16).unwrap_or(1),
            ),
            None => (1, 0),
        };
        let note = if copies > 1 {
            format!("Game: {game} | identical file in {copies} places")
        } else {
            format!("Game: {game} | single copy, not a duplicate")
        };
        items.push(CleanItem {
            path,
            size: sizes[i],
            kind,
            note,
            group,
            copies,
            warning: if game == "Steamworks Shared" {
                Some("This is Steam's own shared installer folder. Steam may download it again, so removing it saves little.".to_string())
            } else {
                None
            },
        });
    }
    items.sort_by(|a, b| {
        b.copies
            .cmp(&a.copies)
            .then(a.group.cmp(&b.group))
            .then(b.size.cmp(&a.size))
    });
    items.truncate(400);
    items
}

// =============== leftovers ===============

fn norm(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .collect()
}

/// "Foo Bar 1.2.3 (x64)" -> "Foo Bar"
fn clean_name(name: &str) -> String {
    let base = name.split('(').next().unwrap_or(name);
    base.split_whitespace()
        .filter(|t| {
            let first = t.chars().next().unwrap_or('a');
            let version_like = first.is_ascii_digit()
                || ((first == 'v' || first == 'V')
                    && t.chars().nth(1).map_or(false, |c| c.is_ascii_digit()));
            !version_like
        })
        .collect::<Vec<_>>()
        .join(" ")
}

const SKIP_FOLDERS: &[&str] = &[
    "microsoft", "windows", "windowsapps", "programs", "packages", "temp", "nvidia",
    "nvidiacorporation", "amd", "intel", "commonfiles", "google", "mozilla", "steam",
    "epicgames", "kilonix", "modifiablewindowsapps", "windowsdefender", "windowsmail",
    "windowsnt", "internetexplorer", "microsoftedge", "uninstallinformation", "msbuild",
    "dotnet", "referenceassemblies", "connecteddevicesplatform", "comms", "history",
];

fn app_roots() -> Vec<PathBuf> {
    let mut v = Vec::new();
    for var in ["LOCALAPPDATA", "APPDATA", "ProgramData", "ProgramFiles", "ProgramFiles(x86)"] {
        if let Ok(p) = std::env::var(var) {
            v.push(PathBuf::from(p));
        }
    }
    if let Ok(l) = std::env::var("LOCALAPPDATA") {
        v.push(PathBuf::from(l).join("Programs"));
    }
    v
}

fn has_saves(dir: &Path) -> bool {
    fn go(d: &Path, depth: u32, budget: &mut u32) -> bool {
        let Ok(rd) = fs::read_dir(d) else { return false };
        for e in rd.flatten() {
            if *budget == 0 {
                return false;
            }
            *budget -= 1;
            let p = e.path();
            let name = e.file_name().to_string_lossy().to_lowercase();
            if p.is_dir() {
                if depth < 3 && go(&p, depth + 1, budget) {
                    return true;
                }
            } else {
                let ext = p
                    .extension()
                    .map(|x| x.to_string_lossy().to_lowercase())
                    .unwrap_or_default();
                if matches!(ext.as_str(), "sav" | "save" | "sl2" | "savegame" | "sgd")
                    || name.contains("save")
                {
                    return true;
                }
            }
        }
        false
    }
    let mut budget = 3000;
    go(dir, 0, &mut budget)
}

fn steam_orphans() -> Vec<CleanItem> {
    let mut out = Vec::new();
    for lib in scanner::steam_libraries() {
        let apps = lib.join("steamapps");
        let common = apps.join("common");
        let Ok(rd) = fs::read_dir(&common) else { continue };

        let mut installed: HashSet<String> = HashSet::new();
        if let Ok(files) = fs::read_dir(&apps) {
            for f in files.flatten() {
                let n = f.file_name().to_string_lossy().to_string();
                if n.starts_with("appmanifest_") && n.ends_with(".acf") {
                    if let Ok(t) = fs::read_to_string(f.path()) {
                        for line in t.lines() {
                            if let Some((k, v)) = scanner::kv(line) {
                                if k == "installdir" {
                                    installed.insert(v.to_lowercase());
                                }
                            }
                        }
                    }
                }
            }
        }
        if installed.is_empty() {
            continue; // can't tell: don't guess
        }
        for e in rd.flatten() {
            let p = e.path();
            if !p.is_dir() {
                continue;
            }
            let name = e.file_name().to_string_lossy().to_string();
            let l = name.to_lowercase();
            if installed.contains(&l) || l.starts_with("steamworks") {
                continue;
            }
            out.push(CleanItem {
                size: path_size(&p),
                warning: if has_saves(&p) { Some(SAVE_WARN.to_string()) } else { None },
                path: p,
                kind: "Game folder Steam has no record of".to_string(),
                note: "May be left over from an uninstalled game, a manual install, or mods. Check first."
                    .to_string(),
                group: 0,
                copies: 1,
            });
        }
    }
    out
}

fn by_names(names: &[String]) -> Vec<CleanItem> {
    let mut out = Vec::new();
    let mut seen: HashSet<PathBuf> = HashSet::new();
    for name in names {
        let nn = norm(&clean_name(name));
        if nn.len() < 4 {
            continue;
        }
        for root in app_roots() {
            let Ok(rd) = fs::read_dir(&root) else { continue };
            for e in rd.flatten() {
                let p = e.path();
                if !p.is_dir() {
                    continue;
                }
                let nf = norm(&e.file_name().to_string_lossy());
                if nf.len() < 3 || SKIP_FOLDERS.contains(&nf.as_str()) {
                    continue;
                }
                if (nf == nn || nf.contains(&nn)) && seen.insert(p.clone()) {
                    let place = root
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_default();
                    out.push(CleanItem {
                        size: path_size(&p),
                        warning: if has_saves(&p) { Some(SAVE_WARN.to_string()) } else { None },
                        path: p,
                        kind: format!("Folder matching \"{name}\""),
                        note: format!("Found in {place}. Registry entries are never touched."),
                        group: 0,
                        copies: 1,
                    });
                }
            }
        }
    }
    out
}

pub fn find_leftovers(gone: &[String], query: &str) -> Vec<CleanItem> {
    let mut out = steam_orphans();
    let mut names: Vec<String> = gone.to_vec();
    if !query.trim().is_empty() {
        names.push(query.trim().to_string());
    }
    if !names.is_empty() {
        out.extend(by_names(&names));
    }
    out
}

// =============== installed programs memory ===============

fn installed_programs() -> Vec<String> {
    use winreg::{enums::*, RegKey};
    let mut out = Vec::new();
    let sources = [
        (HKEY_LOCAL_MACHINE, r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall"),
        (HKEY_LOCAL_MACHINE, r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall"),
        (HKEY_CURRENT_USER, r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall"),
    ];
    for (hive, path) in sources {
        let root = RegKey::predef(hive);
        if let Ok(k) = root.open_subkey(path) {
            for sub in k.enum_keys().flatten() {
                if let Ok(sk) = k.open_subkey(&sub) {
                    let dn: Result<String, _> = sk.get_value("DisplayName");
                    let sc: u32 = sk.get_value("SystemComponent").unwrap_or(0);
                    if let Ok(n) = dn {
                        if sc == 0 && !n.trim().is_empty() {
                            out.push(n.trim().to_string());
                        }
                    }
                }
            }
        }
    }
    out.sort();
    out.dedup();
    out
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct Snap {
    installed: Vec<String>,
    gone: Vec<String>,
}

fn snap_path() -> Option<PathBuf> {
    let dir = dirs::config_dir()?.join("Kilonix");
    fs::create_dir_all(&dir).ok()?;
    Some(dir.join("installed_snapshot.json"))
}

fn load_snap() -> Snap {
    snap_path()
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn save_snap(s: &Snap) {
    if let (Some(p), Ok(json)) = (snap_path(), serde_json::to_string_pretty(s)) {
        let _ = fs::write(p, json);
    }
}

/// Remembers which programs are installed. Returns programs that have disappeared
/// since Kilonix last looked (so we know what to search leftovers for).
pub fn refresh_installed() -> Vec<String> {
    let current = installed_programs();
    let cur: HashSet<String> = current.iter().map(|n| norm(&clean_name(n))).collect();
    let mut snap = load_snap();
    if !snap.installed.is_empty() {
        for old in snap.installed.clone() {
            let k = norm(&clean_name(&old));
            let known = snap.gone.iter().any(|g| norm(&clean_name(g)) == k);
            if !k.is_empty() && !cur.contains(&k) && !known {
                snap.gone.push(old);
            }
        }
    }
    snap.gone.retain(|g| !cur.contains(&norm(&clean_name(g))));
    snap.gone.truncate(100);
    snap.installed = current;
    save_snap(&snap);
    snap.gone
}

pub fn clear_gone() {
    let mut snap = load_snap();
    snap.gone.clear();
    save_snap(&snap);
}

// =============== Recycle Bin (the only action) ===============

fn is_safe_target(p: &Path) -> bool {
    if p.parent().is_none() || !p.exists() {
        return false;
    }
    let win = std::env::var("SystemRoot")
        .unwrap_or_else(|_| "C:\\Windows".to_string())
        .to_lowercase();
    !p.to_string_lossy().to_lowercase().starts_with(&win)
}

#[derive(Serialize, Deserialize, Clone, Default)]
struct Batch {
    ts: u64,
    paths: Vec<PathBuf>,
}

fn log_path() -> Option<PathBuf> {
    let dir = dirs::config_dir()?.join("Kilonix");
    fs::create_dir_all(&dir).ok()?;
    Some(dir.join("removal_log.json"))
}

fn load_log() -> Vec<Batch> {
    log_path()
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn save_log(l: &[Batch]) {
    if let (Some(p), Ok(json)) = (log_path(), serde_json::to_string_pretty(l)) {
        let _ = fs::write(p, json);
    }
}

pub fn last_batch_count() -> usize {
    load_log().last().map(|b| b.paths.len()).unwrap_or(0)
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Moves items to the Recycle Bin. Never deletes permanently: if an item can't be
/// recycled, it is left alone. Remembers what was moved so it can be restored.
pub fn recycle(paths: &[PathBuf]) -> String {
    let mut done: Vec<PathBuf> = Vec::new();
    let mut fail = 0;
    for p in paths {
        if is_safe_target(p) && trash::delete(p).is_ok() {
            done.push(p.clone());
        } else {
            fail += 1;
        }
    }
    let ok = done.len();
    if ok > 0 {
        let mut log = load_log();
        log.push(Batch { ts: now_secs(), paths: done });
        while log.len() > 20 {
            log.remove(0);
        }
        save_log(&log);
    }
    let mut s = format!("Moved {ok} item(s) to the Recycle Bin. Use 'Restore last removal' to undo.");
    if fail > 0 {
        s.push_str(&format!(
            " {fail} item(s) could not be moved (in use, or needs administrator rights) and were left untouched."
        ));
    }
    s
}

/// Puts the most recent batch back where it came from, using the Recycle Bin.
pub fn restore_last() -> String {
    let mut log = load_log();
    let Some(batch) = log.pop() else {
        return "Nothing to restore.".to_string();
    };
    let items = match trash::os_limited::list() {
        Ok(v) => v,
        Err(e) => return format!("Could not read the Recycle Bin: {e}"),
    };
    let mut ok = 0;
    let mut missing: Vec<PathBuf> = Vec::new();
    for path in &batch.paths {
        let want = path.to_string_lossy().to_lowercase();
        let mut matches: Vec<&trash::TrashItem> = items
            .iter()
            .filter(|i| i.original_path().to_string_lossy().to_lowercase() == want)
            .collect();
        matches.sort_by_key(|i| i.time_deleted);
        let restored = match matches.last() {
            Some(it) => trash::os_limited::restore_all(vec![(*it).clone()]).is_ok(),
            None => false,
        };
        if restored {
            ok += 1;
        } else {
            missing.push(path.clone());
        }
    }
    let n_missing = missing.len();
    if n_missing > 0 {
        log.push(Batch { ts: batch.ts, paths: missing });
    }
    save_log(&log);
    let mut s = format!("Restored {ok} item(s) to their original locations.");
    if n_missing > 0 {
        s.push_str(&format!(
            " {n_missing} could not be restored (the Recycle Bin may have been emptied, or a file with that name already exists)."
        ));
    }
    s
}

// =============== manual scan: any folder or drive ===============

static CANCEL: AtomicBool = AtomicBool::new(false);
static SEEN: AtomicU64 = AtomicU64::new(0);
static CAND: AtomicU64 = AtomicU64::new(0);
static HASHED: AtomicU64 = AtomicU64::new(0);
static PHASE: AtomicU8 = AtomicU8::new(0);

pub fn reset_progress() {
    CANCEL.store(false, Ordering::Relaxed);
    SEEN.store(0, Ordering::Relaxed);
    CAND.store(0, Ordering::Relaxed);
    HASHED.store(0, Ordering::Relaxed);
    PHASE.store(1, Ordering::Relaxed);
}

pub fn cancel() {
    CANCEL.store(true, Ordering::Relaxed);
}

pub fn cancelled() -> bool {
    CANCEL.load(Ordering::Relaxed)
}

pub fn progress_text() -> String {
    match PHASE.load(Ordering::Relaxed) {
        1 => format!(
            "Looking through folders... {} files examined",
            SEEN.load(Ordering::Relaxed)
        ),
        2 => format!(
            "Comparing possible duplicates... {} of {}",
            HASHED.load(Ordering::Relaxed),
            CAND.load(Ordering::Relaxed)
        ),
        _ => String::new(),
    }
}

fn skip_dir(p: &Path) -> bool {
    let n = p
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    matches!(
        n.as_str(),
        "$recycle.bin" | "system volume information" | "windows" | "winsxs" | "windows.old" | "$windows.~bt" | "recovery"
    )
}

fn risk(p: &Path) -> Option<String> {
    let s = p.to_string_lossy().to_lowercase();
    let ext = p
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let in_prog = s.contains("\\program files") || s.contains("\\programdata\\") || s.contains("\\appdata\\");
    let sys_ext = matches!(ext.as_str(), "dll" | "sys" | "drv" | "ocx");
    if in_prog || sys_ext {
        Some("Part of an installed program: it may need this exact copy. Check before removing.".to_string())
    } else {
        None
    }
}

fn partial_hash(p: &Path) -> Option<String> {
    let mut f = fs::File::open(p).ok()?;
    let mut buf = vec![0u8; 65536];
    let n = f.read(&mut buf).ok()?;
    let mut h = Sha256::new();
    h.update(&buf[..n]);
    Some(format!("{:x}", h.finalize()))
}

fn mk_item(p: PathBuf, size: u64, copies: usize, group: u64) -> CleanItem {
    let ext = p
        .extension()
        .map(|e| e.to_string_lossy().to_uppercase())
        .unwrap_or_default();
    let kind = if ext.is_empty() { "File".to_string() } else { format!("{ext} file") };
    let warning = risk(&p);
    CleanItem {
        path: p,
        size,
        kind,
        note: format!("{copies} identical copies"),
        group,
        copies,
        warning,
    }
}

fn gid(h: &str) -> u64 {
    u64::from_str_radix(&h[..16], 16).unwrap_or(1)
}

/// Finds identical files inside `root` (a folder or a whole drive).
/// If `target` is given, only copies of that one file are looked for.
fn is_program_dir(p: &Path) -> bool {
    let n = p
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    matches!(n.as_str(), "program files" | "program files (x86)" | "programdata" | "appdata")
}

fn is_program_lib(p: &Path) -> bool {
    let ext = p
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    matches!(ext.as_str(), "dll" | "sys" | "drv" | "ocx")
}

pub fn scan_folder(
    root: &Path,
    target: Option<&Path>,
    min_size: u64,
    skip_programs: bool,
) -> Vec<CleanItem> {
    let tsize = target.and_then(|t| fs::metadata(t).ok()).map(|m| m.len());
    let mut files: Vec<(PathBuf, u64)> = Vec::new();
    let mut stack: Vec<(PathBuf, u32)> = vec![(root.to_path_buf(), 0)];
    while let Some((dir, depth)) = stack.pop() {
        if CANCEL.load(Ordering::Relaxed) {
            PHASE.store(0, Ordering::Relaxed);
            return vec![];
        }
        let Ok(rd) = fs::read_dir(&dir) else { continue };
        for e in rd.flatten() {
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_symlink() {
                continue;
            }
            let p = e.path();
            if ft.is_dir() {
                if depth < 32 && !skip_dir(&p) && !(skip_programs && is_program_dir(&p)) {
                    stack.push((p, depth + 1));
                }
            } else if ft.is_file() {
                SEEN.fetch_add(1, Ordering::Relaxed);
                if skip_programs && tsize.is_none() && is_program_lib(&p) {
                    continue;
                }
                if let Ok(md) = e.metadata() {
                    let sz = md.len();
                    let keep = match tsize {
                        Some(ts) => sz == ts && ts > 0,
                        None => sz >= min_size && sz > 0,
                    };
                    if keep {
                        files.push((p, sz));
                    }
                }
            }
        }
    }

    PHASE.store(2, Ordering::Relaxed);

    // ---- one specific file ----
    if let (Some(t), Some(ts)) = (target, tsize) {
        CAND.store(files.len() as u64 + 1, Ordering::Relaxed);
        let Some(th) = sha256_file(t) else {
            PHASE.store(0, Ordering::Relaxed);
            return vec![];
        };
        let g = gid(&th);
        let mut same: Vec<PathBuf> = Vec::new();
        for (p, _) in files {
            if CANCEL.load(Ordering::Relaxed) {
                PHASE.store(0, Ordering::Relaxed);
                return vec![];
            }
            HASHED.fetch_add(1, Ordering::Relaxed);
            if p.as_path() == t {
                continue;
            }
            if sha256_file(&p).as_deref() == Some(th.as_str()) {
                same.push(p);
            }
        }
        PHASE.store(0, Ordering::Relaxed);
        if same.is_empty() {
            return vec![];
        }
        let copies = same.len() + 1;
        let mut out = vec![mk_item(t.to_path_buf(), ts, copies, g)];
        for p in same {
            out.push(mk_item(p, ts, copies, g));
        }
        return out;
    }

    // ---- everything: group by size, then by content ----
    let mut by_size: HashMap<u64, Vec<PathBuf>> = HashMap::new();
    for (p, sz) in files {
        by_size.entry(sz).or_default().push(p);
    }
    by_size.retain(|_, v| v.len() > 1);
    CAND.store(by_size.values().map(|v| v.len() as u64).sum(), Ordering::Relaxed);

    let mut groups: Vec<(u64, Vec<CleanItem>)> = Vec::new();
    for (size, paths) in by_size {
        if CANCEL.load(Ordering::Relaxed) {
            PHASE.store(0, Ordering::Relaxed);
            return vec![];
        }
        let mut by_partial: HashMap<String, Vec<PathBuf>> = HashMap::new();
        for p in paths {
            HASHED.fetch_add(1, Ordering::Relaxed);
            if let Some(h) = partial_hash(&p) {
                by_partial.entry(h).or_default().push(p);
            }
        }
        for (_, ps) in by_partial {
            if ps.len() < 2 {
                continue;
            }
            let mut by_full: HashMap<String, Vec<PathBuf>> = HashMap::new();
            for p in ps {
                if let Some(h) = sha256_file(&p) {
                    by_full.entry(h).or_default().push(p);
                }
            }
            for (h, same) in by_full {
                if same.len() < 2 {
                    continue;
                }
                let copies = same.len();
                let g = gid(&h);
                let wasted = size * (copies as u64 - 1);
                let items: Vec<CleanItem> =
                    same.into_iter().map(|p| mk_item(p, size, copies, g)).collect();
                groups.push((wasted, items));
            }
        }
    }
    PHASE.store(0, Ordering::Relaxed);

    groups.sort_by(|a, b| b.0.cmp(&a.0));
    let mut out: Vec<CleanItem> = Vec::new();
    for (_, mut items) in groups {
        if out.len() >= 600 {
            break;
        }
        items.sort_by(|a, b| a.path.cmp(&b.path));
        out.extend(items);
    }
    out
}
