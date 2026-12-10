//! Game-thread actions requested by the overlay UI: open game menus through a private ESD talk
//! script (Rebirth, storage, level up), pause via the frame flipper, and input blocking while the
//! mod window is open.
use std::sync::{Mutex, atomic::{AtomicBool, Ordering}};

use eldenring::{
    cs::{BlockId, FieldInsHandle, FieldInsSelector, TalkScript, WorldChrMan},
};
use fromsoftware_shared::FromStatic;

// ESD talk commands (Smithbox ER esd catalogue).
const OPEN_SOUL: i32 = 31; // level up
const OPEN_REPOSITORY: i32 = 30; // storage chest
const REALLOCATE_ATTRIBUTES: i32 = 113; // Rennala's Rebirth

#[derive(Clone, Copy, Debug)]
pub enum Action { Respec, Storage, LevelUp }

static QUEUE: Mutex<Vec<Action>> = Mutex::new(Vec::new());
pub static PAUSED: AtomicBool = AtomicBool::new(false);
/// The mod window has keyboard/mouse focus: the game should ignore input.
pub static UI_CAPTURE: AtomicBool = AtomicBool::new(false);

pub fn request(a: Action) { QUEUE.lock().unwrap().push(a); }

struct Talk(TalkScript);
unsafe impl Send for Talk {}
static TALK: Mutex<Option<Talk>> = Mutex::new(None);

/// The world-update branch the game uses for its own pause (techiew PauseTheGame):
/// `je` (0f 84) runs the world, `jne` (0f 85) skips it. Setting CSFlipper speed to 0 hangs the game.
static PAUSE_SITE: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
static PAUSE_APPLIED: AtomicBool = AtomicBool::new(false);

pub fn init_pause() {
    match crate::patch::scan("0f 84 ? ? ? ? c6 ? ? ? ? ? 00 ? 8d ? ? ? ? ? ? 89 ? ? 89 ? ? ? 8b ? ? ? ? ? ? 85 ? 75").as_slice() {
        [one] => { let _ = PAUSE_SITE.set(*one as usize + 1); crate::log!("[pause] ready"); }
        h => crate::log!("[pause] pattern matched {} times; pause disabled", h.len()),
    }
}

fn apply_pause(on: bool) {
    let Some(&site) = PAUSE_SITE.get() else { return };
    if PAUSE_APPLIED.load(Ordering::Relaxed) == on { return; }
    let (from, to) = if on { (0x84u8, 0x85u8) } else { (0x85, 0x84) };
    match unsafe { crate::patch::write(site as *mut u8, &[from], &[to]) } {
        Ok(()) => PAUSE_APPLIED.store(on, Ordering::Relaxed),
        Err(e) => crate::log!("[pause] {e}"),
    }
}

/// FrameBegin: run queued actions and apply pause.
pub fn tick() {
    apply_pause(PAUSED.load(Ordering::Relaxed) || UI_CAPTURE.load(Ordering::Relaxed));
    let actions: Vec<Action> = std::mem::take(&mut *QUEUE.lock().unwrap());
    if actions.is_empty() { return; }
    let Ok(wcm) = (unsafe { WorldChrMan::instance() }) else { return };
    let Some(player) = wcm.main_player.as_ref() else { return };
    let mut g = TALK.lock().unwrap();
    let talk = g.get_or_insert_with(|| Talk(TalkScript::new(
        BlockId::none(), 1000, FieldInsHandle { block_id: BlockId::none(), selector: FieldInsSelector(0) },
    )));
    talk.0.npc_talk.base.field_ins_handle = player.chr_ins.field_ins_handle;
    for a in actions {
        let id = match a { Action::Respec => REALLOCATE_ATTRIBUTES, Action::Storage => OPEN_REPOSITORY, Action::LevelUp => OPEN_SOUL };
        // Opening a game menu resumes the game so the menu itself can run.
        PAUSED.store(false, Ordering::Relaxed);
        let r = talk.0.event(id);
        crate::log!("[menu] {a:?} -> {:?}", r.as_ref().map(|_| ()).map_err(|e| e.to_string()));
    }
}
