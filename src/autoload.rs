//! Auto-continue: from launch straight into your last save. Presses the confirm key (E, reported
//! through the game's own DirectInput keyboard reads) on "Press any button", the offline / network
//! notices and "Continue" until your character is in the world. Nothing leaves the game process.
//! Safety: only runs if a save exists (so it can't start a New Game); any key, mouse button or
//! real pad button from you cancels it at once; gives up after a few minutes.
use std::{sync::Mutex, time::{Duration, Instant}};

use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;

const DIK_E: u8 = 0x12;
const PERIOD: Duration = Duration::from_millis(1400);
const HOLD: Duration = Duration::from_millis(120);
const GIVE_UP: Duration = Duration::from_secs(240);

struct St { start: Instant, last: Option<Instant>, presses: u32 }
static ST: Mutex<Option<St>> = Mutex::new(None);

/// Every save folder (%APPDATA%\EldenRing\<steam id>) has a save file.
fn saves_exist() -> bool {
    let Some(root) = std::env::var_os("APPDATA").map(|a| std::path::PathBuf::from(a).join("EldenRing")) else { return false };
    let Ok(dirs) = std::fs::read_dir(root) else { return false };
    let dirs: Vec<_> = dirs.flatten().filter(|d| d.path().is_dir()).collect();
    // shortcut: with several Steam accounts we can't tell which one is playing, so all must have a save.
    !dirs.is_empty() && dirs.iter().all(|d| d.path().join("ER0000.sl2").exists() || d.path().join("ER0000.co2").exists())
}

pub fn init() {
    if !crate::cfg().auto_continue { return; }
    if !saves_exist() {
        crate::log!("[autoload] no save found; staying on the title screen");
        return;
    }
    crate::vpad::install(); // pass-through XInput hook: lets a real controller button cancel too
    *ST.lock().unwrap() = Some(St { start: Instant::now(), last: None, presses: 0 });
    crate::log!("[autoload] continuing into your last save (press any key to cancel)");
}

fn user_input() -> bool {
    // Real pad buttons (seen by the XInput hook) or any keyboard key / mouse button held right now.
    crate::vpad::user_pressed() || (1..=0xFE).any(|vk| unsafe { GetAsyncKeyState(vk) } as u16 & 0x8000 != 0)
}

fn in_world() -> bool {
    use fromsoftware_shared::FromStatic;
    unsafe { eldenring::cs::WorldChrMan::instance() }.is_ok_and(|w| w.main_player.is_some())
}

fn stop(why: &str) {
    *ST.lock().unwrap() = None;
    crate::cursor::dinput::INJECT_KEY.store(0, std::sync::atomic::Ordering::Relaxed);
    crate::log!("[autoload] {why}");
}

/// Call every frame (game thread).
pub fn tick() {
    let mut g = ST.lock().unwrap();
    let Some(st) = g.as_mut() else { return };
    let now = Instant::now();
    let (presses, elapsed) = (st.presses, now - st.start);
    let reason = if in_world() { Some(format!("in game after {presses} presses ({:.0} s)", elapsed.as_secs_f32())) }
        // The dev harness drives the game with real keys to bring it to the front; don't cancel on those.
        else if !crate::dev::enabled() && user_input() { Some("cancelled: you pressed something".into()) }
        else if elapsed > GIVE_UP { Some("gave up waiting for the game to load".into()) }
        else { None };
    if let Some(r) = reason { drop(g); stop(&r); return; }
    let held = st.last.is_some_and(|t| now - t < HOLD);
    if !held && st.last.is_none_or(|t| now - t >= PERIOD) {
        st.last = Some(now);
        st.presses += 1;
    }
    let down = st.last.is_some_and(|t| now - t < HOLD);
    crate::cursor::dinput::INJECT_KEY.store(if down { DIK_E } else { 0 }, std::sync::atomic::Ordering::Relaxed);
}
