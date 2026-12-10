//! Tiny append-only file logger (erqol.log next to the DLL). No deps, no per-frame use.
use std::{fs::File, io::Write, path::PathBuf, sync::Mutex};

static LOG: Mutex<Option<File>> = Mutex::new(None);

pub fn init(dir: &PathBuf) {
    if let Ok(f) = File::create(dir.join("erqol.log")) {
        *LOG.lock().unwrap() = Some(f);
    }
}

pub fn write(msg: &str) {
    if let Ok(mut g) = LOG.lock() {
        if let Some(f) = g.as_mut() {
            let _ = writeln!(f, "{msg}");
            let _ = f.flush();
        }
    }
}

#[macro_export]
macro_rules! log {
    ($($t:tt)*) => { $crate::log::write(&format!($($t)*)) };
}
