//! Equipping from Magic Storage through the game's own equip functions (the ones its equipment menu
//! uses; located by byte pattern, as documented by The Grand Archives cheat table):
//!   gear(EquipGameData*, slot 0..21, &gaitem_handle, inventory_index, 1, 1, 0)  weapons, ammo, armor, talismans
//!   goods(EquipGameData*, slot 0..16, &gaitem_handle, inventory_index)         quick items, pouch, great rune
//! Requests are queued from the UI and run on the game's frame task. Before the first call the
//! inventory-index formula is checked against every index the game itself stores for what's equipped;
//! on any mismatch equipping stays off (logged) rather than risk the wrong item or slot.
use std::sync::{Mutex, OnceLock};

use eldenring::cs::{EquipGameData, EquipInventoryDataListEntry, PlayerGameData, WorldChrMan};
use fromsoftware_shared::FromStatic;

type GearFn = unsafe extern "C" fn(*mut EquipGameData, u32, *const u32, u32, bool, bool, bool) -> u64;
type GoodsFn = unsafe extern "C" fn(*mut EquipGameData, u32, *const u32, u32) -> u64;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Slot { Gear(u32), Goods(u32) }

/// Gear slot numbers (ChrAsm order).
pub const LEFT: [u32; 3] = [0, 2, 4];
pub const RIGHT: [u32; 3] = [1, 3, 5];
pub const ARROWS: [u32; 2] = [6, 8];
pub const BOLTS: [u32; 2] = [7, 9];
pub const HEAD: u32 = 12;
pub const CHEST: u32 = 13;
pub const ARMS: u32 = 14;
pub const LEGS: u32 = 15;
pub const TALISMANS: [u32; 4] = [17, 18, 19, 20];
/// Goods slot numbers.
pub const QUICK: [u32; 10] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9];
pub const POUCH: [u32; 6] = [10, 11, 12, 13, 14, 15];
pub const GREAT_RUNE: u32 = 16;

/// Slot names, as shown in the UI and stored on equipped items.
pub fn label(s: Slot) -> &'static str {
    const GEAR: [&str; 22] = ["Left hand 1", "Right hand 1", "Left hand 2", "Right hand 2", "Left hand 3", "Right hand 3", "Arrows 1", "Bolts 1", "Arrows 2", "Bolts 2", "", "",
        "Head", "Chest", "Arms", "Legs", "", "Talisman 1", "Talisman 2", "Talisman 3", "Talisman 4", ""];
    const GOODS: [&str; 17] = ["Quick item 1", "Quick item 2", "Quick item 3", "Quick item 4", "Quick item 5", "Quick item 6", "Quick item 7", "Quick item 8", "Quick item 9", "Quick item 10",
        "Pouch 1", "Pouch 2", "Pouch 3", "Pouch 4", "Pouch 5", "Pouch 6", "Great Rune"];
    match s { Slot::Gear(n) => GEAR.get(n as usize), Slot::Goods(n) => GOODS.get(n as usize) }.copied().unwrap_or("")
}
pub fn slot_of(name: &str) -> Option<Slot> {
    if name.is_empty() { return None; }
    (0..22).map(Slot::Gear).chain((0..17).map(Slot::Goods)).find(|s| label(*s) == name)
}

