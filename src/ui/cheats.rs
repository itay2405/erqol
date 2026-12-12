//! Cheats page: Player (flags, runes, world), Item Gib (any item), Giga Gib (everything of a kind).
use std::cell::RefCell;

use super::imgui::{TableFlags, Ui};
use super::{UiData, DIM, GOLD};
use crate::cheats::{self, Group, GROUPS, INFUSIONS};

const WARN: [f32; 4] = [0.95, 0.62, 0.38, 1.0];

#[derive(Default)]
struct S { query: String, group: Option<usize>, sel: Option<u32>, qty: i32, level: i32, infusion: usize, max_level: bool, dlc: bool, confirm: Option<usize>, runes: i32 }

thread_local! { static ST: RefCell<S> = RefCell::new(S { qty: 1, dlc: true, runes: 50_000, ..Default::default() }); }

pub(super) fn player(ui: &Ui, d: &UiData) {
    let old = crate::cfg();
    let mut c = old.clone();
    let e = super::em(ui);
    status(ui);
    ui.child_window("cheats_player").build(|| {
        if !cheats::flags_available() { ui.text_colored(WARN, "The game's debug flags weren't found on this version: the toggles below do nothing."); }
        let col = |ui: &Ui, title: &str, rows: &mut [(&str, &mut bool, &str)]| {
            super::heading(ui, title);
            for (label, v, tip) in rows.iter_mut() {
                ui.checkbox(*label, *v);
                if !tip.is_empty() { super::help(ui, tip); }
            }
        };
        let w = ui.content_region_avail()[0];
        let half = (w - 24.0 * e) * 0.5;
        let y0 = ui.cursor_pos()[1];
        ui.group(|| {
            col(ui, "You", &mut [
                ("No death", &mut c.cheat_no_death, "Your HP never drops below 1."),
                ("One-hit kills", &mut c.cheat_one_hit, "Every hit you land kills."),
                ("Infinite stamina", &mut c.cheat_stamina, ""),
                ("Infinite FP", &mut c.cheat_fp, ""),
                ("Items aren't used up", &mut c.cheat_items, "Flasks and consumables keep their count."),
                ("Infinite arrows and bolts", &mut c.cheat_arrows, ""),
            ]);
        });
        let y1 = ui.cursor_pos()[1];
        ui.set_cursor_pos([half + 24.0 * e, y0]);
        ui.group(|| {
            col(ui, "Enemies", &mut [
                ("Enemies don't notice you", &mut c.cheat_hidden, "You're invisible and silent to enemies."),
                ("Freeze enemies", &mut c.cheat_freeze, "Enemy AI stops: they stand still."),
            ]);
            ui.dummy([0.0, 10.0 * e]);
            col(ui, "World", &mut [
                ("Free shopping", &mut c.cheat_free_shops, "Merchants charge 0 runes. Undone when you turn it off."),
                ("No stat requirements", &mut c.cheat_no_reqs, "Wield any weapon and cast any spell. Undone when you turn it off."),
            ]);
        });
        ui.set_cursor_pos([ui.cursor_pos()[0].min(ui.window_content_region_min()[0]), ui.cursor_pos()[1].max(y1)]);
        ui.dummy([0.0, 14.0 * e]);
        super::heading(ui, "Runes");
        ui.same_line_with_spacing(0.0, 12.0 * e);
        ui.text_colored(DIM, format!("you have {}", super::group(d.runes)));
        ST.with(|s| {
            let s = &mut *s.borrow_mut();
            for n in [10_000, 100_000, 1_000_000] {
                if ui.button(format!("+{}", super::group(n as u32))) { cheats::add_runes(n); }
                ui.same_line();
            }
            ui.dummy([12.0 * e, 0.0]);
            ui.same_line();
            ui.set_next_item_width(120.0 * e);
            ui.input_scalar("##runes", &mut s.runes).build();
            s.runes = s.runes.clamp(0, 999_999_999);
            ui.same_line();
            if ui.button("Add") { cheats::add_runes(s.runes as i64); }
            ui.same_line();
            if ui.button("Remove") { cheats::add_runes(-(s.runes as i64)); }
        });
    });
    if c != old { crate::set_cfg(c); }
}

