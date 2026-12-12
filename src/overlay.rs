//! DX12 overlay (hudhook + imgui): enemy posture/status bars, boss panel, floating combat text.
use std::time::Instant;

use hudhook::{ImguiRenderLoop, RenderContext, imgui::{self, Context, FontId, FontSource, ImColor32, Ui}};

use crate::status::{Cam, Enemy, PopupKind, SNAPSHOT};
use crate::ui::hud;

pub const STATUS_COLORS: [[u8; 3]; 7] = [
    [111, 191, 64],  // poison
    [222, 92, 46],   // scarlet rot
    [214, 28, 52],   // hemorrhage
    [150, 132, 176], // deathblight
    [150, 220, 255], // frostbite
    [130, 146, 255], // sleep
    [255, 184, 40],  // madness
];
const POSTURE: [u8; 3] = [214, 178, 96];
const POSTURE_HOT: [u8; 3] = [236, 120, 56];

/// Dev harness `demo`: draw sample enemy and boss bars.
pub static DEMO: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

struct Floating { at: [f32; 3], text: String, kind: PopupKind, born: Instant, jitter: f32 }

pub struct Overlay {
    small: Option<FontId>,
    big: Option<FontId>,
    floats: Vec<Floating>,
    seed: u32,
    pub cfg: crate::config::Config,
    ui: crate::ui::UiState,
    tiles: Option<crate::maptiles::Tiles>,
    /// Running error of the two candidate HP-tag coordinate spaces (see tag_to_screen).
    tag_err: [f32; 2],
    /// Typefaces in the font atlas now (manager, HUD); rebuilt when the settings change.
    faces: (String, String),
}

// SAFETY: FontIds are only used on the render thread that created them.
unsafe impl Send for Overlay {}
unsafe impl Sync for Overlay {}

impl Overlay {
    pub fn new() -> Self {
        Self { small: None, big: None, floats: vec![], seed: 1, cfg: crate::cfg(), ui: Default::default(), tiles: None, tag_err: [0.0; 2], faces: Default::default() }
    }
}

fn col(c: [u8; 3], a: f32) -> ImColor32 {
    ImColor32::from_rgba(c[0], c[1], c[2], (a.clamp(0.0, 1.0) * 255.0) as u8)
}

/// World position -> screen pixels; None if behind the camera.
pub fn project(cam: &Cam, p: [f32; 3], w: f32, h: f32) -> Option<[f32; 2]> {
    let d = [p[0] - cam.pos[0], p[1] - cam.pos[1], p[2] - cam.pos[2]];
    let dot = |a: [f32; 3]| a[0] * d[0] + a[1] * d[1] + a[2] * d[2];
    let (x, y, z) = (dot(cam.right), dot(cam.up), dot(cam.fwd));
    if z < 0.3 { return None; }
    let t = (cam.fov * 0.5).tan();
    // Use the real screen aspect: the ultrawide patch widens the view to the full window.
    let aspect = w / h;
    let nx = x / (z * t * aspect);
    let ny = y / (z * t);
    if nx.abs() > 1.2 || ny.abs() > 1.2 { return None; }
    Some([(nx + 1.0) * 0.5 * w, (1.0 - ny) * 0.5 * h])
}

/// Typefaces offered in Settings. Built in (SIL OFL, see fonts/): Inter, the default (drawn for screens,
/// clear at small sizes, plain zero), and Atkinson Hyperlegible (Braille Institute; slashed zero, very
/// distinct letters). The rest are Windows fonts; a missing one falls back to Inter.
pub(crate) const FACES: [&str; 7] = ["Inter", "Atkinson Hyperlegible", "Segoe UI", "Verdana", "Calibri", "Tahoma", "Garamond"];
const INTER: &[u8] = include_bytes!("../fonts/Inter-Regular.ttf");
const INTER_BOLD: &[u8] = include_bytes!("../fonts/Inter-SemiBold.ttf");
const ATKINSON: &[u8] = include_bytes!("../fonts/AtkinsonHyperlegible-Regular.ttf");
const ATKINSON_BOLD: &[u8] = include_bytes!("../fonts/AtkinsonHyperlegible-Bold.ttf");

