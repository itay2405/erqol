//! Item details for Magic Storage, read once per item id from the game's own params and text:
//! category, weight, description, weapon attack and scaling (attack rating by the game's formula),
//! armor absorption and resistances, spell costs and requirements.
use std::{collections::HashMap, sync::{Arc, Mutex, OnceLock}};

use eldenring::cs::{
    AttackElementCorrectParam, CalcCorrectGraph, EquipParamAccessory, EquipParamGem, EquipParamGoods, EquipParamProtector, EquipParamWeapon, ItemCategory as C,
    Magic, NpcParam, ReinforceParamWeapon, SoloParamRepository, SpEffectParam,
};
use fromsoftware_shared::FromStatic;

use crate::fmg;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub enum Cat { Weapon, Ranged, Catalyst, Shield, Ammo, Head, Chest, Arms, Legs, Talisman, Ash, Sorcery, Incantation, Spirit, Consumable, Material, Upgrade, Key }

impl Cat {
    pub const ALL: [Cat; 18] = [Cat::Weapon, Cat::Ranged, Cat::Catalyst, Cat::Shield, Cat::Ammo, Cat::Head, Cat::Chest, Cat::Arms, Cat::Legs, Cat::Talisman, Cat::Ash, Cat::Sorcery, Cat::Incantation, Cat::Spirit, Cat::Consumable, Cat::Material, Cat::Upgrade, Cat::Key];
    pub fn label(self) -> &'static str {
        match self {
            Cat::Weapon => "Weapons", Cat::Ranged => "Bows & crossbows", Cat::Catalyst => "Staves & seals", Cat::Shield => "Shields", Cat::Ammo => "Arrows & bolts",
            Cat::Head => "Helms", Cat::Chest => "Chest armor", Cat::Arms => "Gauntlets", Cat::Legs => "Leg armor", Cat::Talisman => "Talismans", Cat::Ash => "Ashes of War",
            Cat::Sorcery => "Sorceries", Cat::Incantation => "Incantations", Cat::Spirit => "Spirit Ashes", Cat::Consumable => "Consumables", Cat::Material => "Crafting materials",
            Cat::Upgrade => "Upgrade materials", Cat::Key => "Key items",
        }
    }
}

