//! Flowchart of one questline at a time, top to bottom: every step as a card (done / next / later /
//! lost, live from the save), "needs X first" links beside the step that needs them, and split points
//! as a gold diamond that branches into one card per option. Choices you haven't reached stay hidden
//! (no spoilers) unless you ask to see them.
use super::imgui::{MouseButton, Ui};

use super::{hud, matches, UiState, Waypoint};
use crate::{quests::{choices, Choice, QuestView}, world::UiData};

#[derive(Default)]
pub struct FlowState {
    filter: u8,
    only_started: bool,
    pub spoilers: bool,
    sel: Option<String>,
    /// false: all questlines side by side (the overview), true: one questline in detail.
    detail: bool,
    /// Where the left button went down (a click is a release that barely moved).
    press: [f32; 2],
    /// Overview zoom (0 = not set yet = 100%) and a scroll to re-apply for a few frames after zooming
    /// (imgui clamps a scroll against last frame's content size, so one frame isn't enough).
    zoom: f32,
    rescroll: Option<([f32; 2], u8)>,
}

const GROUPS: [(&str, &str); 5] = [("Main Story", "Main story"), ("Ending", "Endings"), ("Area", "Optional areas"), ("NPC Quest", "NPC questlines"), ("Shadow of the Erdtree", "Shadow of the Erdtree")];

/// You've reached this split point: made it, are at (or past) its step, or the game is warning about it.
pub fn seen(d: &UiData, c: &Choice) -> bool {
    d.choices_made.contains_key(&c.id)
        || d.quests.iter().find(|q| q.id == c.quest).is_some_and(|q| q.started && q.next_index().is_none_or(|n| n >= c.step))
        || d.alerts.iter().any(|a| a.id == c.id && a.cond)
}

fn status(q: &QuestView) -> (&'static str, [u8; 3]) {
    if q.ended.is_some() { ("\u{2715}", hud::EMBER) } else if q.complete() { ("\u{2713}", [140, 196, 120]) } else if q.started { ("\u{25c6}", hud::GOLD) } else { ("\u{25c7}", hud::DIM) }
}

pub fn tab(ui: &Ui, st: &mut UiState, d: &UiData) {
    // Mode switch (segmented).
    if let Some(k) = super::seg(ui, "flowmode", &["All questlines", "One questline"], st.flow.detail as usize) { st.flow.detail = k == 1; }
    if !st.flow.detail {
        ui.same_line_with_spacing(0.0, 24.0);
        let names = ["Everything", "Story, endings & areas", "NPC questlines", "Shadow of the Erdtree"];
        ui.set_next_item_width(220.0 * super::em(ui));
        if let Some(_c) = ui.begin_combo("##ovfilter", names[st.flow.filter as usize]) {
            for (i, n) in names.iter().enumerate() {
                if ui.selectable_config(n).selected(st.flow.filter == i as u8).build() { st.flow.filter = i as u8; }
            }
        }
        ui.same_line();
        ui.checkbox("Only started", &mut st.flow.only_started);
        ui.same_line();
        ui.checkbox("Spoilers", &mut st.flow.spoilers);
        if ui.is_item_hovered() { ui.tooltip_text("Show choices you haven't reached yet"); }
        overview(ui, st, d);
        return;
    }
    let h = ui.content_region_avail()[1];
    let lw = (ui.content_region_avail()[0] * 0.26).max(260.0 * super::em(ui));
    ui.child_window("flow_list").size([lw, h]).build(|| list(ui, st, d));
    super::vdiv(ui, h);
    ui.child_window("flow_chart").size([0.0, h]).build(|| {
        let q = st.flow.sel.as_ref().and_then(|id| d.quests.iter().find(|q| &q.id == id))
            .or_else(|| st.tracked().first().and_then(|id| d.quests.iter().find(|q| &q.id == id)))
            .or_else(|| d.quests.iter().find(|q| q.started && !q.complete()))
            .or(d.quests.first());
        if let Some(q) = q { chart(ui, st, d, q); }
    });
}

fn list(ui: &Ui, st: &mut UiState, d: &UiData) {
    let names = ["Everything", "Story, endings & areas", "NPC questlines", "Shadow of the Erdtree"];
    ui.set_next_item_width(-1.0);
    if let Some(_c) = ui.begin_combo("##flowfilter", names[st.flow.filter as usize]) {
        for (i, n) in names.iter().enumerate() {
            if ui.selectable_config(n).selected(st.flow.filter == i as u8).build() { st.flow.filter = i as u8; }
        }
    }
    ui.checkbox("Only started", &mut st.flow.only_started);
    ui.checkbox("Show choices I haven't reached", &mut st.flow.spoilers);
    if ui.is_item_hovered() { ui.tooltip_text("Off: split points stay hidden until you get to them (no spoilers)."); }
    ui.separator();
    let tracked = st.tracked();
    let current = st.flow.sel.clone().or_else(|| tracked.first().cloned());
    for (g, (kind, title)) in GROUPS.iter().enumerate() {
        let show = match st.flow.filter { 1 => g < 3, 2 => g == 3, 3 => g == 4, _ => true };
        if !show { continue; }
        let qs: Vec<&QuestView> = d.quests.iter()
            .filter(|q| q.kind == *kind && (!st.flow.only_started || q.started) && matches(&st.query, &[&q.name, &q.region, &q.summary]))
            .collect();
        if qs.is_empty() { continue; }
        ui.text_colored(super::GOLD, title);
        for q in qs {
            let (glyph, col) = status(q);
            let _id = ui.push_id(q.id.as_str());
            let sel = current.as_deref() == Some(q.id.as_str());
            let p = ui.cursor_screen_pos();
            let w = ui.content_region_avail()[0];
            if ui.selectable_config(format!("     {}##s", q.name)).selected(sel).build() { st.flow.sel = Some(q.id.clone()); }
            let dl = ui.get_window_draw_list();
            dl.add_text([p[0] + 4.0, p[1]], hud::c(col, 1.0), glyph);
            let prog = format!("{}/{}", q.done, q.steps.len());
            let pw = ui.calc_text_size(&prog)[0];
            dl.add_rect([p[0] + w - pw - 10.0, p[1]], [p[0] + w, p[1] + ui.text_line_height()], hud::c([20, 18, 16], 0.9)).filled(true).build();
            dl.add_text([p[0] + w - pw - 4.0, p[1]], hud::c(hud::DIM, 1.0), &prog);
            if tracked.contains(&q.id) { dl.add_text([p[0] + w - pw - 24.0, p[1]], hud::c(hud::GOLD, 1.0), "\u{25b8}"); }
        }
        ui.spacing();
    }
}

