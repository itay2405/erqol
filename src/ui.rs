//! Journal (quests / bosses / graces / items / pins / tools), quest tracker, minimap and
//! waypoint arrow. Runs on the render thread; reads world::UI, sends actions to menu.rs.
use std::{collections::HashMap, sync::atomic::Ordering};

mod flow;
mod guide;
pub mod hud;
pub mod mapview;
mod settings;
mod cheats;
mod storage;
mod gear;
mod build;
mod collect;
mod howto;
mod whereto;
#[cfg(test)]
mod shots;

use hudhook::imgui::{self, Condition, ImColor32, Ui};
use serde::{Deserialize, Serialize};
use fromsoftware_shared::FromStatic;

use crate::{
    menu::{self, Action},
    quests::QuestView,
    status::Cam,
    world::{GPos, Kind, UiData},
};

const GOLD: [f32; 4] = [0.90, 0.76, 0.48, 1.0];
const DIM: [f32; 4] = [0.58, 0.58, 0.61, 1.0];
const DONE: [f32; 4] = [0.50, 0.78, 0.52, 1.0];
const TEXT: [f32; 4] = [0.92, 0.91, 0.89, 1.0];

/// Text sizes offered in Settings (pixels at 1080p).
pub const FONT_SIZES: [f32; 7] = [14.0, 15.0, 16.0, 17.0, 19.0, 21.0, 24.0];

thread_local! {
    /// Mod manager fonts per size (body, semibold, title), loaded by the overlay; render thread only.
    pub static FONTS: std::cell::RefCell<Vec<[Option<imgui::FontId>; 3]>> = const { std::cell::RefCell::new(Vec::new()) };
    /// The menu face's size factor (overlay::width_k), set when the fonts load.
    pub static FONT_K: std::cell::Cell<f32> = const { std::cell::Cell::new(1.0) };
}

/// The fonts for the size picked in Settings (body, semibold, title).
pub(crate) fn fonts() -> [Option<imgui::FontId>; 3] {
    let want = crate::cfg().ui_font_size;
    let i = FONT_SIZES.iter().enumerate().min_by(|a, b| (a.1 - want).abs().total_cmp(&(b.1 - want).abs())).map_or(3, |x| x.0);
    FONTS.with(|f| f.borrow().get(i).copied().unwrap_or([None; 3]))
}

/// Layout unit: 1.0 at the default 17 px text, so sizes and widths grow with the font.
/// Layout unit: 1.0 at the 17 px text size (nominal: faces are scaled to Segoe UI widths, see overlay::width_k).
pub(crate) fn em(ui: &Ui) -> f32 { ui.current_font_size() / (17.0 * FONT_K.with(|k| k.get())) }

/// Text in the semibold font (section headings inside a page).
pub(crate) fn heading(ui: &Ui, t: &str) {
    let _f = fonts()[1].map(|f| ui.push_font(f));
    ui.text(t);
}

/// Segmented control (one row of joined buttons); returns the index clicked, if it changed.
pub(crate) fn seg(ui: &Ui, id: &str, labels: &[&str], cur: usize) -> Option<usize> {
    use imgui::StyleColor as C;
    let _i = ui.push_id(id);
    let _v = ui.push_style_var(imgui::StyleVar::ItemSpacing([2.0, 0.0]));
    let mut hit = None;
    for (k, n) in labels.iter().enumerate() {
        if k > 0 { ui.same_line(); }
        let on = k == cur;
        let _c = on.then(|| (ui.push_style_color(C::Button, [0.86, 0.72, 0.45, 0.22]), ui.push_style_color(C::ButtonHovered, [0.86, 0.72, 0.45, 0.28]), ui.push_style_color(C::Text, GOLD)));
        let _d = (!on).then(|| ui.push_style_color(C::Text, DIM));
        if ui.button(n) && !on { hit = Some(k); }
    }
    hit
}

/// A quiet "?" that explains on hover: help that used to be a paragraph on the page.
pub(crate) fn help(ui: &Ui, t: &str) {
    ui.same_line_with_spacing(0.0, 8.0 * em(ui));
    let _f = fonts()[0].map(|f| ui.push_font(f));
    ui.text_colored([0.45, 0.45, 0.5, 1.0], "\u{e946}");
    if ui.is_item_hovered() { tip(ui, t); }
}

/// Underline tabs (sub-pages of a page): returns the index clicked, if it changed.
pub(crate) fn tabs(ui: &Ui, labels: &[&str], cur: usize) -> Option<usize> {
    let e = em(ui);
    let dl = ui.get_window_draw_list();
    let x0 = ui.cursor_screen_pos()[0];
    let mut hit = None;
    let mut bottom = 0.0;
    for (k, n) in labels.iter().enumerate() {
        if k > 0 { ui.same_line_with_spacing(0.0, 22.0 * e); }
        let p = ui.cursor_screen_pos();
        let ts = ui.calc_text_size(n);
        let hgt = ts[1] + 12.0 * e;
        if ui.invisible_button(format!("##tab{k}{n}"), [ts[0], hgt]) && k != cur { hit = Some(k); }
        let hov = ui.is_item_hovered();
        let col = if k == cur { ImColor32::from_rgb(240, 226, 196) } else if hov { ImColor32::from_rgb(220, 220, 226) } else { ImColor32::from_rgb(140, 140, 150) };
        dl.add_text([p[0], p[1] + 2.0 * e], col, n);
        bottom = p[1] + hgt;
        if k == cur { dl.add_rect([p[0], bottom - 2.0 * e], [p[0] + ts[0], bottom], ImColor32::from_rgb(230, 194, 122)).filled(true).rounding(1.0).build(); }
    }
    let x1 = ui.window_pos()[0] + ui.window_content_region_max()[0];
    dl.add_line([x0, bottom], [x1, bottom], ImColor32::from_rgba(255, 255, 255, 18)).build();
    hit
}

/// Elegant vertical divider between two side-by-side panels: call between them instead of
/// same_line. A hairline that fades out at both ends, in a gutter.
pub(crate) fn vdiv(ui: &Ui, h: f32) {
    let e = em(ui);
    ui.same_line_with_spacing(0.0, 0.0);
    let p = ui.cursor_screen_pos();
    let x = p[0] + 14.0 * e;
    let dl = ui.get_window_draw_list();
    let (on, off) = (ImColor32::from_rgba(255, 255, 255, 26), ImColor32::from_rgba(255, 255, 255, 0));
    let f = (h * 0.12).min(60.0);
    dl.add_rect_filled_multicolor([x, p[1]], [x + 1.0, p[1] + f], off, off, on, on);
    dl.add_rect([x, p[1] + f], [x + 1.0, p[1] + h - f], on).filled(true).build();
    dl.add_rect_filled_multicolor([x, p[1] + h - f], [x + 1.0, p[1] + h], on, on, off, off);
    ui.dummy([28.0 * e, h]);
    ui.same_line_with_spacing(0.0, 0.0);
}

/// Table columns, (name, width): above 1 a fixed width in pixels at 17 px text, else a stretch
/// weight. Then a quiet header row (small caps, dim, no fill).
pub(crate) fn head(ui: &Ui, cols: &[(&str, f32)]) {
    let e = em(ui);
    for (n, w) in cols {
        let fixed = *w > 1.0;
        let flags = if fixed { imgui::TableColumnFlags::WIDTH_FIXED } else { imgui::TableColumnFlags::WIDTH_STRETCH };
        ui.table_setup_column_with(imgui::TableColumnSetup { flags, init_width_or_weight: if fixed { w * e } else { *w }, ..imgui::TableColumnSetup::new(*n) });
    }
    ui.table_next_row_with_flags(imgui::TableRowFlags::HEADERS);
    for (n, _) in cols {
        ui.table_next_column();
        let _f = fonts()[1].map(|f| ui.push_font(f));
        ui.text_colored([0.56, 0.56, 0.6, 1.0], n.to_uppercase());
    }
}

/// Colour of the Shadow of the Erdtree tag.
pub(crate) const DLC_COL: [f32; 4] = [0.66, 0.6, 0.98, 1.0];

/// Small "DLC" pill drawn at a screen position (after text that was already laid out); returns its width.
pub(crate) fn dlc_at(ui: &Ui, dl: &imgui::DrawListMut, p: [f32; 2]) -> f32 {
    // `p` is the top of a text line: the pill is centred on that line, its label in the smallest bold font.
    let e = em(ui);
    let lh = ui.text_line_height();
    let small = FONTS.with(|f| f.borrow().first().and_then(|x| x[1]));
    let _f = small.map(|f| ui.push_font(f));
    let ts = ui.calc_text_size("DLC");
    let (pw, ph) = ((ts[0] + 10.0 * e).round(), (ts[1] + 1.0 * e).round());
    let y = (p[1] + (lh - ph) * 0.5).round();
    let c = |a: f32| ImColor32::from_rgba_f32s(DLC_COL[0], DLC_COL[1], DLC_COL[2], a);
    dl.add_rect([p[0], y], [p[0] + pw, y + ph], c(0.16)).filled(true).rounding(4.0 * e).build();
    dl.add_text([(p[0] + (pw - ts[0]) * 0.5).round(), (y + (ph - ts[1]) * 0.5).round()], c(1.0), "DLC");
    pw
}

/// "DLC" pill on the current line, after what was just drawn.
pub(crate) fn dlc_tag(ui: &Ui) {
    ui.same_line_with_spacing(0.0, 8.0 * em(ui));
    let p = ui.cursor_screen_pos();
    let w = dlc_at(ui, &ui.get_window_draw_list(), p);
    ui.dummy([w, ui.text_line_height()]);
}

/// Centred empty state for a panel: a large dim icon over one quiet line.
pub(crate) fn empty(ui: &Ui, icon: &str, text: &str) {
    let avail = ui.content_region_avail();
    let p = ui.cursor_pos();
    let (it, tt) = ({ let _f = fonts()[2].map(|f| ui.push_font(f)); ui.calc_text_size(icon) }, ui.calc_text_size(text));
    let top = p[1] + (avail[1] * 0.4 - it[1]).max(8.0);
    ui.set_cursor_pos([p[0] + (avail[0] - it[0]) * 0.5, top]);
    { let _f = fonts()[2].map(|f| ui.push_font(f)); ui.text_colored([0.38, 0.38, 0.42, 1.0], icon); }
    ui.set_cursor_pos([p[0] + ((avail[0] - tt[0]) * 0.5).max(0.0), ui.cursor_pos()[1] + 4.0 * em(ui)]);
    ui.text_disabled(text);
}

/// Small rounded status pill.
pub(crate) fn badge(ui: &Ui, t: &str, col: [f32; 4]) {
    let e = em(ui);
    let ts = ui.calc_text_size(t);
    let p = ui.cursor_screen_pos();
    let (pw, ph) = (ts[0] + 14.0 * e, ts[1] + 2.0 * e);
    let c = |a: f32| ImColor32::from_rgba_f32s(col[0], col[1], col[2], a);
    let dl = ui.get_window_draw_list();
    dl.add_rect(p, [p[0] + pw, p[1] + ph], c(0.14)).filled(true).rounding(ph * 0.5).build();
    dl.add_text([p[0] + 7.0 * e, p[1] + 1.0 * e], c(1.0), t);
    ui.dummy([pw, ph]);
}

/// Wrapped tooltip.
pub(crate) fn tip(ui: &Ui, t: &str) {
    ui.tooltip(|| { let _w = ui.push_text_wrap_pos_with_pos(ui.current_font_size() * 28.0); ui.text(t); });
}

/// Right-align the next widget of width `w` on the current line.
pub(crate) fn align_right(ui: &Ui, w: f32) {
    ui.same_line();
    let x = ui.window_content_region_max()[0] - w;
    if x > ui.cursor_pos()[0] { ui.set_cursor_pos([x, ui.cursor_pos()[1]]); }
}

fn c32(c: [u8; 3], a: f32) -> ImColor32 { ImColor32::from_rgba(c[0], c[1], c[2], (a.clamp(0.0, 1.0) * 255.0) as u8) }

#[derive(Serialize, Deserialize, Clone)]
pub struct Pin {
    pub name: String, pub world: u8, pub x: f32, pub y: f32, pub z: f32,
    /// Map art layer (0 Lands Between, 1 underground, 2 Realm of Shadow).
    #[serde(default)] pub layer: u8,
}

#[derive(Serialize, Deserialize, Default, Clone)]
struct CharJournal {
    #[serde(default)] tracked: Vec<String>,
    #[serde(default)] pins: Vec<Pin>,
    /// Your picks at split points (choice id -> option index), before you make them in game.
    #[serde(default)] plans: HashMap<String, usize>,
    /// Deaths at each boss you haven't beaten yet (GameAreaParam id -> tries).
    #[serde(default)] tries: HashMap<u32, u32>,
}

#[derive(Clone)]
pub struct Waypoint { pub label: String, pub pos: GPos }

/// Dev harness: text to put in the search box.
pub static DEV_QUERY: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
/// Dev harness: a build to choose, or a spec number to show in the build picker.
pub static DEV_BUILD: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
/// Dev harness: a notification to show (head, body).
pub static DEV_TOAST: std::sync::Mutex<Option<(String, String)>> = std::sync::Mutex::new(None);
/// Dev harness: "wp <place>" / "wp" (clear) and "track <quest id>".
pub static DEV_WP: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
pub static DEV_TRACK: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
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
    /// The search box had keyboard focus last frame.
    search_active: bool,
    /// Bumped to drop the search box's focus (a new ID), so text set from outside shows.
    search_gen: u32,
    was_open: bool,
    view: View,
    /// 0 in progress, 1 not started, 2 completed, 3 all.
    quest_filter: u8,
    /// Step keys seen done, to announce new progress (None until the first evaluation).
    seen_done: Option<(String, std::collections::HashSet<String>)>,
    toasts: Vec<(String, String, f64)>, // quest, step, time shown
    map: mapview::MapState,
    /// Key-bindings tab: index of the binding waiting for a key press.
    binding: Option<usize>,
    /// Bosses/graces tabs: hide defeated / found.
    hide_done: bool,
    /// Pin being renamed (index, text).
    rename: Option<(usize, String)>,
    /// Quests seen started / finished, to auto-follow new ones and drop finished ones.
    seen_started: Option<(String, std::collections::HashSet<String>)>,
    /// When each choice warning was first shown this session (full box for 15 s, then one line).
    banner_since: HashMap<String, f64>,
    flow: flow::FlowState,
    build: build::BuildState,
    nav: crate::nav::Tracker,
    storage: storage::StorageState,
    /// Mod manager page (a TAB_* id), kept while the game runs.
    page: u8,
    walk: AutoWalk,
    /// Mod manager window position after you drag it by its header.
    win_pos: Option<[f32; 2]>,
    /// Death counter and position last frame (a rise means you died there).
    last_deaths: Option<u32>,
    last_pos: Option<GPos>,
    /// This session: start time (ms played), deaths and bosses beaten at the start, runes earned.
    session: Option<(u32, u32, usize)>,
    session_char: String,
    last_runes: u32,
    session_runes: u64,
}

