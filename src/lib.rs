//! erqol: Elden Ring offline QoL mod, loaded by Mod Engine 2 as an external DLL.
mod autoload;
mod backup;
mod config;
mod cursor;
mod dev;
mod features;
mod fmg;
mod hotkeys;
mod items;
mod cheats;
mod equip;
mod maptiles;
mod talk;
mod menu;
mod nav;
mod overlay;
mod quests;
mod status;
mod ui;
mod world;
pub mod log;
mod patch;
mod version;
mod vpad;

use std::{
    path::PathBuf,
    sync::{OnceLock, atomic::Ordering},
    time::Duration,
};

use config::Config;
use eldenring::{cs::{CSTaskGroupIndex, CSTaskImp}, fd4::FD4TaskData};
use fromsoftware_shared::SharedTaskImpExt;
use windows::Win32::{Foundation::HMODULE, System::LibraryLoader::GetModuleFileNameW};

static CONFIG: OnceLock<std::sync::RwLock<Config>> = OnceLock::new();
/// Current settings (the mod manager can change them while the game runs).
pub fn cfg() -> Config { CONFIG.get().map(|c| c.read().unwrap().clone()).unwrap_or_default() }
/// Replace the settings, save erqol.toml and apply what can change live.
pub fn set_cfg(c: Config) {
    if let Some(d) = DIR.get() { c.save(d); }
    set_cfg_temp(c);
}
/// Apply settings for this run only, not saved (the dev harness: tests must not change the player's config).
pub fn set_cfg_temp(c: Config) {
    if let Some(l) = CONFIG.get() { *l.write().unwrap() = c.clone(); }
    features::sync(&c);
}
/// Folder holding erqol.dll (config, logs, saved journal).
pub static DIR: OnceLock<PathBuf> = OnceLock::new();
static HMODULE_RAW: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

fn dll_dir(hmodule: HMODULE) -> PathBuf {
    let mut buf = [0u16; 1024];
    let n = unsafe { GetModuleFileNameW(Some(hmodule), &mut buf) } as usize;
    PathBuf::from(String::from_utf16_lossy(&buf[..n])).parent().map(|p| p.to_path_buf()).unwrap_or_default()
}

/// Runs `f` and swallows panics so a mod bug can never unwind into game code.
fn guarded(name: &str, f: impl FnOnce()) {
    if std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).is_err() {
        log!("[{name}] panicked; skipped this frame");
    }
}

/// Tell the player once per game version that erqol is running in reduced mode. A message box from
/// our own thread: hooking the renderer outside the normal start-up path can deadlock the game.
fn notice_unsupported(dir: &std::path::Path, why: &str) {
    let marker = dir.join("erqol_unsupported_seen.txt");
    if std::fs::read_to_string(&marker).is_ok_and(|s| s == why) { return; }
    let _ = std::fs::write(&marker, why);
    let text = format!("erqol: {why}.\n\nThe game will run normally. Logos, FPS, ultrawide, camera, rune and respawn tweaks still work; the mod manager, map, tracker and enemy bars are off until erqol is updated for this game version.\0");
    std::thread::spawn(move || {
        use windows::Win32::UI::WindowsAndMessaging::{MB_ICONINFORMATION, MB_OK, MB_SETFOREGROUND, MessageBoxW};
        let t: Vec<u16> = text.encode_utf16().collect();
        unsafe { MessageBoxW(None, windows::core::PCWSTR(t.as_ptr()), windows::core::w!("erqol"), MB_OK | MB_ICONINFORMATION | MB_SETFOREGROUND) };
    });
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn DllMain(hmodule: HMODULE, reason: u32, _: *mut ()) -> bool {
    if reason != 1 {
        return true;
    }
    HMODULE_RAW.store(hmodule.0 as usize, Ordering::Relaxed);
    let dir = dll_dir(hmodule);
    log::init(&dir);
    let _ = DIR.set(dir.clone());
    log!("erqol {} loading from {}", env!("CARGO_PKG_VERSION"), dir.display());
    let cfg = Config::load(&dir);
    let _ = CONFIG.set(std::sync::RwLock::new(cfg.clone()));
    backup::run(&dir, cfg.save_backups);
    // Code patches go in now, before the game reads the patched values. They check the bytes they
    // change, so they are safe on any game version.
    features::init_patches();
    features::sync(&cfg);
    if let Err(e) = version::check() {
        log!("[init] {e}: only the code patches are active until erqol is updated for this game version");
        notice_unsupported(&dir, e);
        return true;
    }
    menu::init_pause();
    cursor::install();
    dev::init(&dir);
    autoload::init();

    std::thread::spawn(|| {
        let Ok(tasks) = CSTaskImp::wait_for_instance(Duration::from_secs(120)) else {
            log!("[init] game task system never appeared; runtime features disabled");
            return;
        };
        log!("[init] task system ready");
        tasks.run_recurring(
            |_: &FD4TaskData| {
                guarded("frame", || {
                    let cfg = crate::cfg();
                    features::apply_params(cfg.no_fall_damage);
                    features::apply_tweaks(cfg.fov_scale, cfg.stack_multiplier);
                    hotkeys::tick(&cfg);
                    menu::tick();
                    talk::tick();
                    autoload::tick();
                    if cfg.no_fall_damage { features::fall_tick(cfg.fall_pit_depth); }
                    cursor::release();
                    dev::tick();
                    equip::tick();
                    cheats::tick(&cfg);
                })
            },
            CSTaskGroupIndex::FrameBegin,
        );
        tasks.run_recurring(|_: &FD4TaskData| guarded("input", dev::inject), CSTaskGroupIndex::GameFlowStep);
        // World/quest/inventory model for the journal, tracker and minimap (twice a second).
        static WORLD_TICK: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        tasks.run_recurring(
            |_: &FD4TaskData| {
                if WORLD_TICK.fetch_add(1, Ordering::Relaxed) % 30 == 0 || world::FORCE.swap(false, Ordering::Relaxed) { guarded("world", world::refresh); }
            },
            CSTaskGroupIndex::FrameBegin,
        );

        // Camera + enemies, collected after the camera has updated so projections match this frame.
        tasks.run_recurring(
            |_: &FD4TaskData| guarded("status", || {
                let c = crate::cfg();
                status::collect(c.overlay_range, c.overlay_show_all)
            }),
            CSTaskGroupIndex::DrawParamUpdate,
        );
        let hmodule = HMODULE_RAW.load(Ordering::Relaxed);
        let r = hudhook::Hudhook::builder()
            .with::<hudhook::hooks::dx12::ImguiDx12Hooks>(overlay::Overlay::new())
            .with_hmodule(hudhook::windows::Win32::Foundation::HINSTANCE(hmodule as *mut _))
            .build()
            .apply();
        log!("[overlay] DX12 hooks: {r:?}");
    });
    true
}
