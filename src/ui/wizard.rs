//! First-launch setup, like an add-on's welcome or a server's onboarding: what you want on screen,
//! how you like to play, how it looks. Every choice is a normal setting, so nothing is hidden: the
//! pages in Settings show the same switches, and the setup can be run again from Settings > Setup.
use super::imgui::{self, ImColor32, Ui};
use super::{em, fonts, kit, UiState, DIM, GOLD};

const STEPS: [&str; 5] = ["Welcome", "Look", "On screen", "Gameplay", "Ready"];

/// A selectable card: icon, title, one line; click toggles. Returns true when toggled.
fn choice(ui: &Ui, id: &str, icon: &str, title: &str, desc: &str, on: &mut bool, w: f32) -> bool {
    let e = em(ui);
    let h = 2.0 * ui.text_line_height() + ui.text_line_height_with_spacing() + 22.0 * e;
    let p = ui.cursor_screen_pos();
    let hov = ui.is_mouse_hovering_rect(p, [p[0] + w, p[1] + h]);
    let pad = 14.0 * e;
    {
        let dl = ui.get_window_draw_list();
        let bg = if *on { ImColor32::from_rgba(219, 184, 115, 26) } else { ImColor32::from_rgba(255, 255, 255, if hov { 14 } else { 8 }) };
        dl.add_rect(p, [p[0] + w, p[1] + h], bg).filled(true).rounding(10.0 * e).build();
        let border = if *on { ImColor32::from_rgba(219, 184, 115, 200) } else { ImColor32::from_rgba(255, 255, 255, if hov { 40 } else { 20 }) };
        dl.add_rect(p, [p[0] + w, p[1] + h], border).rounding(10.0 * e).thickness(1.2 * e).build();
        dl.add_text([p[0] + pad, p[1] + pad], if *on { ImColor32::from_rgb(230, 194, 122) } else { ImColor32::from_rgb(160, 160, 170) }, icon);
        dl.add_text([p[0] + pad + 28.0 * e, p[1] + pad], ImColor32::from_rgb(236, 236, 240), title);
        // Check mark circle, top right.
        let c = [p[0] + w - pad - 8.0 * e, p[1] + pad + 8.0 * e];
        if *on {
            dl.add_circle(c, 9.0 * e, ImColor32::from_rgb(214, 178, 108)).filled(true).build();
            dl.add_polyline(vec![[c[0] - 4.0 * e, c[1]], [c[0] - 1.0 * e, c[1] + 3.0 * e], [c[0] + 4.5 * e, c[1] - 3.5 * e]], ImColor32::from_rgb(28, 24, 18)).thickness(1.8 * e).build();
        } else {
            dl.add_circle(c, 9.0 * e, ImColor32::from_rgba(255, 255, 255, 60)).thickness(1.2 * e).build();
        }
    }
    // Description wrapped inside the card, then the click area over the whole card (the last item, so same_line follows the card).
    ui.set_cursor_screen_pos([p[0] + pad + 28.0 * e, p[1] + pad + ui.text_line_height_with_spacing()]);
    {
        let _w = ui.push_text_wrap_pos_with_pos(ui.cursor_pos()[0] + w - 2.0 * pad - 28.0 * e);
        ui.text_colored(DIM, desc);
    }
    ui.set_cursor_screen_pos(p);
    let hit = ui.invisible_button(id, [w, h]);
    if hit { *on = !*on; }
    hit
}

/// Cards in two columns.
fn grid(ui: &Ui, items: &mut [(&str, &str, &str, &mut bool)]) {
    let e = em(ui);
    let gap = 12.0 * e;
    let w = ((ui.content_region_avail()[0] - gap) * 0.5).floor();
    for (i, (icon, title, desc, v)) in items.iter_mut().enumerate() {
        if i % 2 == 1 { ui.same_line_with_spacing(0.0, gap); }
        choice(ui, title, icon, title, desc, v, w);
        if i % 2 == 1 { ui.dummy([0.0, gap - ui.clone_style().item_spacing[1]]); }
    }
    if items.len() % 2 == 1 { ui.dummy([0.0, gap]); }
}

fn title(ui: &Ui, t: &str, sub: &str) {
    { let _f = fonts()[2].map(|f| ui.push_font(f)); ui.text(t); }
    ui.text_colored(DIM, sub);
    ui.dummy([0.0, 14.0 * em(ui)]);
}

