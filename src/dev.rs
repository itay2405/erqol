//! Dev-only test harness. Active only if `erqol_dev` exists next to the DLL.
//! Reads commands from `dev_cmd.txt` (deleted once read), appends results to `dev_out.txt`.
//! Input goes into the game's own keyboard device, never the OS.
use std::{collections::VecDeque, io::Write, path::PathBuf, sync::{Mutex, atomic::Ordering}};

use eldenring::{
    cs::WorldChrMan,
    dluid::{DLUserInputManagerImpl},
};
use fromsoftware_shared::FromStatic;

struct Dev {
    dir: PathBuf,
    queue: VecDeque<String>,
    held: Vec<(u8, u32)>, // (dik, frames left)
    pressed: Vec<(bool, i32, u32)>,
    pad: Vec<(crate::vpad::XInputState, u32)>,
    hunt: u32, // frames left of auto-hunting the nearest enemy
 // synthetic controller states, frames left
 // (menu pad?, raw input code, frames left)
    wait: u32,
    frame: u64,
}

static DEV: Mutex<Option<Dev>> = Mutex::new(None);

pub fn enabled() -> bool { DEV.lock().is_ok_and(|d| d.is_some()) }

pub fn init(dir: &PathBuf) {
    if dir.join("erqol_dev").exists() {
        crate::vpad::install();
        crate::vpad::set_fake_pad(true);
        crate::vpad::install_focus();
        *DEV.lock().unwrap() = Some(Dev { dir: dir.clone(), queue: VecDeque::new(), held: vec![], pressed: vec![], pad: vec![], hunt: 0, wait: 0, frame: 0 });
        crate::log!("[dev] harness enabled");
    }
}

fn out(dev: &Dev, s: &str) {
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(dev.dir.join("dev_out.txt")) {
        let _ = writeln!(f, "[{}] {s}", dev.frame);
    }
}

/// Raw bytes of a ChrIns module by container slot index.
unsafe fn module_ptr(chr: &eldenring::cs::ChrIns, slot: usize) -> *const u8 {
    let container = chr.modules.as_ptr() as *const *const u8;
    unsafe { *container.add(slot) }
}

fn hex(p: *const u8, off: usize, n: usize) -> String {
    (0..n).map(|i| format!("{:02x}", unsafe { *p.add(off + i) })).collect::<Vec<_>>().join(" ")
}

fn f32s(p: *const u8, off: usize, n: usize) -> String {
    (0..n).map(|i| format!("{:.2}", unsafe { *(p.add(off + i * 4) as *const f32) })).collect::<Vec<_>>().join(" ")
}

fn i32s(p: *const u8, off: usize, n: usize) -> String {
    (0..n).map(|i| format!("{}", unsafe { *(p.add(off + i * 4) as *const i32) })).collect::<Vec<_>>().join(" ")
}

/// Runs right after the game's PadStep so injected presses aren't overwritten.
pub fn inject() {
    let mut g = DEV.lock().unwrap();
    let Some(dev) = g.as_mut() else { return };
    // Inject held keys every frame into the keyboard device and the multi-device the pads read.
    if let Ok(im) = unsafe { DLUserInputManagerImpl::instance_mut() } {
        if !dev.held.is_empty() || !dev.pressed.is_empty() || !dev.pad.is_empty() || dev.hunt > 0 {
            im.is_game_window_focused = true;
            im.set_foreground_pad = true;
            im.set_foreground_keyboard = true;
            im.set_foreground_mouse = true;
        }
        if let Some(kb) = im.get_keyboard_device_mut() {
            for (k, _) in dev.held.iter() {
                kb.di_keyboard_state[*k as usize] = 0x80;
                kb.set_virtual_digital_state(*k as usize, true);
                kb.initial_virtual_input_data.set_digital(*k as usize, true);
            }
        }
        if let Some(md) = im.get_virtual_multi_device_mut() {
            for (k, _) in dev.held.iter() {
                md.set_virtual_digital_state(*k as usize, true);
                md.initial_virtual_input_data.set_digital(*k as usize, true);
            }
        }
    }
    {
        let mut st = crate::vpad::XInputState::default();
        for (p, left) in dev.pad.iter_mut() {
            st.buttons |= p.buttons; st.lt = st.lt.max(p.lt); st.rt = st.rt.max(p.rt);
            if p.lx != 0 || p.ly != 0 { st.lx = p.lx; st.ly = p.ly; }
            if p.rx != 0 || p.ry != 0 { st.rx = p.rx; st.ry = p.ry; }
            *left -= 1;
        }
        dev.pad.retain(|p| p.1 > 0);
        if dev.hunt > 0 {
            dev.hunt -= 1;
            hunt_step(&mut st, dev.frame);
        }
        *crate::vpad::PAD.lock().unwrap() = st;
    }
    for (menu, code, left) in dev.pressed.iter_mut() {
        press_pad(*menu, *code);
        *left -= 1;
    }
    dev.pressed.retain(|p| p.2 > 0);
    for (_, left) in dev.held.iter_mut() {
        *left -= 1;
    }
}