/// Attack data for attack rating. Elements: physical, magic, fire, lightning, holy.
/// Stats: strength, dexterity, intelligence, faith, arcane.
pub struct Weapon {
    pub base: [f32; 5],
    pub scale: [f32; 5],
    pub req: [u8; 5],
    pub graph: [u8; 5],
    pub elem_stat: [[bool; 5]; 5],
    /// Per upgrade level: attack rate per element, scaling rate per stat.
    pub rates: Vec<([f32; 5], [f32; 5])>,
    pub level: usize,
    /// Damage types its attacks deal, e.g. "Standard / Pierce".
    pub hits: String,
    /// Status buildup per hit at this upgrade level (name, amount), before arcane scaling.
    pub status: Vec<(&'static str, i32)>,
    /// Guard: physical, magic, fire, lightning, holy damage blocked (%), then guard boost.
    pub guard: [f32; 6],
    /// Critical (riposte and backstab) multiplier, 100 = normal.
    pub crit: i32,
}

pub struct Armor { pub absorb: [f32; 8], pub resist: [u16; 4], pub poise: f32 }
pub struct Spell { pub fp: i16, pub stamina: i16, pub slots: u8, pub req: [u8; 3] }

pub struct Info {
    pub cat: Cat,
    pub kind: &'static str,
    pub desc: String,
    pub weight: f32,
    pub sell: i32,
    pub level: u8,
    pub infusion: &'static str,
    pub weapon: Option<Weapon>,
    pub armor: Option<Armor>,
    pub spell: Option<Spell>,
    pub max_held: i16,
    pub max_stored: i16,
    /// Goods that go in quick / pouch slots.
    pub quick: bool,
    /// Not an inventory item (tutorial info entries).
    pub hidden: bool,
    /// The game's short effect line (talismans, consumables, spells, Ashes of War).
    pub info: String,
    /// What it does to you, from its effects: ("Dexterity +3", good for you?).
    pub effects: Vec<(String, bool)>,
    /// From Shadow of the Erdtree.
    pub dlc: bool,
}

pub const ELEMENTS: [&str; 5] = ["Physical", "Magic", "Fire", "Lightning", "Holy"];
pub const STATS: [&str; 5] = ["Str", "Dex", "Int", "Fai", "Arc"];
pub const ABSORB: [&str; 8] = ["Physical", "Strike", "Slash", "Pierce", "Magic", "Fire", "Lightning", "Holy"];
pub const RESIST: [&str; 4] = ["Immunity", "Robustness", "Focus", "Vitality"];

/// Scaling curves (CalcCorrectGraph) by id: 5 stat thresholds, 5 outputs, 5 exponents.
pub type Graph = [f32; 15];
static GRAPHS: OnceLock<HashMap<u8, Graph>> = OnceLock::new();
static CACHE: Mutex<Option<HashMap<u32, Arc<Info>>>> = Mutex::new(None);

pub fn graphs() -> Option<&'static HashMap<u8, Graph>> { GRAPHS.get() }

const INFUSIONS: [&str; 13] = ["", "Heavy", "Keen", "Quality", "Fire", "Flame Art", "Lightning", "Sacred", "Magic", "Cold", "Poison", "Blood", "Occult"];

fn weapon_kind(t: u16) -> (&'static str, Cat) {
    match t {
        1 => ("Dagger", Cat::Weapon), 3 => ("Straight Sword", Cat::Weapon), 5 => ("Greatsword", Cat::Weapon), 7 => ("Colossal Sword", Cat::Weapon),
        9 => ("Curved Sword", Cat::Weapon), 11 => ("Curved Greatsword", Cat::Weapon), 13 => ("Katana", Cat::Weapon), 14 => ("Twinblade", Cat::Weapon),
        15 => ("Thrusting Sword", Cat::Weapon), 16 => ("Heavy Thrusting Sword", Cat::Weapon), 17 => ("Axe", Cat::Weapon), 19 => ("Greataxe", Cat::Weapon),
        21 => ("Hammer", Cat::Weapon), 23 => ("Great Hammer", Cat::Weapon), 24 => ("Flail", Cat::Weapon), 25 => ("Spear", Cat::Weapon),
        28 => ("Great Spear", Cat::Weapon), 29 => ("Halberd", Cat::Weapon), 31 => ("Reaper", Cat::Weapon), 35 => ("Fist", Cat::Weapon),
        37 => ("Claw", Cat::Weapon), 39 => ("Whip", Cat::Weapon), 41 => ("Colossal Weapon", Cat::Weapon), 50 => ("Light Bow", Cat::Ranged),
        51 => ("Bow", Cat::Ranged), 53 => ("Greatbow", Cat::Ranged), 55 => ("Crossbow", Cat::Ranged), 56 => ("Ballista", Cat::Ranged),
        57 => ("Glintstone Staff", Cat::Catalyst), 61 => ("Sacred Seal", Cat::Catalyst), 65 => ("Small Shield", Cat::Shield), 67 => ("Medium Shield", Cat::Shield),
        69 => ("Greatshield", Cat::Shield), 81 => ("Arrow", Cat::Ammo), 83 => ("Greatarrow", Cat::Ammo), 85 => ("Bolt", Cat::Ammo), 86 => ("Greatbolt", Cat::Ammo),
        87 => ("Torch", Cat::Weapon), 88 => ("Hand-to-Hand Art", Cat::Weapon), 89 => ("Perfume Bottle", Cat::Weapon), 90 => ("Thrusting Shield", Cat::Shield),
        91 => ("Throwing Blade", Cat::Weapon), 92 => ("Backhand Blade", Cat::Weapon), 93 => ("Light Greatsword", Cat::Weapon), 94 => ("Great Katana", Cat::Weapon),
        95 => ("Beast Claw", Cat::Weapon),
        _ => ("Weapon", Cat::Weapon),
    }
}

fn goods_kind(t: u8) -> (&'static str, Cat) {
    match t {
        1 => ("Key item", Cat::Key), 12 => ("Info", Cat::Key), 2 => ("Crafting material", Cat::Material), 3 => ("Remembrance", Cat::Key), 5 | 17 => ("Sorcery", Cat::Sorcery),
        7 | 8 => ("Spirit Ash", Cat::Spirit), 9 | 10 => ("Wondrous Physick", Cat::Consumable), 14 => ("Upgrade material", Cat::Upgrade), 15 => ("Great Rune", Cat::Key),
        16 | 18 => ("Incantation", Cat::Incantation), _ => ("Item", Cat::Consumable),
    }
}

/// Item details by raw item id (category bits + param id), cached for the session.
pub fn info(raw: u32, cat: C, param: u32) -> Option<Arc<Info>> {
    let mut g = CACHE.lock().unwrap();
    let cache = g.get_or_insert_with(HashMap::new);
    if let Some(i) = cache.get(&raw) { return Some(i.clone()); }
    let repo = unsafe { SoloParamRepository::instance() }.ok()?;
    load_graphs(repo);
    let mut b = build(repo, cat, param)?;
    let id = param as i32;
    b.dlc = match cat {
        C::Weapon => fmg::is_dlc(fmg::WEAPON, id - id % 10000),
        C::Protector => fmg::is_dlc(fmg::PROTECTOR, id),
        C::Accessory => fmg::is_dlc(fmg::ACCESSORY, id),
        C::Goods => fmg::is_dlc(fmg::GOODS, id),
        C::Gem => fmg::is_dlc(fmg::GEM, id),
        #[allow(unreachable_patterns)]
        _ => false,
    };
    let i = Arc::new(b);
    cache.insert(raw, i.clone());
    Some(i)
}

/// A boss's damage negation (%, ABSORB order; negative = takes extra) and status resistance
/// (STATUS order; 999 = immune), from its NpcParam row. Base values: NG+ and area scaling come on top.
pub struct Boss { pub absorb: [f32; 8], pub resist: [u16; 7] }
pub const STATUS: [&str; 7] = ["Poison", "Scarlet rot", "Bleed", "Frost", "Sleep", "Madness", "Death blight"];
static BOSSES: Mutex<Option<HashMap<u32, Option<Arc<Boss>>>>> = Mutex::new(None);

pub fn boss(id: u32) -> Option<Arc<Boss>> {
    let mut g = BOSSES.lock().unwrap();
    let cache = g.get_or_insert_with(HashMap::new);
    if let Some(b) = cache.get(&id) { return b.clone(); }
    let repo = unsafe { SoloParamRepository::instance() }.ok()?;
    let npc = include_str!("../data/boss_npc.tsv").lines().find_map(|l| l.split_once('\t').filter(|(a, _)| a.parse() == Ok(id)).and_then(|(_, b)| b.parse::<u32>().ok()));
    let b = npc.and_then(|n| repo.get::<NpcParam>(n)).map(|r| {
        let a = |x: f32| ((1.0 - x) * 100.0).round();
        Arc::new(Boss {
            absorb: [a(r.neutral_damage_cut_rate()), a(r.blow_damage_cut_rate()), a(r.slash_damage_cut_rate()), a(r.thrust_damage_cut_rate()),
                a(r.magic_damage_cut_rate()), a(r.fire_damage_cut_rate()), a(r.thunder_damage_cut_rate()), a(r.dark_damage_cut_rate())],
            resist: [r.resist_poison(), r.resist_desease(), r.resist_blood(), r.resist_freeze(), r.resist_sleep(), r.resist_madness(), r.resist_curse()],
        })
    });
    cache.insert(id, b.clone());
    b
}

impl Boss {
    /// What hurts it most: damage types it takes extra from (or its lowest negation), and statuses that build up fast.
    pub fn weak(&self) -> Vec<&'static str> {
        // Damage: its lowest negation, if below physical or negative, and only when it stands out (3 types at most).
        let low = self.absorb.iter().copied().fold(f32::MAX, f32::min);
        let lows: Vec<usize> = (0..8).filter(|&k| self.absorb[k] == low).collect();
        let mut v: Vec<&str> = if (low < 0.0 || low < self.absorb[0]) && lows.len() <= 3 { lows.iter().map(|&k| ABSORB[k]).collect() } else { vec![] };
        // Status: the two that build up fastest, if low.
        let mut st: Vec<usize> = (0..7).filter(|&k| self.resist[k] < 200).collect();
        st.sort_by_key(|&k| self.resist[k]);
        v.extend(st.iter().take(2).map(|&k| STATUS[k]));
        v
    }
}

