//! Collects enemy status data every frame (game thread) into a plain snapshot for the overlay.
use std::{collections::HashMap, sync::Mutex};

use eldenring::cs::{CSCamera, CSFeManImp, ChrIns, WorldChrMan};
use fromsoftware_shared::FromStatic;

/// Order matches CSChrResistModule: poison, rot, bleed, deathblight, frost, sleep, madness.
pub const STATUS_NAMES: [&str; 7] = ["Poison", "Scarlet Rot", "Hemorrhage", "Deathblight", "Frostbite", "Sleep", "Madness"];

#[derive(Clone, Copy, Default)]
pub struct Cam {
    pub right: [f32; 3],
    pub up: [f32; 3],
    pub fwd: [f32; 3],
    pub pos: [f32; 3],
    pub fov: f32,
    pub aspect: f32,
}

#[derive(Clone)]
pub struct Enemy {
    pub head: [f32; 3],
    /// Stance/posture damage taken, 0..1 (1 = breaks).
    pub posture: f32,
    /// Buildup 0..1 per status (1 = procs); None if the enemy is immune.
    pub status: [Option<f32>; 7],
    pub boss_slot: Option<usize>,
    /// The game's own HP tag position (raw FE coordinates) when visible.
    pub tag: Option<[f32; 2]>,
    /// The same tag one frame earlier.
    pub tag_prev: Option<[f32; 2]>,
}

#[derive(Clone)]
pub struct Popup {
    pub at: [f32; 3],
    /// The game already shows damage numbers on this enemy's own HP tag.
    pub tagged: bool,
    pub text: String,
    pub kind: PopupKind,
}

#[derive(Clone, Copy, PartialEq)]
pub enum PopupKind { Damage, BigDamage, Proc(usize), PostureBreak }

#[derive(Default, Clone)]
pub struct Snapshot {
    pub in_game: bool,
    /// Your HP as a fraction of max.
    pub hp: f32,
    pub cam: Cam,
    pub enemies: Vec<Enemy>,
    /// New popups since the overlay last drained them.
    pub popups: Vec<Popup>,
}

pub static SNAPSHOT: Mutex<Option<Snapshot>> = Mutex::new(None);

#[derive(Default)]
struct Prev { hp: i32, posture: f32, status: [f32; 7], last_seen: u64, tag: Option<[f32; 2]> }
/// Dev A/B switch: draw from last frame's tag position (the game renders its tag a frame late).
pub static TAG_LAG: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static PREV: Mutex<Option<(u64, HashMap<u64, Prev>)>> = Mutex::new(None);

/// Raw view of the (unmapped) CSChrResistModule: container slot 4.
unsafe fn resist(chr: &ChrIns) -> Option<([i32; 7], [i32; 7])> {
    let container = chr.modules.as_ptr() as *const *const u8;
    let m = unsafe { *container.add(4) };
    if m.is_null() { return None; }
    let cur = unsafe { std::ptr::read_unaligned(m.add(0x10) as *const [i32; 7]) };
    let max = unsafe { std::ptr::read_unaligned(m.add(0x2c) as *const [i32; 7]) };
    Some((cur, max))
}

fn handle_key(h: &eldenring::cs::FieldInsHandle) -> u64 {
    unsafe { std::mem::transmute_copy::<_, u64>(h) }
}

