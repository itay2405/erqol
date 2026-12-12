//! Magic Storage: everything you carry and everything in the storage chest in one place, with
//! search, category and location filters, sorting and full details read from the game's params.
//! Copies of the same item are one row unless they differ (upgrade level, infusion, Ash of War).
use super::imgui::{TableFlags, Ui};

use super::{heading, hud, matches, seg, UiState, DIM, GOLD};
use crate::{equip::{self, Slot}, items::{self, Cat}, world::{InvItem, UiData}};
use super::imgui;

#[derive(Default)]
pub struct StorageState {
    /// 0 everywhere, 1 carried, 2 storage chest.
    place: u8,
    cat: Option<Cat>,
    sort: u8,
    equipped_only: bool,
    /// Selected row: raw id and Ash of War.
    sel: Option<(u32, Option<std::sync::Arc<str>>)>,
    /// 0 items, 1 equipment, 2 loadouts, 3 armor optimizer.
    view: u8,
    pub gear: super::gear::GearState,
}

const SORTS: [&str; 7] = ["Name", "Newest first", "Category", "Weight (heaviest)", "Attack (with your stats)", "Absorption", "Quantity"];

pub fn rgba(c: [u8; 3]) -> [f32; 4] { [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0, 1.0] }

fn ar_total(it: &InvItem, stats: [u32; 5]) -> f32 {
    it.info.as_ref().and_then(|i| i.weapon.as_ref()).map_or(0.0, |w| items::attack(w, w.level, stats, false).iter().sum())
}
fn absorb_avg(it: &InvItem) -> f32 {
    it.info.as_ref().and_then(|i| i.armor.as_ref()).map_or(0.0, |a| a.absorb.iter().sum::<f32>() / 8.0)
}
fn cat_of(it: &InvItem) -> Option<Cat> { it.info.as_ref().map(|i| i.cat) }

/// Equip load from what's equipped (weapons, armor, talismans, ammo).
pub fn equip_load(d: &UiData) -> f32 {
    d.items.iter().filter(|i| i.equipped.is_some_and(|s| !s.starts_with("Quick") && !s.starts_with("Pouch")))
        .filter_map(|i| i.info.as_ref()).filter(|i| i.cat != Cat::Ammo).map(|i| i.weight).sum::<f32>() + 0.0 // +0: an empty f32 sum is -0.0
}
fn roll(load: f32, max: f32) -> (&'static str, [u8; 3]) {
    let r = if max > 0.0 { load / max } else { 0.0 };
    if r <= 0.3 { ("Light roll", [130, 186, 116]) } else if r <= 0.7 { ("Medium roll", hud::GOLD) } else if r <= 1.0 { ("Heavy roll", hud::EMBER) } else { ("Overloaded", [230, 90, 70]) }
}

/// One row of the list: every copy of an item that looks the same (same id, so same upgrade and
/// infusion, and the same Ash of War).
pub struct Group<'a> { pub rep: &'a InvItem, pub copies: Vec<&'a InvItem>, pub carried: u32, pub chest: u32 }

fn key(i: &InvItem) -> (u32, Option<std::sync::Arc<str>>) { (i.raw, i.ash.clone()) }

/// Combine copies; the representative is the equipped copy, else a carried one, else the chest's.
pub fn groups<'a>(items: &[&'a InvItem]) -> Vec<Group<'a>> {
    let mut out: Vec<Group> = vec![];
    let mut at: std::collections::HashMap<(u32, Option<std::sync::Arc<str>>), usize> = Default::default();
    for &it in items {
        let k = key(it);
        let g = match at.get(&k) {
            Some(&n) => &mut out[n],
            None => { at.insert(k, out.len()); out.push(Group { rep: it, copies: vec![], carried: 0, chest: 0 }); out.last_mut().unwrap() }
        };
        g.copies.push(it);
        if it.storage { g.chest += it.qty } else { g.carried += it.qty }
        let rank = |x: &InvItem| (x.equipped.is_some(), !x.storage);
        if rank(it) > rank(g.rep) { g.rep = it; }
    }
    out
}

