//! Journal (quests / bosses / graces / items / pins / tools), quest tracker, minimap and
//! waypoint arrow. Runs on the render thread; reads world::UI, sends actions to menu.rs.
use std::{collections::HashMap, sync::atomic::Ordering};

use hudhook::imgui::{self, Condition, ImColor32, Ui};
use serde::{Deserialize, Serialize};

use crate::{
    menu::{self, Action},
    quests::QuestView,
    status::Cam,
    world::{GPos, Kind, UiData},
};

const GOLD: [f32; 4] = [0.93, 0.80, 0.50, 1.0];
const DIM: [f32; 4] = [0.60, 0.58, 0.54, 1.0];
const DONE: [f32; 4] = [0.45, 0.75, 0.45, 1.0];

fn c32(c: [u8; 3], a: f32) -> ImColor32 { ImColor32::from_rgba(c[0], c[1], c[2], (a.clamp(0.0, 1.0) * 255.0) as u8) }

#[derive(Serialize, Deserialize, Clone)]
pub struct Pin { pub name: String, pub world: u8, pub x: f32, pub y: f32, pub z: f32 }

#[derive(Serialize, Deserialize, Default, Clone)]
struct CharJournal {
    #[serde(default)] tracked: Vec<String>,
    #[serde(default)] pins: Vec<Pin>,
}

#[derive(Clone)]
pub struct Waypoint { pub label: String, pub pos: GPos }

#[derive(Default)]
pub struct UiState {
    pub query: String,
    selected_quest: Option<String>,
    pub waypoint: Option<Waypoint>,
    journal: HashMap<String, CharJournal>,
    loaded: bool,
    char_name: String,
    pin_name: String,
    focus_search: bool,
    was_open: bool,
    pub minimap_zoom: f32,
}

fn journal_path() -> std::path::PathBuf { crate::DIR.get().cloned().unwrap_or_default().join("erqol_journal.toml") }

impl UiState {
    fn load(&mut self) {
        if self.loaded { return; }
        self.loaded = true;
        self.journal = std::fs::read_to_string(journal_path()).ok().and_then(|s| toml::from_str(&s).ok()).unwrap_or_default();
    }
    fn save(&self) {
        if let Ok(s) = toml::to_string(&self.journal) { let _ = std::fs::write(journal_path(), s); }
    }
    fn me(&mut self) -> &mut CharJournal { self.journal.entry(self.char_name.clone()).or_default() }
    fn tracked(&self) -> Vec<String> { self.journal.get(&self.char_name).map(|j| j.tracked.clone()).unwrap_or_default() }
    fn pins(&self) -> Vec<Pin> { self.journal.get(&self.char_name).map(|j| j.pins.clone()).unwrap_or_default() }
    fn toggle_track(&mut self, id: &str) {
        let t = &mut self.me().tracked;
        if let Some(i) = t.iter().position(|x| x == id) { t.remove(i); } else { t.push(id.to_string()); }
        self.save();
    }
}

fn matches(q: &str, fields: &[&str]) -> bool {
    let q = q.trim().to_lowercase();
    q.is_empty() || q.split_whitespace().all(|w| fields.iter().any(|f| f.to_lowercase().contains(w)))
}

fn dist_label(m: f32) -> String { if m >= 1000.0 { format!("{:.1} km", m / 1000.0) } else { format!("{m:.0} m") } }

/// Nearest discovered Site of Grace to a point (for "fast travel here first").
fn nearest_grace<'a>(d: &'a UiData, p: &GPos) -> Option<(&'a str, f32)> {
    d.places.iter()
        .filter(|g| g.kind == Kind::Grace && g.done)
        .filter_map(|g| g.pos.filter(|q| q.world == p.world).map(|q| (g.name.as_str(), q.dist2d(p))))
        .min_by(|a, b| a.1.total_cmp(&b.1))
}

/// Camera-relative 2D basis on the ground plane: (right, forward), normalised.
fn ground_basis(cam: &Cam) -> ([f32; 2], [f32; 2]) {
    let n = |v: [f32; 2]| { let l = (v[0] * v[0] + v[1] * v[1]).sqrt().max(1e-4); [v[0] / l, v[1] / l] };
    (n([cam.right[0], cam.right[2]]), n([cam.fwd[0], cam.fwd[2]]))
}

