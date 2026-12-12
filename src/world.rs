//! World model built from the game's own params: Sites of Grace, bosses, map coordinates,
//! event flags, inventory names and quest progress. Refreshed on the game thread; the UI reads
//! the published copy.
use std::{collections::{HashMap, HashSet}, sync::Mutex};

use eldenring::cs::{
    BonfireWarpParam, CSEventFlagMan, GameAreaParam, ItemLotParam_enemy, ItemLotParam_map, SoloParamRepository, WorldChrMan, WorldMapLegacyConvParam,
};
use fromsoftware_shared::FromStatic;

use crate::{fmg, quests};

/// Position in an overworld's global frame (area 60 = Lands Between, 61 = Realm of Shadow).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GPos { pub world: u8, pub x: f32, pub y: f32, pub z: f32 }

impl GPos {
    pub fn dist2d(&self, o: &GPos) -> f32 { ((self.x - o.x).powi(2) + (self.z - o.z).powi(2)).sqrt() }
    pub fn dist3d(&self, o: &GPos) -> f32 { ((self.x - o.x).powi(2) + (self.y - o.y).powi(2) + (self.z - o.z).powi(2)).sqrt() }
}

#[derive(Clone, Copy)]
struct Conv { src: (u8, u8, u8), src_pos: [f32; 3], dst: (u8, u8, u8), dst_pos: [f32; 3] }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind { Grace, Boss, Item }

#[derive(Clone)]
pub struct Place {
    pub kind: Kind,
    pub id: u32,
    /// Shared text: the world refresh copies thousands of places several times a second.
    pub name: std::sync::Arc<str>,
    pub region: std::sync::Arc<str>,
    pub flag: u32,
    pub pos: Option<GPos>,
    pub done: bool,
    /// Map art layer it belongs to (see UiData::map_layer).
    pub layer: u8,
    /// Where it is: 0 outdoors, 1 inside a legacy dungeon (castles, Leyndell...), 2 inside a cave, catacomb, tunnel or similar.
    pub inside: u8,
    /// Game map area number (60/61 open world, 10-29 legacy dungeons, 30+ small dungeons).
    pub area: u8,
}

/// Map areas: 60/61 open world, 10-29 legacy dungeons (12 = the underground, its own map layer), 30+ small dungeons.
pub fn inside_of(area: u8) -> u8 { match area { 30.. if area < 60 => 2, 10..=29 if area != 12 => 1, _ => 0 } }

fn layer_of(area: u8, pos: Option<GPos>) -> u8 { if area == 12 { 1 } else if pos.is_some_and(|p| p.world == 61) { 2 } else { 0 } }

#[derive(Clone)]
pub struct InvItem {
    pub name: std::sync::Arc<str>, pub qty: u32, pub cat: &'static str, pub storage: bool,
    /// Raw item id (category bits + param id) and the game's acquisition order.
    pub raw: u32, pub sort_id: u32,
    /// The game's handle for this exact copy (what equipping uses).
    pub handle: u32,
    /// Equipment slot it's in, if equipped.
    pub equipped: Option<&'static str>,
    pub info: Option<std::sync::Arc<crate::items::Info>>,
    /// Ash of War fitted to this weapon copy (when it isn't the weapon's own skill).
    pub ash: Option<std::sync::Arc<str>>,
}

/// Gem (Ash of War) id fitted to a weapon copy, read from the game's item instances.
fn gem_id(handle: &eldenring::cs::GaitemHandle) -> Option<u32> {
    use fromsoftware_shared::Superclass;
    let g = unsafe { eldenring::cs::CSGaitemImp::instance() }.ok()?;
    let wep = g.gaitem_ins_by_handle(handle)?.as_subclass::<eldenring::cs::CSWepGaitemIns>()?;
    let gem = wep.gem_slot_table.gem_slots[0].gaitem_handle;
    if !gem.is_indexed() || gem.index() as usize >= g.gaitems.len() { return None; }
    g.gaitem_ins_by_handle(&gem)?.item_id.param_id()
}

