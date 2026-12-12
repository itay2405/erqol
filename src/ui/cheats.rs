//! Cheats pages: Player (debug switches), Runes and shops, Item Gib (any item), and Giga Gib (everything of a kind) for the base game and for Shadow of the Erdtree.
use std::cell::RefCell;

use super::imgui::{TableFlags, Ui};
use super::{kit, UiData, DIM, GOLD};
use crate::cheats::{self, Group, GROUPS, INFUSIONS};

const WARN: [f32; 4] = [0.95, 0.62, 0.38, 1.0];

#[derive(Default)]
struct S { query: String, group: Option<usize>, sel: Option<u32>, qty: i32, level: i32, infusion: usize, max_level: bool, confirm: Option<usize>, runes: i32, expansion: u8, bless: Option<((u8, u8), (i32, i32))> }

thread_local! { static ST: RefCell<S> = RefCell::new(S { qty: 1, runes: 50_000, ..Default::default() }); }

pub(super) fn player(ui: &Ui) {
    let old = crate::cfg();
    let mut c = old.clone();
    status(ui);
    ui.child_window("cheats_player").build(|| {
        if !cheats::flags_available() { ui.text_colored(WARN, "The game's debug switches weren't found on this game version: these toggles do nothing."); }
        kit::section(ui, "Survival");
        kit::toggle(ui, "No death", "Your HP never drops below 1.", &mut c.cheat_no_death);
        kit::toggle(ui, "Infinite stamina", "Sprint, roll and swing without running dry.", &mut c.cheat_stamina);
        kit::toggle(ui, "Infinite FP", "Spells and weapon skills cost no FP.", &mut c.cheat_fp);
        kit::toggle(ui, "Items aren't used up", "Flasks and consumables keep their count.", &mut c.cheat_items);
        kit::toggle(ui, "Infinite arrows and bolts", "Your quiver never runs out.", &mut c.cheat_arrows);
        kit::section(ui, "Combat");
        kit::toggle(ui, "One-hit kills", "Every hit you land kills, bosses included.", &mut c.cheat_one_hit);
        kit::section(ui, "Enemies");
        kit::toggle(ui, "Enemies don't notice you", "You're invisible and silent to them.", &mut c.cheat_hidden);
        kit::toggle(ui, "Freeze enemies", "Their AI stops: they stand still.", &mut c.cheat_freeze);
    });
    if c != old { crate::set_cfg(c); }
}

/// Runes, shops and requirements: cheats that change your character's economy.
pub(super) fn world(ui: &Ui, d: &UiData) {
    let old = crate::cfg();
    let mut c = old.clone();
    let e = super::em(ui);
    status(ui);
    ui.child_window("cheats_world").build(|| {
        kit::section(ui, "Runes");
        kit::row(ui, "have", "Runes held", "", |ui| { let _f = super::fonts()[1].map(|f| ui.push_font(f)); ui.text_colored(GOLD, super::group(d.runes)); });
        kit::row(ui, "quick", "Quick add", "", |ui| {
            let bw = (kit::ctrl_w(ui) - 2.0 * 6.0 * e) / 3.0;
            for (i, (n, l)) in [(10_000, "+10k"), (100_000, "+100k"), (1_000_000, "+1M")].into_iter().enumerate() {
                if i > 0 { ui.same_line_with_spacing(0.0, 6.0 * e); }
                if ui.button_with_size(l, [bw, 0.0]) { cheats::add_runes(n); }
            }
        });
        ST.with(|s| {
            let s = &mut *s.borrow_mut();
            kit::row(ui, "amount", "Exact amount", "Add or take away any number.", |ui| {
                let bw = 64.0 * e;
                ui.set_next_item_width(kit::ctrl_w(ui) - 2.0 * (bw + 6.0 * e));
                ui.input_scalar("##runes", &mut s.runes).build();
                s.runes = s.runes.clamp(0, 999_999_999);
                ui.same_line_with_spacing(0.0, 6.0 * e);
                if ui.button_with_size("Add", [bw, 0.0]) { cheats::add_runes(s.runes as i64); }
                ui.same_line_with_spacing(0.0, 6.0 * e);
                if ui.button_with_size("Take", [bw, 0.0]) { cheats::add_runes(-(s.runes as i64)); }
            });
        });
        kit::section(ui, "Shops and requirements");
        kit::toggle(ui, "Free shopping", "Merchants charge nothing. Prices return when you switch it off.", &mut c.cheat_free_shops);
        kit::toggle(ui, "No stat requirements", "Wield any weapon and cast any spell. Undone when you switch it off.", &mut c.cheat_no_reqs);
    });
    if c != old { crate::set_cfg(c); }
}

