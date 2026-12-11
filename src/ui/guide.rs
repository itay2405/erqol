//! The guide: what to do next, and where. Follows your quests in the order you put them in,
//! detours through prerequisites ("needed for ..."), picks the best known location for a step,
//! and suggests the main story when you follow nothing.
use super::UiState;
use crate::{
    quests::{choices, Choice, QuestView},
    world::{GPos, UiData},
};

/// Main story chain, in the order the game allows it.
const MAIN: [&str; 7] = ["main_stormveil", "main_liurnia", "main_radahn", "main_capital", "main_giants", "main_farum", "main_ashen"];

pub struct Guide<'a> {
    pub quest: &'a QuestView,
    /// Quest that sent us here (prerequisite detour), if any.
    pub for_quest: Option<&'a QuestView>,
    pub step: String,
    /// Where to go: label and position. `ahead` = no location for this step; this is a later one.
    pub place: Option<(String, GPos)>,
    pub ahead: bool,
    pub warn: Option<String>,
    pub choice: Option<&'static Choice>,
    pub suggested: bool,
}

fn quest<'a>(d: &'a UiData, id: &str) -> Option<&'a QuestView> { d.quests.iter().find(|q| q.id == id) }

/// Resolve one quest to its next actionable step, following `requires` detours.
fn resolve<'a>(d: &'a UiData, q: &'a QuestView, for_quest: Option<&'a QuestView>, depth: u8) -> Option<Guide<'a>> {
    if q.ended.is_some() || q.complete() { return None; }
    let i = q.next_index()?;
    let st = &q.steps[i];
    if let Some(r) = st.requires.as_deref().and_then(|r| quest(d, r)).filter(|r| !r.complete() && r.ended.is_none()) {
        if depth < 8 { if let Some(g) = resolve(d, r, Some(for_quest.unwrap_or(q)), depth + 1) { return Some(g); } }
    }
    let (place, ahead) = match (st.at, st.at_label.as_ref()) {
        (Some(p), Some(l)) => (Some((l.clone(), p)), false),
        _ => match q.back.as_ref().and_then(|(n, at, p)| p.map(|p| (format!("{n} at {at}"), p))) {
            Some(b) => (Some(b), false),
            None => (q.steps[i..].iter().find_map(|s| s.at.zip(s.at_label.clone()).map(|(p, l)| (l, p))), true),
        },
    };
    let choice = choices().iter().find(|c| c.quest == q.id && c.step == i);
    Some(Guide { quest: q, for_quest, step: st.text.clone(), place: place.map(|(l, p)| (l, p)), ahead, warn: st.warn.clone(), choice, suggested: false })
}

/// Everything to show in the tracker, most important first.
pub fn plan<'a>(st: &UiState, d: &'a UiData) -> Vec<Guide<'a>> {
    let mut out: Vec<Guide> = st.tracked().iter().filter_map(|id| quest(d, id)).filter_map(|q| resolve(d, q, None, 0)).collect();
    if out.is_empty() {
        // Nothing followed: suggest the main story (Liurnia/Radahn are optional - skip them once past them).
        let next = MAIN.iter().filter_map(|id| quest(d, id)).find(|q| !q.complete() && !(matches!(q.id.as_str(), "main_liurnia" | "main_radahn") && quest(d, "main_capital").is_some_and(|c| c.done > 0)));
        if let Some(mut g) = next.and_then(|q| resolve(d, q, None, 0)) { g.suggested = true; out.push(g); }
    }
    out
}

/// Choices that would end `q` (made in game, or picked in your plan).
pub fn threats<'a>(st: &UiState, d: &UiData, q: &QuestView) -> Vec<(&'static Choice, usize, bool)> {
    let picks = st.plans();
    choices().iter().filter_map(|c| {
        let (i, made) = match d.choices_made.get(&c.id) { Some(&i) => (i, true), None => (*picks.get(&c.id)?, false) };
        c.option[i].ends.contains(&q.id).then_some((c, i, made))
    }).collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn main_chain_is_known() {
        let ids: Vec<String> = [include_str!("../../data/quests.toml"), include_str!("../../data/npcs.toml")].iter()
            .flat_map(|t| toml::from_str::<toml::Value>(t).unwrap()["quest"].as_array().unwrap().clone())
            .map(|q| q["id"].as_str().unwrap().to_string()).collect();
        for m in super::MAIN { assert!(ids.iter().any(|i| i == m), "{m}"); }
    }
}