/// Where the guidance points right now: along the walking route when there is one, else straight.
struct Aim { pos: GPos, dist: f32, note: Option<String>, /// You're at the spot the note is about (auto-walk hands over).
    act: bool, route: Option<std::sync::Arc<crate::nav::Route>>, next: usize }

fn aim(d: &UiData, t: &Waypoint) -> Option<Aim> {
    let p = d.player.filter(|p| p.world == t.pos.world)?;
    let straight = Aim { pos: t.pos, dist: p.dist2d(&t.pos), note: None, act: false, route: None, next: 0 };
    let Some(r) = crate::nav::route_to(&t.pos) else { return Some(straight) };
    let Some((pos, mut dist, next)) = crate::nav::progress(&r, &p) else { return Some(straight) };
    let mut note = None;
    let mut act = false;
    if r.partial {
        let end = r.pts[r.pts.len() - 1];
        dist += end.dist2d(&t.pos);
        if p.dist2d(&end) < 30.0 { note = Some("No known way on foot from here: look for a lift, ladder or portal".to_string()); act = true; }
    }
    // A lift, ladder, drop or a way you found before is next on the route: say what to do there.
    if let Some(k) = (next.max(1)..r.pts.len()).find(|&k| r.hops[k].stops() || (r.hops[k].special() && r.pts[k - 1].dist2d(&p) < 25.0)) {
        let (a, b) = (r.pts[k - 1], r.pts[k]);
        let d = a.dist2d(&p);
        let verb = r.hops[k].verb(b.y > a.y);
        if d < 25.0 { note = Some(verb.to_string()); act = r.hops[k].stops(); }
        else if d < 150.0 && r.hops[k].stops() { note = Some(format!("{verb} in {}", dist_label(d))); }
    }
    Some(Aim { pos, dist, note, act, route: Some(r), next })
}

/// Auto-walk state: steering along the route with the left stick of erqol's virtual pad.
#[derive(Default)]
struct AutoWalk { steering: bool, last: Option<(GPos, f64)>, stuck: u8, jump_until: f64 }

/// Minimap size/zoom the player picked; kept across sessions in erqol_view.toml.
#[derive(Serialize, Deserialize, Clone, Copy, Default, PartialEq)]
struct View { minimap_size: f32, minimap_zoom: f32, /// Last mod manager page.
    #[serde(default)] page: u8 }

fn view_path() -> std::path::PathBuf { crate::DIR.get().cloned().unwrap_or_default().join("erqol_view.toml") }

/// Minimap radius limits: pixels at 1080p and metres shown.
const SIZE_MIN: f32 = 90.0;
const SIZE_MAX: f32 = 420.0;
const RANGE_MIN: f32 = 40.0;
const RANGE_MAX: f32 = 1200.0;

fn journal_path() -> std::path::PathBuf { crate::DIR.get().cloned().unwrap_or_default().join("erqol_journal.toml") }

impl UiState {
    fn load(&mut self) {
        if self.loaded { return; }
        self.loaded = true;
        self.journal = std::fs::read_to_string(journal_path()).ok().and_then(|s| toml::from_str(&s).ok()).unwrap_or_default();
        self.view = std::fs::read_to_string(view_path()).ok().and_then(|s| toml::from_str(&s).ok()).unwrap_or_default();
    }
    fn save_view(&self) {
        if let Ok(s) = toml::to_string(&self.view) { let _ = std::fs::write(view_path(), s); }
    }
    /// Apply hotkey steps and keep size/zoom in range.
    fn update_view(&mut self, cfg: &crate::config::Config) {
        let before = self.view;
        let v = &mut self.view;
        if v.minimap_size <= 0.0 { v.minimap_size = cfg.minimap_size; }
        if v.minimap_zoom <= 0.0 { v.minimap_zoom = 1.0; }
        let z = crate::hotkeys::ZOOM.swap(0, Ordering::Relaxed);
        let r = crate::hotkeys::RESIZE.swap(0, Ordering::Relaxed);
        v.minimap_zoom *= 1.4f32.powi(z);
        v.minimap_size += 30.0 * r as f32;
        v.minimap_size = v.minimap_size.clamp(SIZE_MIN, SIZE_MAX);
        let base = cfg.minimap_range.max(1.0);
        v.minimap_zoom = v.minimap_zoom.clamp(base / RANGE_MAX, base / RANGE_MIN);
        if before != self.view && before.minimap_size > 0.0 { self.save_view(); }
    }
    fn save(&self) {
        if let Ok(s) = toml::to_string(&self.journal) { let _ = std::fs::write(journal_path(), s); }
    }
    fn me(&mut self) -> &mut CharJournal { self.journal.entry(self.char_name.clone()).or_default() }
    fn tracked(&self) -> Vec<String> { self.journal.get(&self.char_name).map(|j| j.tracked.clone()).unwrap_or_default() }
    fn plans(&self) -> HashMap<String, usize> { self.journal.get(&self.char_name).map(|j| j.plans.clone()).unwrap_or_default() }
    fn set_plan(&mut self, choice: &str, opt: Option<usize>) {
        match opt { Some(i) => { self.me().plans.insert(choice.to_string(), i); } None => { self.me().plans.remove(choice); } }
        self.save();
    }
    fn pins(&self) -> Vec<Pin> { self.journal.get(&self.char_name).map(|j| j.pins.clone()).unwrap_or_default() }
    fn toggle_track(&mut self, id: &str) {
        let t = &mut self.me().tracked;
        if let Some(i) = t.iter().position(|x| x == id) { t.remove(i); } else { t.push(id.to_string()); }
        self.save();
    }
    /// Move a tracked quest up (-1) or down (+1); the first one drives the waypoint and route.
    fn move_track(&mut self, id: &str, by: i32) {
        let t = &mut self.me().tracked;
        if let Some(i) = t.iter().position(|x| x == id) {
            let j = (i as i32 + by).clamp(0, t.len() as i32 - 1) as usize;
            t.swap(i, j);
            self.save();
        }
    }
}

fn matches(q: &str, fields: &[&str]) -> bool {
    let q = q.trim().to_lowercase();
    q.is_empty() || q.split_whitespace().all(|w| fields.iter().any(|f| f.to_lowercase().contains(w)))
}

fn dist_label(m: f32) -> String { if m >= 1000.0 { format!("{:.1}\u{a0}km", m / 1000.0) } else { format!("{m:.0}\u{a0}m") } }

/// "70 m above" / "70 m below" when the height difference matters.
fn height_note(dy: f32) -> Option<String> {
    (dy.abs() > 15.0).then(|| format!("{}\u{a0}{}", dist_label(dy.abs()), if dy > 0.0 { "above" } else { "below" }))
}

/// Nearest discovered Site of Grace to a point (for "fast travel here first").
fn nearest_grace<'a>(d: &'a UiData, p: &GPos) -> Option<(&'a str, f32)> {
    d.places.iter()
        .filter(|g| g.kind == Kind::Grace && g.done)
        .filter_map(|g| g.pos.filter(|q| q.world == p.world).map(|q| (&*g.name, q.dist2d(p))))
        .min_by(|a, b| a.1.total_cmp(&b.1))
}

/// Camera-relative 2D basis on the ground plane: (right, forward), normalised.
fn ground_basis(cam: &Cam) -> ([f32; 2], [f32; 2]) {
    let n = |v: [f32; 2]| { let l = (v[0] * v[0] + v[1] * v[1]).sqrt().max(1e-4); [v[0] / l, v[1] / l] };
    (n([cam.right[0], cam.right[2]]), n([cam.fwd[0], cam.fwd[2]]))
}

/// Active target: explicit waypoint, else the first place the guide knows (your #1 quest first).
fn target(st: &UiState, d: &UiData) -> Option<Waypoint> {
    if st.waypoint.is_some() { return st.waypoint.clone(); }
    guide::plan(st, d).into_iter().find_map(|g| g.place.map(|(l, p)| Waypoint { label: format!("{}: {}", g.quest.name, l), pos: p }))
}

/// Auto-walk: with a target set, the auto-run key follows the walking route by holding erqol's virtual
/// left stick toward it, relative to the camera (so you can look around). Stops when you arrive, when you
/// move yourself (W/A/S/D or a real stick), at a lift/portal, or when something blocks the way.
fn auto_walk(st: &mut UiState, d: &UiData, cam: Option<&Cam>, tgt: Option<&Waypoint>, a: Option<&Aim>, now: f64) {
    use crate::cursor::dinput::{AUTORUN, STEER};
    let stop = |st: &mut UiState| {
        *crate::vpad::STEER.lock().unwrap() = (0, 0, 0);
        STEER.store(false, Ordering::Relaxed);
        if !crate::dev::enabled() { crate::vpad::set_fake_pad(false); }
        st.walk = AutoWalk::default();
    };
    let (Some(cam), Some(t), Some(a), Some(p)) = (cam, tgt, a.filter(|a| a.route.is_some()), d.player) else {
        if st.walk.steering { stop(st); }
        return;
    };
    if !AUTORUN.load(Ordering::Relaxed) || crate::vpad::stick_moved() {
        if st.walk.steering { AUTORUN.store(false, Ordering::Relaxed); stop(st); }
        return;
    }
    if !st.walk.steering {
        crate::vpad::install();
        crate::vpad::set_fake_pad(true);
        STEER.store(true, Ordering::Relaxed);
        st.walk = AutoWalk { steering: true, last: Some((p, now)), stuck: 0, jump_until: 0.0 };
    }
    let end = |st: &mut UiState, head: &str, body: String| {
        AUTORUN.store(false, Ordering::Relaxed);
        stop(st);
        st.toasts.push((head.into(), body, now));
    };
    if p.dist2d(&t.pos) < 10.0 && (p.y - t.pos.y).abs() < 12.0 { return end(st, "Arrived", t.label.clone()); }
    if let Some(n) = a.note.as_ref().filter(|_| a.act) { return end(st, "Auto-walk stopped", n.clone()); }
    // Every 3 s: if you barely moved, jump once; if still stuck, give control back.
    if let Some((lp, lt)) = st.walk.last {
        if now - lt > 3.0 {
            if lp.dist2d(&p) < 2.0 {
                st.walk.stuck += 1;
                if st.walk.stuck >= 2 { return end(st, "Auto-walk stopped", "Something is in the way. Walk past it and press the auto-run key again.".into()); }
                st.walk.jump_until = now + 0.25;
            } else {
                st.walk.stuck = 0;
            }
            st.walk.last = Some((p, now));
        }
    }
    let (r, f) = ground_basis(cam);
    let dv = [a.pos.x - p.x, a.pos.z - p.z];
    let l = (dv[0] * dv[0] + dv[1] * dv[1]).sqrt().max(1e-3);
    let (sx, sy) = ((dv[0] * r[0] + dv[1] * r[1]) / l, (dv[0] * f[0] + dv[1] * f[1]) / l);
    let jump = if now < st.walk.jump_until { 0x1000 } else { 0 }; // A (jump on the default layout)
    *crate::vpad::STEER.lock().unwrap() = ((sx * 32000.0) as i16, (sy * 32000.0) as i16, jump);
}

/// Automatic upkeep: follow quests you just started, drop finished/ended ones, clear a reached waypoint.
fn auto_upkeep(st: &mut UiState, d: &UiData, cfg: &crate::config::Config, now: f64) {
    let started: std::collections::HashSet<String> = d.quests.iter().filter(|q| q.started).map(|q| q.id.clone()).collect();
    if let Some((who, prev)) = &st.seen_started {
        if *who == d.char_name && cfg.auto_follow {
            let new: Vec<&QuestView> = d.quests.iter().filter(|q| q.started && !prev.contains(&q.id) && !q.complete() && q.ended.is_none()).collect();
            for q in new {
                if !st.tracked().contains(&q.id) {
                    st.me().tracked.push(q.id.clone());
                    st.save();
                    st.toasts.push((format!("New quest: {}", q.name), "Now following it (change this in Quests).".into(), now));
                }
            }
        }
    }
    st.seen_started = Some((d.char_name.clone(), started));
    if cfg.auto_follow {
        let gone: Vec<(String, String, bool)> = st.tracked().iter().filter_map(|id| d.quests.iter().find(|q| &q.id == id))
            .filter(|q| q.complete() || q.ended.is_some()).map(|q| (q.id.clone(), q.name.clone(), q.complete())).collect();
        for (id, name, complete) in gone {
            st.me().tracked.retain(|t| *t != id);
            st.save();
            if !complete { st.toasts.push((format!("Questline ended: {name}"), "No longer following it.".into(), now)); }
        }
    }
    if let (Some(w), Some(p)) = (st.waypoint.as_ref(), d.player) {
        if w.pos.world == p.world && w.pos.dist2d(&p) < 20.0 {
            st.toasts.push(("Arrived".into(), w.label.clone(), now));
            st.waypoint = None;
        }
    }
}
pub fn render(ui: &Ui, st: &mut UiState, cfg: &crate::config::Config, cam: Option<&Cam>, journal_open: bool, mut tiles: Option<&mut crate::maptiles::Tiles>) {
    let data = crate::world::UI.lock().unwrap().clone();
    let Some(d) = data.filter(|d| d.ready) else { return };
    st.load();
    st.char_name = d.char_name.clone();
    st.update_view(cfg);
    announce_progress(st, &d, ui.time());
    if let Some((h, b)) = DEV_TOAST.lock().unwrap().take() { st.toasts.push((h, b, ui.time())); }
    if let Some(n) = DEV_WP.lock().unwrap().take() {
        st.waypoint = d.places.iter().find(|p| p.name.eq_ignore_ascii_case(&n)).and_then(|p| Some(Waypoint { label: p.name.to_string(), pos: p.pos? }));
    }
    if let Some(id) = DEV_TRACK.lock().unwrap().take() { st.toggle_track(&id); }
    auto_upkeep(st, &d, cfg, ui.time());
    count_tries(st, &d);
    let [w, h] = ui.io().display_size;
    let s = h / 1080.0;
    let tgt = target(st, &d);
    let graces: Vec<GPos> = d.places.iter().filter(|g| g.kind == Kind::Grace && g.done).filter_map(|g| g.pos).collect();
    st.nav.tick(d.player, tgt.as_ref().map(|t| &t.pos), |p| graces.iter().any(|g| g.world == p.world && g.dist2d(p) < 25.0), ui.time());
    let aim_now = tgt.as_ref().and_then(|t| aim(&d, t));
    auto_walk(st, &d, cam, tgt.as_ref(), aim_now.as_ref(), ui.time());
    // Stay out of the game's own menus, map and cutscenes: draw only while its HUD is in the normal state.
    let game_hud = unsafe { eldenring::cs::CSFeManImp::instance() }.map(|f| f.hud_state == eldenring::cs::CSFeManHudState::Default).unwrap_or(true);
    if !game_hud && !journal_open { return; }

    let map_on = cfg.minimap && crate::hotkeys::minimap_visible() && cam.is_some();
    // Tracker sits under the minimap (whose size the player can change).
    let top = if map_on { (2.0 * st.view.minimap_size + 30.0 + if cfg.show_level_cost { 74.0 } else { 50.0 } + if cfg.rune_reminder && !cfg.no_rune_loss { 24.0 } else { 0.0 }).max(300.0) } else { 300.0 } * s;
    if cfg.quest_tracker && !(cfg.tracker_hide_boss && in_boss_arena(&d)) { tracker(ui, st, &d, w, s, top, cam, aim_now.as_ref()); }
    if map_on { if let Some(cam) = cam { minimap(ui, st, &d, cfg, w, s, cam, tgt.as_ref(), aim_now.as_ref(), tiles.as_deref_mut()); } }
    if let (Some(cam), Some(t)) = (cam, tgt.as_ref()) {
        world_marker(ui, &d, cam, t, aim_now.as_ref(), w, h, s);
        if cfg.nav_compass { compass(ui, &d, cam, t, aim_now.as_ref(), w, s); }
    }
    if menu::PAUSED.load(Ordering::Relaxed) && !journal_open {
        let dl = ui.get_background_draw_list();
        let txt = format!("Paused  \u{b7}  {} to resume", cfg.pause_key);
        let ts = ui.calc_text_size(&txt);
        let y = h * 0.12;
        hud::band(&dl, w * 0.5 - ts[0] - 120.0 * s, w * 0.5 + ts[0] + 120.0 * s, y - 10.0 * s, y + ts[1] + 10.0 * s, 1.0, hud::RULE);
        hud::text(&dl, [w * 0.5 - ts[0] * 0.5, y], hud::GOLD, 1.0, &txt);
    }

    draw_toasts(ui, st, w, h, s);
    choice_banner(ui, st, &d, w, h, s);
    if journal_open {
        if !st.was_open { st.focus_search = true; }
        journal(ui, st, &d, w, h, cam, tiles);
    }
    st.was_open = journal_open;
}

