//! Magic Storage's gear views: every equipment slot at a glance (click one to fill it), saved
//! loadouts (one click puts a whole set back on), and an armor optimizer.
use super::imgui::Ui;

use super::{hud, UiState, DIM, GOLD};
use crate::{equip::{self, Slot}, items::{self, Cat}, world::{InvItem, UiData}};

#[derive(Default)]
pub struct GearState {
    pick: Option<Slot>,
    /// Open the picker this frame (opened from the window that owns the popup).
    open_pick: bool,
    pick_q: String,
    new_name: String,
    loadouts: Option<Vec<Loadout>>,
    goal: usize,
    /// Roll to stay under: 0 light, 1 medium (the default: most builds), 2 heavy. Stored shifted so 0 = medium.
    roll_k: u8,
    result: Option<([Option<u32>; 4], f32)>,
}

#[derive(Clone)]
struct Loadout { char_name: String, name: String, slots: Vec<(String, u32, u32)> }

const GREEN: [f32; 4] = [0.6, 0.85, 0.55, 1.0];
const RED: [f32; 4] = [0.95, 0.45, 0.35, 1.0];

fn file() -> std::path::PathBuf { crate::DIR.get().cloned().unwrap_or_default().join("erqol_loadouts.txt") }

fn load_all() -> Vec<Loadout> {
    std::fs::read_to_string(file()).unwrap_or_default().lines().filter_map(|l| {
        let mut f = l.split('\t');
        let (c, n, s) = (f.next()?, f.next()?, f.next().unwrap_or(""));
        let slots = s.split(',').filter_map(|e| {
            let (label, rest) = e.split_once('=')?;
            let (raw, h) = rest.split_once(':')?;
            Some((label.to_string(), raw.parse().ok()?, h.parse().ok()?))
        }).collect();
        Some(Loadout { char_name: c.into(), name: n.into(), slots })
    }).collect()
}

fn save_all(v: &[Loadout]) {
    let s: String = v.iter().map(|l| format!("{}\t{}\t{}\n", l.char_name, l.name.replace(['\t', '\n'], " "),
        l.slots.iter().map(|(a, r, h)| format!("{a}={r}:{h}")).collect::<Vec<_>>().join(","))).collect();
    if let Err(e) = std::fs::write(file(), s) { crate::log!("[gear] couldn't save loadouts: {e}"); }
}

/// Slots a loadout covers (everything the Equipment menu has).
fn all_slots(d: &UiData) -> Vec<Slot> {
    let mut v: Vec<Slot> = (0..10u32).map(Slot::Gear).collect();
    v.extend([equip::HEAD, equip::CHEST, equip::ARMS, equip::LEGS].map(Slot::Gear));
    v.extend(equip::TALISMANS[..d.talisman_slots.clamp(1, 4)].iter().map(|n| Slot::Gear(*n)));
    v.extend((0..16u32).map(Slot::Goods));
    v
}

fn in_slot<'a>(d: &'a UiData, s: Slot) -> Option<&'a InvItem> { d.items.iter().find(|i| !i.storage && i.equipped == Some(equip::label(s))) }

fn short(n: &str, max: usize) -> String { if n.chars().count() > max { format!("{}...", n.chars().take(max - 1).collect::<String>()) } else { n.to_string() } }

/// Put `it` in `slot`, emptying the slot it's in now first so one copy is never in two slots.
fn put(it: &InvItem, slot: Slot) {
    if let Some(old) = it.equipped.and_then(equip::slot_of) { if old != slot { equip::request(old, None); } }
    equip::request(slot, Some(it.handle));
}

// ---------------------------------------------------------------- Equipment