fn face(name: &str, bold: bool) -> &'static [u8] {
    let files: &[&str] = match (name, bold) {
        ("Segoe UI", false) => &["segoeui.ttf"],
        ("Segoe UI", true) => &["seguisb.ttf", "segoeuib.ttf"],
        ("Verdana", false) => &["verdana.ttf"],
        ("Verdana", true) => &["verdanab.ttf"],
        ("Calibri", false) => &["calibri.ttf"],
        ("Calibri", true) => &["calibrib.ttf"],
        ("Tahoma", false) => &["tahoma.ttf"],
        ("Tahoma", true) => &["tahomabd.ttf"],
        ("Garamond", false) => &["GARA.TTF", "pala.ttf", "georgia.ttf"],
        ("Garamond", true) => &["GARABD.TTF", "palab.ttf", "georgiab.ttf"],
        ("Atkinson Hyperlegible", _) => return if bold { ATKINSON_BOLD } else { ATKINSON },
        _ => &[],
    };
    files.iter().find_map(|f| read_font(f)).unwrap_or(if bold { INTER_BOLD } else { INTER })
}

/// Size factor that gives each face the text width Segoe UI has at the nominal size, so every layout
/// (column widths, wrapping) holds whichever font is picked. Measured on a sample sentence, per face and weight.
fn width_k(name: &str, bold: bool) -> f32 {
    match (name, bold) {
        ("Segoe UI", _) => 1.0,
        ("Verdana", false) => 0.80,
        ("Verdana", true) => 0.74,
        ("Calibri", _) => 0.82,
        ("Tahoma", _) => 0.90,
        ("Garamond", _) => 0.94,
        ("Atkinson Hyperlegible", false) => 0.94,
        ("Atkinson Hyperlegible", true) => 0.90,
        _ => 0.85, // Inter
    }
}

static SYMBOLS: [u32; 9] = [0x2190, 0x21FF, 0x2500, 0x25FF, 0x2600, 0x26FF, 0x2700, 0x27BF, 0];

/// Segoe MDL2 icons used by the mod manager (a test checks every one in the source is here).
pub(crate) static ICONS: &[u32] = &[0xE1D2, 0xE706, 0xE707, 0xE708, 0xE710, 0xE711, 0xE713, 0xE716, 0xE718, 0xE719, 0xE721, 0xE72C, 0xE734, 0xE735, 0xE73E, 0xE762, 0xE765, 0xE768, 0xE77B, 0xE7B8, 0xE7BA, 0xE7C1, 0xE7F2, 0xE7F4, 0xE7F8, 0xE7FC, 0xE80A, 0xE80F, 0xE816, 0xE8AB, 0xE8B4, 0xE8C8, 0xE8C9, 0xE8D2, 0xE8D7, 0xE8F1, 0xE8F4, 0xE909, 0xE90F, 0xE945, 0xE946, 0xE95E, 0xE9D9, 0xEA18];

/// A Windows font file, read once and kept for the process (the atlas is rebuilt from it on font changes).
fn read_font(f: &str) -> Option<&'static [u8]> {
    static CACHE: std::sync::Mutex<Option<std::collections::HashMap<String, Option<&'static [u8]>>>> = std::sync::Mutex::new(None);
    let mut c = CACHE.lock().unwrap();
    *c.get_or_insert_with(Default::default).entry(f.to_string())
        .or_insert_with(|| std::fs::read(format!("C:\\Windows\\Fonts\\{f}")).ok().map(|b| &*Box::leak(b.into_boxed_slice())))
}