pub fn tab(ui: &Ui, st: &mut UiState, d: &UiData) {
    if let Some(k) = seg(ui, "msview", &["Items", "Equipment", "Loadouts", "Armor optimizer"], st.storage.view as usize) { st.storage.view = k as u8; }
    let bw = 160.0;
    super::align_right(ui, bw);
    if ui.button_with_size("Open storage chest", [bw, 0.0]) {
        crate::menu::request(crate::menu::Action::Storage);
        crate::hotkeys::set_journal(false);
    }
    if ui.is_item_hovered() { ui.tooltip_text("The game's own chest, from anywhere: move items between your inventory and the chest."); }
    ui.dummy([0.0, 2.0]);
    match st.storage.view {
        1 => super::gear::equipment(ui, st, d),
        2 => super::gear::loadouts(ui, st, d),
        3 => super::gear::optimizer(ui, st, d),
        _ => items_view(ui, st, d),
    }
}

fn items_view(ui: &Ui, st: &mut UiState, d: &UiData) {
    // Filters, one compact row.
    if let Some(i) = seg(ui, "place", &["All", "Carried", "Chest"], st.storage.place as usize) { st.storage.place = i as u8; }
    ui.same_line_with_spacing(0.0, 16.0);
    ui.set_next_item_width(190.0 * super::em(ui));
    let cat_label = st.storage.cat.map_or("All categories", |c| c.label());
    if let Some(_c) = ui.begin_combo("##cat", cat_label) {
        if ui.selectable_config("All categories").selected(st.storage.cat.is_none()).build() { st.storage.cat = None; }
        for c in Cat::ALL {
            let n = d.items.iter().filter(|i| cat_of(i) == Some(c)).count();
            if n == 0 { continue; }
            if ui.selectable_config(format!("{}  ({n})", c.label())).selected(st.storage.cat == Some(c)).build() { st.storage.cat = Some(c); }
        }
    }
    ui.same_line();
    ui.set_next_item_width(180.0 * super::em(ui));
    if let Some(_c) = ui.begin_combo("##sort", format!("Sort: {}", SORTS[st.storage.sort as usize])) {
        for (i, n) in SORTS.iter().enumerate() {
            if ui.selectable_config(n).selected(st.storage.sort == i as u8).build() { st.storage.sort = i as u8; }
        }
    }
    ui.same_line();
    if ui.content_region_avail()[0] < ui.calc_text_size("Equipped")[0] + ui.frame_height() * 2.0 { ui.new_line(); } // wrap at large text
    ui.checkbox("Equipped", &mut st.storage.equipped_only);

    let q = st.query.trim().to_string();
    let ss = &st.storage;
    let items: Vec<&InvItem> = d.items.iter()
        .filter(|i| match ss.place { 1 => !i.storage, 2 => i.storage, _ => true })
        .filter(|i| ss.cat.is_none_or(|c| cat_of(i) == Some(c)))
        .filter(|i| !ss.equipped_only || i.equipped.is_some())
        .filter(|i| q.is_empty() || matches(&q, &[&i.name, i.info.as_ref().map_or("", |x| x.kind), i.info.as_ref().map_or("", |x| x.infusion), i.equipped.unwrap_or(""), i.ash.as_deref().unwrap_or("")]))
        .collect();
    let mut list = groups(&items);
    let stats = d.stats;
    let qty = |g: &Group| g.carried + g.chest;
    match ss.sort {
        1 => list.sort_by(|a, b| b.rep.sort_id.cmp(&a.rep.sort_id)),
        2 => list.sort_by(|a, b| cat_of(a.rep).cmp(&cat_of(b.rep)).then(a.rep.name.cmp(&b.rep.name))),
        3 => list.sort_by(|a, b| b.rep.info.as_ref().map_or(0.0, |i| i.weight).total_cmp(&a.rep.info.as_ref().map_or(0.0, |i| i.weight))),
        4 => list.sort_by(|a, b| ar_total(b.rep, stats).total_cmp(&ar_total(a.rep, stats))),
        5 => list.sort_by(|a, b| absorb_avg(b.rep).total_cmp(&absorb_avg(a.rep))),
        6 => list.sort_by_key(|g| std::cmp::Reverse(qty(g))),
        _ => list.sort_by(|a, b| a.rep.name.cmp(&b.rep.name)),
    }

    let h = ui.content_region_avail()[1] - ui.text_line_height_with_spacing() - 4.0;
    let w = ui.content_region_avail()[0];
    ui.child_window("ms_list").size([w * 0.5, h]).build(|| {
        let flags = TableFlags::ROW_BG | TableFlags::SCROLL_Y | TableFlags::RESIZABLE | TableFlags::SIZING_STRETCH_PROP | TableFlags::PAD_OUTER_X;
        if let Some(_t) = ui.begin_table_with_flags("ms_table", 4, flags) {
            ui.table_setup_scroll_freeze(0, 1);
            super::head(ui, &[("Item", 0.5), ("Type", 0.22), ("Qty", 0.12), ("Stat", 0.16)]);
            for g in &list {
                let it = g.rep;
                ui.table_next_row();
                ui.table_next_column();
                let info = it.info.as_deref();
                let lvl = info.filter(|i| i.level > 0).map(|i| format!(" +{}", i.level)).unwrap_or_default();
                let inf = info.map(|i| i.infusion).filter(|s| !s.is_empty()).map(|s| format!("{s} ")).unwrap_or_default();
                let mark = if g.copies.iter().any(|c| c.equipped.is_some()) { "\u{25c6} " } else if g.carried == 0 { "\u{25a1} " } else { "" };
                let sel = st.storage.sel.as_ref() == Some(&key(it));
                if ui.selectable_config(format!("{mark}{inf}{}{lvl}##{}{:?}", it.name, it.raw, it.ash)).selected(sel).span_all_columns(true).build() {
                    st.storage.sel = Some(key(it));
                }
                if let Some(a) = &it.ash { if ui.is_item_hovered() { ui.tooltip_text(format!("Ash of War: {a}")); } }
                if info.is_some_and(|i| i.dlc) {
                    let r = ui.item_rect_min();
                    let tw = ui.calc_text_size(format!("{mark}{inf}{}{lvl}", it.name))[0];
                    // The selectable's rect includes the row padding: centre on its middle, not its top.
                    let y = r[1] + (ui.item_rect_size()[1] - ui.text_line_height()) * 0.5;
                    super::dlc_at(ui, &ui.get_window_draw_list(), [r[0] + tw + 10.0 * super::em(ui), y]);
                }
                ui.table_next_column();
                ui.text_colored(DIM, info.map_or(it.cat, |i| i.kind));
                ui.table_next_column();
                ui.text(qty(g).to_string());
                if g.carried > 0 && g.chest > 0 && ui.is_item_hovered() { ui.tooltip_text(format!("{} carried, {} in the chest", g.carried, g.chest)); }
                ui.table_next_column();
                let key = match info {
                    Some(i) if i.weapon.is_some() => format!("{:.0} AR", ar_total(it, stats)),
                    Some(i) if i.armor.is_some() => format!("{:.1}%", absorb_avg(it)),
                    Some(i) => i.spell.as_ref().map(|s| format!("{} FP", s.fp)).unwrap_or_default(),
                    None => String::new(),
                };
                ui.text_colored(rgba(hud::GOLD), key);
            }
        }
        if list.is_empty() { super::empty(ui, "\u{e7b8}", if st.query.trim().is_empty() { "Nothing here" } else { "Nothing matches your search" }); }
    });
    super::vdiv(ui, h);
    ui.child_window("ms_detail").size([0.0, h]).build(|| {
        let g = st.storage.sel.as_ref().and_then(|k| list.iter().find(|g| &key(g.rep) == k)).or(list.first());
        match g { Some(g) => detail(ui, d, g), None => { ui.text_disabled("Select an item."); } }
    });
    let carried = d.items.iter().filter(|i| !i.storage).count();
    let load = equip_load(d);
    let (rl, rc) = roll(load, d.max_load);
    ui.text_colored(DIM, format!("{} carried \u{b7} {} in the chest \u{b7} equip load", carried, d.items.len() - carried));
    ui.same_line();
    ui.text_colored(rgba(rc), format!("{load:.1} / {:.1} {rl}", d.max_load));
    ui.same_line();
    ui.text_disabled("   \u{25c6} equipped  \u{25a1} chest only");
}