/// A slot card: small slot label over the item's name; click to choose what goes there.
fn card(ui: &Ui, d: &UiData, g: &mut GearState, s: Slot, tag: &str, w: f32) {
    let now = in_slot(d, s);
    let lh = ui.text_line_height();
    let size = [w, lh * 2.0 + 14.0];
    let p = ui.cursor_screen_pos();
    if ui.invisible_button(format!("##card{}", equip::label(s)), size) {
        g.pick = Some(s);
        g.pick_q.clear();
        g.open_pick = true;
    }
    let hov = ui.is_item_hovered();
    let dl = ui.get_window_draw_list();
    let b = [p[0] + size[0], p[1] + size[1]];
    dl.add_rect(p, b, hud::c(if hov { [36, 36, 40] } else if now.is_some() { [28, 28, 32] } else { [20, 20, 23] }, 1.0)).filled(true).rounding(6.0).build();
    dl.add_rect(p, b, if hov { hud::c(hud::GOLD, 0.7) } else { hud::c([255, 255, 255], 0.06) }).rounding(6.0).build();
    dl.add_text([p[0] + 10.0, p[1] + 6.0], hud::c([140, 140, 148], 1.0), tag);
    let name = now.map_or("Empty".to_string(), |i| { let mut n = i.name.to_string(); while n.len() > 1 && ui.calc_text_size(&n)[0] > w - 20.0 { n.pop(); } if n.len() < i.name.len() { n.pop(); n += "..."; } n });
    dl.add_text([p[0] + 10.0, p[1] + 6.0 + lh], hud::c(if now.is_some() { [232, 230, 226] } else { [100, 100, 106] }, 1.0), &name);
    if hov {
        ui.tooltip(|| {
            ui.text_colored(GOLD, equip::label(s));
            match now.and_then(|i| i.info.as_ref().map(|x| (i, x))) {
                Some((i, x)) => { ui.text(&*i.name); ui.text_colored(DIM, format!("{}  \u{b7}  weight {:.1}", x.kind, x.weight)); }
                None => { ui.text_disabled("Empty"); }
            }
        });
    }
}

fn row(ui: &Ui, d: &UiData, g: &mut GearState, title: &str, slots: &[(Slot, String)], per_row: usize) {
    ui.text_colored(DIM, title);
    let avail = ui.content_region_avail()[0];
    let w = (avail - 8.0 * (per_row as f32 - 1.0)) / per_row as f32;
    for (k, (s, tag)) in slots.iter().enumerate() {
        if k % per_row != 0 { ui.same_line_with_spacing(0.0, 8.0); }
        card(ui, d, g, *s, tag, w);
    }
    ui.dummy([0.0, 4.0]);
}

fn picker(ui: &Ui, d: &UiData, g: &mut GearState) {
    let Some(slot) = g.pick else { return };
    if std::mem::take(&mut g.open_pick) { ui.open_popup("pick_item"); }
    ui.popup("pick_item", || {
        ui.text_colored(GOLD, format!("Choose for {}", equip::label(slot)));
        ui.set_next_item_width(460.0 * super::em(ui));
        if ui.is_window_appearing() { ui.set_keyboard_focus_here(); }
        ui.input_text("##pq", &mut g.pick_q).hint("Filter...").build();
        let q = g.pick_q.to_lowercase();
        let mut list: Vec<&InvItem> = d.items.iter().filter(|i| !i.storage && i.info.as_ref().is_some_and(|x| items::fits(slot, x)))
            .filter(|i| q.is_empty() || i.name.to_lowercase().contains(&q)).collect();
        // What's in this slot first, then by name.
        let here = equip::label(slot);
        list.sort_by(|a, b| (a.equipped != Some(here)).cmp(&(b.equipped != Some(here))).then(a.name.cmp(&b.name)));
        let stats = d.stats;
        ui.child_window("pick_list").size([460.0 * super::em(ui), 340.0 * super::em(ui)]).build(|| {
            if in_slot(d, slot).is_some() && ui.selectable("(empty this slot)") { equip::request(slot, None); ui.close_current_popup(); }
            for it in &list {
                let x = it.info.as_deref().unwrap();
                let lvl = if x.level > 0 { format!(" +{}", x.level) } else { String::new() };
                let mark = match it.equipped { Some(l) if l == equip::label(slot) => "\u{25c6} ", Some(_) => "\u{25c7} ", None => "" };
                let p = ui.cursor_screen_pos();
                if ui.selectable(format!("{mark}{}{lvl}##{}", it.name, it.handle)) { put(it, slot); ui.close_current_popup(); }
                // Right column: attack rating with your stats for weapons, else weight.
                let side = match &x.weapon {
                    Some(w) => format!("{:.0} AR", items::attack(w, w.level, stats, false).iter().sum::<f32>()),
                    None if x.weight > 0.0 => format!("{:.1}", x.weight),
                    None => String::new(),
                };
                let sw = ui.calc_text_size(&side)[0];
                ui.get_window_draw_list().add_text([p[0] + 440.0 - sw - 14.0, p[1]], hud::c(hud::DIM, 1.0), &side);
                if ui.is_item_hovered() {
                    ui.tooltip(|| {
                        ui.text(format!("{}  \u{b7}  weight {:.1}", x.kind, x.weight));
                        if let Some(e) = it.equipped { ui.text_colored(DIM, format!("Now in {e}: it moves here")); }
                    });
                }
            }
            if list.is_empty() { ui.text_disabled("Nothing you carry fits here."); }
        });
        ui.text_disabled("\u{25c6} in this slot   \u{25c7} in another slot (moves here)");
    });
}

