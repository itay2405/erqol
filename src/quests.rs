//! Quest database (data/quests.toml + data/npcs.toml, embedded) and progress evaluation against live game state.
//! Conditions: `boss:<GameAreaParam id>`, `grace:<Site of Grace name>`, `item:<item name>`,
//! `flag:<event flag>`, `talk:<script id prefix>` (you talked to that NPC, see talk.rs), `manual`;
//! alternatives separated by " | ". Choices (split points) live in [[choice]] blocks.
use std::{collections::{HashMap, HashSet}, sync::{Mutex, OnceLock}};

use serde::Deserialize;

use crate::world::{GPos, Kind, Place};

#[derive(Deserialize)]
struct Db { quest: Vec<Quest>, #[serde(default)] choice: Vec<Choice> }

/// A split point: the player picks one option; some options end other questlines.
#[derive(Deserialize, Clone)]
pub struct Choice {
    pub id: String,
    /// Quest and step index where the choice comes up (shown while that step is next).
    pub quest: String,
    pub step: usize,
    pub question: String,
    /// Warn before the choice: when this condition holds (e.g. you carry the item)...
    #[serde(default)]
    pub alert: String,
    /// ...or when you come within `radius` metres of this place.
    #[serde(default)]
    pub near: String,
    #[serde(default = "radius")]
    pub radius: f32,
    /// Warn even if the player hasn't started that questline (the action locks out its start).
    #[serde(default)]
    pub always: bool,
    /// Only warn once this condition holds (e.g. the boss before the point of no return is dead).
    #[serde(default)]
    pub when: String,
    /// No warning once this holds (the moment has passed or it no longer matters).
    #[serde(default)]
    pub unless: String,
    pub option: Vec<ChoiceOption>,
}
fn radius() -> f32 { 200.0 }

/// A choice to warn about right now's inputs: alert condition holds, and the near place's position.
#[derive(Clone)]
/// `near`: spot and its map area; a spot inside a dungeon only counts from inside that dungeon.
pub struct Alert { pub id: String, pub cond: bool, pub near: Vec<(GPos, u8)> }

#[derive(Deserialize, Clone)]
pub struct ChoiceOption {
    pub label: String,
    pub result: String,
    /// Questlines this option ends.
    #[serde(default)]
    pub ends: Vec<String>,
    /// Condition that shows the player already made this choice in game.
    #[serde(default)]
    pub detect: String,
}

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
    /// Condition that means the questline is over without finishing (NPC dead, refused...).
    #[serde(default)]
    fail: String,
    /// Shown with the quest (e.g. "only one ending per playthrough").
    #[serde(default)]
    note: String,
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
    /// Quest that must be finished before this step can be done (the guide follows it first).
    #[serde(default)]
    requires: String,
    /// Warning shown while this step is next (points of no return, lock-outs).
    #[serde(default)]
    warn: String,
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
    pub requires: Option<String>,
    pub warn: Option<String>,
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
    /// The questline ended without finishing (fail condition, or a choice that ends it).
    pub ended: Option<String>,
    pub note: String,
}

impl QuestView {
    pub fn complete(&self) -> bool { self.done == self.steps.len() }
    pub fn next(&self) -> Option<&StepView> { if self.ended.is_some() { None } else { self.steps.iter().find(|s| !s.done) } }
    pub fn next_index(&self) -> Option<usize> { self.steps.iter().position(|s| !s.done) }
}

const FILES: [(&str, &str); 2] = [("quests.toml", include_str!("../data/quests.toml")), ("npcs.toml", include_str!("../data/npcs.toml"))];

fn load() -> Result<Db, String> {
    let mut db = Db { quest: vec![], choice: vec![] };
    for (name, text) in FILES {
        let d: Db = toml::from_str(text).map_err(|e| format!("data/{name} invalid: {e}"))?;
        db.quest.extend(d.quest);
        db.choice.extend(d.choice);
    }
    Ok(db)
}