pub fn collect(range: f32, show_all: bool) {
    let mut snap = Snapshot::default();
    let (Ok(wcm), Ok(camera)) = (unsafe { WorldChrMan::instance() }, unsafe { CSCamera::instance() }) else {
        publish(snap);
        return;
    };
    let Some(player) = wcm.main_player.as_ref() else { publish(snap); return };
    // Loading screens: the world is being torn down/built; don't walk character lists.
    let load_state = unsafe { std::ptr::read_unaligned(std::ptr::from_ref(&player.chr_ins.load_state) as *const u8) };
    if load_state == 0 || player.current_block_id.area() == 0xFF || player.chr_ins.modules.data.max_hp <= 0 { publish(snap); return; }
    snap.in_game = true;
    let pd = &player.chr_ins.modules.data;
    snap.hp = pd.hp.max(0) as f32 / pd.max_hp as f32;
    let params = unsafe { eldenring::cs::SoloParamRepository::instance() }.ok();
    let c = &camera.pers_cam_1;
    let m = &c.matrix;
    snap.cam = Cam {
        right: [m.0.0, m.0.1, m.0.2],
        up: [m.1.0, m.1.1, m.1.2],
        fwd: [m.2.0, m.2.1, m.2.2],
        pos: [m.3.0, m.3.1, m.3.2],
        fov: c.fov,
        aspect: c.aspect_ratio,
    };

    // Who the game itself considers "in combat": enemy HP tags and boss bars.
    let fe = unsafe { CSFeManImp::instance() }.ok();
    let mut engaged: HashMap<u64, Option<usize>> = HashMap::new();
    let mut tags: HashMap<u64, [f32; 2]> = HashMap::new();
    if let Some(fe) = fe {
        for t in fe.enemy_chr_tag_displays.iter().filter(|t| !t.field_ins_handle.is_empty()) {
            engaged.insert(handle_key(&t.field_ins_handle), None);
            // is_visible flickers mid-fight; the tag lives (and the game draws its bar) until 1.5 s without an update.
            if t.last_update_time_delta < 1.5 { tags.insert(handle_key(&t.field_ins_handle), [t.screen_pos.0, t.screen_pos.1]); }
        }
        for (i, b) in fe.boss_health_displays.iter().enumerate().filter(|(_, b)| !b.field_ins_handle.is_empty()) {
            engaged.insert(handle_key(&b.field_ins_handle), Some(i));
        }
    }

    let mut prev_guard = PREV.lock().unwrap();
    let (frame, prev) = prev_guard.get_or_insert_with(|| (0, HashMap::new()));
    *frame += 1;
    let player_ptr = std::ptr::from_ref(&player.chr_ins);

    // NPC invaders and other phantoms are player-type characters, kept in the player set, not the distance list.
    let me = player.chr_ins.modules.physics.position;
    let mut chrs: Vec<&ChrIns> = wcm.chr_inses_by_distance.iter().take_while(|e| e.distance <= range).map(|e| unsafe { e.chr_ins.as_ref() }).collect();
    for p in wcm.player_chr_set.characters() {
        let c: &ChrIns = &p.chr_ins;
        let q = c.modules.physics.position;
        let d2 = (q.0 - me.0).powi(2) + (q.1 - me.1).powi(2) + (q.2 - me.2).powi(2);
        if d2 <= range * range && !chrs.iter().any(|x| std::ptr::eq(*x, c)) { chrs.push(c); }
    }
    for chr in chrs {
        if std::ptr::eq(chr, player_ptr) { continue; }
        let data = &chr.modules.data;
        if data.hp <= 0 || data.max_hp <= 1 { continue; }
        let key = handle_key(&chr.field_ins_handle);
        let sa = &chr.modules.super_armor;
        let posture = if sa.sa_durability_max > 0.0 { (1.0 - sa.sa_durability / sa.sa_durability_max).clamp(0.0, 1.0) } else { 0.0 };
        let mut status = [None; 7];
        if let Some((cur, max)) = unsafe { resist(chr) } {
            // NpcParam resist 999 = immune (scaled maxima can legitimately exceed 999).
            let immune: [bool; 7] = params.and_then(|r| r.get::<eldenring::cs::NpcParam>(chr.npc_param_id as u32)).map(|n| {
                [n.resist_poison(), n.resist_desease(), n.resist_blood(), n.resist_curse(), n.resist_freeze(), n.resist_sleep(), n.resist_madness()].map(|v| v >= 999)
            }).unwrap_or([false; 7]);
            for i in 0..7 {
                if max[i] > 0 && !immune[i] {
                    status[i] = Some((1.0 - cur[i] as f32 / max[i] as f32).clamp(0.0, 1.0));
                }
            }
        }
        let boss_slot = engaged.get(&key).copied().flatten();
        let hurt = data.hp < data.max_hp || posture > 0.01 || status.iter().flatten().any(|s| *s > 0.005);
        let p = &chr.modules.physics;
        let head = [p.position.0, p.position.1 + p.chr_hit_height.max(1.0) * 1.05, p.position.2];

        // Popups from frame-to-frame changes.
        let pv = prev.entry(key).or_insert_with(|| Prev { hp: data.hp, posture, status: status.map(|s| s.unwrap_or(0.0)), last_seen: *frame, tag: None });
        if *frame - pv.last_seen <= 2 {
            let dmg = pv.hp - data.hp;
            if dmg > 0 {
                let kind = if dmg as f32 >= data.max_hp as f32 * 0.15 { PopupKind::BigDamage } else { PopupKind::Damage };
                snap.popups.push(Popup { at: head, tagged: tags.contains_key(&key), text: dmg.to_string(), kind });
            }
            for i in 0..7 {
                if let Some(s) = status[i] {
                    // A proc resets buildup to zero in one frame.
                    if pv.status[i] >= 0.5 && s < 0.05 {
                        snap.popups.push(Popup { at: head, tagged: false, text: STATUS_NAMES[i].to_uppercase(), kind: PopupKind::Proc(i) });
                    }
                }
            }
            if pv.posture >= 0.6 && posture < 0.05 && sa.poise_broken_state {
                snap.popups.push(Popup { at: head, tagged: false, text: "STANCE BROKEN".into(), kind: PopupKind::PostureBreak });
            }
        }
        let tag = tags.get(&key).copied();
        let tag_prev = pv.tag.or(tag);
        *pv = Prev { hp: data.hp, posture, status: status.map(|s| s.unwrap_or(0.0)), last_seen: *frame, tag };

        if show_all || engaged.contains_key(&key) || hurt {
            snap.enemies.push(Enemy { head, posture, status, boss_slot, tag, tag_prev });
        }
    }
    let f = *frame;
    prev.retain(|_, p| f - p.last_seen < 600);
    drop(prev_guard);
    publish(snap);
}

fn publish(mut snap: Snapshot) {
    let mut g = SNAPSHOT.lock().unwrap();
    // Keep popups the overlay hasn't drained yet.
    if let Some(old) = g.as_mut() {
        let mut pending = std::mem::take(&mut old.popups);
        pending.append(&mut snap.popups);
        snap.popups = pending;
    }
    *g = Some(snap);
}

