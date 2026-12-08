//! Hardware readings: disks, CPU temperature, GPU (NVIDIA + generic/AMD), GPU name.
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, AtomicU8, Ordering};
use std::sync::Mutex;
use sysinfo::{Components, Disks};

#[derive(Clone, Debug)]
pub struct GpuInfo {
    pub util: f32,
    pub temp: Option<f32>,
    pub mem_used: f32,          // MB
    pub mem_total: Option<f32>, // MB
}

#[derive(Clone, Debug)]
pub struct DiskRow {
    pub mount: String,
    pub total: u64,
    pub free: u64,
}

#[derive(Clone, Debug)]
pub struct Snapshot {
    pub disks: Vec<DiskRow>,
    pub cpu_temp: Option<f32>,
    pub gpu: Option<GpuInfo>,
}

static NVIDIA_STATE: AtomicU8 = AtomicU8::new(0); // 0 unknown, 1 yes, 2 no
static TEMP_MISSES: AtomicU32 = AtomicU32::new(0);
static MONITOR: Mutex<Option<Child>> = Mutex::new(None);
static LATEST: Mutex<Option<(f32, f32, Option<f32>)>> = Mutex::new(None);

fn hide(cmd: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let _ = cmd;
}

pub fn snapshot() -> Snapshot {
    Snapshot {
        disks: disks(),
        cpu_temp: cpu_temp(),
        gpu: gpu(),
    }
}

fn disks() -> Vec<DiskRow> {
    let d = Disks::new_with_refreshed_list();
    d.list()
        .iter()
        .filter(|x| x.total_space() > 0)
        .map(|x| DiskRow {
            mount: x.mount_point().to_string_lossy().to_string(),
            total: x.total_space(),
            free: x.available_space(),
        })
        .collect()
}

// ---------------- CPU temperature ----------------

/// Only REAL CPU sensors are accepted. Motherboard "thermal zone" values (ACPI) are
/// ignored on purpose: many boards report a fixed placeholder (often about 28 C),
/// which looks like a CPU temperature but never changes.
fn cpu_temp() -> Option<f32> {
    sysinfo_temp().or_else(lhm_temp)
}

fn sysinfo_temp() -> Option<f32> {
    let comps = Components::new_with_refreshed_list();
    let mut best: Option<f32> = None;
    for c in comps.list().iter() {
        let t: Option<f32> = c.temperature().into();
        let Some(t) = t else { continue };
        if !(1.0..150.0).contains(&t) {
            continue;
        }
        let label = c.label().to_lowercase();
        let is_cpu = ["cpu", "core", "package", "tctl", "tdie"]
            .iter()
            .any(|k| label.contains(k));
        if is_cpu {
            best = Some(best.map_or(t, |b: f32| b.max(t)));
        }
    }
    best
}

/// Reads the CPU temperature from LibreHardwareMonitor, if it is running.
/// Retries rarely after failures to avoid wasting CPU on PowerShell.
fn lhm_temp() -> Option<f32> {
    let misses = TEMP_MISSES.load(Ordering::Relaxed);
    if misses > 0 && misses % 10 != 0 {
        TEMP_MISSES.store(misses + 1, Ordering::Relaxed);
        return None;
    }
    let script = "$ErrorActionPreference='SilentlyContinue'; \
        $v = Get-CimInstance -Namespace root/LibreHardwareMonitor -ClassName Sensor | Where-Object { $_.SensorType -eq 'Temperature' -and $_.Name -match 'CPU|Core|Tctl|Tdie|Package' } | ForEach-Object { [double]$_.Value }; \
        if ($v) { 'C|' + ($v | Measure-Object -Maximum).Maximum }";
    let mut cmd = Command::new("powershell");
    cmd.args(["-NoProfile", "-Command", script]);
    hide(&mut cmd);
    let result = cmd.output().ok().and_then(|o| {
        let s = String::from_utf8_lossy(&o.stdout).trim().to_string();
        let (_, val) = s.split_once('|')?;
        let c: f32 = val.trim().replace(',', ".").parse().ok()?;
        if (1.0..150.0).contains(&c) { Some(c) } else { None }
    });
    if result.is_some() {
        TEMP_MISSES.store(0, Ordering::Relaxed);
    } else {
        TEMP_MISSES.store(misses + 1, Ordering::Relaxed);
    }
    result
}

