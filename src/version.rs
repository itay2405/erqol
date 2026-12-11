//! Game-version gate. fromsoftware-rs knows struct layouts and static addresses only for the game
//! versions it was built for and panics on any other. After a game update, everything that reads
//! game structures stays off; only the byte patches (which verify the code they change) still run.
use std::sync::OnceLock;

use fromsoftware_shared::game_version::GameVersion;
use pelite::pe64::PeView;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;

/// Must match fromsoftware-rs's `rva.rs` for the pinned revision (Cargo.toml).
struct Supported;

impl GameVersion for Supported {
    const NAME: &'static str = "elden ring";
    fn from_lang_version(lang_id: u16, version: &str) -> Option<Self> {
        use fromsoftware_shared::game_version::{LANG_ID_EN, LANG_ID_JP};
        matches!((lang_id, version), (LANG_ID_EN, "2.7.2.0") | (LANG_ID_JP, "2.7.2.1")).then_some(Supported)
    }
}

/// Ok(()) if the running game is supported, Err(reason) otherwise. Computed once.
pub fn check() -> &'static Result<(), String> {
    static R: OnceLock<Result<(), String>> = OnceLock::new();
    R.get_or_init(|| {
        let detect = std::panic::catch_unwind(|| {
            let base = unsafe { GetModuleHandleW(None) }.map_err(|e| e.to_string())?;
            let pe = unsafe { PeView::module(base.0 as *const u8) };
            Supported::detect(&pe).map(|_| ()).map_err(|e| e.to_string())
        });
        detect.unwrap_or_else(|_| Err("could not read the game's version info".into()))
    })
}