/// Equip load bar with the roll thresholds marked.
pub fn load_bar(ui: &Ui, load: f32, max: f32) {
    let r = if max > 0.0 { load / max } else { 0.0 };
    let (label, col) = if r <= 0.3 { ("Light roll", [130, 186, 116]) } else if r <= 0.7 { ("Medium roll", hud::GOLD) } else if r <= 1.0 { ("Heavy roll", hud::EMBER) } else { ("Overloaded", [230, 90, 70]) };
    let w = ui.content_region_avail()[0];
    let h = 10.0;
    let p = ui.cursor_screen_pos();
    let dl = ui.get_window_draw_list();
    dl.add_rect(p, [p[0] + w, p[1] + h], hud::c([30, 26, 20], 1.0)).filled(true).rounding(3.0).build();
    dl.add_rect(p, [p[0] + w * r.clamp(0.0, 1.0), p[1] + h], hud::c(col, 0.9)).filled(true).rounding(3.0).build();
    for t in [0.3, 0.7] { dl.add_line([p[0] + w * t, p[1] - 2.0], [p[0] + w * t, p[1] + h + 2.0], hud::c(hud::TEXT, 0.5)).thickness(1.5).build(); }
    ui.dummy([w, h + 4.0]);
    ui.text_colored(super::storage::rgba(col), format!("Equip load {load:.1} / {max:.1}  \u{b7}  {label}"));
    ui.same_line();
    let next = if r <= 0.3 { Some((0.3, "light")) } else if r <= 0.7 { Some((0.7, "medium")) } else { None };
    if let Some((t, n)) = next { ui.text_disabled(format!("({:.1} to spare for a {n} roll)", max * t - load)); }
}

pub fn equipment(ui: &Ui, st: &mut UiState, d: &UiData) {
    let g = &mut st.storage.gear;
    let gs = |v: &[u32], tag: &str| v.iter().enumerate().map(|(k, n)| (Slot::Gear(*n), format!("{tag} {}", k + 1))).collect::<Vec<_>>();
    let w = ui.content_region_avail()[0];
    let hh = ui.content_region_avail()[1] - 60.0 * super::em(ui);
    ui.child_window("eq_left").size([w * 0.5 - 14.0 * super::em(ui), hh]).build(|| {
        row(ui, d, g, "Right hand", &gs(&equip::RIGHT, "R"), 3);
        row(ui, d, g, "Left hand", &gs(&equip::LEFT, "L"), 3);
        row(ui, d, g, "Arrows and bolts", &[(Slot::Gear(6), "Arrows 1".into()), (Slot::Gear(8), "Arrows 2".into()), (Slot::Gear(7), "Bolts 1".into()), (Slot::Gear(9), "Bolts 2".into())], 4);
        row(ui, d, g, "Armor", &[(Slot::Gear(equip::HEAD), "Head".into()), (Slot::Gear(equip::CHEST), "Chest".into()), (Slot::Gear(equip::ARMS), "Arms".into()), (Slot::Gear(equip::LEGS), "Legs".into())], 2);
        row(ui, d, g, "Talismans", &gs(&equip::TALISMANS[..d.talisman_slots.clamp(1, 4)], "Talisman"), 2);
    });
    super::vdiv(ui, hh);
    ui.child_window("eq_right").size([0.0, hh]).build(|| {
        let gd = |v: &[u32], tag: &str| v.iter().enumerate().map(|(k, n)| (Slot::Goods(*n), format!("{tag} {}", k + 1))).collect::<Vec<_>>();
        row(ui, d, g, "Quick items", &gd(&equip::QUICK, "Quick"), 2);
        row(ui, d, g, "Pouch", &gd(&equip::POUCH, "Pouch"), 2);
        row(ui, d, g, "Great Rune", &[(Slot::Goods(equip::GREAT_RUNE), "Great Rune".into())], 1);
    });
    picker(ui, d, g);
    load_bar(ui, super::storage::equip_load(d), d.max_load);
}

