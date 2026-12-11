//! Full world map tab: the game's map art (zoom levels 0-3 from erqol_map.pak) with graces,
//! bosses, pins, tracked-quest targets and the player. Drag to pan, wheel to zoom, click a
//! marker to set the waypoint, double-click to set a waypoint there, right-click to drop a pin.
use hudhook::imgui::{self, ImColor32, MouseButton, Ui};

use super::{c32, dist_label, matches, Pin, UiState, Waypoint, DIM, GOLD};
use crate::{
    maptiles::{Tiles, ORIGIN_X, ORIGIN_Z, TILE},
    status::Cam,
    world::{GPos, Kind, UiData},
};

/// Dev harness: requested metres-per-pixel (f32 bits, 0 = none).
pub static DEV_ZOOM: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
/// Dev: centre the map on a world x/z (and its layer).
pub static DEV_CENTER: std::sync::Mutex<Option<(f32, f32, u8)>> = std::sync::Mutex::new(None);

#[derive(Clone, Copy, PartialEq)]
enum Hit { Place, Pin(usize), Waypoint }

pub struct MapState {
    /// World x/z at the canvas centre, metres per screen pixel, art layer.
    cx: f32,
    cz: f32,
    mpp: f32,
    layer: u8,
    init: bool,
    show_graces: bool,
    show_bosses: bool,
    hide_done: bool,
    show_inside: bool,
    show_portals: bool,
}

impl Default for MapState {
    fn default() -> Self {
        Self { cx: 0.0, cz: 0.0, mpp: 2.0, layer: 0, init: false, show_graces: true, show_bosses: true, hide_done: false, show_inside: true, show_portals: true }
    }
}

const MPP_MIN: f32 = 0.25;
const MPP_MAX: f32 = 24.0;
/// Whole-map extent (41 level-0 tiles).
const SPAN: f32 = 41.0 * TILE as f32;
const LAYERS: [&str; 3] = ["Lands Between", "Underground", "Realm of Shadow"];

/// Purple ring marking things inside caves, catacombs and tunnels (not on the open map).
pub fn inside_ring(dl: &imgui::DrawListMut, s: [f32; 2], r: f32) {
    dl.add_circle(s, r + 1.0, c32([20, 10, 30], 0.85)).thickness(3.5).build();
    dl.add_circle(s, r, c32([185, 140, 255], 1.0)).thickness(2.0).build();
}

/// Lift (box with up/down arrows) or ladder (rails and rungs) icon.
pub fn portal_icon(dl: &imgui::DrawListMut, s: [f32; 2], lift: bool, k: f32) {
    let r = 5.5 * k;
    dl.add_rect([s[0] - r - 1.0, s[1] - r - 1.0], [s[0] + r + 1.0, s[1] + r + 1.0], c32([20, 16, 10], 0.9)).filled(true).rounding(2.0 * k).build();
    let col = c32([150, 210, 190], 1.0);
    if lift {
        let a = r * 0.7;
        dl.add_triangle([s[0], s[1] - r + 0.5], [s[0] + a, s[1] - 1.0 * k], [s[0] - a, s[1] - 1.0 * k], col).filled(true).build();
        dl.add_triangle([s[0] - a, s[1] + 1.0 * k], [s[0] + a, s[1] + 1.0 * k], [s[0], s[1] + r - 0.5], col).filled(true).build();
    } else {
        let x = r * 0.55;
        for sx in [-x, x] { dl.add_line([s[0] + sx, s[1] - r + 1.0], [s[0] + sx, s[1] + r - 1.0], col).thickness(1.4 * k).build(); }
        for t in [-0.45, 0.0, 0.45] { dl.add_line([s[0] - x, s[1] + r * t], [s[0] + x, s[1] + r * t], col).thickness(1.2 * k).build(); }
    }
}

/// Map layer of a point: Realm of Shadow, the underground (well below the surface) or the Lands Between.
pub fn layer_at(p: &GPos) -> u8 { if p.world == 61 { 2 } else if p.y < -150.0 { 1 } else { 0 } }

fn world_of(layer: u8) -> u8 { if layer == 2 { 61 } else { 60 } }
fn pin_layer(p: &Pin) -> u8 { if p.world == 61 { 2 } else { p.layer } }

/// Zoom level whose tiles are at least as sharp as the screen: one tile pixel <= one screen pixel.
pub(super) fn level_for(mpp: f32) -> u8 { mpp.max(1.0).log2().floor().clamp(0.0, 3.0) as u8 }

