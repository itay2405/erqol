//! Cheats, for offline play. Located the way the Hexinton all-in-one cheat table does it:
//!   - ChrDbg flags: a static byte array the game checks (no death, one-hit kills, no stamina/FP/item/arrow use, ...).
//!   - ItemGib: the game's own add-item function, called with a one-item list {count, [id, qty, 0, ash of war]}.
//!   - Runes: PlayerGameData.rune_count.
//!   - Param edits (free shops, no stat requirements), undone when turned off.
//! Everything runs on the game's frame task. If a pattern is not found, that cheat stays off (logged).
use std::sync::{Arc, Mutex, OnceLock};

use eldenring::cs::{EquipParamAccessory, EquipParamGem, EquipParamGoods, EquipParamProtector, EquipParamWeapon, GameDataMan, ItemCategory as C, Magic, ShopLineupParam, SoloParamRepository};
use fromsoftware_shared::FromStatic;

use crate::config::Config;

/// ChrDbg flag offsets, in the order of `flags()`.
const FLAG_OFFS: [usize; 9] = [0x0, 0x2, 0x4, 0x5, 0x3, 0x6, 0x8, 0x9, 0xF];

fn flags(c: &Config) -> [bool; 9] {
    [c.cheat_no_death, c.cheat_one_hit, c.cheat_stamina, c.cheat_fp, c.cheat_items, c.cheat_arrows, c.cheat_hidden, c.cheat_hidden, c.cheat_freeze]
}

/// Number of cheats on (for the sidebar badge).
pub fn active(c: &Config) -> usize {
    [c.cheat_no_death, c.cheat_one_hit, c.cheat_stamina, c.cheat_fp, c.cheat_items, c.cheat_arrows, c.cheat_hidden, c.cheat_freeze, c.cheat_free_shops, c.cheat_no_reqs].iter().filter(|b| **b).count()
}

/// Address of `disp32` resolved from a RIP-relative instruction at `hit` (disp at `off`, instruction length `len`).
unsafe fn rip(hit: *mut u8, off: usize, len: usize) -> *mut u8 {
    unsafe { hit.add(len).offset(std::ptr::read_unaligned(hit.add(off) as *const i32) as isize) }
}

fn dbg_flags() -> Option<*mut u8> {
    static P: OnceLock<Option<usize>> = OnceLock::new();
    P.get_or_init(|| {
        let h = crate::patch::scan("80 3d ?? ?? ?? ?? 00 0f 85 ?? ?? ?? ?? 32 c0 48");
        let Some(&hit) = h.first() else { crate::log!("[cheats] ChrDbg flags not found; flag cheats off"); return None };
        let a = unsafe { rip(hit, 2, 7) } as usize;
        let all: std::collections::BTreeSet<usize> = h.iter().map(|x| unsafe { rip(*x, 2, 7) } as usize).collect();
        crate::log!("[cheats] ChrDbg flags at {a:#x} ({} matches, {} addresses)", h.len(), all.len());
        Some(a)
    }).map(|p| p as *mut u8)
}

type AddItemFn = unsafe extern "C" fn(*mut u8, *const u32, *mut u8, u64) -> u64;

/// (add-item function, address of the inventory pointer).
fn gib_fns() -> Option<(AddItemFn, *mut *mut u8)> {
    static P: OnceLock<Option<(usize, usize)>> = OnceLock::new();
    P.get_or_init(|| {
        let f = crate::patch::scan("40 55 56 57 41 54 41 55 41 56 41 57 48 8d ac 24 70 ff ff ff 48 81 ec 90 01 00 00 48 c7 45 c8 fe ff ff ff 48 89 9c 24 d8 01 00 00 48 8b 05");
        let a = crate::patch::scan("44 8b 61 1c 41 8b fc c1 ef 07 40 80 e7 01 41 c1 ec 08 41 80 e4 01 48 8b 0d");
        if f.len() != 1 || a.is_empty() { crate::log!("[cheats] add-item function not found ({} / {}); item cheats off", f.len(), a.len()); return None; }
        crate::log!("[cheats] add-item at {:#x} ({} inventory matches)", f[0] as usize, a.len());
        // `mov rcx, [rip+disp]` at +0x16: the pointer the cheat table passes as the first argument.
        Some((f[0] as usize, unsafe { rip(a[0].add(0x16), 3, 7) } as usize))
    }).map(|(f, a)| (unsafe { std::mem::transmute::<usize, AddItemFn>(f) }, a as *mut *mut u8))
}