enum Card { Step(usize), Choice(&'static Choice) }

fn chart(ui: &Ui, st: &mut UiState, d: &UiData, q: &QuestView) {
    let following = st.tracked().contains(&q.id);
    // Header.
    ui.text_colored(super::GOLD, &q.name);
    let (stxt, scol) = if q.ended.is_some() { ("Ended", hud::EMBER) } else if q.complete() { ("Complete", [140, 196, 120]) } else if q.started { ("In progress", hud::GOLD) } else { ("Not started", hud::DIM) };
    ui.text_colored(rgba(scol), stxt);
    ui.same_line();
    ui.text_colored(rgba(hud::DIM), format!("   {}/{} steps   \u{b7}   {}", q.done, q.steps.len(), q.region));
    if !(q.complete() || q.ended.is_some()) {
        ui.same_line();
        if ui.small_button(if following { "Following \u{2713}  (click to stop)" } else { "Follow this questline" }) { st.toggle_track(&q.id); }
    }
    if !q.summary.is_empty() { ui.text_wrapped(&q.summary); }
    if !q.note.is_empty() { ui.text_colored(rgba(hud::DIM), &q.note); }
    ui.separator();

    let plans = st.plans();
    let spoil = st.flow.spoilers;
    let next = q.next_index().filter(|_| q.ended.is_none());
    let mut cards: Vec<Card> = vec![];
    for i in 0..q.steps.len() {
        cards.push(Card::Step(i));
        for c in choices().iter().filter(|c| c.quest == q.id && c.step == i) {
            if spoil || seen(d, c) { cards.push(Card::Choice(c)); }
        }
    }
    let hidden = choices().iter().filter(|c| c.quest == q.id && !spoil && !seen(d, c)).count();

    ui.child_window("chart_scroll").build(|| {
        let o = ui.cursor_screen_pos();
        let avail = ui.content_region_avail()[0];
        let dl = ui.get_window_draw_list();
        let lh = ui.text_line_height();
        let pad = 12.0;
        let cw = (avail - 300.0).clamp(380.0, 640.0);
        let cx = o[0] + 30.0 + cw * 0.5 + 60.0;
        let mouse = ui.io().mouse_pos;
        let hovered = ui.is_window_hovered();
        let inside = |a: [f32; 2], b: [f32; 2]| hovered && mouse[0] >= a[0] && mouse[0] <= b[0] && mouse[1] >= a[1] && mouse[1] <= b[1];
        let clicked = ui.is_mouse_clicked(MouseButton::Left);
        let mut y = o[1] + 10.0;
        let mut prev_bottom: Option<(f32, bool)> = None; // y and whether the line above is "done"
        let mut tip: Option<String> = None;
        let mut set_wp: Option<Waypoint> = None;
        let mut select: Option<String> = None;
        let mut set_plan: Option<(String, Option<usize>)> = None;
        let connector = |y0: f32, y1: f32, done: bool| {
            let col = hud::c(if done { [120, 170, 110] } else { hud::RULE }, if done { 0.85 } else { 0.6 });
            dl.add_line([cx, y0], [cx, y1 - 7.0], col).thickness(2.0).build();
            dl.add_triangle([cx - 5.5, y1 - 9.0], [cx + 5.5, y1 - 9.0], [cx, y1 - 1.0], col).filled(true).build();
        };

        for card in &cards {
            match card {
                Card::Step(i) => {
                    let i = *i;
                    let s = &q.steps[i];
                    let lost = q.ended.is_some() && !s.done;
                    let is_next = next == Some(i);
                    let (tag, accent, fill) = if s.done { ("Done", [130, 186, 116], [22, 30, 20]) }
                        else if lost { ("Lost", hud::EMBER, [40, 20, 16]) }
                        else if is_next { (if q.started { "Next" } else { "First step" }, hud::GOLD, [44, 36, 20]) }
                        else { ("Later", hud::DIM, [24, 22, 20]) };
                    let body = hud::wrap_px(ui, &s.text, cw - 2.0 * pad - 8.0);
                    let mut extra: Vec<(String, [u8; 3])> = vec![];
                    if let Some(a) = &s.at_label { for l in hud::wrap_px(ui, &format!("\u{25c6} {a}"), cw - 2.0 * pad - 8.0) { extra.push((l, hud::DIM)); } }
                    if let (Some(w), false) = (&s.warn, s.done) { for l in hud::wrap_px(ui, &format!("\u{26a0} {w}"), cw - 2.0 * pad - 8.0) { extra.push((l, hud::EMBER)); } }
                    let ch = pad * 2.0 + lh * (1 + body.len() + extra.len()) as f32 + 6.0;
                    if let Some((py, done)) = prev_bottom { connector(py, y, done); }
                    let (a, b) = ([cx - cw * 0.5, y], [cx + cw * 0.5, y + ch]);
                    let hov = inside(a, b);
                    if is_next { dl.add_rect([a[0] - 3.0, a[1] - 3.0], [b[0] + 3.0, b[1] + 3.0], hud::c(hud::GOLD, 0.2)).rounding(7.0).thickness(4.0).build(); }
                    dl.add_rect(a, b, hud::c(fill, 0.96)).filled(true).rounding(5.0).build();
                    dl.add_rect([a[0], a[1]], [a[0] + 4.0, b[1]], hud::c(accent, 0.95)).filled(true).rounding(2.0).build();
                    dl.add_rect(a, b, hud::c(if hov { hud::TEXT } else { accent }, if is_next || hov { 0.9 } else { 0.45 })).rounding(5.0).thickness(if is_next { 1.8 } else { 1.0 }).build();
                    let tx = a[0] + pad + 6.0;
                    hud::text(&dl, [tx, y + pad], hud::DIM, 0.9, &format!("Step {}", i + 1));
                    let tw = ui.calc_text_size(tag)[0];
                    hud::text(&dl, [b[0] - pad - tw, y + pad], accent, 1.0, tag);
                    let col = if s.done { [196, 214, 186] } else if lost { [200, 160, 150] } else if is_next { [250, 240, 220] } else { hud::TEXT };
                    for (k, l) in body.iter().enumerate() { hud::text(&dl, [tx, y + pad + lh * (k + 1) as f32 + 3.0], col, 1.0, l); }
                    for (k, (l, c)) in extra.iter().enumerate() { hud::text(&dl, [tx, y + pad + lh * (k + 1 + body.len()) as f32 + 6.0], *c, 1.0, l); }
                    if hov {
                        let mut t = String::from(if s.done { if s.auto { "Done (from your save)" } else { "Done (ticked by you)" } } else if lost { "Lost: this questline has ended" } else { "Not done yet" });
                        if s.at.is_some() { t += "\nClick: set the waypoint here"; }
                        tip = Some(t);
                        if clicked { if let (Some(p), Some(l)) = (s.at, &s.at_label) { set_wp = Some(Waypoint { label: format!("{}: {l}", q.name), pos: p }); } }
                    }
                    // "Needs X first", beside the step.
                    if let Some(r) = s.requires.as_deref().and_then(|r| d.quests.iter().find(|x| x.id == r)) {
                        let txt = format!("Needs first: {}", r.name);
                        let sub = format!("{}/{} steps{}", r.done, r.steps.len(), if r.complete() { "  \u{2713}" } else { "" });
                        // Fit the side card in the space right of the step, wrapping the name if needed.
                        let room = (o[0] + avail - b[0] - 34.0 - 10.0).max(120.0);
                        let lines = hud::wrap_px(ui, &txt, room - 2.0 * pad);
                        let w2 = lines.iter().map(|l| ui.calc_text_size(l)[0]).fold(ui.calc_text_size(&sub)[0], f32::max) + 2.0 * pad;
                        let (ra, rb) = ([b[0] + 34.0, y + 6.0], [b[0] + 34.0 + w2.min(room), y + 6.0 + lh * (lines.len() + 1) as f32 + pad * 1.4]);
                        let col = if r.complete() { [130, 186, 116] } else { hud::SKY };
                        let rh = inside(ra, rb);
                        dl.add_line([b[0], (ra[1] + rb[1]) * 0.5], [ra[0], (ra[1] + rb[1]) * 0.5], hud::c(col, 0.6)).thickness(1.5).build();
                        dl.add_rect(ra, rb, hud::c([16, 20, 26], 0.96)).filled(true).rounding(4.0).build();
                        dl.add_rect(ra, rb, hud::c(col, if rh { 1.0 } else { 0.6 })).rounding(4.0).build();
                        for (k, l) in lines.iter().enumerate() { hud::text(&dl, [ra[0] + pad, ra[1] + pad * 0.6 + lh * k as f32], col, 1.0, l); }
                        hud::text(&dl, [ra[0] + pad, ra[1] + pad * 0.6 + lh * lines.len() as f32], hud::DIM, 1.0, &sub);
                        if rh { tip = Some("Click: open this questline".into()); if clicked { select = Some(r.id.clone()); } }
                    }
                    prev_bottom = Some((y + ch, s.done));
                    y += ch + 36.0;
                }
                Card::Choice(c) => {
                    let made = d.choices_made.get(&c.id).copied();
                    let pick = made.or(plans.get(&c.id).copied());
                    let dcol = if made.is_some() { [130, 186, 116] } else { hud::GOLD };
                    // Diamond with the question beside it.
                    if let Some((py, done)) = prev_bottom { connector(py, y + 2.0, done); }
                    let dy = y + 16.0;
                    hud::diamond(&dl, [cx, dy], 15.0, hud::c([10, 8, 6], 0.95), true);
                    hud::diamond(&dl, [cx, dy], 12.0, hud::c(dcol, 1.0), true);
                    let qlines = hud::wrap_px(ui, &format!("Choice: {}", c.question), cw * 0.5 + 100.0);
                    for (k, l) in qlines.iter().enumerate() { hud::text(&dl, [cx + 24.0, dy - lh * 0.5 + lh * k as f32], dcol, 1.0, l); }
                    y = dy + 16.0 + (qlines.len().max(1) as f32 - 1.0) * lh + 24.0;
                    // One card per option, side by side (more rows if there are many).
                    let per_row = c.option.len().clamp(1, 3);
                    let gap = 16.0;
                    let span = cw + 140.0;
                    let ow = (span - gap * (per_row - 1) as f32) / per_row as f32;
                    let x0 = cx - span * 0.5;
                    let top = y;
                    let mut row_y = y;
                    let mut row_bottom = y;
                    let mut bottoms: Vec<[f32; 2]> = vec![];
                    for (k, op) in c.option.iter().enumerate() {
                        let coli = k % per_row;
                        if coli == 0 && k > 0 { row_y = row_bottom + gap; }
                        let lines = hud::wrap_px(ui, &op.label, ow - 2.0 * pad);
                        let res = hud::wrap_px(ui, &op.result, ow - 2.0 * pad);
                        let ends: Vec<&str> = op.ends.iter().filter_map(|e| d.quests.iter().find(|x| &x.id == e)).map(|x| x.name.as_str()).collect();
                        let endl = if ends.is_empty() { vec![] } else { hud::wrap_px(ui, &format!("Ends: {}", ends.join(", ")), ow - 2.0 * pad) };
                        let tag = if made == Some(k) { "Chosen" } else if made.is_none() && pick == Some(k) { "Your plan" } else { "" };
                        let ohh = pad * 2.0 + lh * (lines.len() + res.len() + endl.len() + usize::from(!tag.is_empty())) as f32 + 6.0;
                        let ax = x0 + coli as f32 * (ow + gap);
                        let (a, b) = ([ax, row_y], [ax + ow, row_y + ohh]);
                        let hov = inside(a, b);
                        let picked = pick == Some(k);
                        let accent = if made == Some(k) { [130, 186, 116] } else if picked { hud::GOLD } else if made.is_some() { [90, 86, 80] } else { hud::RULE };
                        if row_y == top { dl.add_line([cx, top - 20.0], [(a[0] + b[0]) * 0.5, a[1]], hud::c(accent, 0.6)).thickness(1.5).build(); }
                        dl.add_rect(a, b, hud::c(if picked { [44, 36, 20] } else { [22, 20, 18] }, 0.96)).filled(true).rounding(5.0).build();
                        dl.add_rect(a, b, hud::c(if hov && made.is_none() { hud::TEXT } else { accent }, if picked || hov { 0.95 } else { 0.5 })).rounding(5.0).thickness(if picked { 1.8 } else { 1.0 }).build();
                        let mut ty = row_y + pad;
                        if !tag.is_empty() { hud::text(&dl, [a[0] + pad, ty], accent, 1.0, tag); ty += lh; }
                        let dim = made.is_some() && made != Some(k);
                        for l in &lines { hud::text(&dl, [a[0] + pad, ty], if dim { hud::DIM } else { hud::TEXT }, 1.0, l); ty += lh; }
                        ty += 3.0;
                        for l in &res { hud::text(&dl, [a[0] + pad, ty], hud::DIM, 1.0, l); ty += lh; }
                        for l in &endl { hud::text(&dl, [a[0] + pad, ty], hud::EMBER, 1.0, l); ty += lh; }
                        if hov && made.is_none() {
                            tip = Some(if picked { "Click: clear your plan".into() } else { "Click: make this your plan (the tracker warns you before you get there)".into() });
                            if clicked { set_plan = Some((c.id.clone(), if picked { None } else { Some(k) })); }
                        }
                        row_bottom = row_bottom.max(b[1]);
                        bottoms.push([(a[0] + b[0]) * 0.5, b[1]]);
                    }
                    // Branches join back into the line.
                    let join = row_bottom + 20.0;
                    for p in &bottoms { dl.add_line(*p, [cx, join], hud::c(hud::RULE, 0.45)).thickness(1.2).build(); }
                    prev_bottom = Some((join, made.is_some()));
                    y = join + 30.0;
                }
            }
        }
        // End of the line.
        if let Some((py, done)) = prev_bottom { connector(py, y, done); }
        let (end_txt, end_col) = if let Some(e) = &q.ended { (e.clone(), hud::EMBER) } else if q.complete() { ("Questline complete".to_string(), [130, 186, 116]) } else { ("End of the questline".to_string(), hud::DIM) };
        hud::diamond(&dl, [cx, y + 12.0], 10.0, hud::c(end_col, 1.0), q.complete() || q.ended.is_some());
        let lines = hud::wrap_px(ui, &end_txt, cw);
        for (k, l) in lines.iter().enumerate() {
            let tw = ui.calc_text_size(l)[0];
            hud::text(&dl, [cx - tw * 0.5, y + 30.0 + lh * k as f32], end_col, 1.0, l);
        }
        y += 40.0 + lh * lines.len() as f32;
        if hidden > 0 {
            let t = format!("{hidden} decision{} in this questline stay hidden until you reach them.", if hidden == 1 { "" } else { "s" });
            let tw = ui.calc_text_size(&t)[0];
            hud::text(&dl, [cx - tw * 0.5, y + 6.0], hud::DIM, 0.8, &t);
            y += lh + 12.0;
        }
        ui.dummy([avail.max(cw + 360.0), y - o[1] + 20.0]);
        if let Some(t) = tip { ui.tooltip_text(t); }
        if let Some(w) = set_wp { st.waypoint = Some(w); }
        if let Some(s) = select { st.flow.sel = Some(s); }
        if let Some((id, p)) = set_plan { st.set_plan(&id, p); }
    });
}

fn rgba(c: [u8; 3]) -> [f32; 4] { [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0, 1.0] }

// ---------------------------------------------------------------- Overview (all questlines side by side)

/// Bosses that every questline is measured against: steps about them line up across columns as one ribbon.
const MILESTONES: [(&str, &str); 9] = [("godrick", "Godrick"), ("rennala", "Rennala"), ("radahn", "Radahn"), ("rykard", "Rykard"),
    ("morgott", "Morgott"), ("fire giant", "the Fire Giant"), ("maliketh", "Maliketh"), ("malenia", "Malenia"), ("mohg", "Mohg")];

/// Column colours: muted, distinct, readable under light text (one per questline, cycling).
const COLS: [[u8; 3]; 12] = [[176, 168, 92], [196, 150, 52], [64, 120, 72], [168, 92, 156], [70, 132, 190], [96, 110, 140],
    [150, 70, 80], [120, 84, 170], [186, 120, 64], [80, 150, 150], [140, 140, 140], [170, 110, 120]];

fn milestone(text: &str) -> Option<usize> {
    let t = text.to_lowercase();
    MILESTONES.iter().position(|(k, _)| t.contains(&format!("defeat {k}")) || t.contains(&format!("defeat starscourge {k}")) || t.contains(&format!("after {k}")))
}

fn is_boss(text: &str) -> bool { let t = text.to_lowercase(); t.starts_with("defeat ") || t.starts_with("assassinate ") }

/// Dashed rectangle outline (missable steps, like the guide's dotted boxes).
fn dashed(dl: &super::imgui::DrawListMut, a: [f32; 2], b: [f32; 2], col: super::imgui::ImColor32) {
    let seg = |p: [f32; 2], q: [f32; 2]| {
        let l = ((q[0] - p[0]).powi(2) + (q[1] - p[1]).powi(2)).sqrt();
        let n = (l / 6.0) as i32;
        for i in (0..n).step_by(2) {
            let (u, v) = (i as f32 / n as f32, ((i + 1) as f32 / n as f32).min(1.0));
            dl.add_line([p[0] + (q[0] - p[0]) * u, p[1] + (q[1] - p[1]) * u], [p[0] + (q[0] - p[0]) * v, p[1] + (q[1] - p[1]) * v], col).thickness(1.4).build();
        }
    };
    seg(a, [b[0], a[1]]); seg([b[0], a[1]], b); seg(b, [a[0], b[1]]); seg([a[0], b[1]], a);
}

/// First line of `t` wrapped to `w`, with an ellipsis when the rest doesn't fit.
fn one_line(ui: &Ui, t: &str, w: f32) -> String {
    let l = hud::wrap_px(ui, t, w);
    match l.len() { 0 => String::new(), 1 => l[0].clone(), _ => { let mut f = hud::wrap_px(ui, t, w - ui.calc_text_size("...")[0]).swap_remove(0); f.push_str("..."); f } }
}

/// Filled arrowhead with its tip at `tip`, pointing along `dir` (unit vector).
fn arrow(dl: &super::imgui::DrawListMut, tip: [f32; 2], dir: [f32; 2], size: f32, col: super::imgui::ImColor32) {
    let (bx, by) = (tip[0] - dir[0] * size, tip[1] - dir[1] * size);
    let (nx, ny) = (-dir[1] * size * 0.55, dir[0] * size * 0.55);
    dl.add_triangle(tip, [bx + nx, by + ny], [bx - nx, by - ny], col).filled(true).build();
}

fn overview(ui: &Ui, st: &mut UiState, d: &UiData) {
    let kinds: &[&str] = match st.flow.filter { 1 => &["Main Story", "Ending", "Area"], 2 => &["NPC Quest"], 3 => &["Shadow of the Erdtree"], _ => &["Main Story", "NPC Quest", "Ending", "Area", "Shadow of the Erdtree"] };
    let mut qs: Vec<&QuestView> = d.quests.iter()
        .filter(|q| kinds.contains(&q.kind.as_str()) && (!st.flow.only_started || q.started) && matches(&st.query, &[&q.name, &q.region, &q.summary]))
        .collect();
    // Like the guide: NPC questlines first, then the story, endings and the DLC.
    qs.sort_by_key(|q| ["NPC Quest", "Main Story", "Ending", "Area", "Shadow of the Erdtree"].iter().position(|k| *k == q.kind).unwrap_or(9));
    if qs.is_empty() { ui.text_disabled("No questlines match."); return; }
    let spoil = st.flow.spoilers;
    if st.flow.zoom <= 0.0 { st.flow.zoom = 1.0; }
    let z = st.flow.zoom;

    // Legend and zoom.
    let legend = [("\u{2713} done", [130u8, 186, 116]), ("\u{25c6} next", hud::GOLD), ("\u{2715} lost", hud::EMBER), ("dashed = missable", hud::DIM), ("gold ribbon = boss", hud::GOLD), ("\u{25c7} choice", hud::GOLD), ("\u{2192} needs first", hud::SKY)];
    ui.text_disabled("Legend");
    if ui.is_item_hovered() { ui.tooltip(|| for (t, c) in &legend { ui.text_colored(rgba(*c), t); }); }
    ui.same_line_with_spacing(0.0, 16.0);
    ui.text_disabled(format!("Zoom {:.0}%  (?)", z * 100.0));
    if ui.is_item_hovered() { ui.tooltip_text("Scroll: zoom around the cursor\nDrag: pan\nClick a step: set its waypoint\nClick a questline's name: open it on its own\nHover a column or any part of an arrow: it lights up"); }
    if (z - 1.0).abs() > 0.01 {
        ui.same_line();
        if ui.small_button("100%") { st.flow.zoom = 1.0; st.flow.rescroll = Some(([0.0, 0.0], 3)); }
    }

    // Items per column: steps plus reached choices. Rows line up on milestone bosses (the guide's ribbons).
    enum It<'a> { Step(usize), Choice(&'a Choice) }
    let cols: Vec<Vec<It>> = qs.iter().map(|q| {
        let mut v = vec![];
        for i in 0..q.steps.len() {
            v.push(It::Step(i));
            for c in choices().iter().filter(|c| c.quest == q.id && c.step == i && (spoil || seen(d, c))) { v.push(It::Choice(c)); }
        }
        v
    }).collect();
    let mut rows: Vec<Vec<usize>> = cols.iter().map(|c| (0..c.len()).collect()).collect();
    for m in 0..MILESTONES.len() {
        let at: Vec<Option<usize>> = cols.iter().enumerate().map(|(k, c)| c.iter().position(|it| matches!(it, It::Step(i) if milestone(&qs[k].steps[*i].text) == Some(m)))).collect();
        let target = at.iter().enumerate().filter_map(|(k, a)| a.map(|i| rows[k][i])).max();
        let Some(target) = target else { continue };
        for (k, a) in at.iter().enumerate() {
            let Some(i) = *a else { continue };
            let shift = target - rows[k][i];
            for r in &mut rows[k][i..] { *r += shift; }
        }
    }
    let nrows = rows.iter().filter_map(|r| r.last().map(|x| x + 1)).max().unwrap_or(0);
    let unlocks = |q: &QuestView| -> Vec<&str> {
        d.quests.iter().filter(|e| e.kind == "Ending" && e.id != q.id && e.steps.iter().any(|s| s.requires.as_deref() == Some(&q.id))).map(|e| e.name.as_str()).collect()
    };

