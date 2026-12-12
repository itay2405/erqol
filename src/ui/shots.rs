//! Dev check without the game: renders every mod manager page with sample data and the real fonts
//! and theme into PPM screenshots (a tiny software rasterizer for imgui's draw data).
//! Run: ERQOL_SHOTS=<dir> cargo test --release shots -- --ignored --nocapture
use super::imgui::{self, Context, DrawCmd, DrawCmdParams, TextureId};
use super::*;
use crate::world::{InvItem, Place};

fn sample() -> UiData {
    let me = GPos { world: 60, x: 3000.0, y: 100.0, z: 2500.0 };
    let place = |kind, name: &str, region: &str, dx: f32, done| Place {
        kind, id: 0, name: name.into(), region: region.into(), flag: 0, done, layer: 0, inside: 0, area: 60,
        pos: Some(GPos { x: me.x + dx, z: me.z + dx * 0.6, ..me }),
    };
    let places = vec![
        place(Kind::Grace, "The First Step", "Limgrave", 120.0, true),
        place(Kind::Grace, "Church of Elleh", "Limgrave", 340.0, true),
        place(Kind::Grace, "Gatefront", "Limgrave", 900.0, false),
        place(Kind::Grace, "Stormhill Shack", "Limgrave", 1500.0, false),
        place(Kind::Boss, "Margit, the Fell Omen", "Stormhill", 1800.0, false),
        place(Kind::Boss, "Tree Sentinel", "Limgrave", 400.0, true),
        place(Kind::Boss, "Bloodhound Knight Darriwil", "Limgrave", 2100.0, false),
        place(Kind::Item, "Golden Seed", "Limgrave", 600.0, false),
        place(Kind::Item, "Golden Seed", "Limgrave", 2600.0, true),
        place(Kind::Item, "Sacred Tear", "Limgrave", 1100.0, false),
    ];
    let (quests, choices_made, alerts, _) = crate::quests::evaluate(&places, &|_| false, "Shots");
    let item = |name: &str, raw: u32, qty: u32, storage: bool, equipped: Option<&'static str>, ash: Option<&str>| InvItem {
        name: name.into(), qty, cat: "Weapon", storage, raw, sort_id: raw, handle: raw ^ ((storage as u32) << 20) ^ qty, equipped, info: None, ash: ash.map(Into::into),
    };
    let items = vec![
        item("Longsword", 2000000, 1, false, Some("Right hand 1"), None),
        item("Longsword", 2000000, 1, false, None, None),
        item("Longsword", 2000000, 1, true, None, None),
        item("Longsword", 2000003, 1, false, None, Some("Lion's Claw")),
        item("Uchigatana", 9000000, 1, false, None, None),
        item("Crimson Tears", 0x4000_03E8, 1, false, Some("Quick item 1"), None),
        item("Smithing Stone [1]", 0x4000_2710, 12, false, None, None),
        item("Smithing Stone [1]", 0x4000_2710, 30, true, None, None),
    ];
    UiData {
        ready: true, char_name: "Shots".into(), places, quests, items, player: Some(me), level: 42, runes: 15000,
        choices_made, alerts, play_time_ms: 36_000_000, deaths: 57, base: [30, 12, 14, 16, 30, 9, 9, 9],
        stats: [16, 30, 9, 9, 9], max_load: 68.0, talisman_slots: 2, ..Default::default()
    }
}

/// Rasterize imgui's triangles into an RGB image (nearest texel, per-vertex colour, alpha blend).
fn raster(dd: &imgui::DrawData, font: &(Vec<u8>, u32, u32), w: usize, h: usize) -> Vec<u8> {
    let mut img = vec![0u8; w * h * 3];
    for (i, px) in img.chunks_mut(3).enumerate() { // the game behind the window: a dark gradient
        let y = (i / w) as f32 / h as f32;
        px.copy_from_slice(&[(40.0 + 30.0 * y) as u8, (44.0 + 20.0 * y) as u8, (38.0 + 10.0 * y) as u8]);
    }
    for list in dd.draw_lists() {
        let (vtx, idx) = (list.vtx_buffer(), list.idx_buffer());
        for cmd in list.commands() {
            let DrawCmd::Elements { count, cmd_params: DrawCmdParams { clip_rect: c, texture_id, vtx_offset, idx_offset } } = cmd else { continue };
            if texture_id != TextureId::from(1usize) { continue; }
            for t in (0..count).step_by(3) {
                let v = [0, 1, 2].map(|k| vtx[vtx_offset + idx[idx_offset + t + k] as usize]);
                let (x0, x1) = (v.iter().map(|p| p.pos[0]).fold(f32::MAX, f32::min).max(c[0]), v.iter().map(|p| p.pos[0]).fold(f32::MIN, f32::max).min(c[2]));
                let (y0, y1) = (v.iter().map(|p| p.pos[1]).fold(f32::MAX, f32::min).max(c[1]), v.iter().map(|p| p.pos[1]).fold(f32::MIN, f32::max).min(c[3]));
                let area = (v[1].pos[0] - v[0].pos[0]) * (v[2].pos[1] - v[0].pos[1]) - (v[2].pos[0] - v[0].pos[0]) * (v[1].pos[1] - v[0].pos[1]);
                if area.abs() < 1e-6 { continue; }
                for y in (y0.floor().max(0.0) as usize)..(y1.ceil().min(h as f32) as usize) {
                    for x in (x0.floor().max(0.0) as usize)..(x1.ceil().min(w as f32) as usize) {
                        let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                        let e = |a: usize, b: usize| (v[b].pos[0] - v[a].pos[0]) * (py - v[a].pos[1]) - (v[b].pos[1] - v[a].pos[1]) * (px - v[a].pos[0]);
                        let (w0, w1, w2) = (e(1, 2) / area, e(2, 0) / area, e(0, 1) / area);
                        if w0 < -1e-4 || w1 < -1e-4 || w2 < -1e-4 { continue; }
                        let lerp = |f: &dyn Fn(usize) -> f32| w0 * f(0) + w1 * f(1) + w2 * f(2);
                        let (u, vv) = (lerp(&|k| v[k].uv[0]), lerp(&|k| v[k].uv[1]));
                        let tx = ((u * font.1 as f32) as usize).min(font.1 as usize - 1);
                        let ty = ((vv * font.2 as f32) as usize).min(font.2 as usize - 1);
                        let ta = font.0[(ty * font.1 as usize + tx) * 4 + 3] as f32 / 255.0;
                        let col = |ch: usize| lerp(&|k| v[k].col[ch] as f32 / 255.0);
                        let a = col(3) * ta;
                        let o = (y * w + x) * 3;
                        for ch in 0..3 { img[o + ch] = (img[o + ch] as f32 * (1.0 - a) + col(ch) * 255.0 * a).round() as u8; }
                    }
                }
            }
        }
    }
    img
}