pub fn tick() {
    let mut g = DEV.lock().unwrap();
    let Some(dev) = g.as_mut() else { return };
    dev.frame += 1;

    dev.held.retain(|(_, l)| *l > 0);

    if dev.frame % 20 == 0 {
        let p = dev.dir.join("dev_cmd.txt");
        if let Ok(s) = std::fs::read_to_string(&p) {
            let _ = std::fs::remove_file(&p);
            dev.queue.extend(s.lines().map(str::trim).filter(|l| !l.is_empty()).map(String::from));
        }
    }
    if dev.wait > 0 {
        dev.wait -= 1;
        return;
    }
    while let Some(cmd) = dev.queue.pop_front() {
        let a: Vec<&str> = cmd.split_whitespace().collect();
        match a[0] {
            "wait" => { dev.wait = a[1].parse().unwrap_or(60); out(dev, &cmd); return; }
            "press" => {
                let menu = a.get(1) == Some(&"menu");
                let code: i32 = a.get(2).and_then(|s| s.parse().ok()).unwrap_or(0);
                dev.pressed.push((menu, code, a.get(3).and_then(|s| s.parse().ok()).unwrap_or(4)));
                out(dev, &cmd);
            }
            // pad <buttons hex> <frames> | stick <lx> <ly> <frames> | rstick <rx> <ry> <frames>
            "pad" | "stick" | "rstick" => {
                let mut st = crate::vpad::XInputState::default();
                let num = |i: usize| a.get(i).and_then(|s| s.parse::<i32>().ok()).unwrap_or(0);
                let frames = match a[0] {
                    "pad" => { st.buttons = u16::from_str_radix(a.get(1).unwrap_or(&"0").trim_start_matches("0x"), 16).unwrap_or(0); num(2) }
                    "stick" => { st.lx = num(1) as i16; st.ly = num(2) as i16; num(3) }
                    _ => { st.rx = num(1) as i16; st.ry = num(2) as i16; num(3) }
                };
                dev.pad.push((st, frames.max(1) as u32));
                out(dev, &cmd);
            }
            // open <map|mods|quests|npcs|endings|keys|tools|bosses> | close
            "open" | "close" => {
                use crate::hotkeys::*;
                let tab = match a.get(1).copied().unwrap_or("") {
                    "map" => TAB_MAP, "mods" => TAB_MODS, "npcs" => TAB_NPCS, "endings" => TAB_ENDINGS,
                    "keys" => TAB_KEYS, "tools" => TAB_TOOLS, "cheats" => TAB_CHEATS, "gib" => TAB_GIB, "giga" => TAB_GIGA, "bosses" => TAB_BOSSES, "graces" => TAB_GRACES,
                    "items" => TAB_ITEMS, "flow" => TAB_FLOW, "choices" => TAB_CHOICES, "pins" => TAB_PINS, "storage" => TAB_STORAGE, "build" => TAB_BUILD, "collect" => TAB_COLLECT, "where" => crate::hotkeys::TAB_WHERE, x => x.parse().unwrap_or(TAB_QUESTS),
                };
                if a[0] == "open" { OPEN_TAB.store(tab, Ordering::Relaxed); }
                set_journal(a[0] == "open");
                out(dev, &cmd);
            }
            // toast <head> | <body>
            "toast" => {
                let t = a[1..].join(" ");
                let (h, b) = t.split_once('|').unwrap_or((&t, ""));
                *crate::ui::DEV_TOAST.lock().unwrap() = Some((h.trim().into(), b.trim().into()));
                out(dev, &cmd);
            }
            // wp [place name] : set (or clear) the waypoint; track <quest id> : follow/unfollow
            "wp" => { *crate::ui::DEV_WP.lock().unwrap() = Some(a[1..].join(" ")); out(dev, &cmd); }
            "track" => { *crate::ui::DEV_TRACK.lock().unwrap() = a.get(1).map(|s| s.to_string()); out(dev, &cmd); }
            // demo : toggle sample enemy/boss bars
            "demo" => {
                crate::overlay::DEMO.fetch_xor(true, Ordering::Relaxed);
                out(dev, &cmd);
            }
            // search <text...> : fill the mod manager's search box
            "search" => {
                *crate::ui::DEV_QUERY.lock().unwrap() = Some(a[1..].join(" "));
                out(dev, &cmd);
            }
            // pickbuild <build id> | pickbuild <spec number 0-4> : choose a build, or show the picker on a spec
            "pickbuild" => {
                *crate::ui::DEV_BUILD.lock().unwrap() = a.get(1).map(|s| s.to_string());
                out(dev, &cmd);
            }
            // mapzoom <metres per pixel>
            "mapat" => {
                let f = |i: usize| a.get(i).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
                *crate::ui::mapview::DEV_CENTER.lock().unwrap() = Some((f(1), f(2), f(3) as u8));
                out(dev, &cmd);
            }
            "mapzoom" => {
                let v: f32 = a.get(1).and_then(|s| s.parse().ok()).unwrap_or(2.0);
                crate::ui::mapview::DEV_ZOOM.store(v.to_bits(), Ordering::Relaxed);
                out(dev, &cmd);
            }
            // gib <item name> [qty]: add one item through the cheats' add-item path; runes <n>; giga <group index>.
            "gib" => {
                let (name, qty) = match a.last().and_then(|q| q.parse::<u32>().ok()) { Some(q) if a.len() > 2 => (a[1..a.len() - 1].join(" "), q), _ => (a[1..].join(" "), 1) };
                let r = crate::cheats::catalog().and_then(|c| c.iter().find(|x| x.name.eq_ignore_ascii_case(&name)).map(|x| { crate::cheats::give(x.id, qty, -1); format!("{:#x}", x.id) }));
                out(dev, &format!("{cmd} => {}", r.unwrap_or("not found".into())));
            }
            "runes" => { let n: i64 = a.get(1).and_then(|s| s.parse().ok()).unwrap_or(0); crate::cheats::add_runes(n); out(dev, &cmd); }
            "giga" => {
                let k: usize = a.get(1).and_then(|s| s.parse().ok()).unwrap_or(99);
                let r = crate::cheats::catalog().zip(crate::cheats::GROUPS.get(k)).map(|(c, (g, n))| {
                    let v: Vec<(u32, u32)> = c.iter().filter(|x| x.group == *g).map(|x| (x.id, 1)).collect();
                    let len = v.len(); crate::cheats::give_many(v); format!("{n}: {len}")
                });
                out(dev, &format!("{cmd} => {}", r.unwrap_or("bad group".into())));
            }
            "cheatlog" => { let m = crate::cheats::LAST.lock().unwrap().as_ref().map(|x| x.0.clone()); out(dev, &format!("{cmd} => {m:?} pending={} flags={:?}", crate::cheats::pending(), crate::cheats::flag_bytes())); }
            // cfg <key> = <toml value>: change a setting the way the mod manager does.
            "cfg" => {
                let line = cmd.trim_start_matches("cfg").trim();
                let cur = toml::to_string(&crate::cfg()).unwrap_or_default();
                let key = line.split('=').next().unwrap_or("").trim();
                let body: String = cur.lines().filter(|l| l.split('=').next().map(str::trim) != Some(key)).map(|l| format!("{l}\n")).collect();
                let r = match toml::from_str::<crate::config::Config>(&format!("{line}\n{body}")) {
                    Ok(c) => { crate::set_cfg_temp(c); "ok".to_string() }
                    Err(e) => e.to_string(),
                };
                out(dev, &format!("{cmd} => {r}"));
            }
            "flag" => {
                let r: Vec<String> = a[1..].iter().filter_map(|x| x.parse::<u32>().ok()).map(|f| format!("{f}={}", crate::world::flag(f))).collect();
                out(dev, &format!("{cmd} => {}", r.join(" ")));
            }
            "equipped" => {
                let r = crate::world::UI.lock().unwrap().as_ref().map(|d| d.items.iter().filter(|i| i.equipped.is_some())
                    .map(|i| format!("{}={} w{:.1} h{:#x}", i.equipped.unwrap(), i.name, i.info.as_ref().map_or(0.0, |x| x.weight), i.handle)).collect::<Vec<_>>().join("; ")
                    + &format!(" | max {:.1} talismans {}", d.max_load, d.talisman_slots)).unwrap_or_default();
                out(dev, &format!("{cmd} => {r}"));
            }
            "equip" => {
                // equip gear|goods <slot> <handle hex|none>
                let n: u32 = a.get(2).and_then(|s| s.parse().ok()).unwrap_or(99);
                let slot = if a.get(1) == Some(&"goods") { crate::equip::Slot::Goods(n) } else { crate::equip::Slot::Gear(n) };
                let h = a.get(3).and_then(|s| u32::from_str_radix(s.trim_start_matches("0x"), 16).ok());
                crate::equip::request(slot, h);
                out(dev, &cmd);
            }
            "item" => { let r = crate::world::explain_item(cmd.trim_start_matches("item").trim()); out(dev, &format!("{cmd} => {r}")); }
            // quest <id>: each step's state
            "quest" => {
                let ui = crate::world::UI.lock().unwrap().clone();
                let r = ui.and_then(|u| u.quests.into_iter().find(|q| Some(q.id.as_str()) == a.get(1).copied()))
                    .map(|q| q.steps.iter().map(|s| format!("[{}{}] {}", if s.done { "x" } else { " " }, if s.auto { "a" } else { "" }, s.text.chars().take(50).collect::<String>())).collect::<Vec<_>>().join(" | ") + &format!(" || back={:?}", q.back.as_ref().map(|b| (&b.0, &b.1))))
                    .unwrap_or_else(|| "no such quest".into());
                out(dev, &format!("{cmd} => {r}"));
            }
            "taglag" => { crate::status::TAG_LAG.store(a.get(1) == Some(&"1"), std::sync::atomic::Ordering::Relaxed); out(dev, &cmd); }
            "hunt" => { dev.hunt = a.get(1).and_then(|s| s.parse().ok()).unwrap_or(600); out(dev, &cmd); }
            "pkeys" => { let r = pad_keys(a.get(1) == Some(&"menu")); out(dev, &format!("{cmd} => {r}")); }
            "key" => {
                let k = u8::from_str_radix(a[1].trim_start_matches("0x"), 16).unwrap_or(0);
                dev.held.push((k, a.get(2).and_then(|s| s.parse().ok()).unwrap_or(3)));
                out(dev, &cmd);
            }
            _ => { let r = run(a.as_slice()); out(dev, &format!("{cmd} => {r}")); }
        }
    }
}

