//! Drawing helpers that follow the game's own HUD language: dark bands that fade out at the ends,
//! hair-thin gold rules, small diamonds, serif text with a soft shadow, and thin framed bars.
use hudhook::imgui::{DrawListMut, ImColor32, Ui};

/// The game's palette: warm off-white body text, pale gold headings, muted ember for warnings.
pub const TEXT: [u8; 3] = [222, 216, 202];
pub const DIM: [u8; 3] = [158, 148, 128];
pub const GOLD: [u8; 3] = [224, 200, 140];
pub const RULE: [u8; 3] = [176, 150, 98];
pub const EMBER: [u8; 3] = [222, 128, 84];
pub const SKY: [u8; 3] = [150, 190, 228];

pub fn c(c: [u8; 3], a: f32) -> ImColor32 { ImColor32::from_rgba(c[0], c[1], c[2], (a.clamp(0.0, 1.0) * 255.0) as u8) }

fn scale(c: [u8; 3], k: f32) -> [u8; 3] { c.map(|v| (v as f32 * k).clamp(0.0, 255.0) as u8) }

/// Text with the game's soft drop shadow.
pub fn text(dl: &DrawListMut, p: [f32; 2], col: [u8; 3], a: f32, t: &str) {
    dl.add_text([p[0] + 1.0, p[1] + 1.5], c([0, 0, 0], a * 0.55), t);
    dl.add_text([p[0] + 1.5, p[1] + 2.0], c([0, 0, 0], a * 0.35), t);
    dl.add_text(p, c(col, a), t);
}

/// Horizontal rule that fades out toward both ends (`fade` = share of the width used to fade).
pub fn rule(dl: &DrawListMut, x0: f32, x1: f32, y: f32, col: [u8; 3], a: f32, fade: f32) {
    let f = (x1 - x0) * fade;
    let (on, off) = (c(col, a), c(col, 0.0));
    dl.add_rect_filled_multicolor([x0, y], [x0 + f, y + 1.0], off, on, on, off);
    dl.add_rect([x0 + f, y], [x1 - f, y + 1.0], on).filled(true).build();
    dl.add_rect_filled_multicolor([x1 - f, y], [x1, y + 1.0], on, off, off, on);
}

/// Dark band whose ends fade out, with gold rules above and below (the game's notice banners).
pub fn band(dl: &DrawListMut, x0: f32, x1: f32, y0: f32, y1: f32, a: f32, accent: [u8; 3]) {
    let f = ((x1 - x0) * 0.18).min(140.0);
    let (on, off) = (c([6, 5, 4], 0.78 * a), c([6, 5, 4], 0.0));
    dl.add_rect_filled_multicolor([x0, y0], [x0 + f, y1], off, on, on, off);
    dl.add_rect([x0 + f, y0], [x1 - f, y1], on).filled(true).build();
    dl.add_rect_filled_multicolor([x1 - f, y0], [x1, y1], on, off, off, on);
    rule(dl, x0, x1, y0, accent, 0.75 * a, 0.3);
    rule(dl, x0, x1, y1 - 1.0, accent, 0.75 * a, 0.3);
}

/// Band that fades out toward the left only (for panels hugging the right edge of the screen).
pub fn side_band(dl: &DrawListMut, x0: f32, x1: f32, y0: f32, y1: f32, a: f32) {
    let f = ((x1 - x0) * 0.35).min(120.0);
    let (on, off) = (c([6, 5, 4], 0.55 * a), c([6, 5, 4], 0.0));
    dl.add_rect_filled_multicolor([x0, y0], [x0 + f, y1], off, on, on, off);
    dl.add_rect([x0 + f, y0], [x1, y1], on).filled(true).build();
}

pub fn diamond(dl: &DrawListMut, ctr: [f32; 2], r: f32, col: ImColor32, filled: bool) {
    let p = [[ctr[0], ctr[1] - r], [ctr[0] + r * 0.72, ctr[1]], [ctr[0], ctr[1] + r], [ctr[0] - r * 0.72, ctr[1]]];
    if filled {
        dl.add_triangle(p[0], p[1], p[2], col).filled(true).build();
        dl.add_triangle(p[0], p[2], p[3], col).filled(true).build();
    } else {
        dl.add_polyline(vec![p[0], p[1], p[2], p[3], p[0]], col).thickness(1.0).build();
    }
}

/// Bar in the game's own style (its HP/FP/stamina bars): a dark translucent trough with no box
/// around it, a fill that is lighter at the top with a bright leading edge, a pale silver rule under
/// it and a small ornament at the left end. `hot` (0..1) makes it breathe when it's about to pop.
pub fn bar(dl: &DrawListMut, x: f32, y: f32, w: f32, h: f32, fill: f32, col: [u8; 3], hot: f32, caps: bool) {
    let fill = fill.clamp(0.0, 1.0);
    if hot > 0.0 {
        for (g, a) in [(5.0, 0.06), (3.0, 0.10), (1.5, 0.16)] {
            dl.add_rect([x - g, y - g], [x + w * fill + g, y + h + g], c(col, a * (0.5 + hot))).filled(true).rounding(g).build();
        }
    }
    dl.add_rect([x, y - 1.0], [x + w, y + h], c([6, 6, 6], 0.62)).filled(true).build();
    if fill > 0.0 {
        let fx = x + w * fill;
        let k = 1.0 + 0.25 * hot;
        let (top, bot) = (c(scale(col, 1.12 * k), 1.0), c(scale(col, 0.7 * k), 1.0));
        dl.add_rect_filled_multicolor([x, y], [fx, y + h], top, top, bot, bot);
        if fill < 1.0 { dl.add_rect([fx - 1.0, y], [fx, y + h], c(scale(col, 1.6), 0.85)).filled(true).build(); }
    }
    let silver = [200, 188, 156];
    dl.add_rect([x, y + h], [x + w, y + h + 1.0], c(silver, 0.8)).filled(true).build();
    dl.add_rect([x + w - 1.0, y - 1.0], [x + w, y + h + 1.0], c(silver, 0.55)).filled(true).build();
    let r = (h * 0.5 + 2.5).max(3.5);
    if caps {
        for cx in [x - r * 0.4, x + w + r * 0.4] {
            diamond(dl, [cx, y + h * 0.5], r, c([14, 12, 10], 0.9), true);
            diamond(dl, [cx, y + h * 0.5], r, c(silver, 0.9), false);
        }
    }
}

/// Word-wrap to a pixel width. Breaks only at plain spaces, so "904\u{a0}m" stays together.
pub fn wrap_px(ui: &Ui, t: &str, max: f32) -> Vec<String> {
    let mut out = vec![String::new()];
    for word in t.split(' ').filter(|w| !w.is_empty()) {
        let cur = out.last_mut().unwrap();
        let cand = if cur.is_empty() { word.to_string() } else { format!("{cur} {word}") };
        if !cur.is_empty() && ui.calc_text_size(&cand)[0] > max { out.push(word.to_string()); } else { *cur = cand; }
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn scale_clamps() {
        assert_eq!(super::scale([200, 100, 0], 2.0), [255, 200, 0]);
    }
}