/// Active target: explicit waypoint, else next located step of the first tracked quest.
fn target(st: &UiState, d: &UiData) -> Option<Waypoint> {
    if st.waypoint.is_some() { return st.waypoint.clone(); }
    for id in st.tracked() {
        if let Some(q) = d.quests.iter().find(|q| q.id == id) {
            if let Some(s) = q.steps.iter().find(|s| !s.done && s.at.is_some()) {
                return Some(Waypoint { label: format!("{}: {}", q.name, s.at_label.clone().unwrap_or_default()), pos: s.at.unwrap() });
            }
        }
    }
    None
}

pub fn render(ui: &Ui, st: &mut UiState, cfg: &crate::config::Config, cam: Option<&Cam>, journal_open: bool) {
    let data = crate::world::UI.lock().unwrap().clone();
    let Some(d) = data.filter(|d| d.ready) else { return };
    st.load();
    st.char_name = d.char_name.clone();
    let [w, h] = ui.io().display_size;
    let s = h / 1080.0;
    let tgt = target(st, &d);

    if cfg.quest_tracker { tracker(ui, st, &d, w, s, cam, tgt.as_ref()); }
    if cfg.minimap && crate::hotkeys::minimap_visible() { if let Some(cam) = cam { minimap(ui, st, &d, cfg, w, s, cam, tgt.as_ref()); } }
    if let (Some(cam), Some(t)) = (cam, tgt.as_ref()) { world_marker(ui, &d, cam, t, w, h, s); }
    if menu::PAUSED.load(Ordering::Relaxed) && !journal_open {
        let dl = ui.get_background_draw_list();
        let txt = "PAUSED  -  F6 to resume";
        let ts = ui.calc_text_size(txt);
        let y = h * 0.12;
        dl.add_rect([w * 0.5 - ts[0] * 1.2, y - 8.0 * s], [w * 0.5 + ts[0] * 1.2, y + ts[1] + 8.0 * s], c32([0, 0, 0], 0.55)).filled(true).build();
        dl.add_text([w * 0.5 - ts[0] * 0.5, y], c32([236, 214, 160], 0.95), txt);
    }

    if journal_open {
        if !st.was_open { st.focus_search = true; }
        journal(ui, st, &d, w, h);
    }
    st.was_open = journal_open;
}

fn tracker(ui: &Ui, st: &UiState, d: &UiData, w: f32, s: f32, cam: Option<&Cam>, tgt: Option<&Waypoint>) {
    let tracked = st.tracked();
    if tracked.is_empty() && tgt.is_none() { return; }
    let dl = ui.get_background_draw_list();
    let x = w - 380.0 * s;
    let mut y = 300.0 * s;
    let line = ui.text_line_height() + 3.0 * s;
    let shadow = |p: [f32; 2], c: ImColor32, t: &str| {
        dl.add_text([p[0] + 1.5, p[1] + 1.5], c32([0, 0, 0], 0.85), t);
        dl.add_text(p, c, t);
    };
    if let (Some(t), Some(p)) = (tgt, d.player) {
        let mut label = format!("> {}  ({})", t.label, dist_label(p.dist2d(&t.pos)));
        if let Some(cam) = cam {
            let (r, f) = ground_basis(cam);
            let dv = [t.pos.x - p.x, t.pos.z - p.z];
            let ang = (dv[0] * r[0] + dv[1] * r[1]).atan2(dv[0] * f[0] + dv[1] * f[1]);
            arrow(&dl, [x - 18.0 * s, y + line * 0.5], ang, 9.0 * s, c32([255, 214, 120], 0.95));
            let dy = t.pos.y - p.y;
            if dy.abs() > 15.0 { label.push_str(if dy > 0.0 { "  ^ above" } else { "  v below" }); }
        }
        for chunk in wrap(&label, 44) { shadow([x, y], c32([255, 214, 120], 1.0), &chunk); y += line; }
        if let Some((g, dist)) = nearest_grace(d, &t.pos) {
            if dist + 50.0 < p.dist2d(&t.pos) {
                for chunk in wrap(&format!("Nearest grace to target: {g} ({})", dist_label(dist)), 46) {
                    shadow([x + 12.0 * s, y], c32([200, 190, 170], 0.9), &chunk);
                    y += line;
                }
            }
        }
        y += 6.0 * s;
    }
    for id in tracked {
        let Some(q) = d.quests.iter().find(|q| q.id == id) else { continue };
        shadow([x, y], c32([236, 214, 160], 1.0), &format!("{}  {}/{}", q.name, q.done, q.steps.len()));
        y += line;
        match q.next() {
            Some(sv) => {
                let txt = format!("- {}", sv.text);
                for chunk in wrap(&txt, 46) { shadow([x + 10.0 * s, y], c32([225, 225, 225], 0.95), &chunk); y += line; }
            }
            None => { shadow([x + 10.0 * s, y], c32([120, 200, 120], 1.0), "Complete"); y += line; }
        }
        y += 6.0 * s;
    }
}

