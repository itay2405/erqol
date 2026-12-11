//! Magic Storage: everything you carry and everything in the storage chest in one place, with
//! search, category and location filters, sorting, full details read from the game's params, an
//! attack-rating calculator (upgrade level, stats, one or two hands) and an equip-load calculator.
use super::imgui::{TableFlags, Ui};

use super::{hud, matches, UiState, DIM, GOLD};
use crate::{equip::{self, Slot}, items::{self, Cat}, world::{InvItem, UiData}};
use super::imgui;

#[derive(Default)]
pub struct StorageState {
    /// 0 everywhere, 1 carried, 2 storage chest.
    place: u8,
    cat: Option<Cat>,
    sort: u8,
    equipped_only: bool,
    sel: Option<(u32, bool)>,
    /// Calculator inputs (None = follow the selected item / your stats).
    calc_level: Option<usize>,
    calc_stats: Option<[i32; 5]>,
    two_handed: bool,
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
        .filter_map(|i| i.info.as_ref()).filter(|i| i.cat != Cat::Ammo).map(|i| i.weight).sum()
}
fn roll(load: f32, max: f32) -> (&'static str, [u8; 3]) {
    let r = if max > 0.0 { load / max } else { 0.0 };
    if r <= 0.3 { ("Light roll", [130, 186, 116]) } else if r <= 0.7 { ("Medium roll", hud::GOLD) } else if r <= 1.0 { ("Heavy roll", hud::EMBER) } else { ("Overloaded", [230, 90, 70]) }
}

pub fn tab(ui: &Ui, st: &mut UiState, d: &UiData) {
    // View switcher (segmented) and the storage chest, on one line.
    for (k, n) in ["Items", "Equipment", "Loadouts", "Armor optimizer"].iter().enumerate() {
        if k > 0 { ui.same_line_with_spacing(0.0, 2.0); }
        let on = st.storage.view == k as u8;
        let _c = on.then(|| (ui.push_style_color(imgui::StyleColor::Button, [0.46, 0.38, 0.23, 1.0]), ui.push_style_color(imgui::StyleColor::Text, [1.0, 0.95, 0.85, 1.0])));
        if ui.button_with_size(n, [140.0, 0.0]) { st.storage.view = k as u8; }
    }
    ui.same_line();
    let bw = 190.0;
    ui.set_cursor_pos([ui.window_content_region_max()[0] - bw, ui.cursor_pos()[1]]);
    if ui.button_with_size("Open storage chest", [bw, 0.0]) {
        crate::menu::request(crate::menu::Action::Storage);
        crate::hotkeys::set_journal(false);
    }
    if ui.is_item_hovered() { ui.tooltip_text("The game's own storage chest, from anywhere: move items between your inventory and the chest."); }
    ui.dummy([0.0, 2.0]);
    match st.storage.view {
        1 => super::gear::equipment(ui, st, d),
        2 => super::gear::loadouts(ui, st, d),
        3 => super::gear::optimizer(ui, st, d),
        _ => items_view(ui, st, d),
    }
}