// ---------------- GPU ----------------

fn gpu() -> Option<GpuInfo> {
    if NVIDIA_STATE.load(Ordering::Relaxed) != 2 {
        if let Some(g) = query_nvidia() {
            NVIDIA_STATE.store(1, Ordering::Relaxed);
            return Some(g);
        }
        NVIDIA_STATE.store(2, Ordering::Relaxed);
    }
    // AMD / Intel / anything else: Windows performance counters via a helper process.
    start_gpu_monitor();
    let latest = LATEST.lock().ok().and_then(|l| *l)?;
    Some(GpuInfo {
        util: latest.0,
        temp: latest.2,
        mem_used: latest.1,
        mem_total: None,
    })
}

/// Uses nvidia-smi (installed with NVIDIA drivers). None if no NVIDIA GPU.
fn query_nvidia() -> Option<GpuInfo> {
    let mut cmd = Command::new("nvidia-smi");
    cmd.args([
        "--query-gpu=utilization.gpu,temperature.gpu,memory.used,memory.total",
        "--format=csv,noheader,nounits",
    ]);
    hide(&mut cmd);
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8_lossy(&out.stdout).to_string();
    let line = s.lines().next()?;
    let p: Vec<&str> = line.split(',').map(|x| x.trim()).collect();
    if p.len() < 4 {
        return None;
    }
    Some(GpuInfo {
        util: p[0].parse().ok()?,
        temp: p[1].parse().ok(),
        mem_used: p[2].parse().ok()?,
        mem_total: p[3].parse().ok(),
    })
}

const MONITOR_SCRIPT: &str = "$ErrorActionPreference='SilentlyContinue'; $pp=__PID__; \
while (Get-Process -Id $pp) { \
 $all=(Get-Counter -Counter @('\\GPU Engine(*engtype_3D)\\Utilization Percentage','\\GPU Adapter Memory(*)\\Dedicated Usage')).CounterSamples; \
 $u=0; $m=0; \
 $s=$all | Where-Object { $_.Path -like '*gpu engine*' }; \
 if ($s) { $u=($s | Measure-Object CookedValue -Sum).Sum }; \
 if ($u -gt 100) { $u=100 }; \
 $d=$all | Where-Object { $_.Path -like '*gpu adapter memory*' }; \
 if ($d) { $m=($d | Measure-Object CookedValue -Maximum).Maximum/1MB }; \
 $t=''; \
 $ts=Get-CimInstance -Namespace root/LibreHardwareMonitor -ClassName Sensor | Where-Object { $_.SensorType -eq 'Temperature' -and $_.Name -match 'GPU' } | ForEach-Object { [double]$_.Value }; \
 if ($ts) { $t=[int](($ts | Measure-Object -Maximum).Maximum) }; \
 [Console]::Out.WriteLine(([int]$u).ToString()+'|'+([int]$m).ToString()+'|'+$t); \
 [Console]::Out.Flush(); \
 Start-Sleep -Milliseconds 500 \
}";