pub(super) fn tab(ui: &Ui, st: &mut UiState, d: &UiData, cam: Option<&Cam>, tiles: Option<&mut Tiles>) {
    let m = &mut st.map;
    if !m.init {
        m.init = true;
        m.layer = d.map_layer;
        if let Some(p) = d.player { (m.cx, m.cz) = (p.x, p.z); }
        else { (m.cx, m.cz) = (ORIGIN_X + SPAN * 0.5, ORIGIN_Z + SPAN * 0.5); }
    }
    let z = DEV_ZOOM.swap(0, std::sync::atomic::Ordering::Relaxed);
    if z != 0 { m.mpp = f32::from_bits(z).clamp(MPP_MIN, MPP_MAX); }
    if let Some((x, zz, l)) = DEV_CENTER.lock().unwrap().take() { (m.cx, m.cz, m.layer) = (x, zz, l); }
    // Toolbar.
    for (i, name) in LAYERS.iter().enumerate() {
        if i > 0 { ui.same_line(); }
        if ui.radio_button_bool(*name, m.layer == i as u8) { m.layer = i as u8; }
    }
    ui.same_line_with_spacing(0.0, 24.0);
    if ui.button("Center on me") {
        if let Some(p) = d.player { (m.cx, m.cz, m.layer) = (p.x, p.z, d.map_layer); }
    }
    ui.same_line();
    if ui.button("Whole map") { (m.cx, m.cz, m.mpp) = (ORIGIN_X + SPAN * 0.5, ORIGIN_Z + SPAN * 0.5, MPP_MAX * 0.6); }
    ui.checkbox("Graces", &mut m.show_graces);
    ui.same_line();
    ui.checkbox("Bosses", &mut m.show_bosses);
    ui.same_line();
    ui.checkbox("Hide found/defeated", &mut m.hide_done);
    ui.same_line();
    ui.checkbox("Inside caves & dungeons", &mut m.show_inside);
    ui.same_line();
    ui.checkbox("Lifts & ladders", &mut m.show_portals);
    ui.same_line();
    ui.text_colored([0.72, 0.55, 1.0, 1.0], "\u{25cb}");
    ui.same_line_with_spacing(0.0, 4.0);
    ui.text_disabled("= inside a cave, catacomb or tunnel");
    if st.waypoint.is_some() {
        ui.same_line();
        if ui.button("Clear waypoint") { st.waypoint = None; }
    }
    let m = &mut st.map;

    // Canvas.
    let p0 = ui.cursor_screen_pos();
    let size = { let a = ui.content_region_avail(); [a[0].max(100.0), (a[1] - ui.text_line_height_with_spacing()).max(100.0)] };
    ui.invisible_button("##mapcanvas", size);
    let hovered = ui.is_item_hovered();
    let io = ui.io();
    let c = [p0[0] + size[0] * 0.5, p0[1] + size[1] * 0.5];
    if ui.is_item_active() && ui.is_mouse_dragging(MouseButton::Left) {
        let dd = io.mouse_delta;
        m.cx -= dd[0] * m.mpp;
        m.cz += dd[1] * m.mpp;
    }
    if hovered && io.mouse_wheel != 0.0 {
        // Zoom around the cursor.
        let mp = io.mouse_pos;
        let before = [m.cx + (mp[0] - c[0]) * m.mpp, m.cz - (mp[1] - c[1]) * m.mpp];
        m.mpp = (m.mpp * 0.8f32.powf(io.mouse_wheel)).clamp(MPP_MIN, MPP_MAX);
        m.cx = before[0] - (mp[0] - c[0]) * m.mpp;
        m.cz = before[1] + (mp[1] - c[1]) * m.mpp;
    }
    m.cx = m.cx.clamp(ORIGIN_X - 500.0, ORIGIN_X + SPAN + 500.0);
    m.cz = m.cz.clamp(ORIGIN_Z - 500.0, ORIGIN_Z + SPAN + 500.0);
    let (cx, cz, mpp, layer) = (m.cx, m.cz, m.mpp, m.layer);
    let (show_graces, show_bosses, hide_done, show_inside, show_portals) = (m.show_graces, m.show_bosses, m.hide_done, m.show_inside, m.show_portals);
    let to_s = |x: f32, z: f32| [c[0] + (x - cx) / mpp, c[1] - (z - cz) / mpp];
    let to_w = |s: [f32; 2]| (cx + (s[0] - c[0]) * mpp, cz - (s[1] - c[1]) * mpp);

    let dl = ui.get_window_draw_list();
    let p1 = [p0[0] + size[0], p0[1] + size[1]];
    dl.with_clip_rect_intersect(p0, p1, || {
        dl.add_rect(p0, p1, c32([12, 11, 9], 1.0)).filled(true).build();
        if let Some(tiles) = tiles {
            let lv = level_for(mpp);
            let t = (TILE << lv) as f32;
            let n = (41 + (1 << lv) - 1) >> lv;
            let (wx0, wz1) = to_w(p0);
            let (wx1, wz0) = to_w(p1);
            let rng = |a: f32, b: f32, o: f32| (((a - o) / t).floor().max(0.0) as i32, ((b - o) / t).floor().min(n as f32 - 1.0) as i32);
            let (x0, x1) = rng(wx0, wx1, ORIGIN_X);
            let (y0, y1) = rng(wz0, wz1, ORIGIN_Z);
            for tx in x0..=x1 {
                for ty in y0..=y1 {
                    let Some(tex) = tiles.get((layer | lv << 4, tx as u8, ty as u8)) else { continue };
                    let (ax, az) = (ORIGIN_X + tx as f32 * t, ORIGIN_Z + ty as f32 * t);
                    dl.add_image(tex, to_s(ax, az + t), to_s(ax + t, az)).build();
                }
            }
        }

        // Walking route to the current target (dashed where it uses a lift or portal you took before).
        if let Some(t) = super::target(st, d).filter(|t| t.pos.world == world_of(layer)) {
            if let Some(r) = crate::nav::route_to(&t.pos) {
                let next = d.player.and_then(|p| crate::nav::progress(&r, &p)).map_or(0, |x| x.2);
                let mut prev = d.player.filter(|_| d.map_layer == layer).map(|p| to_s(p.x, p.z));
                for k in next..r.pts.len() {
                    let q = to_s(r.pts[k].x, r.pts[k].z);
                    if let Some(a) = prev {
                        let learned = r.hops[k].special();
                        dl.add_line(a, q, c32([20, 16, 10], 0.7)).thickness(5.0).build();
                        dl.add_line(a, q, c32([255, 214, 120], if learned { 0.45 } else { 0.95 })).thickness(2.6).build();
                    }
                    prev = Some(q);
                }
                if r.partial && !r.pts.is_empty() {
                    let e = r.pts[r.pts.len() - 1];
                    let (a, b) = (to_s(e.x, e.z), to_s(t.pos.x, t.pos.z));
                    let n = (((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt() / 8.0) as i32;
                    for i in (0..n).step_by(2) {
                        let (u, v) = (i as f32 / n as f32, (i + 1) as f32 / n as f32);
                        dl.add_line([a[0] + (b[0] - a[0]) * u, a[1] + (b[1] - a[1]) * u], [a[0] + (b[0] - a[0]) * v, a[1] + (b[1] - a[1]) * v], c32([236, 120, 56], 0.8)).thickness(2.0).build();
                    }
                }
            }
        }

        // Markers. Remember the one under the cursor.
        let mp = io.mouse_pos;
        let mut hover: Option<(f32, String, GPos, Hit)> = None;
        let mut consider = |s: [f32; 2], name: &str, pos: GPos, hit: Hit| {
            let d2 = (s[0] - mp[0]).powi(2) + (s[1] - mp[1]).powi(2);
            if hovered && d2 < 81.0 && hover.as_ref().is_none_or(|h| d2 < h.0) { hover = Some((d2, name.to_string(), pos, hit)); }
        };
        let q = st.query.trim().to_string();
        for pl in &d.places {
            let Some(pos) = pl.pos.filter(|_| pl.layer == layer) else { continue };
            let show = match pl.kind { Kind::Grace => show_graces, Kind::Boss => show_bosses, Kind::Item => !q.is_empty() };
            if !show || (hide_done && pl.done) || (pl.inside == 2 && !show_inside) { continue; }
            let hit = !q.is_empty() && matches(&q, &[&pl.name, &pl.region]);
            if !q.is_empty() && !hit { continue; }
            let s = to_s(pos.x, pos.z);
            if s[0] < p0[0] || s[1] < p0[1] || s[0] > p1[0] || s[1] > p1[1] { continue; }
            let k = if hit { 1.6 } else { 1.0 };
            if pl.inside == 2 { inside_ring(&dl, s, 9.0 * k); }
            match pl.kind {
                Kind::Grace => {
                    let col = if pl.done { c32([255, 220, 130], 1.0) } else { c32([170, 160, 140], 0.85) };
                    dl.add_circle(s, 5.5 * k, c32([20, 16, 10], 0.9)).filled(true).build();
                    dl.add_circle(s, 4.0 * k, col).filled(true).build();
                }
                Kind::Boss => {
                    let col = if pl.done { c32([120, 120, 120], 0.9) } else { c32([225, 55, 55], 1.0) };
                    let r = 6.0 * k;
                    dl.add_triangle([s[0], s[1] - r - 1.5], [s[0] + r + 1.5, s[1] + r], [s[0] - r - 1.5, s[1] + r], c32([20, 16, 10], 0.9)).filled(true).build();
                    dl.add_triangle([s[0], s[1] - r], [s[0] + r, s[1] + r * 0.8], [s[0] - r, s[1] + r * 0.8], col).filled(true).build();
                }
                Kind::Item => {
                    let col = if pl.done { c32([110, 110, 110], 0.8) } else { c32([120, 210, 255], 1.0) };
                    let r = 5.0 * k;
                    dl.add_triangle([s[0] - r, s[1]], [s[0], s[1] - r], [s[0] + r, s[1]], col).filled(true).build();
                    dl.add_triangle([s[0] - r, s[1]], [s[0] + r, s[1]], [s[0], s[1] + r], col).filled(true).build();
                }
            }
            if hit || mpp < 0.8 { dl.add_text([s[0] + 8.0, s[1] - 8.0], c32([240, 230, 200], 0.95), &pl.name); }
            let status_where = match pl.inside { 2 => "  [inside a cave / catacomb / tunnel]", 1 => "  [inside a legacy dungeon]", _ => "" };
            let status = match (pl.kind, pl.done) { (Kind::Grace, true) => "  (found)", (Kind::Boss, true) => "  (defeated)", (Kind::Item, true) => "  (picked up)", _ => "" };
            consider(s, &format!("{}{}{}{}", pl.name, if pl.region.is_empty() { String::new() } else { format!(" - {}", pl.region) }, status, status_where), pos, Hit::Place);
        }
        // Lifts always; ladders once zoomed in (there are many).
        if show_portals {
            for pt in crate::nav::portals() {
                if !pt.lift && mpp > 1.5 { continue; }
                // Each end on its own layer (a lift from the underground shows on both maps).
                for (end, other) in [(pt.lo, pt.hi), (pt.hi, pt.lo)] {
                    if layer_at(&end) != layer || (layer_at(&other) == layer && end.y > other.y) { continue; }
                    let s = to_s(end.x, end.z);
                    if s[0] < p0[0] || s[1] < p0[1] || s[0] > p1[0] || s[1] > p1[1] { continue; }
                    portal_icon(&dl, s, pt.lift, 1.0);
                    let rise = pt.hi.y - pt.lo.y;
                    consider(s, &format!("{}  ({:.0} m {})", if pt.lift { "Lift" } else { "Ladder" }, rise, if end.y < other.y { "up" } else { "down" }), end, Hit::Place);
                }
            }
        }
        for (pi, pin) in st.pins().iter().enumerate().filter(|(_, p)| pin_layer(p) == layer) {
            let s = to_s(pin.x, pin.z);
            dl.add_rect([s[0] - 5.0, s[1] - 5.0], [s[0] + 5.0, s[1] + 5.0], c32([20, 40, 60], 0.95)).filled(true).build();
            dl.add_rect([s[0] - 3.5, s[1] - 3.5], [s[0] + 3.5, s[1] + 3.5], c32([120, 200, 255], 1.0)).filled(true).build();
            dl.add_text([s[0] + 8.0, s[1] - 8.0], c32([170, 220, 255], 0.95), &pin.name);
            consider(s, &format!("Pin: {}", pin.name), GPos { world: pin.world, x: pin.x, y: pin.y, z: pin.z }, Hit::Pin(pi));
        }
        // Next located step of each tracked quest.
        for id in st.tracked() {
            let Some(qv) = d.quests.iter().find(|x| x.id == id) else { continue };
            let Some(sv) = qv.steps.iter().find(|s| !s.done && s.at.is_some()) else { continue };
            let at = sv.at.unwrap();
            if at.world != world_of(layer) { continue; }
            let s = to_s(at.x, at.z);
            diamond(&dl, s, 8.0, c32([255, 214, 120], 1.0));
            dl.add_text([s[0] + 10.0, s[1] - 8.0], c32([255, 214, 120], 1.0), &qv.name);
            consider(s, &format!("{}: {}", qv.name, sv.text), at, Hit::Place);
        }
        if let Some(w) = st.waypoint.as_ref().filter(|w| w.pos.world == world_of(layer)) {
            let s = to_s(w.pos.x, w.pos.z);
            diamond(&dl, s, 10.0, c32([255, 240, 170], 1.0));
            dl.add_circle(s, 14.0, c32([255, 240, 170], 0.9)).thickness(2.0).build();
            consider(s, &format!("Waypoint: {}", w.label), w.pos, Hit::Waypoint);
        }
        if let Some(p) = d.player.filter(|_| d.map_layer == layer) {
            let s = to_s(p.x, p.z);
            let ang = cam.map(|cm| { let (_, f) = super::ground_basis(cm); f[0].atan2(f[1]) }).unwrap_or(0.0);
            dl.add_circle(s, 11.0, c32([0, 0, 0], 0.55)).filled(true).build();
            super::arrow(&dl, s, ang, 7.0, c32([255, 255, 255], 1.0));
        }

        // Scale bar.
        let metres = nice(120.0 * mpp);
        let px = metres / mpp;
        let b = [p0[0] + 16.0, p1[1] - 18.0];
        dl.add_line(b, [b[0] + px, b[1]], c32([240, 230, 200], 0.9)).thickness(2.0).build();
        dl.add_text([b[0], b[1] - 18.0], c32([240, 230, 200], 0.9), dist_label(metres));

        if let Some((_, name, pos, hit)) = hover.clone() {
            let dist = d.player.filter(|p| p.world == pos.world).map(|p| format!("  ({})", dist_label(p.dist2d(&pos)))).unwrap_or_default();
            let extra = match hit { Hit::Pin(_) => "\nRight-click: delete pin", Hit::Waypoint => "\nRight-click: clear waypoint", Hit::Place => "" };
            let click = if hit == Hit::Waypoint { "" } else { "\nClick: set waypoint" };
            ui.tooltip_text(format!("{name}{dist}{click}{extra}"));
            if hit != Hit::Waypoint && ui.is_mouse_released(MouseButton::Left) && ui.mouse_drag_delta_with_button(MouseButton::Left) == [0.0, 0.0] {
                st.waypoint = Some(Waypoint { label: name.trim_start_matches("Pin: ").to_string(), pos });
            }
            if ui.is_mouse_clicked(MouseButton::Right) {
                match hit {
                    Hit::Pin(i) => { if i < st.me().pins.len() { st.me().pins.remove(i); st.save(); } }
                    Hit::Waypoint => st.waypoint = None,
                    Hit::Place => {}
                }
            }
        } else if hovered {
            let (wx, wz) = to_w(mp);
            let here = GPos { world: world_of(layer), x: wx, y: d.player.map(|p| p.y).unwrap_or(0.0), z: wz };
            if ui.is_mouse_double_clicked(MouseButton::Left) {
                st.waypoint = Some(Waypoint { label: "Map marker".into(), pos: here });
            }
            if ui.is_mouse_clicked(MouseButton::Right) {
                let n = st.pins().len() + 1;
                st.me().pins.push(Pin { name: format!("Pin {n}"), world: here.world, x: here.x, y: here.y, z: here.z, layer });
                st.save();
            }
        }
    });
    ui.text_colored(DIM, "Drag: move. Wheel: zoom. Click a marker: waypoint. Double-click: mark a spot. Right-click: drop a pin; right-click a pin or the waypoint to remove it.");
    let _ = GOLD;
}

fn diamond(dl: &imgui::DrawListMut, s: [f32; 2], r: f32, col: ImColor32) {
    dl.add_triangle([s[0], s[1] - r], [s[0] + r * 0.7, s[1]], [s[0], s[1] + r], col).filled(true).build();
    dl.add_triangle([s[0], s[1] - r], [s[0] - r * 0.7, s[1]], [s[0], s[1] + r], col).filled(true).build();
}

/// Round a length down to 1, 2 or 5 times a power of ten.
fn nice(m: f32) -> f32 {
    let p = 10f32.powf(m.log10().floor());
    [5.0, 2.0, 1.0].into_iter().map(|k| k * p).find(|v| *v <= m).unwrap_or(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_and_scale() {
        assert_eq!(level_for(0.5), 0);
        assert_eq!(level_for(1.9), 0);
        assert_eq!(level_for(2.0), 1);
        assert_eq!(level_for(9.0), 3);
        assert_eq!(level_for(24.0), 3);
        assert_eq!(nice(130.0), 100.0);
        assert_eq!(nice(260.0), 200.0);
        assert_eq!(nice(7.0), 5.0);
    }
}