fn detail(ui: &Ui, d: &UiData, g: &Group) {
    let it = g.rep;
    let Some(info) = it.info.as_deref() else {
        heading(ui, &it.name);
        ui.text_disabled("No details for this item.");
        return;
    };
    let title = format!("{}{}{}", if info.infusion.is_empty() { String::new() } else { format!("{} ", info.infusion) }, it.name, if info.level > 0 { format!(" +{}", info.level) } else { String::new() });
    { let _f = super::fonts()[2].map(|f| ui.push_font(f)); ui.text_colored(GOLD, title); }
    if info.dlc { super::dlc_tag(ui); }
    let mut sub = vec![info.kind.to_string()];
    if let Some(a) = &it.ash { sub.push(format!("Ash of War: {a}")); }
    let eq: Vec<&str> = g.copies.iter().filter_map(|c| c.equipped).collect();
    if !eq.is_empty() { sub.push(format!("Equipped: {}", eq.join(", "))); }
    match (g.carried, g.chest) {
        (c, 0) => sub.push(if c > 1 { format!("{c} carried") } else { "Carried".into() }),
        (0, s) => sub.push(if s > 1 { format!("{s} in the chest") } else { "In the chest".into() }),
        (c, s) => sub.push(format!("{c} carried, {s} in the chest")),
    }
    ui.text_colored(DIM, sub.join("  \u{b7}  "));
    ui.dummy([0.0, 4.0]);
    // What it does: the game's effect line, then each effect (green helps, red costs).
    if !info.info.is_empty() || !info.effects.is_empty() {
        if !info.info.is_empty() { ui.text_wrapped(&info.info); }
        for (t, good) in &info.effects {
            ui.text_colored(if *good { [0.55, 0.82, 0.55, 1.0] } else { [0.95, 0.5, 0.45, 1.0] }, if *good { "\u{25b2}" } else { "\u{25bc}" });
            ui.same_line();
            ui.text(t);
        }
        ui.dummy([0.0, 4.0]);
    }
    equip_panel(ui, d, g, info);

    if let Some(w) = &info.weapon { weapon(ui, d, it, w); }
    if let Some(a) = &info.armor { armor(ui, d, it, info, a); }
    if let Some(s) = &info.spell {
        let stat = [d.stats[2], d.stats[3], d.stats[4]];
        ui.text(format!("FP {}   Stamina {}   Memory slots {}", s.fp, s.stamina, s.slots));
        for (k, n) in ["Intelligence", "Faith", "Arcane"].iter().enumerate() {
            if s.req[k] == 0 { continue; }
            let ok = stat[k] >= s.req[k] as u32;
            ui.text_colored(if ok { [0.7, 0.8, 0.65, 1.0] } else { [0.95, 0.45, 0.35, 1.0] }, format!("Needs {n} {} (you have {})", s.req[k], stat[k]));
        }
        ui.dummy([0.0, 4.0]);
    }
    let mut facts = vec![];
    if info.weight > 0.0 { facts.push(format!("Weight {:.1}", info.weight)); }
    let extra = !crate::cfg().hide_extra;
    if extra && info.max_held > 0 { facts.push(format!("Hold {}", info.max_held)); }
    if extra && info.max_stored > 0 { facts.push(format!("Store {}", info.max_stored)); }
    if extra && info.sell > 0 { facts.push(format!("Sells for {}", info.sell)); }
    if !facts.is_empty() { ui.text_colored(DIM, facts.join("  \u{b7}  ")); }
    // Lore: hidden with "Hide extra details", unless the item has nothing else to say.
    if !info.desc.is_empty() && (extra || (info.info.is_empty() && info.effects.is_empty() && info.weapon.is_none() && info.armor.is_none() && info.spell.is_none())) {
        ui.dummy([0.0, 4.0]);
        let _c = ui.push_style_color(imgui::StyleColor::Text, [0.75, 0.74, 0.72, 1.0]);
        ui.text_wrapped(&info.desc);
    }
}