/// Last result, one quiet line at the top.
fn status(ui: &Ui) {
    let msg = cheats::LAST.lock().unwrap().as_ref().filter(|(_, t)| t.elapsed().as_secs() < 6).map(|(m, _)| m.clone());
    ui.text_colored(DIM, "Offline only. Items and runes go into your save.");
    if let Some(m) = msg { ui.same_line_with_spacing(0.0, 16.0 * super::em(ui)); ui.text_colored([0.6, 0.85, 0.55, 1.0], m); }
    ui.dummy([0.0, 4.0 * super::em(ui)]);
}

pub(super) fn item_gib(ui: &Ui) {
    let e = super::em(ui);
    status(ui);
    if !cheats::gib_available() { ui.text_colored(WARN, "The game's add-item function wasn't found on this version."); return; }
    let Some(cat) = cheats::catalog() else { super::empty(ui, "\u{e7b8}", "Load a character first"); return };
    ST.with(|s| {
        let s = &mut *s.borrow_mut();
        let avail = ui.content_region_avail();
        let lw = (avail[0] * 0.56).max(320.0 * e);
        ui.child_window("gib_list").size([lw, 0.0]).build(|| {
            ui.set_next_item_width(lw * 0.55);
            ui.input_text("##gibq", &mut s.query).hint("Search all items").build();
            ui.same_line();
            ui.set_next_item_width(-1.0);
            let gl = s.group.map_or("Everything", |g| GROUPS[g].1);
            if let Some(_c) = ui.begin_combo("##gibg", gl) {
                if ui.selectable_config("Everything").selected(s.group.is_none()).build() { s.group = None; }
                for (k, (_, n)) in GROUPS.iter().enumerate() {
                    if ui.selectable_config(*n).selected(s.group == Some(k)).build() { s.group = Some(k); }
                }
            }
            let q = s.query.trim().to_lowercase();
            let rows: Vec<&cheats::Entry> = cat.iter()
                .filter(|x| s.group.is_none_or(|g| GROUPS[g].0 == x.group))
                .filter(|x| q.is_empty() || x.name.to_lowercase().contains(&q)).collect();
            let flags = TableFlags::ROW_BG | TableFlags::SCROLL_Y | TableFlags::SIZING_STRETCH_PROP | TableFlags::PAD_OUTER_X;
            if let Some(_t) = ui.begin_table_with_flags("gib_t", 2, flags) {
                ui.table_setup_scroll_freeze(0, 1);
                super::head(ui, &[("Item", 0.66), ("Type", 0.34)]);
                let mut clip = super::imgui::ListClipper::new(rows.len() as i32).begin(ui);
                while clip.step() {
                    for i in clip.display_start()..clip.display_end() {
                        let x = rows[i as usize];
                        ui.table_next_row();
                        ui.table_next_column();
                        let _id = ui.push_id_usize(i as usize);
                        if ui.selectable_config(&x.name).selected(s.sel == Some(x.id)).span_all_columns(true).allow_double_click(true).build() {
                            if s.sel != Some(x.id) { s.level = 0; s.infusion = 0; s.qty = 1; }
                            s.sel = Some(x.id);
                            if ui.is_mouse_double_clicked(super::imgui::MouseButton::Left) { give(s, x); }
                        }
                        if x.dlc { super::dlc_tag(ui); }
                        ui.table_next_column();
                        ui.text_colored(DIM, x.kind);
                    }
                }
            }
            if rows.is_empty() { super::empty(ui, "\u{e721}", "No items match"); }
        });
        super::vdiv(ui, ui.content_region_avail()[1]);
        ui.child_window("gib_detail").build(|| {
            let Some(x) = s.sel.and_then(|id| cat.iter().find(|x| x.id == id)) else { super::empty(ui, "\u{e7b8}", "Pick an item, or double-click to add one"); return };
            { let _f = super::fonts()[1].map(|f| ui.push_font(f)); ui.text_colored(GOLD, &x.name); }
            if x.dlc { super::dlc_tag(ui); }
            ui.text_colored(DIM, x.kind);
            ui.dummy([0.0, 8.0 * e]);
            let lab = 110.0 * e;
            let row = |ui: &Ui, t: &str| { ui.align_text_to_frame_padding(); ui.text_colored(DIM, t); ui.same_line_with_pos(lab); ui.set_next_item_width(160.0 * e); };
            row(ui, "Quantity");
            ui.input_int("##qty", &mut s.qty).build();
            s.qty = s.qty.clamp(1, 999);
            if x.max_level > 0 {
                row(ui, "Upgrade");
                ui.slider_config("##lvl", 0, x.max_level as i32).display_format("+%d").build(&mut s.level);
            }
            if x.infusions.len() > 1 {
                row(ui, "Affinity");
                if let Some(_c) = ui.begin_combo("##inf", INFUSIONS[s.infusion]) {
                    for &k in &x.infusions {
                        if ui.selectable_config(INFUSIONS[k as usize]).selected(s.infusion == k as usize).build() { s.infusion = k as usize; }
                    }
                }
            }
            if x.group == Group::Key { ui.text_colored(WARN, "Key item: getting it early can skip or break a quest."); }
            ui.dummy([0.0, 8.0 * e]);
            if ui.button_with_size("Add to inventory", [180.0 * e, 0.0]) { give(s, x); }
        });
    });
}

