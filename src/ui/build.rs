//! Build path: pick a build and it walks you through the game with it, stage by stage: which stats to
//! level next, what to pick up and where (with a waypoint), what to upgrade and with which stones,
//! and which items are only stopgaps until something better (data/builds.toml).
use std::{collections::HashMap, sync::{Mutex, OnceLock}};

use eldenring::cs::ItemCategory as C;
use serde::Deserialize;

use super::imgui::{TreeNodeFlags, Ui};
use super::{dist_label, hud, UiState, Waypoint, DIM, DONE, GOLD};
use crate::{items, world::{GPos, Kind, UiData}};

#[derive(Deserialize)]
struct Stage { name: String, level: String, goal: String, stones: String }

#[derive(Deserialize)]
struct Item {
    stage: usize,
    name: String,
    kind: String,
    at: Option<String>,
    get: String,
    up: Option<usize>,
    temp: Option<String>,
    why: String,
}

#[derive(Deserialize)]
struct Build {
    id: String,
    name: String,
    stats_label: String,
    summary: String,
    order: Vec<String>,
    stats: Vec<[u32; 8]>,
    tips: Vec<String>,
    item: Vec<Item>,
}

#[derive(Deserialize)]
struct Db { stage: Vec<Stage>, build: Vec<Build> }

fn db() -> &'static Db {
    static DB: OnceLock<Db> = OnceLock::new();
    DB.get_or_init(|| toml::from_str(include_str!("../../data/builds.toml")).unwrap_or(Db { stage: vec![], build: vec![] }))
}

/// Item name -> (raw item id, category, param id), from data/build_ids.tsv (tools/mapx/validate_builds.py).
fn ids() -> &'static HashMap<&'static str, (u32, C, u32)> {
    static IDS: OnceLock<HashMap<&'static str, (u32, C, u32)>> = OnceLock::new();
    IDS.get_or_init(|| include_str!("../../data/build_ids.tsv").lines().filter_map(|l| {
        let mut f = l.split('\t');
        let (n, k, id) = (f.next()?, f.next()?, f.next()?.parse::<u32>().ok()?);
        Some((n, match k { "weapon" => (id, C::Weapon, id), "talisman" => (0x2000_0000 | id, C::Accessory, id), _ => (0x4000_0000 | id, C::Goods, id) }))
    }).collect())
}

const ATTR: [&str; 8] = ["Vigor", "Mind", "Endurance", "Strength", "Dexterity", "Intelligence", "Faith", "Arcane"];
const GREEN: [f32; 4] = [0.6, 0.85, 0.55, 1.0];
const RED: [f32; 4] = [0.95, 0.45, 0.35, 1.0];
const SKY: [f32; 4] = [0.59, 0.75, 0.9, 1.0];

/// Chosen build per character (erqol_build.txt: "character<TAB>build id" lines).
static CHOSEN: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);
fn file() -> std::path::PathBuf { crate::DIR.get().cloned().unwrap_or_default().join("erqol_build.txt") }
fn chosen(char_name: &str) -> Option<String> {
    let mut g = CHOSEN.lock().unwrap();
    let m = g.get_or_insert_with(|| std::fs::read_to_string(file()).unwrap_or_default().lines()
        .filter_map(|l| l.split_once('\t').map(|(a, b)| (a.to_string(), b.to_string()))).collect());
    m.get(char_name).cloned()
}
fn choose(char_name: &str, id: &str) {
    let mut g = CHOSEN.lock().unwrap();
    let m = g.get_or_insert_with(HashMap::new);
    m.insert(char_name.to_string(), id.to_string());
    let text: String = m.iter().map(|(a, b)| format!("{a}\t{b}\n")).collect();
    let _ = std::fs::write(file(), text);
}

/// Highest upgrade level among the copies you own (carried or stored), if any.
fn owned(d: &UiData, name: &str) -> Option<u8> {
    d.items.iter()
        // Infused weapons get a prefix ("Keen Uchigatana").
        .filter(|i| &*i.name == name || i.name.ends_with(&format!(" {name}")))
        .map(|i| i.info.as_ref().map_or(0, |x| x.level)).max()
}