#[allow(clippy::too_many_arguments)]
/// Queue a pop-up for every quest step that became done since the last frame (real-time progress).
fn announce_progress(st: &mut UiState, d: &UiData, now: f64) {
    let done: std::collections::HashSet<String> = d.quests.iter().flat_map(|q| q.steps.iter().filter(|s| s.done).map(|s| s.key.clone())).collect();
    match &st.seen_done {
        Some((who, prev)) if *who == d.char_name => {
            for q in &d.quests {
                for sv in q.steps.iter().filter(|sv| sv.done && !prev.contains(&sv.key)) {
                    let head = if q.complete() { format!("Quest complete: {}", q.name) } else { format!("Quest updated: {}  ({}/{})", q.name, q.done, q.steps.len()) };
                    st.toasts.push((head, sv.text.clone(), now));
                }
            }
        }
        _ => {}
    }
    st.seen_done = Some((d.char_name.clone(), done));
    st.toasts.truncate(6);
}

/// Split point ahead: a warning box while you carry the trigger item or stand near the spot,
/// before the choice is made. Shows every option's outcome and what it ends, plus your plan.
fn choice_banner(ui: &Ui, st: &mut UiState, d: &UiData, w: f32, h: f32, s: f32) {
    // Only when it matters to you: the choice's questline, or one it would end, is under way
    // (or, for `always` choices, could still be).
    let live = |id: &str, always: bool| d.quests.iter().any(|q| q.id == id && (q.started || always) && !q.complete() && q.ended.is_none());
    let Some(c) = d.alerts.iter().filter(|a| a.cond || d.player.is_some_and(|p| {
        let r = crate::quests::choices().iter().find(|c| c.id == a.id).map_or(200.0, |c| c.radius);
        a.near.iter().any(|n| n.world == p.world && n.dist2d(&p) < r)
    })).filter_map(|a| crate::quests::choices().iter().find(|c| c.id == a.id))
        .find(|c| live(&c.quest, c.always) || c.option.iter().any(|o| o.ends.iter().any(|e| live(e, c.always)))) else { return };
    let plan = st.plans().get(&c.id).copied();
    let mut lines: Vec<(String, [u8; 3])> = vec![(format!("Choice ahead: {}", c.question), hud::EMBER)];
    let since = *st.banner_since.entry(c.id.clone()).or_insert(ui.time());
    let brief = ui.time() - since > 15.0;
    if brief {
        let p = plan.map(|i| format!("  Your plan: {}.", c.option[i].label)).unwrap_or_default();
        lines[0].0 += &format!("{p}  (Mod manager > Choices for details)");
    }
    for (i, o) in c.option.iter().enumerate().filter(|_| !brief) {
        let mine = if plan == Some(i) { "  (your plan)" } else { "" };
        lines.push((format!("{}{}", o.label, mine), if plan == Some(i) { hud::GOLD } else { hud::TEXT }));
        for l in wrap(&o.result, 80) { lines.push((format!("    {l}"), hud::DIM)); }
        let ends: Vec<&str> = o.ends.iter().filter_map(|e| d.quests.iter().find(|q| &q.id == e)).filter(|q| !q.complete() && q.ended.is_none()).map(|q| q.name.as_str()).collect();
        if !ends.is_empty() { for l in wrap(&format!("Ends: {}", ends.join(", ")), 80) { lines.push((format!("    {l}"), hud::EMBER)); } }
    }
    let dl = ui.get_background_draw_list();
    let lh = ui.text_line_height_with_spacing();
    let wd = lines.iter().map(|(t, _)| ui.calc_text_size(t)[0]).fold(0.0, f32::max);
    // Under the compass: lower down it covered dialogue subtitles and the "E: Talk" prompt.
    let (x, y) = (w * 0.5 - wd * 0.5, h * 0.105);
    let ht = lines.len() as f32 * lh;
    hud::band(&dl, x - 110.0 * s, x + wd + 110.0 * s, y - 10.0 * s, y + ht + 8.0 * s, 1.0, hud::EMBER);
    for (i, (t, col)) in lines.iter().enumerate() { hud::text(&dl, [x, y + i as f32 * lh], *col, 1.0, t); }
}

fn draw_toasts(ui: &Ui, st: &mut UiState, w: f32, h: f32, s: f32) {
    const SHOW: f64 = 6.0;
    let now = ui.time();
    st.toasts.retain(|t| now - t.2 < SHOW);
    let dl = ui.get_background_draw_list();
    let lh = ui.text_line_height();
    // Below the compass and the choice banner, above the game's own prompts and subtitles.
    let mut y = h * 0.30;
    for (head, body, t0) in &st.toasts {
        let age = (now - t0) as f32;
        let a = (age * 4.0).min(1.0).min((SHOW as f32 - age) * 1.5).clamp(0.0, 1.0);
        let lines = hud::wrap_px(ui, body, 680.0 * s);
        let wd = lines.iter().map(|l| ui.calc_text_size(l)[0]).fold(ui.calc_text_size(head)[0], f32::max);
        let ht = lh * (1 + lines.len()) as f32 + 6.0 * s;
        hud::band(&dl, w * 0.5 - wd * 0.5 - 120.0 * s, w * 0.5 + wd * 0.5 + 120.0 * s, y, y + ht + 16.0 * s, a, hud::RULE);
        let hw = ui.calc_text_size(head)[0];
        hud::text(&dl, [w * 0.5 - hw * 0.5, y + 8.0 * s], hud::GOLD, a, head);
        for (i, l) in lines.iter().enumerate() {
            let lw = ui.calc_text_size(l)[0];
            hud::text(&dl, [w * 0.5 - lw * 0.5, y + 14.0 * s + lh * (i + 1) as f32], hud::TEXT, a, l);
        }
        y += ht + 24.0 * s;
    }
}

enum Bullet { None, Dot([u8; 3]), Ring([u8; 3]), Arrow(f32) }
struct Row { indent: f32, col: [u8; 3], a: f32, text: String, bullet: Bullet, right: String, rule: bool, gap: f32 }
impl Row {
    fn new(indent: f32, col: [u8; 3], text: impl Into<String>, bullet: Bullet) -> Self {
        Row { indent, col, a: 1.0, text: text.into(), bullet, right: String::new(), rule: false, gap: 0.0 }
    }
}