fn run(a: &[&str]) -> String {
    let Ok(wcm) = (unsafe { WorldChrMan::instance_mut() }) else { return "no WorldChrMan".into() };
    let Some(player) = wcm.main_player.as_mut() else { return "no player (not in game)".into() };
    let pgd = unsafe { player.player_game_data.as_mut() };
    match a[0] {
        "dump" => {
            let ph = &player.chr_ins.modules.physics;
            let fall = &player.chr_ins.modules.fall;
            format!(
                "pos=({:.1},{:.1},{:.1}) block={} hp={}/{} live_hp={} runes={} lvl={} fall_timer={:.2} deaths={} by={:.0}",
                ph.position.0, ph.position.1, ph.position.2, player.chr_ins.block_id,
                pgd.current_hp, pgd.current_max_hp, player.chr_ins.modules.data.hp, pgd.rune_count, pgd.level, fall.fall_timer,
                unsafe { eldenring::cs::GameDataMan::instance() }.map(|g| g.death_count).unwrap_or(0), player.block_position.y
            )
        }
        "pos" => {
            let ph = &player.chr_ins.modules.physics;
            let c = &player.chr_ins.chunk_position;
            let bp = &player.block_position;
            format!("phys=({:.2},{:.2},{:.2}) last=({:.2},{:.2},{:.2}) chunk=({:.2},{:.2},{:.2}) blockpos={bp:?} falling={} ground={}",
                ph.position.0, ph.position.1, ph.position.2, ph.last_update_position.0, ph.last_update_position.1, ph.last_update_position.2,
                c.0, c.1, c.2, ph.is_falling, ph.is_touching_ground)
        }
        "up" => {
            let m: f32 = a.get(1).and_then(|s| s.parse().ok()).unwrap_or(20.0);
            player.chr_ins.modules.physics.position.1 += m;
            player.chr_ins.modules.physics.chr_proxy_pos_update_requested = true;
            format!("raised {m}m")
        }
        // ui: which game UI elements are visible (to find menu ids for hiding our HUD).
        "ui" => match unsafe { eldenring::cs::CSMenuManImp::instance() } {
            Ok(m) => {
                let v: Vec<String> = m.ui_states.iter().enumerate().filter(|(_, s)| s.visible()).map(|(i, _)| i.to_string()).collect();
                let c: Vec<String> = m.ui_states.iter().enumerate().filter(|(_, s)| s.created() && !s.visible()).map(|(i, _)| i.to_string()).collect();
                let hud = unsafe { eldenring::cs::CSFeManImp::instance() }.map(|f| format!("{:?}", f.hud_state)).unwrap_or_default();
                format!("hud={hud} visible=[{}] created_hidden=[{}] popup={}", v.join(","), c.join(","), m.popup_menu.is_some())
            }
            Err(_) => "no CSMenuMan".into(),
        },
        "talk" => match unsafe { eldenring::cs::CSMenuManImp::instance() } {
            Ok(m) => match m.popup_menu {
                Some(p) => format!("talk_id={}", unsafe { p.as_ref() }.current_talk_id),
                None => "no popup".into(),
            },
            Err(_) => "no CSMenuMan".into(),
        },
        "resists" => format!(
            "poison={} rot={} bleed={} death={} frost={} sleep={} madness={}",
            pgd.poison_resist, pgd.rot_resist, pgd.bleed_resist, pgd.death_resist, pgd.frost_resist, pgd.sleep_resist, pgd.madness_resist
        ),
        "hp" => {
            // hp [value]: the PLAYER's HP; no value = full.
            let full = player.chr_ins.modules.data.max_hp;
            let v: i32 = a.get(1).and_then(|s| s.parse().ok()).unwrap_or(full).min(full);
            player.chr_ins.modules.data.hp = v;
            format!("hp set {v}")
        }
        // buildup <status 0-6 | posture> <fraction>: fake buildup on the nearest other character.
        "buildup" => {
            let frac: f32 = a.get(2).and_then(|s| s.parse().ok()).unwrap_or(0.5);
            let me = std::ptr::from_ref(&player.chr_ins) as usize;
            let Some(e) = wcm.chr_inses_by_distance.iter().find(|e| e.chr_ins.as_ptr() as usize != me && e.distance > 1.0) else { return "nobody near".into() };
            let chr = unsafe { &mut *e.chr_ins.as_ptr() };
            if a.get(1) == Some(&"posture") {
                let sa = &mut chr.modules.super_armor;
                sa.sa_durability = sa.sa_durability_max * (1.0 - frac);
                return format!("posture {frac} on chr at {:.1}m (max {})", e.distance, sa.sa_durability_max);
            }
            let i: usize = a.get(1).and_then(|s| s.parse().ok()).unwrap_or(2);
            let m = unsafe { module_ptr(chr, 4) } as *mut i32;
            unsafe {
                let max = *m.add(11 + i);
                *m.add(4 + i) = ((1.0 - frac) * max as f32) as i32;
                format!("status {i} -> {frac} (max {max}) on chr at {:.1}m", e.distance)
            }
        }
        "near" => {
            let me = std::ptr::from_ref(&player.chr_ins) as usize;
            wcm.chr_inses_by_distance.iter().filter(|e| e.chr_ins.as_ptr() as usize != me).take(6).map(|e| {
                let c = unsafe { e.chr_ins.as_ref() };
                format!("{:.0}m npc={} hp={}/{} team={}", e.distance, c.npc_param_id, c.modules.data.hp, c.modules.data.max_hp, c.team_type)
            }).collect::<Vec<_>>().join(" | ")
        }
        "route" => {
            // route: the current route's state and steps.
            match crate::nav::ROUTE.lock().unwrap().as_ref() {
                None => "no route".into(),
                Some(r) => format!("found={} partial={} pts={} hops={:?}", r.found, r.partial, r.pts.len(), r.hops),
            }
        }
        "goto" => {
            // goto <boss id>: angle from camera forward and horizontal distance to a boss position.
            let id: u32 = a.get(1).and_then(|v| v.parse().ok()).unwrap_or(0);
            let g = crate::world::UI.lock().unwrap();
            let Some(d) = g.as_ref() else { return "no world".into() };
            let Some(pl) = d.places.iter().find(|p| p.id == id) else { return "no place".into() };
            let (Some(t), Some(me)) = (pl.pos, d.player) else { return "no pos".into() };
            let sn = crate::status::SNAPSHOT.lock().unwrap();
            let Some(c) = sn.as_ref().map(|s| s.cam) else { return "no cam".into() };
            let dv = [t.x - me.x, t.z - me.z];
            let n = |v: [f32; 2]| { let l = (v[0] * v[0] + v[1] * v[1]).sqrt().max(1e-4); [v[0] / l, v[1] / l] };
            let (r, f) = (n([c.right[0], c.right[2]]), n([c.fwd[0], c.fwd[2]]));
            let ang = (dv[0] * r[0] + dv[1] * r[1]).atan2(dv[0] * f[0] + dv[1] * f[1]);
            format!("aim ang={ang:.3} dist={:.1} dy={:.1} {}", t.dist2d(&me), t.y - me.y, pl.name)
        }
        "aim" => {
            // Nearest living hostile: angle from camera forward (rad, + = right) and distance.
            let g = crate::status::SNAPSHOT.lock().unwrap();
            let Some(sn) = g.as_ref() else { return "no snap".into() };
            let c = sn.cam;
            let me = std::ptr::from_ref(&player.chr_ins) as usize;
            let Some(e) = wcm.chr_inses_by_distance.iter().find(|e| {
                let ch = unsafe { e.chr_ins.as_ref() };
                e.chr_ins.as_ptr() as usize != me && ch.team_type == 6 && ch.modules.data.hp > 0 && (ch.modules.physics.position.1 - player.chr_ins.modules.physics.position.1).abs() < 4.0
            }) else { return "aim none".into() };
            let ch = unsafe { e.chr_ins.as_ref() };
            let p = &ch.modules.physics.position;
            let pp = &player.chr_ins.modules.physics.position;
            let d = [p.0 - pp.0, p.2 - pp.2];
            let n = |v: [f32; 2]| { let l = (v[0] * v[0] + v[1] * v[1]).sqrt().max(1e-4); [v[0] / l, v[1] / l] };
            let (r, f) = (n([c.right[0], c.right[2]]), n([c.fwd[0], c.fwd[2]]));
            let ang = (d[0] * r[0] + d[1] * r[1]).atan2(d[0] * f[0] + d[1] * f[1]);
            format!("aim ang={ang:.3} dist={:.1} dy={:.1} hp={}/{}", e.distance, p.1 - pp.1, ch.modules.data.hp, ch.modules.data.max_hp)
        }
        "tags" => {
            use eldenring::cs::CSFeManImp;
            let Ok(fe) = (unsafe { CSFeManImp::instance() }) else { return "no fe".into() };
            let g = crate::status::SNAPSHOT.lock().unwrap();
            let Some(sn) = g.as_ref() else { return "no snap".into() };
            let mut o = String::new();
            for t in fe.enemy_chr_tag_displays.iter().filter(|t| !t.field_ins_handle.is_empty()) {
                let Some(c) = wcm.chr_ins_by_handle(&t.field_ins_handle) else { continue };
                let p = &c.modules.physics;
                let head = [p.position.0, p.position.1 + p.chr_hit_height.max(1.0) * 1.05, p.position.2];
                let mine = crate::overlay::project(&sn.cam, head, 2560.0, 1080.0);
                o += &format!("[tag screen=({:.1},{:.1},{:.1},{:.1}) mine={mine:?} head=({:.1},{:.1},{:.1}) hh={:.2}] ", t.screen_pos.0, t.screen_pos.1, t.screen_pos.2, t.screen_pos.3, head[0], head[1], head[2], p.chr_hit_height);
            }
            o
        }
        "snap" => {
            let g = crate::status::SNAPSHOT.lock().unwrap();
            let Some(sn) = g.as_ref() else { return "no snapshot".into() };
            let c = &sn.cam;
            let mut out = format!("cam pos=({:.1},{:.1},{:.1}) fwd=({:.2},{:.2},{:.2}) fov={:.3} aspect={:.3} | ", c.pos[0], c.pos[1], c.pos[2], c.fwd[0], c.fwd[1], c.fwd[2], c.fov, c.aspect);
            for e in sn.enemies.iter().take(8) {
                out += &format!("[head=({:.1},{:.1},{:.1}) post={:.2} st={:?}] ", e.head[0], e.head[1], e.head[2], e.posture, e.status.map(|s| s.map(|v| (v * 100.0) as i32)));
            }
            out
        }
        "falltimer" => {
            let v: f32 = a.get(1).and_then(|s| s.parse().ok()).unwrap_or(5.0);
            player.chr_ins.modules.fall.fall_timer = v;
            format!("fall_timer set {v}")
        }
        "fallparam" => {
            use eldenring::cs::{HitMtrlParam, SoloParamRepository};
            let on = a.get(1) != Some(&"off");
            let Ok(repo) = (unsafe { SoloParamRepository::instance_mut() }) else { return "no params".into() };
            let n = repo.rows_mut::<HitMtrlParam>().map(|(_, r)| r.set_disable_fall_damage(on)).count();
            format!("disable_fall_damage={on} on {n} rows")
        }
        // peek <slot> <offset hex> <count> [f|i|x]: raw view into ChrIns module container slot.
        "peek" => {
            let slot: usize = a.get(1).and_then(|s| s.parse().ok()).unwrap_or(4);
            let off = usize::from_str_radix(a.get(2).unwrap_or(&"0").trim_start_matches("0x"), 16).unwrap_or(0);
            let n: usize = a.get(3).and_then(|s| s.parse().ok()).unwrap_or(16);
            let p = unsafe { module_ptr(&player.chr_ins, slot) };
            match a.get(4).copied().unwrap_or("x") {
                "f" => f32s(p, off, n),
                "i" => i32s(p, off, n),
                _ => hex(p, off, n),
            }
        }
        _ => "unknown command".into(),
    }
}

