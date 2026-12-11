//! Dialogue memory: every NPC line (TalkParam id) shown on screen is remembered per character in
//! erqol_talk.toml, so quest steps can complete on "Varré told you to go to the Roundtable".
//! TalkParam ids group by speaker: the first 4 digits of an 8-digit id (Varré = 3010xxxx).
use std::{
    collections::{BTreeSet, HashMap},
    sync::Mutex,
};

use eldenring::cs::{CSMenuManImp, WorldChrMan};
use fromsoftware_shared::FromStatic;

struct Mem { chars: HashMap<String, BTreeSet<i32>>, last: i32 }
static MEM: Mutex<Option<Mem>> = Mutex::new(None);

fn path() -> std::path::PathBuf { crate::DIR.get().cloned().unwrap_or_default().join("erqol_talk.toml") }

fn load() -> Mem {
    let chars = std::fs::read_to_string(path()).ok().and_then(|s| toml::from_str(&s).ok()).unwrap_or_default();
    Mem { chars, last: 0 }
}

/// Game thread, every frame: remember the line on screen.
pub fn tick() {
    let Ok(m) = (unsafe { CSMenuManImp::instance() }) else { return };
    let Some(popup) = m.popup_menu else { return };
    let id = unsafe { popup.as_ref() }.current_talk_id;
    let mut g = MEM.lock().unwrap();
    let mem = g.get_or_insert_with(load);
    if id <= 0 || id == mem.last { return; }
    mem.last = id;
    let Ok(wcm) = (unsafe { WorldChrMan::instance() }) else { return };
    let Some(player) = wcm.main_player.as_ref() else { return };
    let pgd = unsafe { player.player_game_data.as_ref() };
    let name = String::from_utf16_lossy(&pgd.character_name).trim_end_matches('\0').to_string();
    if mem.chars.entry(name).or_default().insert(id) {
        crate::log!("[talk] heard {id}");
        if let Ok(s) = toml::to_string(&mem.chars) { let _ = std::fs::write(path(), s); }
    }
}

/// Has this character heard any line in `lo..=hi`?
pub fn heard(char_name: &str, lo: i32, hi: i32) -> bool {
    let mut g = MEM.lock().unwrap();
    let mem = g.get_or_insert_with(load);
    mem.chars.get(char_name).is_some_and(|s| s.range(lo..=hi).next().is_some())
}

/// Parse "30102600" or "30102600-30102799".
pub fn parse(spec: &str) -> Option<(i32, i32)> {
    match spec.split_once('-') {
        Some((a, b)) => Some((a.trim().parse().ok()?, b.trim().parse().ok()?)),
        None => { let v = spec.trim().parse().ok()?; Some((v, v)) }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn parses_ranges() {
        assert_eq!(super::parse("30102600"), Some((30102600, 30102600)));
        assert_eq!(super::parse("30102600-30102799"), Some((30102600, 30102799)));
        assert_eq!(super::parse("x"), None);
    }
}