#[test]
#[ignore]
fn shots() {
    use crate::hotkeys::*;
    let out = std::path::PathBuf::from(std::env::var("ERQOL_SHOTS").expect("set ERQOL_SHOTS to an output folder"));
    let _ = crate::DIR.set(out.clone()); // keep the view/journal files out of the repo
    let mut ctx = Context::create();
    ctx.set_ini_filename(None);
    let face = std::env::var("ERQOL_FACE").unwrap_or("Inter".into());
    crate::overlay::load_all(&mut ctx, &face, &face);
    crate::overlay::theme(&mut ctx);
    let font = { let t = ctx.fonts().build_rgba32_texture(); (t.data.to_vec(), t.width, t.height) };
    ctx.fonts().tex_id = TextureId::from(1usize);
    let (w, h) = (1920usize, 1080usize);
    let d = sample();
    let mut st = UiState::default();
    st.loaded = true;
    let pages = [("home", TAB_HOME), ("where", TAB_WHERE), ("map", TAB_MAP), ("bosses", TAB_BOSSES), ("graces", TAB_GRACES), ("collect", TAB_COLLECT), ("items", TAB_ITEMS), ("pins", TAB_PINS),
        ("quests", TAB_QUESTS), ("npcs", TAB_NPCS), ("choices", TAB_CHOICES), ("endings", TAB_ENDINGS), ("flow", TAB_FLOW),
        ("storage", TAB_STORAGE), ("equip", TAB_EQUIP), ("loadouts", TAB_LOADOUTS), ("optimizer", TAB_OPTIMIZER), ("build", TAB_BUILD), ("tools", TAB_TOOLS),
        ("cheats", TAB_CHEATS), ("cheatworld", TAB_CHEAT_WORLD), ("gib", TAB_GIB), ("giga", TAB_GIGA), ("gigadlc", TAB_CHEAT_DLC),
        ("interface", TAB_INTERFACE), ("hud", TAB_HUD), ("mods", TAB_MODS), ("display", TAB_DISPLAY), ("keys", TAB_KEYS), ("setup", TAB_SETUP),
        ("wiz0", 200), ("wiz1", 201), ("wiz2", 202), ("wiz3", 203), ("wiz4", 204)];
    let _ = crate::CONFIG.set(std::sync::RwLock::new(crate::config::Config::default()));
    // Every page at the default text size (21), then a few at 17 (the layout must follow).
    let big = [("hud_off", TAB_HUD), ("npcs_17", TAB_NPCS), ("storage_17", TAB_STORAGE), ("hud_17", TAB_HUD), ("home_17", TAB_HOME)];
    for (name, id) in pages.into_iter().chain(big) {
        if name == "hud_off" { let mut c = crate::CONFIG.get().unwrap().write().unwrap(); c.minimap = false; c.status_overlay = false; }
        if name.ends_with("_17") { let mut c = crate::CONFIG.get().unwrap().write().unwrap(); *c = crate::config::Config::default(); c.ui_font_size = 17.0; }
        if id >= 200 { st.wizard = Some(id - 200); } else { st.wizard = None; st.page = id; }
        if id == TAB_ITEMS { st.query = "golden seed".into(); } else { st.query.clear(); }
        let mut img = vec![];
        for _ in 0..4 {
            ctx.io_mut().display_size = [w as f32, h as f32];
            ctx.io_mut().delta_time = 1.0 / 60.0;
            let ui = ctx.new_frame();
            journal(ui, &mut st, &d, w as f32, h as f32, None, None);
            img = raster(ctx.render(), &font, w, h);
        }
        // Just showing a setup page must never change a setting (only clicks may).
        if id >= 200 { assert!(*crate::CONFIG.get().unwrap().read().unwrap() == crate::config::Config::default(), "{name} changed the config"); }
        let mut f = format!("P6 {w} {h} 255\n").into_bytes();
        f.extend(img);
        std::fs::write(out.join(format!("{name}.ppm")), f).unwrap();
        println!("{name}");
    }
}