#[derive(Clone, Default)]
pub struct UiData {
    pub ready: bool,
    pub char_name: String,
    pub places: Vec<Place>,
    pub quests: Vec<quests::QuestView>,
    pub items: Vec<InvItem>,
    /// Player position in the global frame, plus the offset to convert global -> render-local.
    pub player: Option<GPos>,
    pub local_offset: [f32; 3],
    pub player_yaw: f32,
    /// Map art layer for the minimap: 0 Lands Between, 1 underground, 2 Realm of Shadow.
    pub map_layer: u8,
    /// Map area the player is in (see Place::area).
    pub player_area: u8,
    pub level: u32,
    pub runes: u32,
    /// New Game+ cycle (0 = first playthrough).
    pub ng: u32,
    /// Choices the save shows were already made (choice id -> option index).
    pub choices_made: HashMap<String, usize>,
    /// Split points to warn about (not made yet): alert condition and nearby place.
    pub alerts: Vec<quests::Alert>,
    pub play_time_ms: u32,
    pub deaths: u32,
    /// Base attributes: vigor, mind, endurance, strength, dexterity, intelligence, faith, arcane.
    pub base: [u32; 8],
    /// Strength, dexterity, intelligence, faith, arcane (with talisman and buff bonuses).
    pub stats: [u32; 5],
    pub max_load: f32,
    pub talisman_slots: usize,
    pub unresolved: Vec<String>,
}

pub static UI: Mutex<Option<UiData>> = Mutex::new(None);

struct Static {
    places: Vec<Place>,
    conv: Vec<Conv>,
    /// item name (lowercase) -> "already received" flags of every item lot that gives it.
    lot_flags: HashMap<String, Vec<u32>>,
}
static STATIC: Mutex<Option<Static>> = Mutex::new(None);

/// "id [Location] Name" lines from Paramdex (community row names for GameAreaParam).
const BOSS_NAMES: &str = include_str!("../data/paramdex/GameAreaParam.txt");

fn boss_names() -> HashMap<u32, (String, String)> {
    BOSS_NAMES.lines().filter_map(|l| {
        let (id, rest) = l.trim().split_once(' ')?;
        let id = id.parse().ok()?;
        let (region, name) = match rest.strip_prefix('[').and_then(|r| r.split_once("] ")) {
            Some((r, n)) => (r.replace("- ", ", ").replace('-', ","), n.replace("- ", ", ")),
            None => (String::new(), rest.to_string()),
        };
        Some((id, (name, region)))
    }).collect()
}

fn to_global(conv: &[Conv], area: u8, gx: u8, gz: u8, p: [f32; 3]) -> Option<GPos> { to_global_d(conv, area, gx, gz, p, 0) }

/// A legacy map can have several conversion rows (the Ashen Capital's first one points at the Elden Beast's
/// map, which has none): try open-world targets first, then the others, a few hops deep.
fn to_global_d(conv: &[Conv], area: u8, gx: u8, gz: u8, p: [f32; 3], depth: u8) -> Option<GPos> {
    if area == 60 || area == 61 {
        return Some(GPos { world: area, x: gx as f32 * 256.0 + p[0], y: p[1], z: gz as f32 * 256.0 + p[2] });
    }
    if depth > 4 { return None; }
    let mut cs: Vec<&Conv> = conv.iter().filter(|c| c.src == (area, gx, gz)).collect();
    cs.sort_by_key(|c| c.dst.0 < 60);
    cs.into_iter().find_map(|c| {
        let q = [c.dst_pos[0] + p[0] - c.src_pos[0], c.dst_pos[1] + p[1] - c.src_pos[1], c.dst_pos[2] + p[2] - c.src_pos[2]];
        to_global_d(conv, c.dst.0, c.dst.1, c.dst.2, q, depth + 1)
    })
}

/// Item lots carry a permanent event flag per slot ("already received"), stored in the save.
fn item_lot_flags(repo: &SoloParamRepository) -> HashMap<String, Vec<u32>> {
    let mut out: HashMap<String, Vec<u32>> = HashMap::new();
    let mut add = |ids: [i32; 8], cats: [i32; 8], flags: [u32; 8], row_flag: u32| {
        for i in 0..8 {
            let flag = if flags[i] != 0 { flags[i] } else { row_flag };
            if ids[i] <= 0 || flag == 0 { continue; }
            let id = ids[i];
            let name = match cats[i] {
                1 => fmg::text(fmg::GOODS, id),
                2 => fmg::text(fmg::WEAPON, id - id % 100),
                3 => fmg::text(fmg::PROTECTOR, id),
                4 => fmg::text(fmg::ACCESSORY, id),
                5 => fmg::text(fmg::GEM, id),
                _ => None,
            };
            if let Some(n) = name { out.entry(n.trim().to_lowercase()).or_default().push(flag); }
        }
    };
    macro_rules! scan {
        ($t:ty) => {
            for (_, r) in repo.rows::<$t>() {
                add(
                    [r.lot_item_id01(), r.lot_item_id02(), r.lot_item_id03(), r.lot_item_id04(), r.lot_item_id05(), r.lot_item_id06(), r.lot_item_id07(), r.lot_item_id08()],
                    [r.lot_item_category01(), r.lot_item_category02(), r.lot_item_category03(), r.lot_item_category04(), r.lot_item_category05(), r.lot_item_category06(), r.lot_item_category07(), r.lot_item_category08()],
                    [r.get_item_flag_id01(), r.get_item_flag_id02(), r.get_item_flag_id03(), r.get_item_flag_id04(), r.get_item_flag_id05(), r.get_item_flag_id06(), r.get_item_flag_id07(), r.get_item_flag_id08()],
                    r.get_item_flag_id(),
                );
            }
        };
    }
    scan!(ItemLotParam_map);
    scan!(ItemLotParam_enemy);
    out
}

