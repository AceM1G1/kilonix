# Kilonix

A lightweight game library and PC optimizer for Windows, written in Rust.

> **Beta.** This is an early test version. Please report anything odd. Use at your own risk.

## Download

Go to the [Releases page](https://github.com/AceM1G1/kilonix/releases) and download the latest version. Two options:

- **Installer (recommended):** `Kilonix-Setup-v<version>.exe`. Installs for your user only (no administrator rights needed), adds a Start Menu entry and an optional desktop shortcut, shows the terms before installing, and can be removed from Windows Settings > Apps.
- **Portable:** `Kilonix-v<version>.zip`. Unzip it anywhere and run `kilonix.exe`. Nothing is installed.

**Updating:** open the **About** tab, click **Check for updates**, then **Install Update & Restart**. It downloads the new version from this repository's releases, checks its SHA-256 checksum, replaces Kilonix and restarts it. Your settings are kept.

No account is needed. Requires Windows 10 or 11 (64-bit). Tested so far on Windows 11 only.

## What it does

- **Unified library:** finds your Steam and Epic games and any `.exe` you add, with cover art and icons, and launches them from one place.
- **Lightweight:** can close itself when a game starts so it uses no memory while you play (per-game setting). **Zen mode** shows only your games and stops all monitoring and background checks.
- **Steam "Run Main Client Only" (experimental):** starts Steam without its web interface, then launches the game.
- **PC Performance:** live CPU, RAM and GPU usage, disk space, PC specs, and a list of background apps by memory use. Put apps in Efficiency mode, ask them to close, force-close them, or restore them.
- **Per-game settings:** launch options, an optimizer profile applied when you press Play, and local save backups.
- **Cleanup:** finds duplicate redistributable installers, identical files in any folder or drive you choose (compared by SHA-256), and leftovers from removed programs. Items go to the Recycle Bin after you confirm, and the last removal can be restored in one click.
- **Updates:** manual update check, an optional daily check, and one-click **Install Update & Restart**.

## What Kilonix does and doesn't touch

- It sends **no files, personal data or telemetry** anywhere. Its only network use is GitHub: checking for a new version when you click **Check for updates** (or once a day at a time you choose, if you turn that on; **off by default**, and only while Kilonix is open), and downloading an update when you click **Install Update & Restart**. Like any web request, this lets GitHub see your IP address.
- Installing an update replaces Kilonix's own program file (`kilonix.exe`) and keeps a copy of the previous version in `%LOCALAPPDATA%\Kilonix\previous`.
- It **never edits, overwrites or moves your game files.**
- Save backups only **copy** files into Kilonix's own backup folder. Restoring is done by you, by copying files back.
- It **reads** the list of installed programs from the Windows registry and never writes to the registry.
- Cleanup **only shows** what it finds. Removing sends items to the **Recycle Bin**, and only after you confirm.
- Close, Force close and Efficiency mode act on apps **only when you click them**. Windows, security software, drivers and anti-cheat processes are protected and can't be selected.
- It uses PowerShell for some hardware readings and writes small temporary helper files to your Temp folder.

Your data is stored in `%APPDATA%\Kilonix` (settings) and `%LOCALAPPDATA%\Kilonix` (backups, image cache, previous version).

## Windows warnings you may see

Kilonix is not code-signed yet, so Windows SmartScreen may say "Windows protected your PC". Click **More info**, then **Run anyway**. Some antivirus programs may also flag it by mistake, because it can close processes, runs PowerShell, and can update itself.

You can check a download against the `.sha256.txt` file next to it on the release page:

```
certutil -hashfile Kilonix-Setup-v<version>.exe SHA256
```

A SHA-256 file shows that a download is complete and unchanged. It does not prove who published it, so only download Kilonix from this repository's Releases page. Signed updates are planned.

## Known limits

- CPU temperature and power draw can't be read without a hardware driver, so they show "n/a" unless [LibreHardwareMonitor](https://github.com/LibreHardwareMonitor/LibreHardwareMonitor) is running in the background.
- Live GPU temperature works on NVIDIA. On AMD and Intel you get load and VRAM through Windows counters (English Windows only); GPU temperature needs LibreHardwareMonitor.
- Steam is detected in its standard install folders. Epic games start from their own `.exe`, so titles that need the Epic launcher to sign in may not start.
- "Run Main Client Only" is experimental and depends on Steam's behavior.
- Tested on a small number of PCs.

## Build from source

1. Install Rust from [rustup.rs](https://rustup.rs) and the Visual Studio C++ Build Tools (with the Windows SDK).
2. Run `cargo run -p launcher` or `cargo build --release`.
3. The program is `target\release\kilonix.exe`.

## Reporting bugs and feedback

- Open an [issue](https://github.com/AceM1G1/kilonix/issues/new/choose) and include your Kilonix version (About tab), Windows version and GPU.
- Discord: https://discord.gg/EZMhgv5Bys
- **Founding Testers:** want to help test early builds? Join the Discord, or press **Join Founding Tester** in the app. Accounts and user IDs are coming in a later update; testers get a tier assigned when they launch.

## License

[MIT](LICENSE). Provided as is, without warranty. The MIT License covers the source code; it does not grant rights to the Kilonix name or logo.
