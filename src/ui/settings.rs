//! Mod manager tabs: every mod's settings (applied live and saved to erqol.toml) and key bindings.
use std::sync::atomic::Ordering;

use hudhook::imgui::Ui;

use super::{kit, UiState, DIM, GOLD};
use crate::{config::Config, hotkeys};

const WARN: [f32; 4] = [0.95, 0.55, 0.35, 1.0];

/// Runs a settings page: edits a copy of the config and saves it if anything changed.
fn page(ui: &Ui, id: &str, body: impl FnOnce(&Ui, &mut Config)) {
    let old = crate::cfg();
    let mut c = old.clone();
    ui.child_window(id).build(|| body(ui, &mut c));
    if c != old { crate::set_cfg(c); }
}

pub(super) fn gameplay_tab(ui: &Ui) {
    page(ui, "set_game", |ui, c| {
        kit::section(ui, "Death and falling");
        kit::toggle(ui, "No rune loss on death", "Keep your runes when you die. No bloodstain run needed.", &mut c.no_rune_loss);
        kit::sub(ui, !c.no_rune_loss, |ui| { kit::toggle(ui, "Warn when many runes are at risk", "Under the minimap, once you carry two level-ups' worth. Only with rune loss on.", &mut c.rune_reminder); });
        kit::toggle(ui, "No fall damage", "Falls don't hurt. Bottomless pits still kill.", &mut c.no_fall_damage);
        let on = c.no_fall_damage;
        kit::sub(ui, on, |ui| { kit::slider_f(ui, "Deadly drop", "A fall deeper than this still kills (bottomless pits).", &mut c.fall_pit_depth, 40.0, 400.0, "%.0f m"); });
        kit::toggle(ui, "Fast respawn", "Skip the long death screen fade.", &mut c.fast_respawn);
        kit::section(ui, "Items");
        let mut m = c.stack_multiplier as i32;
        if kit::slider_i(ui, "Stack size multiplier", "Carry more of each consumable, up to 999. Flasks aren't affected. 1 = off.", &mut m, 1, 10, "x%d") { c.stack_multiplier = m as u32; }
        kit::section(ui, "Camera");
        kit::toggle(ui, "No camera auto-rotate", "The camera stays where you put it while you move.", &mut c.disable_camera_auto_rotate);
        kit::toggle(ui, "Keep the camera on lock-on", "Pressing lock-on with nothing to target doesn't snap the camera forward.", &mut c.disable_camera_reset);
        kit::slider_f(ui, "Field of view", "1.00 is the game's own. Applies live.", &mut c.fov_scale, 0.8, 1.5, "x%.2f");
    });
}

pub(super) fn display_tab(ui: &Ui) {
    page(ui, "set_display", |ui, c| {
        kit::section(ui, "Screen");
        kit::toggle(ui, "Ultrawide", "Fill wide monitors (no black bars). If nothing changes, switch resolution once.", &mut c.ultrawide);
        let mut fps = c.fps_limit as i32;
        if kit::slider_i(ui, "Frame rate limit", "60 is the game's own. For more than your monitor's refresh rate, turn VSync off in the game.", &mut fps, 30, 240, "%d FPS") { c.fps_limit = fps as u32; }
        kit::toggle(ui, "Full refresh rate in exclusive fullscreen", "Applies the next time the game sets the display mode (restart).", &mut c.unlock_fullscreen_refresh);
        kit::section(ui, "Startup");
        kit::toggle(ui, "Skip intro logos", "From the next launch.", &mut c.skip_intro_logos);
        kit::toggle(ui, "Continue straight into your last save", "Skips the title screen from the next launch. Press any key while it starts to stop it.", &mut c.auto_continue);
        let mut keep = c.save_backups as i32;
        if kit::slider_i(ui, "Save backups to keep", "A copy of your save each launch, in erqol\\save_backups. 0 = off.", &mut keep, 0, 50, "%d") { c.save_backups = keep as u32; }
    });
}