fn items_view(ui: &Ui, st: &mut UiState, d: &UiData) {
    // Filters.
    for (i, n) in ["Everywhere", "Carried", "Storage chest"].iter().enumerate() {
        if i > 0 { ui.same_line(); }
        if ui.radio_button_bool(n, st.storage.place == i as u8) { st.storage.place = i as u8; }
    }
    ui.same_line();
    ui.checkbox("Equipped only", &mut st.storage.equipped_only);
    ui.same_line();
    ui.set_next_item_width(200.0);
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
    ui.set_next_item_width(200.0);
    if let Some(_c) = ui.begin_combo("##sort", format!("Sort: {}", SORTS[st.storage.sort as usize])) {
        for (i, n) in SORTS.iter().enumerate() {
            if ui.selectable_config(n).selected(st.storage.sort == i as u8).build() { st.storage.sort = i as u8; }
        }
    }

    let q = st.query.trim().to_string();
    let ss = &st.storage;
    let mut list: Vec<&InvItem> = d.items.iter()
        .filter(|i| match ss.place { 1 => !i.storage, 2 => i.storage, _ => true })
        .filter(|i| ss.cat.is_none_or(|c| cat_of(i) == Some(c)))
        .filter(|i| !ss.equipped_only || i.equipped.is_some())
        .filter(|i| q.is_empty() || matches(&q, &[&i.name, i.info.as_ref().map_or("", |x| x.kind), i.info.as_ref().map_or("", |x| x.infusion), i.equipped.unwrap_or("")]))
        .collect();
    let stats = d.stats;
    match ss.sort {
        1 => list.sort_by(|a, b| b.sort_id.cmp(&a.sort_id)),
        2 => list.sort_by(|a, b| cat_of(a).cmp(&cat_of(b)).then(a.name.cmp(&b.name))),
        3 => list.sort_by(|a, b| b.info.as_ref().map_or(0.0, |i| i.weight).total_cmp(&a.info.as_ref().map_or(0.0, |i| i.weight))),
        4 => list.sort_by(|a, b| ar_total(b, stats).total_cmp(&ar_total(a, stats))),
        5 => list.sort_by(|a, b| absorb_avg(b).total_cmp(&absorb_avg(a))),
        6 => list.sort_by(|a, b| b.qty.cmp(&a.qty)),
        _ => list.sort_by(|a, b| a.name.cmp(&b.name)),
    }

    let h = ui.content_region_avail()[1] - ui.text_line_height_with_spacing() - 6.0;
    let w = ui.content_region_avail()[0];
    ui.child_window("ms_list").size([w * 0.52, h]).build(|| {
        let flags = TableFlags::ROW_BG | TableFlags::BORDERS_INNER_H | TableFlags::SCROLL_Y | TableFlags::RESIZABLE | TableFlags::SIZING_STRETCH_PROP;
        if let Some(_t) = ui.begin_table_with_flags("ms_table", 5, flags) {
            ui.table_setup_scroll_freeze(0, 1);
            for c in ["Item", "Type", "Qty", "Weight", "Key stat"] { ui.table_setup_column(c); }
            ui.table_headers_row();
            for it in &list {
                ui.table_next_row();
                ui.table_next_column();
                let info = it.info.as_deref();
                let lvl = info.filter(|i| i.level > 0).map(|i| format!(" +{}", i.level)).unwrap_or_default();
                let inf = info.map(|i| i.infusion).filter(|s| !s.is_empty()).map(|s| format!("{s} ")).unwrap_or_default();
                let mark = if it.equipped.is_some() { "\u{25c6} " } else if it.storage { "\u{25a1} " } else { "" };
                let sel = st.storage.sel == Some((it.raw, it.storage));
                if ui.selectable_config(format!("{mark}{inf}{}{lvl}##{}{}", it.name, it.raw, it.storage)).selected(sel).span_all_columns(true).build() {
                    st.storage.sel = Some((it.raw, it.storage));
                    st.storage.calc_level = None;
                }
                ui.table_next_column();
                ui.text_colored(DIM, info.map_or(it.cat, |i| i.kind));
                ui.table_next_column();
                ui.text(format!("{}", it.qty));
                ui.table_next_column();
                ui.text_colored(DIM, info.filter(|i| i.weight > 0.0 && i.cat != Cat::Ammo).map(|i| format!("{:.1}", i.weight)).unwrap_or_default());
                ui.table_next_column();
                let key = match info {
                    Some(i) if i.weapon.is_some() => format!("{:.0} AR", ar_total(it, stats)),
                    Some(i) if i.armor.is_some() => format!("{:.1}% avg", absorb_avg(it)),
                    Some(i) => i.spell.as_ref().map(|s| format!("{} FP", s.fp)).unwrap_or_default(),
                    None => String::new(),
                };
                ui.text_colored(rgba(hud::GOLD), key);
            }
        }
        if list.is_empty() { ui.text_disabled("Nothing matches. Clear the search or pick another category."); }
    });
    ui.same_line();
    ui.child_window("ms_detail").size([0.0, h]).build(|| {
        let it = st.storage.sel.and_then(|(raw, s)| d.items.iter().find(|i| i.raw == raw && i.storage == s)).or(list.first().copied());
        match it { Some(it) => detail(ui, st, d, it), None => { ui.text_disabled("Select an item to see everything about it."); } }
    });
    let carried = d.items.iter().filter(|i| !i.storage).count();
    let load = equip_load(d);
    let (rl, rc) = roll(load, d.max_load);
    ui.text_colored(DIM, format!("{} carried \u{b7} {} in the chest \u{b7} Equip load", carried, d.items.len() - carried));
    ui.same_line();
    ui.text_colored(rgba(rc), format!("{load:.1} / {:.1}  ({rl})", d.max_load));
    ui.same_line();
    ui.text_disabled("   \u{25c6} equipped   \u{25a1} in the storage chest");
}

