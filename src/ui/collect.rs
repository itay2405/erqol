//! Collectibles: the pickups people look up most (Golden Seeds, Sacred Tears, Stonesword Keys...),
//! how many you've found of each and a waypoint to the nearest one still out there.
use super::imgui::{self, Ui};

use super::{dist_label, hud, UiState, Waypoint, DIM};
use crate::world::{Kind, Place, UiData};

/// (item, what it's for)
const LIST: &[(&str, &str)] = &[
    ("Golden Seed", "One more flask charge at a grace (Flask of Crimson / Cerulean Tears)."),
    ("Sacred Tear", "Flasks heal more: +1 flask level each."),
    ("Memory Stone", "One more spell slot."),
    ("Larval Tear", "Rebirth: re-spec your attributes (Rennala, Raya Lucaria)."),
    ("Stonesword Key", "Opens imp statue seals (fog walls with a statue)."),
    ("Imbued Sword Key", "Activates the Four Belfries' waygates (Liurnia)."),
    ("Ancient Dragon Smithing Stone", "Takes a regular weapon to +25."),
    ("Somber Ancient Dragon Smithing Stone", "Takes a somber weapon to +10."),
    ("Rune Arc", "Activates your Great Rune once."),
    ("Cracked Pot", "One more throwing pot you can craft at a time."),
    ("Ritual Pot", "One more ritual pot slot."),
    ("Hefty Cracked Pot", "One more hefty pot slot (DLC)."),
    ("Perfume Bottle", "One more perfume slot."),
    ("Great Ghost Glovewort", "Upgrades renowned spirit ashes to +10."),
    ("Great Grave Glovewort", "Upgrades spirit ashes to +10."),
    ("Deathroot", "Gurranq trades Deathroot for rewards (Bestial Sanctum)."),
    ("Seedbed Curse", "Dung Eater's quest needs five."),
    ("Scadutree Fragment", "Shadow of the Erdtree: stronger attack and defence in the DLC."),
    ("Revered Spirit Ash", "Shadow of the Erdtree: spirit ashes get stronger in the DLC."),
];

pub fn tab(ui: &Ui, st: &mut UiState, d: &UiData) {
    let me = d.player;
    let flags = imgui::TableFlags::ROW_BG | imgui::TableFlags::SCROLL_Y | imgui::TableFlags::SIZING_STRETCH_PROP | imgui::TableFlags::PAD_OUTER_X;
    let Some(_t) = ui.begin_table_with_flags("collect", 4, flags) else { return };
    ui.table_setup_scroll_freeze(0, 1);
    for (c, wt) in [("Item", 0.40), ("Found", 0.12), ("", 0.26), ("Nearest", 0.22)] {
        ui.table_setup_column_with(imgui::TableColumnSetup { init_width_or_weight: wt, ..imgui::TableColumnSetup::new(c) });
    }
    ui.table_headers_row();
    for (name, what) in LIST {
        let spots: Vec<&Place> = d.places.iter().filter(|p| p.kind == Kind::Item && &*p.name == *name).collect();
        if spots.is_empty() { continue; }
        let found = spots.iter().filter(|p| p.done).count();
        let left: Vec<&&Place> = spots.iter().filter(|p| !p.done && p.pos.is_some()).collect();
        let near = me.and_then(|m| left.iter().filter_map(|p| p.pos.filter(|q| q.world == m.world).map(|q| (q.dist2d(&m), q))).min_by(|a, b| a.0.total_cmp(&b.0)));
        let _id = ui.push_id(*name);
        let all = found == spots.len();
        ui.table_next_row();
        ui.table_next_column();
        ui.text_colored(if all { super::DONE } else { super::TEXT }, format!("{name}{}", if all { "  \u{2713}" } else { "" }));
        if ui.is_item_hovered() { super::tip(ui, what); }
        ui.table_next_column();
        ui.text_colored(DIM, format!("{found} / {}", spots.len()));
        ui.table_next_column();
        let p0 = ui.cursor_screen_pos();
        let bw = ui.content_region_avail()[0] - 8.0;
        let y = p0[1] + ui.text_line_height() * 0.5 - 2.0;
        let dl = ui.get_window_draw_list();
        dl.add_rect([p0[0], y], [p0[0] + bw, y + 4.0], hud::c([255, 255, 255], 0.08)).filled(true).rounding(2.0).build();
        if found > 0 { dl.add_rect([p0[0], y], [p0[0] + bw * found as f32 / spots.len() as f32, y + 4.0], hud::c(if all { [140, 196, 120] } else { hud::GOLD }, 0.9)).filled(true).rounding(2.0).build(); }
        ui.dummy([bw, ui.text_line_height()]);
        ui.table_next_column();
        match near {
            Some((dist, pos)) => {
                if ui.small_button(format!("Go  {}", dist_label(dist))) { st.waypoint = Some(Waypoint { label: name.to_string(), pos }); }
            }
            None if !left.is_empty() => {
                let dlc = left.iter().any(|p| p.pos.is_some_and(|q| q.world == 61));
                ui.text_disabled(if dlc { "In the DLC" } else { "In the base game" });
            }
            None => ui.text_disabled("All found"),
        }
    }
}
