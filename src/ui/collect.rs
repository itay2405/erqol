//! Collectibles: the pickups people look up most (Golden Seeds, Sacred Tears, Stonesword Keys...),
//! how many you've found of each and a waypoint to the nearest one still out there.
use super::imgui::Ui;

use super::{dist_label, hud, UiState, Waypoint, DIM, GOLD};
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
    ui.text_disabled("Pickups you'll want every one of. Found counts come from your save; the button sets a waypoint to the nearest one you haven't picked up (in the world you're in).");
    ui.dummy([0.0, 6.0]);
    let me = d.player;
    ui.child_window("collect").build(|| {
        let dl2 = ui.get_window_draw_list();
        for (name, what) in LIST {
            let spots: Vec<&Place> = d.places.iter().filter(|p| p.kind == Kind::Item && &*p.name == *name).collect();
            if spots.is_empty() { continue; }
            let found = spots.iter().filter(|p| p.done).count();
            let left: Vec<&&Place> = spots.iter().filter(|p| !p.done && p.pos.is_some()).collect();
            let near = me.and_then(|m| left.iter().filter_map(|p| p.pos.filter(|q| q.world == m.world).map(|q| (q.dist2d(&m), q))).min_by(|a, b| a.0.total_cmp(&b.0)));
            let _id = ui.push_id(*name);
            let p0 = ui.cursor_screen_pos();
            let all = found == spots.len();
            ui.text_colored(if all { [0.6, 0.85, 0.55, 1.0] } else { GOLD }, format!("{} {name}", if all { "\u{2713}" } else { "\u{25c7}" }));
            ui.same_line_with_pos(340.0);
            ui.text(format!("{found} / {}", spots.len()));
            // Progress bar.
            let (x0, bw) = (p0[0] + 420.0, 160.0);
            let y = p0[1] + ui.text_line_height() * 0.5 - 2.0;
            dl2.add_rect([x0, y], [x0 + bw, y + 4.0], hud::c([60, 56, 48], 1.0)).filled(true).build();
            dl2.add_rect([x0, y], [x0 + bw * found as f32 / spots.len() as f32, y + 4.0], hud::c(if all { [140, 196, 120] } else { hud::GOLD }, 0.9)).filled(true).build();
            ui.same_line_with_pos(600.0);
            match near {
                Some((dist, pos)) => {
                    if ui.small_button(format!("Nearest: {}", dist_label(dist))) { st.waypoint = Some(Waypoint { label: name.to_string(), pos }); }
                }
                None if !left.is_empty() => {
                    let dlc = left.iter().any(|p| p.pos.is_some_and(|q| q.world == 61));
                    ui.text_disabled(if dlc { "In the DLC" } else { "In the base game" });
                }
                None => ui.text_disabled("all found"),
            }
            ui.same_line_with_pos(760.0);
            // One line, with the full text on hover when it doesn't fit.
            let room = ui.content_region_avail()[0] - 8.0;
            let lines = hud::wrap_px(ui, what, room);
            ui.text_colored(DIM, if lines.len() > 1 { format!("{}...", lines[0]) } else { what.to_string() });
            if lines.len() > 1 && ui.is_item_hovered() { ui.tooltip_text(*what); }
            ui.dummy([0.0, 4.0]);
        }
    });
}