fn pad(menu: bool) -> Option<&'static mut eldenring::cs::CSPad> {
    let pm = unsafe { eldenring::fd4::FD4PadManager::instance_mut() }.ok()?;
    if menu { pm.get_menu_viewer_pad_mut().map(|p| &mut **p) } else { pm.get_in_game_pad_mut().map(|p| &mut **p) }
}

/// Raw (code, group) pairs of a pad's input map; codes read as i32 (menu codes aren't in UserInputKey).
fn groups(p: &eldenring::cs::CSPad) -> Vec<(i32, [i32; 4])> {
    let map = unsafe { p.input_type_group.as_ref() };
    map.iter()
        .map(|e| {
            let raw = std::ptr::from_ref(e) as *const i32;
            (unsafe { *raw }, unsafe { [*raw.add(1), *raw.add(2), *raw.add(3), *raw.add(4)] })
        })
        .collect()
}

fn pad_keys(menu: bool) -> String {
    let Some(p) = pad(menu) else { return "no pad".into() };
    let ka = unsafe { p.key_assign.as_ref() };
    groups(p)
        .iter()
        .map(|(c, m)| format!("{c}:{:?}", m.iter().filter(|x| **x != 0 && **x != -1).map(|x| ka.get_virtual_input_index(*x)).collect::<Vec<_>>()))
        .collect::<Vec<_>>()
        .join(" ")
}