fn nearest_grace(d: &UiData, p: &GPos) -> Option<String> {
    d.places.iter().filter(|g| g.kind == Kind::Grace).filter_map(|g| g.pos.filter(|q| q.world == p.world).map(|q| (q.dist2d(p) + (q.y - p.y).abs(), g)))
        .min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, g)| g.name.to_string())
}

/// An item counts as handled when you own it, or when it's a stopgap and you own what replaces it.
fn handled(d: &UiData, it: &Item) -> bool {
    owned(d, &it.name).is_some() || it.temp.as_ref().is_some_and(|t| owned(d, t).is_some())
}

/// The stage you're at: the first one with stats below target or items not handled yet.
fn current(d: &UiData, b: &Build) -> usize {
    let n = db().stage.len();
    (0..n).find(|&s| (0..8).any(|k| d.base[k] < b.stats[s][k]) || b.item.iter().any(|it| it.stage == s && !handled(d, it))).unwrap_or(n - 1)
}

#[derive(Default)]
pub struct BuildState { view: Option<String> }

pub fn tab(ui: &Ui, st: &mut UiState, d: &UiData) {
    let db = db();
    if db.build.is_empty() { ui.text_disabled("No build data."); return; }
    // Build picker: one segment per build.
    let saved = chosen(&d.char_name);
    let pick = st.build.view.clone().or(saved.clone());
    for (k, b) in db.build.iter().enumerate() {
        if k > 0 { ui.same_line_with_spacing(0.0, 2.0); }
        let on = pick.as_deref() == Some(&b.id);
        let _c = on.then(|| (ui.push_style_color(super::imgui::StyleColor::Button, [0.46, 0.38, 0.23, 1.0]), ui.push_style_color(super::imgui::StyleColor::Text, [1.0, 0.95, 0.85, 1.0])));
        if ui.button(format!("{}##b{k}", b.name)) { st.build.view = Some(b.id.clone()); choose(&d.char_name, &b.id); }
        if ui.is_item_hovered() { ui.tooltip_text(format!("{}  ({})\n{}", b.name, b.stats_label, b.summary)); }
    }
    let Some(b) = pick.as_deref().and_then(|id| db.build.iter().find(|b| b.id == id)) else {
        ui.dummy([0.0, 10.0]);
        ui.text_colored(GOLD, "Pick a build");
        ui.text_wrapped("It plans your character through the game: which attribute to level next, what to pick up and where (with a waypoint), what to upgrade and with which smithing stones, and which weapons are stopgaps until something better.");
        ui.dummy([0.0, 8.0]);
        // Cards, three per row.
        let gap = 12.0;
        let cw = ((ui.content_region_avail()[0] - 2.0 * gap) / 3.0).floor();
        for (k, b) in db.build.iter().enumerate() {
            if k % 3 != 0 { ui.same_line_with_spacing(0.0, gap); }
            let p = ui.cursor_screen_pos();
            if ui.invisible_button(format!("##card{k}"), [cw, 128.0]) { st.build.view = Some(b.id.clone()); choose(&d.char_name, &b.id); }
            let hov = ui.is_item_hovered();
            let dl = ui.get_window_draw_list();
            dl.add_rect(p, [p[0] + cw, p[1] + 128.0], hud::c([40, 34, 24], 0.95)).filled(true).rounding(6.0).build();
            dl.add_rect(p, [p[0] + cw, p[1] + 128.0], hud::c(if hov { hud::GOLD } else { hud::RULE }, if hov { 1.0 } else { 0.5 })).rounding(6.0).thickness(1.2).build();
            let lh = ui.text_line_height();
            hud::text(&dl, [p[0] + 12.0, p[1] + 10.0], hud::GOLD, 1.0, &b.name);
            hud::text(&dl, [p[0] + 12.0, p[1] + 10.0 + lh], hud::DIM, 1.0, &b.stats_label);
            for (j, l) in hud::wrap_px(ui, &b.summary, cw - 24.0).iter().take(3).enumerate() {
                hud::text(&dl, [p[0] + 12.0, p[1] + 16.0 + lh * (2 + j) as f32], hud::TEXT, 1.0, l);
            }
            if k % 3 == 2 { ui.dummy([0.0, gap - 8.0]); }
        }
        return;
    };
    let cur = current(d, b);
    ui.dummy([0.0, 4.0]);
    let h = ui.content_region_avail()[1];
    let lw = (ui.content_region_avail()[0] * 0.34).max(330.0);
    ui.child_window("build_side").size([lw, h]).build(|| side(ui, d, b, cur));
    ui.same_line_with_spacing(0.0, 14.0);
    ui.child_window("build_path").size([0.0, h]).build(|| path(ui, st, d, b, cur));
}