pub(super) fn hud_tab(ui: &Ui, st: &mut UiState) {
    page(ui, "set_hud", |ui, c| {
        kit::section(ui, "Quest tracker");
        kit::toggle(ui, "Quest tracker", "Your followed quests on the right: the next step, where to go, what to bring back.", &mut c.quest_tracker);
        let on = c.quest_tracker;
        kit::sub(ui, on, |ui| { kit::toggle(ui, "Hide it in boss arenas", "Near a boss you haven't beaten.", &mut c.tracker_hide_boss); });
        kit::toggle(ui, "Follow new quests automatically", "Start following a quest when it begins, stop when it's done.", &mut c.auto_follow);
        kit::section(ui, "Navigation");
        kit::toggle(ui, "Compass", "Top of the screen: which way to your waypoint, how far, how much to climb.", &mut c.nav_compass);
        kit::toggle(ui, "Minimap", "Top right. Zoom with = and -, resize with Shift + = and -.", &mut c.minimap);
        let on = c.minimap;
        kit::sub(ui, on, |ui| {
            // view is 0 until the minimap's first frame fills in the defaults
            if st.view.minimap_size <= 0.0 { st.view.minimap_size = c.minimap_size; }
            if st.view.minimap_zoom <= 0.0 { st.view.minimap_zoom = 1.0; }
            let mut size = st.view.minimap_size;
            let mut range = c.minimap_range / st.view.minimap_zoom;
            let mut ch = kit::slider_f(ui, "Minimap size", "", &mut size, super::SIZE_MIN, super::SIZE_MAX, "%.0f");
            ch |= kit::row(ui, "mmr", "Minimap shows", "Radius around you.", |ui| { ui.set_next_item_width(kit::ctrl_w(ui)); ui.slider_config("##r", super::RANGE_MIN, super::RANGE_MAX).display_format("%.0f m").flags(super::imgui::SliderFlags::LOGARITHMIC).build(&mut range) });
            if ch { st.view.minimap_size = size; st.view.minimap_zoom = c.minimap_range.max(1.0) / range.clamp(super::RANGE_MIN, super::RANGE_MAX); st.save_view(); }
            let mut mo = (c.minimap_opacity * 100.0).round() as i32;
            if kit::slider_i(ui, "Minimap opacity", "Lower it to see the game through the map.", &mut mo, 20, 100, "%d%%") { c.minimap_opacity = mo as f32 / 100.0; }
            kit::toggle(ui, "Runes to the next level", "Under the minimap.", &mut c.show_level_cost);
        });
        kit::section(ui, "Enemies");
        kit::toggle(ui, "Enemy bars", "Health, status buildup (bleed, frost, poison...) and stance over enemies and bosses.", &mut c.status_overlay);
        let on = c.status_overlay;
        kit::sub(ui, on, |ui| {
            kit::toggle(ui, "Stance bar", "How close an enemy is to a stance break.", &mut c.show_posture);
            kit::toggle(ui, "Damage numbers", "How hard each hit landed.", &mut c.damage_numbers);
            kit::slider_f(ui, "Show bars within", "", &mut c.overlay_range, 10.0, 100.0, "%.0f m");
        });
        kit::section(ui, "Alerts");
        kit::toggle(ui, "Low HP warning", "The screen edges pulse red.", &mut c.low_hp_warning);
        let on = c.low_hp_warning;
        kit::sub(ui, on, |ui| {
            let mut pct = c.low_hp_at * 100.0;
            if kit::slider_f(ui, "Warn below", "", &mut pct, 10.0, 60.0, "%.0f%% HP") { c.low_hp_at = pct / 100.0; }
        });
    });
}

