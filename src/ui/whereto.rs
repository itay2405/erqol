//! "Where to go": the regions of the Lands Between with the level they're usually played at, how much of
//! each you've found, and which fit your level now (the most common complaint: lost after Limgrave).
//! Levels follow the community's usual ranges (Fextralife, Twinfinite, Gamertweak), rounded.
use super::imgui::Ui;
use super::{dist_label, UiState, Waypoint, DIM, DONE, GOLD};
use crate::world::{Kind, Place, UiData};

/// Shown name, regions in data/grace_region.tsv it covers, level range (hi 0 = Shadow of the Erdtree).
const REGIONS: &[(&str, &[&str], u32, u32)] = &[
    ("Limgrave", &["Stranded Graveyard", "Limgrave"], 1, 20),
    ("Stormhill and Stormveil Castle", &["Stormhill", "Stormveil Castle"], 15, 35),
    ("Weeping Peninsula", &["Weeping Peninsula"], 15, 30),
    ("Siofra River", &["Siofra River"], 25, 45),
    ("Liurnia of the Lakes", &["Liurnia of the Lakes", "Moonlight Altar", "Bellum Highway", "Ruin-Strewn Precipice"], 30, 60),
    ("Academy of Raya Lucaria", &["Academy of Raya Lucaria"], 45, 60),
    ("Caelid", &["Caelid", "Swamp of Aeonia"], 40, 70),
    ("Ainsel River and Lake of Rot", &["Ainsel River", "Ainsel River Main", "Lake of Rot"], 50, 80),
    ("Greyoll's Dragonbarrow", &["Greyoll's Dragonbarrow"], 60, 80),
    ("Nokron, Eternal City", &["Nokron, Eternal City"], 60, 80),
    ("Altus Plateau", &["Altus Plateau", "Capital Outskirts"], 60, 90),
    ("Mt. Gelmir and Volcano Manor", &["Mt. Gelmir", "Volcano Manor"], 75, 100),
    ("Leyndell, Royal Capital", &["Leyndell, Royal Capital", "Subterranean Shunning-Grounds"], 85, 110),
    ("Deeproot Depths", &["Deeproot Depths"], 90, 110),
    ("Mountaintops of the Giants", &["Forbidden Lands", "Mountaintops of the Giants", "Flame Peak"], 95, 120),
    ("Consecrated Snowfield", &["Consecrated Snowfield"], 110, 130),
    ("Crumbling Farum Azula", &["Crumbling Farum Azula"], 115, 140),
    ("Miquella's Haligtree", &["Miquella's Haligtree", "Elphael, Brace of the Haligtree"], 120, 150),
    ("Mohgwyn Palace", &["Mohgwyn Palace"], 120, 150),
    ("Leyndell, Ashen Capital", &["Leyndell, Ashen Capital", "Stone Platform"], 125, 150),
    ("Gravesite Plain", &["Gravesite Plain", "Castle Ensis", "Belurat, Tower Settlement"], 150, 0),
    ("Scadu Altus and Shadow Keep", &["Scadu Altus", "Shadow Keep", "Shadow Keep, Church District", "Specimen Storehouse", "Rauh Base", "Ancient Ruins of Rauh", "Moorth Ruins"], 150, 0),
    ("Cerulean Coast and Jagged Peak", &["Cerulean Coast", "Foot of the Jagged Peak", "Jagged Peak", "Charo's Hidden Grave"], 150, 0),
    ("Abyssal Woods and Midra's Manse", &["Abyssal Woods", "Midra's Manse"], 150, 0),
    ("Stone Coffin Fissure and Enir-Ilim", &["Stone Coffin Fissure", "Scaduview", "Enir-Ilim"], 150, 0),
];

const RED: [f32; 4] = [0.95, 0.45, 0.35, 1.0];

#[derive(PartialEq, Clone, Copy)]
enum Fit { Done, Early, Now, Past }

fn fit(lvl: u32, lo: u32, hi: u32, found: usize, total: usize) -> Fit {
    if total > 0 && found == total { Fit::Done }
    else if lvl + 5 < lo { Fit::Early }
    else if hi != 0 && lvl > hi + 10 { Fit::Past }
    else { Fit::Now }
}

fn graces<'a>(d: &'a UiData, regs: &[&str]) -> Vec<&'a Place> {
    d.places.iter().filter(|p| p.kind == Kind::Grace && regs.iter().any(|r| *r == &*p.region)).collect()
}

/// Region you're in: the one of the nearest grace.
fn here(d: &UiData) -> Option<usize> {
    let me = d.player?;
    let g = d.places.iter().filter(|p| p.kind == Kind::Grace && !p.region.is_empty())
        .filter_map(|p| p.pos.filter(|q| q.world == me.world).map(|q| (q.dist2d(&me) + (q.y - me.y).abs() * 2.0, p)))
        .min_by(|a, b| a.0.total_cmp(&b.0))?.1;
    REGIONS.iter().position(|r| r.1.contains(&&*g.region))
}