fn load(ctx: &mut Context, data: &[u8], size: f32, icons: bool) -> Option<FontId> {
    let config = imgui::FontConfig { oversample_h: 3, oversample_v: 2, rasterizer_multiply: 1.1, ..Default::default() };
    let mut src = vec![FontSource::TtfData { data, size_pixels: size, config: Some(config) }];
    let sym = read_font("seguisym.ttf");
    if let Some(sym) = &sym {
        let glyph_ranges = imgui::FontGlyphRanges::from_slice(&SYMBOLS);
        src.push(FontSource::TtfData { data: sym, size_pixels: size * 0.9, config: Some(imgui::FontConfig { glyph_ranges, oversample_h: 2, ..Default::default() }) });
    }
    let ic = read_font("segmdl2.ttf").filter(|_| icons);
    if let Some(ic) = &ic {
        static RANGES: std::sync::OnceLock<Vec<u32>> = std::sync::OnceLock::new();
        let ranges = RANGES.get_or_init(|| ICONS.iter().flat_map(|c| [*c, *c]).chain([0]).collect());
        let glyph_ranges = imgui::FontGlyphRanges::from_slice(ranges);
        // Icons sit a little low in MDL2; nudge them onto the text's centre line.
        src.push(FontSource::TtfData { data: ic, size_pixels: size * 0.95, config: Some(imgui::FontConfig { glyph_ranges, oversample_h: 2, glyph_offset: [0.0, size * 0.12], ..Default::default() }) });
    }
    Some(ctx.fonts().add_font(&src))
}

/// Every font: HUD first (imgui's default: tracker, minimap, journal), then the mod manager at every
/// text size (so the size setting switches instantly). Returns the HUD's small and big fonts.
pub(crate) fn load_all(ctx: &mut Context, ui_face: &str, hud_face: &str) -> (Option<FontId>, Option<FontId>) {
    // The HUD was laid out for Garamond: keep its widths.
    let hud = |px: f32, bold: bool| (px * width_k(hud_face, bold) / width_k("Garamond", bold)).round();
    load(ctx, face(hud_face, false), hud(21.0, false), false);
    let small = load(ctx, face(hud_face, false), hud(17.0, false), false);
    let big = load(ctx, face(hud_face, true), hud(32.0, true), false);
    let ui = |px: f32, bold: bool| (px * width_k(ui_face, bold)).round();
    let v = crate::ui::FONT_SIZES.iter().map(|&px| [load(ctx, face(ui_face, false), ui(px, false), true), load(ctx, face(ui_face, true), ui(px, true), true), load(ctx, face(ui_face, true), ui(px * 1.35, true), true)]).collect();
    crate::ui::FONTS.with(|f| *f.borrow_mut() = v);
    crate::ui::FONT_K.with(|k| k.set(width_k(ui_face, false)));
    (small, big)
}

/// The game's HP tag coordinates are in its 1920x1080 UI space. With the ultrawide patch the UI may
/// either stretch across the window or stay a centred 16:9 box; calibrate which from live data.
fn tag_to_screen(t: [f32; 2], w: f32, h: f32, mode: usize) -> [f32; 2] {
    match mode {
        0 => [t[0] / 1920.0 * w, t[1] / 1080.0 * h],
        _ => { let uw = h * 16.0 / 9.0; [(w - uw) * 0.5 + t[0] / 1920.0 * uw, t[1] / 1080.0 * h] }
    }
}