/// One row of slot buttons; each shows what's in it now and equips this item there.
fn slot_row(ui: &Ui, d: &UiData, g: &Group, title: &str, slots: &[Slot], short: &str) {
    ui.text_colored(DIM, title);
    let n = slots.len().min(5) as f32;
    let w = ((ui.content_region_avail()[0] - 6.0 * (n - 1.0)) / n).max(60.0);
    // A spare carried copy goes in first, so duplicates can fill both hands.
    let spare = g.copies.iter().find(|c| !c.storage && c.equipped.is_none()).or(g.copies.iter().find(|c| !c.storage)).copied();
    for (i, s) in slots.iter().enumerate() {
        if i % 5 != 0 { ui.same_line_with_spacing(0.0, 6.0); }
        let label = equip::label(*s);
        let now = d.items.iter().find(|x| x.equipped == Some(label) && !x.storage);
        let here = now.is_some_and(|x| g.copies.iter().any(|c| c.handle == x.handle));
        let name = now.map_or("empty".to_string(), |x| { let n: String = x.name.chars().take(16).collect(); if x.name.chars().count() > 16 { format!("{n}...") } else { n } });
        let _c = here.then(|| (ui.push_style_color(imgui::StyleColor::Button, [0.86, 0.72, 0.45, 0.25]), ui.push_style_color(imgui::StyleColor::Text, GOLD)));
        if ui.button_with_size(format!("{short} {}\n{name}##{label}", i + 1), [w, ui.text_line_height() * 2.0 + 12.0]) && !here {
            if let Some(it) = spare {
                // Moving it: empty its old slot first so the same copy is never in two slots.
                if let Some(old) = it.equipped.and_then(equip::slot_of) { equip::request(old, None); }
                equip::request(*s, Some(it.handle));
            }
        }
        if ui.is_item_hovered() { ui.tooltip_text(if here { format!("In {label}") } else { format!("Put it in {label}{}", now.map_or(String::new(), |x| format!(" (replaces {})", x.name))) }); }
    }
}