fn give(s: &S, x: &cheats::Entry) {
    let id = x.id + if x.max_level > 0 { s.level.clamp(0, x.max_level as i32) as u32 } else { 0 } + 100 * s.infusion as u32 * (x.infusions.len() > 1) as u32;
    cheats::give(id, s.qty as u32, -1);
}

pub(super) fn giga_gib(ui: &Ui) {
    let e = super::em(ui);
    status(ui);
    if !cheats::gib_available() { ui.text_colored(WARN, "The game's add-item function wasn't found on this version."); return; }
    let Some(cat) = cheats::catalog() else { super::empty(ui, "\u{e7b8}", "Load a character first"); return };
    ST.with(|s| {
        let s = &mut *s.borrow_mut();
        ui.checkbox("Include Shadow of the Erdtree items", &mut s.dlc);
        ui.same_line_with_spacing(0.0, 24.0 * e);
        ui.checkbox("Weapons fully upgraded", &mut s.max_level);
        ui.dummy([0.0, 6.0 * e]);
        let flags = TableFlags::ROW_BG | TableFlags::SIZING_STRETCH_PROP | TableFlags::PAD_OUTER_X;
        if let Some(_t) = ui.begin_table_with_flags("giga", 3, flags) {
            super::head(ui, &[("Everything of a kind", 0.5), ("Items", 0.2), ("", 170.0)]);
            for (k, (g, name)) in GROUPS.iter().enumerate() {
                let items: Vec<&cheats::Entry> = cat.iter().filter(|x| x.group == *g && (s.dlc || !x.dlc)).collect();
                ui.table_next_row();
                ui.table_next_column();
                ui.align_text_to_frame_padding();
                ui.text(*name);
                if *g == Group::Key { super::help(ui, "Key items, remembrances and notes. Getting them early can skip or break quests."); }
                ui.table_next_column();
                ui.align_text_to_frame_padding();
                ui.text_colored(DIM, items.len().to_string());
                ui.table_next_column();
                let _id = ui.push_id_usize(k);
                let sure = s.confirm == Some(k);
                let label = if sure { "Click again to add" } else { "Add all" };
                let _c = sure.then(|| ui.push_style_color(super::imgui::StyleColor::Text, WARN));
                if ui.button_with_size(label, [160.0 * e, 0.0]) {
                    if *g == Group::Key && !sure { s.confirm = Some(k); }
                    else {
                        s.confirm = None;
                        let stack = matches!(g, Group::Consumables | Group::Materials | Group::Upgrades);
                        cheats::give_many(items.iter().map(|x| (x.id + if s.max_level && x.group == Group::Weapons { x.max_level as u32 } else { 0 }, if stack { 99 } else { 1 })));
                    }
                }
            }
        }
        let n = cheats::pending();
        if n > 0 { ui.dummy([0.0, 6.0 * e]); ui.text_colored(GOLD, format!("Adding... {n} left")); }
    });
}