fn side(ui: &Ui, d: &UiData, b: &Build, cur: usize) {
    ui.text_colored(GOLD, format!("{}  \u{b7}  {}", b.name, b.stats_label));
    ui.text_wrapped(&b.summary);
    ui.dummy([0.0, 6.0]);
    let tgt = b.stats[cur];
    let fin = b.stats[b.stats.len() - 1];
    // Next point: the first attribute in the build's order that is still under this stage's target.
    let next = b.order.iter().filter_map(|n| ATTR.iter().position(|a| a.eq_ignore_ascii_case(n))).find(|&k| d.base[k] < tgt[k]);
    match next {
        Some(k) => { ui.text_colored(GOLD, format!("\u{25c6} Next level-up: {}", ATTR[k])); ui.same_line(); ui.text_disabled(format!("({} \u{2192} {})", d.base[k], tgt[k])); }
        None => ui.text_colored(GREEN, "\u{2713} Stats on track for this stage"),
    }
    ui.dummy([0.0, 4.0]);
    // Columns: name, then right-aligned numbers (the font is proportional).
    let (c1, c2, c3) = (150.0, 205.0, 255.0);
    let right = |x: f32, t: &str, col: [f32; 4]| { ui.same_line_with_pos(x - ui.calc_text_size(t)[0]); ui.text_colored(col, t); };
    ui.text(" ");
    right(c1, "You", DIM); right(c2, "Stage", DIM); right(c3, "Final", DIM);
    let dl = ui.get_window_draw_list();
    for k in 0..8 {
        let (have, t, f) = (d.base[k], tgt[k], fin[k]);
        let col = if have >= f { GREEN } else if have >= t { [0.85, 0.82, 0.74, 1.0] } else { GOLD };
        let p = ui.cursor_screen_pos();
        ui.text_colored(if Some(k) == next { GOLD } else { [0.85, 0.82, 0.74, 1.0] }, ATTR[k]);
        right(c1, &have.to_string(), col);
        right(c2, &t.to_string(), if have >= t { DIM } else { GOLD });
        right(c3, &f.to_string(), DIM);
        // Progress toward the final target (tick = this stage's target).
        let (x0, w) = (p[0] + c3 + 16.0, (ui.window_content_region_max()[0] - c3 - 24.0).max(30.0));
        let y = p[1] + ui.text_line_height() * 0.5 - 2.0;
        dl.add_rect([x0, y], [x0 + w, y + 4.0], hud::c([60, 56, 48], 1.0)).filled(true).build();
        let fr = (have as f32 / f.max(1) as f32).min(1.0);
        dl.add_rect([x0, y], [x0 + w * fr, y + 4.0], hud::c(if have >= f { [140, 196, 120] } else { hud::GOLD }, 0.9)).filled(true).build();
        let tx = x0 + w * (t as f32 / f.max(1) as f32).min(1.0);
        dl.add_line([tx, y - 3.0], [tx, y + 7.0], hud::c(hud::TEXT, 0.8)).build();
    }
    let lvl: u32 = d.base.iter().sum::<u32>().saturating_sub(79);
    let need: u32 = tgt.iter().zip(d.base.iter()).map(|(t, h)| t.saturating_sub(*h)).sum();
    ui.dummy([0.0, 4.0]);
    ui.text_disabled(format!("Level {lvl}  \u{b7}  this stage wants {} more point{}", need, if need == 1 { "" } else { "s" }));
    ui.text_disabled(format!("Final build: level {}", fin.iter().sum::<u32>().saturating_sub(79)));
    ui.dummy([0.0, 8.0]);
    ui.text_colored(GOLD, "Tips");
    for t in &b.tips { ui.bullet(); ui.same_line(); ui.text_wrapped(t); }
    ui.dummy([0.0, 4.0]);
    let _c = ui.push_style_color(super::imgui::StyleColor::Text, DIM);
    ui.text_wrapped("Vigor first if you keep dying in one or two hits: 40 by mid-game, 60 by the end is the usual target.");
}

