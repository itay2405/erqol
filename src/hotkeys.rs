//! Hotkeys, read only while the game window is in the foreground (so typing elsewhere never triggers them).
use std::sync::atomic::{AtomicBool, Ordering};

use windows::Win32::UI::{Input::KeyboardAndMouse::GetAsyncKeyState, WindowsAndMessaging::GetWindowThreadProcessId};

static OVERLAY_ON: AtomicBool = AtomicBool::new(true);
static JOURNAL_ON: AtomicBool = AtomicBool::new(false);
static MINIMAP_ON: AtomicBool = AtomicBool::new(true);
/// Minimap zoom steps requested from the game thread, applied by the UI.
pub static ZOOM: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);
/// Minimap resize steps (Shift + '=' / '-').
pub static RESIZE: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);

pub fn overlay_visible() -> bool { OVERLAY_ON.load(Ordering::Relaxed) }
pub fn journal_open() -> bool { JOURNAL_ON.load(Ordering::Relaxed) }
pub fn minimap_visible() -> bool { MINIMAP_ON.load(Ordering::Relaxed) }
pub fn set_journal(on: bool) {
    JOURNAL_ON.store(on, Ordering::Relaxed);
    crate::menu::UI_CAPTURE.store(on, Ordering::Relaxed);
}

fn game_focused() -> bool {
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(crate::vpad::real_foreground(), Some(&mut pid)) };
    pid == std::process::id()
}

/// Virtual-key code from a name like "F8" or "Home".
pub fn vk(name: &str) -> i32 {
    let n = name.trim().to_ascii_uppercase();
    if let Some(f) = n.strip_prefix('F').and_then(|d| d.parse::<i32>().ok()) { return 0x6F + f; }
    match n.as_str() {
        "HOME" => 0x24, "END" => 0x23, "INSERT" => 0x2D, "DELETE" => 0x2E, "PAUSE" => 0x13,
        "PAGEUP" => 0x21, "PAGEDOWN" => 0x22,
        s if s.len() == 1 => s.as_bytes()[0] as i32,
        _ => 0,
    }
}

struct Edge { key: i32, down: bool }
static EDGES: std::sync::Mutex<Vec<Edge>> = std::sync::Mutex::new(Vec::new());

/// True once per physical press.
fn pressed(key: i32) -> bool {
    if key == 0 { return false; }
    let now = unsafe { GetAsyncKeyState(key) } as u16 & 0x8000 != 0;
    let mut e = EDGES.lock().unwrap();
    let slot = match e.iter_mut().position(|x| x.key == key) { Some(i) => i, None => { e.push(Edge { key, down: false }); e.len() - 1 } };
    let fire = now && !e[slot].down;
    e[slot].down = now;
    fire
}

pub fn tick(cfg: &crate::config::Config) {
    if !game_focused() { return; }
    if pressed(vk(&cfg.overlay_toggle_key)) { OVERLAY_ON.fetch_xor(true, Ordering::Relaxed); }
    if pressed(vk(&cfg.journal_key)) { set_journal(!journal_open()); }
    if pressed(vk(&cfg.pause_key)) { crate::menu::PAUSED.fetch_xor(true, Ordering::Relaxed); }
    if pressed(vk(&cfg.minimap_key)) { MINIMAP_ON.fetch_xor(true, Ordering::Relaxed); }
    if !journal_open() {
        let shift = unsafe { GetAsyncKeyState(0x10) } as u16 & 0x8000 != 0;
        let step = if shift { &RESIZE } else { &ZOOM };
        if pressed(0xBB) || pressed(0x6B) { step.fetch_add(1, Ordering::Relaxed); } // '=' / numpad +
        if pressed(0xBD) || pressed(0x6D) { step.fetch_sub(1, Ordering::Relaxed); } // '-' / numpad -
    }
}