fn wrap(t: &str, n: usize) -> Vec<String> {
    let mut out = vec![String::new()];
    for word in t.split_whitespace() {
        let cur = out.last_mut().unwrap();
        if !cur.is_empty() && cur.len() + word.len() + 1 > n { out.push(format!("  {word}")); } else {
            if !cur.is_empty() { cur.push(' '); }
            cur.push_str(word);
        }
    }
    out
}

fn arrow(dl: &imgui::DrawListMut, c: [f32; 2], ang: f32, r: f32, col: ImColor32) {
    let p = |a: f32, l: f32| [c[0] + (ang + a).sin() * l, c[1] - (ang + a).cos() * l];
    dl.add_triangle(p(0.0, r * 1.4), p(2.5, r), p(-2.5, r), col).filled(true).build();
}

#[allow(clippy::too_many_arguments)]
fn minimap(ui: &Ui, st: &mut UiState, d: &UiData, cfg: &crate::config::Config, w: f32, s: f32, cam: &Cam, tgt: Option<&Waypoint>) {
    let Some(p) = d.player else { return };
    if st.minimap_zoom <= 0.0 { st.minimap_zoom = 1.0; }
    let dl = ui.get_background_draw_list();
    let r = 110.0 * s;
    let c = [w - r - 30.0 * s, r + 30.0 * s];
    let range = cfg.minimap_range / st.minimap_zoom;
    let k = r / range;
    let (rv, fv) = ground_basis(cam);
    let to_map = |q: &GPos| -> ([f32; 2], f32) {
        let dv = [q.x - p.x, q.z - p.z];
        let sx = dv[0] * rv[0] + dv[1] * rv[1];
        let sy = dv[0] * fv[0] + dv[1] * fv[1];
        let len = (sx * sx + sy * sy).sqrt() * k;
        ([c[0] + sx * k, c[1] - sy * k], len)
    };
    dl.add_circle(c, r + 3.0 * s, c32([90, 76, 50], 0.9)).filled(true).num_segments(64).build();
    dl.add_circle(c, r, c32([16, 15, 13], 0.78)).filled(true).num_segments(64).build();
    for ring in [0.33f32, 0.66] { dl.add_circle(c, r * ring, c32([120, 110, 90], 0.18)).num_segments(48).build(); }

    let tracked = st.tracked();
    // Route: player -> remaining located steps of tracked quests, in order.
    for id in &tracked {
        if let Some(q) = d.quests.iter().find(|q| &q.id == id) {
            let mut prev = c;
            for sv in q.steps.iter().filter(|s| !s.done) {
                let Some(at) = sv.at.filter(|a| a.world == p.world) else { continue };
                let (m, len) = to_map(&at);
                let m = if len > r { [c[0] + (m[0] - c[0]) * r / len, c[1] + (m[1] - c[1]) * r / len] } else { m };
                dl.add_line(prev, m, c32([255, 214, 120], 0.55)).thickness(2.0 * s).build();
                prev = m;
                if len > r { break; }
            }
        }
    }
    for pl in &d.places {
        let Some(q) = pl.pos.filter(|q| q.world == p.world) else { continue };
        let (m, len) = to_map(&q);
        if len > r - 4.0 * s { continue; }
        match pl.kind {
            Kind::Grace => {
                let col = if pl.done { c32([255, 220, 130], 0.95) } else { c32([150, 140, 120], 0.6) };
                dl.add_circle(m, 3.2 * s, col).filled(true).build();
            }
            Kind::Boss => {
                let col = if pl.done { c32([110, 110, 110], 0.7) } else { c32([220, 50, 50], 0.95) };
                let q = 4.0 * s;
                dl.add_triangle([m[0], m[1] - q], [m[0] + q, m[1] + q], [m[0] - q, m[1] + q], col).filled(true).build();
            }
        }
    }
    for pin in st.pins() {
        let gp = GPos { world: pin.world, x: pin.x, y: pin.y, z: pin.z };
        if gp.world != p.world { continue; }
        let (m, len) = to_map(&gp);
        if len > r - 4.0 * s { continue; }
        dl.add_rect([m[0] - 3.0 * s, m[1] - 3.0 * s], [m[0] + 3.0 * s, m[1] + 3.0 * s], c32([120, 200, 255], 0.95)).filled(true).build();
    }
    if let Some(t) = tgt.filter(|t| t.pos.world == p.world) {
        let (m, len) = to_map(&t.pos);
        let m = if len > r - 6.0 * s { [c[0] + (m[0] - c[0]) * (r - 6.0 * s) / len, c[1] + (m[1] - c[1]) * (r - 6.0 * s) / len] } else { m };
        let q = 6.0 * s;
        dl.add_triangle([m[0], m[1] - q], [m[0] + q, m[1]], [m[0], m[1] + q], c32([255, 214, 120], 1.0)).filled(true).build();
        dl.add_triangle([m[0], m[1] - q], [m[0] - q, m[1]], [m[0], m[1] + q], c32([255, 214, 120], 1.0)).filled(true).build();
    }
    // Player (map is camera-up, so the player marker points up).
    arrow(&dl, c, 0.0, 6.0 * s, c32([255, 255, 255], 1.0));
    let lbl = dist_label(range);
    let ts = ui.calc_text_size(&lbl);
    dl.add_text([c[0] - ts[0] * 0.5, c[1] + r + 6.0 * s], c32([200, 190, 170], 0.85), &lbl);
}