fn load_graphs(repo: &SoloParamRepository) {
    if GRAPHS.get().is_some() { return; }
    let m: HashMap<u8, Graph> = repo.rows::<CalcCorrectGraph>().filter(|(id, _)| *id < 256).map(|(id, r)| (id as u8, [
        r.stage_max_val0(), r.stage_max_val1(), r.stage_max_val2(), r.stage_max_val3(), r.stage_max_val4(),
        r.stage_max_grow_val0(), r.stage_max_grow_val1(), r.stage_max_grow_val2(), r.stage_max_grow_val3(), r.stage_max_grow_val4(),
        r.adj_pt_max_grow_val0(), r.adj_pt_max_grow_val1(), r.adj_pt_max_grow_val2(), r.adj_pt_max_grow_val3(), r.adj_pt_max_grow_val4(),
    ])).collect();
    if !m.is_empty() { let _ = GRAPHS.set(m); }
}

fn caption(cats: &[u32], id: i32) -> String { fmg::text(cats, id).unwrap_or_default().replace("\r", "") }

fn build(repo: &SoloParamRepository, cat: C, param: u32) -> Option<Info> {
    let blank = |c: Cat, kind: &'static str| Info { cat: c, kind, desc: String::new(), weight: 0.0, sell: 0, level: 0, infusion: "", weapon: None, armor: None, spell: None, max_held: 0, max_stored: 0, quick: false, hidden: false, info: String::new(), effects: vec![], dlc: false };
    let id = param as i32;
    Some(match cat {
        C::Weapon => {
            let row = (param / 100) * 100;
            let w = repo.get::<EquipParamWeapon>(row)?;
            let (kind, c) = weapon_kind(w.wep_type());
            let level = (param % 100) as usize;
            let infusion = INFUSIONS.get(((param / 100) % 100) as usize).copied().unwrap_or("");
            let mut i = blank(c, kind);
            i.weight = w.weight();
            i.sell = w.sell_value();
            i.level = level as u8;
            i.infusion = infusion;
            i.desc = caption(fmg::WEAPON_CAPTION, id - id % 10000);
            if i.desc.is_empty() { i.desc = caption(fmg::WEAPON_CAPTION, id - id % 100); }
            let aec = repo.get::<AttackElementCorrectParam>(w.attack_element_correct_id().max(0) as u32);
            let es = |p: [bool; 5]| p;
            let elem_stat = match aec {
                Some(a) => [
                    es([a.is_strength_correct_by_physics(), a.is_dexterity_correct_by_physics(), a.is_magic_correct_by_physics(), a.is_faith_correct_by_physics(), a.is_luck_correct_by_physics()]),
                    es([a.is_strength_correct_by_magic(), a.is_dexterity_correct_by_magic(), a.is_magic_correct_by_magic(), a.is_faith_correct_by_magic(), a.is_luck_correct_by_magic()]),
                    es([a.is_strength_correct_by_fire(), a.is_dexterity_correct_by_fire(), a.is_magic_correct_by_fire(), a.is_faith_correct_by_fire(), a.is_luck_correct_by_fire()]),
                    es([a.is_strength_correct_by_thunder(), a.is_dexterity_correct_by_thunder(), a.is_magic_correct_by_thunder(), a.is_faith_correct_by_thunder(), a.is_luck_correct_by_thunder()]),
                    es([a.is_strength_correct_by_dark(), a.is_dexterity_correct_by_dark(), a.is_magic_correct_by_dark(), a.is_faith_correct_by_dark(), a.is_luck_correct_by_dark()]),
                ],
                None => [[false; 5]; 5],
            };
            let rt = w.reinforce_type_id().max(0) as u32;
            let rates: Vec<([f32; 5], [f32; 5])> = (0..=25u32).map_while(|k| repo.get::<ReinforceParamWeapon>(rt + k).map(|r| (
                [r.physics_atk_rate(), r.magic_atk_rate(), r.fire_atk_rate(), r.thunder_atk_rate(), r.dark_atk_rate()],
                [r.correct_strength_rate(), r.correct_agility_rate(), r.correct_magic_rate(), r.correct_faith_rate(), r.correct_luck_rate()],
            ))).collect();
            let hits = [(w.is_normal_attack_type(), "Standard"), (w.is_blow_attack_type(), "Strike"), (w.is_slash_attack_type(), "Slash"), (w.is_thrust_attack_type(), "Pierce")]
                .iter().filter(|h| h.0).map(|h| h.1).collect::<Vec<_>>().join(" / ");
            // Status effects: the weapon's SpEffects, shifted by the upgrade level's offsets.
            let off = repo.get::<ReinforceParamWeapon>(rt + level as u32).map(|r| [r.sp_effect_id1(), r.sp_effect_id2(), r.sp_effect_id3()]).unwrap_or([0; 3]);
            let mut status = vec![];
            for (k, id) in [w.sp_effect_behavior_id0(), w.sp_effect_behavior_id1(), w.sp_effect_behavior_id2()].into_iter().enumerate() {
                if id <= 0 { continue; }
                let Some(e) = repo.get::<SpEffectParam>((id + off[k] as i32) as u32).or_else(|| repo.get::<SpEffectParam>(id as u32)) else { continue };
                for (n, v) in [("Bleed", e.blood_attack_power()), ("Poison", e.poizon_attack_power()), ("Scarlet rot", e.disease_attack_power()), ("Frost", e.freeze_attack_power()),
                    ("Sleep", e.sleep_attack_power()), ("Madness", e.madness_attack_power()), ("Death blight", e.curse_attack_power())] {
                    if v > 0 { status.push((n, v)); }
                }
            }
            if c != Cat::Ammo || w.attack_base_physics() > 0 {
                i.weapon = Some(Weapon {
                    base: [w.attack_base_physics() as f32, w.attack_base_magic() as f32, w.attack_base_fire() as f32, w.attack_base_thunder() as f32, w.attack_base_dark() as f32],
                    scale: [w.correct_strength(), w.correct_agility(), w.correct_magic(), w.correct_faith(), w.correct_luck()],
                    req: [w.proper_strength(), w.proper_agility(), w.proper_magic(), w.proper_faith(), w.proper_luck()],
                    graph: [w.correct_type_physics(), w.correct_type_magic(), w.correct_type_fire(), w.correct_type_thunder(), w.correct_type_dark()],
                    elem_stat,
                    level: level.min(rates.len().saturating_sub(1)),
                    rates,
                    hits,
                    status,
                    guard: [w.phys_guard_cut_rate(), w.mag_guard_cut_rate(), w.fire_guard_cut_rate(), w.thun_guard_cut_rate(), w.dark_guard_cut_rate(), w.stamina_guard_def() as f32],
                    crit: 100 + w.throw_atk_rate() as i32,
                });
            }
            i
        }
        C::Protector => {
            let p = repo.get::<EquipParamProtector>(param)?;
            let (kind, c) = match p.protector_category() { 0 => ("Helm", Cat::Head), 1 => ("Chest armor", Cat::Chest), 2 => ("Gauntlets", Cat::Arms), _ => ("Leg armor", Cat::Legs) };
            let mut i = blank(c, kind);
            i.weight = p.weight();
            i.sell = p.sell_value();
            i.desc = caption(fmg::PROTECTOR_CAPTION, id);
            let a = |r: f32| (1.0 - r) * 100.0;
            i.armor = Some(Armor {
                absorb: [a(p.neutral_damage_cut_rate()), a(p.blow_damage_cut_rate()), a(p.slash_damage_cut_rate()), a(p.thrust_damage_cut_rate()),
                    a(p.magic_damage_cut_rate()), a(p.fire_damage_cut_rate()), a(p.thunder_damage_cut_rate()), a(p.dark_damage_cut_rate())],
                resist: [p.resist_poison(), p.resist_blood(), p.resist_madness(), p.resist_curse()],
                poise: p.toughness_correct_rate() * 1000.0,
            });
            i.effects = effects(repo, &[p.resident_sp_effect_id(), p.resident_sp_effect_id2(), p.resident_sp_effect_id3()]);
            i
        }
        C::Accessory => {
            let p = repo.get::<EquipParamAccessory>(param)?;
            let mut i = blank(Cat::Talisman, "Talisman");
            i.weight = p.weight();
            i.sell = p.sell_value();
            i.desc = caption(fmg::ACCESSORY_CAPTION, id);
            i.info = caption(fmg::ACCESSORY_INFO, id);
            i.effects = effects(repo, &[p.ref_id(), p.resident_sp_effect_id1(), p.resident_sp_effect_id2(), p.resident_sp_effect_id3(), p.resident_sp_effect_id4()]);
            i
        }
        C::Gem => {
            let p = repo.get::<EquipParamGem>(param)?;
            let mut i = blank(Cat::Ash, "Ash of War");
            i.sell = p.sell_value();
            i.desc = caption(fmg::GEM_CAPTION, id);
            i.info = caption(fmg::GEM_INFO, id);
            i
        }
        C::Goods => {
            let p = repo.get::<EquipParamGoods>(param)?;
            let (kind, c) = goods_kind(p.goods_type());
            let mut i = blank(c, kind);
            i.weight = p.weight();
            i.sell = p.sell_value();
            i.max_held = p.max_num();
            i.max_stored = p.max_repository_num();
            i.quick = p.is_equip();
            i.hidden = p.goods_type() == 12;
            i.desc = caption(fmg::GOODS_CAPTION, id);
            i.info = caption(fmg::GOODS_INFO, id);
            if matches!(c, Cat::Sorcery | Cat::Incantation) {
                if let Some(m) = repo.get::<Magic>(param) {
                    i.spell = Some(Spell { fp: m.mp(), stamina: m.stamina(), slots: m.slot_length(), req: [m.requirement_intellect(), m.requirement_faith(), m.requirement_luck()] });
                }
                if i.desc.is_empty() { i.desc = caption(fmg::MAGIC_CAPTION, id); }
                if i.info.is_empty() { i.info = caption(fmg::MAGIC_INFO, id); }
            }
            i
        }
        #[allow(unreachable_patterns)]
        _ => return None,
    })
}