fn detail(ui: &Ui, st: &mut UiState, d: &UiData, it: &InvItem) {
    let Some(info) = it.info.as_deref() else {
        ui.text_colored(GOLD, &*it.name);
        ui.text_disabled("No details for this item.");
        return;
    };
    let title = format!("{}{}{}", if info.infusion.is_empty() { String::new() } else { format!("{} ", info.infusion) }, it.name, if info.level > 0 { format!(" +{}", info.level) } else { String::new() });
    ui.text_colored(GOLD, title);
    let mut sub = vec![info.kind.to_string()];
    if let Some(s) = it.equipped { sub.push(format!("Equipped: {s}")); }
    sub.push(if it.storage { "In the storage chest".into() } else { "Carried".into() });
    if it.qty > 1 { sub.push(format!("x{}", it.qty)); }
    ui.text_colored(DIM, sub.join("  \u{b7}  "));
    ui.separator();
    equip_panel(ui, d, it, info);

    if let Some(w) = &info.weapon { weapon(ui, st, d, it, w); }
    if let Some(a) = &info.armor { armor(ui, d, it, info, a); }
    if let Some(s) = &info.spell {
        let stat = [d.stats[2], d.stats[3], d.stats[4]];
        ui.text(format!("FP {}   Stamina {}   Memory slots {}", s.fp, s.stamina, s.slots));
        for (k, n) in ["Intelligence", "Faith", "Arcane"].iter().enumerate() {
            if s.req[k] == 0 { continue; }
            let ok = stat[k] >= s.req[k] as u32;
            ui.text_colored(if ok { [0.7, 0.8, 0.65, 1.0] } else { [0.95, 0.45, 0.35, 1.0] }, format!("Needs {n} {} (you have {})", s.req[k], stat[k]));
        }
        ui.separator();
    }
    let mut facts = vec![];
    if info.weight > 0.0 { facts.push(format!("Weight {:.1}", info.weight)); }
    if info.max_held > 0 { facts.push(format!("Hold up to {}", info.max_held)); }
    if info.max_stored > 0 { facts.push(format!("Store up to {}", info.max_stored)); }
    if info.sell > 0 { facts.push(format!("Sells for {} runes", info.sell)); }
    if !facts.is_empty() { ui.text_colored(DIM, facts.join("   ")); }
    if !info.desc.is_empty() {
        ui.spacing();
        ui.text_wrapped(&info.desc);
    }
}

/// One row of slot buttons; each shows what's in it now and equips this item there.
fn slot_row(ui: &Ui, d: &UiData, it: &InvItem, title: &str, slots: &[Slot], short: &str) {
    ui.text_colored(DIM, title);
    let w = ((ui.content_region_avail()[0] - 8.0 * (slots.len().min(5) as f32 - 1.0)) / slots.len().min(5) as f32).max(60.0);
    for (i, s) in slots.iter().enumerate() {
        if i % 5 != 0 { ui.same_line_with_spacing(0.0, 8.0); }
        let label = equip::label(*s);
        let now = d.items.iter().find(|x| x.equipped == Some(label) && !x.storage);
        let here = now.is_some_and(|x| x.handle == it.handle);
        let name = now.map_or("empty".to_string(), |x| { let n: String = x.name.chars().take(16).collect(); if x.name.chars().count() > 16 { format!("{n}...") } else { n } });
        let _c = here.then(|| ui.push_style_color(imgui::StyleColor::Button, [0.45, 0.36, 0.16, 1.0]));
        if ui.button_with_size(format!("{short} {}\n{name}##{label}", i + 1), [w, ui.text_line_height() * 2.0 + 14.0]) && !here {
            // Moving it: empty its old slot first so the same copy is never in two slots.
            if let Some(old) = it.equipped.and_then(equip::slot_of) { equip::request(old, None); }
            equip::request(*s, Some(it.handle));
        }
        if ui.is_item_hovered() { ui.tooltip_text(if here { format!("Already in {label}") } else { format!("Put it in {label}{}", now.map_or(String::new(), |x| format!(" (replaces {})", x.name))) }); }
    }
}

