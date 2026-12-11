//! World model built from the game's own params: Sites of Grace, bosses, map coordinates,
//! event flags, inventory names and quest progress. Refreshed on the game thread; the UI reads
//! the published copy.
use std::{collections::{HashMap, HashSet}, sync::Mutex};

use eldenring::cs::{
    BonfireWarpParam, CSEventFlagMan, GameAreaParam, SoloParamRepository, WorldChrMan, WorldMapLegacyConvParam,
};
use fromsoftware_shared::FromStatic;

use crate::{fmg, quests};

/// Position in an overworld's global frame (area 60 = Lands Between, 61 = Realm of Shadow).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GPos { pub world: u8, pub x: f32, pub y: f32, pub z: f32 }

impl GPos {
    pub fn dist2d(&self, o: &GPos) -> f32 { ((self.x - o.x).powi(2) + (self.z - o.z).powi(2)).sqrt() }
}

#[derive(Clone, Copy)]
struct Conv { src: (u8, u8, u8), src_pos: [f32; 3], dst: (u8, u8, u8), dst_pos: [f32; 3] }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind { Grace, Boss }

#[derive(Clone)]
pub struct Place {
    pub kind: Kind,
    pub id: u32,
    pub name: String,
    pub region: String,
    pub flag: u32,
    pub pos: Option<GPos>,
    pub done: bool,
}

#[derive(Clone)]
pub struct InvItem { pub name: String, pub qty: u32, pub cat: &'static str, pub storage: bool }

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
    pub unresolved: Vec<String>,
}

pub static UI: Mutex<Option<UiData>> = Mutex::new(None);

struct Static { places: Vec<Place>, conv: Vec<Conv> }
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

fn to_global(conv: &[Conv], area: u8, gx: u8, gz: u8, p: [f32; 3]) -> Option<GPos> {
    if area == 60 || area == 61 {
        return Some(GPos { world: area, x: gx as f32 * 256.0 + p[0], y: p[1], z: gz as f32 * 256.0 + p[2] });
    }
    let c = conv.iter().find(|c| c.src == (area, gx, gz))?;
    let q = [c.dst_pos[0] + p[0] - c.src_pos[0], c.dst_pos[1] + p[1] - c.src_pos[1], c.dst_pos[2] + p[2] - c.src_pos[2]];
    to_global(conv, c.dst.0, c.dst.1, c.dst.2, q)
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
        let pos = to_global(&conv, r.area_no(), r.grid_x_no(), r.grid_z_no(), [r.pos_x(), r.pos_y(), r.pos_z()]);
        places.push(Place { kind: Kind::Grace, id, name, region: String::new(), flag: r.eventflag_id(), pos, done: false });
    }
    if places.is_empty() { return None; } // text not loaded yet
    let names = boss_names();
    for (id, r) in repo.rows::<GameAreaParam>() {
        if r.defeat_boss_flag_id() == 0 { continue; }
        let (name, region) = names.get(&id).cloned().unwrap_or_else(|| (format!("Boss {id}"), String::new()));
        let pos = to_global(&conv, r.boss_map_area_no(), r.boss_map_block_no(), r.boss_map_map_no(), [r.boss_pos_x(), r.boss_pos_y(), r.boss_pos_z()]);
        places.push(Place { kind: Kind::Boss, id, name, region, flag: r.defeat_boss_flag_id(), pos, done: false });
    }
    // Graces: region = nearest boss/area label is unreliable; leave empty, UI shows world instead.
    crate::log!("[world] {} graces+bosses, {} legacy map conversions", places.len(), conv.len());
    Some(Static { places, conv })
}

pub fn flag(id: u32) -> bool {
    unsafe { CSEventFlagMan::instance() }.map(|m| m.virtual_memory_flag.get_flag(id)).unwrap_or(false)
}

fn cat_name(c: eldenring::cs::ItemCategory) -> &'static str {
    use eldenring::cs::ItemCategory as C;
    match c { C::Weapon => "Weapon", C::Protector => "Armor", C::Accessory => "Talisman", C::Goods => "Item", C::Gem => "Ash of War", #[allow(unreachable_patterns)] _ => "?" }
}

static NAME_CACHE: Mutex<Option<HashMap<u32, String>>> = Mutex::new(None);

/// Refresh the published UI data. Call from a game task every ~0.5 s.
pub fn refresh() {
    let mut st = STATIC.lock().unwrap();
    if st.is_none() { *st = build_static(); }
    let Some(st) = st.as_ref() else { return };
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

    ui.places = st.places.iter().map(|p| Place { done: flag(p.flag), ..p.clone() }).collect();

    // Inventory + storage with names.
    let mut cache = NAME_CACHE.lock().unwrap();
    let cache = cache.get_or_insert_with(HashMap::new);
    let mut owned: HashSet<String> = HashSet::new();
    let inv = &pgd.equipment.equip_inventory_data.items_data;
    let storage = pgd.storage.as_ref().map(|s| &s.items_data);
    for (items, in_storage) in [(Some(inv), false), (storage, true)] {
        let Some(items) = items else { continue };
        for e in items.items() {
            let raw = e.item_id.into_inner();
            let name = match cache.get(&raw) {
                Some(n) => n.clone(),
                None => {
                    let n = fmg::item_name(e.item_id.category(), e.item_id.param_id()).unwrap_or_default();
                    cache.insert(raw, n.clone());
                    n
                }
            };
            if name.is_empty() { continue; }
            owned.insert(name.to_lowercase());
            ui.items.push(InvItem { name, qty: e.quantity, cat: cat_name(e.item_id.category()), storage: in_storage });
        }
    }
    ui.items.sort_by(|a, b| a.name.cmp(&b.name));

    let (quests, unresolved) = quests::evaluate(&ui.places, &owned, &ui.char_name);
    ui.quests = quests;
    static LOGGED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !LOGGED.swap(true, std::sync::atomic::Ordering::Relaxed) {
        crate::log!("[quests] {} quests, {} items, unresolved refs: {:?}", ui.quests.len(), ui.items.len(), unresolved);
    }
    ui.unresolved = unresolved;
    *UI.lock().unwrap() = Some(ui);
}