/// Plain-language effects of SpEffect rows (talismans, armor): stats, max HP/FP/stamina, damage dealt
/// and taken, poise, resistances, discovery, runes, FP costs. Conditional parts (on charged attacks, on
/// skills) can't be told apart here; the game's own effect line says when.
fn effects(repo: &SoloParamRepository, ids: &[i32]) -> Vec<(String, bool)> {
    let mut out: Vec<(String, bool)> = vec![];
    let pct = |r: f32| ((r - 1.0) * 100.0).round() as i32;
    let rate = |r: f32| r != 0.0 && (r - 1.0).abs() > 0.004; // 0 and 1 both mean "unchanged" in these fields
    for &id in ids.iter().filter(|&&i| i > 0) {
        let Some(e) = repo.get::<SpEffectParam>(id as u32) else { continue };
        let mut add = |t: String, good: bool| if !out.iter().any(|o| o.0 == t) { out.push((t, good)); };
        for (n, v) in [("Vigor", e.add_life_force_status()), ("Mind", e.add_willpower_status()), ("Endurance", e.add_endure_status()), ("Strength", e.add_strength_status()),
            ("Dexterity", e.add_dexterity_status()), ("Intelligence", e.add_magic_status()), ("Faith", e.add_faith_status()), ("Arcane", e.add_luck_status())] {
            if v != 0 { add(format!("{n} {v:+}"), v > 0); }
        }
        for (n, r) in [("Max HP", e.max_hp_rate()), ("Max FP", e.max_mp_rate()), ("Max stamina", e.max_stamina_rate()), ("Equip load", e.equip_weight_change_rate())] {
            if rate(r) { add(format!("{n} {:+}%", pct(r)), r > 1.0); }
        }
        let full = if e.condition_hp_rate() >= 100.0 { " at full HP" } else { "" };
        let elems = ["Physical", "Magic", "Fire", "Lightning", "Holy"];
        // Damage dealt: attack rate and damage correction, per element.
        let atk = [nz(e.physics_attack_rate()) * nz(e.atk_enemy_dmg_correct_rate_physics()), nz(e.magic_attack_rate()) * nz(e.atk_enemy_dmg_correct_rate_magic()),
            nz(e.fire_attack_rate()) * nz(e.atk_enemy_dmg_correct_rate_fire()), nz(e.thunder_attack_rate()) * nz(e.atk_enemy_dmg_correct_rate_thunder()),
            nz(e.dark_attack_rate()) * nz(e.atk_enemy_dmg_correct_rate_dark())];
        if atk.iter().all(|&r| (r - atk[0]).abs() < 0.004) { if rate(atk[0]) { add(format!("Attack {:+}%{full}", pct(atk[0])), atk[0] > 1.0); } }
        else { for k in 0..5 { if rate(atk[k]) { add(format!("{} attack {:+}%{full}", elems[k], pct(atk[k])), atk[k] > 1.0); } } }
        // Damage taken (above 1 = more).
        let cut = [e.neutral_damage_cut_rate(), e.blow_damage_cut_rate(), e.slash_damage_cut_rate(), e.thrust_damage_cut_rate(), e.magic_damage_cut_rate(), e.fire_damage_cut_rate(), e.thunder_damage_cut_rate(), e.dark_damage_cut_rate()].map(nz);
        if cut.iter().all(|&r| (r - cut[0]).abs() < 0.004) { if rate(cut[0]) { add(format!("Damage taken {:+}%", pct(cut[0])), cut[0] < 1.0); } }
        else { for k in 0..8 { if rate(cut[k]) { add(format!("{} damage taken {:+}%", ABSORB[k], pct(cut[k])), cut[k] < 1.0); } } }
        let t = e.toughness_damage_cut_rate();
        if rate(t) { add(format!("Poise damage taken {:+}%", pct(t)), t < 1.0); }
        for (n, a, b) in [("Immunity", e.change_poison_resist_point(), e.change_disease_resist_point()), ("Robustness", e.change_blood_resist_point(), e.change_freeze_resist_point()),
            ("Focus", e.change_sleep_resist_point(), e.change_madness_resist_point()), ("Vitality", e.change_curse_resist_point(), 0)] {
            let v = if a.abs() >= b.abs() { a } else { b };
            if v != 0 { add(format!("{n} {v:+}"), v > 0); }
        }
        let d = e.item_drop_rate();
        if d != 0.0 && d.abs() < 10.0 { add(format!("Item discovery {:+}", (d * 100.0).round() as i32), d > 0.0); }
        if rate(e.soul_rate()) { add(format!("Runes from enemies {:+}%", pct(e.soul_rate())), e.soul_rate() > 1.0); }
        if e.stamina_recover_change_speed() != 0 { add(format!("Stamina recovery {:+}/s", e.stamina_recover_change_speed()), e.stamina_recover_change_speed() > 0); }
        for (n, r) in [("Sorcery FP cost", e.magic_consumption_rate()), ("Incantation FP cost", e.miracle_consumption_rate()), ("Skill FP cost", e.arts_consumption_rate())] {
            if rate(r) { add(format!("{n} {:+}%", pct(r)), r < 1.0); }
        }
        let slots = e.change_magic_slot() as i32;
        if slots != 0 { add(format!("Memory slots {slots:+}"), slots > 0); }
    }
    out
}

