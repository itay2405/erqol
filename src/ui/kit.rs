//! Design kit for the mod manager: section headers, setting rows with switches and sliders, cards.
//! One look everywhere: a label on the left (with a one-line description under it), the control
//! right-aligned in a fixed column, quiet hover, sections separated by a heading and a hairline.
use super::imgui::{self, ImColor32, Ui};
use super::{em, fonts, DIM, GOLD};

const LINE: ImColor32 = ImColor32::from_rgba(255, 255, 255, 20);

/// Section heading: semibold label and a hairline under it.
pub fn section(ui: &Ui, title: &str) {
    let e = em(ui);
    ui.dummy([0.0, 14.0 * e]);
    { let _f = fonts()[1].map(|f| ui.push_font(f)); ui.text_colored([0.93, 0.89, 0.8, 1.0], title); }
    let p = ui.cursor_screen_pos();
    let x1 = ui.window_pos()[0] + ui.window_content_region_max()[0];
    ui.get_window_draw_list().add_line([p[0], p[1] + 3.0 * e], [x1, p[1] + 3.0 * e], LINE).build();
    ui.dummy([0.0, 8.0 * e]);
}

/// Width of the control column on setting rows.
pub fn ctrl_w(ui: &Ui) -> f32 { 260.0 * em(ui) }

/// One setting: label and description on the left, `control` drawn right-aligned. Returns what control returns.
pub fn row<R>(ui: &Ui, id: &str, label: &str, desc: &str, control: impl FnOnce(&Ui) -> R) -> R {
    let e = em(ui);
    let _id = ui.push_id(id);
    let x0 = ui.cursor_pos()[0];
    let p = ui.cursor_screen_pos();
    let full = ui.content_region_avail()[0];
    let cw = ctrl_w(ui);
    let lw = (full - cw - 24.0 * e).max(120.0 * e);
    let y0 = ui.cursor_pos()[1];
    ui.group(|| {
        let _w = ui.push_text_wrap_pos_with_pos(x0 + lw);
        ui.text(label);
        if !desc.is_empty() { ui.text_colored(DIM, desc); }
    });
    let left_h = ui.item_rect_size()[1];
    let fh = ui.frame_height();
    ui.set_cursor_pos([x0 + full - cw, y0 + ((left_h - fh) * 0.5).max(0.0).min(ui.text_line_height() - fh * 0.5).max(0.0)]);
    let r = ui.group(|| control(ui));
    let h = left_h.max(ui.item_rect_size()[1]);
    // Quiet hover band behind the whole row.
    if ui.is_mouse_hovering_rect(p, [p[0] + full, p[1] + h]) {
        let dl = ui.get_window_draw_list();
        dl.add_rect([p[0] - 8.0 * e, p[1] - 4.0 * e], [p[0] + full + 4.0 * e, p[1] + h + 4.0 * e], ImColor32::from_rgba(255, 255, 255, 7)).filled(true).rounding(6.0 * e).build();
    }
    ui.set_cursor_pos([x0, y0 + h + 10.0 * e]);
    r
}

/// Toggle switch; returns true when it changed.
pub fn switch(ui: &Ui, id: &str, v: &mut bool) -> bool {
    let e = em(ui);
    let (w, h) = ((38.0 * e).round(), (20.0 * e).round());
    let p = ui.cursor_screen_pos();
    let p = [p[0], p[1] + ((ui.frame_height() - h) * 0.5).round()];
    ui.set_cursor_screen_pos(p);
    let hit = ui.invisible_button(id, [w, h]);
    if hit { *v = !*v; }
    let hov = ui.is_item_hovered();
    // Draw-list colours ignore style alpha, so fade by hand inside begin_disabled (it lowers style.alpha).
    let k = ui.clone_style().alpha;
    let c = |r: u8, g: u8, b: u8, a: u8| ImColor32::from_rgba(r, g, b, (a as f32 * k) as u8);
    let dl = ui.get_window_draw_list();
    let bg = if *v { c(214, 178, 108, if hov { 255 } else { 235 }) } else { c(255, 255, 255, if hov { 46 } else { 30 }) };
    dl.add_rect(p, [p[0] + w, p[1] + h], bg).filled(true).rounding(h * 0.5).build();
    let r = h * 0.5 - 3.0 * e;
    let cx = if *v { p[0] + w - h * 0.5 } else { p[0] + h * 0.5 };
    dl.add_circle([cx, p[1] + h * 0.5], r, if *v { c(28, 24, 18, 255) } else { c(200, 200, 206, 255) }).filled(true).build();
    hit
}