/// Real grace position from data/grace_pos.tsv (tools/mapx/graceloc.py): area, grid x, grid z, map-local xyz.
fn grace_pos(id: u32) -> Option<(u8, u8, u8, [f32; 3])> {
    include_str!("../data/grace_pos.tsv").lines().find_map(|l| {
        let f: Vec<&str> = l.split('\t').collect();
        if f.len() != 7 || f[0].parse::<u32>().ok()? != id { return None; }
        let n = |i: usize| f[i].parse::<f32>().ok();
        Some((f[1].parse().ok()?, f[2].parse().ok()?, f[3].parse().ok()?, [n(4)?, n(5)?, n(6)?]))
    })
}

/// Region of a grace (Paramdex names, data/grace_region.tsv).
pub fn grace_region(id: u32) -> &'static str {
    include_str!("../data/grace_region.tsv").lines().find_map(|l| {
        let (a, b) = l.split_once('\t')?;
        (a.parse::<u32>().ok()? == id).then_some(b)
    }).unwrap_or("")
}

fn build_static() -> Option<Static> {
    let repo = unsafe { SoloParamRepository::instance() }.ok()?;
    let conv: Vec<Conv> = repo.rows::<WorldMapLegacyConvParam>().map(|(_, r)| Conv {
        src: (r.src_area_no(), r.src_grid_x_no(), r.src_grid_z_no()),
        src_pos: [r.src_pos_x(), r.src_pos_y(), r.src_pos_z()],
        dst: (r.dst_area_no(), r.dst_grid_x_no(), r.dst_grid_z_no()),
        dst_pos: [r.dst_pos_x(), r.dst_pos_y(), r.dst_pos_z()],
    }).collect();
    if conv.is_empty() { return None; }
    let mut places = Vec::new();
    for (id, r) in repo.rows::<BonfireWarpParam>() {
        if r.eventflag_id() == 0 { continue; }
        let Some(name) = fmg::text(fmg::PLACE, r.text_id1()) else { continue };
        // The grace itself (from the map files) beats the param's travel spot, which can be ~20 m away behind a wall.
        let pos = grace_pos(id).and_then(|(a, x, z, p)| to_global(&conv, a, x, z, p))
            .or_else(|| to_global(&conv, r.area_no(), r.grid_x_no(), r.grid_z_no(), [r.pos_x(), r.pos_y(), r.pos_z()]));
        places.push(Place { kind: Kind::Grace, id, name: name.into(), region: grace_region(id).into(), flag: r.eventflag_id(), pos, done: false, layer: layer_of(r.area_no(), pos), inside: inside_of(r.area_no()), area: r.area_no() });
    }
    if places.is_empty() { return None; } // text not loaded yet
    let names = boss_names();
    for (id, r) in repo.rows::<GameAreaParam>() {
        if r.defeat_boss_flag_id() == 0 { continue; }
        let (name, region) = names.get(&id).cloned().unwrap_or_else(|| (format!("Boss {id}"), String::new()));
        let mut pos = to_global(&conv, r.boss_map_area_no(), r.boss_map_block_no(), r.boss_map_map_no(), [r.boss_pos_x(), r.boss_pos_y(), r.boss_pos_z()]);
        let mut area = r.boss_map_area_no();
        // shortcut: the param copies Malenia's arena for these two Shadow Keep bosses; use the grace in their arena. Re-check after game patches.
        if let Some(g) = match id { 21000850 => Some("Main Gate Plaza"), 21010800 => Some("Messmer's Dark Chamber"), _ => None } {
            if let Some(gp) = places.iter().find(|p| p.kind == Kind::Grace && &*p.name == g) { pos = gp.pos; area = gp.area; }
        }
        places.push(Place { kind: Kind::Boss, id, name: name.into(), region: region.into(), flag: r.defeat_boss_flag_id(), pos, done: false, layer: layer_of(area, pos), inside: inside_of(area), area });
    }
    // World pickups (tools/mapx/itemlocs.py): labelled with the nearest grace so lists read "near X".
    let graces: Vec<(std::sync::Arc<str>, GPos)> = places.iter().filter(|p| p.kind == Kind::Grace).filter_map(|p| Some((p.name.clone(), p.pos?))).collect();
    for (i, l) in include_str!("../data/item_locs.tsv").lines().enumerate() {
        let f: Vec<&str> = l.split('\t').collect();
        let [name, a, x, z, px, py, pz, flag] = f[..] else { continue };
        let (Ok(a), Ok(x), Ok(z), Ok(px), Ok(py), Ok(pz), Ok(flag)) = (a.parse::<u8>(), x.parse::<u8>(), z.parse::<u8>(), px.parse::<f32>(), py.parse::<f32>(), pz.parse::<f32>(), flag.parse::<u32>()) else { continue };
        let Some(pos) = to_global(&conv, a, x, z, [px, py, pz]) else { continue };
        let near = graces.iter().filter(|(_, g)| g.world == pos.world).min_by(|p, q| p.1.dist2d(&pos).total_cmp(&q.1.dist2d(&pos))).map(|(n, _)| format!("near {n}")).unwrap_or_default();
        places.push(Place { kind: Kind::Item, id: i as u32, name: name.into(), region: near.into(), flag, pos: Some(pos), done: false, layer: layer_of(a, Some(pos)), inside: inside_of(a), area: a });
    }
    crate::log!("[world] {} graces+bosses, {} legacy map conversions", places.len(), conv.len());
    let lot_flags = item_lot_flags(repo);
    crate::log!("[world] {} item names with pickup/gift flags", lot_flags.len());
    Some(Static { places, conv, lot_flags })
}