/// Quest tracker under the minimap, in the game's style: quest names in pale gold over a fading
/// rule, the current step with a diamond, where to go with a live direction arrow and distance.
fn tracker(ui: &Ui, st: &UiState, d: &UiData, w: f32, s: f32, top: f32, cam: Option<&Cam>, aim: Option<&Aim>) {
    let tgt = target(st, d);
    let tgt = tgt.as_ref();
    let ang_to = |pos: &GPos| -> Option<f32> {
        let (cam, p) = (cam?, d.player?);
        let (r, f) = ground_basis(cam);
        let dv = [pos.x - p.x, pos.z - p.z];
        Some((dv[0] * r[0] + dv[1] * r[1]).atan2(dv[0] * f[0] + dv[1] * f[1]))
    };
    // Where-to-go rows for a target: arrow + place + distance, then height and fast-travel hints.
    let goto = |rows: &mut Vec<Row>, label: &str, pos: &GPos| {
        let Some(p) = d.player else { return };
        // The active target follows the walking route; other places point straight.
        let a = aim.filter(|_| tgt.is_some_and(|t| t.pos.world == pos.world && t.pos.dist2d(pos) < 1.0));
        let toward = a.map_or(*pos, |a| a.pos);
        let mut r = Row::new(10.0, hud::GOLD, label, ang_to(&toward).filter(|_| pos.world == p.world).map_or(Bullet::Ring(hud::GOLD), Bullet::Arrow));
        if pos.world == p.world { r.right = dist_label(a.map_or(p.dist2d(pos), |a| a.dist)); }
        rows.push(r);
        if let Some(n) = a.and_then(|a| a.note.as_ref()) { rows.push(Row::new(26.0, hud::EMBER, n.clone(), Bullet::None)); }
        if pos.world != p.world {
            let realm = if pos.world == 61 { "the Realm of Shadow" } else { "the Lands Between" };
            rows.push(Row::new(26.0, hud::DIM, format!("In {realm}: travel there first"), Bullet::None));
        } else if let Some(n) = height_note(pos.y - p.y) {
            rows.push(Row::new(26.0, hud::DIM, n, Bullet::None));
        }
        if let Some((g, dist)) = nearest_grace(d, pos) {
            let far = p.dist2d(pos);
            if pos.world != p.world || (dist < far * 0.5 && far - dist > 400.0) {
                rows.push(Row::new(26.0, hud::DIM, format!("Fast travel to {g} ({} away from it)", dist_label(dist)), Bullet::None));
            }
        }
    };

    let mut rows: Vec<Row> = vec![];
    let waypoint = st.waypoint.is_some();
    if let (true, Some(t)) = (waypoint, tgt) {
        let mut h = Row::new(0.0, hud::GOLD, "Waypoint", Bullet::None);
        h.rule = true;
        rows.push(h);
        goto(&mut rows, &t.label, &t.pos);
        rows.last_mut().unwrap().gap = 10.0;
    }
    let plans = st.plans();
    let mut target_shown = waypoint;
    // At most three quests: the HUD is a glance, the Quests page has the rest.
    for g in guide::plan(st, d).iter().take(3) {
        let q = g.quest;
        let caption = match (g.suggested, g.for_quest) {
            (true, _) => Some("Main story".to_string()),
            (_, Some(f)) => Some(format!("Needed for {}", f.name)),
            _ => None,
        };
        if let Some(c) = caption { let mut r = Row::new(0.0, hud::DIM, c, Bullet::None); r.a = 0.85; rows.push(r); }
        let mut h = Row::new(0.0, hud::GOLD, q.name.clone(), Bullet::None);
        h.right = format!("{}/{}", q.done, q.steps.len());
        h.rule = true;
        rows.push(h);
        rows.push(Row::new(10.0, hud::TEXT, g.step.clone(), Bullet::Dot(hud::GOLD)));
        match &g.place {
            Some((l, pos)) if !target_shown => {
                target_shown = true;
                goto(&mut rows, l, pos);
            }
            // Later quests: where, and how far, without taking over the compass.
            Some((l, pos)) => {
                let mut r = Row::new(10.0, hud::DIM, l.clone(), Bullet::Ring(hud::DIM));
                r.right = d.player.filter(|p| p.world == pos.world).map(|p| dist_label(p.dist2d(pos))).unwrap_or_default();
                rows.push(r);
            }
            _ => {}
        }
        if let Some((npc, at, pos)) = &q.back {
            let already = g.place.as_ref().is_some_and(|(_, p)| pos.is_some_and(|b| b.dist2d(p) < 150.0));
            if !already {
                let mut r = Row::new(10.0, hud::SKY, format!("Then return to {npc} at {at}"), Bullet::Ring(hud::SKY));
                r.right = pos.zip(d.player).filter(|(a, p)| p.world == a.world).map(|(a, p)| dist_label(p.dist2d(&a))).unwrap_or_default();
                rows.push(r);
            }
        }
        if let Some(wn) = &g.warn { rows.push(Row::new(10.0, hud::EMBER, wn.clone(), Bullet::Ring(hud::EMBER))); }
        if let Some(c) = g.choice {
            let plan = plans.get(&c.id).map(|&i| format!(" (plan: {})", c.option[i].label)).unwrap_or_default();
            rows.push(Row::new(10.0, hud::GOLD, format!("Choice ahead: {}{plan}", c.question), Bullet::Ring(hud::GOLD)));
        }
        for (c, i, made) in guide::threats(st, d, q) {
            if !made { rows.push(Row::new(10.0, hud::EMBER, format!("Your plan \"{}\" ({}) ends this questline", c.option[i].label, c.question), Bullet::Ring(hud::EMBER))); }
        }
        rows.last_mut().unwrap().gap = 10.0;
    }
    if rows.is_empty() { return; }

    // Lay out (wrapping to the panel width), then draw the backdrop and the rows.
    let width = 380.0 * s;
    let x0 = w - 24.0 * s - width;
    let lh = ui.text_line_height() + 2.0 * s;
    let mut laid: Vec<(f32, &Row, Vec<String>)> = vec![];
    let mut y = top;
    for r in &rows {
        let right_w = if r.right.is_empty() { 0.0 } else { ui.calc_text_size(&r.right)[0] + 12.0 * s };
        let text_x = r.indent * s + if matches!(r.bullet, Bullet::None) { 0.0 } else { 16.0 * s };
        let lines = hud::wrap_px(ui, &r.text, width - text_x - right_w);
        laid.push((y, r, lines.clone()));
        y += lh * lines.len() as f32 + if r.rule { 5.0 * s } else { 0.0 } + r.gap * s;
    }
    let dl = ui.get_background_draw_list();
    hud::side_band(&dl, x0 - 70.0 * s, w, top - 10.0 * s, y + 6.0 * s, 1.0);
    for (y, r, lines) in laid {
        let bx = x0 + r.indent * s;
        let mid = y + lh * 0.5 - 1.0 * s;
        match r.bullet {
            Bullet::Dot(c) => hud::diamond(&dl, [bx + 5.0 * s, mid], 4.0 * s, hud::c(c, r.a), true),
            Bullet::Ring(c) => hud::diamond(&dl, [bx + 5.0 * s, mid], 4.5 * s, hud::c(c, r.a), false),
            Bullet::Arrow(ang) => arrow(&dl, [bx + 5.0 * s, mid], ang, 6.0 * s, hud::c(hud::GOLD, r.a)),
            Bullet::None => {}
        }
        let tx = bx + if matches!(r.bullet, Bullet::None) { 0.0 } else { 16.0 * s };
        for (i, l) in lines.iter().enumerate() { hud::text(&dl, [tx, y + lh * i as f32], r.col, r.a, l); }
        if !r.right.is_empty() {
            let rw = ui.calc_text_size(&r.right)[0];
            hud::text(&dl, [x0 + width - rw, y], hud::DIM, r.a, &r.right);
        }
        if r.rule { hud::rule(&dl, x0 - 20.0 * s, x0 + width, y + lh + 1.0 * s, hud::RULE, 0.7, 0.25); }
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

type Vtx = ([f32; 2], [f32; 2]); // screen pos, uv

/// Clip a convex polygon to the n-gon inscribed in circle (c, r) (Sutherland-Hodgman).
fn clip_to_circle(mut poly: Vec<Vtx>, c: [f32; 2], r: f32, n: usize) -> Vec<Vtx> {
    let apothem = r * (std::f32::consts::PI / n as f32).cos();
    for i in 0..n {
        if poly.len() < 3 { break; }
        let a = (i as f32 + 0.5) * std::f32::consts::TAU / n as f32;
        let u = [a.cos(), a.sin()];
        let side = |v: &Vtx| (v.0[0] - c[0]) * u[0] + (v.0[1] - c[1]) * u[1] - apothem; // <= 0 inside
        let mut out = Vec::with_capacity(poly.len() + 2);
        for j in 0..poly.len() {
            let (p, q) = (poly[j], poly[(j + 1) % poly.len()]);
            let (dp, dq) = (side(&p), side(&q));
            if dp <= 0.0 { out.push(p); }
            if (dp <= 0.0) != (dq <= 0.0) {
                let t = dp / (dp - dq);
                let l = |x: f32, y: f32| x + (y - x) * t;
                out.push(([l(p.0[0], q.0[0]), l(p.0[1], q.0[1])], [l(p.1[0], q.1[0]), l(p.1[1], q.1[1])]));
            }
        }
        poly = out;
    }
    poly
}

#[allow(clippy::too_many_arguments)]
fn minimap(ui: &Ui, st: &mut UiState, d: &UiData, cfg: &crate::config::Config, w: f32, s: f32, cam: &Cam, tgt: Option<&Waypoint>, aim: Option<&Aim>, tiles: Option<&mut crate::maptiles::Tiles>) {
    let Some(p) = d.player else { return };
    let dl = ui.get_background_draw_list();
    let r = st.view.minimap_size * s;
    let c = [w - r - 30.0 * s, r + 30.0 * s];
    let range = cfg.minimap_range / st.view.minimap_zoom;
    let k = r / range;
    let (rv, fv) = ground_basis(cam);
    let to_screen = |x: f32, z: f32| -> [f32; 2] {
        let dv = [x - p.x, z - p.z];
        [c[0] + (dv[0] * rv[0] + dv[1] * rv[1]) * k, c[1] - (dv[0] * fv[0] + dv[1] * fv[1]) * k]
    };
    let to_map = |q: &GPos| -> ([f32; 2], f32) {
        let m = to_screen(q.x, q.z);
        (m, ((m[0] - c[0]).powi(2) + (m[1] - c[1]).powi(2)).sqrt())
    };
    dl.add_circle(c, r + 4.0 * s, c32([90, 76, 50], 0.95)).filled(true).num_segments(96).build();
    dl.add_circle(c, r, c32([16, 15, 13], 0.85)).filled(true).num_segments(96).build();

    // The game's own map art (rotated with the camera, clipped to the circle).
    if let Some(tiles) = tiles {
        use crate::maptiles::{ORIGIN_X, ORIGIN_Z, TILE};
        let t = TILE as f32;
        let span = |v: f32, o: f32| (((v - range - o) / t).floor().max(0.0) as i32, ((v + range - o) / t).floor().min(40.0) as i32);
        let (x0, x1) = span(p.x, ORIGIN_X);
        let (y0, y1) = span(p.z, ORIGIN_Z);
        for tx in x0..=x1 {
            for ty in y0..=y1 {
                let key = (d.map_layer, tx as u8, ty as u8);
                let Some(tex) = tiles.get(key) else { continue };
                let (wx, wz) = (ORIGIN_X + tx as f32 * t, ORIGIN_Z + ty as f32 * t);
                let quad = vec![
                    (to_screen(wx, wz + t), [0.0, 0.0]),
                    (to_screen(wx + t, wz + t), [1.0, 0.0]),
                    (to_screen(wx + t, wz), [1.0, 1.0]),
                    (to_screen(wx, wz), [0.0, 1.0]),
                ];
                let poly = clip_to_circle(quad, c, r, 96);
                for i in 1..poly.len().saturating_sub(1) {
                    let (a, b, e) = (poly[0], poly[i], poly[i + 1]);
                    dl.add_image_quad(tex, a.0, b.0, e.0, e.0).uv(a.1, b.1, e.1, e.1).col(c32([255, 255, 255], 0.96)).build();
                }
            }
        }
    }
    dl.add_circle(c, r + 1.5 * s, c32([200, 170, 110], 0.9)).num_segments(96).thickness(2.5 * s).build();
    // North marker on the rim.
    let nd = { let v = [rv[1], -fv[1]]; let l = (v[0] * v[0] + v[1] * v[1]).sqrt().max(1e-4); [v[0] / l, v[1] / l] };
    let np = [c[0] + nd[0] * r, c[1] + nd[1] * r];
    dl.add_circle(np, 9.0 * s, c32([30, 26, 20], 0.95)).filled(true).build();
    let ts = ui.calc_text_size("N");
    dl.add_text([np[0] - ts[0] * 0.5, np[1] - ts[1] * 0.5], c32([236, 214, 160], 1.0), "N");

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
    for pt in crate::nav::portals() {
        for (end, other) in [(pt.lo, pt.hi), (pt.hi, pt.lo)] {
            if end.world != p.world || mapview::layer_at(&end) != d.map_layer || (mapview::layer_at(&other) == d.map_layer && end.y > other.y) { continue; }
            let (m, len) = to_map(&end);
            if len > r - 6.0 * s { continue; }
            mapview::portal_icon(&dl, m, pt.lift, 0.8 * s);
        }
    }
    for pl in &d.places {
        // Same map layer only: the underground and the surface share coordinates.
        let Some(q) = pl.pos.filter(|q| q.world == p.world && pl.layer == d.map_layer) else { continue };
        let (m, len) = to_map(&q);
        if len > r - 4.0 * s { continue; }
        if pl.inside == 2 && pl.kind != Kind::Item { mapview::inside_ring(&dl, m, 6.0 * s); }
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
            Kind::Item => {}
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
        let (dx, dy) = (m[0] - c[0], m[1] - c[1]);
        if let Some((rt, a)) = aim.and_then(|a| a.route.as_ref().map(|r| (r, a))) {
            // Walking route: a solid gold line along the path, cut at the rim.
            let inside = |q: [f32; 2]| ((q[0] - c[0]).powi(2) + (q[1] - c[1]).powi(2)).sqrt() <= r - 6.0 * s;
            let mut prev = c;
            for k in a.next..rt.pts.len() {
                let (q, _) = to_map(&rt.pts[k]);
                let dashed = rt.hops[k].special();
                let q2 = if inside(q) { q } else {
                    // Clip the segment to the circle.
                    let (mut lo, mut hi) = (0.0f32, 1.0f32);
                    for _ in 0..12 { let mid = (lo + hi) * 0.5; if inside([prev[0] + (q[0] - prev[0]) * mid, prev[1] + (q[1] - prev[1]) * mid]) { lo = mid } else { hi = mid } }
                    [prev[0] + (q[0] - prev[0]) * lo, prev[1] + (q[1] - prev[1]) * lo]
                };
                dl.add_line(prev, q2, c32([20, 16, 10], 0.6)).thickness(4.5 * s).build();
                dl.add_line(prev, q2, c32([255, 214, 120], if dashed { 0.45 } else { 0.95 })).thickness(2.4 * s).build();
                if !inside(q) { break; }
                prev = q;
            }
        } else {
            let n = ((dx * dx + dy * dy).sqrt() / (7.0 * s)) as i32;
            for i in (1..n).step_by(2) {
                let (a, b) = (i as f32 / n as f32, (i + 1) as f32 / n as f32);
                dl.add_line([c[0] + dx * a, c[1] + dy * a], [c[0] + dx * b, c[1] + dy * b], c32([255, 214, 120], 0.75)).thickness(2.0 * s).build();
            }
        }
        let q = 6.0 * s;
        dl.add_triangle([m[0], m[1] - q], [m[0] + q, m[1]], [m[0], m[1] + q], c32([255, 214, 120], 1.0)).filled(true).build();
        dl.add_triangle([m[0], m[1] - q], [m[0] - q, m[1]], [m[0], m[1] + q], c32([255, 214, 120], 1.0)).filled(true).build();
    }
    // Player (map is camera-up, so the player marker points up).
    arrow(&dl, c, 0.0, 6.0 * s, c32([255, 255, 255], 1.0));
    let lbl = dist_label(range);
    let ts = ui.calc_text_size(&lbl);
    dl.add_text([c[0] - ts[0] * 0.5, c[1] + r + 6.0 * s], c32([200, 190, 170], 0.85), &lbl);
    if cfg.show_level_cost && d.level > 0 {
        let need = level_cost(d.level);
        let txt = if d.runes >= need { format!("Level {} ready ({} runes)", d.level + 1, group(need)) }
            else { format!("Level {}: {} more runes", d.level + 1, group(need - d.runes)) };
        let ts = ui.calc_text_size(&txt);
        let col = if d.runes >= need { c32([255, 214, 120], 1.0) } else { c32([200, 190, 170], 0.85) };
        dl.add_text([c[0] - ts[0] * 0.5, c[1] + r + 6.0 * s + ts[1] + 2.0], col, &txt);
    }
    // Runes at risk: you'd drop enough for two levels or more on death.
    if cfg.rune_reminder && !cfg.no_rune_loss && d.level > 0 && d.runes >= level_cost(d.level) + level_cost(d.level + 1) {
        let txt = format!("{} runes at risk", group(d.runes));
        let ts = ui.calc_text_size(&txt);
        let y = c[1] + r + 6.0 * s + (ts[1] + 2.0) * if cfg.show_level_cost { 2.0 } else { 1.0 };
        dl.add_text([c[0] - ts[0] * 0.5, y], c32([255, 150, 90], 0.95), &txt);
    }
}

/// Boss tries and session stats: a death within 80 m of a boss you haven't beaten counts as a try at it.
fn count_tries(st: &mut UiState, d: &UiData) {
    let beaten = d.places.iter().filter(|p| p.kind == Kind::Boss && p.done).count();
    if st.session.is_none() || st.session_char != d.char_name {
        (st.session, st.session_char, st.session_runes, st.last_runes, st.last_deaths) = (Some((d.play_time_ms, d.deaths, beaten)), d.char_name.clone(), 0, d.runes, None);
    }
    st.session_runes += d.runes.saturating_sub(st.last_runes) as u64;
    st.last_runes = d.runes;
    if let (Some(prev), Some(at)) = (st.last_deaths, st.last_pos) {
        if d.deaths > prev {
            let near = d.places.iter().filter(|p| p.kind == Kind::Boss && !p.done)
                .filter_map(|p| p.pos.filter(|q| q.world == at.world).map(|q| (p.id, q.dist2d(&at))))
                .filter(|x| x.1 < 80.0).min_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((id, _)) = near { *st.me().tries.entry(id).or_insert(0) += 1; st.save(); }
        }
    }
    st.last_deaths = Some(d.deaths);
    if d.player.is_some() { st.last_pos = d.player; }
}

/// You're in a boss arena: within 50 m of a boss you haven't beaten.
fn in_boss_arena(d: &UiData) -> bool {
    d.player.is_some_and(|me| d.places.iter().any(|p| p.kind == Kind::Boss && !p.done && p.pos.is_some_and(|q| q.world == me.world && q.dist2d(&me) < 50.0)))
}

/// Runes to go from `level` to `level + 1` (the game's formula).
pub(crate) fn level_cost(level: u32) -> u32 {
    let l = (level + 1) as f64 + 80.0;
    let x = ((l - 92.0) * 0.02).max(0.0);
    ((x + 0.1) * l * l + 1.0).floor() as u32
}

pub(crate) fn group(n: u32) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 { out.push(','); }
        out.push(ch);
    }
    out
}