/// Mod manager look: neutral graphite surfaces, one warm gold accent, soft corners, quiet borders.
pub(crate) fn theme(ctx: &mut Context) {
    use hudhook::imgui::StyleColor as C;
    let st = ctx.style_mut();
    st.window_rounding = 8.0;
    st.child_rounding = 6.0;
    st.frame_rounding = 5.0;
    st.popup_rounding = 6.0;
    st.grab_rounding = 3.0;
    st.grab_min_size = 4.0; // a slim handle never hides the value printed on the slider
    st.tab_rounding = 5.0;
    st.scrollbar_rounding = 6.0;
    st.frame_padding = [10.0, 4.0];
    st.cell_padding = [8.0, 6.0];
    st.window_padding = [14.0, 12.0];
    st.item_spacing = [8.0, 6.0];
    st.item_inner_spacing = [6.0, 4.0];
    st.scrollbar_size = 10.0;
    st.window_border_size = 1.0;
    st.child_border_size = 0.0;
    st.popup_border_size = 1.0;
    st.frame_border_size = 0.0;
    st.window_title_align = [0.0, 0.5];
    st.selectable_text_align = [0.0, 0.5];
    let gold = [0.86, 0.72, 0.45, 1.0];
    let tint = |a: f32| [0.86, 0.72, 0.45, a];
    let set = |st: &mut hudhook::imgui::Style, c: C, v: [f32; 4]| st[c] = v;
    set(st, C::Text, [0.92, 0.91, 0.89, 1.0]);
    set(st, C::TextDisabled, [0.55, 0.55, 0.58, 1.0]);
    set(st, C::WindowBg, [0.067, 0.067, 0.075, 0.97]);
    set(st, C::ChildBg, [0.0, 0.0, 0.0, 0.0]);
    set(st, C::PopupBg, [0.09, 0.09, 0.10, 0.98]);
    set(st, C::Border, [1.0, 1.0, 1.0, 0.08]);
    set(st, C::FrameBg, [0.13, 0.13, 0.145, 1.0]);
    set(st, C::FrameBgHovered, [0.17, 0.17, 0.19, 1.0]);
    set(st, C::FrameBgActive, [0.20, 0.19, 0.18, 1.0]);
    set(st, C::TitleBg, [0.067, 0.067, 0.075, 1.0]);
    set(st, C::TitleBgActive, [0.067, 0.067, 0.075, 1.0]);
    set(st, C::TitleBgCollapsed, [0.067, 0.067, 0.075, 1.0]);
    set(st, C::MenuBarBg, [0.09, 0.09, 0.10, 1.0]);
    set(st, C::ScrollbarBg, [0.0, 0.0, 0.0, 0.0]);
    set(st, C::ScrollbarGrab, [1.0, 1.0, 1.0, 0.12]);
    set(st, C::ScrollbarGrabHovered, [1.0, 1.0, 1.0, 0.2]);
    set(st, C::ScrollbarGrabActive, tint(0.6));
    set(st, C::CheckMark, gold);
    set(st, C::Button, [0.15, 0.15, 0.165, 1.0]);
    set(st, C::ButtonHovered, [0.21, 0.21, 0.23, 1.0]);
    set(st, C::ButtonActive, tint(0.35));
    set(st, C::Header, tint(0.14));
    set(st, C::HeaderHovered, [1.0, 1.0, 1.0, 0.06]);
    set(st, C::HeaderActive, tint(0.22));
    set(st, C::Separator, [1.0, 1.0, 1.0, 0.08]);
    set(st, C::SeparatorHovered, tint(0.5));
    set(st, C::SeparatorActive, gold);
    set(st, C::Tab, [0.13, 0.13, 0.145, 1.0]);
    set(st, C::TabHovered, [0.21, 0.21, 0.23, 1.0]);
    set(st, C::TabActive, tint(0.22));
    set(st, C::TabUnfocusedActive, tint(0.22));
    set(st, C::TextSelectedBg, tint(0.35));
    set(st, C::SliderGrab, tint(0.45));
    set(st, C::SliderGrabActive, gold);
    set(st, C::ResizeGrip, [1.0, 1.0, 1.0, 0.06]);
    set(st, C::ResizeGripHovered, tint(0.5));
    set(st, C::ResizeGripActive, gold);
    set(st, C::TableHeaderBg, [0.0, 0.0, 0.0, 0.0]);
    set(st, C::TableBorderStrong, [1.0, 1.0, 1.0, 0.08]);
    set(st, C::TableBorderLight, [1.0, 1.0, 1.0, 0.05]);
    set(st, C::TableRowBgAlt, [1.0, 1.0, 1.0, 0.02]);
    set(st, C::NavHighlight, gold);
    set(st, C::PlotHistogram, gold);
    set(st, C::DragDropTarget, gold);
}