fn path(ui: &Ui, st: &mut UiState, d: &UiData, b: &Build, cur: usize) {
    let db = db();
    for (s, stg) in db.stage.iter().enumerate() {
        let its: Vec<&Item> = b.item.iter().filter(|i| i.stage == s).collect();
        let done = s < cur;
        let label = format!("{} {}  \u{b7}  {}{}###stage{s}", if done { "\u{2713}" } else if s == cur { "\u{25c6}" } else { "\u{25c7}" }, stg.name, stg.level, if s == cur { "   (you are here)" } else { "" });
        let _c = ui.push_style_color(super::imgui::StyleColor::Text, if s == cur { GOLD } else if done { DONE } else { [0.85, 0.82, 0.74, 1.0] });
        let open = ui.collapsing_header(&label, if s == cur { TreeNodeFlags::DEFAULT_OPEN } else { TreeNodeFlags::empty() });
        drop(_c);
        if !open { continue; }
        ui.indent_by(8.0);
        ui.text_disabled(format!("Goal: {}", stg.goal));
        for it in its { item(ui, st, d, b, it, s); }
        ui.dummy([0.0, 2.0]);
        ui.text_colored(SKY, "Upgrade materials");
        ui.same_line();
        ui.text_wrapped(&stg.stones);
        ui.unindent_by(8.0);
        ui.dummy([0.0, 8.0]);
    }
}