static LAST_OWNED: Mutex<Option<HashSet<std::sync::Arc<str>>>> = Mutex::new(None);

/// Dev: why an item counts as obtained (owned now, and which of its lot flags are set).
pub fn explain_item(name: &str) -> String {
    let n = name.to_lowercase();
    let owned = LAST_OWNED.lock().unwrap().as_ref().is_some_and(|o| o.contains(n.as_str()));
    let flags = STATIC.lock().unwrap().as_ref().and_then(|s| s.lot_flags.get(&n).cloned()).unwrap_or_default();
    format!("owned={owned} flags={:?}", flags.iter().map(|f| (*f, flag(*f))).collect::<Vec<_>>())
}

pub fn flag(id: u32) -> bool {
    unsafe { CSEventFlagMan::instance() }.map(|m| m.virtual_memory_flag.get_flag(id)).unwrap_or(false)
}

fn cat_name(c: eldenring::cs::ItemCategory) -> &'static str {
    use eldenring::cs::ItemCategory as C;
    match c { C::Weapon => "Weapon", C::Protector => "Armor", C::Accessory => "Talisman", C::Goods => "Item", C::Gem => "Ash of War", #[allow(unreachable_patterns)] _ => "?" }
}

/// Set to refresh on the next world tick instead of waiting for the half-second one (after equipping).
pub static FORCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub fn refresh_soon() { FORCE.store(true, std::sync::atomic::Ordering::Relaxed); }

/// Item id -> (display name, lowercase name).
static NAME_CACHE: Mutex<Option<HashMap<u32, (std::sync::Arc<str>, std::sync::Arc<str>)>>> = Mutex::new(None);

/// Refresh the published UI data. Call from a game task every ~0.5 s.
pub fn refresh() {
    let t0 = std::time::Instant::now();
    refresh_inner();
    // Runs on the game thread twice a second: report if it ever gets slow enough to cause a hitch.
    let ms = t0.elapsed().as_secs_f32() * 1000.0;
    static WORST: std::sync::Mutex<f32> = std::sync::Mutex::new(4.0);
    let mut w = WORST.lock().unwrap();
    if ms > *w { *w = ms; crate::log!("[world] refresh took {ms:.1} ms (new worst)"); }
}

