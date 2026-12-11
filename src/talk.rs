//! Dialogue memory: every NPC conversation you have is remembered per character in erqol_talk.toml.
//! The game reports the conversation's dialogue script (talk ESD) id, not the line on screen:
//! `CCCC V MMMM` = character (the TalkParam speaker prefix, Varre = 3010), variant, map
//! (6000 = open world, 1110 = Roundtable Hold, 1500 = Haligtree...; tools/mapx/talkesd.py lists them).
//! Quest condition `talk:<digits>` = you talked to a script whose id starts with those digits.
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

/// Has this character talked to a script whose id starts with `prefix` (digits)?
pub fn heard(char_name: &str, prefix: &str) -> bool {
    let mut g = MEM.lock().unwrap();
    let mem = g.get_or_insert_with(load);
    mem.chars.get(char_name).is_some_and(|s| s.iter().any(|id| matches(*id, prefix)))
}

fn matches(id: i32, prefix: &str) -> bool { id.to_string().starts_with(prefix) }

/// A valid condition value: 4 to 9 digits.
pub fn valid(prefix: &str) -> bool { (4..=9).contains(&prefix.len()) && prefix.bytes().all(|b| b.is_ascii_digit()) }

#[cfg(test)]
mod tests {
    #[test]
    fn prefixes() {
        assert!(super::matches(301006000, "3010"));
        assert!(super::matches(348001500, "348001500"));
        assert!(!super::matches(310016000, "31000"));
        assert!(super::valid("3010") && !super::valid("30x0") && !super::valid("301"));
    }
}
