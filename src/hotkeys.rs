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

/// Tab the window should jump to when it opens (0 none, else a tab id from ui.rs).
pub static OPEN_TAB: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
/// Key-binding capture: the key-bindings tab sets this, tick() fills CAPTURED with the next key.
pub static CAPTURING: AtomicBool = AtomicBool::new(false);
pub static CAPTURED: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);

pub const TAB_QUESTS: u8 = 1;
pub const TAB_MODS: u8 = 2;
pub const TAB_MAP: u8 = 3;
pub const TAB_NPCS: u8 = 4;
pub const TAB_ENDINGS: u8 = 5;
pub const TAB_KEYS: u8 = 6;
pub const TAB_TOOLS: u8 = 7;
pub const TAB_BOSSES: u8 = 8;
pub const TAB_GRACES: u8 = 9;
pub const TAB_ITEMS: u8 = 10;
pub const TAB_FLOW: u8 = 11;
pub const TAB_CHOICES: u8 = 12;
pub const TAB_PINS: u8 = 13;
pub const TAB_STORAGE: u8 = 14;
pub const TAB_BUILD: u8 = 15;
pub const TAB_COLLECT: u8 = 16;
pub const TAB_WHERE: u8 = 17;
pub const TAB_CHEATS: u8 = 18;
pub const TAB_GIB: u8 = 19;
pub const TAB_GIGA: u8 = 20;
pub const TAB_HOME: u8 = 21;
pub const TAB_EQUIP: u8 = 22;
pub const TAB_LOADOUTS: u8 = 23;
pub const TAB_OPTIMIZER: u8 = 24;
pub const TAB_CHEAT_WORLD: u8 = 25;
pub const TAB_CHEAT_DLC: u8 = 26;
pub const TAB_DISPLAY: u8 = 27;
pub const TAB_HUD: u8 = 28;
pub const TAB_INTERFACE: u8 = 29;
pub const TAB_SETUP: u8 = 30;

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
        s if s.len() == 1 && s.as_bytes()[0].is_ascii_alphanumeric() => s.as_bytes()[0] as i32,
        s => NAMED.iter().find(|(n, _)| n.eq_ignore_ascii_case(s)).map(|(_, v)| *v)
            .or_else(|| s.strip_prefix("VK_").and_then(|h| i32::from_str_radix(h, 16).ok()))
            .unwrap_or(0),
    }
}

const NAMED: &[(&str, i32)] = &[
    ("Home", 0x24), ("End", 0x23), ("Insert", 0x2D), ("Delete", 0x2E), ("Pause", 0x13), ("PageUp", 0x21), ("PageDown", 0x22),
    ("Tab", 0x09), ("CapsLock", 0x14), ("Backspace", 0x08), ("ScrollLock", 0x91), ("NumLock", 0x90),
    ("Num0", 0x60), ("Num1", 0x61), ("Num2", 0x62), ("Num3", 0x63), ("Num4", 0x64), ("Num5", 0x65), ("Num6", 0x66),
    ("Num7", 0x67), ("Num8", 0x68), ("Num9", 0x69), ("Num*", 0x6A), ("Num+", 0x6B), ("Num-", 0x6D), ("Num.", 0x6E), ("Num/", 0x6F),
    ("`", 0xC0), (";", 0xBA), ("=", 0xBB), (",", 0xBC), ("-", 0xBD), (".", 0xBE), ("/", 0xBF), ("[", 0xDB), ("\\", 0xDC), ("]", 0xDD), ("'", 0xDE),
    ("Mouse4", 0x05), ("Mouse5", 0x06),
];

/// Name for a virtual-key code, as written in erqol.toml ("F6", "K", "Num5", "VK_A6").
pub fn vk_name(k: i32) -> String {
    match k {
        0x70..=0x87 => format!("F{}", k - 0x6F),
        0x30..=0x39 | 0x41..=0x5A => ((k as u8) as char).to_string(),
        _ => NAMED.iter().find(|(_, v)| *v == k).map(|(n, _)| n.to_string()).unwrap_or_else(|| format!("VK_{k:02X}")),
    }
}

/// Keys that can't be bound: mouse buttons 1-3, Esc, Enter, Space, modifiers and Windows keys.
fn bindable(k: i32) -> bool { !matches!(k, 0x01..=0x04 | 0x0D | 0x10..=0x12 | 0x1B | 0x20 | 0x5B | 0x5C | 0xA0..=0xA5) }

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
    if CAPTURING.load(Ordering::Relaxed) {
        if let Some(k) = (0x05..0xFF).find(|&k| bindable(k) && pressed(k)) {
            CAPTURED.store(k, Ordering::Relaxed);
            CAPTURING.store(false, Ordering::Relaxed);
        } else if pressed(0x1B) {
            CAPTURED.store(-1, Ordering::Relaxed); // Esc cancels
            CAPTURING.store(false, Ordering::Relaxed);
        }
        return;
    }
    if pressed(vk(&cfg.manager_key)) {
        // No tab jump: the tab bar reopens on whatever tab was last used.
        set_journal(!journal_open());
    }
    if pressed(vk(&cfg.overlay_toggle_key)) { OVERLAY_ON.fetch_xor(true, Ordering::Relaxed); }
    if pressed(vk(&cfg.map_key)) {
        let open = !journal_open();
        if open { OPEN_TAB.store(TAB_MAP, Ordering::Relaxed); }
        set_journal(open);
    }
    if pressed(vk(&cfg.journal_key)) {
        let open = !journal_open();
        if open { OPEN_TAB.store(TAB_QUESTS, Ordering::Relaxed); }
        set_journal(open);
    }
    if pressed(vk(&cfg.storage_key)) {
        let open = !journal_open();
        if open { OPEN_TAB.store(TAB_STORAGE, Ordering::Relaxed); }
        set_journal(open);
    }
    if pressed(vk(&cfg.pause_key)) { crate::menu::PAUSED.fetch_xor(true, Ordering::Relaxed); }
    if pressed(vk(&cfg.minimap_key)) { MINIMAP_ON.fetch_xor(true, Ordering::Relaxed); }
    // Auto-run only in normal play: forward would move the cursor in menus.
    let autorun = &crate::cursor::dinput::AUTORUN;
    use fromsoftware_shared::FromStatic;
    let playing = !journal_open() && unsafe { eldenring::cs::CSFeManImp::instance() }.is_ok_and(|f| f.hud_state == eldenring::cs::CSFeManHudState::Default);
    if pressed(vk(&cfg.autorun_key)) && playing { autorun.fetch_xor(true, Ordering::Relaxed); }
    if !playing { autorun.store(false, Ordering::Relaxed); }
    if !journal_open() {
        let shift = unsafe { GetAsyncKeyState(0x10) } as u16 & 0x8000 != 0;
        let step = if shift { &RESIZE } else { &ZOOM };
        if pressed(0xBB) || pressed(0x6B) { step.fetch_add(1, Ordering::Relaxed); } // '=' / numpad +
        if pressed(0xBD) || pressed(0x6D) { step.fetch_sub(1, Ordering::Relaxed); } // '-' / numpad -
    }
}