impl ImguiRenderLoop for Overlay {
    fn initialize<'a>(&'a mut self, ctx: &mut Context, _rc: &'a mut dyn RenderContext) {
        ctx.set_ini_filename(None);
        // Windows move only by their title bar: dragging inside (a map, a chart) never drags the window.
        ctx.io_mut().config_windows_move_from_title_bar_only = true;
        // Keyboard navigation in the mod manager: Tab / arrows move, Enter or Space activates.
        ctx.io_mut().config_flags |= imgui::ConfigFlags::NAV_ENABLE_KEYBOARD;
        let c = crate::cfg();
        self.faces = (c.ui_font.clone(), c.hud_font.clone());
        (self.small, self.big) = load_all(ctx, &c.ui_font, &c.hud_font); // sized for 1080p, scaled per frame
        theme(ctx);
    }

    fn before_render<'a>(&'a mut self, ctx: &mut Context, rc: &'a mut dyn RenderContext) {
        self.cfg = crate::cfg();
        // A font picked in Settings: rebuild the atlas and upload it (the old texture is left behind, once per change).
        if self.faces.0 != self.cfg.ui_font || self.faces.1 != self.cfg.hud_font {
            self.faces = (self.cfg.ui_font.clone(), self.cfg.hud_font.clone());
            ctx.fonts().clear();
            (self.small, self.big) = load_all(ctx, &self.faces.0, &self.faces.1);
            let (data, w, h) = { let t = ctx.fonts().build_rgba32_texture(); (t.data.to_vec(), t.width, t.height) };
            match rc.load_texture(&data, w, h) {
                Ok(id) => ctx.fonts().tex_id = id,
                Err(e) => crate::log!("[overlay] font atlas upload failed: {e:?}"),
            }
        }
        if self.cfg.minimap || crate::hotkeys::journal_open() { self.tiles.get_or_insert_with(crate::maptiles::Tiles::new).upload(rc); }
        // The game hides the OS cursor; let imgui draw one while the journal is open.
        ctx.io_mut().mouse_draw_cursor = crate::hotkeys::journal_open();
    }

    /// While the journal is open, keep mouse/keyboard messages away from the game.
    fn message_filter(&self, _io: &hudhook::imgui::Io) -> hudhook::MessageFilter {
        if crate::hotkeys::journal_open() { hudhook::MessageFilter::InputAll } else { hudhook::MessageFilter::empty() }
    }

    fn render(&mut self, ui: &mut Ui) {
        let snap = { SNAPSHOT.lock().unwrap().as_mut().map(|s| { let c = s.clone(); s.popups.clear(); c }) };
        let in_game = snap.as_ref().map(|s| s.in_game).unwrap_or(false);
        let journal = crate::hotkeys::journal_open() && in_game;
        let Some(snap) = snap.filter(|s| s.in_game) else { self.floats.clear(); return };
        crate::ui::render(ui, &mut self.ui, &self.cfg, Some(&snap.cam), journal, self.tiles.as_mut());
        if self.cfg.low_hp_warning && snap.hp > 0.0 && snap.hp <= self.cfg.low_hp_at && !journal { low_hp(ui, snap.hp / self.cfg.low_hp_at.max(0.01)); }
        if !self.cfg.status_overlay || !crate::hotkeys::overlay_visible() { self.floats.clear(); return; }
        let [w, h] = ui.io().display_size;
        let s = h / 1080.0;
        let now = Instant::now();
        let pulse = ((std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() % 600) as f32 / 600.0 * std::f32::consts::TAU).sin() * 0.5 + 0.5;

        for p in snap.popups {
            if p.tagged && matches!(p.kind, PopupKind::Damage | PopupKind::BigDamage) { continue; }
            self.seed = self.seed.wrapping_mul(1103515245).wrapping_add(12345);
            let jitter = ((self.seed >> 16) % 100) as f32 / 100.0 - 0.5;
            self.floats.push(Floating { at: p.at, text: p.text, kind: p.kind, born: now, jitter });
        }

        let dl = ui.get_background_draw_list();
        let small = self.small.map(|f| ui.push_font(f));

        for e in &snap.enemies {
            if e.boss_slot.is_some() { continue; }
            // Without the game's tag, only show enemies with buildup worth watching.
            let busy = e.posture > 0.01 || e.status.iter().flatten().any(|v| *v > 0.01);
            if e.tag.is_none() && !busy && !self.cfg.overlay_show_all { continue; }
            let proj = project(&snap.cam, e.head, w, h);
            // Our bars hang under the game's own HP bar; with no game bar on screen there's nothing to attach to.
            let tag = if crate::status::TAG_LAG.load(std::sync::atomic::Ordering::Relaxed) { e.tag_prev.filter(|_| e.tag.is_some()) } else { e.tag };
            let anchor = match (tag, proj) {
                (Some(t), Some(p)) => {
                    // Learn which UI space the tags use by comparing x with our own projection.
                    for m in 0..2 {
                        let err = (tag_to_screen(t, w, h, m)[0] - p[0]).abs();
                        self.tag_err[m] = self.tag_err[m] * 0.98 + err * 0.02;
                    }
                    let m = if self.tag_err[0] <= self.tag_err[1] { 0 } else { 1 };
                    let [x, y] = tag_to_screen(t, w, h, m);
                    Some([x - 2.5 * s, y + 6.0 * s]) // measured in game: the tag is the bar's centre
                }
                (None, Some(p)) if self.cfg.overlay_show_all => Some(p),
                _ => None,
            };
            let Some([cx, cy]) = anchor else { continue };
            draw_enemy(&dl, ui, e, cx, cy, s, pulse, &self.cfg);
        }
        // Dev harness: sample bars to check their look without a fight.
        if DEMO.load(std::sync::atomic::Ordering::Relaxed) {
            let st = [Some(0.35), None, Some(0.86), None, Some(0.6), None, None];
            let e = Enemy { head: [0.0; 3], posture: 0.55, status: st, boss_slot: Some(0), tag: None, tag_prev: None };
            draw_enemy(&dl, ui, &Enemy { boss_slot: None, ..e.clone() }, w * 0.5, h * 0.42, s, pulse, &self.cfg);
            draw_boss(&dl, ui, &e, w, h, s, pulse, &self.cfg);
        }
        // Boss panels sit just above the game's boss bars (bottom centre, stacked upwards).
        for e in snap.enemies.iter().filter(|e| e.boss_slot.is_some()) {
            draw_boss(&dl, ui, e, w, h, s, pulse, &self.cfg);
        }
        drop(small);

        // Floating combat text.
        let big = self.big.map(|f| ui.push_font(f));
        self.floats.retain(|f| now.duration_since(f.born).as_secs_f32() < 1.4);
        for f in &self.floats {
            let age = now.duration_since(f.born).as_secs_f32();
            let Some([x, y]) = project(&snap.cam, f.at, w, h) else { continue };
            let (c, scale) = match f.kind {
                PopupKind::Damage => ([255, 244, 220], 0.8),
                PopupKind::BigDamage => ([255, 214, 120], 1.0),
                PopupKind::Proc(i) => (STATUS_COLORS[i], 1.0),
                PopupKind::PostureBreak => (POSTURE_HOT, 1.0),
            };
            if matches!(f.kind, PopupKind::Damage | PopupKind::BigDamage) && !self.cfg.damage_numbers { continue; }
            let rise = age * 60.0 * s;
            let alpha = if age < 1.0 { 1.0 } else { 1.0 - (age - 1.0) / 0.4 };
            let size = ui.calc_text_size(&f.text);
            let fx = x + f.jitter * 50.0 * s - size[0] * scale * 0.5;
            let fy = y - 30.0 * s - rise;
            for (ox, oy) in [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0), (1.5, 2.0)] {
                dl.add_text([fx + ox, fy + oy], col([0, 0, 0], alpha * 0.6), &f.text);
            }
            dl.add_text([fx, fy], col(c, alpha), &f.text);
        }
        drop(big);
    }
}