fn equip_panel(ui: &Ui, d: &UiData, g: &Group, info: &items::Info) {
    if let Some((msg, ok, _)) = equip::LAST.lock().unwrap().clone().filter(|m| m.2.elapsed().as_secs() < 4) {
        ui.text_colored(if ok { [0.6, 0.85, 0.55, 1.0] } else { [0.95, 0.5, 0.4, 1.0] }, msg);
    }
    let goods_slot = |s: &[u32]| s.iter().map(|n| Slot::Goods(*n)).collect::<Vec<_>>();
    let gear_slot = |s: &[u32]| s.iter().map(|n| Slot::Gear(*n)).collect::<Vec<_>>();
    let rows: Vec<(&str, Vec<Slot>, &str)> = match info.cat {
        Cat::Weapon | Cat::Catalyst | Cat::Shield | Cat::Ranged => vec![("Right hand", gear_slot(&equip::RIGHT), "R"), ("Left hand", gear_slot(&equip::LEFT), "L")],
        Cat::Ammo if info.kind.contains("olt") => vec![("Bolts", gear_slot(&equip::BOLTS), "Bolts")],
        Cat::Ammo => vec![("Arrows", gear_slot(&equip::ARROWS), "Arrows")],
        Cat::Head => vec![("Head", gear_slot(&[equip::HEAD]), "Head")],
        Cat::Chest => vec![("Chest", gear_slot(&[equip::CHEST]), "Chest")],
        Cat::Arms => vec![("Arms", gear_slot(&[equip::ARMS]), "Arms")],
        Cat::Legs => vec![("Legs", gear_slot(&[equip::LEGS]), "Legs")],
        Cat::Talisman => vec![("Talisman slots", gear_slot(&equip::TALISMANS[..d.talisman_slots.max(1)]), "Slot")],
        _ if info.kind == "Great Rune" => vec![],
        _ if info.quick => vec![("Quick items", goods_slot(&equip::QUICK), "Quick"), ("Pouch", goods_slot(&equip::POUCH), "Pouch")],
        _ => return,
    };
    if g.carried == 0 {
        ui.text_colored(DIM, "In the storage chest: take it out to equip it.");
        ui.dummy([0.0, 4.0]);
        return;
    }
    if equip::available() == Some(false) {
        ui.text_colored(DIM, "Equipping isn't available on this game version.");
        ui.dummy([0.0, 4.0]);
        return;
    }
    let it = g.rep;
    if info.kind == "Great Rune" && ui.button_with_size("Equip as Great Rune", [200.0 * super::em(ui), 30.0]) { equip::request(Slot::Goods(equip::GREAT_RUNE), Some(it.handle)); }
    // A talisman can only be worn once.
    let worn_talisman = info.cat == Cat::Talisman && it.equipped.is_some();
    if !worn_talisman {
        for (title, slots, short) in &rows { slot_row(ui, d, g, title, slots, short); }
    }
    for c in g.copies.iter().filter(|c| c.equipped.is_some()) {
        let cur = c.equipped.unwrap();
        if let Some(s) = equip::slot_of(cur) {
            if ui.button(format!("Unequip from {cur}")) { equip::request(s, None); }
            ui.same_line();
        }
    }
    ui.new_line();
}

