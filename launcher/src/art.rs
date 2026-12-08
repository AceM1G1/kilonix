use crate::scanner::{self, Art, Game, LaunchTarget};
use image::imageops::FilterType;
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

/// Thumbnail size. Small on purpose: keeps RAM low.
pub const W: u32 = 166;
pub const H: u32 = 200;

fn cache_dir() -> Option<PathBuf> {
    let d = dirs::cache_dir()?.join("Kilonix").join("art");
    fs::create_dir_all(&d).ok()?;
    Some(d)
}

fn fnv(s: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

pub fn attach(games: &mut [Game]) {
    let Some(dir) = cache_dir() else { return };
    let roots = scanner::steam_roots();
    let mut icon_jobs: Vec<(PathBuf, PathBuf)> = Vec::new();

    // Pass 1: Steam covers + collect icon jobs
    for g in games.iter_mut() {
        match &g.target {
            LaunchTarget::SteamUri(_) => {
                if let Some(id) = &g.app_id {
                    let out = dir.join(format!("steam_{id}.png"));
                    if out.exists() || make_steam_thumb(&roots, id, &out) {
                        g.art = Art::Cover(out);
                    }
                }
            }
            LaunchTarget::Exe { path } => {
                let out = dir.join(format!("icon2_{:016x}.png", fnv(&path.to_string_lossy())));
                if !out.exists() {
                    icon_jobs.push((path.clone(), out));
                }
            }
        }
    }

    // Extract missing exe icons (one PowerShell run for all of them)
    extract_icons(&icon_jobs);

    // Pass 2: attach icons that now exist
    for g in games.iter_mut() {
        if let LaunchTarget::Exe { path } = &g.target {
            let out = dir.join(format!("icon2_{:016x}.png", fnv(&path.to_string_lossy())));
            if out.exists() {
                g.art = Art::Icon(out);
            }
        }
    }
}

fn find_in(lc: &Path, id: &str, name: &str) -> Option<PathBuf> {
    let flat = lc.join(format!("{id}_{name}"));
    if flat.exists() {
        return Some(flat);
    }
    let dir = lc.join(id);
    let direct = dir.join(name);
    if direct.exists() {
        return Some(direct);
    }
    for e in fs::read_dir(&dir).ok()?.flatten() {
        let p = e.path().join(name);
        if p.exists() {
            return Some(p);
        }
    }
    None
}

fn make_steam_thumb(roots: &[PathBuf], id: &str, out: &Path) -> bool {
    for root in roots {
        let lc = root.join("appcache").join("librarycache");
        let src = find_in(&lc, id, "library_600x900.jpg").or_else(|| find_in(&lc, id, "header.jpg"));
        if let Some(src) = src {
            if let Ok(img) = image::open(&src) {
                let t = img.resize_to_fill(W, H, FilterType::Triangle);
                if t.save(out).is_ok() {
                    return true;
                }
            }
        }
    }
    false
}

const SCRIPT: &str = r##"Add-Type -AssemblyName System.Drawing
$jumbo = $true
try {
$code = @'
using System;
using System.Runtime.InteropServices;
public class KilonixJumbo {
  [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Auto)]
  public struct SHFILEINFO {
    public IntPtr hIcon; public int iIcon; public uint dwAttributes;
    [MarshalAs(UnmanagedType.ByValTStr, SizeConst=260)] public string szDisplayName;
    [MarshalAs(UnmanagedType.ByValTStr, SizeConst=80)] public string szTypeName;
  }
  [DllImport("shell32.dll", CharSet=CharSet.Auto)]
  public static extern IntPtr SHGetFileInfo(string path, uint attr, ref SHFILEINFO fi, uint cb, uint flags);
  [ComImport, Guid("46EB5926-582E-4017-9FDF-E8998DAA0950"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
  public interface IImageList {
    [PreserveSig] int Add(IntPtr a, IntPtr b, ref int c);
    [PreserveSig] int ReplaceIcon(int i, IntPtr h, ref int c);
    [PreserveSig] int SetOverlayImage(int a, int b);
    [PreserveSig] int Replace(int i, IntPtr a, IntPtr b);
    [PreserveSig] int AddMasked(IntPtr a, int c, ref int d);
    [PreserveSig] int Draw(IntPtr p);
    [PreserveSig] int Remove(int i);
    [PreserveSig] int GetIcon(int i, int flags, ref IntPtr h);
  }
  [DllImport("shell32.dll", EntryPoint="#727")]
  public static extern int SHGetImageList(int iImageList, ref Guid riid, out IImageList ppv);
  [DllImport("user32.dll")] public static extern bool DestroyIcon(IntPtr h);
  public static IntPtr Get(string path) {
    SHFILEINFO fi = new SHFILEINFO();
    SHGetFileInfo(path, 0, ref fi, (uint)Marshal.SizeOf(fi), 0x4000);
    Guid g = new Guid("46EB5926-582E-4017-9FDF-E8998DAA0950");
    IImageList il;
    if (SHGetImageList(4, ref g, out il) != 0) return IntPtr.Zero;
    IntPtr h = IntPtr.Zero;
    il.GetIcon(fi.iIcon, 1, ref h);
    return h;
  }
}
'@
Add-Type -TypeDefinition $code -ReferencedAssemblies System.Drawing
} catch { $jumbo = $false }
$items = Get-Content -Raw -Encoding UTF8 -LiteralPath '__LIST__' | ConvertFrom-Json
foreach ($p in @($items)) {
  $done = $false
  if ($jumbo) {
    try {
      $h = [KilonixJumbo]::Get($p.exe)
      if ($h -ne [IntPtr]::Zero) {
        $ico = [System.Drawing.Icon]::FromHandle($h)
        $bmp = $ico.ToBitmap()
        $bmp.Save($p.png, [System.Drawing.Imaging.ImageFormat]::Png)
        $bmp.Dispose(); $ico.Dispose()
        [void][KilonixJumbo]::DestroyIcon($h)
        $done = $true
      }
    } catch {}
  }
  if (-not $done) {
    try {
      $i = [System.Drawing.Icon]::ExtractAssociatedIcon($p.exe)
      $b = $i.ToBitmap()
      $b.Save($p.png, [System.Drawing.Imaging.ImageFormat]::Png)
      $b.Dispose(); $i.Dispose()
    } catch {}
  }
}
"##;

fn extract_icons(jobs: &[(PathBuf, PathBuf)]) {
    if jobs.is_empty() {
        return;
    }
    let tmp = std::env::temp_dir();
    let list = tmp.join("kilonix_icons.json");
    let ps = tmp.join("kilonix_icons.ps1");
    let items: Vec<_> = jobs
        .iter()
        .map(|(e, p)| {
            serde_json::json!({ "exe": e.to_string_lossy(), "png": p.to_string_lossy() })
        })
        .collect();
    let Ok(json) = serde_json::to_string(&items) else { return };
    if fs::write(&list, json).is_err() {
        return;
    }
    let list_str = list.to_string_lossy().replace('\'', "''");
    let script = SCRIPT.replace("__LIST__", &list_str).replace('\n', "\r\n");
    if fs::write(&ps, script).is_err() {
        return;
    }
    let mut cmd = Command::new("powershell");
    cmd.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"]).arg(&ps);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let _ = cmd.status();

    // Shrink big icons to 128x128 to keep RAM low
    for (_, out) in jobs {
        if let Ok(img) = image::open(out) {
            if img.width() > 128 {
                let _ = img.resize(128, 128, FilterType::Lanczos3).save(out);
            }
        }
    }
}