/// A rate field where 0 means "unset" (= 1).
fn nz(r: f32) -> f32 { if r == 0.0 { 1.0 } else { r } }

/// The game's scaling curve: output (as a fraction) for a stat value.
pub fn curve(g: &Graph, x: f32) -> f32 {
    let (s, v, e) = (&g[0..5], &g[5..10], &g[10..15]);
    if x <= s[0] { return v[0] / 100.0; }
    for i in 0..4 {
        if x <= s[i + 1] {
            let span = (s[i + 1] - s[i]).max(1e-3);
            let mut r = ((x - s[i]) / span).clamp(0.0, 1.0);
            r = if e[i] > 0.0 { r.powf(e[i]) } else if e[i] < 0.0 { 1.0 - (1.0 - r).powf(-e[i]) } else { r };
            return (v[i] + (v[i + 1] - v[i]) * r) / 100.0;
        }
    }
    v[4] / 100.0
}

/// Attack rating per element at an upgrade level with these stats (str, dex, int, fai, arc).
/// Unmet requirements cost 40% of the element's base instead of the stat's bonus, as in the game.
pub fn attack(w: &Weapon, level: usize, stats: [u32; 5], two_handed: bool) -> [f32; 5] {
    let mut out = [0.0; 5];
    let Some((atk, corr)) = w.rates.get(level.min(w.rates.len().saturating_sub(1))).copied().or(Some(([1.0; 5], [1.0; 5]))) else { return out };
    let Some(graphs) = graphs() else { return out };
    let mut st = stats.map(|s| s as f32);
    if two_handed { st[0] = (st[0] * 1.5).floor(); }
    for e in 0..5 {
        let b = w.base[e] * atk[e];
        if b <= 0.0 { continue; }
        let mut total = b;
        for s in 0..5 {
            if !w.elem_stat[e][s] || w.scale[s] <= 0.0 { continue; }
            let req_stat = if s == 0 && two_handed { st[0] } else { stats[s] as f32 };
            if req_stat < w.req[s] as f32 {
                total -= b * 0.4;
            } else if let Some(g) = graphs.get(&w.graph[e]) {
                total += b * w.scale[s] * corr[s] / 100.0 * curve(g, st[s]);
            }
        }
        out[e] = total.max(0.0);
    }
    out
}