/// Diamond over the target in the 3D view, with distance.
fn world_marker(ui: &Ui, d: &UiData, cam: &Cam, t: &Waypoint, w: f32, h: f32, s: f32) {
    let Some(p) = d.player.filter(|p| p.world == t.pos.world) else { return };
    let o = d.local_offset;
    let local = [t.pos.x - o[0], t.pos.y - o[1] + 2.0, t.pos.z - o[2]];
    let Some([x, y]) = crate::overlay::project(cam, local, w, h) else { return };
    let dl = ui.get_background_draw_list();
    let q = 9.0 * s;
    let col = c32([255, 214, 120], 0.9);
    dl.add_triangle([x, y - q], [x + q * 0.7, y], [x, y + q], col).filled(true).build();
    dl.add_triangle([x, y - q], [x - q * 0.7, y], [x, y + q], col).filled(true).build();
    let lbl = dist_label(p.dist2d(&t.pos));
    let ts = ui.calc_text_size(&lbl);
    dl.add_text([x - ts[0] * 0.5 + 1.5, y + q + 3.5], c32([0, 0, 0], 0.8), &lbl);
    dl.add_text([x - ts[0] * 0.5, y + q + 2.0], col, &lbl);
}

fn journal(ui: &Ui, st: &mut UiState, d: &UiData, w: f32, h: f32) {
    let mut open = true;
    ui.window("Journal")
        .size([980.0 * h / 1080.0, 720.0 * h / 1080.0], Condition::FirstUseEver)
        .position([w * 0.5 - 490.0 * h / 1080.0, h * 0.12], Condition::FirstUseEver)
        .collapsible(false)
        .opened(&mut open)
        .build(|| {
            ui.set_next_item_width(-1.0);
            if st.focus_search { ui.set_keyboard_focus_here(); st.focus_search = false; }
            ui.input_text("##search", &mut st.query).hint("Search quests, bosses, endings, graces, items...").build();
            let q = st.query.clone();
            let quests: Vec<&QuestView> = d.quests.iter().filter(|x| matches(&q, &[&x.name, &x.kind, &x.region, &x.summary]) || x.steps.iter().any(|s| !q.is_empty() && matches(&q, &[&s.text]))).collect();
            let bosses: Vec<_> = d.places.iter().filter(|p| p.kind == Kind::Boss && matches(&q, &[&p.name, &p.region, "boss"])).collect();
            let graces: Vec<_> = d.places.iter().filter(|p| p.kind == Kind::Grace && matches(&q, &[&p.name, "grace"])).collect();
            let items: Vec<_> = d.items.iter().filter(|i| matches(&q, &[&i.name, i.cat])).collect();
            let pins = st.pins();
            let Some(_tb) = ui.tab_bar("tabs") else { return };
            let qd = d.quests.iter().filter(|x| x.complete()).count();
            if let Some(_t) = ui.tab_item(format!("Quests ({}/{})###q", qd, d.quests.len())) { quests_tab(ui, st, d, &quests); }
            let bd = d.places.iter().filter(|p| p.kind == Kind::Boss && p.done).count();
            let bt = d.places.iter().filter(|p| p.kind == Kind::Boss).count();
            if let Some(_t) = ui.tab_item(format!("Bosses ({bd}/{bt})###b")) { places_tab(ui, st, d, &bosses, "Defeated"); }
            let gd = d.places.iter().filter(|p| p.kind == Kind::Grace && p.done).count();
            let gt = d.places.iter().filter(|p| p.kind == Kind::Grace).count();
            if let Some(_t) = ui.tab_item(format!("Graces ({gd}/{gt})###g")) { places_tab(ui, st, d, &graces, "Found"); }
            if let Some(_t) = ui.tab_item(format!("Items ({})###i", items.len())) {
                ui.child_window("items").build(|| {
                    for it in &items {
                        ui.text(&it.name);
                        ui.same_line_with_pos(360.0 * h / 1080.0);
                        ui.text_colored(DIM, format!("x{}  {}{}", it.qty, it.cat, if it.storage { "  (storage)" } else { "" }));
                    }
                    if items.is_empty() { ui.text_disabled("No matching items."); }
                });
            }
            if let Some(_t) = ui.tab_item(format!("Pins ({})###p", pins.len())) { pins_tab(ui, st, d, &pins); }
            if let Some(_t) = ui.tab_item("Tools###t") { tools_tab(ui, st); }
        });
    if !open { crate::hotkeys::set_journal(false); }
}

