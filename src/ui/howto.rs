//! How to get any item: bosses, merchants, Enia's remembrance trades, quests and enemy drops, generated
//! from the game's item lots and shops with community row names (tools/mapx/acquire.py).
use std::sync::OnceLock;

use super::imgui::Ui;
use super::{dist_label, UiState, Waypoint, GOLD};
use crate::world::UiData;

const SKY: [f32; 4] = [0.59, 0.75, 0.9, 1.0];
const STAGES: [&str; 6] = ["Limgrave", "Liurnia / Caelid", "Altus / Mt. Gelmir", "Leyndell / Mountaintops", "Endgame", "Shadow of the Erdtree"];

/// (name, stage, waypoint spec, text) per item.
fn rows() -> &'static Vec<(&'static str, Option<usize>, &'static str, &'static str)> {
    static R: OnceLock<Vec<(&'static str, Option<usize>, &'static str, &'static str)>> = OnceLock::new();
    R.get_or_init(|| include_str!("../../data/acquire.tsv").lines().filter_map(|l| {
        let f: Vec<&str> = l.split('\t').collect();
        (f.len() == 4 && !f[3].is_empty()).then(|| (f[0], f[1].parse().ok(), f[2], f[3]))
    }).collect())
}

/// Returns whether anything matched.
pub fn section(ui: &Ui, st: &mut UiState, d: &UiData, q: &str) -> bool {
    let words: Vec<String> = q.split_whitespace().map(|w| w.to_lowercase()).collect();
    let mut hits: Vec<_> = rows().iter().filter(|r| { let n = r.0.to_lowercase(); words.iter().all(|w| n.contains(w.as_str())) }).collect();
    if hits.is_empty() { return false; }
    // Exact and shorter names first ("Moonveil" before "Moonveil Helm"-like matches).
    let ql = q.trim().to_lowercase();
    hits.sort_by_key(|r| (r.0.to_lowercase() != ql, r.0.len()));
    ui.text_colored(GOLD, "How to get it");
    const MAX: usize = 8;
    for (k, (name, stage, at, text)) in hits.iter().take(MAX).enumerate() {
        let _id = ui.push_id_usize(k);
        ui.text_colored([0.85, 0.82, 0.74, 1.0], name);
        if let Some(s) = stage { ui.same_line(); ui.text_disabled(format!("  {}", STAGES[(*s).min(5)])); }
        ui.indent_by(14.0);
        ui.text_wrapped(text);
        if !at.is_empty() {
            if let Some(pos) = crate::quests::find_place(&d.places, at).and_then(|p| p.pos) {
                let dist = d.player.filter(|m| m.world == pos.world).map(|m| format!("  {}", dist_label(m.dist2d(&pos)))).unwrap_or_default();
                ui.text_colored(SKY, "\u{25b8}");
                ui.same_line();
                if ui.small_button(format!("Set waypoint{dist}")) { st.waypoint = Some(Waypoint { label: name.to_string(), pos }); }
            }
        }
        ui.unindent_by(14.0);
    }
    if hits.len() > MAX { ui.text_disabled(format!("{} more: type more of the name.", hits.len() - MAX)); }
    ui.dummy([0.0, 6.0]);
    true
}

#[cfg(test)]
mod tests {
    #[test]
    fn known_sources() {
        let r = super::rows();
        let get = |n: &str| r.iter().find(|x| x.0 == n).map(|x| x.3).unwrap_or("");
        assert!(get("Moonveil").contains("Magma Wyrm"));
        assert!(get("Hand of Malenia").contains("Enia"));
        assert!(r.len() > 2000);
    }
}