/// Starts one long-lived PowerShell that streams GPU load/VRAM (and temperature
/// if LibreHardwareMonitor is running). It exits by itself when Kilonix exits.
pub fn start_gpu_monitor() {
    let Ok(mut guard) = MONITOR.lock() else { return };
    if let Some(child) = guard.as_mut() {
        if matches!(child.try_wait(), Ok(None)) {
            return; // already running
        }
    }
    let script = MONITOR_SCRIPT.replace("__PID__", &std::process::id().to_string());
    let mut cmd = Command::new("powershell");
    cmd.args(["-NoProfile", "-Command", &script])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    hide(&mut cmd);
    if let Ok(mut child) = cmd.spawn() {
        if let Some(out) = child.stdout.take() {
            std::thread::spawn(move || {
                for line in BufReader::new(out).lines().map_while(Result::ok) {
                    let p: Vec<&str> = line.trim().split('|').collect();
                    if p.len() >= 2 {
                        let util: f32 = p[0].parse().unwrap_or(0.0);
                        let mem: f32 = p[1].parse().unwrap_or(0.0);
                        let temp: Option<f32> = p.get(2).and_then(|t| t.parse().ok());
                        if let Ok(mut l) = LATEST.lock() {
                            *l = Some((util, mem, temp));
                        }
                    }
                }
            });
        }
        *guard = Some(child);
    }
}

