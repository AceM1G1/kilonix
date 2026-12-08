# Kilonix

A lightweight game library and PC optimizer for Windows, written in Rust.

> **Beta.** This is an early test version. Please report anything odd. Use at your own risk.

## Download

Go to the [Releases page](https://github.com/AceM1G1/kilonix/releases), download the latest `Kilonix-*.zip`, unzip it anywhere and run `kilonix.exe`. No installer, no account.

Requires Windows 10 or 11 (64-bit).

## What it does

- **Unified library:** finds your Steam and Epic games and any `.exe` you add. Launch from one place.
- **Update check:** a button (and an optional daily check) that tells you when a new version is out.
- **Lightweight:** can close itself when a game starts so it uses no memory while you play (per-game setting).
- **PC Performance:** live CPU, RAM and GPU usage, disk space, PC specs, and a list of background apps by memory use. Put apps in Efficiency mode, close them, or restore them.
- **Per-game settings:** launch options, an optimizer profile applied on Play, and local save backups.
- **Cleanup:** shows duplicate redistributable installers, duplicate files in any folder or drive you choose, and leftovers from removed programs. Items go to the Recycle Bin after you confirm, and can be restored in one click.

## What Kilonix does and doesn't touch

- It sends **no files, personal data or telemetry** anywhere. Its only network use is checking GitHub for a new version: when you click **Check for updates**, or once a day at a time you choose if you turn on automatic checks (**off by default**, and only while Kilonix is open). The request only reads the latest version number. Like any web request, it lets GitHub see your IP address.
- Links open in your browser only when you click them.
- It **never edits, overwrites or moves your game files.**
- Save backups only **copy** files into Kilonix's own backup folder. Restoring is done by you, by copying files back.
- It **reads** the list of installed programs from the Windows registry and never writes to the registry.
- Cleanup **only shows** what it finds. Removing sends items to the **Recycle Bin**, and only after you confirm.
- Close, Force close and Efficiency mode act on apps **only when you click them**. Windows, security software, drivers and anti-cheat processes are protected and can't be selected.
- It uses PowerShell for some hardware readings and writes small temporary helper files to your Temp folder.

Your data is stored in `%APPDATA%\Kilonix` (settings) and `%LOCALAPPDATA%\Kilonix` (backups, image cache).

## Windows warnings you may see

The app is not code-signed yet, so Windows SmartScreen may say "Windows protected your PC". Click **More info**, then **Run anyway**. Some antivirus programs may also flag it by mistake, because it can close processes and runs PowerShell. You can verify your download with the SHA-256 file on the release page:

```
certutil -hashfile Kilonix-<version>.zip SHA256
```

You can also read the code and build it yourself (below).

## Known limits

- CPU temperature and power draw can't be read without a hardware driver, so they show "n/a" unless [LibreHardwareMonitor](https://github.com/LibreHardwareMonitor/LibreHardwareMonitor) is running in the background.
- Live GPU temperature works on NVIDIA. On AMD and Intel you get load and VRAM through Windows counters (English Windows only). GPU temperature needs [LibreHardwareMonitor](https://github.com/LibreHardwareMonitor/LibreHardwareMonitor) running in the background.
- Tested on a small number of PCs.

## Build from source

1. Install Rust from [rustup.rs](https://rustup.rs) and the Visual Studio C++ Build Tools.
2. Run `cargo run -p launcher` or `cargo build --release`.
3. The program is `target\release\kilonix.exe`.

## Reporting bugs and feedback

- Open an [issue](https://github.com/AceM1G1/kilonix/issues/new/choose) and include your Kilonix version (About tab), Windows version and GPU.
- Discord: https://discord.gg/EZMhgv5Bys
- **Founding Testers:** want to help test early builds? Join the Discord (or press **Join Founding Tester** in the app). Accounts and user IDs are coming in a later update; testers get a tier assigned when they launch.

## License

[MIT](LICENSE). Provided as is, without warranty.