/// Heading strip at the top of the screen: N/E/S/W ticks for the camera, the target on it,
/// and a plain instruction ("Turn left", "Ahead", "Climb 40 m").
fn compass(ui: &Ui, d: &UiData, cam: &Cam, t: &Waypoint, aim: Option<&Aim>, w: f32, s: f32) {
    let Some(p) = d.player.filter(|p| p.world == t.pos.world) else { return };
    let dl = ui.get_background_draw_list();
    let (r, f) = ground_basis(cam);
    let heading = f[0].atan2(f[1]); // world yaw of the camera (x over z)
    let (half, cx, y, sh) = (250.0 * s, w * 0.5, 12.0 * s, 24.0 * s);
    const FOV: f32 = std::f32::consts::PI * 0.75; // strip spans +-67 degrees
    let at = |yaw: f32| { let mut a = yaw - heading; while a > std::f32::consts::PI { a -= std::f32::consts::TAU; } while a < -std::f32::consts::PI { a += std::f32::consts::TAU; } a };
    let xof = |a: f32| cx + a / (FOV * 0.5) * half;
    hud::band(&dl, cx - half - 40.0 * s, cx + half + 40.0 * s, y, y + sh, 0.9, hud::RULE);
    // Ticks every 15 degrees, fading toward the ends of the strip.
    for i in 0..24 {
        let a = at(i as f32 * std::f32::consts::PI / 12.0);
        if a.abs() > FOV * 0.5 || i % 3 == 0 { continue; }
        let x = xof(a);
        let fade = 1.0 - (a.abs() / (FOV * 0.5)).powi(2);
        dl.add_line([x, y + sh * 0.62], [x, y + sh - 3.0 * s], hud::c(hud::DIM, 0.6 * fade)).build();
    }
    for (i, lbl) in ["N", "NE", "E", "SE", "S", "SW", "W", "NW"].iter().enumerate() {
        // camera/world frame: +z is north, +x east (checked in game against the minimap)
        let a = at(i as f32 * std::f32::consts::FRAC_PI_4);
        if a.abs() > FOV * 0.5 { continue; }
        let x = xof(a);
        let fade = 1.0 - (a.abs() / (FOV * 0.5)).powi(2);
        let ts = ui.calc_text_size(lbl);
        let (col, alpha) = if lbl.len() == 1 { (hud::TEXT, 0.95) } else { (hud::DIM, 0.7) };
        hud::text(&dl, [x - ts[0] * 0.5, y + (sh - ts[1]) * 0.5], col, alpha * fade, lbl);
    }
    // Point along the walking route (the next bend), not through cliffs.
    let toward = aim.map_or(t.pos, |a| a.pos);
    let dv = [toward.x - p.x, toward.z - p.z];
    let rel = (dv[0] * r[0] + dv[1] * r[1]).atan2(dv[0] * f[0] + dv[1] * f[1]);
    let off = rel.abs() > FOV * 0.5;
    let x = xof(rel.clamp(-FOV * 0.5, FOV * 0.5));
    hud::diamond(&dl, [x, y + sh], 7.0 * s, hud::c([10, 8, 6], 0.9), true);
    hud::diamond(&dl, [x, y + sh], 5.5 * s, hud::c(hud::GOLD, 1.0), !off);
    let dist = aim.map_or(p.dist2d(&t.pos), |a| a.dist);
    let deg = rel.to_degrees();
    let here = dist < 8.0;
    let turn = if here { "You're here".to_string() }
        else if deg.abs() < 15.0 { "Ahead".into() }
        else if deg.abs() > 150.0 { "Behind you".into() }
        else if deg < 0.0 { format!("Turn left {:.0}\u{b0}", -deg) } else { format!("Turn right {:.0}\u{b0}", deg) };
    let mut txt = if here { turn } else { format!("{turn}  \u{b7}  {}", dist_label(dist)) };
    if let Some(n) = height_note(t.pos.y - p.y) { txt += &format!("  \u{b7}  {n}"); }
    let ts = ui.calc_text_size(&txt);
    hud::text(&dl, [cx - ts[0] * 0.5, y + sh + 9.0 * s], hud::GOLD, 1.0, &txt);
    if let Some(n) = aim.and_then(|a| a.note.as_ref()) {
        let ts2 = ui.calc_text_size(n);
        hud::text(&dl, [cx - ts2[0] * 0.5, y + sh + 13.0 * s + ts[1]], hud::EMBER, 1.0, n);
    }
}

/// Diamond over the target in the 3D view, with distance.
fn world_marker(ui: &Ui, d: &UiData, cam: &Cam, t: &Waypoint, aim: Option<&Aim>, w: f32, h: f32, s: f32) {
    let Some(p) = d.player.filter(|p| p.world == t.pos.world) else { return };
    let o = d.local_offset;
    // Trail on the ground along the next ~120 m of the route, fading out with distance.
    if let Some((r, a)) = aim.and_then(|a| a.route.as_ref().map(|r| (r, a))) {
        let dl = ui.get_background_draw_list();
        let mut prev = p;
        let mut walked = 0.0;
        let mut next_dot = 6.0;
        for k in a.next..r.pts.len() {
            if r.hops[k].stops() { break; }
            let q = r.pts[k];
            let l = prev.dist2d(&q);
            while next_dot <= walked + l && next_dot < 120.0 {
                let u = (next_dot - walked) / l.max(1e-3);
                let g = [prev.x + (q.x - prev.x) * u - o[0], prev.y + (q.y - prev.y) * u - o[1] + 0.4, prev.z + (q.z - prev.z) * u - o[2]];
                if let Some(sp) = crate::overlay::project(cam, g, w, h) {
                    let fade = 1.0 - next_dot / 120.0;
                    hud::diamond(&dl, sp, 4.5 * s, hud::c([10, 8, 6], 0.5 * fade), true);
                    hud::diamond(&dl, sp, 3.2 * s, hud::c(hud::GOLD, 0.85 * fade), true);
                }
                next_dot += 8.0;
            }
            walked += l;
            prev = q;
            if walked > 120.0 { break; }
        }
    }
    let local = [t.pos.x - o[0], t.pos.y - o[1] + 2.0, t.pos.z - o[2]];
    let Some([x, y]) = crate::overlay::project(cam, local, w, h) else { return };
    let dl = ui.get_background_draw_list();
    hud::diamond(&dl, [x, y], 10.0 * s, hud::c([10, 8, 6], 0.8), true);
    hud::diamond(&dl, [x, y], 8.0 * s, hud::c(hud::GOLD, 0.95), true);
    hud::diamond(&dl, [x, y], 13.0 * s, hud::c(hud::GOLD, 0.6), false);
    let lbl = dist_label(p.dist2d(&t.pos));
    let ts = ui.calc_text_size(&lbl);
    hud::text(&dl, [x - ts[0] * 0.5, y + 16.0 * s], hud::GOLD, 0.95, &lbl);
}

/// One sidebar entry: a page, or several related pages shown as segments of one page.
struct Entry { icon: &'static str, label: &'static str, pages: &'static [(u8, &'static str)] }

fn nav_groups() -> [(&'static str, &'static [Entry]); 4] {
    use crate::hotkeys::*;
    [
        ("WORLD", &[
            Entry { icon: "\u{e707}", label: "Map", pages: &[(TAB_MAP, "")] },
            Entry { icon: "\u{e816}", label: "Where to go", pages: &[(TAB_WHERE, "")] },
            Entry { icon: "\u{e7c1}", label: "Places", pages: &[(TAB_BOSSES, "Bosses"), (TAB_GRACES, "Graces"), (TAB_PINS, "Pins")] },
            Entry { icon: "\u{e8ec}", label: "Find items", pages: &[(TAB_ITEMS, "Item finder"), (TAB_COLLECT, "Collectibles")] },
        ]),
        ("STORY", &[
            Entry { icon: "\u{e762}", label: "Quests", pages: &[(TAB_QUESTS, "Quests"), (TAB_NPCS, "Characters"), (TAB_ENDINGS, "Endings")] },
            Entry { icon: "\u{e80a}", label: "Flowchart", pages: &[(TAB_FLOW, "Flowchart"), (TAB_CHOICES, "Choices")] },
        ]),
        ("CHARACTER", &[
            Entry { icon: "\u{e7b8}", label: "Magic Storage", pages: &[(TAB_STORAGE, "")] },
            Entry { icon: "\u{e945}", label: "Build", pages: &[(TAB_BUILD, "")] },
            Entry { icon: "\u{e90f}", label: "Tools", pages: &[(TAB_TOOLS, "")] },
        ]),
        ("CHEATS", &[
            Entry { icon: "\u{e734}", label: "Cheats", pages: &[(TAB_CHEATS, "Player"), (TAB_GIB, "Item Gib"), (TAB_GIGA, "Giga Gib")] },
        ]),
    ]
}
const SETTINGS: Entry = Entry { icon: "\u{e713}", label: "Settings", pages: &[(crate::hotkeys::TAB_MODS, "Features"), (crate::hotkeys::TAB_KEYS, "Keys")] };

/// How each page works, behind the "?" next to its title.
fn page_help(id: u8) -> &'static str {
    use crate::hotkeys::*;
    match id {
        TAB_MAP => "Drag to move, scroll to zoom. Click a marker to set a waypoint. Double-click marks a spot; right-click drops a pin (right-click a pin or the waypoint to remove it). A ring around a marker means it's inside a cave, catacomb or tunnel.",
        TAB_WHERE => "Where most players are at each level, and how much of each region you've explored. Go sets a waypoint to the nearest grace you haven't found there. Stuck on a boss? Leave and come back stronger: explore a region that fits your level, collect Golden Seeds and Sacred Tears, upgrade your weapon, use spirit ashes.",
        TAB_BOSSES | TAB_GRACES => "Nearest first. Click a row to set the waypoint (minimap, compass and full map).",
        TAB_PINS => "Your own markers. Pin where you stand, or right-click the full map.",
        TAB_ITEMS => "Type any item, weapon, spell or armor in the search box: who drops or sells it, which quest or trade gives it, and every spot in the world.",
        TAB_COLLECT => "Upgrade materials and key pickups. Counts come from your save; Go points to the nearest one you haven't picked up.",
        TAB_QUESTS => "Progress is read live from your save (bosses, graces, items, NPC gifts); tick the rest yourself. Follow a quest to get its route on the minimap and tracker; the top one sets the waypoint.",
        TAB_NPCS => "Where each character's questline continues next.",
        TAB_ENDINGS => "Each ending's requirements. Some endings lock each other out: read the steps before committing.",
        TAB_FLOW => "Every questline as a chart: what unlocks what, and what a choice locks out.",
        TAB_CHOICES => "Split points you've reached. Pick a plan and the tracker warns you before you get there, with what it would lock out.",
        TAB_STORAGE => "Everything you carry and everything in the storage chest. Copies of the same item are combined unless they're upgraded or infused differently.",
        TAB_BUILD => "A meta build planned through the whole game: which attribute to level next, what to pick up and where, what to upgrade, and what to use until the build's own gear is in your hands.",
        TAB_TOOLS => "Game menus you can open from anywhere, and the minimap's size.",
        TAB_CHEATS => "Toggles that change how the game plays, and runes. They use the game's own debug switches and are meant for offline play.",
        TAB_GIB => "Add any item to your inventory: search, pick quantity, upgrade level and affinity. Double-click a row to add one.",
        TAB_GIGA => "Add every item of a kind at once, like the Giga Gib in community cheat tables.",
        TAB_MODS => "Every feature can be switched on or off live.",
        TAB_KEYS => "Click Change, then press the new key (Esc cancels). Avoid keys the game uses (WASD, E, Q, R, F, M, G...).",
        _ => "",
    }
}

