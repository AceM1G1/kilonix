//! One-time, COPY-ONLY migration from the old working name ("KovexVault").
//! Old folders are left untouched; nothing is moved or deleted.
use std::{fs, io, path::Path};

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

pub fn run() {
    for base in [dirs::config_dir(), dirs::data_local_dir()].into_iter().flatten() {
        let old = base.join("KovexVault");
        let new = base.join("Kilonix");
        if old.is_dir() && !new.exists() {
            let _ = copy_dir(&old, &new);
        }
    }
}