fn equip_panel(ui: &Ui, d: &UiData, it: &InvItem, info: &items::Info) {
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
    if it.storage {
        ui.text_colored(DIM, "In the storage chest: take it out (Tools > Storage chest) to equip it.");
        ui.separator();
        return;
    }
    if equip::available() == Some(false) {
        ui.text_colored(DIM, "Equipping isn't available on this game version; use the game's Equipment menu.");
        ui.separator();
        return;
    }
    ui.text_colored(GOLD, "Equip");
    if info.kind == "Great Rune" {
        if ui.button_with_size("Equip as Great Rune", [220.0, 32.0]) { equip::request(Slot::Goods(equip::GREAT_RUNE), Some(it.handle)); }
    }
    // A talisman can only be worn once.
    let worn_talisman = info.cat == Cat::Talisman && it.equipped.is_some();
    if !worn_talisman {
        for (title, slots, short) in &rows { slot_row(ui, d, it, title, slots, short); }
    }
    if let Some(cur) = it.equipped {
        if let Some(s) = equip::slot_of(cur) {
            if ui.button_with_size(format!("Unequip from {cur}"), [220.0, 30.0]) { equip::request(s, None); }
        }
    }
    ui.separator();
}

fn weapon(ui: &Ui, st: &mut UiState, d: &UiData, it: &InvItem, w: &items::Weapon) {
    let max = w.rates.len().saturating_sub(1);
    let ss = &mut st.storage;
    let mut level = ss.calc_level.unwrap_or(w.level).min(max) as i32;
    let mut stats = ss.calc_stats.unwrap_or(d.stats.map(|s| s as i32));
    let mine = d.stats.map(|s| s as i32);
    let s5 = stats.map(|s| s.clamp(1, 99) as u32);
    let ar = items::attack(w, level as usize, s5, ss.two_handed);
    let now = items::attack(w, w.level, d.stats, false);
    let corr = w.rates.get(level as usize).map(|r| r.1).unwrap_or([1.0; 5]);
    let red = [0.95, 0.45, 0.35, 1.0];
    // Left: attack per element. Right: each stat's scaling, requirement and a what-if value.
    if let Some(_t) = ui.begin_table_with_flags("ms_atk", 2, TableFlags::SIZING_STRETCH_PROP) {
        ui.table_setup_column_with(imgui::TableColumnSetup { name: "a", flags: imgui::TableColumnFlags::WIDTH_STRETCH, init_width_or_weight: 0.38, user_id: imgui::Id::default() });
        ui.table_setup_column_with(imgui::TableColumnSetup { name: "s", flags: imgui::TableColumnFlags::WIDTH_STRETCH, init_width_or_weight: 0.62, user_id: imgui::Id::default() });
        ui.table_next_row();
        ui.table_next_column();
        ui.text_colored(GOLD, "Attack");
        for k in (0..5).filter(|k| ar[*k] > 0.0 || now[*k] > 0.0) {
            ui.text(items::ELEMENTS[k]);
            ui.same_line_with_pos(110.0);
            ui.text(format!("{:.0}", ar[k]));
        }
        ui.table_next_column();
        ui.text_colored(GOLD, "Stat");
        for (x, h) in [(60.0, "Scaling"), (140.0, "Needs"), (210.0, "Yours")] { ui.same_line_with_pos(x); ui.text_colored(GOLD, h); }
        let mut changed = false;
        for k in 0..5 {
            let sc = w.scale[k] * corr[k];
            ui.align_text_to_frame_padding();
            ui.text(items::STATS[k]);
            ui.same_line_with_pos(60.0);
            if sc > 0.0 { ui.text(format!("{}  {:.0}", items::grade(sc), sc)); } else { ui.text_disabled("-"); }
            ui.same_line_with_pos(140.0);
            if w.req[k] > 0 {
                let ok = s5[k] >= w.req[k] as u32 || (k == 0 && ss.two_handed && (s5[0] as f32 * 1.5) as u32 >= w.req[0] as u32);
                ui.text_colored(if ok { [0.7, 0.8, 0.65, 1.0] } else { red }, format!("{}", w.req[k]));
            } else { ui.text_disabled("-"); }
            ui.same_line_with_pos(210.0);
            ui.set_next_item_width(56.0);
            if imgui::Drag::new(format!("##st{k}")).range(1, 99).speed(0.15).build(ui, &mut stats[k]) { changed = true; }
            if ui.is_item_hovered() { ui.tooltip_text("Drag or double-click to type a what-if value"); }
        }
        if changed { ss.calc_stats = Some(stats.map(|s| s.clamp(1, 99))); }
    }
    let total: f32 = ar.iter().sum();
    ui.text_colored(GOLD, format!("Attack rating {:.0}", total));
    // Compare with what's in your right hand.
    if it.equipped != Some("Right hand 1") {
        if let Some(r1) = d.items.iter().find(|i| i.equipped == Some("Right hand 1")).and_then(|i| i.info.as_ref().and_then(|x| x.weapon.as_ref()).map(|x| (i, x))) {
            let theirs: f32 = items::attack(r1.1, r1.1.level, s5, ss.two_handed).iter().sum();
            let diff = total - theirs;
            ui.same_line();
            ui.text_colored(if diff >= 0.0 { [0.6, 0.85, 0.55, 1.0] } else { [0.95, 0.5, 0.4, 1.0] }, format!("   {:+.0} vs your right hand ({})", diff, r1.0.name));
        }
    }
    // Upgrade planner: stones for the next level and for max, against what you own (carried + chest).
    if max > 0 && w.level < max {
        let have = |n: &str| d.items.iter().filter(|i| &*i.name == n).map(|i| i.qty).sum::<u32>();
        ui.separator();
        ui.text_colored(GOLD, "Upgrade planner");
        for (label, to) in [(format!("Next (+{})", w.level + 1), w.level + 1), (format!("To max (+{max})"), max)] {
            if to == w.level + 1 && label.starts_with("To max") { continue; }
            let cost = items::upgrade_cost(max, w.level, to);
            let ok = cost.iter().all(|(n, k)| have(n) >= *k);
            ui.text_colored(if ok { [0.6, 0.85, 0.55, 1.0] } else { DIM }, format!("{label}{}", if ok { "  - you have everything" } else { "" }));
            for (n, k) in &cost {
                let h = have(n);
                ui.text(format!("    {k} x {n}"));
                ui.same_line_with_pos(330.0);
                ui.text_colored(if h >= *k { [0.6, 0.85, 0.55, 1.0] } else { red }, format!("have {h}"));
            }
        }
    }
    ui.separator();
    ui.text_colored(GOLD, "What if");
    ui.set_next_item_width(220.0);
    if max > 0 && ui.slider(format!("Upgrade level (max +{max})"), 0, max as i32, &mut level) { ss.calc_level = Some(level as usize); }
    ui.checkbox("Two-handed (Strength x1.5)", &mut ss.two_handed);
    if ss.calc_stats.is_some() || ss.calc_level.is_some() {
        ui.same_line();
        if ui.small_button("Reset to my stats") { ss.calc_stats = None; ss.calc_level = None; }
    }
    if stats != mine {
        let base: f32 = items::attack(w, level as usize, d.stats, ss.two_handed).iter().sum();
        ui.text_colored(DIM, format!("With these stats: {:.0} ({:+.0} vs your current stats)", total, total - base));
    }
    if (level as usize) != w.level {
        let cur: f32 = items::attack(w, w.level, s5, ss.two_handed).iter().sum();
        ui.text_colored(DIM, format!("At +{level}: {:.0} ({:+.0} vs +{} now)", total, total - cur, w.level));
    }
    ui.separator();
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
    ui.separator();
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
}
