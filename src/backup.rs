//! Save backups: at every launch, before the game touches its save, copy each
//! %APPDATA%\EldenRing\<steam id>\ER0000.sl2 into erqol\save_backups\<steam id>\<date time>\ and keep
//! the newest `save_backups` copies. Pure file copies, independent of the game version.
use std::{fs, path::{Path, PathBuf}};

pub fn run(dir: &Path, keep: u32) {
    if keep == 0 { return; }
    let dir = dir.to_path_buf();
    std::thread::spawn(move || match backup_all(&dir, keep as usize) {
        Ok(n) => crate::log!("[backup] {n} save file(s) backed up"),
        Err(e) => crate::log!("[backup] failed: {e}"),
    });
}

fn backup_all(dir: &Path, keep: usize) -> std::io::Result<usize> {
    let Some(root) = std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("EldenRing")) else { return Ok(0) };
    let stamp = stamp();
    let mut n = 0;
    for account in fs::read_dir(&root)?.flatten().filter(|d| d.path().is_dir()) {
        let files: Vec<PathBuf> = ["ER0000.sl2", "ER0000.co2", "steam_autocloud.vdf"].iter().map(|f| account.path().join(f)).filter(|p| p.exists()).collect();
        if !files.iter().any(|f| f.extension().is_some_and(|e| e != "vdf")) { continue; }
        let base = dir.join("save_backups").join(account.file_name());
        let to = base.join(&stamp);
        fs::create_dir_all(&to)?;
        for f in &files { fs::copy(f, to.join(f.file_name().unwrap()))?; }
        n += 1;
        prune(&base, keep)?;
    }
    Ok(n)
}

/// Keep the newest `keep` backup folders (names sort by time).
fn prune(base: &Path, keep: usize) -> std::io::Result<()> {
    let mut v: Vec<PathBuf> = fs::read_dir(base)?.flatten().map(|d| d.path()).filter(|p| p.is_dir()).collect();
    v.sort();
    let extra = v.len().saturating_sub(keep);
    for old in &v[..extra] { fs::remove_dir_all(old)?; }
    Ok(())
}

/// Local time as "YYYY-MM-DD_HH-MM-SS".
fn stamp() -> String {
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    format!("{:04}-{:02}-{:02}_{:02}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
}

#[cfg(test)]
mod tests {
    #[test]
    fn prune_keeps_newest() {
        let base = std::env::temp_dir().join(format!("erqol_prune_{}", std::process::id()));
        for d in ["2026-01-01_00-00-00", "2026-01-02_00-00-00", "2026-01-03_00-00-00"] { std::fs::create_dir_all(base.join(d)).unwrap(); }
        super::prune(&base, 2).unwrap();
        let mut left: Vec<_> = std::fs::read_dir(&base).unwrap().flatten().map(|d| d.file_name().into_string().unwrap()).collect();
        left.sort();
        assert_eq!(left, ["2026-01-02_00-00-00", "2026-01-03_00-00-00"]);
        std::fs::remove_dir_all(base).unwrap();
    }
}