/// Red vignette on all four edges; faster and stronger the closer to death (`left` 1 = at the threshold, 0 = dead).
fn low_hp(ui: &Ui, left: f32) {
    let [w, h] = ui.io().display_size;
    let t = ui.time() as f32 * (3.0 + (1.0 - left) * 4.0);
    let a = (0.25 + 0.35 * (1.0 - left)) * (0.6 + 0.4 * t.sin().abs());
    let (on, off) = (col([180, 20, 10], a), col([180, 20, 10], 0.0));
    let e = h * 0.14;
    let dl = ui.get_background_draw_list();
    dl.add_rect_filled_multicolor([0.0, 0.0], [w, e], on, on, off, off);
    dl.add_rect_filled_multicolor([0.0, h - e], [w, h], off, off, on, on);
    dl.add_rect_filled_multicolor([0.0, 0.0], [e, h], on, off, off, on);
    dl.add_rect_filled_multicolor([w - e, 0.0], [w, h], off, on, on, off);
}

fn draw_enemy(dl: &imgui::DrawListMut, ui: &Ui, e: &Enemy, cx: f32, cy: f32, s: f32, pulse: f32, cfg: &crate::config::Config) {
    let _ = ui;
    let bw = 136.0 * s; // the game's enemy HP bar width at 1080p (measured in game)
    let x = cx - bw * 0.5;
    let mut y = cy;
    let hot = |v: f32| if v > 0.8 { pulse } else { 0.0 };
    if cfg.show_posture {
        hud::bar(dl, x, y, bw, 4.0 * s, e.posture, if e.posture > 0.8 { POSTURE_HOT } else { POSTURE }, hot(e.posture), false);
        y += 4.0 * s + 2.0 * s;
    }
    // Buildup: thinner bars, each marked by a diamond in its status colour (the game's own colours).
    for (i, st) in e.status.iter().enumerate() {
        let Some(v) = *st else { continue };
        if v < 0.01 { continue; }
        hud::diamond(dl, [x - 7.0 * s, y + 1.5 * s], 3.5 * s, hud::c(STATUS_COLORS[i], 1.0), true);
        hud::bar(dl, x, y, bw, 3.0 * s, v, STATUS_COLORS[i], hot(v), false);
        y += 3.0 * s + 2.0 * s;
    }
}

