//! Overview: your character at a glance, how far you are, this session, and what to do next.
use super::imgui::Ui;
use super::{dist_label, em, group, guide, kit, level_cost, UiState, Waypoint, DIM, GOLD, WARN};
use crate::world::{Kind, UiData};

pub(super) fn tab(ui: &Ui, st: &mut UiState, d: &UiData) {
    let e = em(ui);
    if d.char_name.is_empty() { super::empty(ui, "\u{e77b}", "Load a character to see your journey"); return; }
    ui.child_window("home").build(|| {
        let w = ui.content_region_avail()[0];
        let gap = 12.0 * e;
        let cw = ((w - 2.0 * gap) / 3.0).floor();
        // Title, a big line and up to five stat lines, plus the card padding.
        let ch = 6.0 * ui.text_line_height_with_spacing() + 2.0 * ui.text_line_height() + 44.0 * e;
        let stat = |ui: &Ui, k: &str, v: &str| {
            ui.text_colored(DIM, k);
            let tw = ui.calc_text_size(v)[0];
            ui.same_line_with_pos(ui.window_content_region_max()[0] - tw);
            ui.text(v);
        };
        let big = |ui: &Ui, t: &str| { let _f = super::fonts()[2].map(|f| ui.push_font(f)); ui.text(t); };
        kit::card(ui, "c_char", [cw, ch], |ui| {
            kit::card_title(ui, "CHARACTER");
            big(ui, &format!("{}  \u{b7}  level {}", d.char_name, d.level));
            ui.dummy([0.0, 2.0 * e]);
            stat(ui, "Runes held", &group(d.runes));
            if d.level > 0 {
                let need = level_cost(d.level);
                stat(ui, "Next level costs", &group(need));
                let r = (d.runes as f32 / need.max(1) as f32).min(1.0);
                let p = ui.cursor_screen_pos();
                let bw = ui.content_region_avail()[0];
                let dl = ui.get_window_draw_list();
                dl.add_rect([p[0], p[1] + 4.0 * e], [p[0] + bw, p[1] + 8.0 * e], super::imgui::ImColor32::from_rgba(255, 255, 255, 22)).filled(true).rounding(2.0 * e).build();
                dl.add_rect([p[0], p[1] + 4.0 * e], [p[0] + bw * r, p[1] + 8.0 * e], super::imgui::ImColor32::from_rgb(214, 178, 108)).filled(true).rounding(2.0 * e).build();
                ui.dummy([0.0, 10.0 * e]);
                ui.text_colored(if d.runes >= need { GOLD } else { DIM }, if d.runes >= need { "Enough for a level: rest at a grace.".to_string() } else { format!("{} more to level up", group(need - d.runes)) });
            }
        });
        ui.same_line_with_spacing(0.0, gap);
        let bosses = d.places.iter().filter(|p| p.kind == Kind::Boss);
        let (bd, bt) = bosses.fold((0, 0), |(a, b), p| (a + p.done as usize, b + 1));
        let graces = d.places.iter().filter(|p| p.kind == Kind::Grace);
        let (gd, gt) = graces.fold((0, 0), |(a, b), p| (a + p.done as usize, b + 1));
        // Endings are alternatives (one per playthrough), so they don't count toward questlines done.
        let qs = d.quests.iter().filter(|q| q.kind != "Ending");
        let (qd, qt) = qs.fold((0, 0), |(a, b), q| (a + q.complete() as usize, b + 1));
        kit::card(ui, "c_prog", [cw, ch], |ui| {
            kit::card_title(ui, "PROGRESS");
            let t = d.play_time_ms / 1000;
            big(ui, &format!("{}h {:02}m played", t / 3600, t / 60 % 60));
            ui.dummy([0.0, 2.0 * e]);
            stat(ui, "Bosses defeated", &format!("{bd} / {bt}"));
            stat(ui, "Graces found", &format!("{gd} / {gt}"));
            stat(ui, "Questlines done", &format!("{qd} / {qt}"));
            stat(ui, "Deaths", &d.deaths.to_string());
            if d.ng > 0 { stat(ui, "Journey", &format!("NG+{}", d.ng)); }
        });
        ui.same_line_with_spacing(0.0, gap);
        kit::card(ui, "c_sess", [cw, ch], |ui| {
            kit::card_title(ui, "THIS SESSION");
            match st.session {
                Some((t0, d0, b0)) => {
                    let t = d.play_time_ms.saturating_sub(t0) / 1000;
                    big(ui, &format!("{}h {:02}m", t / 3600, t / 60 % 60));
                    ui.dummy([0.0, 2.0 * e]);
                    stat(ui, "Runes earned", &group(st.session_runes.min(u32::MAX as u64) as u32));
                    stat(ui, "Bosses beaten", &bd.saturating_sub(b0).to_string());
                    stat(ui, "Deaths", &d.deaths.saturating_sub(d0).to_string());
                }
                None => ui.text_colored(DIM, "Starts when you load in."),
            }
        });

        kit::section(ui, "Up next");
        let plan = guide::plan(st, d);
        if plan.is_empty() { ui.text_colored(DIM, "Nothing pressing. Pick a quest to follow in Quests, or see Where to go."); }
        let mut go: Option<Waypoint> = None;
        let mut open: Option<String> = None;
        for (i, g) in plan.iter().take(5).enumerate() {
            let _id = ui.push_id_usize(i);
            let p0 = ui.cursor_screen_pos();
            let x0 = ui.cursor_pos()[0];
            let full = ui.content_region_avail()[0];
            let bw = 96.0 * e;
            ui.group(|| {
                let _w = ui.push_text_wrap_pos_with_pos(x0 + full - 2.0 * bw - 24.0 * e);
                ui.text_colored(GOLD, &g.quest.name);
                if let Some(f) = g.for_quest { ui.same_line(); ui.text_colored(DIM, format!("for {}", f.name)); }
                ui.text(&g.step);
                if let Some((l, p)) = &g.place {
                    let dist = d.player.filter(|q| q.world == p.world).map(|q| format!("  \u{b7}  {}", dist_label(q.dist2d(p)))).unwrap_or_default();
                    ui.text_colored(DIM, format!("\u{25c6} {l}{dist}"));
                }
                if let Some(wn) = &g.warn { ui.text_colored(WARN, format!("\u{26a0} {wn}")); }
            });
            let y = ui.cursor_pos()[1];
            ui.set_cursor_screen_pos([p0[0] + full - 2.0 * bw - 6.0 * e, p0[1]]);
            if ui.button_with_size("Details", [bw, 0.0]) { open = Some(g.quest.id.clone()); }
            ui.same_line_with_spacing(0.0, 6.0 * e);
            if let Some((l, p)) = &g.place {
                if kit::primary(ui, "Go", bw) { go = Some(Waypoint { label: format!("{}: {}", g.quest.name, l), pos: *p }); }
            }
            ui.set_cursor_pos([x0, y.max(ui.cursor_pos()[1])]);
            ui.dummy([0.0, 6.0 * e]);
        }
        if let Some(w) = go { st.waypoint = Some(w); }
        if let Some(id) = open { st.selected_quest = Some(id); st.page = crate::hotkeys::TAB_QUESTS; }
    });
}