/// Attack per element and how it scales, read-only (with your current stats).
fn weapon(ui: &Ui, d: &UiData, it: &InvItem, w: &items::Weapon) {
    let max = w.rates.len().saturating_sub(1);
    let ar = items::attack(w, w.level, d.stats, false);
    let corr = w.rates.get(w.level).map(|r| r.1).unwrap_or([1.0; 5]);
    let red = [0.95, 0.45, 0.35, 1.0];
    let total: f32 = ar.iter().sum();
    heading(ui, &format!("Attack {:.0}", total));
    if it.equipped != Some("Right hand 1") {
        if let Some(r1) = d.items.iter().find(|i| i.equipped == Some("Right hand 1")).and_then(|i| i.info.as_ref().and_then(|x| x.weapon.as_ref()).map(|x| (i, x))) {
            let theirs: f32 = items::attack(r1.1, r1.1.level, d.stats, false).iter().sum();
            let diff = total - theirs;
            ui.same_line();
            ui.text_colored(if diff >= 0.0 { [0.6, 0.85, 0.55, 1.0] } else { red }, format!("{:+.0} vs {}", diff, r1.0.name));
        }
    }
    let flags = TableFlags::SIZING_STRETCH_SAME | TableFlags::BORDERS_INNER_V;
    if let Some(_t) = ui.begin_table_with_flags("ms_atk", 2, flags) {
        ui.table_next_row();
        ui.table_next_column();
        for k in (0..5).filter(|k| ar[*k] > 0.0) {
            ui.text_colored(DIM, items::ELEMENTS[k]);
            ui.same_line_with_spacing(0.0, 100.0 * super::em(ui) - ui.calc_text_size(items::ELEMENTS[k])[0]);
            ui.text(format!("{:.0}", ar[k]));
        }
        ui.table_next_column();
        for k in 0..5 {
            let sc = w.scale[k] * corr[k];
            if sc <= 0.0 && w.req[k] == 0 { continue; }
            // Gaps from text widths: same_line_with_pos is relative to the table cell, not the window.
            let e = super::em(ui);
            ui.text_colored(DIM, items::STATS[k]);
            ui.same_line_with_spacing(0.0, 44.0 * e - ui.calc_text_size(items::STATS[k])[0]);
            let g = if sc > 0.0 { items::grade(sc) } else { "-" };
            if sc > 0.0 { ui.text(g); } else { ui.text_disabled(g); }
            if w.req[k] > 0 {
                ui.same_line_with_spacing(0.0, 40.0 * e - ui.calc_text_size(g)[0]);
                let ok = d.stats[k] >= w.req[k] as u32;
                ui.text_colored(if ok { DIM } else { red }, format!("needs {}", w.req[k]));
            }
        }
    }
    facts(ui, w);
    // Upgrade: stones for the next level, against what you own (carried + chest).
    if max > 0 && w.level < max {
        let have = |n: &str| d.items.iter().filter(|i| &*i.name == n).map(|i| i.qty).sum::<u32>();
        let cost = items::upgrade_cost(max, w.level, w.level + 1);
        let ok = cost.iter().all(|(n, k)| have(n) >= *k);
        let need: Vec<String> = cost.iter().map(|(n, k)| format!("{k} {n} (have {})", have(n))).collect();
        ui.dummy([0.0, 2.0]);
        ui.text_colored(if ok { [0.6, 0.85, 0.55, 1.0] } else { DIM }, format!("To +{}: {}", w.level + 1, need.join(", ")));
    }
    ui.dummy([0.0, 4.0]);
}

/// Damage types, status buildup, guard and critical, as a quiet key/value list.
fn facts(ui: &Ui, w: &items::Weapon) {
    let e = super::em(ui);
    let row = |k: &str, v: &str| {
        let x = ui.cursor_pos()[0];
        ui.text_colored(DIM, k);
        ui.same_line_with_pos(x + 92.0 * e);
        ui.text(v);
    };
    ui.dummy([0.0, 4.0 * e]);
    if !w.hits.is_empty() { row("Damage", &w.hits); }
    if !w.status.is_empty() { row("Status", &w.status.iter().map(|(n, v)| format!("{n} {v}")).collect::<Vec<_>>().join(", ")); }
    let g = w.guard;
    if g[0] > 0.0 {
        row("Guard", &format!("{:.0}% physical, boost {:.0}", g[0], g[5]));
        if ui.is_item_hovered() {
            super::tip(ui, &format!("Damage blocked\nPhysical {:.0}%  Magic {:.0}%  Fire {:.0}%\nLightning {:.0}%  Holy {:.0}%\nGuard boost {:.0}: higher means less stamina lost per block", g[0], g[1], g[2], g[3], g[4], g[5]));
        }
    }
    if w.crit != 100 { row("Critical", &w.crit.to_string()); }
}