fn draw_boss(dl: &imgui::DrawListMut, ui: &Ui, e: &Enemy, w: f32, h: f32, s: f32, pulse: f32, cfg: &crate::config::Config) {
    let _ = ui;
    // Hangs right under the game's own boss bar, same width (measured in game: fill 994 px wide
    // at 1080p, centred, bottom edge at 81.3% of the screen height).
    // shortcut: extra boss bars are assumed to stack upwards 5.2% apart; measure in a two-boss fight.
    let slot = e.boss_slot.unwrap_or(0) as f32;
    let bw = 994.0 / 1080.0 * h;
    let x = w * 0.5 - bw * 0.5;
    let mut y = h * (0.813 - slot * 0.052) + 3.0 * s;
    let hot = |v: f32| if v > 0.8 { pulse } else { 0.0 };
    if cfg.show_posture {
        hud::diamond(dl, [x - 8.0 * s, y + 2.5 * s], 4.0 * s, hud::c(POSTURE, 1.0), true);
        hud::bar(dl, x, y, bw, 5.0 * s, e.posture, if e.posture > 0.8 { POSTURE_HOT } else { POSTURE }, hot(e.posture), false);
        y += 5.0 * s + 3.0 * s;
    }
    for (i, st) in e.status.iter().enumerate() {
        let Some(v) = *st else { continue };
        if v < 0.01 { continue; }
        hud::diamond(dl, [x - 8.0 * s, y + 2.0 * s], 4.0 * s, hud::c(STATUS_COLORS[i], 1.0), true);
        hud::bar(dl, x, y, bw, 4.0 * s, v, STATUS_COLORS[i], hot(v), false);
        y += 4.0 * s + 3.0 * s;
    }
}

#[cfg(test)]
mod icon_tests {
    #[test]
    fn every_icon_is_loaded() {
        let re = |s: &str| -> Vec<u32> { s.match_indices("\\u{e").filter_map(|(i, _)| u32::from_str_radix(&s[i + 3..i + 7], 16).ok()).collect() };
        for f in std::fs::read_dir("src").unwrap().chain(std::fs::read_dir("src/ui").unwrap()).flatten() {
            let Ok(s) = std::fs::read_to_string(f.path()) else { continue };
            for c in re(&s) { assert!(super::ICONS.contains(&c), "icon {c:X} in {:?} isn't in overlay::ICONS", f.path()); }
        }
    }
}
