//! Mod manager tabs: every mod's settings (applied live and saved to erqol.toml) and key bindings.
use std::sync::atomic::Ordering;

use hudhook::imgui::Ui;

use super::{UiState, DIM, GOLD};
use crate::{config::Config, hotkeys};

const WARN: [f32; 4] = [0.95, 0.55, 0.35, 1.0];

pub(super) fn mods_tab(ui: &Ui, st: &mut UiState) {
    let old = crate::cfg();
    let mut c = old.clone();
    let sw = 260.0 * super::em(ui);
    ui.child_window("mods").build(|| {

        section(ui, "Reading");
        ui.checkbox("Hide extra details", &mut c.hide_extra);
        note(ui, "Leaves out what you rarely need: item lore, sell prices and storage limits. Effects, stats and warnings always show.");
        let font_pick = |ui: &Ui, label: &str, id: &str, v: &mut String| {
            ui.align_text_to_frame_padding();
            ui.text(label);
            ui.same_line_with_pos(120.0 * super::em(ui));
            ui.set_next_item_width(240.0 * super::em(ui));
            if let Some(_c) = ui.begin_combo(id, v.as_str()) {
                for f in crate::overlay::FACES {
                    let lbl = if f == crate::overlay::FACES[0] { format!("{f} (default)") } else if f == "Garamond" { "Garamond (game style)".into() } else { f.to_string() };
                    if ui.selectable_config(lbl).selected(v == f).build() { *v = f.to_string(); }
                }
            }
        };
        font_pick(ui, "Menu font", "##uifont", &mut c.ui_font);
        font_pick(ui, "HUD font", "##hudfont", &mut c.hud_font);
        note(ui, "HUD: quest tracker, minimap, compass and enemy bars.");
        ui.align_text_to_frame_padding();
        ui.text("Text size");
        ui.same_line_with_pos(120.0 * super::em(ui));
        let cur = super::FONT_SIZES.iter().position(|&f| f >= c.ui_font_size).unwrap_or(3);
        let labels: Vec<String> = super::FONT_SIZES.iter().map(|f| format!("{f:.0}")).collect();
        let lr: Vec<&str> = labels.iter().map(|s| s.as_str()).collect();
        if let Some(k) = super::seg(ui, "fontsize", &lr, cur) { c.ui_font_size = super::FONT_SIZES[k]; }
        note(ui, "Size of the text in this window (17 = default). The layout follows it.");

        section(ui, "Death & falling");
        ui.checkbox("No rune loss on death", &mut c.no_rune_loss);
        if !c.no_rune_loss {
            ui.checkbox("Warn when many runes are at risk (under the minimap)", &mut c.rune_reminder);
            note(ui, "Shows when you carry enough for two level-ups or more.");
        }
        ui.checkbox("No fall damage", &mut c.no_fall_damage);
        if c.no_fall_damage {
            ui.indent();
            ui.set_next_item_width(sw);
            ui.slider_config("Deadly drop (bottomless pits)", 40.0, 400.0).display_format("%.0f m").build(&mut c.fall_pit_depth);
            ui.unindent();
        }
        ui.checkbox("Fast respawn after death", &mut c.fast_respawn);

        section(ui, "Display");
        ui.checkbox("Ultrawide (no black bars)", &mut c.ultrawide);
        note(ui, "If the picture doesn't change, switch resolution once or restart.");
        let mut fps = c.fps_limit as i32;
        ui.set_next_item_width(sw);
        if ui.slider("FPS limit (60 = game default)", 30, 240, &mut fps) { c.fps_limit = fps as u32; }
        note(ui, "Turn VSync off in the game's settings for limits above your monitor's refresh rate.");
        ui.checkbox("Full refresh rate in exclusive fullscreen", &mut c.unlock_fullscreen_refresh);
        note(ui, "Takes effect next time the game sets the display mode (restart).");
        ui.checkbox("Skip intro logos", &mut c.skip_intro_logos);
        note(ui, "Takes effect next launch.");
        ui.checkbox("Auto-continue to your last save", &mut c.auto_continue);
        note(ui, "Skips the title screen and its pop-ups, from the next launch. Press any key during startup to stop it."); 
        let mut keep = c.save_backups as i32;
        ui.set_next_item_width(sw);
        if ui.slider("Save backups to keep (0 = off)", 0, 50, &mut keep) { c.save_backups = keep as u32; }
        note(ui, "A copy of your save is made each launch, in the erqol\\save_backups folder.");

        section(ui, "Camera");
        ui.checkbox("No camera auto-rotate while moving", &mut c.disable_camera_auto_rotate);
        ui.checkbox("Lock-on with no target doesn't reset the camera", &mut c.disable_camera_reset);
        ui.set_next_item_width(sw);
        ui.slider_config("Field of view", 0.8, 1.5).display_format("x%.2f").build(&mut c.fov_scale);
        note(ui, "1.00 = the game's own. Applies live.");

        section(ui, "Items");
        let mut m = c.stack_multiplier as i32;
        ui.set_next_item_width(sw);
        if ui.slider("Stack size multiplier (1 = off)", 1, 10, &mut m) { c.stack_multiplier = m as u32; }
        note(ui, "Carry more of each consumable (up to 999). Flasks are not affected. Turning it back down keeps what you hold.");

        section(ui, "Low HP warning");
        ui.checkbox("Pulse the screen edges red when HP is low", &mut c.low_hp_warning);
        if c.low_hp_warning {
            ui.set_next_item_width(sw);
            let mut pct = c.low_hp_at * 100.0;
            if ui.slider_config("Warn below", 10.0, 60.0).display_format("%.0f%% HP").build(&mut pct) { c.low_hp_at = pct / 100.0; }
        }

        section(ui, "Enemy bars & damage numbers");
        ui.checkbox("Status / stance bars on enemies and bosses", &mut c.status_overlay);
        if c.status_overlay {
            ui.indent();
            ui.checkbox("Stance (posture) bar", &mut c.show_posture);
            ui.checkbox("Damage numbers", &mut c.damage_numbers);
            ui.set_next_item_width(sw);
            ui.slider_config("Enemy bar range", 10.0, 100.0).display_format("%.0f m").build(&mut c.overlay_range);
            ui.set_next_item_width(sw);
            ui.slider_config("Boss panel height", 0.3, 0.95).display_format("%.2f").build(&mut c.boss_panel_y);
            ui.unindent();
        }

        section(ui, "Quests & map");
        ui.checkbox("Quest tracker", &mut c.quest_tracker);
        if c.quest_tracker {
            ui.indent();
            ui.checkbox("Hide it in boss arenas", &mut c.tracker_hide_boss);
            ui.unindent();
        }
        ui.checkbox("Follow new quests automatically, drop finished ones", &mut c.auto_follow);
        ui.checkbox("Navigation compass", &mut c.nav_compass);
        note(ui, "Top of the screen: which way to turn, how far, and how much to climb.");
        ui.checkbox("Minimap", &mut c.minimap);
        if c.minimap {
            ui.indent();
            super::minimap_sliders(ui, st, &c);
            ui.checkbox("Runes to next level (under the minimap)", &mut c.show_level_cost);
            ui.unindent();
        }

        section(ui, "");
        if ui.button("Reset to defaults") {
            let keep = (c.manager_key.clone(), c.journal_key.clone(), c.map_key.clone(), c.minimap_key.clone(), c.overlay_toggle_key.clone(), c.pause_key.clone(), c.autorun_key.clone(), c.storage_key.clone());
            c = Config::default();
            (c.manager_key, c.journal_key, c.map_key, c.minimap_key, c.overlay_toggle_key, c.pause_key, c.autorun_key, c.storage_key) = keep;
        }
        note(ui, "Changes apply immediately and are saved to erqol.toml. Key bindings are kept.");
    });
    if c != old { crate::set_cfg(c); }
}