pub(super) fn draw(ui: &Ui, st: &mut UiState) {
    let e = em(ui);
    let Some(step) = st.wizard else { return };
    let old = crate::cfg();
    let mut c = old.clone();
    let _p = ui.push_style_var(imgui::StyleVar::WindowPadding([48.0 * e, 32.0 * e]));
    ui.child_window("wizard").always_use_window_padding(true).build(|| {
        // Progress: numbered steps along the top.
        let w = ui.content_region_avail()[0];
        let p = ui.cursor_screen_pos();
        let dl = ui.get_window_draw_list();
        let seg = w / STEPS.len() as f32;
        for (i, name) in STEPS.iter().enumerate() {
            let x = p[0] + seg * i as f32;
            let done = (i as u8) <= step;
            let col = if done { ImColor32::from_rgb(214, 178, 108) } else { ImColor32::from_rgba(255, 255, 255, 34) };
            dl.add_rect([x, p[1]], [x + seg - 8.0 * e, p[1] + 3.0 * e], col).filled(true).rounding(2.0).build();
            let tc = if i as u8 == step { ImColor32::from_rgb(236, 226, 200) } else if done { ImColor32::from_rgb(170, 160, 140) } else { ImColor32::from_rgb(110, 110, 120) };
            dl.add_text([x, p[1] + 10.0 * e], tc, format!("{}. {name}", i + 1));
        }
        drop(dl);
        ui.dummy([0.0, 10.0 * e + ui.text_line_height() + 24.0 * e]);

        let foot = ui.frame_height() + 30.0 * e;
        ui.child_window("wiz_body").size([0.0, -foot]).build(|| match step {
            0 => {
                title(ui, "Welcome to erqol", "A quest guide, map, inventory and quality-of-life mod for Elden Ring. Let's set it up the way you like.");
                let rows: [(&str, &str, &str); 4] = [
                    ("\u{e762}", "Every questline, tracked from your save", "Steps tick themselves as you play. The tracker and minimap show the way, and warn you before a choice locks something out."),
                    ("\u{e707}", "A full map, minimap and compass", "Bosses, graces and items, with walking routes to your waypoint."),
                    ("\u{e7b8}", "Your whole inventory in one place", "Search, compare and plan builds, with what to pick up next."),
                    ("\u{e713}", "Small fixes to the game", "Optional: no rune loss, no fall damage, faster respawns, more FPS, ultrawide, and more."),
                ];
                for (icon, t, dsc) in rows {
                    ui.text_colored(GOLD, icon);
                    ui.same_line_with_spacing(0.0, 14.0 * e);
                    ui.group(|| { ui.text(t); let _w = ui.push_text_wrap_pos_with_pos(0.0); ui.text_colored(DIM, dsc); });
                    ui.dummy([0.0, 10.0 * e]);
                }
                ui.dummy([0.0, 6.0 * e]);
                ui.text_colored(DIM, "It takes a minute. Everything you choose here can be changed later in Settings, and nothing gets hidden.");
            }
            1 => {
                title(ui, "How it looks", "Pick a size you can read comfortably from your seat.");
                kit::row(ui, "size", "Text size", "The whole window scales with it.", |ui| {
                    let cur = super::FONT_SIZES.iter().position(|&f| f >= c.ui_font_size).unwrap_or(5);
                    let labels: Vec<String> = super::FONT_SIZES.iter().map(|f| format!("{f:.0}")).collect();
                    let lr: Vec<&str> = labels.iter().map(|s| s.as_str()).collect();
                    if let Some(k) = super::seg(ui, "wsize", &lr, cur) { c.ui_font_size = super::FONT_SIZES[k]; }
                });
                let font_row = |ui: &Ui, id: &str, label: &str, desc: &str, v: &mut String| {
                    kit::row(ui, id, label, desc, |ui| {
                        ui.set_next_item_width(kit::ctrl_w(ui));
                        if let Some(_c) = ui.begin_combo("##f", v.as_str()) {
                            for f in crate::overlay::FACES {
                                if ui.selectable_config(f).selected(v == f).build() { *v = f.to_string(); }
                            }
                        }
                    });
                };
                font_row(ui, "uif", "Menu font", "This window. Inter is made for screens.", &mut c.ui_font);
                font_row(ui, "hudf", "HUD font", "Tracker, minimap and enemy bars. Garamond matches the game's own look.", &mut c.hud_font);
            }
            2 => {
                title(ui, "What do you want on screen?", "Pick everything you'd like to see while you play. You can switch any of them on or off later.");
                grid(ui, &mut [
                    ("\u{e762}", "Quest tracker", "Your followed quests: the next step and where to go.", &mut c.quest_tracker),
                    ("\u{e707}", "Minimap", "Top right, with your waypoint and walking route.", &mut c.minimap),
                    ("\u{e1d2}", "Compass", "Which way to turn, how far, how much to climb.", &mut c.nav_compass),
                    ("\u{e7c1}", "Enemy bars", "Health, status buildup and stance over enemies.", &mut c.status_overlay),
                    ("\u{e8c8}", "Damage numbers", "How hard each hit landed.", &mut c.damage_numbers),
                    ("\u{e95e}", "Low HP warning", "The screen edges pulse red when HP is low.", &mut c.low_hp_warning),
                    ("\u{e719}", "Runes to the next level", "A small line under the minimap.", &mut c.show_level_cost),
                    ("\u{e8f4}", "Follow new quests", "Track a quest when it starts, drop it when it's done.", &mut c.auto_follow),
                ]);
            }
            3 => {
                title(ui, "How do you like to play?", "These change the game itself. Untick anything you'd rather keep the way the game made it.");
                let mut stacks = c.stack_multiplier > 1;
                grid(ui, &mut [
                    ("\u{e8c9}", "No rune loss on death", "Keep your runes when you die.", &mut c.no_rune_loss),
                    ("\u{e7f2}", "No fall damage", "Falls don't hurt. Bottomless pits still kill.", &mut c.no_fall_damage),
                    ("\u{e72c}", "Fast respawn", "Skip the long fade after dying.", &mut c.fast_respawn),
                    ("\u{e7b8}", "Bigger stacks", "Carry three times as many of each consumable.", &mut stacks),
                    ("\u{e8b4}", "Calmer camera", "The camera stays where you put it while you move.", &mut c.disable_camera_auto_rotate),
                    ("\u{e7f4}", "Skip intro logos", "Straight to the title screen.", &mut c.skip_intro_logos),
                    ("\u{e768}", "Continue to your last save", "Skip the title screen too.", &mut c.auto_continue),
                    ("\u{e7f8}", "Ultrawide", "Fill wide monitors, no black bars.", &mut c.ultrawide),
                ]);
                // Only touch the multiplier when the card was clicked, so an existing x2 isn't bumped to x3.
                if stacks != (c.stack_multiplier > 1) { c.stack_multiplier = if stacks { 3 } else { 1 }; }
                ui.text_colored(DIM, "Cheats (infinite stamina, items, runes and more) are under Cheats in the sidebar. They're all off.");
            }
            _ => {
                title(ui, "You're all set", "Here's how to get around.");
                let keys = [
                    (c.manager_key.as_str(), "Open this window (frees the mouse)"),
                    (c.journal_key.as_str(), "Open your quests"),
                    (c.map_key.as_str(), "Open the full map"),
                    (c.storage_key.as_str(), "Open your inventory"),
                    ("Ctrl + F", "Search everything in this window"),
                ];
                for (k, t) in keys {
                    kit::row(ui, t, t, "", |ui| ui.text_colored(GOLD, k));
                }
                ui.text_colored(DIM, "Change keys in Settings > Keys. Run this setup again from Settings > Setup.");
            }
        });
        // Footer: Skip on the left, Back and Next on the right.
        ui.separator();
        ui.dummy([0.0, 8.0 * e]);
        let bw = 130.0 * e;
        let last = step as usize == STEPS.len() - 1;
        if !last {
            if ui.button_with_size("Skip setup", [bw, 0.0]) { c.setup_done = true; st.wizard = None; }
        }
        let right = ui.window_content_region_max()[0] - if step > 0 { 2.0 * bw + 8.0 * e } else { bw };
        ui.same_line_with_pos(right);
        if step > 0 {
            if ui.button_with_size("Back", [bw, 0.0]) { st.wizard = Some(step - 1); }
            ui.same_line_with_spacing(0.0, 8.0 * e);
        }
        if kit::primary(ui, if last { "Start playing" } else if step == 0 { "Get started" } else { "Next" }, bw) {
            if last { c.setup_done = true; st.wizard = None; st.page = crate::hotkeys::TAB_HOME; } else { st.wizard = Some(step + 1); }
        }
    });
    if c != old { crate::set_cfg(c); }
}
