//! Flowchart of every questline: one lane per quest, steps left to right, coloured live from the save
//! (done / next / not yet / lost). Gold diamonds are split points: hover to see each option's outcome
//! and the questlines it ends (red lines), click to cycle your plan. Curves show "needs X first".
use super::imgui::{MouseButton, Ui};

use super::{c32, matches, wrap, UiState, Waypoint};
use crate::{quests::choices, world::UiData};

#[derive(Default)]
pub struct FlowState { filter: u8, only_started: bool }

const GROUPS: [(&str, &str); 4] = [("Main Story", "Main story"), ("Ending", "Endings"), ("NPC Quest", "NPC questlines"), ("Shadow of the Erdtree", "Shadow of the Erdtree")];

pub fn tab(ui: &Ui, st: &mut UiState, d: &UiData) {
    for (i, name) in ["Everything", "Main story & endings", "NPC questlines", "Shadow of the Erdtree"].iter().enumerate() {
        if i > 0 { ui.same_line(); }
        if ui.radio_button_bool(name, st.flow.filter == i as u8) { st.flow.filter = i as u8; }
    }
    ui.same_line();
    ui.checkbox("Only started", &mut st.flow.only_started);
    legend(ui);

    let em = ui.calc_text_size("abcdefghijklmnopqrstuvwxyz")[0] / 26.0;
    let lh = ui.text_line_height();
    let (nw, nh, gap, lbl) = (24.0 * em + 14.0, lh * 2.0 + 12.0, 3.0 * em, 30.0 * em);
    let row = nh + 2.4 * lh;
    let tracked = st.tracked();
    let plans = st.plans();

    // Lanes in display order, with group headers.
    let mut lanes: Vec<(Option<&str>, Option<usize>)> = vec![];
    for (g, (kind, title)) in GROUPS.iter().enumerate() {
        let show = match st.flow.filter { 1 => g < 2, 2 => g == 2, 3 => g == 3, _ => true };
        if !show { continue; }
        let qs: Vec<usize> = d.quests.iter().enumerate()
            .filter(|(_, q)| q.kind == *kind && (!st.flow.only_started || q.started) && matches(&st.query, &[&q.name, &q.region, &q.summary]))
            .map(|(i, _)| i).collect();
        if qs.is_empty() { continue; }
        lanes.push((Some(title), None));
        lanes.extend(qs.into_iter().map(|i| (None, Some(i))));
    }

    ui.child_window("flow").horizontal_scrollbar(true).build(|| {
        let o = ui.cursor_screen_pos();
        let dl = ui.get_window_draw_list();
        let mouse = ui.io().mouse_pos;
        let hovered_win = ui.is_window_hovered();
        let inside = |a: [f32; 2], b: [f32; 2]| hovered_win && mouse[0] >= a[0] && mouse[0] <= b[0] && mouse[1] >= a[1] && mouse[1] <= b[1];
        // Lane y for each quest, node rect for each (quest, step).
        let mut y = o[1];
        let mut lane_y: Vec<(usize, f32)> = vec![];
        let mut heads: Vec<(&str, f32)> = vec![];
        for (h, q) in &lanes {
            if let Some(h) = h { heads.push((h, y)); y += lh * 1.8; }
            if let Some(q) = q { lane_y.push((*q, y)); y += row; }
        }
        let node = |qi: usize, si: usize| -> Option<[f32; 4]> {
            let (_, ly) = lane_y.iter().find(|(q, _)| *q == qi)?;
            let x = o[0] + lbl + si as f32 * (nw + gap);
            Some([x, *ly, x + nw, *ly + nh])
        };
        let qid = |id: &str| d.quests.iter().position(|q| q.id == id);
        let mut max_x = o[0] + lbl;
        let mut hover_any = false;
        let mut tip: Option<Box<dyn Fn(&Ui) + '_>> = None;

        for (h, hy) in &heads { dl.add_text([o[0], *hy], c32([236, 214, 160], 1.0), h); }

        // "Needs X first" curves, drawn under the nodes.
        for &(qi, _) in &lane_y {
            for (si, s) in d.quests[qi].steps.iter().enumerate() {
                let Some(r) = s.requires.as_deref().and_then(qid) else { continue };
                let (Some(a), Some(b)) = (node(r, d.quests[r].steps.len() - 1), node(qi, si)) else { continue };
                let (p0, p1) = ([a[2], (a[1] + a[3]) * 0.5], [b[0], (b[1] + b[3]) * 0.5]);
                let col = if d.quests[r].complete() { c32([110, 170, 110], 0.55) } else { c32([150, 200, 255], 0.55) };
                dl.add_bezier_curve(p0, [p0[0] + 60.0, p0[1]], [p1[0] - 60.0, p1[1]], p1, col).thickness(1.6).build();
            }
        }

        for &(qi, ly) in &lane_y {
            let q = &d.quests[qi];
            let next = q.next_index().filter(|_| q.ended.is_none());
            let following = tracked.contains(&q.id);
            // Lane label: click to follow / unfollow.
            let (a, b) = ([o[0], ly], [o[0] + lbl - 1.0 * em, ly + nh]);
            let hov = inside(a, b);
            if following { dl.add_rect([a[0] - 2.0, a[1] - 2.0], [b[0], b[1] + 2.0], c32([236, 214, 160], 0.12)).filled(true).rounding(4.0).build(); }
            let (stxt, scol) = if q.ended.is_some() { ("lost", [230, 110, 90]) } else if q.complete() { ("done", [120, 200, 120]) } else if q.started { ("in progress", [236, 214, 160]) } else { ("not started", [150, 145, 138]) };
            let name = wrap(&q.name, 28).into_iter().next().unwrap_or_default();
            dl.add_text([a[0], a[1] + 2.0], c32(if hov { [255, 240, 200] } else { [225, 222, 215] }, 1.0), format!("{}{}", if following { "\u{25c6} " } else { "" }, name));
            dl.add_text([a[0], a[1] + lh + 6.0], c32(scol, 1.0), format!("{}/{}  {}", q.done, q.steps.len(), stxt));
            if hov {
                hover_any = true;
                let (sum, f) = (q.summary.clone(), following);
                tip = Some(Box::new(move |ui: &Ui| { ui.text_wrapped(&sum); ui.text_disabled(if f { "Click: stop following" } else { "Click: follow this questline" }); }));
                if ui.is_mouse_clicked(MouseButton::Left) { st.toggle_track(&q.id); }
            }

            for (si, s) in q.steps.iter().enumerate() {
                let r = node(qi, si).unwrap();
                max_x = max_x.max(r[2]);
                if si > 0 { dl.add_line([r[0] - gap, (r[1] + r[3]) * 0.5], [r[0], (r[1] + r[3]) * 0.5], c32([120, 115, 105], 0.8)).thickness(1.5).build(); }
                let lost = q.ended.is_some() && !s.done;
                let (fill, border, text) = if s.done { ([28, 52, 30], [90, 160, 90], [190, 225, 190]) }
                    else if lost { ([50, 22, 18], [170, 80, 60], [190, 150, 140]) }
                    else if Some(si) == next && q.started { ([62, 50, 22], [255, 214, 120], [255, 240, 210]) }
                    else if Some(si) == next { ([34, 32, 28], [200, 180, 130], [220, 215, 205]) }
                    else { ([24, 23, 21], [80, 76, 70], [165, 160, 152]) };
                let hov = inside([r[0], r[1]], [r[2], r[3]]);
                dl.add_rect([r[0], r[1]], [r[2], r[3]], c32(fill, 0.95)).filled(true).rounding(5.0).build();
                dl.add_rect([r[0], r[1]], [r[2], r[3]], c32(if hov { [255, 255, 255] } else { border }, 1.0)).rounding(5.0)
                    .thickness(if Some(si) == next { 2.5 } else { 1.2 }).build();
                let mut lines = wrap(&s.text, 26);
                if lines.len() > 2 { lines.truncate(2); lines[1].push_str("..."); }
                for (i, l) in lines.iter().enumerate() { dl.add_text([r[0] + 7.0, r[1] + 6.0 + i as f32 * lh], c32(text, 1.0), l); }
                if s.warn.is_some() && !s.done { dl.add_text([r[2] - 1.1 * em, r[1] + 2.0], c32([255, 150, 90], 1.0), "!"); }
                if hov {
                    hover_any = true;
                    let (t, at, w, st_txt) = (s.text.clone(), s.at_label.clone(), s.warn.clone(), if s.done { if s.auto { "Done (from your save)" } else { "Done" } } else if lost { "Lost: this questline has ended" } else { "Not done yet" });
                    let has_at = s.at.is_some();
                    tip = Some(Box::new(move |ui: &Ui| {
                        ui.text_wrapped(&t);
                        ui.text_disabled(st_txt);
                        if let Some(a) = &at { ui.text_disabled(format!("Where: {a}")); }
                        if let Some(w) = &w { ui.text_colored(super::WARN, format!("\u{26a0} {w}")); }
                        if has_at { ui.text_disabled("Click: put it on the map"); }
                    }));
                    if ui.is_mouse_clicked(MouseButton::Left) {
                        if let Some(p) = s.at { st.waypoint = Some(Waypoint { label: format!("{}: {}", q.name, s.at_label.clone().unwrap_or_default()), pos: p }); }
                    }
                }
            }

            // Split points on this lane.
            for c in choices().iter().filter(|c| c.quest == q.id) {
                let Some(r) = node(qi, c.step.min(q.steps.len().saturating_sub(1))) else { continue };
                let (cx, cy, k) = ((r[0] + r[2]) * 0.5, r[3] + 0.9 * lh, 0.6 * lh);
                let made = d.choices_made.get(&c.id).copied();
                let pick = made.or(plans.get(&c.id).copied());
                let col = if made.is_some() { [120, 200, 120] } else if pick.is_some() { [255, 214, 120] } else { [255, 160, 80] };
                let hov = inside([cx - k, cy - k], [cx + k, cy + k]);
                dl.add_line([cx, r[3]], [cx, cy - k], c32(col, 0.8)).thickness(1.5).build();
                dl.add_triangle([cx - k, cy], [cx, cy - k], [cx + k, cy], c32(col, 1.0)).filled(true).build();
                dl.add_triangle([cx - k, cy], [cx + k, cy], [cx, cy + k], c32(col, 1.0)).filled(true).build();
                let label = pick.map(|i| c.option[i].label.clone()).unwrap_or_else(|| "choice".into());
                dl.add_text([cx + k + 4.0, cy - lh * 0.5], c32(col, 1.0), wrap(&label, 30).into_iter().next().unwrap_or_default());
                // Red lines to the questlines your pick (or the hovered choice's options) would end.
                for (i, op) in c.option.iter().enumerate() {
                    if !(hov || pick == Some(i)) { continue; }
                    for e in &op.ends {
                        let Some((_, ey)) = qid(e).and_then(|e| lane_y.iter().find(|(q, _)| *q == e)) else { continue };
                        dl.add_bezier_curve([cx, cy], [cx - 120.0, cy], [o[0] + lbl + 80.0, ey + nh * 0.5], [o[0] + lbl - em, ey + nh * 0.5], c32([240, 90, 70], if pick == Some(i) { 0.9 } else { 0.5 })).thickness(1.8).build();
                    }
                }
                if hov {
                    hover_any = true;
                    tip = Some(Box::new(move |ui: &Ui| {
                        ui.text_colored(super::GOLD, &c.question);
                        for (i, o) in c.option.iter().enumerate() {
                            let tag = if made == Some(i) { " [chosen in game]" } else if made.is_none() && pick == Some(i) { " [your plan]" } else { "" };
                            ui.text(format!("{}{}", o.label, tag));
                            ui.text_disabled(format!("   {}", o.result));
                            let ends: Vec<&str> = o.ends.iter().filter_map(|e| d.quests.iter().find(|q| &q.id == e)).map(|q| q.name.as_str()).collect();
                            if !ends.is_empty() { ui.text_colored(super::WARN, format!("   Ends: {}", ends.join(", "))); }
                        }
                        if made.is_none() { ui.text_disabled("Click: cycle your plan (the tracker warns you before you get there)"); }
                    }));
                    if made.is_none() && ui.is_mouse_clicked(MouseButton::Left) {
                        let nextp = match plans.get(&c.id) { None => Some(0), Some(&i) if i + 1 < c.option.len() => Some(i + 1), _ => None };
                        st.set_plan(&c.id, nextp);
                    }
                }
            }
        }
        if let Some(t) = tip { ui.tooltip(|| t(ui)); }
        // Drag empty space to pan.
        if hovered_win && !hover_any && ui.is_mouse_dragging(MouseButton::Left) {
            let dlt = ui.io().mouse_delta;
            ui.set_scroll_x(ui.scroll_x() - dlt[0]);
            ui.set_scroll_y(ui.scroll_y() - dlt[1]);
        }
        ui.dummy([max_x - o[0] + 20.0, y - o[1] + 10.0]);
    });
}

fn legend(ui: &Ui) {
    let items: [([f32; 4], &str); 6] = [
        ([0.45, 0.75, 0.45, 1.0], "done"), ([1.0, 0.84, 0.47, 1.0], "next"), ([0.6, 0.58, 0.54, 1.0], "later"),
        ([0.9, 0.42, 0.33, 1.0], "lost"), ([1.0, 0.63, 0.31, 1.0], "<> choice (click: plan)"), ([0.6, 0.78, 1.0, 1.0], "curve: needs that first"),
    ];
    for (i, (c, t)) in items.iter().enumerate() {
        if i > 0 { ui.same_line(); }
        ui.text_colored(*c, *t);
    }
    ui.text_disabled("Click a quest name to follow it, a step to put it on the map. Drag to scroll.");
}
