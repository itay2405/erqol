//! One-shot code patches (applied in DllMain, before the game reads them) and param tweaks.
use std::sync::Mutex;

use crate::{config::Config, patch};

/// A code patch: pattern, offset of the patched bytes, their original value, and the
/// replacement when the setting is on. Found once at boot; toggled live by `sync`.
struct Def { name: &'static str, pat: &'static str, off: isize, orig: &'static [u8], on: fn(&Config) -> Option<Vec<u8>> }

const DEFS: &[Def] = &[
    // Death handler: `mov r8b,1; mov rdx,rbx; call <drop runes + bloodstain>` -> NOP the call.
    Def { name: "no_rune_loss", pat: "b0 01 ? 8b ? e8 ? ? ? ? ? 8b ? ? ? 32 c0 ? 83 ? 28 c3", off: 5, orig: &[0xe8],
        on: |c| c.no_rune_loss.then(|| vec![0x90; 5]) },
    // Respawn fade: `test rcx,rcx; je` -> always take the zero-delay branch.
    Def { name: "fast_respawn", pat: "74 ? f3 0f 10 19", off: 0, orig: &[0x74], on: |c| c.fast_respawn.then(|| vec![0xeb]) },
    // Viewport setup: skip the 16:9 aspect clamp (`test eax,eax; je` at +0x94).
    Def { name: "ultrawide", pat: "48 c7 45 b8 fe ff ff ff 48 89 58 10 48 89 70 18 48 89 78 20 0f 29 70 c8 48 8b", off: 0x94, orig: &[0x74],
        on: |c| c.ultrawide.then(|| vec![0xeb]) },
    // Frame limiter: `mov [rbx+1c], 0x3c888889` (1/60 s) -> 1/limit.
    Def { name: "fps_limit", pat: "c7 ? ? 89 88 88 3c eb ? 89 ? 18 eb ? 89 ? 18 c7", off: 3, orig: &[0x89, 0x88, 0x88, 0x3c],
        on: |c| (c.fps_limit != 60 && c.fps_limit >= 30).then(|| (1.0f32 / c.fps_limit as f32).to_le_bytes().to_vec()) },
    // Boot sequence: `je` 60 bytes before the logo-state setup -> NOP (techiew SkipTheIntro).
    Def { name: "skip_intro_logos", pat: "c6 ? ? ? ? ? 01 ? 03 00 00 00 ? 8b ? e8 ? ? ? ? e9 ? ? ? ? ? 8d", off: -60, orig: &[0x74],
        on: |c| c.skip_intro_logos.then(|| vec![0x90, 0x90]) },
    // Camera update: drop the `movaps [rsi+150],xmm4` that writes the auto-rotate target (techiew CameraFix).
    Def { name: "camera_auto_rotate", pat: "0f 29 ? ? ? ? ? ? 0f 28 ? ? 8b ? e8 ? ? ? ? ? 0f b6 ? ? ? ? 0f 28 ? ? 8b ? e8 ? ? ? ? ? 8b ? ? 0f 28 ? ? 8b ? e8 ? ? ? ? ? 8d ? ? ? 8b ? ? 8d",
        off: 0, orig: &[0x0f, 0x29], on: |c| c.disable_camera_auto_rotate.then(|| vec![0x90; 7]) },
    // `cmp byte [rsi+331],0; je` -> always jump past the reset.
    Def { name: "camera_reset", pat: "80 ? ? ? ? ? 00 74 ? ? 8b ? e8 ? ? ? ? eb ? 0f 28 ? ? ? ? ? ? 8d", off: 7, orig: &[0x74],
        on: |c| c.disable_camera_reset.then(|| vec![0xeb]) },
    // Fullscreen mode desc RefreshRate = 60/1 -> 0/1 ("any").
    Def { name: "fullscreen_refresh", pat: "c7 ? ef 3c 00 00 00 c7 ? f3 01 00 00 00", off: 3, orig: &[0x3c, 0, 0, 0],
        on: |c| c.unlock_fullscreen_refresh.then(|| vec![0; 4]) },
];

/// Per patch: address and the full original bytes (as long as the longest replacement).
struct Site { addr: usize, orig: Vec<u8>, applied: Option<Vec<u8>> }
static SITES: Mutex<Vec<Option<Site>>> = Mutex::new(Vec::new());

/// Find every patch site (whether or not it is enabled) so settings can be toggled live.
pub fn init_patches() {
    let sites = DEFS.iter().map(|d| {
        let hits = patch::scan(d.pat);
        let [one] = hits.as_slice() else {
            crate::log!("[patch] {}: FAILED (pattern matched {} times)", d.name, hits.len());
            return None;
        };
        let addr = unsafe { one.offset(d.off) };
        let len = match d.name { "no_rune_loss" => 5, "skip_intro_logos" => 2, "camera_auto_rotate" => 7, _ => d.orig.len() };
        let orig = unsafe { std::slice::from_raw_parts(addr, len) }.to_vec();
        if !orig.starts_with(d.orig) {
            crate::log!("[patch] {}: FAILED (unexpected bytes {:02x?})", d.name, &orig);
            return None;
        }
        Some(Site { addr: addr as usize, orig, applied: None })
    }).collect();
    *SITES.lock().unwrap() = sites;
}

/// Bring every code patch in line with `cfg` (only writes what changed).
pub fn sync(cfg: &Config) {
    let mut sites = SITES.lock().unwrap();
    for (d, site) in DEFS.iter().zip(sites.iter_mut()) {
        let Some(site) = site else { continue };
        let want = (d.on)(cfg);
        if want == site.applied { continue; }
        // Off restores the whole original span the previous patch covered.
        let bytes = match &want { Some(w) => w.clone(), None => site.orig[..site.applied.as_ref().map_or(0, |a| a.len())].to_vec() };
        match unsafe { patch::poke(site.addr as *mut u8, &bytes) } {
            Ok(()) => { crate::log!("[patch] {}: {}", d.name, if want.is_some() { "on" } else { "off" }); site.applied = want; }
            Err(e) => crate::log!("[patch] {}: FAILED ({e})", d.name),
        }
    }
}

/// No fall damage / fall death. Landing damage is computed from the fall height, so while the player
/// falls (and briefly after landing) we set the character's no-death + no-damage debug bits and keep
/// the airborne timer at zero. Drops deeper than `pit_depth` are left alone so bottomless pits still
/// kill. Only bits this function set are cleared again. Call every frame.
pub fn fall_tick(pit_depth: f32) {
    use eldenring::cs::WorldChrMan;
    use fromsoftware_shared::FromStatic;
    use std::sync::Mutex;
    const BITS: u8 = 0b11; // bit 0 no death, bit 1 no damage (CSChrDataModule debug flags)
    const AFTER_LANDING: u32 = 30;
    struct Fall { top: Option<f32>, ours: bool, linger: u32 }
    static S: Mutex<Fall> = Mutex::new(Fall { top: None, ours: false, linger: 0 });
    let Ok(wcm) = (unsafe { WorldChrMan::instance_mut() }) else { return };
    let Some(player) = wcm.main_player.as_mut() else { return };
    let y = player.block_position.y;
    let m = &mut player.chr_ins.modules;
    // debug_flags is private; it sits 0x33 bytes after recoverable_hp_time (see CSChrDataModule).
    let flags = unsafe { (&mut m.data.recoverable_hp_time as *mut f32 as *mut u8).add(0x33) };
    let mut st = S.lock().unwrap();
    let airborne = m.physics.is_falling && !m.physics.is_touching_ground;
    let set = |on: bool, st: &mut Fall| unsafe {
        if on && !st.ours && *flags & BITS == 0 { *flags |= BITS; st.ours = true; }
        if !on && st.ours { *flags &= !BITS; st.ours = false; }
    };
    if airborne {
        let top = st.top.get_or_insert(y);
        if y > *top { *top = y; }
        let drop = *top - y;
        let deep = drop >= pit_depth;
        if !deep { m.fall.fall_timer = 0.0; }
        // Small drops (jumps) do no fall damage anyway; don't make jumping a free dodge.
        if drop > 5.0 || st.ours {
            st.linger = AFTER_LANDING;
            set(!deep, &mut st);
        }
    } else {
        st.top = None;
        if st.linger > 0 { st.linger -= 1; } else { set(false, &mut st); }
    }
}

/// Camera field of view (LockCamParam) and stack sizes (EquipParamGoods), scaled from the
/// originals so they can be changed live and turned off again. Returns true once params are loaded.
pub fn apply_tweaks(fov_scale: f32, stacks: u32) -> bool {
    use eldenring::cs::{EquipParamGoods, LockCamParam, SoloParamRepository};
    use fromsoftware_shared::FromStatic;
    struct Orig { fov: Vec<f32>, goods: Vec<(u32, i16, i16)> }
    static ORIG: Mutex<Option<Orig>> = Mutex::new(None);
    static APPLIED: Mutex<Option<(u32, u32)>> = Mutex::new(None);
    let Ok(repo) = (unsafe { SoloParamRepository::instance_mut() }) else { return false };
    let mut orig = ORIG.lock().unwrap();
    if orig.is_none() {
        let fov: Vec<f32> = repo.rows_mut::<LockCamParam>().map(|(_, r)| r.cam_fov_y()).collect();
        let goods: Vec<(u32, i16, i16)> = repo.rows_mut::<EquipParamGoods>().map(|(id, r)| (id, r.max_num(), r.max_repository_num())).collect();
        if fov.is_empty() || goods.is_empty() { return false; }
        *orig = Some(Orig { fov, goods });
    }
    let fov_scale = fov_scale.clamp(0.7, 1.6);
    let key = (fov_scale.to_bits(), stacks.clamp(1, 99));
    let mut applied = APPLIED.lock().unwrap();
    if *applied == Some(key) { return true; }
    let o = orig.as_ref().unwrap();
    for (i, (_, r)) in repo.rows_mut::<LockCamParam>().enumerate() {
        if let Some(f) = o.fov.get(i) { r.set_cam_fov_y((f * fov_scale).clamp(10.0, 120.0)); }
    }
    let m = key.1 as i32;
    let mut n = 0;
    for (i, (id, r)) in repo.rows_mut::<EquipParamGoods>().enumerate() {
        let Some(&(oid, num, rep)) = o.goods.get(i) else { continue };
        // Only stackables; never flasks / Physick (their charges are a separate system).
        if oid != id || num <= 1 || matches!(id, 250..=251 | 1000..=1099) { continue; }
        r.set_max_num((num as i32 * m).min(999) as i16);
        if rep > 1 { r.set_max_repository_num((rep as i32 * m).min(999) as i16); }
        n += 1;
    }
    crate::log!("[params] fov x{fov_scale:.2} on {} camera rows, stacks x{m} on {n} items", o.fov.len());
    *applied = Some(key);
    true
}

/// Floor materials' fall-damage switch; returns true once params are loaded. Originals are kept so
/// the setting can be turned off again.
pub fn apply_params(on: bool) -> bool {
    use eldenring::cs::{HitMtrlParam, SoloParamRepository};
    use fromsoftware_shared::FromStatic;
    static ORIG: Mutex<Option<Vec<bool>>> = Mutex::new(None);
    static APPLIED: Mutex<Option<bool>> = Mutex::new(None);
    let Ok(repo) = (unsafe { SoloParamRepository::instance_mut() }) else { return false };
    let mut orig = ORIG.lock().unwrap();
    if orig.is_none() {
        let v: Vec<bool> = repo.rows_mut::<HitMtrlParam>().map(|(_, r)| r.disable_fall_damage()).collect();
        if v.is_empty() { return false; } // not loaded yet
        *orig = Some(v);
    }
    let mut applied = APPLIED.lock().unwrap();
    if *applied == Some(on) { return true; }
    let o = orig.as_ref().unwrap();
    let mut n = 0;
    for (i, (_, row)) in repo.rows_mut::<HitMtrlParam>().enumerate() {
        row.set_disable_fall_damage(on || o.get(i).copied().unwrap_or(false));
        n += 1;
    }
    crate::log!("[params] no_fall_damage={on} on {n} floor materials");
    *applied = Some(on);
    true
}
