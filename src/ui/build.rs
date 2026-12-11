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
struct Build {
    id: String,
    name: String,
    spec: String,
    style: String,
    #[serde(rename = "final")]
    fin: [u32; 8],
    items: Vec<String>,
    #[serde(default)]
    temp: Vec<String>,
}

#[derive(Deserialize)]
struct Db { stage: Vec<Stage>, build: Vec<Build> }

fn db() -> &'static Db {
    static DB: OnceLock<Db> = OnceLock::new();
    DB.get_or_init(|| toml::from_str(include_str!("../../data/builds.toml")).unwrap_or(Db { stage: vec![], build: vec![] }))
}

/// What the validator worked out for each build item (data/build_items.tsv, tools/mapx/validate_builds.py).
struct Info { kind: &'static str, stage: usize, at: &'static str, get: &'static str, req: [u32; 5] }

fn infos() -> &'static HashMap<&'static str, Info> {
    static I: OnceLock<HashMap<&'static str, Info>> = OnceLock::new();
    I.get_or_init(|| include_str!("../../data/build_items.tsv").lines().filter_map(|l| {
        let f: Vec<&str> = l.split('\t').collect();
        if f.len() < 10 { return None; }
        let mut req = [0; 5];
        for k in 0..5 { req[k] = f[5 + k].parse().ok()?; }
        Some((f[0], Info { kind: f[1], stage: f[2].parse().ok()?, at: f[3], get: f[4], req }))
    }).collect())
}

/// One entry of a build's gear: `raw` keys the data ("Name@3" pins a stage), `name` is the item's name.
struct Gear { raw: &'static str, name: &'static str, temp: bool, info: &'static Info }

fn gear(b: &'static Build) -> Vec<Gear> {
    b.items.iter().map(|r| (r, false)).chain(b.temp.iter().map(|r| (r, true)))
        .filter_map(|(r, temp)| Some(Gear { raw: r, name: r.split('@').next().unwrap_or(r), temp, info: infos().get(r.as_str())? }))
        .collect()
}

/// A weapon or catalyst stopgap is done with once you hold the build's own weapon or catalyst of the same kind.
fn role(kind: &str) -> &str { if kind == "Catalyst" { "Catalyst" } else if kind == "Weapon" { "Weapon" } else { kind } }
fn replacement(g: &[Gear], t: &Gear) -> Option<&'static str> {
    g.iter().filter(|x| !x.temp && role(x.info.kind) == role(t.info.kind)).min_by_key(|x| x.info.stage).map(|x| x.name)
}

/// Stat targets per stage: rising from 10 toward the build's final spread (by the usual level of each
/// stage), never below the requirements of the gear you'd be using by then. Strength counts two-handed
/// (x1.5) when the build's final Strength is lower than a weapon wants.
fn targets(b: &'static Build) -> Vec<[u32; 8]> {
    const FRAC: [f32; 6] = [0.3, 0.55, 0.75, 0.9, 1.0, 1.0];
    let g = gear(b);
    let n = db().stage.len();
    let mut out: Vec<[u32; 8]> = Vec::with_capacity(n);
    for s in 0..n {
        let mut t = [0u32; 8];
        for k in 0..8 {
            let base = b.fin[k].min(10) as f32;
            t[k] = (base + (b.fin[k] as f32 - base) * FRAC[s.min(5)]).round() as u32;
        }
        for x in &g {
            // Stopgaps only count until their replacement's stage.
            let live = x.info.stage <= s && (!x.temp || replacement(&g, x).and_then(|r| g.iter().find(|y| y.name == r)).map_or(true, |r| r.info.stage > s));
            if !live { continue; }
            for (k, &r) in x.info.req.iter().enumerate() {
                let r = if k == 0 && r > b.fin[3] { (r as f32 / 1.5).ceil() as u32 } else { r };
                t[3 + k] = t[3 + k].max(r.min(b.fin[3 + k]));
            }
        }
        if let Some(p) = out.last() { for k in 0..8 { t[k] = t[k].max(p[k]); } }
        out.push(t);
    }
    out
}

/// Item name -> (raw item id, category, param id), from data/build_ids.tsv (tools/mapx/validate_builds.py).
fn ids() -> &'static HashMap<&'static str, (u32, C, u32)> {
    static IDS: OnceLock<HashMap<&'static str, (u32, C, u32)>> = OnceLock::new();
    IDS.get_or_init(|| include_str!("../../data/build_ids.tsv").lines().filter_map(|l| {
        let mut f = l.split('\t');
        let (n, k, id) = (f.next()?, f.next()?, f.next()?.parse::<u32>().ok()?);
        Some((n, match k {
            "weapon" => (id, C::Weapon, id),
            "talisman" => (0x2000_0000 | id, C::Accessory, id),
            "gem" => (0x8000_0000 | id, C::Gem, id),
            _ => (0x4000_0000 | id, C::Goods, id),
        }))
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
fn handled(d: &UiData, g: &[Gear], it: &Gear) -> bool {
    owned(d, it.name).is_some() || (it.temp && replacement(g, it).is_some_and(|r| owned(d, r).is_some()))
}

/// The stage you're at: the first one with stats below target or its gear not in hand yet.
fn current(d: &UiData, b: &'static Build, t: &[[u32; 8]]) -> usize {
    let n = db().stage.len();
    let g = gear(b);
    (0..n).find(|&s| (0..8).any(|k| d.base[k] < t[s][k]) || g.iter().any(|it| it.info.stage == s && !handled(d, &g, it))).unwrap_or(n - 1)
}

/// Which attribute to level next: Vigor while it's short of the stage target and under 40 (dying in two
/// hits stalls any build), then the one furthest behind its target.
fn next_stat(d: &UiData, tgt: &[u32; 8]) -> Option<usize> {
    if d.base[0] < tgt[0] && d.base[0] < 40 { return Some(0); }
    (0..8).filter(|&k| d.base[k] < tgt[k]).max_by_key(|&k| (tgt[k] - d.base[k], std::cmp::Reverse(k)))
}

const SPECS: [&str; 5] = ["Strength", "Dexterity", "Intelligence", "Faith", "Arcane"];
const UPGRADE: [usize; 6] = [6, 12, 18, 22, 25, 25];

#[derive(Default)]
pub struct BuildState { view: Option<String>, picking: bool, spec: usize }

pub fn tab(ui: &Ui, st: &mut UiState, d: &UiData) {
    let db = db();
    if db.build.is_empty() { ui.text_disabled("No build data."); return; }
    if let Some(v) = super::DEV_BUILD.lock().unwrap().take() {
        match v.parse::<usize>() {
            Ok(n) => { st.build.picking = true; st.build.spec = n.min(4); }
            Err(_) => { st.build.picking = false; choose(&d.char_name, &v); st.build.view = Some(v); }
        }
    }
    let saved = chosen(&d.char_name);
    let pick = st.build.view.clone().or(saved);
    let b = pick.as_deref().and_then(|id| db.build.iter().find(|b| b.id == id));
    match b {
        Some(b) if !st.build.picking => {
            if ui.small_button("\u{25c0} All builds") {
                st.build.picking = true;
                st.build.spec = SPECS.iter().position(|s| *s == b.spec).unwrap_or(0);
            }
            ui.same_line();
            ui.text_disabled(format!("{} meta builds to choose from", db.build.len()));
            let t = targets(b);
            let cur = current(d, b, &t);
            ui.dummy([0.0, 4.0]);
            let h = ui.content_region_avail()[1];
            let lw = (ui.content_region_avail()[0] * 0.34).max(330.0);
            ui.child_window("build_side").size([lw, h]).build(|| side(ui, d, b, &t, cur));
            ui.same_line_with_spacing(0.0, 14.0);
            ui.child_window("build_path").size([0.0, h]).build(|| path(ui, st, d, b, cur));
        }
        _ => picker(ui, st, d, b.map(|b| b.id.as_str())),
    }
}

fn picker(ui: &Ui, st: &mut UiState, d: &UiData, cur: Option<&str>) {
    let db = db();
    ui.text_colored(GOLD, "Pick a build");
    ui.same_line();
    ui.text_disabled("(meta builds from the community's lists, by main attribute)");
    ui.text_wrapped("It plans your character through the game: which attribute to level next, what to pick up and where (with a waypoint), what to upgrade, and which weapons to use until the build's own gear is in your hands.");
    ui.dummy([0.0, 4.0]);
    for (k, s) in SPECS.iter().enumerate() {
        if k > 0 { ui.same_line_with_spacing(0.0, 2.0); }
        let n = db.build.iter().filter(|b| b.spec == *s).count();
        let on = st.build.spec == k;
        let _c = on.then(|| (ui.push_style_color(super::imgui::StyleColor::Button, [0.46, 0.38, 0.23, 1.0]), ui.push_style_color(super::imgui::StyleColor::Text, [1.0, 0.95, 0.85, 1.0])));
        if ui.button(format!("{s} ({n})##spec{k}")) { st.build.spec = k; }
    }
    if cur.is_some() {
        ui.same_line_with_spacing(0.0, 16.0);
        if ui.button("Back to my build") { st.build.picking = false; }
    }
    ui.dummy([0.0, 6.0]);
    ui.child_window("build_cards").build(|| {
        let gap = 10.0;
        let ch = 112.0;
        let cw = ((ui.content_region_avail()[0] - 2.0 * gap) / 3.0).floor();
        let list: Vec<&Build> = db.build.iter().filter(|b| b.spec == SPECS[st.build.spec.min(4)]).collect();
        for (k, b) in list.iter().enumerate() {
            if k % 3 != 0 { ui.same_line_with_spacing(0.0, gap); }
            let p = ui.cursor_screen_pos();
            if ui.invisible_button(format!("##card{}", b.id), [cw, ch]) {
                st.build.view = Some(b.id.clone());
                st.build.picking = false;
                choose(&d.char_name, &b.id);
            }
            let hov = ui.is_item_hovered();
            let mine = cur == Some(b.id.as_str());
            let dl = ui.get_window_draw_list();
            dl.add_rect(p, [p[0] + cw, p[1] + ch], hud::c([40, 34, 24], 0.95)).filled(true).rounding(6.0).build();
            dl.add_rect(p, [p[0] + cw, p[1] + ch], hud::c(if hov || mine { hud::GOLD } else { hud::RULE }, if hov || mine { 1.0 } else { 0.5 })).rounding(6.0).thickness(if mine { 2.0 } else { 1.2 }).build();
            let lh = ui.text_line_height();
            let main = b.items.first().map(|s| s.split('@').next().unwrap_or(s)).unwrap_or("");
            let dlc = b.items.first().and_then(|r| infos().get(r.as_str())).is_some_and(|i| i.stage == 5);
            hud::text(&dl, [p[0] + 12.0, p[1] + 8.0], hud::GOLD, 1.0, &b.name);
            if mine { let w = ui.calc_text_size("current")[0]; hud::text(&dl, [p[0] + cw - w - 10.0, p[1] + 8.0], hud::DIM, 1.0, "current"); }
            hud::text(&dl, [p[0] + 12.0, p[1] + 8.0 + lh], hud::DIM, 1.0, &format!("{main}{}", if dlc { "  \u{b7}  Shadow of the Erdtree" } else { "" }));
            let lines = hud::wrap_px(ui, &b.style, cw - 24.0);
            for (j, l) in lines.iter().take(3).enumerate() {
                let l = if j == 2 && lines.len() > 3 { format!("{}...", l.trim_end()) } else { l.to_string() };
                hud::text(&dl, [p[0] + 12.0, p[1] + 14.0 + lh * (2 + j) as f32], hud::TEXT, 1.0, &l);
            }
            if hov {
                ui.tooltip(|| {
                    let _w = ui.push_text_wrap_pos_with_pos(ui.calc_text_size("M")[0] * 34.0);
                    ui.text_colored(GOLD, &b.name);
                    ui.text(&b.style);
                    ui.text_disabled(format!("Final: level {}", b.fin.iter().sum::<u32>().saturating_sub(79)));
                });
            }
            if k % 3 == 2 { ui.dummy([0.0, gap - 8.0]); }
        }
    });
}

fn side(ui: &Ui, d: &UiData, b: &'static Build, t: &[[u32; 8]], cur: usize) {
    ui.text_colored(GOLD, format!("{}  \u{b7}  {}", b.name, b.spec));
    ui.text_wrapped(&b.style);
    ui.dummy([0.0, 6.0]);
    let tgt = t[cur];
    let fin = b.fin;
    let next = next_stat(d, &tgt);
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
    let _c = ui.push_style_color(super::imgui::StyleColor::Text, DIM);
    ui.text_wrapped("Stage targets rise toward the final spread and never sit below what the gear of that stage needs (Strength may count two-handed, x1.5). Vigor first if you keep dying in one or two hits: 40 by mid-game, 60 by the end.");
    ui.text_wrapped("Wrong stats? Respec with a Larval Tear: Rennala (Raya Lucaria Academy, after her fight) or Tools > Rebirth in this mod.");
}

fn path(ui: &Ui, st: &mut UiState, d: &UiData, b: &'static Build, cur: usize) {
    let db = db();
    let g = gear(b);
    for (s, stg) in db.stage.iter().enumerate() {
        let its: Vec<&Gear> = g.iter().filter(|i| i.info.stage == s).collect();
        let done = s < cur;
        let label = format!("{} {}  \u{b7}  {}{}###stage{s}", if done { "\u{2713}" } else if s == cur { "\u{25c6}" } else { "\u{25c7}" }, stg.name, stg.level, if s == cur { "   (you are here)" } else { "" });
        let _c = ui.push_style_color(super::imgui::StyleColor::Text, if s == cur { GOLD } else if done { DONE } else { [0.85, 0.82, 0.74, 1.0] });
        let open = ui.collapsing_header(&label, if s == cur { TreeNodeFlags::DEFAULT_OPEN } else { TreeNodeFlags::empty() });
        drop(_c);
        if !open { continue; }
        ui.indent_by(8.0);
        ui.text_disabled(format!("Goal: {}", stg.goal));
        if its.is_empty() { ui.text_disabled("Nothing new for this build here: level up and upgrade what you have."); }
        for it in its { item(ui, st, d, b, &g, it, s); }
        ui.dummy([0.0, 2.0]);
        ui.text_colored(SKY, "Upgrade materials");
        ui.same_line();
        ui.text_wrapped(&stg.stones);
        ui.unindent_by(8.0);
        ui.dummy([0.0, 8.0]);
    }
}

fn item(ui: &Ui, st: &mut UiState, d: &UiData, b: &Build, g: &[Gear], it: &Gear, s: usize) {
    let _id = ui.push_id(it.raw);
    let have = owned(d, it.name);
    let by = if it.temp { replacement(g, it) } else { None };
    let replaced = by.is_some_and(|r| owned(d, r).is_some());
    let info = ids().get(it.name).and_then(|&(raw, c, p)| items::info(raw, c, p));
    ui.dummy([0.0, 4.0]);
    let (glyph, col) = if replaced { ("\u{2713}", DIM) } else if have.is_some() { ("\u{2713}", GREEN) } else { ("\u{25c7}", GOLD) };
    ui.text_colored(col, format!("{glyph} {}", it.name));
    ui.same_line();
    ui.text_disabled(format!(" {}", it.info.kind));
    if it.temp {
        ui.same_line();
        let txt = match by { Some(r) if replaced => format!("  done with it: you have {r}"), Some(r) => format!("  stopgap until {r}"), None => "  stopgap".into() };
        ui.text_colored([0.87, 0.6, 0.42, 1.0], txt);
    }
    ui.indent_by(22.0);
    // Requirements against your stats (with talismans): two-handing counts Strength x1.5.
    if it.info.req.iter().any(|v| *v > 0) && !replaced {
        ui.text_disabled("Needs");
        for (k, n) in ["Str", "Dex", "Int", "Fai", "Arc"].iter().enumerate() {
            let v = it.info.req[k];
            if v == 0 { continue; }
            let mine = d.stats[k];
            let two = k == 0 && mine < v && (mine as f32 * 1.5) as u32 >= v;
            ui.same_line();
            ui.text_colored(if mine >= v { GREEN } else if two { GOLD } else { RED }, format!("{n} {v}{}", if two { " (two-handed)" } else { "" }));
        }
    }
    // Weapons: upgrade target, stones for it, and attack rating with your stats.
    if let (Some(w), false) = (info.as_ref().and_then(|x| x.weapon.as_ref()), replaced) {
        let up = UPGRADE[s.min(5)];
        let max = w.rates.len().saturating_sub(1);
        let to = if max == 10 { ((up as f32) / 2.5).round() as usize } else { up }.min(max);
        let ar = |l: usize| items::attack(w, l, d.stats, false).iter().sum::<f32>();
        match have {
            Some(lv) if (lv as usize) < to => {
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
        ui.text_wrapped(it.info.get);
        let place = (!it.info.at.is_empty()).then(|| crate::quests::find_place(&d.places, it.info.at)).flatten();
        if let Some(p) = place.and_then(|pl| pl.pos) {
            if let Some(g) = nearest_grace(d, &p) { ui.text_disabled(format!("Nearest grace: {g}")); ui.same_line(); }
            let dist = d.player.filter(|me| me.world == p.world).map(|me| format!("  {}", dist_label(me.dist2d(&p)))).unwrap_or_default();
            if ui.small_button(format!("Set waypoint{dist}")) { st.waypoint = Some(Waypoint { label: format!("{}: {}", b.name, it.name), pos: p }); }
        }
    }
    ui.unindent_by(22.0);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn build_data_is_consistent() {
        let db = db();
        assert_eq!(db.stage.len(), 6);
        for s in SPECS { assert!(db.build.iter().filter(|b| b.spec == s).count() >= 20, "{s}"); }
        for b in &db.build {
            assert!(SPECS.contains(&b.spec.as_str()), "{}", b.id);
            // Every item resolves to a stage, a kind and a source.
            assert_eq!(gear(b).len(), b.items.len() + b.temp.len(), "{}: missing build_items rows", b.id);
            for g in gear(b) { assert!(g.info.stage < db.stage.len() && !g.info.get.is_empty(), "{} {}", b.id, g.name); }
            let t = targets(b);
            // Targets never go down and end at the final spread.
            for w in t.windows(2) { for k in 0..8 { assert!(w[1][k] >= w[0][k], "{} stat {k}", b.id); } }
            assert_eq!(t[t.len() - 1], b.fin, "{}", b.id);
        }
        assert!(ids().contains_key("Rivers of Blood"));
        assert!(ids().contains_key("Ash of War: Lion's Claw"));
    }
}
