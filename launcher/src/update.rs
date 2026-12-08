//! Update check. The ONLY network code in Kilonix.
//! It asks GitHub for the list of releases (a read-only request) and compares versions.
//! No personal data, file names or identifiers are sent. As with any web request,
//! GitHub can see the IP address the request comes from.
use std::time::Duration;

#[derive(Clone, Debug)]
pub struct UpdateInfo {
    pub latest: String,
    pub newer: bool,
    pub notes: String,
    pub page: String,
}

fn api_url(repo_url: &str) -> Option<String> {
    let rest = repo_url.strip_prefix("https://github.com/")?;
    if rest.contains("YOUR-GITHUB") {
        return None;
    }
    Some(format!(
        "https://api.github.com/repos/{}/releases?per_page=15",
        rest.trim_end_matches('/')
    ))
}

pub fn check(repo_url: &str, current: &str) -> Result<UpdateInfo, String> {
    let url = api_url(repo_url).ok_or_else(|| "The GitHub link is not set yet.".to_string())?;
    let cur = semver::Version::parse(current.trim_start_matches('v'))
        .map_err(|e| format!("Unreadable current version: {e}"))?;
    let allow_pre = !cur.pre.is_empty(); // beta builds also see beta releases

    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(10))
        .user_agent(&format!("Kilonix/{current}"))
        .build();
    let resp = match agent
        .get(&url)
        .set("Accept", "application/vnd.github+json")
        .call()
    {
        Ok(r) => r,
        Err(ureq::Error::Status(404, _)) => return Err("No release found on GitHub yet.".to_string()),
        Err(ureq::Error::Status(403, _)) | Err(ureq::Error::Status(429, _)) => {
            return Err("GitHub is limiting requests right now. Try again later.".to_string())
        }
        Err(ureq::Error::Status(c, _)) => return Err(format!("GitHub answered with error {c}.")),
        Err(e) => return Err(format!("Could not reach GitHub ({e}). Are you offline?")),
    };
    let body = resp.into_string().map_err(|e| e.to_string())?;
    let v: serde_json::Value = serde_json::from_str(&body).map_err(|e| e.to_string())?;
    let list = v.as_array().ok_or_else(|| "Unexpected answer from GitHub.".to_string())?;

    let mut best: Option<(semver::Version, &serde_json::Value)> = None;
    for r in list {
        if r.get("draft").and_then(|x| x.as_bool()).unwrap_or(false) {
            continue;
        }
        let pre = r.get("prerelease").and_then(|x| x.as_bool()).unwrap_or(false);
        if pre && !allow_pre {
            continue;
        }
        let Some(tag) = r.get("tag_name").and_then(|x| x.as_str()) else { continue };
        let Ok(ver) = semver::Version::parse(tag.trim_start_matches('v')) else { continue };
        if best.as_ref().map_or(true, |(b, _)| ver > *b) {
            best = Some((ver, r));
        }
    }
    let (ver, r) = best.ok_or_else(|| "No release found on GitHub yet.".to_string())?;
    let notes: String = r
        .get("body")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .chars()
        .take(500)
        .collect();
    Ok(UpdateInfo {
        latest: ver.to_string(),
        newer: ver > cur,
        notes,
        page: r
            .get("html_url")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string(),
    })
}

// ---------- local time (no extra crates) ----------

#[repr(C)]
struct WinTime {
    year: u16,
    month: u16,
    dow: u16,
    day: u16,
    hour: u16,
    minute: u16,
    second: u16,
    ms: u16,
}

#[link(name = "kernel32")]
extern "system" {
    fn GetLocalTime(st: *mut WinTime);
}

/// (today as YYYY-MM-DD, minutes since local midnight)
pub fn now_local() -> (String, u32) {
    let mut t = WinTime { year: 0, month: 0, dow: 0, day: 0, hour: 0, minute: 0, second: 0, ms: 0 };
    unsafe {
        GetLocalTime(&mut t);
    }
    (
        format!("{:04}-{:02}-{:02}", t.year, t.month, t.day),
        t.hour as u32 * 60 + t.minute as u32,
    )
}

/// "18:30" -> minutes since midnight
pub fn parse_time(s: &str) -> Option<u32> {
    let (h, m) = s.trim().split_once(':')?;
    let (h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
    if h < 24 && m < 60 {
        Some(h * 60 + m)
    } else {
        None
    }
}