/// Smithing stones to go from +`from` to +`to` (max 25 = regular, max 10 = somber), as (name, count).
pub fn upgrade_cost(max: usize, from: usize, to: usize) -> Vec<(String, u32)> {
    let mut out: Vec<(String, u32)> = vec![];
    let mut add = |n: String, k: u32| match out.iter_mut().find(|(m, _)| *m == n) { Some(e) => e.1 += k, None => out.push((n, k)) };
    for l in from..to.min(max) {
        match max {
            25 if l == 24 => add("Ancient Dragon Smithing Stone".into(), 1),
            25 => add(format!("Smithing Stone [{}]", l / 3 + 1), (l as u32 % 3 + 1) * 2),
            10 if l == 9 => add("Somber Ancient Dragon Smithing Stone".into(), 1),
            10 => add(format!("Somber Smithing Stone [{}]", l + 1), 1),
            _ => {}
        }
    }
    out
}

/// Whether an item can go in an equipment slot.
pub fn fits(slot: crate::equip::Slot, i: &Info) -> bool {
    use crate::equip::{Slot, *};
    match slot {
        Slot::Gear(n) if n <= 5 => matches!(i.cat, Cat::Weapon | Cat::Catalyst | Cat::Shield | Cat::Ranged),
        Slot::Gear(6 | 8) => i.cat == Cat::Ammo && !i.kind.contains("olt"),
        Slot::Gear(7 | 9) => i.cat == Cat::Ammo && i.kind.contains("olt"),
        Slot::Gear(HEAD) => i.cat == Cat::Head,
        Slot::Gear(CHEST) => i.cat == Cat::Chest,
        Slot::Gear(ARMS) => i.cat == Cat::Arms,
        Slot::Gear(LEGS) => i.cat == Cat::Legs,
        Slot::Gear(17..=20) => i.cat == Cat::Talisman,
        Slot::Goods(GREAT_RUNE) => i.kind == "Great Rune",
        Slot::Goods(_) => i.quick,
        _ => false,
    }
}