pub fn tab(ui: &Ui, st: &mut UiState, d: &UiData) {
    let lvl: u32 = d.base.iter().sum::<u32>().saturating_sub(79);
    let dlc_ready = d.places.iter().any(|p| p.kind == Kind::Boss && p.done && p.id == 12050800);
    ui.text_colored(GOLD, format!("Level {lvl}"));
    ui.same_line();
    ui.text_disabled("Where people usually play at each level. Go = waypoint to the nearest grace you haven't found there.");
    if let Some(k) = here(d) {
        let (name, _, lo, hi) = REGIONS[k];
        let range = if hi == 0 { format!("{lo}+") } else { format!("{lo}-{hi}") };
        let (txt, col) = if lvl + 10 < lo { ("you're under-levelled here: enemies will hit very hard. The green regions below suit you better.", RED) }
            else if hi != 0 && lvl > hi + 15 { ("you out-level this region: it will be easy, the runes small.", DIM) }
            else { ("a good fit for your level.", [0.6, 0.85, 0.55, 1.0]) };
        ui.text(format!("You're in {name} (levels {range}):"));
        ui.same_line();
        ui.text_colored(col, txt);
    }
    let now: Vec<&str> = REGIONS.iter().filter(|r| {
        let g = graces(d, r.1);
        fit(lvl, r.2, r.3, g.iter().filter(|p| p.done).count(), g.len()) == Fit::Now && (r.3 != 0 || dlc_ready)
    }).map(|r| r.0).take(4).collect();
    if !now.is_empty() { ui.text_wrapped(format!("Good next areas: {}.", now.join(", "))); }
    ui.dummy([0.0, 6.0]);
    ui.child_window("where_list").build(|| {
        let mut last_dlc = false;
        // Columns sized to their content (the font is proportional).
        let c1 = REGIONS.iter().map(|r| ui.calc_text_size(r.0)[0]).fold(0.0, f32::max) + 18.0;
        let c2 = c1 + ui.calc_text_size("125-150")[0] + 16.0;
        let c3 = c2 + ui.calc_text_size("00/00 graces")[0] + 16.0;
        let c4 = c3 + ui.calc_text_size("below your level")[0] + 16.0;
        for (k, (name, regs, lo, hi)) in REGIONS.iter().enumerate() {
            let dlc = *hi == 0;
            if dlc && !last_dlc {
                ui.dummy([0.0, 6.0]);
                ui.text_colored(GOLD, "Shadow of the Erdtree");
                ui.same_line();
                ui.text_disabled(if dlc_ready { "(Scadutree Fragments count for more than levels here)" } else { "(enter from Mohg's arena after beating Mohg and Radahn)" });
                last_dlc = true;
            }
            let _id = ui.push_id_usize(k);
            let g = graces(d, regs);
            let found = g.iter().filter(|p| p.done).count();
            let f = fit(lvl, *lo, *hi, found, g.len());
            let (tag, col) = match f {
                Fit::Done => ("all graces found", DONE),
                Fit::Early => ("too early", RED),
                Fit::Past => ("below your level", DIM),
                Fit::Now => ("right for you", [0.6, 0.85, 0.55, 1.0]),
            };
            let x = ui.cursor_pos()[0];
            ui.text_colored(if f == Fit::Now { GOLD } else { [0.85, 0.82, 0.74, 1.0] }, name);
            ui.same_line_with_pos(x + c1);
            ui.text_disabled(if dlc { format!("{lo}+") } else { format!("{lo}-{hi}") });
            ui.same_line_with_pos(x + c2);
            ui.text_disabled(format!("{found}/{} graces", g.len()));
            ui.same_line_with_pos(x + c3);
            ui.text_colored(col, tag);
            // Waypoint: the nearest grace you haven't found yet (or the nearest one when all are found).
            let me = d.player;
            let pick = g.iter().filter(|p| p.pos.is_some()).min_by(|a, b| {
                let key = |p: &&&Place| (p.done as u8, me.zip(p.pos).filter(|(m, q)| m.world == q.world).map_or(f32::MAX, |(m, q)| m.dist2d(&q)));
                let (ka, kb) = (key(a), key(b));
                ka.0.cmp(&kb.0).then(ka.1.total_cmp(&kb.1))
            });
            if let Some(p) = pick {
                let pos = p.pos.unwrap();
                ui.same_line_with_pos(x + c4);
                let dist = me.filter(|m| m.world == pos.world).map(|m| format!(" {}", dist_label(m.dist2d(&pos)))).unwrap_or_default();
                if ui.small_button(format!("Go{dist}")) { st.waypoint = Some(Waypoint { label: format!("{name}: {}", p.name), pos }); }
                if ui.is_item_hovered() { ui.tooltip_text(format!("Waypoint to {}{}", p.name, if p.done { "" } else { " (not found yet)" })); }
            }
        }
        ui.dummy([0.0, 8.0]);
        let _c = ui.push_style_color(super::imgui::StyleColor::Text, DIM);
        ui.text_wrapped("Stuck on a boss? It's fine to leave and come back stronger: explore a green region, collect Golden Seeds and Sacred Tears (Collectibles), upgrade your weapon, and summon spirit ashes. Margit and the Tree Sentinel are early walls that most players return to later.");
    });
}

#[cfg(test)]
mod tests {
    #[test]
    fn regions_cover_grace_regions() {
        // Every region in the grace table belongs to one row (else its graces never show up).
        let all: std::collections::HashSet<&str> = include_str!("../../data/grace_region.tsv").lines().filter_map(|l| l.split_once('\t').map(|x| x.1)).collect();
        let missing: Vec<_> = all.iter().filter(|r| !matches!(**r, "Roundtable Hold") && !super::REGIONS.iter().any(|x| x.1.contains(r))).collect();
        assert!(missing.is_empty(), "{missing:?}");
    }
}