fn item(ui: &Ui, st: &mut UiState, d: &UiData, b: &Build, it: &Item, s: usize) {
    let _id = ui.push_id(format!("{}{}", it.name, s));
    let have = owned(d, &it.name);
    let replaced = it.temp.as_ref().is_some_and(|t| owned(d, t).is_some());
    let info = ids().get(it.name.as_str()).and_then(|&(raw, c, p)| items::info(raw, c, p));
    ui.dummy([0.0, 4.0]);
    let (glyph, col) = if replaced { ("\u{2713}", DIM) } else if have.is_some() { ("\u{2713}", GREEN) } else { ("\u{25c7}", GOLD) };
    ui.text_colored(col, format!("{glyph} {}", it.name));
    ui.same_line();
    ui.text_disabled(format!(" {}", it.kind));
    if let Some(t) = &it.temp {
        ui.same_line();
        ui.text_colored([0.87, 0.6, 0.42, 1.0], if replaced { format!("  done with it: you have {t}") } else { format!("  stopgap until {t}") });
    }
    ui.indent_by(22.0);
    ui.text_wrapped(&it.why);
    // Requirements against your stats (with talismans): two-handing counts Strength x1.5.
    let req: Option<Vec<(&str, u32)>> = info.as_ref().and_then(|x| {
        if let Some(w) = &x.weapon { return Some(["Str", "Dex", "Int", "Fai", "Arc"].into_iter().zip(w.req.iter().map(|v| *v as u32)).collect()); }
        x.spell.as_ref().map(|sp| ["Int", "Fai", "Arc"].into_iter().zip(sp.req.iter().map(|v| *v as u32)).collect())
    });
    if let Some(req) = req.filter(|r| r.iter().any(|(_, v)| *v > 0)) {
        let idx = |n: &str| ["Str", "Dex", "Int", "Fai", "Arc"].iter().position(|x| *x == n).unwrap();
        ui.text_disabled("Needs");
        for (n, v) in req.iter().filter(|(_, v)| *v > 0) {
            let mine = d.stats[idx(n)];
            let two = *n == "Str" && mine < *v && (mine as f32 * 1.5) as u32 >= *v;
            ui.same_line();
            ui.text_colored(if mine >= *v { GREEN } else if two { GOLD } else { RED }, format!("{n} {v}{}", if two { " (two-handed)" } else { "" }));
        }
    }
    // Weapons: upgrade target, stones for it, and attack rating with your stats.
    if let (Some(w), Some(up), false) = (info.as_ref().and_then(|x| x.weapon.as_ref()), it.up, replaced) {
        let max = w.rates.len().saturating_sub(1);
        let to = if max == 10 { ((up as f32) / 2.5).round() as usize } else { up }.min(max);
        let ar = |l: usize| items::attack(w, l, d.stats, false).iter().sum::<f32>();
        match have {
            Some(lv) if (lv as usize) < to && !replaced => {
                let cost = items::upgrade_cost(max, lv as usize, to);
                let mut txt = format!("Upgrade +{lv} \u{2192} +{to} ({:.0} \u{2192} {:.0} attack with your stats):", ar(lv as usize), ar(to));
                for (n, k) in &cost {
                    let h: u32 = d.items.iter().filter(|i| &*i.name == n).map(|i| i.qty).sum();
                    txt += &format!("  {k}\u{d7} {n} (have {h})");
                }
                ui.text_colored(GOLD, "\u{2191}");
                ui.same_line();
                ui.text_wrapped(txt);
            }
            Some(lv) => ui.text_colored(DIM, format!("+{lv}: on target for this stage ({:.0} attack)", ar(lv as usize))),
            None => ui.text_colored(DIM, format!("Aim for +{to} by the end of this stage: {:.0} attack with your stats", ar(to))),
        }
    }
    // Where to get it, with a waypoint.
    if have.is_none() && !replaced {
        ui.text_colored(SKY, "Where:");
        ui.same_line();
        ui.text_wrapped(&it.get);
        let place = it.at.as_deref().and_then(|a| crate::quests::find_place(&d.places, a));
        if let Some(pl) = place {
            if let Some(p) = pl.pos {
                if let Some(g) = nearest_grace(d, &p) { ui.text_disabled(format!("Nearest grace: {g}")); ui.same_line(); }
                let dist = d.player.filter(|me| me.world == p.world).map(|me| format!("  {}", dist_label(me.dist2d(&p)))).unwrap_or_default();
                if ui.small_button(format!("Set waypoint{dist}")) { st.waypoint = Some(Waypoint { label: format!("{}: {}", b.name, it.name), pos: p }); }
            }
        }
    }
    ui.unindent_by(22.0);
}

#[cfg(test)]
mod tests {
    #[test]
    fn build_data_is_consistent() {
        let db = super::db();
        assert_eq!(db.stage.len(), 5);
        assert!(db.build.len() >= 6);
        for b in &db.build {
            assert_eq!(b.stats.len(), db.stage.len(), "{}", b.id);
            assert_eq!(b.order.len(), 8, "{}", b.id);
            for it in &b.item {
                assert!(it.stage < db.stage.len(), "{} {}", b.id, it.name);
                if let Some(t) = &it.temp { assert!(b.item.iter().any(|x| &x.name == t), "{} {}", b.id, t); }
            }
            // Stage targets never go down.
            for w in b.stats.windows(2) { for k in 0..8 { assert!(w[1][k] >= w[0][k], "{} stat {k}", b.id); } }
        }
        assert!(super::ids().contains_key("Rivers of Blood"));
    }
}