fn db() -> &'static Db {
    static DB: OnceLock<Db> = OnceLock::new();
    DB.get_or_init(|| load().unwrap_or_else(|e| {
        crate::log!("[quests] {e}");
        Db { quest: vec![], choice: vec![] }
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
pub fn find_place<'a>(places: &'a [Place], spec: &str) -> Option<&'a Place> {
    let (k, v) = spec.split_once(':')?;
    match k.trim() {
        "boss" => v.trim().parse::<u32>().ok().and_then(|id| places.iter().find(|p| p.kind == Kind::Boss && p.id == id)),
        "grace" => places.iter().find(|p| p.kind == Kind::Grace && p.name.eq_ignore_ascii_case(v.trim())),
        // shortcut: first spot not picked up yet, not the nearest; fine for unique quest items.
        "item" => places.iter().filter(|p| p.kind == Kind::Item && p.name.eq_ignore_ascii_case(v.trim())).min_by_key(|p| p.done),
        _ => None,
    }
}

/// `pos:area,gx,gz,x,y,z`: an open-world spot in map-tile coordinates (for triggers no grace or boss sits near).
fn pos_spec(spec: &str) -> Option<(GPos, u8)> {
    let v: Vec<f32> = spec.trim().strip_prefix("pos:")?.split(',').map(|s| s.trim().parse().ok()).collect::<Option<_>>()?;
    let [a, gx, gz, x, y, z] = v[..] else { return None };
    Some((GPos { world: a as u8, x: gx * 256.0 + x, y, z: gz * 256.0 + z }, a as u8))
}

/// Returns Some(done) for automatic conditions, None for manual-only ones.
pub fn choices() -> &'static [Choice] { &db().choice }

fn cond(places: &[Place], has_item: &dyn Fn(&str) -> bool, char_name: &str, spec: &str, unresolved: &mut Vec<String>) -> Option<bool> {
    let mut any_auto = false;
    let mut result = false;
    // " | " separates alternatives; " & " joins parts that must all hold.
    for alt in spec.split(" | ") {
        let (mut all, mut any) = (true, false);
        for part in alt.split(" & ") {
            if let Some(r) = cond1(places, has_item, char_name, part.trim(), unresolved) { any = true; all &= r; }
        }
        if any { any_auto = true; result |= all; }
    }
    any_auto.then_some(result)
}

fn cond1(places: &[Place], has_item: &dyn Fn(&str) -> bool, char_name: &str, alt: &str, unresolved: &mut Vec<String>) -> Option<bool> {
    {
        if alt == "manual" { return None; }
        let (k, v) = alt.split_once(':')?;
        let v = v.trim();
        match k.trim() {
            "item" => Some(has_item(&v.to_lowercase())),
            "flag" => v.parse().ok().map(crate::world::flag),
            "talk" => if crate::talk::valid(v) { Some(crate::talk::heard(char_name, v)) } else { unresolved.push(alt.to_string()); None },
            "boss" | "grace" => match find_place(places, alt) {
                Some(p) => Some(p.done),
                None => { unresolved.push(alt.to_string()); None }
            },
            _ => { unresolved.push(alt.to_string()); None }
        }
    }
}

/// Quests, choices already made in game (choice id -> option index), unresolved references.
pub fn evaluate(places: &[Place], has_item: &dyn Fn(&str) -> bool, char_name: &str) -> (Vec<QuestView>, HashMap<String, usize>, Vec<Alert>, Vec<String>) {
    let ticks = ticked(char_name);
    let mut unresolved = vec![];
    let mut out = vec![];
    let mut made = HashMap::new();
    for c in &db().choice {
        if let Some(i) = c.option.iter().position(|o| !o.detect.is_empty() && cond(places, has_item, char_name, &o.detect, &mut unresolved) == Some(true)) {
            made.insert(c.id.clone(), i);
        }
    }
    let alerts = db().choice.iter().filter(|c| !made.contains_key(&c.id))
        .filter_map(|c| {
            if !c.unless.is_empty() && cond(places, has_item, char_name, &c.unless, &mut unresolved) == Some(true) { return None; }
            if !c.when.is_empty() && cond(places, has_item, char_name, &c.when, &mut unresolved) != Some(true) { return None; }
            let cond = !c.alert.is_empty() && cond(places, has_item, char_name, &c.alert, &mut unresolved) == Some(true);
            let near = c.near.split(" | ").filter(|n| !n.trim().is_empty()).filter_map(|n| {
                let p = pos_spec(n).or_else(|| find_place(places, n).and_then(|p| Some((p.pos?, p.area))));
                if p.is_none() { unresolved.push(n.trim().to_string()); }
                p
            }).collect();
            Some(Alert { id: c.id.clone(), cond, near })
        }).collect();
    for q in &db().quest {
        let mut steps: Vec<StepView> = q.step.iter().enumerate().map(|(i, s)| {
            let key = format!("{}#{}", q.id, i);
            let auto = cond(places, has_item, char_name, &s.done, &mut unresolved);
            let manual = ticks.contains(&key);
            let at = (!s.at.is_empty()).then(|| find_place(places, &s.at)).flatten();
            if !s.at.is_empty() && at.is_none() { unresolved.push(s.at.clone()); }
            StepView {
                key, text: s.text.clone(),
                done: auto == Some(true) || manual,
                auto: auto == Some(true),
                at_label: at.map(|p| if p.region.is_empty() { p.name.to_string() } else { format!("{} - {}", p.region, p.name) }),
                at: at.and_then(|p| p.pos),
                requires: (!s.requires.is_empty()).then(|| s.requires.clone()),
                warn: (!s.warn.is_empty()).then(|| s.warn.clone()),
            }
        }).collect();
        // Progress is monotonic: anything before a completed step is done too.
        if let Some(last) = steps.iter().rposition(|s| s.done) {
            for s in &mut steps[..last] { s.done = true; }
        }
        let done = steps.iter().filter(|s| s.done).count();
        let started = done > 0 || (!q.start.is_empty() && cond(places, has_item, char_name, &q.start, &mut unresolved) == Some(true));
        let back = (!q.npc.is_empty() && started && done < steps.len()).then(|| {
            let last = steps.iter().rposition(|s| s.done);
            // Where they are now: a location set on a done step, else where you met them (that step's place).
            // The quest-wide location is often a later stage (Diallos: Jarburg), so it's used only when the next
            // step names that place.
            let next_text = steps.iter().find(|s| !s.done).map(|s| s.text.to_lowercase()).unwrap_or_default();
            let staged = last.and_then(|l| q.step[..=l].iter().rev().find(|s| !s.npc_at.is_empty()).map(|s| s.npc_at.as_str()))
                .or_else(|| last.map(|l| q.step[l].at.as_str()).filter(|a| !a.is_empty()));
            let p = match staged {
                Some(spec) => find_place(places, spec)?,
                None => find_place(places, &q.npc_at).filter(|p| next_text.contains(&p.name.to_lowercase()))?,
            };
            let next_at = steps.iter().find(|s| !s.done).and_then(|s| s.at);
            if let (Some(n), Some(pos)) = (next_at, p.pos) { if n.dist2d(&pos) < 150.0 { return None; } }
            Some((q.npc.clone(), p.name.to_string(), p.pos))
        }).flatten();
        let mut ended = None;
        if done < steps.len() {
            if !q.fail.is_empty() && cond(places, has_item, char_name, &q.fail, &mut unresolved) == Some(true) {
                ended = Some("This questline has ended (the character is gone or refused you).".to_string());
            }
            for c in &db().choice {
                if let Some(o) = made.get(&c.id).map(|&i| &c.option[i]).filter(|o| o.ends.contains(&q.id)) {
                    ended = Some(format!("Ended by your choice: {}", o.label));
                }
            }
        }
        let back = if ended.is_some() { None } else { back };
        out.push(QuestView { id: q.id.clone(), name: q.name.clone(), kind: q.kind.clone(), region: q.region.clone(), summary: q.summary.clone(), steps, done, started, back, ended, note: q.note.clone() });
    }
    unresolved.sort();
    unresolved.dedup();
    (out, made, alerts, unresolved)
}


#[cfg(test)]
mod tests {
    #[test]
    fn all_of_and_any_of() {
        let has = |n: &str| n == "a";
        let c = |s: &str| super::cond(&[], &has, "", s, &mut vec![]);
        assert_eq!(c("item:a & item:b"), Some(false));
        assert_eq!(c("item:a & item:b | item:a"), Some(true));
        assert_eq!(c("item:b | item:a & item:a"), Some(true));
        let (g, a) = super::pos_spec("pos:61,48,46,101,428,179").unwrap();
        assert_eq!((a, g.x, g.y, g.z), (61, 48.0 * 256.0 + 101.0, 428.0, 46.0 * 256.0 + 179.0));
        assert!(super::pos_spec("pos:61,48").is_none());
    }

    #[test]
    fn data_is_consistent() {
        let db = super::load().unwrap();
        let ids: Vec<&str> = db.quest.iter().map(|q| q.id.as_str()).collect();
        let mut uniq = ids.clone();
        uniq.sort();
        uniq.dedup();
        assert_eq!(uniq.len(), ids.len(), "duplicate quest ids");
        let mut cids: Vec<&str> = db.choice.iter().map(|c| c.id.as_str()).collect();
        cids.sort();
        let n = cids.len();
        cids.dedup();
        assert_eq!(n, cids.len(), "duplicate choice ids");
        for q in &db.quest {
            for s in &q.step { assert!(s.requires.is_empty() || ids.contains(&s.requires.as_str()), "{}: requires {}", q.id, s.requires); }
        }
        assert!(!db.choice.is_empty());
        for c in &db.choice {
            let q = db.quest.iter().find(|q| q.id == c.quest).unwrap_or_else(|| panic!("choice {} quest", c.id));
            assert!(c.step < q.step.len(), "choice {} step", c.id);
            assert!(c.option.len() >= 2);
            for o in &c.option { for e in &o.ends { assert!(ids.contains(&e.as_str()), "choice {} ends {e}", c.id); } }
        }
    }
}