pub(super) fn interface_tab(ui: &Ui) {
    page(ui, "set_ui", |ui, c| {
        kit::section(ui, "Text");
        let font_pick = |ui: &Ui, id: &str, label: &str, desc: &str, v: &mut String| {
            kit::row(ui, id, label, desc, |ui| {
                ui.set_next_item_width(kit::ctrl_w(ui));
                if let Some(_c) = ui.begin_combo("##f", v.as_str()) {
                    for f in crate::overlay::FACES {
                        let lbl = if f == crate::overlay::FACES[0] { format!("{f} (default)") } else if f == "Garamond" { "Garamond (game style)".into() } else { f.to_string() };
                        if ui.selectable_config(lbl).selected(v == f).build() { *v = f.to_string(); }
                    }
                }
            });
        };
        font_pick(ui, "uif", "Menu font", "This window.", &mut c.ui_font);
        font_pick(ui, "hudf", "HUD font", "Quest tracker, minimap, compass and enemy bars.", &mut c.hud_font);
        kit::row(ui, "size", "Text size", "The layout follows it.", |ui| {
            let cur = super::FONT_SIZES.iter().position(|&f| f >= c.ui_font_size).unwrap_or(5);
            let labels: Vec<String> = super::FONT_SIZES.iter().map(|f| format!("{f:.0}")).collect();
            let lr: Vec<&str> = labels.iter().map(|s| s.as_str()).collect();
            if let Some(k) = super::seg(ui, "fontsize", &lr, cur) { c.ui_font_size = super::FONT_SIZES[k]; }
        });
        kit::section(ui, "Window");
        let mut op = (c.window_opacity * 100.0).round() as i32;
        if kit::slider_i(ui, "Window opacity", "How much of the game shows through this window.", &mut op, 40, 100, "%d%%") { c.window_opacity = op as f32 / 100.0; }
        kit::row(ui, "wsize", "Window size", "Auto keeps the size you drag it to. Presets center the window.", |ui| {
            if let Some(k) = super::seg(ui, "wsz", &["Auto", "Small", "Medium", "Large", "Full"], c.window_size as usize) { c.window_size = k as u8; }
        });
        kit::section(ui, "Details");
        kit::toggle(ui, "Hide extra details", "Leave out item lore, sell prices and storage limits. Effects, stats and warnings always show.", &mut c.hide_extra);
    });
}

/// Setup: run the first-launch setup again, or reset everything.
pub(super) fn setup_tab(ui: &Ui, st: &mut UiState) {
    page(ui, "set_setup", |ui, c| {
        kit::section(ui, "Setup");
        kit::row(ui, "wiz", "Run setup again", "Pick what you use and how it should look, step by step. Nothing is hidden either way.", |ui| {
            if kit::primary(ui, "Open setup", kit::ctrl_w(ui)) { st.wizard = Some(0); }
        });
        kit::row(ui, "reset", "Reset all settings", "Back to the defaults. Your key bindings are kept.", |ui| {
            if kit::secondary(ui, "Reset to defaults", kit::ctrl_w(ui)) { ui.open_popup("Reset all settings?"); }
            // One click must not wipe everything: ask first.
            if let Some(_p) = ui.modal_popup_config("Reset all settings?").always_auto_resize(true).begin_popup() {
                ui.text("Every setting goes back to its default. Your key bindings are kept.");
                ui.dummy([0.0, 6.0]);
                let w = 140.0 * super::em(ui);
                if kit::secondary(ui, "Cancel", w) { ui.close_current_popup(); }
                ui.same_line();
                if kit::primary(ui, "Reset", w) {
                ui.close_current_popup();
                let keep = (c.manager_key.clone(), c.journal_key.clone(), c.map_key.clone(), c.minimap_key.clone(), c.overlay_toggle_key.clone(), c.pause_key.clone(), c.autorun_key.clone(), c.storage_key.clone(), c.setup_done);
                *c = Config::default();
                (c.manager_key, c.journal_key, c.map_key, c.minimap_key, c.overlay_toggle_key, c.pause_key, c.autorun_key, c.storage_key, c.setup_done) = keep;
                }
            }
        });
        ui.dummy([0.0, 6.0 * super::em(ui)]);
        ui.text_colored(DIM, "Every change applies at once and is saved to erqol.toml.");
    });
}

