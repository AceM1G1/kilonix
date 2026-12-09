// Embeds the Kilonix icon and version info into kilonix.exe (Windows only).
// If the resource compiler (rc.exe, part of the Windows SDK) is missing, the build
// still succeeds; the program just won't have the icon.
fn main() {
    println!("cargo:rerun-if-changed=assets/kilonix.ico");
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").map(|t| t == "windows").unwrap_or(false) {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/kilonix.ico");
        res.set("ProductName", "Kilonix");
        res.set("FileDescription", "Kilonix");
        res.set("OriginalFilename", "kilonix.exe");
        if let Err(e) = res.compile() {
            println!("cargo:warning=could not embed the icon: {e}");
        }
    }
}