/// The flag bytes as the game holds them (dev harness check).
pub fn flag_bytes() -> Vec<u8> { dbg_flags().map(|p| FLAG_OFFS.iter().map(|o| unsafe { *p.add(*o) }).collect()).unwrap_or_default() }
pub fn gib_available() -> bool { gib_fns().is_some() }
pub fn flags_available() -> bool { dbg_flags().is_some() }

/// (item id with category bits, quantity, ash of war gem id or -1).
static QUEUE: Mutex<Vec<(u32, u32, i32)>> = Mutex::new(Vec::new());
pub static LAST: Mutex<Option<(String, std::time::Instant)>> = Mutex::new(None);
static RUNES: Mutex<i64> = Mutex::new(0);

pub fn give(id: u32, qty: u32, ash: i32) { QUEUE.lock().unwrap().push((id, qty, ash)); }
pub fn give_many(ids: impl IntoIterator<Item = (u32, u32)>) { QUEUE.lock().unwrap().extend(ids.into_iter().map(|(i, q)| (i, q, -1))); }
pub fn pending() -> usize { QUEUE.lock().unwrap().len() }
pub fn add_runes(n: i64) { *RUNES.lock().unwrap() += n; }
/// Shadow of the Erdtree blessings to set next frame: (Scadutree 0-20, Revered Spirit Ash 0-10).
static BLESS: Mutex<Option<(u8, u8)>> = Mutex::new(None);
pub fn set_blessings(scadu: u8, ash: u8) { *BLESS.lock().unwrap() = Some((scadu.min(20), ash.min(10))); }
/// Current blessing levels, read from the save.
pub fn blessings() -> Option<(u8, u8)> {
    if cfg!(test) { return Some((0, 0)); } // offscreen shots: no game to read
    let g = unsafe { GameDataMan::instance() }.ok()?;
    Some((g.main_player_game_data.scadutree_blessing, g.main_player_game_data.reversed_spirit_ash))
}
fn say(m: String) { *LAST.lock().unwrap() = Some((m, std::time::Instant::now())); }

pub fn tick(c: &Config) {
    static APPLIED: Mutex<Option<[bool; 9]>> = Mutex::new(None);
    let want = flags(c);
    let mut applied = APPLIED.lock().unwrap();
    // Write only on change, so another tool's flags aren't clobbered every frame.
    if *applied != Some(want) && (applied.is_some() || want.iter().any(|b| *b)) {
        if let Some(p) = dbg_flags() {
            for (o, on) in FLAG_OFFS.iter().zip(want) { unsafe { *p.add(*o) = on as u8 } }
        }
        *applied = Some(want);
    }
    drop(applied);
    params(c.cheat_free_shops, c.cheat_no_reqs);

    if let Some((sc, ash)) = BLESS.lock().unwrap().take() {
        if let Ok(g) = unsafe { GameDataMan::instance_mut() } {
            let pgd = &mut *g.main_player_game_data;
            (pgd.scadutree_blessing, pgd.reversed_spirit_ash) = (sc, ash);
            say(format!("Blessings: Scadutree {sc}, Revered Spirit Ash {ash}"));
        }
    }
    let n = std::mem::take(&mut *RUNES.lock().unwrap());
    if n != 0 {
        if let Ok(g) = unsafe { GameDataMan::instance_mut() } {
            let pgd = &mut *g.main_player_game_data;
            pgd.rune_count = (pgd.rune_count as i64 + n).clamp(0, 999_999_999) as u32;
            say(format!("Runes: {}", pgd.rune_count));
        }
    }

    // A few items per frame, like the cheat table's GigaGib (which waits 10 ms between them).
    let batch: Vec<_> = { let mut q = QUEUE.lock().unwrap(); let k = q.len().min(8); q.drain(..k).collect() };
    if batch.is_empty() { return; }
    let Some((f, inv)) = gib_fns() else { QUEUE.lock().unwrap().clear(); say("Can't add items on this game version".into()); return };
    let man = unsafe { *inv };
    if (man as usize) < 0x10000 { QUEUE.lock().unwrap().clear(); say("Load a character first".into()); return; }
    for (id, qty, ash) in batch {
        let list: [u32; 5] = [1, id, qty.max(1), 0, ash as u32];
        let mut scratch = [0u8; 0x100];
        unsafe { f(man, list.as_ptr(), scratch.as_mut_ptr(), 0) };
    }
    let left = pending();
    say(if left > 0 { format!("Adding items... {left} to go") } else { "Added to your inventory".into() });
}

