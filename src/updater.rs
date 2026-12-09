//! One-click self-update: download the release zip + SHA-256 file from GitHub,
//! verify the checksum, unpack kilonix.exe and swap it in with `self-replace`.
//!
//! IMPORTANT: a SHA-256 file published next to the zip proves the download is
//! complete and not corrupted. It does NOT prove who published it. Protecting
//! against a hijacked GitHub account needs a digital signature (planned).
use crate::update::UpdateInfo;
use sha2::{Digest, Sha256};
use std::io::{Cursor, Read};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, AtomicU8, Ordering};
use std::time::Duration;

static PHASE: AtomicU8 = AtomicU8::new(0);
static GOT: AtomicU64 = AtomicU64::new(0);
static TOTAL: AtomicU64 = AtomicU64::new(0);

const MAX_ZIP: u64 = 120 * 1024 * 1024;
const MAX_EXE: u64 = 250 * 1024 * 1024;

pub fn progress_text() -> String {
    let mb = |b: u64| b as f64 / 1_048_576.0;
    match PHASE.load(Ordering::Relaxed) {
        1 => {
            let got = GOT.load(Ordering::Relaxed);
            let total = TOTAL.load(Ordering::Relaxed);
            if total > 0 {
                format!("Downloading update... {:.1} / {:.1} MB", mb(got), mb(total))
            } else {
                format!("Downloading update... {:.1} MB", mb(got))
            }
        }
        2 => "Verifying checksum...".to_string(),
        3 => "Unpacking...".to_string(),
        4 => "Installing...".to_string(),
        _ => "Starting...".to_string(),
    }
}

/// Only links inside this project's own release downloads are accepted.
fn allowed_url(url: &str, repo_url: &str) -> bool {
    let prefix = format!("{}/releases/download/", repo_url.trim_end_matches('/')).to_lowercase();
    url.to_lowercase().starts_with(&prefix)
}

fn download(agent: &ureq::Agent, url: &str, max: u64, track: bool) -> Result<Vec<u8>, String> {
    let resp = agent
        .get(url)
        .call()
        .map_err(|e| format!("Download failed: {e}"))?;
    let total = resp
        .header("Content-Length")
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(0);
    if total > max {
        return Err("The download is larger than expected, so it was cancelled.".to_string());
    }
    if track {
        TOTAL.store(total, Ordering::Relaxed);
        GOT.store(0, Ordering::Relaxed);
    }
    let mut reader = resp.into_reader().take(max + 1);
    let mut buf: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 65536];
    loop {
        let n = reader.read(&mut chunk).map_err(|e| format!("Download interrupted: {e}"))?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
        if track {
            GOT.fetch_add(n as u64, Ordering::Relaxed);
        }
        if buf.len() as u64 > max {
            return Err("The download is larger than expected, so it was cancelled.".to_string());
        }
    }
    Ok(buf)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Downloads, verifies and installs the update. On success the running program has
/// been replaced on disk; the caller then starts the new copy and exits.
pub fn install(info: &UpdateInfo, repo_url: &str, current_version: &str) -> Result<(), String> {
    PHASE.store(1, Ordering::Relaxed);
    GOT.store(0, Ordering::Relaxed);
    TOTAL.store(0, Ordering::Relaxed);

    let (Some(zip_url), Some(sha_url)) = (&info.zip_url, &info.sha_url) else {
        return Err("This release has no installable files. Use the download page instead.".to_string());
    };
    if !allowed_url(zip_url, repo_url) || !allowed_url(sha_url, repo_url) {
        return Err("The download link is not from this project's releases, so it was refused.".to_string());
    }
    if info.zip_name != format!("Kilonix-v{}.zip", info.latest) {
        return Err("Unexpected file name in the release.".to_string());
    }

    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(10))
        .timeout_read(Duration::from_secs(30))
        .user_agent(&format!("Kilonix/{current_version}"))
        .build();

    // 1. download
    let zip_bytes = download(&agent, zip_url, MAX_ZIP, true)?;
    let sha_bytes = download(&agent, sha_url, 4096, false)?;

    // 2. verify checksum
    PHASE.store(2, Ordering::Relaxed);
    let actual = hex(&Sha256::digest(&zip_bytes));
    let sha_text = String::from_utf8_lossy(&sha_bytes).to_string();
    let expected = sha_text
        .split_whitespace()
        .next()
        .unwrap_or("")
        .to_lowercase();
    if expected.len() != 64 || !expected.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("The checksum file is not valid, so the update was cancelled.".to_string());
    }
    if expected != actual {
        return Err("The checksum does not match: the download is damaged or was changed. Nothing was installed.".to_string());
    }

    // 3. unpack kilonix.exe (kept in memory, never written outside our temp file)
    PHASE.store(3, Ordering::Relaxed);
    let mut archive = zip::ZipArchive::new(Cursor::new(zip_bytes))
        .map_err(|e| format!("The update file is not a valid zip: {e}"))?;
    let mut exe: Option<Vec<u8>> = None;
    for i in 0..archive.len() {
        let mut f = archive.by_index(i).map_err(|e| e.to_string())?;
        if f.is_dir() {
            continue;
        }
        let name = f.name().replace('\\', "/");
        if name == "kilonix.exe" || name.ends_with("/kilonix.exe") {
            let mut buf = Vec::new();
            f.by_ref()
                .take(MAX_EXE + 1)
                .read_to_end(&mut buf)
                .map_err(|e| format!("Could not unpack the update: {e}"))?;
            if buf.len() as u64 > MAX_EXE {
                return Err("The program inside the update is larger than expected.".to_string());
            }
            exe = Some(buf);
            break;
        }
    }
    let exe = exe.ok_or_else(|| "kilonix.exe was not found inside the update.".to_string())?;
    if exe.len() < 100_000 || &exe[..2] != b"MZ" {
        return Err("The file inside the update does not look like a Windows program.".to_string());
    }

    // 4. write to a temp file, keep a copy of the current version, swap
    PHASE.store(4, Ordering::Relaxed);
    let tmp_dir: PathBuf = std::env::temp_dir().join("kilonix-update");
    std::fs::create_dir_all(&tmp_dir).map_err(|e| format!("Could not create a temporary folder: {e}"))?;
    let tmp_exe = tmp_dir.join("kilonix-new.exe");
    std::fs::write(&tmp_exe, &exe).map_err(|e| format!("Could not save the update: {e}"))?;

    let current = std::env::current_exe().map_err(|e| format!("Could not find the running program: {e}"))?;
    if let Some(dir) = dirs::data_local_dir().map(|d| d.join("Kilonix").join("previous")) {
        if std::fs::create_dir_all(&dir).is_ok() {
            // Safety net: a copy of the version being replaced. Copy only, best effort.
            let _ = std::fs::copy(&current, dir.join(format!("kilonix-{current_version}.exe")));
        }
    }

    let result = self_replace::self_replace(&tmp_exe);
    let _ = std::fs::remove_file(&tmp_exe);
    result.map_err(|e| {
        format!("Could not replace the program ({e}). If Kilonix is in a protected folder, use the download page instead.")
    })
}