// ---------------------------------------------------------------- Loadouts

pub fn loadouts(ui: &Ui, st: &mut UiState, d: &UiData) {
    let g = &mut st.storage.gear;
    let all = g.loadouts.get_or_insert_with(load_all);
    ui.text_disabled("Save what you're wearing, put it all back on with one click.");
    ui.set_next_item_width(320.0 * super::em(ui));
    ui.input_text("##ln", &mut g.new_name).hint("Name, e.g. Boss bleed build").build();
    ui.same_line();
    let name = g.new_name.trim().to_string();
    if ui.button("Save current gear") && !name.is_empty() {
        let slots = all_slots(d).into_iter().map(|s| match in_slot(d, s) {
            Some(i) => (equip::label(s).to_string(), i.raw, i.handle),
            None => (equip::label(s).to_string(), u32::MAX, u32::MAX),
        }).collect();
        all.retain(|l| !(l.char_name == d.char_name && l.name == name));
        all.push(Loadout { char_name: d.char_name.clone(), name, slots });
        save_all(all);
        g.new_name.clear();
    }
    ui.separator();
    let mine: Vec<Loadout> = all.iter().filter(|l| l.char_name == d.char_name).cloned().collect();
    if mine.is_empty() { super::empty(ui, "\u{e7b8}", "No loadouts yet: name one above and save what you wear."); }
    let mut delete = None;
    for l in &mine {
        let _id = ui.push_id(l.name.as_str());
        ui.text_colored(GOLD, &l.name);
        // Summary and anything you no longer carry.
        let find = |raw: u32, h: u32| d.items.iter().filter(|i| !i.storage).find(|i| i.handle == h).or_else(|| d.items.iter().find(|i| !i.storage && i.raw == raw));
        let pick = |lab: &str| l.slots.iter().find(|s| s.0 == lab).and_then(|s| find(s.1, s.2)).map(|i| short(&i.name, 20));
        let sum: Vec<String> = ["Right hand 1", "Left hand 1", "Chest"].iter().filter_map(|x| pick(x)).collect();
        ui.text_colored(DIM, sum.join("  \u{b7}  "));
        let missing: Vec<&str> = l.slots.iter().filter(|s| s.1 != u32::MAX && find(s.1, s.2).is_none()).map(|s| s.0.as_str()).collect();
        if !missing.is_empty() { ui.text_colored(RED, format!("Not carried any more: {}", missing.join(", "))); }
        let changes = l.slots.iter().filter(|s| {
            let Some(slot) = equip::slot_of(&s.0) else { return false };
            let now = in_slot(d, slot).map(|i| i.handle);
            if s.1 == u32::MAX { now.is_some() } else { find(s.1, s.2).is_some_and(|i| Some(i.handle) != now) }
        }).count();
        if changes == 0 { ui.text_colored(GREEN, "You're wearing this"); } else if ui.button(format!("Put on ({changes} change{})", if changes == 1 { "" } else { "s" })) {
            // Empty every slot that changes first, then fill them, so nothing ends up in two slots.
            let mut fills = vec![];
            for s in &l.slots {
                let Some(slot) = equip::slot_of(&s.0) else { continue };
                let now = in_slot(d, slot).map(|i| i.handle);
                let want = if s.1 == u32::MAX { None } else { find(s.1, s.2).map(|i| i.handle) };
                if want == now || (s.1 != u32::MAX && want.is_none()) { continue; }
                if now.is_some() { equip::request(slot, None); }
                if let Some(h) = want { fills.push((slot, h)); }
            }
            for (slot, h) in fills { equip::request(slot, Some(h)); }
        }
        ui.same_line();
        if ui.small_button("Delete") { delete = Some(l.name.clone()); }
        ui.separator();
    }
    if let Some(n) = delete { all.retain(|l| !(l.char_name == d.char_name && l.name == n)); save_all(all); }
}

// ---------------------------------------------------------------- Armor optimizer