    let mut tip: Option<String> = None;
    let mut set_wp: Option<Waypoint> = None;
    let mut open: Option<String> = None;
    let mut press = st.flow.press;
    let mut new_zoom: Option<(f32, [f32; 2])> = None;
    let rescroll = st.flow.rescroll;
    ui.child_window("flow_overview").horizontal_scrollbar(true).scrollable(false).build(|| {
        // Everything scales with the zoom: text through the window font scale, sizes by `z`.
        ui.set_window_font_scale(z);
        let lh = ui.text_line_height();
        let (cw, pad, gap_x, gap_y) = (196.0 * z, 7.0 * z, 34.0 * z, 24.0 * z);
        let texts: Vec<Vec<Vec<String>>> = cols.iter().enumerate().map(|(k, c)| c.iter().map(|it| match it {
            It::Step(i) => hud::wrap_px(ui, &qs[k].steps[*i].text, cw - 2.0 * pad - 10.0 * z),
            It::Choice(c) => hud::wrap_px(ui, &format!("Choice: {}", c.question), cw - 2.0 * pad - 30.0 * z),
        }).collect()).collect();
        let mut row_h = vec![0.0f32; nrows];
        for (k, c) in texts.iter().enumerate() { for (i, t) in c.iter().enumerate() { row_h[rows[k][i]] = row_h[rows[k][i]].max(t.len() as f32 * lh + 2.0 * pad); } }
        for h in &mut row_h { *h = h.max(lh + 2.0 * pad); }
        let header_h = 2.0 * lh + 22.0 * z;
        let mut row_y = vec![0.0f32; nrows + 1];
        for r in 0..nrows { row_y[r + 1] = row_y[r] + row_h[r] + gap_y; }
        let end_y = row_y[nrows] + 10.0 * z;
        let total_w = qs.len() as f32 * (cw + gap_x) + 40.0 * z;
        let total_h = header_h + end_y + 5.0 * lh + 60.0 * z;

        // The canvas is one invisible button: dragging it pans (and doesn't move the window).
        let o = ui.cursor_screen_pos();
        ui.invisible_button("##flowcanvas", [total_w, total_h]);
        if ui.is_item_active() && ui.is_mouse_dragging(MouseButton::Left) {
            let dlt = ui.io().mouse_delta;
            ui.set_scroll_x(ui.scroll_x() - dlt[0]);
            ui.set_scroll_y(ui.scroll_y() - dlt[1]);
        }
        if let Some((sc, _)) = rescroll { ui.set_scroll_x(sc[0]); ui.set_scroll_y(sc[1]); }
        let dragging = ui.is_mouse_dragging(MouseButton::Left);
        let view = (ui.window_pos(), [ui.window_pos()[0] + ui.window_size()[0], ui.window_pos()[1] + ui.window_size()[1]]);
        let dl = ui.get_window_draw_list();
        let mouse = ui.io().mouse_pos;
        let hovered = ui.is_window_hovered();
        // Wheel zooms around the point under the cursor.
        let wheel = ui.io().mouse_wheel;
        if hovered && wheel != 0.0 {
            let nz = (z * if wheel > 0.0 { 1.15 } else { 1.0 / 1.15 }).clamp(0.35, 1.8);
            if (nz - z).abs() > 1e-3 {
                let (mx, my) = (mouse[0] - view.0[0], mouse[1] - view.0[1]);
                let (cx, cy) = (mx + ui.scroll_x(), my + ui.scroll_y());
                new_zoom = Some((nz, [(cx * nz / z - mx).max(0.0), (cy * nz / z - my).max(0.0)]));
            }
        }
        let inside = |a: [f32; 2], b: [f32; 2]| hovered && mouse[0] >= a[0] && mouse[0] <= b[0] && mouse[1] >= a[1] && mouse[1] <= b[1];
        if ui.is_mouse_clicked(MouseButton::Left) { press = mouse; }
        let clicked = ui.is_mouse_released(MouseButton::Left) && !dragging && (mouse[0] - press[0]).powi(2) + (mouse[1] - press[1]).powi(2) < 16.0;
        let x_of = |k: usize| o[0] + 20.0 * z + k as f32 * (cw + gap_x);
        let y0 = o[1] + header_h;
        let box_of = |k: usize, i: usize| { let r = rows[k][i]; ([x_of(k), y0 + row_y[r]], [x_of(k) + cw, y0 + row_y[r] + row_h[r]]) };
        let end_box = |k: usize| ([x_of(k) + 14.0 * z, y0 + end_y], [x_of(k) + cw - 14.0 * z, y0 + end_y + 2.0 * lh + 12.0 * z]);
        // Which column the mouse is over (its arrows light up, the rest step back).
        let hot_col = (0..qs.len()).find(|&k| hovered && mouse[0] >= x_of(k) - gap_x * 0.5 && mouse[0] < x_of(k) + cw + gap_x * 0.5);

        // Milestone ribbons across every column that has the milestone.
        for m in 0..MILESTONES.len() {
            let hits: Vec<(usize, usize)> = cols.iter().enumerate().filter_map(|(k, c)| c.iter().position(|it| matches!(it, It::Step(i) if milestone(&qs[k].steps[*i].text) == Some(m))).map(|i| (k, rows[k][i]))).collect();
            if hits.len() < 2 { continue; }
            let r = hits[0].1;
            let (xa, xb) = (x_of(hits.iter().map(|h| h.0).min().unwrap()) - 10.0 * z, x_of(hits.iter().map(|h| h.0).max().unwrap()) + cw + 10.0 * z);
            let ym = y0 + row_y[r] + row_h[r] * 0.5;
            dl.add_rect([xa, ym - 4.0 * z], [xb, ym + 4.0 * z], hud::c(hud::GOLD, 0.18)).filled(true).build();
            dl.add_line([xa, ym - 4.0 * z], [xb, ym - 4.0 * z], hud::c(hud::GOLD, 0.35)).build();
            dl.add_line([xa, ym + 4.0 * z], [xb, ym + 4.0 * z], hud::c(hud::GOLD, 0.35)).build();
        }

        // "Needs first" arrows: from the end of the questline you need, through the gaps between columns
        // and rows (never across a box), into the side of the step that needs it.
        // Laid out first so hovering any segment of one (horizontal runs too) can light it up.
        let mut lanes: std::collections::HashMap<usize, f32> = Default::default();
        let mut links: Vec<([[f32; 2]; 6], usize, usize, bool, bool)> = vec![]; // points, column, needed column, right, box hovered
        for (k, q) in qs.iter().enumerate() {
            for (i, it) in cols[k].iter().enumerate() {
                let It::Step(si) = it else { continue };
                let Some(rk) = q.steps[*si].requires.as_deref().and_then(|r| qs.iter().position(|x| x.id == r)) else { continue };
                if rk == k { continue; }
                let (a, b) = box_of(k, i);
                let (ea, eb) = end_box(rk);
                let lane = lanes.entry(rk).or_insert(0.0);
                let off = *lane;
                *lane = (*lane + 5.0 * z) % (gap_x * 0.5);
                let right = rk < k;
                let gs = if right { x_of(rk) + cw + gap_x * 0.25 + off } else { x_of(rk) - gap_x * 0.25 - off };
                let gt = if right { a[0] - gap_x * 0.5 } else { b[0] + gap_x * 0.5 };
                let ty = (a[1] + b[1]) * 0.5;
                let yr = a[1] - gap_y * 0.5 + off * 0.3;
                let sy = (ea[1] + eb[1]) * 0.5;
                let pts = [[if right { eb[0] } else { ea[0] }, sy], [gs, sy], [gs, yr], [gt, yr], [gt, ty], [if right { a[0] } else { b[0] }, ty]];
                links.push((pts, k, rk, right, inside(a, b)));
            }
        }
        // The arrow under the mouse (any of its segments, within a few pixels) wins over the column.
        let hot_link = if hovered {
            links.iter().enumerate()
                .map(|(n, l)| (n, l.0.windows(2).map(|s| seg_dist(mouse, s[0], s[1])).fold(f32::MAX, f32::min)))
                .filter(|x| x.1 < 6.0 * z.max(0.8)).min_by(|a, b| a.1.total_cmp(&b.1)).map(|x| x.0)
        } else { None };
        let hot_col = if hot_link.is_some() { None } else { hot_col };
        let col_lit = |k: usize| hot_col == Some(k) || hot_link.is_some_and(|n| links[n].1 == k || links[n].2 == k);

        // Column spines: one arrow from each box to the next, so every column reads downwards.
        for (k, q) in qs.iter().enumerate() {
            let x = x_of(k);
            if x > view.1[0] + 40.0 || x + cw < view.0[0] - 40.0 { continue; }
            let col = COLS[k % COLS.len()];
            let cx = x + cw * 0.5;
            let a_sp = if col_lit(k) { 0.95 } else { 0.6 };
            let mut prev = y0 - 12.0 * z;
            let ends: Vec<f32> = (0..cols[k].len()).map(|i| box_of(k, i).0[1]).chain(std::iter::once(end_box(k).0[1])).collect();
            for (i, &top) in ends.iter().enumerate() {
                dl.add_line([cx, prev], [cx, top - 1.0], hud::c(col, a_sp)).thickness(2.0 * z.max(0.7)).build();
                if i > 0 || q.steps.is_empty() { arrow(&dl, [cx, top - 1.0], [0.0, 1.0], 7.0 * z.max(0.7), hud::c(col, a_sp)); }
                if i < cols[k].len() { prev = box_of(k, i).1[1] + 1.0; }
            }
        }

        for (n, (pts, k, rk, right, on_box)) in links.iter().enumerate() {
            let lit = hot_link == Some(n) || (hot_link.is_none() && (hot_col == Some(*k) || hot_col == Some(*rk) || *on_box));
            let dim = (hot_col.is_some() || hot_link.is_some()) && !lit;
            let alpha = if lit { 1.0 } else if dim { 0.12 } else { 0.65 };
            let rc = COLS[rk % COLS.len()];
            let th = if lit { 2.4 } else { 1.5 } * z.max(0.7);
            if lit { dl.add_polyline(pts.to_vec(), hud::c([0, 0, 0], 0.6)).thickness(th + 2.5).build(); }
            dl.add_polyline(pts.to_vec(), hud::c(rc, alpha)).thickness(th).build();
            let dir = if *right { [1.0, 0.0] } else { [-1.0, 0.0] };
            arrow(&dl, pts[5], dir, 9.0 * z.max(0.7), hud::c(rc, alpha));
            dl.add_circle(pts[0], 3.5 * z.max(0.7), hud::c(rc, alpha)).filled(true).build();
        }

        for (k, q) in qs.iter().enumerate() {
            let x = x_of(k);
            if x > view.1[0] + 40.0 || x + cw < view.0[0] - 40.0 { continue; }
            let col = COLS[k % COLS.len()];
            let next = q.next_index().filter(|_| q.ended.is_none() && q.started);
            for (i, it) in cols[k].iter().enumerate() {
                let r = rows[k][i];
                let (a, b) = box_of(k, i);
                if b[1] < view.0[1] - 20.0 || a[1] > view.1[1] + 20.0 { continue; }
                let lines = &texts[k][i];
                let ty = a[1] + (row_h[r] - lines.len() as f32 * lh) * 0.5;
                match it {
                    It::Step(si) => {
                        let s = &q.steps[*si];
                        let lost = q.ended.is_some() && !s.done;
                        let is_next = next == Some(*si);
                        let boss = is_boss(&s.text);
                        let missable = s.text.to_lowercase().contains("missable");
                        let fill = if s.done { [26, 40, 26] } else if lost { [46, 22, 18] } else if boss { [62, 48, 20] } else { [col[0] / 4 + 14, col[1] / 4 + 14, col[2] / 4 + 14] };
                        let edge = if s.done { [130, 186, 116] } else if lost { hud::EMBER } else if is_next || boss { hud::GOLD } else { col };
                        let hov = inside(a, b);
                        if is_next { dl.add_rect([a[0] - 3.0 * z, a[1] - 3.0 * z], [b[0] + 3.0 * z, b[1] + 3.0 * z], hud::c(hud::GOLD, 0.3)).rounding(6.0 * z).thickness(4.0 * z).build(); }
                        if boss {
                            // Ribbon: notched ends like the guide's boss banners.
                            let n = 8.0 * z;
                            dl.add_rect([a[0] + n, a[1]], [b[0] - n, b[1]], hud::c(fill, 0.98)).filled(true).build();
                            for (xe, dir) in [(a[0], 1.0f32), (b[0], -1.0f32)] {
                                dl.add_triangle([xe, a[1]], [xe + dir * n, a[1]], [xe + dir * n, (a[1] + b[1]) * 0.5], hud::c(fill, 0.98)).filled(true).build();
                                dl.add_triangle([xe, b[1]], [xe + dir * n, b[1]], [xe + dir * n, (a[1] + b[1]) * 0.5], hud::c(fill, 0.98)).filled(true).build();
                            }
                            let ec = if hov { hud::TEXT } else { edge };
                            dl.add_line([a[0] + n, a[1]], [b[0] - n, a[1]], hud::c(ec, 0.95)).thickness(1.4).build();
                            dl.add_line([a[0] + n, b[1]], [b[0] - n, b[1]], hud::c(ec, 0.95)).thickness(1.4).build();
                        } else {
                            dl.add_rect(a, b, hud::c(fill, 0.98)).filled(true).rounding(4.0 * z).build();
                            // Column colour stripe on the left, so a box is recognisable far from its header.
                            dl.add_rect(a, [a[0] + 4.0 * z, b[1]], hud::c(col, 0.95)).filled(true).rounding(2.0).build();
                            if missable && !s.done { dashed(&dl, a, b, hud::c(if hov { hud::TEXT } else { edge }, 0.95)); }
                            else { dl.add_rect(a, b, hud::c(if hov { hud::TEXT } else { edge }, if hov || is_next { 1.0 } else { 0.7 })).rounding(4.0 * z).thickness(if is_next { 1.8 } else { 1.0 }).build(); }
                        }
                        let tcol = if s.done { [196, 220, 186] } else if lost { [214, 166, 156] } else { [240, 232, 216] };
                        if z >= 0.5 {
                            for (j, l) in lines.iter().enumerate() {
                                let w = ui.calc_text_size(l)[0];
                                hud::text(&dl, [a[0] + 2.0 * z + (cw - w) * 0.5, ty + lh * j as f32], tcol, 1.0, l);
                            }
                        }
                        let mark = if s.done { Some(("\u{2713}", [130u8, 186, 116])) } else if lost { Some(("\u{2715}", hud::EMBER)) } else { None };
                        if let Some((g, c)) = mark {
                            let ctr = [b[0] - 4.0 * z, a[1] + 4.0 * z];
                            dl.add_circle(ctr, 10.0 * z, hud::c([16, 14, 12], 1.0)).filled(true).build();
                            dl.add_circle(ctr, 10.0 * z, hud::c(c, 0.9)).thickness(1.4).build();
                            let gs = ui.calc_text_size(g);
                            hud::text(&dl, [ctr[0] - gs[0] * 0.5, ctr[1] - gs[1] * 0.5], c, 1.0, g);
                        }
                        if hov {
                            let mut t = format!("{}\n{}", q.name, s.text);
                            if let Some(l) = &s.at_label { t += &format!("\n\u{25c6} {l}"); }
                            if let Some(r) = s.requires.as_deref().and_then(|r| d.quests.iter().find(|x| x.id == r)) {
                                t += &format!("\n\u{2192} Needs {} first{}", r.name, if r.complete() { " (done)" } else { "" });
                            }
                            if let Some(w) = s.warn.as_ref().filter(|_| !s.done) { t += &format!("\n\u{26a0} {w}"); }
                            t += if s.done { "\nDone" } else if lost { "\nLost: this questline has ended" } else if is_next { "\nNext step" } else { "\nLater" };
                            if s.at.is_some() { t += "\nClick: set the waypoint here"; }
                            tip = Some(t);
                            if clicked { if let (Some(p), Some(l)) = (s.at, &s.at_label) { set_wp = Some(Waypoint { label: format!("{}: {l}", q.name), pos: p }); } }
                        }
                    }
                    It::Choice(c) => {
                        let made = d.choices_made.get(&c.id).copied();
                        let dc = if made.is_some() { [130, 186, 116] } else { hud::GOLD };
                        let ctr = [a[0] + 14.0 * z, (a[1] + b[1]) * 0.5];
                        let hov = inside(a, b);
                        dl.add_rect(a, b, hud::c([30, 26, 18], 0.97)).filled(true).rounding(4.0 * z).build();
                        dl.add_rect(a, b, hud::c(if hov { hud::TEXT } else { dc }, 0.6)).rounding(4.0 * z).build();
                        hud::diamond(&dl, ctr, 9.0 * z, hud::c(dc, 1.0), true);
                        if z >= 0.5 { for (j, l) in lines.iter().enumerate() { hud::text(&dl, [a[0] + 30.0 * z, ty + lh * j as f32], dc, 1.0, l); } }
                        if hov {
                            let mut t = format!("{}\n", c.question);
                            for (oi, op) in c.option.iter().enumerate() { t += &format!("\n{} {}: {}", if made == Some(oi) { "\u{2713}" } else { "\u{25c7}" }, op.label, op.result); }
                            tip = Some(t + "\n\nClick: open the questline to plan this choice");
                            if clicked { open = Some(q.id.clone()); }
                        }
                    }
                }
            }
            // The end of the line, on one row for every column (the guide's ENDS row).
            let (ea, eb) = end_box(k);
            let (et, ec) = if q.ended.is_some() { ("Ended early", hud::EMBER) } else if q.complete() { ("Complete", [130, 186, 116]) } else { ("Ends", hud::DIM) };
            dl.add_rect(ea, eb, hud::c([col[0] / 3, col[1] / 3, col[2] / 3], 0.97)).filled(true).rounding(5.0 * z).build();
            dl.add_rect(ea, eb, hud::c(ec, 0.9)).rounding(5.0 * z).thickness(1.6).build();
            let l1 = format!("{} {et}", if q.complete() { "\u{2713}" } else if q.ended.is_some() { "\u{2715}" } else { "\u{25c7}" });
            let w1 = ui.calc_text_size(&l1)[0];
            hud::text(&dl, [x + (cw - w1) * 0.5, ea[1] + 6.0 * z], ec, 1.0, &l1);
            let short = one_line(ui, &q.name, cw - 40.0 * z);
            let w2 = ui.calc_text_size(&short)[0];
            hud::text(&dl, [x + (cw - w2) * 0.5, ea[1] + 6.0 * z + lh], hud::DIM, 0.95, &short);
            if inside(ea, eb) { tip = Some(q.ended.clone().unwrap_or_else(|| if q.complete() { "Questline complete".into() } else { "Where this questline ends".into() })); }
            // Endings it unlocks, under the row.
            let mut ly = eb[1] + 8.0 * z;
            for e in unlocks(q) {
                for l in hud::wrap_px(ui, &format!("Unlocks: {e}"), cw - 20.0 * z) {
                    let w = ui.calc_text_size(&l)[0];
                    hud::text(&dl, [x + (cw - w) * 0.5, ly], [170, 200, 240], 1.0, &l);
                    ly += lh;
                }
            }
            // Header banner, drawn last and pinned to the top while you scroll down (like a table header).
            let top = o[1].max(view.0[1]);
            let (ha, hb) = ([x, top], [x + cw, top + header_h - 12.0 * z]);
            dl.add_rect(ha, hb, hud::c([col[0] / 3, col[1] / 3, col[2] / 3], 1.0)).filled(true).rounding(6.0 * z).build();
            dl.add_rect(ha, [hb[0], ha[1] + 4.0 * z], hud::c(col, 1.0)).filled(true).rounding(2.0).build();
            let hh = inside(ha, hb);
            dl.add_rect(ha, hb, hud::c(if hh || col_lit(k) { hud::TEXT } else { col }, if hh { 1.0 } else { 0.75 })).rounding(6.0 * z).thickness(1.2).build();
            let name = one_line(ui, &q.name, cw - 16.0 * z);
            let tw = ui.calc_text_size(&name)[0];
            hud::text(&dl, [x + (cw - tw) * 0.5, top + 8.0 * z], [245, 236, 214], 1.0, &name);
            let (gl, gc) = status(q);
            let sub = format!("{gl}  {}/{}", q.done, q.steps.len());
            let sw = ui.calc_text_size(&sub)[0];
            hud::text(&dl, [x + (cw - sw) * 0.5, top + 8.0 * z + lh], gc, 1.0, &sub);
            if hh { tip = Some(format!("{}\n{}\nClick: open this questline", q.name, q.summary)); if clicked { open = Some(q.id.clone()); } }
        }
        ui.set_window_font_scale(1.0);
    });
    if let Some(t) = tip { ui.tooltip(|| { ui.text(t); }); }
    if let Some(w) = set_wp { st.waypoint = Some(w); }
    st.flow.press = press;
    st.flow.rescroll = match (new_zoom, st.flow.rescroll) {
        (Some((nz, sc)), _) => { st.flow.zoom = nz; Some((sc, 3)) }
        (None, Some((sc, n))) if n > 1 => Some((sc, n - 1)),
        _ => None,
    };
    if let Some(id) = open { st.flow.sel = Some(id); st.flow.detail = true; }
}

/// Distance from point p to the segment a-b.
fn seg_dist(p: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let t = (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / (dx * dx + dy * dy).max(1e-6)).clamp(0.0, 1.0);
    ((p[0] - a[0] - t * dx).powi(2) + (p[1] - a[1] - t * dy).powi(2)).sqrt()
}

#[cfg(test)]
mod seg_tests {
    #[test]
    fn segment_distance() {
        assert_eq!(super::seg_dist([5.0, 3.0], [0.0, 0.0], [10.0, 0.0]), 3.0); // over a horizontal run
        assert_eq!(super::seg_dist([14.0, 0.0], [0.0, 0.0], [10.0, 0.0]), 4.0); // past its end
    }
}