fn quests_tab(ui: &Ui, st: &mut UiState, d: &UiData, list: &[&QuestView]) {
    let hh = ui.content_region_avail()[1];
    let tracked = st.tracked();
    ui.child_window("qlist").size([ui.content_region_avail()[0] * 0.42, hh]).build(|| {
        let mut last_kind = "";
        for q in list {
            if q.kind != last_kind { ui.text_colored(GOLD, &q.kind); last_kind = &q.kind; }
            let mark = if q.complete() { "[done] " } else if tracked.contains(&q.id) { "* " } else { "" };
            let sel = st.selected_quest.as_deref() == Some(&q.id);
            if ui.selectable_config(format!("{mark}{}  {}/{}###{}", q.name, q.done, q.steps.len(), q.id)).selected(sel).build() {
                st.selected_quest = Some(q.id.clone());
            }
        }
        if list.is_empty() { ui.text_disabled("No matching quests."); }
    });
    ui.same_line();
    ui.child_window("qdetail").size([0.0, hh]).build(|| {
        let Some(q) = st.selected_quest.clone().and_then(|id| d.quests.iter().find(|q| q.id == id)) else {
            ui.text_disabled("Select a quest.");
            return;
        };
        ui.text_colored(GOLD, &q.name);
        ui.text_colored(DIM, format!("{} - {}", q.kind, q.region));
        if !q.summary.is_empty() { ui.text_wrapped(&q.summary); }
        let is_tracked = tracked.contains(&q.id);
        if ui.button(if is_tracked { "Untrack" } else { "Track" }) { st.toggle_track(&q.id); }
        ui.separator();
        let mut toggle = None;
        let mut go = None;
        for (i, sv) in q.steps.iter().enumerate() {
            let _id = ui.push_id_usize(i);
            let mut done = sv.done;
            if sv.auto {
                ui.text_colored(DONE, "[x]");
            } else if ui.checkbox("##d", &mut done) {
                toggle = Some(sv.key.clone());
            }
            ui.same_line();
            let col = if sv.done { DIM } else if q.next().map(|n| n.key == sv.key).unwrap_or(false) { GOLD } else { [0.9, 0.9, 0.9, 1.0] };
            {
                let _c = ui.push_style_color(imgui::StyleColor::Text, col);
                ui.text_wrapped(&sv.text);
            }
            if let (Some(at), Some(lbl)) = (sv.at, sv.at_label.as_ref()) {
                let dist = d.player.filter(|p| p.world == at.world).map(|p| format!(" ({})", dist_label(p.dist2d(&at)))).unwrap_or_default();
                ui.text_colored(DIM, format!("      @ {lbl}{dist}"));
                ui.same_line();
                if ui.small_button("Go") { go = Some(Waypoint { label: lbl.clone(), pos: at }); }
            }
        }
        ui.separator();
        ui.text_disabled("Ticked automatically from game state where possible; tick the rest yourself.");
        if let Some(k) = toggle { crate::quests::toggle_tick(&d.char_name, &k); }
        if let Some(wp) = go { st.waypoint = Some(wp); }
    });
}

