use std::collections::HashMap;
use std::ffi::c_void;
use std::process::Command;
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

#[derive(Clone, Debug)]
pub struct ProcGroup {
    pub key: String,
    pub name: String,
    pub pids: Vec<u32>,
    pub mem: u64,
    pub protected: bool,
}

/// Never touchable: Windows core, security, drivers, anti-cheat, Kilonix itself.
const PROTECTED: &[&str] = &[
    "system", "registry", "memory compression", "smss.exe", "csrss.exe", "wininit.exe",
    "winlogon.exe", "services.exe", "lsass.exe", "lsaiso.exe", "svchost.exe",
    "fontdrvhost.exe", "dwm.exe", "explorer.exe", "audiodg.exe", "conhost.exe",
    "ctfmon.exe", "sihost.exe", "runtimebroker.exe", "searchhost.exe",
    "searchindexer.exe", "startmenuexperiencehost.exe", "shellexperiencehost.exe",
    "textinputhost.exe", "securityhealthservice.exe", "securityhealthsystray.exe",
    "msmpeng.exe", "nissrv.exe", "wudfhost.exe", "spoolsv.exe", "dllhost.exe",
    "taskhostw.exe", "wmiprvse.exe", "nvcontainer.exe", "nvdisplay.container.exe",
    "radeonsoftware.exe", "amdrsserv.exe", "atieclxx.exe", "kilonix.exe",
    "kilonix-agent.exe",
];

pub fn is_protected_name(key: &str) -> bool {
    PROTECTED.contains(&key)
        || key.contains("anticheat")
        || key.contains("battleye")
        || key.contains("vanguard")
        || key.contains("faceit")
        || key.contains("gameguard")
        || key.contains("punkbuster")
        || key.starts_with("vgc")
        || key.starts_with("vgtray")
        || key.starts_with("beservice")
}

pub fn refresh(sys: &mut System) {
    sys.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::new()
            .with_memory()
            .with_exe(UpdateKind::OnlyIfNotSet),
    );
}

fn collect_all(sys: &System) -> Vec<ProcGroup> {
    let win = std::env::var("SystemRoot")
        .unwrap_or_else(|_| "C:\\Windows".to_string())
        .to_lowercase();
    let me = std::process::id();
    let mut map: HashMap<String, ProcGroup> = HashMap::new();

    for (pid, p) in sys.processes() {
        let name = p.name().to_string_lossy().to_string();
        let key = name.to_lowercase();
        // No readable path (access denied) or inside C:\Windows => protected.
        let in_windows = p
            .exe()
            .map(|e| e.to_string_lossy().to_lowercase().starts_with(&win))
            .unwrap_or(true);
        let prot = in_windows || is_protected_name(&key) || pid.as_u32() == me;
        let entry = map.entry(key.clone()).or_insert(ProcGroup {
            key,
            name,
            pids: Vec::new(),
            mem: 0,
            protected: false,
        });
        entry.pids.push(pid.as_u32());
        entry.mem += p.memory();
        entry.protected |= prot;
    }

    let mut v: Vec<ProcGroup> = map.into_values().collect();
    v.sort_by(|a, b| b.mem.cmp(&a.mem));
    v
}

pub fn collect_groups(sys: &System) -> Vec<ProcGroup> {
    collect_all(sys)
}

/// Process ids (never protected ones) for saved profile app names.
pub fn pids_for_keys(sys: &System, keys: &[String]) -> Vec<u32> {
    collect_all(sys)
        .into_iter()
        .filter(|g| !g.protected && keys.contains(&g.key))
        .flat_map(|g| g.pids)
        .collect()
}

fn hide(cmd: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let _ = cmd;
}

struct EnumCtx {
    pids: Vec<u32>,
    count: usize,
}

#[link(name = "user32")]
extern "system" {
    fn EnumWindows(cb: extern "system" fn(*mut c_void, isize) -> i32, lparam: isize) -> i32;
    fn GetWindowThreadProcessId(h: *mut c_void, pid: *mut u32) -> u32;
    fn IsWindowVisible(h: *mut c_void) -> i32;
    fn PostMessageW(h: *mut c_void, msg: u32, w: usize, l: isize) -> i32;
}