fn journal(ui: &Ui, st: &mut UiState, d: &UiData, w: f32, h: f32, cam: Option<&Cam>, tiles: Option<&mut crate::maptiles::Tiles>) {
    use crate::hotkeys::{OPEN_TAB, TAB_BUILD, TAB_COLLECT, TAB_WHERE, TAB_STORAGE, TAB_BOSSES, TAB_CHOICES, TAB_ENDINGS, TAB_FLOW, TAB_GRACES, TAB_ITEMS, TAB_MAP, TAB_MODS, TAB_NPCS, TAB_PINS, TAB_QUESTS, TAB_TOOLS};
    use imgui::{StyleColor as C, StyleVar as V};
    let jump = OPEN_TAB.swap(0, Ordering::Relaxed);
    let mut open = true;
    let fonts = fonts();
    let _body = fonts[0].map(|f| ui.push_font(f));
    let e = em(ui);
    let k = h / 1080.0 * e.max(1.0);
    let mut win = ui.window("erqol")
        .size([(1300.0 * k).min(w - 40.0), (820.0 * k).min(h - 40.0)], Condition::FirstUseEver)
        .position([w * 0.5 - (650.0 * k).min(w * 0.5 - 20.0), h * 0.07], Condition::FirstUseEver)
        .size_constraints([760.0 * e, 480.0 * e], [w, h])
        .title_bar(false).collapsible(false).scroll_bar(false).scrollable(false);
    if let Some(p) = st.win_pos { win = win.position(p, Condition::Always); }
    let _pad = ui.push_style_var(V::WindowPadding([0.0, 0.0]));
    win.build(|| {
            drop(_pad);
            let wpos = ui.window_pos();
            if let Some(q) = DEV_QUERY.lock().unwrap().take() { st.search_gen += 1; st.query = q; }
            if ui.io().key_ctrl && ui.is_key_pressed(imgui::Key::F) { st.focus_search = true; }
            let searching = !st.query.trim().is_empty();
            let q = st.query.clone();
            let quest_hit = |x: &&QuestView| matches(&q, &[&x.name, &x.kind, &x.region, &x.summary]) || x.steps.iter().any(|s| !q.is_empty() && matches(&q, &[&s.text]));
            let quests: Vec<&QuestView> = d.quests.iter().filter(quest_hit).collect();
            let mut npcs: Vec<&QuestView> = quests.iter().copied().filter(|x| is_npc(x)).collect();
            // In progress first, then not started, then finished, then lost.
            npcs.sort_by_key(|x| if x.ended.is_some() { 3 } else if x.complete() { 2 } else if x.started { 0 } else { 1 });
            let endings: Vec<&QuestView> = quests.iter().copied().filter(|x| x.kind == "Ending").collect();
            let bosses: Vec<_> = d.places.iter().filter(|p| p.kind == Kind::Boss && matches(&q, &[&p.name, &p.region, "boss"])).collect();
            let graces: Vec<_> = d.places.iter().filter(|p| p.kind == Kind::Grace && matches(&q, &[&p.name, &p.region, "grace"])).collect();
            let pins = st.pins();
            if jump != 0 { st.page = jump; }
            if st.page == 0 { st.page = if st.view.page != 0 { st.view.page } else { TAB_MAP }; }
            // Match counts per page, shown in the sidebar only while searching.
            let hits = |id: u8| -> Option<usize> {
                Some(match id {
                    TAB_QUESTS => quests.len(), TAB_NPCS => npcs.len(), TAB_ENDINGS => endings.len(),
                    TAB_BOSSES => bosses.len(), TAB_GRACES => graces.len(),
                    TAB_PINS => pins.iter().filter(|p| matches(&q, &[&p.name])).count(),
                    TAB_STORAGE => d.items.iter().filter(|i| matches(&q, &[&i.name])).count(),
                    _ => return None,
                })
            };


            // Sidebar: brand (drag to move the window), search, the grouped pages, Settings at the bottom.
            let side = (212.0 * e).round();
            let full_h = ui.content_region_avail()[1];
            {
                let _bg = ui.push_style_color(C::ChildBg, [0.085, 0.085, 0.095, 1.0]);
                let _p = ui.push_style_var(V::WindowPadding([12.0 * e, 14.0 * e]));
                let _sp = ui.push_style_var(V::ItemSpacing([8.0 * e, 3.0 * e]));
                ui.child_window("nav").size([side, full_h]).always_use_window_padding(true).build(|| {
                    // Brand row doubles as the window's drag handle.
                    let p0 = ui.cursor_pos();
                    ui.invisible_button("##drag", [side - 24.0 * e, 34.0 * e]);
                    if ui.is_item_active() && ui.is_mouse_dragging(imgui::MouseButton::Left) {
                        let dlt = ui.io().mouse_delta;
                        st.win_pos = Some([wpos[0] + dlt[0], wpos[1] + dlt[1]]);
                    }
                    if ui.is_item_hovered() { ui.set_mouse_cursor(Some(imgui::MouseCursor::ResizeAll)); }
                    ui.set_cursor_pos([p0[0] + 4.0 * e, p0[1] + 2.0 * e]);
                    { let _f = fonts[2].map(|f| ui.push_font(f)); ui.text_colored(GOLD, "erqol"); }
                    ui.same_line();
                    ui.set_cursor_pos([ui.cursor_pos()[0], p0[1] + 10.0 * e]);
                    ui.text_disabled(concat!("v", env!("CARGO_PKG_VERSION")));
                    ui.set_cursor_pos([p0[0], p0[1] + 42.0 * e]);
                    // Search with its icon inside the box.
                    {
                        let _r = ui.push_style_var(V::FrameRounding(7.0 * e));
                        let _fp = ui.push_style_var(V::FramePadding([30.0 * e, 6.0 * e]));
                        ui.set_next_item_width(-1.0);
                        if st.focus_search { ui.set_keyboard_focus_here(); st.focus_search = false; }
                        let sp = ui.cursor_screen_pos();
                        ui.input_text(format!("##search{}", st.search_gen), &mut st.query).hint("Search").build();
                        st.search_active = ui.is_item_active();
                        let dl = ui.get_window_draw_list();
                        dl.add_text([sp[0] + 10.0 * e, sp[1] + 6.0 * e], ImColor32::from_rgba(140, 140, 150, 255), "\u{e721}");
                        if !searching {
                            let t = "Ctrl+F";
                            let tw = ui.calc_text_size(t)[0];
                            dl.add_text([sp[0] + side - 24.0 * e - tw - 10.0 * e, sp[1] + 6.0 * e], ImColor32::from_rgba(95, 95, 104, 255), t);
                        }
                    }
                    if searching {
                        ui.dummy([0.0, 2.0 * e]);
                        if ui.small_button("Clear search") { st.query.clear(); }
                    }
                    // Row height: 32 at 17 px text, smaller when the groups wouldn't fit the window's height.
                    let rows = nav_groups().iter().map(|g| g.1.len()).sum::<usize>() as f32 + 1.0;
                    let fixed = nav_groups().len() as f32 * (12.0 * e + ui.text_line_height()) + 24.0 * e;
                    let ih = (32.0 * e).min(((ui.content_region_avail()[1] - fixed) / rows).max(22.0 * e)).floor();
                    let gap = if ih < 32.0 * e { 4.0 * e } else { 10.0 * e };
                    let item = |ui: &Ui, st: &mut UiState, en: &Entry| {
                        let on = en.pages.iter().any(|p| p.0 == st.page);
                        let n: Option<usize> = if searching { en.pages.iter().filter_map(|p| hits(p.0)).reduce(|a, b| a + b) } else { None };
                        // Cheats show how many are on, so none stays on by accident.
                        let n = n.or_else(|| (en.pages[0].0 == crate::hotkeys::TAB_CHEATS).then(|| crate::cheats::active(&crate::cfg())).filter(|k| *k > 0));
                        let p = ui.cursor_screen_pos();
                        let iw = ui.content_region_avail()[0];
                        if ui.invisible_button(format!("##nav{}", en.pages[0].0), [iw, ih]) && !on { st.page = en.pages[0].0; }
                        let hov = ui.is_item_hovered();
                        let dl = ui.get_window_draw_list();
                        if on || hov {
                            let bg = if on { ImColor32::from_rgba(219, 184, 115, 30) } else { ImColor32::from_rgba(255, 255, 255, 10) };
                            dl.add_rect(p, [p[0] + iw, p[1] + ih], bg).filled(true).rounding(7.0 * e).build();
                        }
                        if on { dl.add_rect([p[0], p[1] + 8.0 * e], [p[0] + 3.0 * e, p[1] + ih - 8.0 * e], ImColor32::from_rgba(230, 194, 122, 255)).filled(true).rounding(2.0).build(); }
                        let ty = p[1] + (ih - ui.text_line_height()) * 0.5;
                        let (ic, tc) = if on { ([230, 194, 122], [240, 226, 196]) } else if hov { ([200, 200, 208], [235, 235, 238]) } else { ([130, 130, 140], [196, 196, 202]) };
                        dl.add_text([p[0] + 14.0 * e, ty], ImColor32::from_rgb(ic[0], ic[1], ic[2]), en.icon);
                        dl.add_text([p[0] + 42.0 * e, ty], ImColor32::from_rgb(tc[0], tc[1], tc[2]), en.label);
                        if let Some(n) = n {
                            let t = n.to_string();
                            let tw = ui.calc_text_size(&t)[0];
                            let c = if n > 0 { ImColor32::from_rgb(230, 194, 122) } else { ImColor32::from_rgb(95, 95, 104) };
                            dl.add_text([p[0] + iw - tw - 10.0 * e, ty], c, &t);
                        }
                    };
                    for (g, entries) in nav_groups() {
                        ui.dummy([0.0, gap]);
                        ui.set_cursor_pos([ui.cursor_pos()[0] + 14.0 * e, ui.cursor_pos()[1]]);
                        { let _f = fonts[1].map(|f| ui.push_font(f)); let _s = ui.push_style_var(V::Alpha(0.9)); ui.text_colored([0.56, 0.56, 0.6, 1.0], g); }
                        ui.dummy([0.0, 2.0 * e]);
                        for en in entries { item(ui, st, en); }
                    }
                    let bottom = ui.window_content_region_max()[1] - ih;
                    if ui.cursor_pos()[1] < bottom { ui.set_cursor_pos([ui.cursor_pos()[0], bottom]); }
                    item(ui, st, &SETTINGS);
                });
            }
            // Hairline between the sidebar and the page.
            {
                let dl = ui.get_window_draw_list();
                let x = wpos[0] + side;
                dl.add_line([x, wpos[1]], [x, wpos[1] + full_h], ImColor32::from_rgba(255, 255, 255, 18)).build();
            }
            ui.same_line_with_spacing(0.0, 0.0);
            let _p = ui.push_style_var(V::WindowPadding([24.0 * e, 18.0 * e]));
            ui.child_window("page").size([0.0, full_h]).always_use_window_padding(true).build(|| {
                drop(_p);
                // Close button, top right.
                {
                    let sz = 28.0 * e;
                    let cp = ui.cursor_pos();
                    ui.set_cursor_pos([ui.window_content_region_max()[0] - sz + 8.0 * e, 8.0 * e]);
                    let p = ui.cursor_screen_pos();
                    if ui.invisible_button("##close", [sz, sz]) { open = false; }
                    let hov = ui.is_item_hovered();
                    let dl = ui.get_window_draw_list();
                    if hov { dl.add_rect(p, [p[0] + sz, p[1] + sz], ImColor32::from_rgba(255, 255, 255, 16)).filled(true).rounding(6.0 * e).build(); }
                    let tw = ui.calc_text_size("\u{e711}");
                    dl.add_text([p[0] + (sz - tw[0]) * 0.5, p[1] + (sz - tw[1]) * 0.5], if hov { ImColor32::from_rgb(240, 240, 240) } else { ImColor32::from_rgb(140, 140, 150) }, "\u{e711}");
                    if hov { ui.tooltip_text("Close"); }
                    ui.set_cursor_pos(cp);
                }
                // Page header: icon and title, help, then the sub-pages as underline tabs.
                let groups = nav_groups();
                let entry = groups.iter().flat_map(|g| g.1.iter()).chain(std::iter::once(&SETTINGS)).find(|en| en.pages.iter().any(|p| p.0 == st.page));
                if let Some(en) = entry {
                    {
                        let _f = fonts[2].map(|f| ui.push_font(f));
                        ui.text_colored(GOLD, en.icon);
                        ui.same_line_with_spacing(0.0, 10.0 * e);
                        ui.text(en.label);
                    }
                    let hp = page_help(st.page);
                    if !hp.is_empty() { help(ui, hp); }
                    if en.pages.len() > 1 {
                        ui.dummy([0.0, 2.0 * e]);
                        let cur = en.pages.iter().position(|p| p.0 == st.page).unwrap_or(0);
                        let labels: Vec<&str> = en.pages.iter().map(|p| p.1).collect();
                        if let Some(i) = tabs(ui, &labels, cur) { st.page = en.pages[i].0; }
                    }
                    ui.dummy([0.0, 8.0 * e]);
                }
                match st.page {
                    TAB_MAP => mapview::tab(ui, st, d, cam, tiles),
                    TAB_QUESTS => quests_tab(ui, st, d, &quests),
                    TAB_NPCS => npcs_tab(ui, st, d, &npcs),
                    TAB_ENDINGS => endings_tab(ui, st, d, &endings),
                    TAB_BOSSES => places_tab(ui, st, d, &bosses, "Defeated"),
                    TAB_GRACES => places_tab(ui, st, d, &graces, "Found"),
                    TAB_ITEMS => {
                        if q.trim().is_empty() {
                            ui.dummy([0.0, 40.0 * k]);
                            ui.text_disabled("Type an item name in the search box (Ctrl+F).");
                        } else {
                            let spots: Vec<_> = d.places.iter().filter(|p| p.kind == Kind::Item && matches(&q, &[&p.name, &p.region])).collect();
                            let how = howto::section(ui, st, d, &q);
                            if !spots.is_empty() { ui.dummy([0.0, 4.0]); heading(ui, "In the world"); }
                            if !spots.is_empty() || !how { places_tab(ui, st, d, &spots, "Picked up"); }
                        }
                    }
                    TAB_STORAGE => storage::tab(ui, st, d),
                    TAB_BUILD => build::tab(ui, st, d),
                    TAB_COLLECT => collect::tab(ui, st, d),
                    TAB_WHERE => whereto::tab(ui, st, d),
                    TAB_FLOW => flow::tab(ui, st, d),
                    TAB_CHOICES => choices_tab(ui, st, d),
                    TAB_PINS => pins_tab(ui, st, d, &pins),
                    TAB_TOOLS => tools_tab(ui, st, d),
                    crate::hotkeys::TAB_CHEATS => cheats::player(ui, d),
                    crate::hotkeys::TAB_GIB => cheats::item_gib(ui),
                    crate::hotkeys::TAB_GIGA => cheats::giga_gib(ui),
                    TAB_MODS => settings::mods_tab(ui, st),
                    _ => settings::keys_tab(ui, st),
                }
            });
        });
    // Esc closes the manager, unless it's closing a popup or leaving a text field first.
    if ui.is_key_pressed(imgui::Key::Escape) && (!ui.is_any_item_active() || (st.search_active && st.query.is_empty())) && !unsafe { imgui::sys::igIsPopupOpen(c"".as_ptr(), imgui::sys::ImGuiPopupFlags_AnyPopupId as i32) } { open = false; }
    if !open { crate::hotkeys::set_journal(false); }
    if st.page != st.view.page { st.view.page = st.page; st.save_view(); }
}

const WARN: [f32; 4] = [1.0, 0.6, 0.35, 1.0];

/// One split point: the question, each option's outcome, what it ends, and your pick.
fn choice_widget(ui: &Ui, st: &mut UiState, d: &UiData, c: &crate::quests::Choice) {
    let _id = ui.push_id(c.id.as_str());
    let made = d.choices_made.get(&c.id).copied();
    let plan = st.plans().get(&c.id).copied();
    ui.indent();
    ui.text_colored(GOLD, format!("Choice: {}", c.question));
    for (i, o) in c.option.iter().enumerate() {
        let _oid = ui.push_id_usize(i);
        if made.is_some() {
            ui.text_colored(if made == Some(i) { DONE } else { DIM }, format!("{} {}", if made == Some(i) { "[chosen]" } else { "        " }, o.label));
        } else if ui.radio_button_bool(&o.label, plan == Some(i)) {
            st.set_plan(&c.id, if plan == Some(i) { None } else { Some(i) });
        }
        ui.indent();
        ui.text_colored(DIM, &o.result);
        let ends: Vec<&str> = o.ends.iter().filter_map(|e| d.quests.iter().find(|q| &q.id == e)).map(|q| q.name.as_str()).collect();
        if !ends.is_empty() { ui.text_colored(WARN, format!("Ends: {}", ends.join(", "))); }
        ui.unindent();
    }
    ui.unindent();
}

/// Every split point in the game, with what you chose or plan to choose.
fn choices_tab(ui: &Ui, st: &mut UiState, d: &UiData) {
    ui.checkbox("Show ones I haven't reached (spoilers)", &mut st.flow.spoilers);
    ui.dummy([0.0, 2.0]);
    let hidden = crate::quests::choices().iter().filter(|c| !st.flow.spoilers && !flow::seen(d, c)).count();
    ui.child_window("choices").build(|| {
        for c in crate::quests::choices() {
            if !matches(&st.query, &[&c.question, &c.quest]) || !(st.flow.spoilers || flow::seen(d, c)) { continue; }
            let q = d.quests.iter().find(|q| q.id == c.quest);
            heading(ui, q.map(|q| q.name.as_str()).unwrap_or(&c.quest));
            choice_widget(ui, st, d, c);
            ui.dummy([0.0, 4.0]);
            ui.separator();
        }
        if hidden > 0 { ui.text_disabled(format!("{hidden} more come up later; they stay hidden until you reach them.")); }
    });
}