/// Free shops (every lineup price 0) and no stat requirements (weapons and spells), with the original
/// values kept to put back.
fn params(free: bool, noreq: bool) {
    static ORIG: Mutex<Option<(Vec<i32>, Vec<[u8; 5]>, Vec<[u8; 3]>)>> = Mutex::new(None);
    static APPLIED: Mutex<(bool, bool)> = Mutex::new((false, false));
    let mut applied = APPLIED.lock().unwrap();
    if *applied == (free, noreq) { return; }
    let Ok(repo) = (unsafe { SoloParamRepository::instance_mut() }) else { return };
    let mut orig = ORIG.lock().unwrap();
    if orig.is_none() {
        let shop: Vec<i32> = repo.rows::<ShopLineupParam>().map(|(_, r)| r.value()).collect();
        if shop.is_empty() { return; }
        let wep = repo.rows::<EquipParamWeapon>().map(|(_, r)| [r.proper_strength(), r.proper_agility(), r.proper_magic(), r.proper_faith(), r.proper_luck()]).collect();
        let mag = repo.rows::<Magic>().map(|(_, r)| [r.requirement_intellect(), r.requirement_faith(), r.requirement_luck()]).collect();
        *orig = Some((shop, wep, mag));
    }
    let (shop, wep, mag) = orig.as_ref().unwrap();
    for ((_, r), v) in repo.rows_mut::<ShopLineupParam>().zip(shop) { r.set_value(if free { 0 } else { *v }); }
    for ((_, r), v) in repo.rows_mut::<EquipParamWeapon>().zip(wep) {
        let v = if noreq { [0; 5] } else { *v };
        r.set_proper_strength(v[0]); r.set_proper_agility(v[1]); r.set_proper_magic(v[2]); r.set_proper_faith(v[3]); r.set_proper_luck(v[4]);
    }
    for ((_, r), v) in repo.rows_mut::<Magic>().zip(mag) {
        let v = if noreq { [0; 3] } else { *v };
        r.set_requirement_intellect(v[0]); r.set_requirement_faith(v[1]); r.set_requirement_luck(v[2]);
    }
    crate::log!("[cheats] free shops={free} no requirements={noreq}");
    *applied = (free, noreq);
}