fn press_pad(menu: bool, code: i32) {
    let Some(p) = pad(menu) else { return };
    p.allow_polling = true;
    let ka = unsafe { p.key_assign.as_ref() };
    let dev = unsafe { p.pad_device.as_mut().virtual_multi_device.as_mut() };
    for (c, mapped) in groups(p) {
        if c != code { continue; }
        for m in mapped.iter().filter(|x| **x != 0 && **x != -1) {
            if let Some(v) = ka.get_virtual_input_index(*m) {
                dev.set_virtual_digital_state(v as usize, true);
            }
        }
    }
}

/// Steer the virtual stick toward the nearest hostile and swing when close.
fn hunt_step(st: &mut crate::vpad::XInputState, frame: u64) {
    let Ok(wcm) = (unsafe { WorldChrMan::instance() }) else { return };
    let Some(player) = wcm.main_player.as_ref() else { return };
    let Ok(cam) = (unsafe { eldenring::cs::CSCamera::instance() }) else { return };
    let me = std::ptr::from_ref(&player.chr_ins) as usize;
    let pp = &player.chr_ins.modules.physics.position;
    let Some((e, d)) = wcm.chr_inses_by_distance.iter().filter_map(|e| {
        let c = unsafe { e.chr_ins.as_ref() };
        (e.chr_ins.as_ptr() as usize != me && e.distance > 1.0 && c.modules.data.hp > 0 && c.team_type == 6).then_some((c, e.distance))
    }).next() else { return };
    let ep = &e.modules.physics.position;
    let (dx, dz) = (ep.0 - pp.0, ep.2 - pp.2);
    let m = &cam.pers_cam_1.matrix;
    // Camera-relative stick: x along camera right, y along camera forward (flattened).
    let (rx, rz) = (m.0.0, m.0.2);
    let (fx, fz) = (m.2.0, m.2.2);
    let sx = dx * rx + dz * rz;
    let sy = dx * fx + dz * fz;
    let len = (sx * sx + sy * sy).sqrt().max(0.001);
    if d > 2.2 {
        st.lx = (sx / len * 30000.0) as i16;
        st.ly = (sy / len * 30000.0) as i16;
    } else if frame % 40 < 4 {
        st.buttons |= 0x200; // RB: light attack
    }
}