/// NPC questlines (base game "npc_*" and the DLC's character quests).
fn is_npc(q: &QuestView) -> bool {
    q.id.starts_with("npc_") || (q.id.starts_with("dlc_") && !matches!(q.id.as_str(), "dlc_enter" | "dlc_main" | "dlc_optional"))
}

fn status_of(q: &QuestView) -> (&'static str, [f32; 4]) {
    if q.ended.is_some() { ("Ended", [0.85, 0.45, 0.35, 1.0]) } else if q.complete() { ("Done", DONE) } else if q.started { ("In progress", GOLD) } else { ("Not started", DIM) }
}

/// One row per character: status, where their questline continues, Follow / Go / Details.
fn npcs_tab(ui: &Ui, st: &mut UiState, d: &UiData, list: &[&QuestView]) {
    let tracked = st.tracked();
    let mut act: Option<(u8, String, Option<Waypoint>)> = None;
    let flags = imgui::TableFlags::ROW_BG | imgui::TableFlags::SCROLL_Y | imgui::TableFlags::SIZING_STRETCH_PROP | imgui::TableFlags::BORDERS_INNER_H;
    if let Some(_t) = ui.begin_table_with_flags("npcs", 4, flags) {
        ui.table_setup_scroll_freeze(0, 1);
        head(ui, &[("Character", 0.36), ("Status", 140.0), ("Next", 0.64), ("", 200.0)]);
        for (i, q) in list.iter().enumerate() {
            let _id = ui.push_id_usize(i);
            let (stxt, scol) = status_of(q);
            let is_t = tracked.contains(&q.id);
            ui.table_next_row();
            ui.table_next_column();
            { let _w = ui.push_text_wrap_pos_with_pos(0.0); ui.text_colored(if is_t { GOLD } else { TEXT }, format!("{}{}", if is_t { "\u{25c6} " } else { "" }, q.name)); }
            ui.table_next_column();
            badge(ui, &format!("{stxt}  {}/{}", q.done, q.steps.len()), scol);
            ui.table_next_column();
            let mut go = None;
            if let Some(n) = q.next() {
                let _w = ui.push_text_wrap_pos_with_pos(0.0);
                ui.text_colored(DIM, &n.text);
                if let (Some(at), Some(lbl)) = (n.at, n.at_label.as_ref()) { go = Some(Waypoint { label: lbl.clone(), pos: at }); }
                if let Some((npc, at, pos)) = &q.back {
                    ui.text_colored([0.6, 0.78, 1.0, 1.0], format!("Then back to {npc} at {at}"));
                    if go.is_none() { go = pos.map(|pos| Waypoint { label: format!("{npc} ({at})"), pos }); }
                }
            }
            ui.table_next_column();
            if ui.small_button(if is_t { "Unfollow" } else { "Follow" }) { act = Some((0, q.id.clone(), None)); }
            ui.same_line();
            if ui.small_button("Steps") { act = Some((1, q.id.clone(), None)); }
            if let Some(w) = go {
                ui.same_line();
                if ui.small_button("Go") { act = Some((2, q.id.clone(), Some(w.clone()))); }
                if ui.is_item_hovered() {
                    let dist = d.player.filter(|p| p.world == w.pos.world).map(|p| format!(" ({})", dist_label(p.dist2d(&w.pos)))).unwrap_or_default();
                    ui.tooltip_text(format!("Waypoint: {}{dist}", w.label));
                }
            }
        }
    }
    if list.is_empty() { empty(ui, "\u{e721}", "No matching characters"); }
    match act {
        Some((0, id, _)) => st.toggle_track(&id),
        Some((1, id, _)) => { st.selected_quest = Some(id); st.page = crate::hotkeys::TAB_QUESTS; }
        Some((_, _, Some(w))) => st.waypoint = Some(w),
        _ => {}
    }
}

/// Endings with their requirements and progress.
fn endings_tab(ui: &Ui, st: &mut UiState, _d: &UiData, list: &[&QuestView]) {
    let tracked = st.tracked();
    let mut toggle = None;
    let mut go = None;
    ui.child_window("endings").build(|| {
        for (i, q) in list.iter().enumerate() {
            let _id = ui.push_id_usize(i);
            let (stxt, scol) = status_of(q);
            let open = ui.collapsing_header(format!("{}###end{i}", q.name), imgui::TreeNodeFlags::ALLOW_ITEM_OVERLAP);
            ui.same_line_with_pos(ui.window_content_region_max()[0] - 230.0 * em(ui));
            ui.text_colored(scol, format!("{stxt} {}/{}", q.done, q.steps.len()));
            ui.same_line_with_pos(ui.window_content_region_max()[0] - 80.0 * em(ui));
            let is_t = tracked.contains(&q.id);
            if ui.small_button(if is_t { "Unfollow" } else { "Follow" }) { toggle = Some(q.id.clone()); }
            if !open { continue; }
            ui.indent();
            if !q.summary.is_empty() { ui.text_wrapped(&q.summary); }
            for (j, sv) in q.steps.iter().enumerate() {
                let _sid = ui.push_id_usize(1000 + j);
                ui.text_colored(if sv.done { DONE } else { DIM }, if sv.done { "\u{2713}" } else { "\u{25c7}" });
                ui.same_line();
                { let _c = sv.done.then(|| ui.push_style_color(imgui::StyleColor::Text, DIM)); ui.text_wrapped(&sv.text); }
                if let (Some(at), Some(lbl)) = (sv.at.filter(|_| !sv.done), sv.at_label.as_ref()) {
                    ui.same_line();
                    if ui.small_button("Go") { go = Some(Waypoint { label: lbl.clone(), pos: at }); }
                }
            }
            ui.unindent();
            ui.dummy([0.0, 4.0]);
        }
        if list.is_empty() { ui.text_disabled("No matching endings."); }
    });
    if let Some(id) = toggle { st.toggle_track(&id); }
    if let Some(w) = go { st.waypoint = Some(w); }
}

fn quests_tab(ui: &Ui, st: &mut UiState, d: &UiData, list: &[&QuestView]) {
    let hh = ui.content_region_avail()[1];
    let tracked = st.tracked();
    let status = |q: &QuestView| if q.complete() || q.ended.is_some() { 2 } else if q.started { 0 } else { 1 };
    let mut list: Vec<&QuestView> = list.to_vec();
    let rank = |k: &str| match k { "Main Story" => 0, "Ending" => 1, "NPC Quest" => 2, "Shadow of the Erdtree" => 3, _ => 4 };
    list.sort_by_key(|q| rank(&q.kind)); // stable: keeps the data file's order inside each group
    let list = list.as_slice();
    ui.child_window("qlist").size([ui.content_region_avail()[0] * 0.40, hh]).build(|| {
        // What to do next: the guide's own plan (top 3), each with a waypoint button.
        let plan = guide::plan(st, d);
        if !plan.is_empty() {
            heading(ui, "Up next");
            let mut go: Option<Waypoint> = None;
            for (i, g) in plan.iter().take(3).enumerate() {
                let _id = ui.push_id_usize(1000 + i);
                if let Some((l, p)) = &g.place {
                    if ui.small_button("Go") { go = Some(Waypoint { label: format!("{}: {}", g.quest.name, l), pos: *p }); }
                    if ui.is_item_hovered() { ui.tooltip_text(format!("Waypoint: {l}")); }
                    ui.same_line();
                }
                ui.text_colored(GOLD, &g.quest.name);
                if let Some(f) = g.for_quest { ui.same_line(); ui.text_disabled(format!("for {}", f.name)); }
                ui.indent_by(4.0);
                { let _c = ui.push_style_color(imgui::StyleColor::Text, DIM); ui.text_wrapped(&g.step); }
                if let Some(w) = &g.warn { ui.text_colored(WARN, format!("\u{26a0} {w}")); }
                ui.unindent_by(4.0);
            }
            if let Some(w) = go { st.waypoint = Some(w); }
            ui.dummy([0.0, 6.0]);
        }
        if !tracked.is_empty() {
            heading(ui, "Following");
            help(ui, "The top one sets the waypoint. Reorder with the arrows.");
            let mut act: Option<(String, i32)> = None;
            for (i, id) in tracked.iter().enumerate() {
                let Some(q) = d.quests.iter().find(|q| &q.id == id) else { continue };
                let _id = ui.push_id_usize(5000 + i);
                if ui.small_button("\u{25b2}") { act = Some((id.clone(), -1)); }
                ui.same_line_with_spacing(0.0, 2.0);
                if ui.small_button("\u{25bc}") { act = Some((id.clone(), 1)); }
                ui.same_line_with_spacing(0.0, 2.0);
                if ui.small_button("\u{2715}") { act = Some((id.clone(), 0)); }
                if ui.is_item_hovered() { ui.tooltip_text("Stop following"); }
                ui.same_line();
                if ui.selectable_config(format!("{}  {}/{}", q.name, q.done, q.steps.len())).selected(st.selected_quest.as_deref() == Some(id)).build() {
                    st.selected_quest = Some(id.clone());
                }
            }
            match act { Some((id, 0)) => st.toggle_track(&id), Some((id, by)) => st.move_track(&id, by), None => {} }
            ui.dummy([0.0, 6.0]);
        }
        let labels: Vec<String> = ["Active", "Not started", "Done", "All"].iter().enumerate()
            .map(|(i, name)| format!("{name} {}", if i == 3 { list.len() } else { list.iter().filter(|q| status(q) == i as u8).count() })).collect();
        let lr: Vec<&str> = labels.iter().map(|s| s.as_str()).collect();
        if let Some(i) = seg(ui, "qf", &lr, st.quest_filter as usize) { st.quest_filter = i as u8; }
        ui.dummy([0.0, 2.0]);
        let mut last_kind = "";
        let shown: Vec<&&QuestView> = list.iter().filter(|q| st.quest_filter == 3 || status(q) == st.quest_filter).collect();
        for q in &shown {
            if q.kind != last_kind { ui.dummy([0.0, 2.0]); ui.text_disabled(q.kind.to_uppercase()); last_kind = &q.kind; }
            let mark = if q.complete() { "\u{2713} " } else if q.ended.is_some() { "\u{2715} " } else if tracked.contains(&q.id) { "\u{25c6} " } else if q.started { "\u{25c7} " } else { "    " };
            let sel = st.selected_quest.as_deref() == Some(&q.id);
            if ui.selectable_config(format!("{mark}{}  {}/{}###{}", q.name, q.done, q.steps.len(), q.id)).selected(sel).build() {
                st.selected_quest = Some(q.id.clone());
            }
        }
        if shown.is_empty() { empty(ui, "\u{e721}", "No matching quests"); }
    });
    vdiv(ui, hh);
    ui.child_window("qdetail").size([0.0, hh]).build(|| {
        // Nothing picked yet: open on the quest you're following.
        if st.selected_quest.is_none() { st.selected_quest = st.tracked().first().cloned(); }
        let Some(q) = st.selected_quest.clone().and_then(|id| d.quests.iter().find(|q| q.id == id)) else {
            empty(ui, "\u{e762}", "Pick a quest on the left");
            return;
        };
        let is_tracked = tracked.contains(&q.id);
        { let _f = fonts()[2].map(|f| ui.push_font(f)); ui.text(&q.name); }
        align_right(ui, 100.0 * em(ui));
        if ui.button_with_size(if is_tracked { "Following" } else { "Follow" }, [100.0 * em(ui), 0.0]) { st.toggle_track(&q.id); }
        if is_tracked && ui.is_item_hovered() { ui.tooltip_text("Click to stop following"); }
        let (stxt, scol) = status_of(q);
        badge(ui, &format!("{stxt}  {}/{}", q.done, q.steps.len()), scol);
        ui.same_line();
        ui.text_colored(DIM, format!("\u{b7}  {}  \u{b7}  {}", q.kind, q.region));
        if !q.summary.is_empty() { let _c = ui.push_style_color(imgui::StyleColor::Text, DIM); ui.text_wrapped(&q.summary); }
        if let Some((npc, at, _)) = &q.back { ui.text_colored([0.6, 0.78, 1.0, 1.0], format!("Go back to {npc} at {at} for more.")); }
        if let Some(e) = &q.ended { ui.text_colored(WARN, e); }
        if !q.note.is_empty() { ui.text_colored(DIM, &q.note); }
        for (c, i, made) in guide::threats(st, d, q) {
            ui.text_colored(WARN, format!("{} \"{}\" ({}) ends this questline.", if made { "You chose" } else { "Your plan" }, c.option[i].label, c.question));
        }
        ui.dummy([0.0, 4.0]);
        ui.separator();
        ui.dummy([0.0, 2.0]);
        let mut toggle = None;
        let mut go = None;
        for (i, sv) in q.steps.iter().enumerate() {
            let _id = ui.push_id_usize(i);
            let mut done = sv.done;
            if sv.auto {
                // Ticks itself from the save: a check when done, an empty diamond until then.
                if sv.done { ui.text_colored(DONE, " \u{2713} "); } else { ui.text_colored(DIM, " \u{25c7} "); }
                if ui.is_item_hovered() { ui.tooltip_text("Ticks itself when the game records it"); }
            } else if ui.checkbox("##d", &mut done) {
                toggle = Some(sv.key.clone());
            }
            ui.same_line();
            let col = if sv.done { DIM } else if q.next().map(|n| n.key == sv.key).unwrap_or(false) { GOLD } else { [0.9, 0.9, 0.9, 1.0] };
            {
                let _c = ui.push_style_color(imgui::StyleColor::Text, col);
                ui.text_wrapped(&sv.text);
            }
            if !sv.done { if let Some(wn) = &sv.warn { ui.text_colored(WARN, format!("      \u{26a0} {wn}")); } }
            if !sv.done { if let Some(r) = sv.requires.as_ref().and_then(|r| d.quests.iter().find(|x| &x.id == r)).filter(|r| !r.complete()) {
                ui.text_colored(DIM, format!("      Needs \"{}\" first ({}/{}).", r.name, r.done, r.steps.len()));
            } }
            if let Some(c) = crate::quests::choices().iter().find(|c| c.quest == q.id && c.step == i).filter(|c| st.flow.spoilers || flow::seen(d, c)) { choice_widget(ui, st, d, c); }
            if let (Some(at), Some(lbl)) = (sv.at, sv.at_label.as_ref()) {
                let dist = d.player.filter(|p| p.world == at.world).map(|p| format!(" ({})", dist_label(p.dist2d(&at)))).unwrap_or_default();
                ui.text_colored(DIM, format!("      \u{25c6} {lbl}{dist}"));
                ui.same_line();
                if ui.small_button("Go") { go = Some(Waypoint { label: lbl.clone(), pos: at }); }
            }
        }
        if d.ng > 0 { ui.text_disabled(format!("NG+{}: items kept from earlier cycles don't count; only this cycle's progress does.", d.ng)); }
        if let Some(k) = toggle { crate::quests::toggle_tick(&d.char_name, &k); }
        if let Some(wp) = go { st.waypoint = Some(wp); }
    });
}