fn refresh_inner() {
    let mut st = STATIC.lock().unwrap();
    if st.is_none() { *st = build_static(); }
    let Some(st) = st.as_mut() else { return };
    let Ok(wcm) = (unsafe { WorldChrMan::instance() }) else { return };
    let Some(player) = wcm.main_player.as_ref() else { return };
    let bid = player.current_block_id;
    if bid.area() == 0xFF { return; } // loading
    let pgd = unsafe { player.player_game_data.as_ref() };

    let mut ui = UiData { ready: true, ..Default::default() };
    ui.char_name = String::from_utf16_lossy(&pgd.character_name).trim_end_matches('\0').to_string();
    let bp = &player.block_position;
    ui.player = to_global(&st.conv, bid.area() as u8, bid.block() as u8, bid.region() as u8, [bp.x, bp.y, bp.z]);
    let ph = &player.chr_ins.modules.physics.position;
    ui.map_layer = match (bid.area(), ui.player.map(|g| g.world)) { (12, _) => 1, (_, Some(61)) => 2, _ => 0 };
    if let Some(g) = ui.player { ui.local_offset = [g.x - ph.0, g.y - ph.1, g.z - ph.2]; }
    ui.player_yaw = bp.yaw;
    ui.player_area = bid.area() as u8;
    ui.level = pgd.level;
    ui.runes = pgd.rune_count;

    // Re-read a rotating quarter of the ~7,500 place flags per refresh (each costs a flag lookup);
    // everything at once on the first refresh and when another character is loaded.
    static PASS: Mutex<(u32, String)> = Mutex::new((0, String::new()));
    let mut pass = PASS.lock().unwrap();
    let full = pass.1 != ui.char_name;
    if full { pass.1 = ui.char_name.clone(); }
    let part = pass.0 % 4;
    pass.0 = pass.0.wrapping_add(1);
    drop(pass);
    for (i, p) in st.places.iter_mut().enumerate() {
        if full || i as u32 % 4 == part { p.done = flag(p.flag); }
    }
    ui.places = st.places.clone();

    // Inventory + storage with names.
    let mut cache = NAME_CACHE.lock().unwrap();
    let cache = cache.get_or_insert_with(HashMap::new);
    let inv = &pgd.equipment.equip_inventory_data.items_data;
    let storage = pgd.storage.as_ref().map(|s| &s.items_data);
    let eff = |e: u32, b: u32| if e > 0 { e } else { b };
    ui.stats = [eff(pgd.effective_strength, pgd.strength), eff(pgd.effective_dexterity, pgd.dexterity), eff(pgd.effective_intelligence, pgd.intelligence), eff(pgd.effective_faith, pgd.faith), eff(pgd.effective_arcane, pgd.arcane)];
    ui.base = [pgd.vigor, pgd.mind, pgd.endurance, pgd.strength, pgd.dexterity, pgd.intelligence, pgd.faith, pgd.arcane];
    ui.max_load = pgd.max_equip_load;
    ui.talisman_slots = (pgd.unlocked_talisman_slots as usize + 1).min(4);
    let equipped = crate::equip::equipped(&pgd.equipment);
    // Names, sorting and the owned set only when the inventory changed (checksum of ids and counts).
    let mut sum: u64 = 0xcbf2_9ce4_8422_2325;
    for (id, _) in &equipped { sum = (sum ^ *id as u64).wrapping_mul(0x100_0000_01b3); }
    for (items, tag) in [(Some(inv), 1u64), (storage, 2)] {
        for e in items.into_iter().flat_map(|i| i.items()) {
            let gem = if e.item_id.category() == eldenring::cs::ItemCategory::Weapon { gem_id(&e.gaitem_handle).unwrap_or(0) as u64 } else { 0 };
            sum = (sum ^ (e.item_id.into_inner() as u64) << 32 ^ e.quantity as u64 ^ tag ^ gem << 8).wrapping_mul(0x100_0000_01b3);
        }
    }
    static INV: Mutex<Option<(u64, Vec<InvItem>, HashSet<std::sync::Arc<str>>)>> = Mutex::new(None);
    let mut inv_cache = INV.lock().unwrap();
    if let Some((_, items, owned)) = inv_cache.as_ref().filter(|c| c.0 == sum) {
        ui.items = items.clone();
        *LAST_OWNED.lock().unwrap() = Some(owned.clone());
    } else {
    let mut owned: HashSet<std::sync::Arc<str>> = HashSet::new();
    for (items, in_storage) in [(Some(inv), false), (storage, true)] {
        let Some(items) = items else { continue };
        for e in items.items() {
            let raw = e.item_id.into_inner();
            let handle: u32 = unsafe { std::mem::transmute_copy(&e.gaitem_handle) };
            let (name, lower) = cache.entry(raw).or_insert_with(|| {
                let n = fmg::item_name(e.item_id.category(), e.item_id.param_id()).unwrap_or_default();
                (n.as_str().into(), n.to_lowercase().into())
            }).clone();
            if name.is_empty() { continue; }
            owned.insert(lower);
            let info = crate::items::info(raw, e.item_id.category(), e.item_id.param_id());
            // Tutorials ("About ...") and the invisible Unarmed / bare-body items aren't shown in the game's inventory either.
            if info.as_ref().is_some_and(|i| i.hidden) || matches!(raw, 110000 | 0x1000_2710 | 0x1000_2774 | 0x1000_27d8 | 0x1000_283c) { continue; }
            let slot = if in_storage { None } else { equipped.iter().find(|(h, _)| *h == handle).map(|(_, s)| *s) };
            let ash = if e.item_id.category() == eldenring::cs::ItemCategory::Weapon {
                gem_id(&e.gaitem_handle).and_then(|id| fmg::item_name(eldenring::cs::ItemCategory::Gem, id))
                    .map(|n| n.trim_start_matches("Ash of War: ").into())
            } else { None };
            ui.items.push(InvItem { name, qty: e.quantity, cat: cat_name(e.item_id.category()), storage: in_storage, raw, sort_id: e.sort_id, handle, equipped: slot, info, ash });
        }
    }
    ui.items.sort_by(|a, b| a.name.cmp(&b.name));
    *LAST_OWNED.lock().unwrap() = Some(owned.clone());
    *inv_cache = Some((sum, ui.items.clone(), owned));
    }
    drop(inv_cache);
    let owned_guard = LAST_OWNED.lock().unwrap();
    let owned = owned_guard.as_ref().unwrap();
    // Items the game hands out through item lots count only by their "received" flag: in NG+
    // (or with items added from outside the game) owning one says nothing about this world.
    // Items without such a flag count when owned (never in NG+, where everything carries over).
    ui.ng = unsafe { eldenring::cs::GameDataMan::instance() }.map(|g| g.ng_lvl).unwrap_or(0);
    let ng = ui.ng;
    let has_item = |name: &str| match st.lot_flags.get(name) {
        Some(fs) if !fs.is_empty() => fs.iter().any(|f| flag(*f)),
        _ => ng == 0 && owned.contains(name),
    };
    let (quests, made, alerts, unresolved) = quests::evaluate(&ui.places, &has_item, &ui.char_name);
    drop(owned_guard);
    ui.alerts = alerts;
    ui.quests = quests;
    ui.choices_made = made;
    ui.play_time_ms = unsafe { eldenring::cs::GameDataMan::instance() }.map(|g| g.play_time).unwrap_or(0);
    ui.deaths = unsafe { eldenring::cs::GameDataMan::instance() }.map(|g| g.death_count).unwrap_or(0);
    static LOGGED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !LOGGED.swap(true, std::sync::atomic::Ordering::Relaxed) {
        crate::log!("[quests] {} quests, {} items, unresolved refs: {:?}", ui.quests.len(), ui.items.len(), unresolved);
    }
    ui.unresolved = unresolved;
    *UI.lock().unwrap() = Some(ui);
}

#[cfg(test)]
mod tests {
    #[test]
    fn inside_areas() {
        use super::inside_of;
        assert_eq!([60, 61, 12, 10, 16, 30, 31, 32, 43].map(inside_of), [0, 0, 0, 1, 1, 2, 2, 2, 2]);
    }
}

#[cfg(test)]
mod conv_tests {
    use super::*;
    #[test]
    fn ashen_capital_skips_dead_end_row() {
        let c = |src, dst, d: [f32; 3]| Conv { src, src_pos: [0.0; 3], dst, dst_pos: d };
        // (11,5,0) lists the Elden Beast's map first, which converts nowhere.
        let conv = [c((11, 5, 0), (19, 0, 0), [0.0; 3]), c((11, 5, 0), (60, 45, 52), [10.0, 0.0, 20.0])];
        let g = to_global(&conv, 11, 5, 0, [1.0, 2.0, 3.0]).unwrap();
        assert_eq!((g.world, g.x, g.y, g.z), (60, 45.0 * 256.0 + 11.0, 2.0, 52.0 * 256.0 + 23.0));
        assert!(to_global(&conv, 19, 0, 0, [0.0; 3]).is_none());
    }
}