/// One line for compact places: "Standard / Pierce, Bleed 55".
pub(super) fn weapon_line(w: &items::Weapon) -> String {
    std::iter::once(w.hits.clone()).filter(|h| !h.is_empty()).chain(w.status.iter().map(|(n, v)| format!("{n} {v}"))).collect::<Vec<_>>().join(", ")
}

fn armor(ui: &Ui, d: &UiData, it: &InvItem, info: &items::Info, a: &items::Armor) {
    if let Some(_t) = ui.begin_table_with_flags("ms_arm", 2, TableFlags::SIZING_STRETCH_SAME) {
        ui.table_next_row();
        ui.table_next_column(); ui.text_colored(GOLD, "Damage negation");
        ui.table_next_column(); ui.text_colored(GOLD, "Resistance");
        for k in 0..8 {
            ui.table_next_row();
            ui.table_next_column();
            ui.text(format!("{:<10} {:>5.1}", items::ABSORB[k], a.absorb[k]));
            ui.table_next_column();
            if k < 4 { ui.text(format!("{:<11} {:>4}", items::RESIST[k], a.resist[k])); } else if k == 4 { ui.text(format!("{:<11} {:>4.0}", "Poise", a.poise)); }
        }
    }
    // Equip load if you wear this instead of what's in that slot now.
    let slot = match info.cat { Cat::Head => "Head", Cat::Chest => "Chest", Cat::Arms => "Arms", _ => "Legs" };
    let load = equip_load(d);
    let worn = d.items.iter().find(|i| i.equipped == Some(slot)).and_then(|i| i.info.as_ref().map(|x| (i, x.weight, x.armor.as_ref().map(|a| a.absorb.iter().sum::<f32>() / 8.0))));
    if it.equipped.is_none() {
        let new_load = load - worn.map_or(0.0, |w| w.1) + info.weight;
        let (rl, rc) = roll(new_load, d.max_load);
        ui.text_colored(rgba(rc), format!("Wearing it: equip load {new_load:.1} / {:.1} ({rl})", d.max_load));
        if let Some((w, _, Some(avg))) = worn {
            let mine = a.absorb.iter().sum::<f32>() / 8.0;
            ui.text_colored(DIM, format!("Negation {:+.1}% on average vs {}", mine - avg, w.name));
        }
    }
    ui.dummy([0.0, 4.0]);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn slot_names_round_trip() {
        for s in [Slot::Gear(1), Slot::Gear(4), Slot::Gear(8), Slot::Gear(13), Slot::Gear(19), Slot::Goods(0), Slot::Goods(9), Slot::Goods(12)] {
            assert_eq!(equip::slot_of(equip::label(s)), Some(s), "{s:?}");
        }
        assert_eq!(equip::label(Slot::Gear(1)), "Right hand 1");
        assert_eq!(equip::label(Slot::Gear(19)), "Talisman 3");
    }

    #[test]
    fn copies_combine_unless_they_differ() {
        let it = |raw: u32, storage: bool, ash: Option<&str>, equipped: Option<&'static str>| InvItem {
            name: "Longsword".into(), qty: 1, cat: "Weapon", storage, raw, sort_id: 0, handle: raw ^ storage as u32, equipped, info: None, ash: ash.map(Into::into),
        };
        let v = [it(2000000, false, None, None), it(2000000, true, None, None), it(2000000, false, None, Some("Right hand 1")),
            it(2000003, false, None, None), it(2000000, false, Some("Lion's Claw"), None)];
        let refs: Vec<&InvItem> = v.iter().collect();
        let g = groups(&refs);
        assert_eq!(g.len(), 3, "same id and ash combine; +3 and a different ash stay apart");
        assert_eq!((g[0].carried, g[0].chest, g[0].copies.len()), (2, 1, 3));
        assert_eq!(g[0].rep.equipped, Some("Right hand 1"), "the equipped copy represents the row");
    }
}