/// (label, accessor) for every rebindable key.
fn bindings() -> [(&'static str, fn(&mut Config) -> &mut String); 8] {
    [
        ("Mod manager (this window, frees the mouse)", |c| &mut c.manager_key),
        ("Journal (quests)", |c| &mut c.journal_key),
        ("Full map", |c| &mut c.map_key),
        ("Minimap on/off", |c| &mut c.minimap_key),
        ("Enemy bars on/off", |c| &mut c.overlay_toggle_key),
        ("Pause anywhere", |c| &mut c.pause_key),
        ("Auto-run (W or S stops it)", |c| &mut c.autorun_key),
        ("Magic Storage (your items)", |c| &mut c.storage_key),
    ]
}

pub(super) fn keys_tab(ui: &Ui, st: &mut UiState) {
    let mut c = crate::cfg();
    let capturing = hotkeys::CAPTURING.load(Ordering::Relaxed);
    // A key arrived for the binding we're waiting on.
    if let Some(i) = st.binding.filter(|_| !capturing) {
        let k = hotkeys::CAPTURED.swap(0, Ordering::Relaxed);
        st.binding = None;
        if k > 0 {
            *(bindings()[i].1)(&mut c) = hotkeys::vk_name(k);
            crate::set_cfg(c.clone());
        }
    }
    let names: Vec<String> = bindings().iter().map(|(_, f)| f(&mut c.clone()).clone()).collect();
    ui.child_window("keys").build(|| {
    kit::section(ui, "Your keys");
    for (i, (label, f)) in bindings().iter().enumerate() {
        let key = f(&mut c).clone();
        let warn = if hotkeys::vk(&key) == 0 { "Not a key the mod knows: change it." } else if names.iter().enumerate().any(|(j, n)| j != i && n.eq_ignore_ascii_case(&key)) { "Also used by another action." } else { "" };
        kit::row(ui, &format!("k{i}"), label, "", |ui| {
            if st.binding == Some(i) { ui.text_colored(GOLD, "Press a key... (Esc cancels)"); return; }
            let _w = (!warn.is_empty()).then(|| ui.push_style_color(super::imgui::StyleColor::Text, WARN));
            if ui.button_with_size(format!("{key}##b"), [kit::ctrl_w(ui), 0.0]) && st.binding.is_none() {
                st.binding = Some(i);
                hotkeys::CAPTURED.store(0, Ordering::Relaxed);
                hotkeys::CAPTURING.store(true, Ordering::Relaxed);
            }
            if !warn.is_empty() && ui.is_item_hovered() { ui.tooltip_text(warn); }
        });
    }
    kit::section(ui, "Fixed keys");
    kit::row(ui, "fz", "Zoom the minimap", "", |ui| ui.text_colored(GOLD, "=  /  -"));
    kit::row(ui, "fr", "Resize the minimap", "", |ui| ui.text_colored(GOLD, "Shift + =  /  -"));
    kit::row(ui, "fs", "Search this window", "", |ui| ui.text_colored(GOLD, "Ctrl + F"));
    kit::row(ui, "fe", "Close this window", "", |ui| ui.text_colored(GOLD, "Esc"));
    ui.dummy([0.0, 6.0]);

    if ui.button("Reset key bindings") {
        let d = Config::default();
        (c.manager_key, c.journal_key, c.map_key, c.minimap_key, c.overlay_toggle_key, c.pause_key, c.autorun_key, c.storage_key) =
            (d.manager_key, d.journal_key, d.map_key, d.minimap_key, d.overlay_toggle_key, d.pause_key, d.autorun_key, d.storage_key);
        crate::set_cfg(c);
    }
    });
}