/// One armor piece for the optimizer.
#[derive(Clone, Copy)]
pub struct Piece { pub handle: u32, pub weight: f32, pub absorb: [f32; 8], pub poise: f32 }

/// Optimizer goals: 0..8 one damage type (ABSORB order), 8 = all types on average, 9 = poise.
pub const GOALS: [&str; 10] = ["Physical", "Strike", "Slash", "Pierce", "Magic", "Fire", "Lightning", "Holy", "All damage (average)", "Poise"];

/// Score of a set: negation stacks multiplicatively in the game (1 - product of what each piece lets through).
fn score(set: &[Option<&Piece>; 4], goal: usize) -> f32 {
    if goal == 9 { return set.iter().flatten().map(|p| p.poise).sum(); }
    let neg = |e: usize| 100.0 * (1.0 - set.iter().flatten().map(|p| 1.0 - p.absorb[e] / 100.0).product::<f32>());
    if goal < 8 { neg(goal) } else { (0..8).map(neg).sum::<f32>() / 8.0 }
}

/// Best head/chest/arms/legs set within `budget` weight (each slot may also stay empty).
/// Returns the chosen index per slot and the score.
pub fn best_armor(slots: &[Vec<Piece>; 4], budget: f32, goal: usize) -> Option<([Option<usize>; 4], f32)> {
    // Per slot keep only pieces no lighter piece beats on their own (Pareto by weight); exact for single-type
    // goals and poise, a close approximation for the average.
    let own = |p: &Piece| score(&[Some(p), None, None, None], goal);
    let cand: Vec<Vec<(usize, &Piece)>> = slots.iter().map(|v| {
        let mut c: Vec<(usize, &Piece)> = v.iter().enumerate().filter(|(_, p)| p.weight <= budget).collect();
        c.sort_by(|a, b| a.1.weight.total_cmp(&b.1.weight));
        let mut best = -1.0f32;
        c.retain(|(_, p)| { let s = own(p); if s > best + 1e-4 { best = s; true } else { false } });
        c
    }).collect();
    let opts = |k: usize| std::iter::once(None).chain(cand[k].iter().map(|x| Some(*x)));
    let mut top: Option<([Option<usize>; 4], f32, f32)> = None;
    for a in opts(0) { for b in opts(1) { for c in opts(2) { for d in opts(3) {
        let set = [a, b, c, d];
        let w: f32 = set.iter().flatten().map(|x| x.1.weight).sum();
        if w > budget + 1e-4 { continue; }
        let s = score(&set.map(|x| x.map(|y| y.1)), goal);
        // Ties go to the lighter set.
        if top.is_none_or(|t| s > t.1 + 1e-4 || ((s - t.1).abs() <= 1e-4 && w < t.2)) { top = Some((set.map(|x| x.map(|y| y.0)), s, w)); }
    }}}}
    top.map(|t| (t.0, t.1))
}