/// A setting with an on/off switch.
pub fn toggle(ui: &Ui, label: &str, desc: &str, v: &mut bool) -> bool {
    row(ui, label, label, desc, |ui| {
        // Switches sit at the far right, where the eye expects them.
        ui.set_cursor_pos([ui.cursor_pos()[0] + ctrl_w(ui) - (38.0 * em(ui)).round(), ui.cursor_pos()[1]]);
        switch(ui, "##sw", v)
    })
}

/// A setting with a slider (f32); `fmt` is a printf format like "%.0f m".
pub fn slider_f(ui: &Ui, label: &str, desc: &str, v: &mut f32, lo: f32, hi: f32, fmt: &str) -> bool {
    row(ui, label, label, desc, |ui| { ui.set_next_item_width(ctrl_w(ui)); ui.slider_config("##s", lo, hi).display_format(fmt).build(v) })
}

/// A setting with an integer slider.
pub fn slider_i(ui: &Ui, label: &str, desc: &str, v: &mut i32, lo: i32, hi: i32, fmt: &str) -> bool {
    row(ui, label, label, desc, |ui| { ui.set_next_item_width(ctrl_w(ui)); ui.slider_config("##s", lo, hi).display_format(fmt).build(v) })
}

/// Indented sub-settings, shown dimmed and inert while `on` is false (never hidden: you can see what turning it on gives).
pub fn sub(ui: &Ui, on: bool, body: impl FnOnce(&Ui)) {
    let e = em(ui);
    ui.indent_by(22.0 * e);
    let _d = ui.begin_disabled(!on);
    body(ui);
    ui.unindent_by(22.0 * e);
}

/// Panel with a slightly raised background, for grouping related content (cards on overview pages).
pub fn card(ui: &Ui, id: &str, size: [f32; 2], body: impl FnOnce(&Ui)) {
    let e = em(ui);
    let _bg = ui.push_style_color(imgui::StyleColor::ChildBg, [1.0, 1.0, 1.0, 0.035]);
    let _r = ui.push_style_var(imgui::StyleVar::ChildRounding(10.0 * e));
    let _p = ui.push_style_var(imgui::StyleVar::WindowPadding([16.0 * e, 14.0 * e]));
    ui.child_window(id).size(size).always_use_window_padding(true).build(|| body(ui));
}

/// Card title: small gold caps-like label.
pub fn card_title(ui: &Ui, t: &str) {
    { let _f = fonts()[1].map(|f| ui.push_font(f)); ui.text_colored(GOLD, t); }
    ui.dummy([0.0, 4.0 * em(ui)]);
}

/// Primary call-to-action button (gold), returns clicked.
/// A plain button the same height as `primary`, for its neighbours (Back, Details...).
pub fn secondary(ui: &Ui, label: &str, w: f32) -> bool {
    let _p = ui.push_style_var(imgui::StyleVar::FramePadding([14.0 * em(ui), 7.0 * em(ui)]));
    ui.button_with_size(label, [w, 0.0])
}

pub fn primary(ui: &Ui, label: &str, w: f32) -> bool {
    use imgui::StyleColor as C;
    let _a = ui.push_style_color(C::Button, [0.84, 0.70, 0.42, 0.9]);
    let _b = ui.push_style_color(C::ButtonHovered, [0.92, 0.78, 0.50, 1.0]);
    let _c = ui.push_style_color(C::ButtonActive, [0.76, 0.62, 0.36, 1.0]);
    let _t = ui.push_style_color(C::Text, [0.1, 0.08, 0.05, 1.0]);
    let _p = ui.push_style_var(imgui::StyleVar::FramePadding([14.0 * em(ui), 7.0 * em(ui)]));
    ui.button_with_size(label, [w, 0.0])
}
