//! Local save-file backups: plain folder copies under %LOCALAPPDATA%\Kilonix\backups
use std::{
    fs, io,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

const LIMIT: u64 = 2 * 1024 * 1024 * 1024; // refuse folders over 2 GB

fn hash(s: &str) -> u32 {
    let mut h: u32 = 0x811c9dc5;
    for b in s.bytes() {
        h ^= b as u32;
        h = h.wrapping_mul(16777619);
    }
    h
}

fn root(name: &str, id: &str) -> Option<PathBuf> {
    let safe: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    let dir = dirs::data_local_dir()?
        .join("Kilonix")
        .join("backups")
        .join(format!("{safe}_{:08x}", hash(id)));
    Some(dir)
}

fn timestamp() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0) as i64;
    let days = secs.div_euclid(86400);
    let rem = secs.rem_euclid(86400);
    let (h, mi, s) = (rem / 3600, (rem % 3600) / 60, rem % 60);
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}{m:02}{d:02}-{h:02}{mi:02}{s:02}")
}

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

fn copy_dir(src: &Path, dst: &Path) -> io::Result<()> {
    fs::create_dir_all(dst)?;
    for e in fs::read_dir(src)? {
        let e = e?;
        let ft = e.file_type()?;
        let to = dst.join(e.file_name());
        if ft.is_dir() {
            copy_dir(&e.path(), &to)?;
        } else if ft.is_file() {
            fs::copy(e.path(), &to)?;
        }
    }
    Ok(())
}

/// Newest first.
pub fn list(name: &str, id: &str) -> Vec<String> {
    let Some(r) = root(name, id) else { return vec![] };
    let mut v: Vec<String> = fs::read_dir(r)
        .map(|rd| {
            rd.flatten()
                .filter(|e| e.path().is_dir())
                .map(|e| e.file_name().to_string_lossy().to_string())
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v.reverse();
    v
}

/// Copy-only. Writes into a brand-new folder and never touches the original saves,
/// never overwrites, never deletes.
pub fn backup_game(save: &Path, name: &str, id: &str, label: &str) -> Result<String, String> {
    if !save.is_dir() {
        return Err("save folder not found".into());
    }
    if save.parent().is_none() {
        return Err("pick the game's save folder, not a whole drive".into());
    }
    if dir_size(save, LIMIT) > LIMIT {
        return Err("folder is over 2 GB; pick the actual save folder".into());
    }
    let r = root(name, id).ok_or("no data folder")?;
    let base = format!("{}_{}", timestamp(), label);
    let mut dst = r.join(&base);
    let mut n = 2;
    while dst.exists() {
        dst = r.join(format!("{base}-{n}"));
        n += 1;
    }
    copy_dir(save, &dst).map_err(|e| e.to_string())?;
    Ok(format!("Saves copied to {}", dst.display()))
}

/// The backups folder for a game, if any backup exists.
pub fn existing_root(name: &str, id: &str) -> Option<PathBuf> {
    root(name, id).filter(|p| p.is_dir())
}