extern "system" fn enum_cb(hwnd: *mut c_void, lparam: isize) -> i32 {
    unsafe {
        let ctx = &mut *(lparam as *mut EnumCtx);
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if ctx.pids.contains(&pid) && IsWindowVisible(hwnd) != 0 {
            PostMessageW(hwnd, 0x0010, 0, 0); // WM_CLOSE = same as clicking the X
            ctx.count += 1;
        }
    }
    1
}

/// Politely asks apps to quit by sending the window "close" message (like clicking X).
/// Apps may ask to save, or just minimize to the tray.
pub fn close_graceful(pids: &[u32]) -> String {
    if pids.is_empty() {
        return "Nothing selected.".to_string();
    }
    let mut ctx = EnumCtx { pids: pids.to_vec(), count: 0 };
    unsafe {
        EnumWindows(enum_cb, &mut ctx as *mut EnumCtx as isize);
    }
    if ctx.count == 0 {
        "No open windows found for those apps (background-only). Use Force close to end them.".to_string()
    } else {
        format!(
            "Sent a close request to {} window(s). Apps that hide in the tray may keep running; use Force close for those.",
            ctx.count
        )
    }
}

/// Ends the processes immediately (like Task Manager "End task"). Unsaved work is lost.
pub fn force_close(pids: &[u32]) -> String {
    if pids.is_empty() {
        return "Nothing selected.".to_string();
    }
    let mut cmd = Command::new("taskkill");
    cmd.arg("/F");
    for p in pids {
        cmd.arg("/PID").arg(p.to_string());
    }
    hide(&mut cmd);
    let _ = cmd.output();
    format!("Force-closed {} process(es).", pids.len())
}

#[repr(C)]
struct PowerThrottling {
    version: u32,
    control_mask: u32,
    state_mask: u32,
}

#[link(name = "kernel32")]
extern "system" {
    fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut c_void;
    fn CloseHandle(h: *mut c_void) -> i32;
    fn SetProcessInformation(h: *mut c_void, class: i32, info: *const c_void, size: u32) -> i32;
    fn SetPriorityClass(h: *mut c_void, class: u32) -> i32;
    fn K32EmptyWorkingSet(h: *mut c_void) -> i32;
}

/// on = Efficiency Mode (EcoQoS + idle priority + trim RAM). off = back to normal.
fn apply_efficiency(pid: u32, on: bool) -> bool {
    unsafe {
        // SET_INFORMATION | SET_QUOTA | QUERY_INFORMATION | QUERY_LIMITED_INFORMATION
        let h = OpenProcess(0x0200 | 0x0100 | 0x0400 | 0x1000, 0, pid);
        if h.is_null() {
            return false;
        }
        let st = PowerThrottling {
            version: 1,
            control_mask: 1,
            state_mask: if on { 1 } else { 0 },
        };
        let a = SetProcessInformation(
            h,
            4, // ProcessPowerThrottling
            &st as *const PowerThrottling as *const c_void,
            std::mem::size_of::<PowerThrottling>() as u32,
        );
        let b = SetPriorityClass(h, if on { 0x40 } else { 0x20 }); // IDLE / NORMAL
        if on {
            K32EmptyWorkingSet(h);
        }
        CloseHandle(h);
        a != 0 || b != 0
    }
}

pub fn set_efficiency(pids: &[u32], on: bool) -> String {
    if pids.is_empty() {
        return "Nothing selected.".to_string();
    }
    let ok = pids.iter().filter(|p| apply_efficiency(**p, on)).count();
    if on {
        format!("Efficiency mode on for {ok}/{} process(es): lower CPU priority, RAM trimmed.", pids.len())
    } else {
        format!("Restored normal mode for {ok}/{} process(es).", pids.len())
    }
}
