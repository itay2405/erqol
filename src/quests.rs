//! Quest database (data/quests.toml, embedded) and progress evaluation against live game state.
//! Conditions: `boss:<GameAreaParam id>`, `grace:<Site of Grace name>`, `item:<item name>`,
//! `flag:<event flag>`, `manual`; alternatives separated by " | ".
use std::{collections::{HashMap, HashSet}, sync::{Mutex, OnceLock}};

use serde::Deserialize;

use crate::world::{GPos, Kind, Place};

#[derive(Deserialize)]
struct Db { quest: Vec<Quest> }

#[derive(Deserialize)]
struct Quest {
    id: String,
    name: String,
    kind: String,
    region: String,
    #[serde(default)]
    summary: String,
    /// Condition that marks the quest as taken before any step is done.
    #[serde(default)]
    start: String,
    /// Character to go back to between steps, and where they wait.
    #[serde(default)]
    npc: String,
    #[serde(default)]
    npc_at: String,
    step: Vec<Step>,
}

#[derive(Deserialize)]
struct Step {
    text: String,
    #[serde(default)]
    at: String,
    #[serde(default = "manual")]
    done: String,
    /// Where the quest's NPC waits once this step is done.
    #[serde(default)]
    npc_at: String,
}
fn manual() -> String { "manual".into() }

#[derive(Clone)]
pub struct StepView {
    pub key: String,
    pub text: String,
    pub done: bool,
    /// Completed by game state (not a manual tick or inference).
    pub auto: bool,
    pub at_label: Option<String>,
    pub at: Option<GPos>,
}

#[derive(Clone)]
pub struct QuestView {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub region: String,
    pub summary: String,
    pub steps: Vec<StepView>,
    pub done: usize,
    /// Taken: the start condition holds or any step is done.
    pub started: bool,
    /// "Go back to <npc>": who, label of where, position (taken, unfinished NPC questlines only,
    /// and only when the next step isn't already there).
    pub back: Option<(String, String, Option<GPos>)>,
}

impl QuestView {
    pub fn complete(&self) -> bool { self.done == self.steps.len() }
    pub fn next(&self) -> Option<&StepView> { self.steps.iter().find(|s| !s.done) }
}

fn db() -> &'static Db {
    static DB: OnceLock<Db> = OnceLock::new();
    DB.get_or_init(|| toml::from_str(include_str!("../data/quests.toml")).unwrap_or_else(|e| {
        crate::log!("[quests] data/quests.toml invalid: {e}");
        Db { quest: vec![] }
    }))
}

// ---- manual ticks, persisted per character -------------------------------------------------
static TICKS: Mutex<Option<HashMap<String, HashSet<String>>>> = Mutex::new(None);

fn ticks_path() -> std::path::PathBuf { crate::DIR.get().cloned().unwrap_or_default().join("erqol_progress.toml") }

fn load_ticks() -> HashMap<String, HashSet<String>> {
    std::fs::read_to_string(ticks_path()).ok().and_then(|s| toml::from_str(&s).ok()).unwrap_or_default()
}

pub fn toggle_tick(char_name: &str, key: &str) {
    let mut g = TICKS.lock().unwrap();
    let t = g.get_or_insert_with(load_ticks);
    let set = t.entry(char_name.to_string()).or_default();
    if !set.remove(key) { set.insert(key.to_string()); }
    if let Ok(s) = toml::to_string(&*t) { let _ = std::fs::write(ticks_path(), s); }
}

fn ticked(char_name: &str) -> HashSet<String> {
    let mut g = TICKS.lock().unwrap();
    g.get_or_insert_with(load_ticks).get(char_name).cloned().unwrap_or_default()
}

// ---- evaluation ----------------------------------------------------------------------------
fn find_place<'a>(places: &'a [Place], spec: &str) -> Option<&'a Place> {
    let (k, v) = spec.split_once(':')?;
    match k.trim() {
        "boss" => v.trim().parse::<u32>().ok().and_then(|id| places.iter().find(|p| p.kind == Kind::Boss && p.id == id)),
        "grace" => places.iter().find(|p| p.kind == Kind::Grace && p.name.eq_ignore_ascii_case(v.trim())),
        _ => None,
    }
}

/// Returns Some(done) for automatic conditions, None for manual-only ones.
fn cond(places: &[Place], has_item: &dyn Fn(&str) -> bool, spec: &str, unresolved: &mut Vec<String>) -> Option<bool> {
    let mut any_auto = false;
    let mut result = false;
    for alt in spec.split(" | ") {
        let alt = alt.trim();
        if alt == "manual" { continue; }
        let Some((k, v)) = alt.split_once(':') else { continue };
        let v = v.trim();
        let r = match k.trim() {
            "item" => Some(has_item(&v.to_lowercase())),
            "flag" => v.parse().ok().map(crate::world::flag),
            "boss" | "grace" => match find_place(places, alt) {
                Some(p) => Some(p.done),
                None => { unresolved.push(alt.to_string()); None }
            },
            _ => { unresolved.push(alt.to_string()); None }
        };
        if let Some(r) = r { any_auto = true; result |= r; }
    }
    any_auto.then_some(result)
}

pub fn evaluate(places: &[Place], has_item: &dyn Fn(&str) -> bool, char_name: &str) -> (Vec<QuestView>, Vec<String>) {
    let ticks = ticked(char_name);
    let mut unresolved = vec![];
    let mut out = vec![];
    for q in &db().quest {
        let mut steps: Vec<StepView> = q.step.iter().enumerate().map(|(i, s)| {
            let key = format!("{}#{}", q.id, i);
            let auto = cond(places, has_item, &s.done, &mut unresolved);
            let manual = ticks.contains(&key);
            let at = (!s.at.is_empty()).then(|| find_place(places, &s.at)).flatten();
            if !s.at.is_empty() && at.is_none() { unresolved.push(s.at.clone()); }
            StepView {
                key, text: s.text.clone(),
                done: auto == Some(true) || manual,
                auto: auto == Some(true),
                at_label: at.map(|p| if p.region.is_empty() { p.name.clone() } else { format!("{} - {}", p.region, p.name) }),
                at: at.and_then(|p| p.pos),
            }
        }).collect();
        // Progress is monotonic: anything before a completed step is done too.
        if let Some(last) = steps.iter().rposition(|s| s.done) {
            for s in &mut steps[..last] { s.done = true; }
        }
        let done = steps.iter().filter(|s| s.done).count();
        let started = done > 0 || (!q.start.is_empty() && cond(places, has_item, &q.start, &mut unresolved) == Some(true));
        let back = (!q.npc.is_empty() && started && done < steps.len()).then(|| {
            let last = steps.iter().rposition(|s| s.done);
            let spec = last.and_then(|l| q.step[..=l].iter().rev().find(|s| !s.npc_at.is_empty())).map(|s| &s.npc_at).unwrap_or(&q.npc_at);
            let p = find_place(places, spec)?;
            let next_at = steps.iter().find(|s| !s.done).and_then(|s| s.at);
            if let (Some(n), Some(pos)) = (next_at, p.pos) { if n.dist2d(&pos) < 150.0 { return None; } }
            Some((q.npc.clone(), p.name.clone(), p.pos))
        }).flatten();
        out.push(QuestView { id: q.id.clone(), name: q.name.clone(), kind: q.kind.clone(), region: q.region.clone(), summary: q.summary.clone(), steps, done, started, back });
    }
    unresolved.sort();
    unresolved.dedup();
    (out, unresolved)
}