fn places_tab(ui: &Ui, st: &mut UiState, d: &UiData, list: &[&crate::world::Place], done_word: &str) {
    if st.waypoint.is_some() {
        if ui.button("Clear waypoint") { st.waypoint = None; }
    }
    let mut sorted: Vec<_> = list.to_vec();
    if let Some(p) = d.player {
        sorted.sort_by(|a, b| {
            let da = a.pos.filter(|q| q.world == p.world).map(|q| q.dist2d(&p)).unwrap_or(f32::MAX);
            let db = b.pos.filter(|q| q.world == p.world).map(|q| q.dist2d(&p)).unwrap_or(f32::MAX);
            da.total_cmp(&db)
        });
    }
    ui.child_window("places").build(|| {
        for (i, pl) in sorted.iter().enumerate() {
            let _id = ui.push_id_usize(i);
            if pl.pos.is_some() && ui.small_button("Go") {
                st.waypoint = Some(Waypoint { label: pl.name.clone(), pos: pl.pos.unwrap() });
            }
            ui.same_line();
            ui.text_colored(if pl.done { DONE } else { [0.92, 0.92, 0.92, 1.0] }, &pl.name);
            ui.same_line();
            let dist = match (d.player, pl.pos) {
                (Some(p), Some(q)) if p.world == q.world => dist_label(p.dist2d(&q)),
                (_, Some(q)) => if q.world == 61 { "Realm of Shadow".into() } else { "Lands Between".into() },
                _ => String::new(),
            };
            let tag = if pl.done { format!("  {done_word}") } else { String::new() };
            ui.text_colored(DIM, format!("{}{}  {}", if pl.region.is_empty() { String::new() } else { format!("  {}", pl.region) }, tag, dist));
        }
        if sorted.is_empty() { ui.text_disabled("Nothing matches."); }
    });
}

fn pins_tab(ui: &Ui, st: &mut UiState, d: &UiData, pins: &[Pin]) {
    ui.set_next_item_width(260.0);
    ui.input_text("##pin", &mut st.pin_name).hint("Pin name").build();
    ui.same_line();
    if ui.button("Pin my location") {
        if let Some(p) = d.player {
            let name = if st.pin_name.trim().is_empty() { format!("Pin {}", pins.len() + 1) } else { st.pin_name.trim().to_string() };
            st.me().pins.push(Pin { name, world: p.world, x: p.x, y: p.y, z: p.z });
            st.pin_name.clear();
            st.save();
        }
    }
    ui.separator();
    let mut remove = None;
    for (i, pin) in pins.iter().enumerate() {
        if !matches(&st.query, &[&pin.name]) { continue; }
        let _id = ui.push_id_usize(i);
        let gp = GPos { world: pin.world, x: pin.x, y: pin.y, z: pin.z };
        if ui.small_button("Go") { st.waypoint = Some(Waypoint { label: pin.name.clone(), pos: gp }); }
        ui.same_line();
        if ui.small_button("Delete") { remove = Some(i); }
        ui.same_line();
        let dist = d.player.filter(|p| p.world == gp.world).map(|p| dist_label(p.dist2d(&gp))).unwrap_or_default();
        ui.text(format!("{}  ", pin.name));
        ui.same_line();
        ui.text_colored(DIM, dist);
    }
    if let Some(i) = remove { st.me().pins.remove(i); st.save(); }
}

fn tools_tab(ui: &Ui, st: &mut UiState) {
    let close = |a: Action| { menu::request(a); crate::hotkeys::set_journal(false); };
    ui.text_colored(GOLD, "Anywhere, any time:");
    if ui.button("Rebirth (respec attributes)") { close(Action::Respec); }
    ui.same_line();
    ui.text_disabled("No Larval Tear needed");
    if ui.button("Open storage chest") { close(Action::Storage); }
    if ui.button("Level up") { close(Action::LevelUp); }
    ui.separator();
    let mut paused = menu::PAUSED.load(Ordering::Relaxed);
    if ui.checkbox("Pause game", &mut paused) { menu::PAUSED.store(paused, Ordering::Relaxed); }
    ui.separator();
    if st.waypoint.is_some() && ui.button("Clear waypoint") { st.waypoint = None; }
    ui.text_disabled("Hotkeys: F5 journal, F6 pause, F7 minimap (+/- zoom), F8 combat overlay.");
}