/// Letter grade for a scaling value as the game shows it.
pub fn grade(v: f32) -> &'static str {
    match v { v if v >= 175.0 => "S", v if v >= 140.0 => "A", v if v >= 90.0 => "B", v if v >= 60.0 => "C", v if v >= 25.0 => "D", v if v > 0.0 => "E", _ => "-" }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn curve_matches_linear_and_ends() {
        // Linear graph 0..100 -> 0..100%.
        let g: Graph = [0.0, 25.0, 50.0, 75.0, 100.0, 0.0, 25.0, 50.0, 75.0, 100.0, 1.0, 1.0, 1.0, 1.0, 1.0];
        assert!((curve(&g, 50.0) - 0.5).abs() < 1e-4);
        assert!((curve(&g, 150.0) - 1.0).abs() < 1e-4);
        assert!((curve(&g, 0.0)).abs() < 1e-4);
    }
    #[test]
    fn upgrade_costs() {
        assert_eq!(upgrade_cost(25, 0, 3), vec![("Smithing Stone [1]".to_string(), 12)]);
        assert_eq!(upgrade_cost(25, 24, 25), vec![("Ancient Dragon Smithing Stone".to_string(), 1)]);
        assert_eq!(upgrade_cost(10, 8, 10), vec![("Somber Smithing Stone [9]".to_string(), 1), ("Somber Ancient Dragon Smithing Stone".to_string(), 1)]);
        assert!(upgrade_cost(0, 0, 5).is_empty());
    }
    #[test]
    fn armor_optimizer_respects_budget_and_stacking() {
        let p = |h, w, phys, poise| Piece { handle: h, weight: w, absorb: [phys, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], poise };
        let slots = [vec![p(1, 5.0, 5.0, 3.0), p(2, 2.0, 3.0, 1.0)], vec![p(3, 10.0, 15.0, 20.0), p(4, 4.0, 8.0, 5.0)], vec![p(5, 3.0, 4.0, 2.0)], vec![p(6, 6.0, 7.0, 6.0)]];
        // Everything fits: all four heaviest. Negation stacks: 1 - 0.95*0.85*0.96*0.93.
        let (set, s) = best_armor(&slots, 100.0, 0).unwrap();
        assert_eq!(set, [Some(0), Some(0), Some(0), Some(0)]);
        assert!((s - 100.0 * (1.0 - 0.95 * 0.85 * 0.96 * 0.93)).abs() < 0.01);
        // Tight budget: never over it.
        let (set, _) = best_armor(&slots, 12.0, 0).unwrap();
        let w: f32 = set.iter().enumerate().filter_map(|(k, i)| i.map(|i| slots[k][i].weight)).sum();
        assert!(w <= 12.0);
        // Poise goal picks by poise.
        let (set, s) = best_armor(&slots, 16.0, 9).unwrap();
        assert!(s >= 26.0 - 1e-3, "{set:?} {s}");
    }
    #[test]
    fn grades() { assert_eq!(grade(150.0), "A"); assert_eq!(grade(10.0), "E"); assert_eq!(grade(0.0), "-"); }
}

#[cfg(test)]
mod boss_tests {
    #[test]
    fn weakness_picks_extra_damage_and_low_resist() {
        let b = super::Boss { absorb: [10.0, 10.0, -10.0, 10.0, 20.0, 0.0, 20.0, 40.0], resist: [154, 154, 154, 999, 999, 999, 999] };
        assert_eq!(b.weak(), vec!["Slash", "Poison", "Scarlet rot"]);
        let all = super::Boss { absorb: [-10.0; 8], resist: [154, 154, 120, 999, 999, 999, 999] };
        assert_eq!(all.weak(), vec!["Bleed", "Poison"]); // takes extra from everything: not distinctive
        let c = super::Boss { absorb: [10.0, 10.0, 10.0, 10.0, 20.0, 0.0, 20.0, 40.0], resist: [999; 7] };
        assert_eq!(c.weak(), vec!["Fire"]); // no extra damage: the lowest negation, if below physical
    }
}