/// One item that can be given.
pub struct Entry {
    pub name: String,
    /// Item id with the category in the top bits (weapon 0, armor 1, talisman 2, goods 4, ash of war 8).
    pub id: u32,
    pub group: Group,
    pub kind: &'static str,
    pub dlc: bool,
    /// Highest upgrade level (weapons): 25, 10 (somber) or 0.
    pub max_level: u8,
    /// Infusions that exist for this weapon (index into INFUSIONS).
    pub infusions: Vec<u8>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Group { Weapons, Armor, Talismans, Spells, Ashes, Spirits, Consumables, Materials, Upgrades, Key }
pub const GROUPS: [(Group, &str); 10] = [(Group::Weapons, "Weapons"), (Group::Armor, "Armor"), (Group::Talismans, "Talismans"), (Group::Spells, "Spells"),
    (Group::Ashes, "Ashes of War"), (Group::Spirits, "Spirit Ashes"), (Group::Consumables, "Consumables"), (Group::Materials, "Crafting materials"),
    (Group::Upgrades, "Upgrade materials"), (Group::Key, "Key items")];
/// Weapon infusions in id order (the id offset is 100 times the index).
pub const INFUSIONS: [&str; 13] = ["Standard", "Heavy", "Keen", "Quality", "Fire", "Flame Art", "Lightning", "Sacred", "Magic", "Cold", "Poison", "Blood", "Occult"];

/// Every named item the game has, built once from its params and text.
pub fn catalog() -> Option<Arc<Vec<Entry>>> {
    static CAT: OnceLock<Arc<Vec<Entry>>> = OnceLock::new();
    if let Some(c) = CAT.get() { return Some(c.clone()); }
    let repo = unsafe { SoloParamRepository::instance() }.ok()?;
    let mut v: Vec<Entry> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let named = |n: Option<String>| n.filter(|n| !n.is_empty() && !n.starts_with('[') && !n.contains("%null%") && !n.eq_ignore_ascii_case("unarmed"));
    let mut push = |v: &mut Vec<Entry>, cat: C, param: u32, group: Group, max_level: u8, infusions: Vec<u8>| {
        let Some(name) = named(crate::fmg::item_name(cat, param)) else { return };
        if !seen.insert((cat as u32, name.clone())) { return; } // same name twice (flask levels, variants): keep the first
        let id = ((cat as u32) << 28) | param;
        let info = crate::items::info(id, cat, param);
        v.push(Entry { name, id, group, kind: info.as_ref().map_or("", |i| i.kind), dlc: info.as_ref().is_some_and(|i| i.dlc), max_level, infusions });
    };
    for (id, r) in repo.rows::<EquipParamWeapon>() {
        if id % 10000 != 0 { continue; }
        let max = if r.origin_equip_wep25() > 0 { 25 } else if r.origin_equip_wep10() > 0 { 10 } else { 0 };
        let inf = if r.gem_mount_type() == 2 { (0..13u8).filter(|k| *k == 0 || repo.get::<EquipParamWeapon>(id + 100 * *k as u32).is_some()).collect() } else { vec![0] };
        push(&mut v, C::Weapon, id, Group::Weapons, max, inf);
    }
    for (id, _) in repo.rows::<EquipParamProtector>() { push(&mut v, C::Protector, id, Group::Armor, 0, vec![]); }
    for (id, _) in repo.rows::<EquipParamAccessory>() { push(&mut v, C::Accessory, id, Group::Talismans, 0, vec![]); }
    for (id, _) in repo.rows::<EquipParamGem>() { push(&mut v, C::Gem, id, Group::Ashes, 0, vec![]); }
    for (id, r) in repo.rows::<EquipParamGoods>() {
        let g = match r.goods_type() {
            5 | 16 | 17 | 18 => Group::Spells,
            7 | 8 => Group::Spirits,
            2 => Group::Materials,
            14 => Group::Upgrades,
            0 | 9 | 10 | 11 => Group::Consumables,
            _ => Group::Key, // key items, remembrances, great runes, notes
        };
        let Some(name) = crate::fmg::item_name(C::Goods, id) else { continue };
        // Spirit ashes have one goods row per upgrade level (" +1".." +10"): list the base, upgrade with the slider.
        // Flasks are left out: an extra flask duplicates your charges and breaks the flask split.
        if leveled(&name) || name.starts_with("Flask of") { continue; }
        let max = if g == Group::Spirits && crate::fmg::item_name(C::Goods, id + 10).is_some_and(|n| n.ends_with("+10")) { 10 } else { 0 };
        push(&mut v, C::Goods, id, g, max, vec![]);
    }
    v.sort_by(|a, b| a.name.cmp(&b.name));
    let a = Arc::new(v);
    let _ = CAT.set(a.clone());
    Some(a)
}

/// "Name +7": an upgrade-level copy of another item.
fn leveled(name: &str) -> bool {
    name.rsplit_once(" +").is_some_and(|(_, n)| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

#[cfg(test)]
mod tests {
    #[test]
    fn leveled_names() {
        assert!(super::leveled("Black Knife Tiche +10") && super::leveled("Fanged Imp Ashes +1"));
        assert!(!super::leveled("Fanged Imp Ashes") && !super::leveled("Smithing Stone [1]"));
    }
    #[test]
    fn flag_offsets_unique() {
        let mut o = super::FLAG_OFFS.to_vec();
        o.sort();
        o.dedup();
        // hidden + silent share one toggle, so offsets are unique but toggles repeat.
        assert_eq!(o.len(), super::FLAG_OFFS.len());
    }
}