pub fn optimizer(ui: &Ui, st: &mut UiState, d: &UiData) {
    let g = &mut st.storage.gear;
    ui.text_disabled("The best armor you carry for what you care about, within the roll you want.");
    ui.set_next_item_width(240.0 * super::em(ui));
    if let Some(_c) = ui.begin_combo("Maximize", items::GOALS[g.goal]) {
        for (k, n) in items::GOALS.iter().enumerate() {
            if ui.selectable_config(n).selected(g.goal == k).build() { g.goal = k; g.result = None; }
        }
    }
    ui.same_line_with_spacing(0.0, 24.0);
    for (k, n) in ["Light roll", "Medium roll", "Heavy roll"].iter().enumerate() {
        if k > 0 { ui.same_line(); }
        if ui.radio_button_bool(n, (g.roll_k + 1) % 3 == k as u8) { g.roll_k = (k as u8 + 2) % 3; g.result = None; }
    }
    let armor_slots = [equip::HEAD, equip::CHEST, equip::ARMS, equip::LEGS];
    let worn_armor: f32 = armor_slots.iter().filter_map(|s| in_slot(d, Slot::Gear(*s))).filter_map(|i| i.info.as_ref()).map(|i| i.weight).sum();
    let other = super::storage::equip_load(d) - worn_armor;
    let ratio = [0.3, 0.7, 1.0][((g.roll_k + 1) % 3) as usize];
    let budget = d.max_load * ratio - other;
    ui.text_colored(DIM, format!("Room for armor: {:.1}", budget.max(0.0)));
    super::help(ui, &format!("Max load {:.1} x {:.0}%, minus {:.1} for weapons and talismans. Weapons and talismans stay as they are.", d.max_load, ratio * 100.0, other));
    let cats = [Cat::Head, Cat::Chest, Cat::Arms, Cat::Legs];
    let pieces: [Vec<items::Piece>; 4] = cats.map(|c| d.items.iter().filter(|i| !i.storage)
        .filter_map(|i| i.info.as_ref().filter(|x| x.cat == c).and_then(|x| x.armor.as_ref().map(|a| items::Piece { handle: i.handle, weight: x.weight, absorb: a.absorb, poise: a.poise })))
        .collect());
    if super::kit::primary(ui, "Find the best set", 200.0 * super::em(ui)) {
        g.result = items::best_armor(&pieces, budget.max(0.0), g.goal).map(|(set, s)| {
            let mut out = [None; 4];
            for k in 0..4 { out[k] = set[k].map(|i| pieces[k][i].handle); }
            (out, s)
        });
    }
    let Some((set, score)) = g.result else { return };
    ui.separator();
    let now_pieces: [Option<items::Piece>; 4] = std::array::from_fn(|k| in_slot(d, Slot::Gear(armor_slots[k])).and_then(|i| pieces[k].iter().find(|p| p.handle == i.handle).copied()));
    let unit = if g.goal == 9 { "" } else { "%" };
    // What you wear now, scored the same way (the only choice per slot, no weight limit).
    let now_score = { let v: [Vec<items::Piece>; 4] = std::array::from_fn(|k| now_pieces[k].into_iter().collect()); items::best_armor(&v, f32::MAX, g.goal).map_or(0.0, |r| r.1) };
    ui.text_colored(GOLD, format!("Best: {:.1}{unit} {}   (you have {:.1}{unit} now)", score, items::GOALS[g.goal], now_score));
    let mut weight = 0.0;
    for k in 0..4 {
        let it = set[k].and_then(|h| d.items.iter().find(|i| i.handle == h && !i.storage));
        ui.text_colored(DIM, format!("{:<6}", ["Head", "Chest", "Arms", "Legs"][k]));
        ui.same_line_with_pos(80.0 * super::em(ui));
        match it {
            Some(i) => { let w = i.info.as_ref().map_or(0.0, |x| x.weight); weight += w; ui.text(format!("{}  ({w:.1})", i.name)); if i.equipped.is_some() { ui.same_line(); ui.text_colored(GREEN, "worn"); } }
            None => { ui.text_disabled("nothing"); }
        }
    }
    load_bar(ui, other + weight, d.max_load);
    let differs = (0..4).any(|k| set[k] != in_slot(d, Slot::Gear(armor_slots[k])).map(|i| i.handle));
    if differs && ui.button_with_size("Wear this set", [200.0 * super::em(ui), 30.0]) {
        for k in 0..4 {
            let slot = Slot::Gear(armor_slots[k]);
            if set[k] != in_slot(d, slot).map(|i| i.handle) { equip::request(slot, set[k]); }
        }
    }
}