fn section(ui: &Ui, title: &str) {
    ui.dummy([0.0, 10.0 * super::em(ui)]);
    if !title.is_empty() { super::heading(ui, title); }
}

/// Details for the setting just drawn, behind a "?" on the same line.
fn note(ui: &Ui, t: &str) { super::help(ui, t); }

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
    for (i, (label, f)) in bindings().iter().enumerate() {
        let _id = ui.push_id_usize(i);
        let key = f(&mut c).clone();
        ui.text(label);
        ui.same_line_with_pos(380.0 * super::em(ui));
        if st.binding == Some(i) {
            ui.text_colored(GOLD, "Press a key...");
        } else {
            ui.text_colored(GOLD, &key);
            ui.same_line_with_pos(480.0 * super::em(ui));
            if ui.small_button("Change") && st.binding.is_none() {
                st.binding = Some(i);
                hotkeys::CAPTURED.store(0, Ordering::Relaxed);
                hotkeys::CAPTURING.store(true, Ordering::Relaxed);
            }
            if hotkeys::vk(&key) == 0 {
                ui.same_line();
                ui.text_colored(WARN, "(not a key I know - change it)");
            } else if names.iter().enumerate().any(|(j, n)| j != i && n.eq_ignore_ascii_case(&key)) {
                ui.same_line();
                ui.text_colored(WARN, "(also used by another action)");
            }
        }
    }
    ui.dummy([0.0, 10.0]);
    super::heading(ui, "Fixed keys");
    ui.text_colored(DIM, "= / -   zoom the minimap        Shift + = / -   resize it");
    ui.dummy([0.0, 6.0]);
    if ui.button("Reset key bindings") {
        let d = Config::default();
        (c.manager_key, c.journal_key, c.map_key, c.minimap_key, c.overlay_toggle_key, c.pause_key, c.autorun_key, c.storage_key) =
            (d.manager_key, d.journal_key, d.map_key, d.minimap_key, d.overlay_toggle_key, d.pause_key, d.autorun_key, d.storage_key);
        crate::set_cfg(c);
    }
}