fn places_tab(ui: &Ui, st: &mut UiState, d: &UiData, list: &[&crate::world::Place], done_word: &str) {
    ui.checkbox(format!("Hide {}", done_word.to_lowercase()), &mut st.hide_done);
    if st.waypoint.is_some() {
        align_right(ui, 130.0 * em(ui));
        if ui.button_with_size("Clear waypoint", [130.0 * em(ui), 0.0]) { st.waypoint = None; }
    }
    let mut sorted: Vec<_> = list.iter().copied().filter(|p| !(st.hide_done && p.done)).collect();
    let dist_of = |q: Option<GPos>| match (d.player, q) { (Some(p), Some(q)) if p.world == q.world => q.dist2d(&p), _ => f32::MAX };
    sorted.sort_by(|a, b| dist_of(a.pos).total_cmp(&dist_of(b.pos)));
    let flags = imgui::TableFlags::ROW_BG | imgui::TableFlags::SCROLL_Y | imgui::TableFlags::SIZING_STRETCH_PROP | imgui::TableFlags::PAD_OUTER_X;
    let boss = list.first().is_some_and(|p| p.kind == Kind::Boss);
    let Some(_t) = ui.begin_table_with_flags("places", if boss { 5 } else { 3 }, flags) else { return };
    let tries = st.journal.get(&st.char_name).map(|j| j.tries.clone()).unwrap_or_default();
    ui.table_setup_scroll_freeze(0, 1);
    if boss { head(ui, &[("Name", 0.36), ("Region", 0.22), ("Weak to", 0.24), ("Tries", 70.0), ("Distance", 0.12)]); } else { head(ui, &[("Name", 0.55), ("Region", 0.3), ("Distance", 0.15)]); }
    let wp = st.waypoint.as_ref().map(|w| w.label.clone());
    for (i, pl) in sorted.iter().enumerate() {
        let _id = ui.push_id_usize(i);
        ui.table_next_row();
        ui.table_next_column();
        let _c = pl.done.then(|| ui.push_style_color(imgui::StyleColor::Text, DIM));
        let here = wp.as_deref() == Some(&*pl.name);
        if ui.selectable_config(format!("{}{}", pl.name, if pl.done { "  \u{2713}" } else { "" })).selected(here).span_all_columns(true).build() {
            if let Some(pos) = pl.pos { st.waypoint = Some(Waypoint { label: pl.name.to_string(), pos }); }
        }
        let info = if boss { crate::items::boss(pl.id) } else { None };
        if ui.is_item_hovered() {
            match &info {
                Some(b) => ui.tooltip(|| boss_card(ui, &pl.name, b, pl.pos.is_some())),
                None => ui.tooltip_text(if pl.pos.is_some() { "Set waypoint" } else { "No known position" }),
            }
        }
        ui.table_next_column();
        ui.text_colored(DIM, &pl.region);
        if boss {
            ui.table_next_column();
            if let Some(b) = &info { ui.text(b.weak().join(", ")); }
            ui.table_next_column();
            if let Some(n) = tries.get(&pl.id).filter(|n| **n > 0) { ui.text_colored(DIM, n.to_string()); }
        }
        ui.table_next_column();
        let dist = match (d.player, pl.pos) {
            (Some(p), Some(q)) if p.world == q.world => dist_label(p.dist2d(&q)),
            (_, Some(q)) => if q.world == 61 { "Shadow realm".into() } else { "Lands Between".into() },
            _ => String::new(),
        };
        ui.text_colored(DIM, dist);
    }
    if sorted.is_empty() { ui.table_next_row(); ui.table_next_column(); ui.text_disabled("Nothing matches."); }
}

/// Boss hover card: damage negation (red = takes extra, green = shrugs off) and status resistance.
fn boss_card(ui: &Ui, name: &str, b: &crate::items::Boss, pos: bool) {
    use crate::items::{ABSORB, STATUS};
    let e = em(ui);
    { let _f = fonts()[1].map(|f| ui.push_font(f)); ui.text_colored(GOLD, name); }
    ui.dummy([0.0, 2.0 * e]);
    let col = |v: f32| if v < 0.0 { [0.95, 0.5, 0.45, 1.0] } else if v >= 40.0 { [0.55, 0.8, 0.55, 1.0] } else { [0.9, 0.9, 0.9, 1.0] };
    let x = ui.cursor_pos()[0];
    ui.text_disabled("NEGATION");
    ui.same_line_with_pos(x + 190.0 * e);
    ui.text_disabled("RESISTANCE");
    for k in 0..8 {
        ui.text_colored(DIM, ABSORB[k]);
        ui.same_line_with_pos(x + 92.0 * e);
        ui.text_colored(col(b.absorb[k]), format!("{:>4.0}%", b.absorb[k]));
        if k < 7 {
            ui.same_line_with_pos(x + 190.0 * e);
            ui.text_colored(DIM, STATUS[k]);
            ui.same_line_with_pos(x + 300.0 * e);
            let r = b.resist[k];
            if r >= 999 { ui.text_disabled("Immune"); } else { ui.text_colored(if r < 200 { [0.55, 0.8, 0.55, 1.0] } else { [0.9, 0.9, 0.9, 1.0] }, r.to_string()); }
        }
    }
    ui.dummy([0.0, 2.0 * e]);
    ui.text_disabled(if pos { "Base values (NG+ adds more).  Click: set waypoint" } else { "Base values (NG+ adds more).  No known position" });
}

fn pins_tab(ui: &Ui, st: &mut UiState, d: &UiData, pins: &[Pin]) {
    ui.set_next_item_width(240.0 * em(ui));
    let enter = ui.input_text("##pin", &mut st.pin_name).hint("Name (optional)").enter_returns_true(true).build();
    ui.same_line();
    if (ui.button("Pin where I stand") || enter) && d.player.is_some() {
        let p = d.player.unwrap();
        let name = if st.pin_name.trim().is_empty() { format!("Pin {}", pins.len() + 1) } else { st.pin_name.trim().to_string() };
        let layer = d.map_layer;
        st.me().pins.push(Pin { name, world: p.world, x: p.x, y: p.y, z: p.z, layer });
        st.pin_name.clear();
        st.save();
    }
    ui.dummy([0.0, 4.0]);
    let mut remove = None;
    let mut rename = None;
    let flags = imgui::TableFlags::ROW_BG | imgui::TableFlags::SCROLL_Y | imgui::TableFlags::SIZING_STRETCH_PROP;
    if pins.is_empty() { empty(ui, "\u{e7c1}", "No pins yet: stand somewhere and pin it"); }
    else if let Some(_t) = ui.begin_table_with_flags("pins", 3, flags) {
        head(ui, &[("Pin", 0.6), ("Distance", 0.15), ("", 130.0)]);
        for (i, pin) in pins.iter().enumerate() {
            if !matches(&st.query, &[&pin.name]) { continue; }
            let _id = ui.push_id_usize(i);
            let gp = GPos { world: pin.world, x: pin.x, y: pin.y, z: pin.z };
            ui.table_next_row();
            ui.table_next_column();
            if st.rename.as_ref().is_some_and(|r| r.0 == i) {
                ui.set_next_item_width(-1.0);
                let mut done = false;
                if let Some((_, t)) = st.rename.as_mut() { done = ui.input_text("##rn", t).enter_returns_true(true).build(); }
                if done { rename = st.rename.take(); }
            } else if ui.selectable_config(&pin.name).span_all_columns(false).build() {
                st.waypoint = Some(Waypoint { label: pin.name.clone(), pos: gp });
            }
            if ui.is_item_hovered() && st.rename.is_none() { ui.tooltip_text("Set waypoint"); }
            ui.table_next_column();
            ui.text_colored(DIM, d.player.filter(|p| p.world == gp.world).map(|p| dist_label(p.dist2d(&gp))).unwrap_or_default());
            ui.table_next_column();
            if st.rename.as_ref().is_some_and(|r| r.0 == i) {
                if ui.small_button("Save") { rename = st.rename.take(); }
            } else if ui.small_button("Rename") { st.rename = Some((i, pin.name.clone())); }
            ui.same_line();
            if ui.small_button("Delete") { remove = Some(i); }
        }
    }
    if let Some(i) = remove { st.me().pins.remove(i); st.save(); }
    if let Some((i, t)) = rename.filter(|r| !r.1.trim().is_empty()) {
        if let Some(p) = st.me().pins.get_mut(i) { p.name = t.trim().to_string(); }
        st.save();
    }
}

fn tools_tab(ui: &Ui, st: &mut UiState, d: &UiData) {
    let cfg = crate::cfg();
    let close = |a: Action| { menu::request(a); crate::hotkeys::set_journal(false); };
    heading(ui, "Open from anywhere");
    let bw = [200.0, 34.0];
    if ui.button_with_size("Rebirth (respec)", bw) { close(Action::Respec); }
    if ui.is_item_hovered() { ui.tooltip_text("Reallocate attributes. No Larval Tear needed."); }
    ui.same_line();
    if ui.button_with_size("Storage chest", bw) { close(Action::Storage); }
    ui.same_line();
    if ui.button_with_size("Level up", bw) { close(Action::LevelUp); }
    if d.level > 0 {
        let need = level_cost(d.level);
        ui.text_colored(if d.runes >= need { GOLD } else { DIM }, format!("Level {}: {} runes  \u{b7}  you have {}", d.level + 1, group(need), group(d.runes)));
    }
    ui.dummy([0.0, 8.0]);
    heading(ui, "Game");
    let mut paused = menu::PAUSED.load(Ordering::Relaxed);
    if ui.checkbox(format!("Paused  ({})", cfg.pause_key), &mut paused) { menu::PAUSED.store(paused, Ordering::Relaxed); }
    if st.waypoint.is_some() {
        ui.same_line_with_spacing(0.0, 24.0);
        if ui.button("Clear waypoint") { st.waypoint = None; }
    }
    ui.dummy([0.0, 8.0]);
    heading(ui, "Minimap");
    minimap_sliders(ui, st, &cfg);
    ui.dummy([0.0, 8.0]);
    heading(ui, "This character");
    let t = d.play_time_ms / 1000;
    let open = d.quests.iter().filter(|q| q.started && !q.complete() && q.ended.is_none()).count();
    let stat = |ui: &Ui, k: &str, v: String| { ui.text_colored(DIM, k); ui.same_line_with_pos(160.0 * em(ui)); ui.text(v); };
    stat(ui, "Play time", format!("{}h {:02}m", t / 3600, t / 60 % 60));
    stat(ui, "Deaths", d.deaths.to_string());
    stat(ui, "Quests", format!("{open} in progress  \u{b7}  {} done", d.quests.iter().filter(|q| q.complete()).count()));
    if let Some((t0, d0, b0)) = st.session {
        ui.dummy([0.0, 8.0 * em(ui)]);
        heading(ui, "This session");
        let t = d.play_time_ms.saturating_sub(t0) / 1000;
        let beaten = d.places.iter().filter(|p| p.kind == Kind::Boss && p.done).count();
        stat(ui, "Time", format!("{}h {:02}m", t / 3600, t / 60 % 60));
        stat(ui, "Runes earned", group(st.session_runes.min(u32::MAX as u64) as u32));
        stat(ui, "Deaths", d.deaths.saturating_sub(d0).to_string());
        stat(ui, "Bosses beaten", beaten.saturating_sub(b0).to_string());
    }
}

/// Minimap size and zoom (also on '-' / '=' and Shift + '-' / '=').
fn minimap_sliders(ui: &Ui, st: &mut UiState, cfg: &crate::config::Config) {
    let mut size = st.view.minimap_size;
    let mut range = cfg.minimap_range / st.view.minimap_zoom;
    ui.set_next_item_width(260.0 * em(ui));
    let mut changed = ui.slider_config("Size", SIZE_MIN, SIZE_MAX).display_format("%.0f").build(&mut size);
    ui.set_next_item_width(260.0 * em(ui));
    changed |= ui.slider_config("Shows (radius)", RANGE_MIN, RANGE_MAX).display_format("%.0f m").flags(imgui::SliderFlags::LOGARITHMIC).build(&mut range);
    if changed {
        st.view.minimap_size = size;
        st.view.minimap_zoom = cfg.minimap_range.max(1.0) / range.clamp(RANGE_MIN, RANGE_MAX);
        st.save_view();
    }
}

#[cfg(test)]
mod tests {
    use super::{clip_to_circle, group, level_cost};

    #[test]
    fn level_costs() {
        assert_eq!(level_cost(1), 673); // level 1 -> 2
        assert_eq!(level_cost(40), 9956);
        assert_eq!(group(1234567), "1,234,567");
        assert_eq!(group(999), "999");
    }

    #[test]
    fn clip_keeps_inner_and_bounds_outer() {
        let sq = |h: f32| vec![([-h, -h], [0.0, 0.0]), ([h, -h], [1.0, 0.0]), ([h, h], [1.0, 1.0]), ([-h, h], [0.0, 1.0])];
        assert_eq!(clip_to_circle(sq(10.0), [0.0, 0.0], 100.0, 96).len(), 4);
        let big = clip_to_circle(sq(500.0), [0.0, 0.0], 100.0, 96);
        assert!(big.len() >= 90);
        for (p, uv) in &big {
            assert!((p[0] * p[0] + p[1] * p[1]).sqrt() <= 100.01);
            // uv stays the affine image of position
            assert!((uv[0] - (p[0] + 500.0) / 1000.0).abs() < 1e-4 && (uv[1] - (p[1] + 500.0) / 1000.0).abs() < 1e-4);
        }
        assert!(clip_to_circle(vec![([200.0, 200.0], [0.0; 2]), ([300.0, 200.0], [0.0; 2]), ([300.0, 300.0], [0.0; 2])], [0.0, 0.0], 100.0, 96).len() < 3);
    }
}
