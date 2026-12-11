//! Flowchart of one questline at a time, top to bottom: every step as a card (done / next / later /
//! lost, live from the save), "needs X first" links beside the step that needs them, and split points
//! as a gold diamond that branches into one card per option. Choices you haven't reached stay hidden
//! (no spoilers) unless you ask to see them.
use super::imgui::{MouseButton, Ui};

use super::{hud, matches, UiState, Waypoint};
use crate::{quests::{choices, Choice, QuestView}, world::UiData};

#[derive(Default)]
pub struct FlowState { filter: u8, only_started: bool, pub spoilers: bool, sel: Option<String> }

const GROUPS: [(&str, &str); 4] = [("Main Story", "Main story"), ("Ending", "Endings"), ("NPC Quest", "NPC questlines"), ("Shadow of the Erdtree", "Shadow of the Erdtree")];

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
    let h = ui.content_region_avail()[1];
    let lw = (ui.content_region_avail()[0] * 0.26).max(260.0);
    ui.child_window("flow_list").size([lw, h]).build(|| list(ui, st, d));
    ui.same_line();
    ui.child_window("flow_chart").size([0.0, h]).build(|| {
        let q = st.flow.sel.as_ref().and_then(|id| d.quests.iter().find(|q| &q.id == id))
            .or_else(|| st.tracked().first().and_then(|id| d.quests.iter().find(|q| &q.id == id)))
            .or_else(|| d.quests.iter().find(|q| q.started && !q.complete()))
            .or(d.quests.first());
        if let Some(q) = q { chart(ui, st, d, q); }
    });
}

fn list(ui: &Ui, st: &mut UiState, d: &UiData) {
    let names = ["Everything", "Main story & endings", "NPC questlines", "Shadow of the Erdtree"];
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
        let show = match st.flow.filter { 1 => g < 2, 2 => g == 2, 3 => g == 3, _ => true };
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