pub fn stop_gpu_monitor() {
    if let Ok(mut g) = MONITOR.lock() {
        if let Some(mut c) = g.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
    if let Ok(mut l) = LATEST.lock() {
        *l = None;
    }
}

/// Names of all video adapters (works for NVIDIA, AMD, Intel).
pub fn gpu_names() -> String {
    let mut cmd = Command::new("powershell");
    cmd.args([
        "-NoProfile",
        "-Command",
        "(Get-CimInstance Win32_VideoController | ForEach-Object { $_.Name }) -join ', '",
    ]);
    hide(&mut cmd);
    cmd.output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default()
}

// ---------------- PC specs ----------------

#[derive(Clone, Debug, Default)]
pub struct Specs {
    pub ok: bool,
    pub cpu_name: String,
    pub cpu_detail: String,
    pub ram_summary: String,
    pub ram_modules: Vec<String>,
    pub gpus: Vec<String>,
    pub disks: Vec<String>,
    pub board: String,
    pub os: String,
    pub cpu_short: String,
    pub cpu_short_detail: String,
    pub ram_short: String,
    pub gpus_short: Vec<String>,
    pub disks_short: Vec<String>,
    pub board_short: String,
    pub os_short: String,
}

const SPECS_SCRIPT: &str = "[Console]::OutputEncoding=[Text.Encoding]::UTF8; $ErrorActionPreference='SilentlyContinue'; \
$cpu = Get-CimInstance Win32_Processor | Select-Object -First 1 Name,NumberOfCores,NumberOfLogicalProcessors,MaxClockSpeed; \
$ram = @(Get-CimInstance Win32_PhysicalMemory | Select-Object Capacity,ConfiguredClockSpeed,Speed,SMBIOSMemoryType,Manufacturer,PartNumber); \
$gpu = @(Get-CimInstance Win32_VideoController | Select-Object Name,DriverVersion); \
$disk = @(Get-PhysicalDisk | Select-Object FriendlyName,MediaType,BusType,Size); \
$board = Get-CimInstance Win32_BaseBoard | Select-Object -First 1 Manufacturer,Product; \
$os = Get-CimInstance Win32_OperatingSystem | Select-Object -First 1 Caption,BuildNumber; \
@{cpu=$cpu;ram=$ram;gpu=$gpu;disk=$disk;board=$board;os=$os} | ConvertTo-Json -Depth 4 -Compress";

fn jlist(v: &serde_json::Value) -> Vec<&serde_json::Value> {
    match v {
        serde_json::Value::Array(a) => a.iter().collect(),
        serde_json::Value::Null => vec![],
        other => vec![other],
    }
}

fn jstr(v: &serde_json::Value, k: &str) -> String {
    match v.get(k) {
        Some(serde_json::Value::String(s)) => s.trim().to_string(),
        Some(serde_json::Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

fn jnum(v: &serde_json::Value, k: &str) -> u64 {
    v.get(k)
        .and_then(|x| x.as_u64().or_else(|| x.as_f64().map(|f| f as u64)))
        .unwrap_or(0)
}

fn ddr_kind(code: u64) -> &'static str {
    match code {
        20 => "DDR",
        21 => "DDR2",
        24 => "DDR3",
        26 => "DDR4",
        29 => "LPDDR3",
        30 => "LPDDR4",
        34 => "DDR5",
        35 => "LPDDR5",
        _ => "",
    }
}

fn fmt_size(bytes: u64) -> String {
    let gb = bytes as f64 / 1e9;
    if gb >= 1000.0 {
        format!("{:.2} TB", gb / 1000.0)
    } else {
        format!("{gb:.0} GB")
    }
}

/// Reads CPU, RAM, GPU, storage, board and OS details once (takes a second or two).
pub fn load_specs() -> Specs {
    let mut cmd = Command::new("powershell");
    cmd.args(["-NoProfile", "-Command", SPECS_SCRIPT]);
    hide(&mut cmd);
    let Ok(out) = cmd.output() else { return Specs::default() };
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    let Ok(v) = serde_json::from_str::<serde_json::Value>(text.trim()) else {
        return Specs::default();
    };
    let null = serde_json::Value::Null;

    // CPU
    let cpu = v.get("cpu").unwrap_or(&null);
    let cpu_name = jstr(cpu, "Name");
    let cpu_detail = format!(
        "{} cores | {} threads | base {:.2} GHz",
        jnum(cpu, "NumberOfCores"),
        jnum(cpu, "NumberOfLogicalProcessors"),
        jnum(cpu, "MaxClockSpeed") as f64 / 1000.0
    );

    // RAM
    let mut ram_modules = Vec::new();
    let mut total_bytes = 0u64;
    let mut first_kind = String::new();
    let mut first_speed = String::new();
    let mut first_mhz = 0u64;
    let mut first_rated = 0u64;
    let mods = jlist(v.get("ram").unwrap_or(&null));
    for m in &mods {
        let cap = jnum(m, "Capacity");
        total_bytes += cap;
        let kind = ddr_kind(jnum(m, "SMBIOSMemoryType")).to_string();
        let conf = jnum(m, "ConfiguredClockSpeed");
        let rated = jnum(m, "Speed");
        let speed = if conf > 0 && rated > conf {
            format!("running {conf} MHz (module rated {rated} MHz)")
        } else if conf > 0 {
            format!("{conf} MHz")
        } else if rated > 0 {
            format!("{rated} MHz")
        } else {
            "speed unknown".to_string()
        };
        if first_speed.is_empty() {
            first_kind = kind.clone();
            first_speed = speed.clone();
            first_mhz = if conf > 0 { conf } else { rated };
            first_rated = rated;
        }
        let maker = format!("{} {}", jstr(m, "Manufacturer"), jstr(m, "PartNumber"));
        ram_modules.push(format!(
            "{} GB | {} | {}",
            cap / 1_073_741_824,
            speed,
            maker.trim()
        ));
    }
    let ram_summary = if mods.is_empty() {
        String::new()
    } else {
        format!(
            "{} GB {} | {} | {} module(s)",
            total_bytes / 1_073_741_824,
            first_kind,
            first_speed,
            mods.len()
        )
    };

    let ram_short = if mods.is_empty() {
        String::new()
    } else {
        let gb = total_bytes / 1_073_741_824;
        let mut r = if first_kind.is_empty() {
            format!("{gb} GB RAM, {first_mhz} MHz")
        } else {
            format!("{gb} GB {first_kind}-{first_mhz}")
        };
        if first_rated > first_mhz && first_mhz > 0 {
            r.push_str(&format!(" (module rated {first_rated})"));
        }
        r
    };

    // GPUs
    let gpus: Vec<String> = jlist(v.get("gpu").unwrap_or(&null))
        .iter()
        .map(|g| format!("{} | driver {}", jstr(g, "Name"), jstr(g, "DriverVersion")))
        .collect();

    let gpus_short: Vec<String> = jlist(v.get("gpu").unwrap_or(&null))
        .iter()
        .map(|g| short_name(&jstr(g, "Name")))
        .collect();

    // Storage
    let mut disks: Vec<String> = Vec::new();
    let mut disks_short: Vec<String> = Vec::new();
    for d in jlist(v.get("disk").unwrap_or(&null)) {
        let media = match d.get("MediaType") {
            Some(serde_json::Value::String(s)) => s.clone(),
            Some(serde_json::Value::Number(n)) => match n.as_u64().unwrap_or(0) {
                3 => "HDD".to_string(),
                4 => "SSD".to_string(),
                5 => "SCM".to_string(),
                _ => String::new(),
            },
            _ => String::new(),
        };
        let bus = match d.get("BusType") {
            Some(serde_json::Value::String(s)) => s.clone(),
            Some(serde_json::Value::Number(n)) => match n.as_u64().unwrap_or(0) {
                17 => "NVMe".to_string(),
                11 => "SATA".to_string(),
                7 => "USB".to_string(),
                _ => String::new(),
            },
            _ => String::new(),
        };
        let kind = format!("{bus} {media}").trim().to_string();
        let size = fmt_size(jnum(d, "Size"));
        disks.push(format!("{} | {} | {}", jstr(d, "FriendlyName"), kind, size));
        disks_short.push(if kind.is_empty() { size.clone() } else { format!("{kind}, {size}") });
    }

    let b = v.get("board").unwrap_or(&null);
    let board = format!("{} {}", jstr(b, "Manufacturer"), jstr(b, "Product")).trim().to_string();
    let o = v.get("os").unwrap_or(&null);
    let os = format!("{} (build {})", jstr(o, "Caption"), jstr(o, "BuildNumber"));

    let board_short = short_board(&jstr(b, "Manufacturer"), &jstr(b, "Product"));
    let os_short = jstr(o, "Caption").replace("Microsoft ", "");
    let cpu_short = short_cpu(&cpu_name);
    let cpu_short_detail = format!(
        "{} cores / {} threads",
        jnum(cpu, "NumberOfCores"),
        jnum(cpu, "NumberOfLogicalProcessors")
    );

    Specs {
        ok: !cpu_name.is_empty() || !gpus.is_empty(),
        cpu_name,
        cpu_detail,
        ram_summary,
        ram_modules,
        gpus,
        disks,
        board,
        os,
        cpu_short,
        cpu_short_detail,
        ram_short,
        gpus_short,
        disks_short,
        board_short,
        os_short,
    }
}

fn short_name(name: &str) -> String {
    name.replace("(R)", "")
        .replace("(TM)", "")
        .replace("(tm)", "")
        .replace("(r)", "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn short_cpu(name: &str) -> String {
    let mut s = short_name(name);
    if let Some(i) = s.find('@') {
        s.truncate(i);
    }
    for junk in [" CPU", " Processor", " with Radeon Graphics", " with Radeon Vega Graphics"] {
        s = s.replace(junk, "");
    }
    s.split_whitespace()
        .filter(|w| !w.to_lowercase().ends_with("-core"))
        .collect::<Vec<_>>()
        .join(" ")
}

fn short_board(maker: &str, product: &str) -> String {
    let m = maker.to_lowercase();
    let maker_short = if m.contains("micro-star") {
        "MSI".to_string()
    } else if m.contains("asustek") {
        "ASUS".to_string()
    } else if m.contains("gigabyte") {
        "Gigabyte".to_string()
    } else if m.contains("asrock") {
        "ASRock".to_string()
    } else {
        maker
            .replace(", Ltd.", "")
            .replace(" Co.", "")
            .replace(" Ltd.", "")
            .replace(" Inc.", "")
            .replace(" INC.", "")
            .replace(" Corporation", "")
            .replace(',', "")
            .trim()
            .to_string()
    };
    let product_short = product.split('(').next().unwrap_or(product).trim();
    format!("{maker_short} {product_short}").trim().to_string()
}