/// (handle, slot name) for everything equipped, read from the game's own per-slot handles.
pub fn equipped(egd: &EquipGameData) -> Vec<(u32, &'static str)> {
    let h = |x: &eldenring::cs::GaitemHandle| unsafe { std::mem::transmute_copy::<_, u32>(x) };
    let mut v: Vec<(u32, &'static str)> = egd.chr_asm.gaitem_handles.iter().enumerate().map(|(i, x)| (h(x), label(Slot::Gear(i as u32)))).collect();
    let goods = egd.equip_item_data.quick_slots.iter().chain(egd.equip_item_data.pouch_slots.iter()).chain(std::iter::once(&egd.equip_item_data.great_rune));
    v.extend(goods.enumerate().map(|(i, x)| (h(&x.gaitem_handle), label(Slot::Goods(i as u32)))));
    v.retain(|(x, l)| !l.is_empty() && *x != 0 && *x != u32::MAX);
    v
}

/// What to do: put the item with this gaitem handle in the slot, or empty the slot (None).
struct Req { slot: Slot, handle: Option<u32> }

static QUEUE: Mutex<Vec<Req>> = Mutex::new(Vec::new());
static FNS: OnceLock<Option<(GearFn, GoodsFn)>> = OnceLock::new();
/// Result of the index self-check: None = not run yet.
static VERIFIED: Mutex<Option<bool>> = Mutex::new(None);
/// Last outcome for the UI.
pub static LAST: Mutex<Option<(String, bool, std::time::Instant)>> = Mutex::new(None);
fn say(msg: &str, ok: bool) { *LAST.lock().unwrap() = Some((msg.into(), ok, std::time::Instant::now())); }

pub fn request(slot: Slot, handle: Option<u32>) { QUEUE.lock().unwrap().push(Req { slot, handle }); }

/// Equipping works on this game version (functions found and indices check out). None = not known yet.
pub fn available() -> Option<bool> {
    if FNS.get().is_some_and(|f| f.is_none()) { return Some(false); }
    *VERIFIED.lock().unwrap()
}

fn fns() -> Option<(GearFn, GoodsFn)> {
    *FNS.get_or_init(|| {
        let gear = crate::patch::scan("?? 8b f1 ?? 8b d8 ?? 63 ea ?? 8b f9");
        let goods = crate::patch::scan("?? fa ?? ?? 0f ?? 81 c1 ?? ?? ?? ?? ?? 8b c1 e9");
        if gear.len() != 1 || goods.len() != 1 {
            crate::log!("[equip] game functions not found (gear {} goods {} matches); equipping off", gear.len(), goods.len());
            return None;
        }
        // The gear pattern sits 0x17 bytes into its function; check the prologue (push rbx; push rbp; push rsi; push rdi).
        let start = unsafe { gear[0].sub(0x17) };
        if unsafe { std::slice::from_raw_parts(start, 6) } != [0x40, 0x53, 0x55, 0x56, 0x57, 0x41] {
            crate::log!("[equip] gear function prologue differs; equipping off");
            return None;
        }
        crate::log!("[equip] functions found");
        Some((unsafe { std::mem::transmute::<*mut u8, GearFn>(start) }, unsafe { std::mem::transmute::<*mut u8, GoodsFn>(goods[0]) }))
    })
}

fn handle_of(e: &EquipInventoryDataListEntry) -> u32 { unsafe { std::mem::transmute_copy(&e.gaitem_handle) } }

/// Inventory index as the game counts it: key items at their position, normal items after the key list's capacity.
fn index_of(pgd: &PlayerGameData, handle: u32) -> Option<u32> {
    let d = &pgd.equipment.equip_inventory_data.items_data;
    if let Some(i) = d.current_key_entries().iter().position(|e| e.as_option().is_some_and(|e| handle_of(e) == handle)) { return Some(i as u32); }
    d.normal_entries().iter().position(|e| e.as_option().is_some_and(|e| handle_of(e) == handle)).map(|i| d.key_items_capacity + i as u32)
}

/// Compare our index for every equipped item with the index the game stored when it equipped it.
fn verify(pgd: &PlayerGameData) -> bool {
    let egd = &pgd.equipment;
    let (mut ok, mut checked) = (true, 0);
    let gear = egd.chr_asm.gaitem_handles.iter().map(|h| unsafe { std::mem::transmute_copy::<_, u32>(h) }).zip(egd.equipment_item_idx_list.iter().copied());
    let goods = egd.equip_item_data.quick_slots.iter().chain(egd.equip_item_data.pouch_slots.iter())
        .map(|s| (unsafe { std::mem::transmute_copy::<_, u32>(&s.gaitem_handle) }, s.index as u32));
    for (h, stored) in gear.chain(goods) {
        if h == 0 || h == u32::MAX || stored == u32::MAX { continue; }
        // Unarmed / bare slots have handles that aren't in the item lists; skip what we can't find.
        let Some(mine) = index_of(pgd, h) else { continue };
        checked += 1;
        if mine != stored { ok = false; crate::log!("[equip] index check failed: handle {h:#x} ours {mine} game {stored}"); }
    }
    crate::log!("[equip] index check: {checked} equipped items, {}", if ok { "all match" } else { "MISMATCH, equipping off" });
    ok && checked > 0
}

/// Item ids of the "nothing" items the game puts in emptied weapon and armor slots.
fn bare_item(slot: Slot) -> Option<u32> {
    match slot {
        Slot::Gear(s) if s <= 5 => Some(110000),
        Slot::Gear(HEAD) => Some(0x1000_0000 | 10000),
        Slot::Gear(CHEST) => Some(0x1000_0000 | 10100),
        Slot::Gear(ARMS) => Some(0x1000_0000 | 10200),
        Slot::Gear(LEGS) => Some(0x1000_0000 | 10300),
        _ => None,
    }
}

/// Runs on the game's frame task.
pub fn tick() {
    let reqs: Vec<Req> = std::mem::take(&mut *QUEUE.lock().unwrap());
    if reqs.is_empty() { return; }
    let Some((gear, goods)) = fns() else { say("Equipping isn't available on this game version.", false); return };
    let Ok(wcm) = (unsafe { WorldChrMan::instance() }) else { return };
    let Some(player) = wcm.main_player.as_ref() else { return };
    if player.current_block_id.area() == 0xFF || player.chr_ins.modules.data.hp <= 0 { say("Can't change equipment right now.", false); return; }
    let pgd = unsafe { player.player_game_data.as_ref() };
    let ok = *VERIFIED.lock().unwrap().get_or_insert_with(|| verify(pgd));
    if !ok { say("Equipping is off: the game's inventory layout didn't match (see erqol.log).", false); return; }
    let egd = std::ptr::from_ref(&pgd.equipment) as *mut EquipGameData;
    for r in reqs {
        let (data, idx) = match r.handle {
            Some(h) => match index_of(pgd, h) { Some(i) => (h, i), None => { say("That item isn't in your inventory any more.", false); continue; } },
            None => match bare_item(r.slot) {
                Some(bare) => {
                    let e = pgd.equipment.equip_inventory_data.items_data.items().find(|e| e.item_id.into_inner() == bare);
                    match e.and_then(|e| index_of(pgd, handle_of(e)).map(|i| (handle_of(e), i))) {
                        Some(x) => x,
                        None => { say("Couldn't empty that slot.", false); continue; }
                    }
                }
                None => (u32::MAX, u32::MAX),
            },
        };
        unsafe {
            match r.slot {
                Slot::Gear(s) => { gear(egd, s, &data, idx, true, true, false); }
                Slot::Goods(s) => { goods(egd, s, &data, idx); }
            }
        }
        crate::log!("[equip] {:?} <- handle {data:#x} idx {idx}", r.slot);
        say(if r.handle.is_some() { "Equipped." } else { "Removed." }, true);
    }
    crate::world::refresh_soon();
}