/// Last result, one quiet line at the top.
fn status(ui: &Ui) {
    let msg = cheats::LAST.lock().unwrap().as_ref().filter(|(_, t)| t.elapsed().as_secs() < 6).map(|(m, _)| m.clone());
    // A banner, so it can't be missed: these change your save.
    let e = super::em(ui);
    let p = ui.cursor_screen_pos();
    let w = ui.content_region_avail()[0];
    let h = ui.frame_height() + 8.0 * e;
    ui.get_window_draw_list().add_rect(p, [p[0] + w, p[1] + h], super::imgui::ImColor32::from_rgba(230, 150, 90, 22)).filled(true).rounding(8.0 * e).build();
    ui.set_cursor_screen_pos([p[0] + 12.0 * e, p[1] + (h - ui.text_line_height()) * 0.5]);
    match msg {
        Some(m) => ui.text_colored([0.6, 0.85, 0.55, 1.0], format!("\u{e73e}  {m}")),
        None => ui.text_colored(WARN, "\u{e7ba}  For offline play. Items and runes are saved with your character."),
    }
    ui.set_cursor_screen_pos([p[0], p[1] + h + 4.0 * e]);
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
            if let Some(k) = super::seg(ui, "gibexp", &["All", "Base game", "Shadow of the Erdtree"], s.expansion as usize) { s.expansion = k as u8; }
            let q = s.query.trim().to_lowercase();
            let rows: Vec<&cheats::Entry> = cat.iter()
                .filter(|x| s.group.is_none_or(|g| GROUPS[g].0 == x.group))
                .filter(|x| match s.expansion { 1 => !x.dlc, 2 => x.dlc, _ => true })
                .filter(|x| q.is_empty() || x.name.to_lowercase().contains(&q)).collect();
            // Tutorial notes and paintings ("Info") go last, so real gear leads the list.
            let mut rows = rows; rows.sort_by_key(|x| x.kind == "Info");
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
    let id = x.id + s.level.clamp(0, x.max_level as i32) as u32 + 100 * s.infusion as u32 * (x.infusions.len() > 1) as u32;
    cheats::give(id, s.qty as u32, -1);
}

/// Everything of a kind at once, from one expansion: the base game, or Shadow of the Erdtree.
pub(super) fn giga_gib(ui: &Ui, dlc: bool) {
    let e = super::em(ui);
    status(ui);
    ui.child_window(if dlc { "giga_dlc" } else { "giga_base" }).build(|| {
    if dlc {
        kit::section(ui, "Blessings");
        match cheats::blessings() {
            None => ui.text_colored(DIM, "Load a character first."),
            Some(cur) => ST.with(|s| {
                let s = &mut *s.borrow_mut();
                // Re-read when the game's value moves (a fragment picked up, another character loaded).
                if s.bless.map(|x| x.0) != Some(cur) { s.bless = Some((cur, (cur.0 as i32, cur.1 as i32))); }
                let b = &mut s.bless.as_mut().unwrap().1;
                kit::slider_i(ui, "Scadutree Blessing", "Your damage and damage negation in the Land of Shadow. 20 is the most.", &mut b.0, 0, 20, "%d");
                kit::slider_i(ui, "Revered Spirit Ash Blessing", "The same for spirit ashes and Torrent. 10 is the most.", &mut b.1, 0, 10, "%d");
                let changed = (b.0 as u8, b.1 as u8) != cur;
                kit::row(ui, "apply", "", "", |ui| {
                    let _d = (!changed).then(|| ui.begin_disabled(true));
                    if kit::primary(ui, if changed { "Apply blessings" } else { "Up to date" }, kit::ctrl_w(ui)) { cheats::set_blessings(b.0 as u8, b.1 as u8); }
                });
            }),
        }
    }
    kit::section(ui, if dlc { "Shadow of the Erdtree items" } else { "Base game items" });
    if !cheats::gib_available() { ui.text_colored(WARN, "The game's add-item function wasn't found on this game version."); return; }
    let Some(cat) = cheats::catalog() else { ui.text_colored(DIM, "Load a character first."); return };
    ST.with(|s| {
        let s = &mut *s.borrow_mut();
        kit::toggle(ui, "Fully upgraded", "Weapons, shields and spirit ashes come at their highest level.", &mut s.max_level);
        ui.dummy([0.0, 4.0 * e]);
        for (k, (g, name)) in GROUPS.iter().enumerate() {
            let items: Vec<&cheats::Entry> = cat.iter().filter(|x| x.group == *g && x.dlc == dlc).collect();
            if items.is_empty() { continue; }
            let stack = matches!(g, Group::Consumables | Group::Materials | Group::Upgrades);
            let desc = match g {
                Group::Key => format!("{} items. Key items, remembrances and notes: getting them early can skip or break quests.", items.len()),
                _ if stack => format!("{} items, 99 of each", items.len()),
                _ => format!("{} items", items.len()),
            };
            let sure = s.confirm == Some(k);
            let clicked = kit::row(ui, name, name, &desc, |ui| {
                let _c = sure.then(|| ui.push_style_color(super::imgui::StyleColor::Text, WARN));
                ui.button_with_size(if sure { "Click again to add" } else { "Add all" }, [kit::ctrl_w(ui), 0.0])
            });
            if clicked {
                if *g == Group::Key && !sure { s.confirm = Some(k); }
                else {
                    s.confirm = None;
                    cheats::give_many(items.iter().map(|x| (x.id + if s.max_level { x.max_level as u32 } else { 0 }, if stack { 99 } else { 1 })));
                }
            }
        }
        let n = cheats::pending();
        if n > 0 { ui.text_colored(GOLD, format!("Adding... {n} left")); }
    });
    });
}
