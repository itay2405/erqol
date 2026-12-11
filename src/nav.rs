//! Walking routes over the game's own navmeshes, the ones enemies path on (erqol_nav.bin, built by
//! tools/mapx/navgraph.py). Routes go around cliffs, water and walls; links the navmesh lacks (lifts,
//! ladders, drops, waygates) are learned the first time you use them and kept in erqol_nav_links.txt.
//! Searches run on a worker thread; the UI reads the latest route.
use std::{
    collections::{BinaryHeap, HashMap},
    sync::{Arc, Mutex, OnceLock, mpsc},
};

use crate::world::GPos;

const CELL: f32 = 32.0;
/// How close a walkable node must be to each point of a straight shortcut (nodes are ~16 m apart).
const LOS_R: f32 = 9.0;
/// How far ahead along the route the arrow and auto-walk aim (metres).
pub const LOOKAHEAD: f32 = 14.0;

struct Graph {
    pos: Vec<[f32; 3]>,
    world: Vec<u8>,
    first: Vec<u32>,
    link: Vec<u32>,
    grid: HashMap<(u8, i32, i32), Vec<u32>>,
    /// Node is part of a large connected area (not a rock top, roof or seam sliver).
    big: Vec<bool>,
    portals: Vec<Portal>,
    /// (from, to) node pairs of lift (true) and ladder (false) links.
    portal_of: HashMap<(u32, u32), bool>,
}

/// How a route point is reached from the one before it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hop { Walk, Lift, Ladder, Drop, Learned }

impl Hop {
    /// Not plain walking: the guidance stops here and tells you what to do.
    pub fn special(self) -> bool { self != Hop::Walk }
    /// You have to do something here (ride, climb, find the way you used before); drops you just walk off.
    pub fn stops(self) -> bool { matches!(self, Hop::Lift | Hop::Ladder | Hop::Learned) }
    /// What to do at the start of this step (going `up` or down).
    pub fn verb(self, up: bool) -> &'static str {
        match (self, up) {
            (Hop::Lift, true) => "Take the lift up",
            (Hop::Lift, false) => "Take the lift down",
            (Hop::Ladder, true) => "Climb the ladder",
            (Hop::Ladder, false) => "Climb down the ladder",
            (Hop::Drop, _) => "Drop down here",
            _ => "Use the lift, ladder or portal here (you took it before)",
        }
    }
}

/// A lift or ladder from the navigation pack: its bottom and top.
#[derive(Clone, Copy)]
pub struct Portal { pub lift: bool, pub lo: GPos, pub hi: GPos }

#[derive(Clone)]
pub struct Route {
    pub to: GPos,
    /// Route points from the player's end to the target's end.
    pub pts: Vec<GPos>,
    /// How each point is reached from the previous one (Learned: a lift, ladder, drop or portal you used).
    pub hops: Vec<Hop>,
    /// No walkable way found: the route stops at the closest reachable spot.
    pub partial: bool,
    pub found: bool,
}

static GRAPH: OnceLock<Option<Graph>> = OnceLock::new();

/// Lifts and ladders of the navigation pack (empty until it loads).
pub fn portals() -> &'static [Portal] { GRAPH.get().and_then(|g| g.as_ref()).map_or(&[], |g| &g.portals) }
pub static ROUTE: Mutex<Option<Arc<Route>>> = Mutex::new(None);
static LEARNED: Mutex<Vec<(u32, u32)>> = Mutex::new(Vec::new());
static TX: OnceLock<Mutex<mpsc::Sender<Job>>> = OnceLock::new();

enum Job { Route(GPos, GPos), Check(GPos, GPos, f32) }

fn path() -> std::path::PathBuf { crate::DIR.get().cloned().unwrap_or_default().join("erqol_nav.bin") }
fn links_path() -> std::path::PathBuf { crate::DIR.get().cloned().unwrap_or_default().join("erqol_nav_links.txt") }

fn load() -> Option<Graph> { load_from(&path()) }

fn load_from(file: &std::path::Path) -> Option<Graph> {
    let d = std::fs::read(file).ok()?;
    if d.len() < 16 || &d[..4] != b"ERNV" { return None; }
    let u = |o: usize| u32::from_le_bytes(d[o..o + 4].try_into().unwrap());
    let (n, m) = (u(8) as usize, u(12) as usize);
    let body = 16 + n * 13 + (n + 1) * 4 + m * 4;
    // Version 2 adds a lift/ladder table: u32 count, then (u8 kind, u8 world, 2 pad, bottom xyz, top xyz).
    let ok = match u(4) { 1 => d.len() == body, 2 => d.len() >= body + 4 && d.len() == body + 4 + u(body) as usize * 28, _ => false };
    if !ok { crate::log!("[nav] erqol_nav.bin has the wrong size"); return None; }
    let f = |o: usize| f32::from_le_bytes(d[o..o + 4].try_into().unwrap());
    let pos: Vec<[f32; 3]> = (0..n).map(|i| { let o = 16 + i * 12; [f(o), f(o + 4), f(o + 8)] }).collect();
    let wo = 16 + n * 12;
    let world = d[wo..wo + n].to_vec();
    let fo = wo + n;
    let first: Vec<u32> = (0..=n).map(|i| u(fo + i * 4)).collect();
    let lo = fo + (n + 1) * 4;
    let link: Vec<u32> = (0..m).map(|i| u(lo + i * 4)).collect();
    let mut grid: HashMap<(u8, i32, i32), Vec<u32>> = HashMap::new();
    for (i, p) in pos.iter().enumerate() {
        grid.entry((world[i], (p[0] / CELL).floor() as i32, (p[2] / CELL).floor() as i32)).or_default().push(i as u32);
    }
    let big = big_areas(&first, &link, BIG_AREA);
    let portals: Vec<Portal> = if u(4) >= 2 {
        (0..u(body) as usize).map(|k| {
            let o = body + 4 + k * 28;
            let w = d[o + 1];
            let g = |o: usize| GPos { world: w, x: f(o), y: f(o + 4), z: f(o + 8) };
            Portal { lift: d[o] != 2, lo: g(o + 4), hi: g(o + 16) }
        }).collect()
    } else { vec![] };
    let mut gr = Graph { pos, world, first, link, grid, big, portals, portal_of: HashMap::new() };
    // Portal ends are node positions: find their nodes to name route steps.
    for p in gr.portals.clone() {
        if let (Some(a), Some(b)) = (gr.nearest(&p.lo, 0.5, false), gr.nearest(&p.hi, 0.5, false)) {
            gr.portal_of.insert((a, b), p.lift);
            gr.portal_of.insert((b, a), p.lift);
        }
    }
    crate::log!("[nav] loaded {n} nodes, {m} links, {} lifts and ladders", gr.portals.len());
    Some(gr)
}

/// Areas of at least this many nodes are real ground; smaller ones are fragments.
const BIG_AREA: usize = 300;

/// Marks nodes whose connected area (walking links, either direction) has at least `min` nodes.
fn big_areas(first: &[u32], link: &[u32], min: usize) -> Vec<bool> {
    let n = first.len() - 1;
    let mut par: Vec<u32> = (0..n as u32).collect();
    fn find(par: &mut [u32], mut x: u32) -> u32 {
        while par[x as usize] != x { par[x as usize] = par[par[x as usize] as usize]; x = par[x as usize]; }
        x
    }
    for u in 0..n {
        for &l in &link[first[u] as usize..first[u + 1] as usize] {
            let (a, b) = (find(&mut par, u as u32), find(&mut par, l & 0x7FFF_FFFF));
            if a != b { par[a as usize] = b; }
        }
    }
    let roots: Vec<u32> = (0..n as u32).map(|i| find(&mut par, i)).collect();
    let mut size = vec![0usize; n];
    for &r in &roots { size[r as usize] += 1; }
    roots.iter().map(|&r| size[r as usize] >= min).collect()
}

impl Graph {
    /// What a special step u -> v is: a lift or ladder from the pack, a drop (one-way pack link) or learned.
    fn hop_kind(&self, u: u32, v: u32) -> Hop {
        if let Some(&lift) = self.portal_of.get(&(u, v)) { return if lift { Hop::Lift } else { Hop::Ladder }; }
        let pack = self.link[self.first[u as usize] as usize..self.first[u as usize + 1] as usize].iter().any(|&l| l == v | 0x8000_0000);
        if pack { Hop::Drop } else { Hop::Learned }
    }
    /// Closest node to a point, preferring the same floor (height counts double). With `ground`, nodes in
    /// small fragments count as 12 m further away, so a route starts on real ground nearby rather than on a
    /// rock top it can't leave.
    fn nearest(&self, p: &GPos, max: f32, ground: bool) -> Option<u32> {
        let (cx, cz) = ((p.x / CELL).floor() as i32, (p.z / CELL).floor() as i32);
        let r = (max / CELL).ceil() as i32;
        let mut best: Option<(f32, u32)> = None;
        for dx in -r..=r {
            for dz in -r..=r {
                let Some(v) = self.grid.get(&(p.world, cx + dx, cz + dz)) else { continue };
                for &i in v {
                    let q = self.pos[i as usize];
                    let d = (q[0] - p.x).powi(2) + (q[2] - p.z).powi(2) + (2.0 * (q[1] - p.y)).powi(2);
                    if d >= max * max { continue; }
                    let d = d.sqrt() + if ground && !self.big[i as usize] { 12.0 } else { 0.0 };
                    if best.is_none_or(|b| d < b.0) { best = Some((d, i)); }
                }
            }
        }
        best.map(|b| b.1)
    }
    /// Ground under a straight line between two nodes: every 2 m there must be a walkable node close by
    /// at about the line's height (no gaps, drops or walls on the way).
    fn clear_line(&self, a: u32, b: u32) -> bool {
        let (p, q) = (self.pos[a as usize], self.pos[b as usize]);
        let w = self.world[a as usize];
        if w != self.world[b as usize] { return false; }
        let len = ((q[0] - p[0]).powi(2) + (q[2] - p[2]).powi(2)).sqrt();
        let steps = (len / 2.0).ceil().max(1.0) as usize;
        let (r2, dy) = (LOS_R * LOS_R, 3.0);
        for k in 1..steps {
            let t = k as f32 / steps as f32;
            let s = [p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t, p[2] + (q[2] - p[2]) * t];
            let (cx, cz) = ((s[0] / CELL).floor() as i32, (s[2] / CELL).floor() as i32);
            let mut ok = false;
            'cells: for ox in -1..=1 {
                for oz in -1..=1 {
                    let Some(v) = self.grid.get(&(w, cx + ox, cz + oz)) else { continue };
                    for &i in v {
                        let n = self.pos[i as usize];
                        if (n[0] - s[0]).powi(2) + (n[2] - s[2]).powi(2) <= r2 && (n[1] - s[1]).abs() <= dy { ok = true; break 'cells; }
                    }
                }
            }
            if !ok { return false; }
        }
        true
    }

    /// Any-angle shortening: from each point jump to the farthest later point in clear line of sight.
    fn straighten(&self, nodes: &[(u32, bool)]) -> Vec<(u32, bool)> {
        let mut out = vec![nodes[0]];
        let mut i = 0;
        while i + 1 < nodes.len() {
            let mut j = i + 1;
            // Special steps (lifts, ladders, drops, learned) are kept whole: never straighten past their start.
            let stop = (i + 1..nodes.len()).find(|&k| nodes[k].1).map_or(nodes.len() - 1, |k| (k - 1).max(i + 1)).min(i + 80);
            for k in (i + 2..=stop).rev() {
                if self.clear_line(nodes[i].0, nodes[k].0) { j = k; break; }
            }
            out.push(nodes[j]);
            i = j;
        }
        out
    }

    fn gpos(&self, i: u32) -> GPos { let p = self.pos[i as usize]; GPos { world: self.world[i as usize], x: p[0], y: p[1], z: p[2] } }
    fn dist(&self, a: u32, b: u32) -> f32 {
        let (p, q) = (self.pos[a as usize], self.pos[b as usize]);
        ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2)).sqrt()
    }
}

/// Reusable search buffers (stamped by search number, so nothing is cleared between searches).
struct Search { g: Vec<f32>, prev: Vec<u32>, via: Vec<bool>, stamp: Vec<u32>, n: u32 }

#[derive(PartialEq)]
struct Open(f32, u32);
impl Eq for Open {}
impl PartialOrd for Open { fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> { Some(self.cmp(o)) } }
impl Ord for Open { fn cmp(&self, o: &Self) -> std::cmp::Ordering { o.0.total_cmp(&self.0) } }

impl Search {
    fn new(n: usize) -> Self { Search { g: vec![0.0; n], prev: vec![0; n], via: vec![false; n], stamp: vec![0; n], n: 0 } }

    /// A* from `s` to `t`. Returns the node list (and which steps used a learned link) and whether `t` was
    /// reached; if not, the path to the reachable node closest to `t`. `budget` caps expansions.
    fn run(&mut self, gr: &Graph, extra: &HashMap<u32, Vec<u32>>, s: u32, t: u32, budget: usize, max_cost: f32) -> (Vec<(u32, bool)>, bool) {
        self.n += 1;
        let stamp = self.n;
        let tp = gr.pos[t as usize];
        let same_world = gr.world[s as usize] == gr.world[t as usize];
        let h = |i: u32| if same_world { let p = gr.pos[i as usize]; ((p[0] - tp[0]).powi(2) + (p[1] - tp[1]).powi(2) + (p[2] - tp[2]).powi(2)).sqrt() } else { 0.0 };
        let mut open = BinaryHeap::new();
        self.g[s as usize] = 0.0;
        self.stamp[s as usize] = stamp;
        self.via[s as usize] = false;
        open.push(Open(h(s), s));
        let (mut best, mut best_h) = (s, h(s));
        let mut reached = false;
        let mut expanded = 0;
        while let Some(Open(f, u)) = open.pop() {
            let gu = self.g[u as usize];
            if f - h(u) > gu + 0.01 { continue; } // stale entry
            if u == t { reached = true; break; }
            expanded += 1;
            if expanded > budget || gu > max_cost { break; }
            let hu = h(u);
            if hu < best_h { best_h = hu; best = u; }
            // (node, special step, cost): drops, lifts and ladders from the pack cost their length; learned
            // links a little extra so a real walking way wins when it's about as short.
            let walk = gr.link[gr.first[u as usize] as usize..gr.first[u as usize + 1] as usize].iter()
                .map(|&l| {
                    let v = l & 0x7FFF_FFFF;
                    // One-way pack links are a step only when it's a lift, a ladder or a real drop (small ledges are walking).
                    let special = l & 0x8000_0000 != 0 && (gr.pos[u as usize][1] - gr.pos[v as usize][1] >= 2.5 || gr.portal_of.contains_key(&(u, v)));
                    (v, special, None)
                });
            let learned = extra.get(&u).into_iter().flatten().map(|&v| (v, true, Some(10.0)));
            for (v, jump, cost) in walk.chain(learned) {
                let ng = gu + cost.unwrap_or_else(|| gr.dist(u, v));
                let vi = v as usize;
                if self.stamp[vi] != stamp || ng < self.g[vi] {
                    self.stamp[vi] = stamp;
                    self.g[vi] = ng;
                    self.prev[vi] = u;
                    self.via[vi] = jump;
                    open.push(Open(ng + h(v), v));
                }
            }
        }
        let end = if reached { t } else { best };
        let mut out = vec![(end, self.via[end as usize])];
        let mut c = end;
        while c != s {
            c = self.prev[c as usize];
            out.push((c, self.via[c as usize]));
        }
        out.reverse();
        (out, reached)
    }
}

/// Drop points that barely bend the line (keeps learned hops and big height changes).
fn simplify(pts: &[(GPos, Hop)], tol: f32) -> Vec<(GPos, Hop)> {
    if pts.len() < 3 { return pts.to_vec(); }
    let (a, b) = (pts[0].0, pts[pts.len() - 1].0);
    let (dx, dz) = (b.x - a.x, b.z - a.z);
    let l2 = (dx * dx + dz * dz).max(1e-3);
    let mut worst = (0.0f32, 0usize);
    for (i, (p, hop)) in pts.iter().enumerate().take(pts.len() - 1).skip(1) {
        let t = (((p.x - a.x) * dx + (p.z - a.z) * dz) / l2).clamp(0.0, 1.0);
        let (qx, qy, qz) = (a.x + dx * t, a.y + (b.y - a.y) * t, a.z + dz * t);
        let mut d = ((p.x - qx).powi(2) + (p.z - qz).powi(2)).sqrt().max((p.y - qy).abs() * 0.5);
        if hop.special() || pts[i + 1].1.special() { d = f32::MAX; }
        if d > worst.0 { worst = (d, i); }
    }
    if worst.0 <= tol { return vec![pts[0], pts[pts.len() - 1]]; }
    let mut l = simplify(&pts[..=worst.1], tol);
    l.pop();
    l.extend(simplify(&pts[worst.1..], tol));
    l
}

fn extra_map() -> HashMap<u32, Vec<u32>> {
    let mut m: HashMap<u32, Vec<u32>> = HashMap::new();
    for &(a, b) in LEARNED.lock().unwrap().iter() { m.entry(a).or_default().push(b); }
    m
}

fn worker(rx: mpsc::Receiver<Job>) {
    let Some(gr) = GRAPH.get_or_init(load).as_ref() else { crate::log!("[nav] no erqol_nav.bin: straight-line guidance only"); return };
    load_learned(gr);
    let mut s = Search::new(gr.pos.len());
    while let Ok(mut job) = rx.recv() {
        // Only the newest route request matters.
        while let Ok(j) = rx.try_recv() { if matches!(j, Job::Route(..)) || matches!(job, Job::Check(..)) { job = j; } }
        match job {
            Job::Route(from, to) => {
                let t0 = std::time::Instant::now();
                let route = match (gr.nearest(&from, 60.0, true), gr.nearest(&to, 150.0, true)) {
                    (Some(a), Some(b)) => {
                        let (nodes, reached) = s.run(gr, &extra_map(), a, b, 3_000_000, f32::MAX);
                        let nodes = gr.straighten(&nodes);
                        let mut pts: Vec<(GPos, Hop)> = nodes.iter().enumerate().map(|(k, &(n, j))| {
                            let from = if k > 0 { nodes[k - 1].0 } else { n };
                            (gr.gpos(n), if !j { Hop::Walk } else { gr.hop_kind(from, n) })
                        }).collect();
                        if reached { pts.push((to, Hop::Walk)); }
                        let pts = simplify(&pts, 3.0);
                        Route { to, hops: pts.iter().map(|p| p.1).collect(), pts: pts.into_iter().map(|p| p.0).collect(), partial: !reached, found: true }
                    }
                    _ => Route { to, pts: vec![], hops: vec![], partial: true, found: false },
                };
                let ms = t0.elapsed().as_secs_f32() * 1000.0;
                if ms > 50.0 { crate::log!("[nav] route of {} points in {ms:.0} ms (reached: {})", route.pts.len(), !route.partial); }
                *ROUTE.lock().unwrap() = Some(Arc::new(route));
            }
            // You got from `a` to `b` some way the navmesh doesn't know (lift, ladder, drop, waygate): remember it.
            Job::Check(a, b, straight) => {
                let (Some(na), Some(nb)) = (gr.nearest(&a, 12.0, false), gr.nearest(&b, 12.0, false)) else { continue };
                if na == nb { continue; }
                let (_, ok) = s.run(gr, &extra_map(), na, nb, 20_000, straight * 3.0 + 40.0);
                if !ok {
                    LEARNED.lock().unwrap().push((na, nb));
                    let line = format!("{} {} {} {} {} {} {} {}\n", a.world, a.x, a.y, a.z, b.world, b.x, b.y, b.z);
                    use std::io::Write;
                    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(links_path()) { let _ = f.write_all(line.as_bytes()); }
                    crate::log!("[nav] learned a link: {line}");
                }
            }
        }
    }
}

fn load_learned(gr: &Graph) {
    let Ok(t) = std::fs::read_to_string(links_path()) else { return };
    let mut v = LEARNED.lock().unwrap();
    for l in t.lines() {
        let f: Vec<f32> = l.split_whitespace().filter_map(|x| x.parse().ok()).collect();
        if f.len() != 8 { continue; }
        let a = GPos { world: f[0] as u8, x: f[1], y: f[2], z: f[3] };
        let b = GPos { world: f[4] as u8, x: f[5], y: f[6], z: f[7] };
        if let (Some(na), Some(nb)) = (gr.nearest(&a, 12.0, false), gr.nearest(&b, 12.0, false)) { v.push((na, nb)); }
    }
}

fn send(j: Job) {
    let tx = TX.get_or_init(|| {
        let (tx, rx) = mpsc::channel();
        let _ = std::thread::Builder::new().name("erqol-nav".into()).spawn(move || worker(rx));
        Mutex::new(tx)
    });
    let _ = tx.lock().unwrap().send(j);
}

/// The current route if it leads to `to`.
pub fn route_to(to: &GPos) -> Option<Arc<Route>> {
    ROUTE.lock().unwrap().clone().filter(|r| r.found && r.to.world == to.world && r.to.dist2d(to) < 1.0)
}

/// Where you are on a route: the point to head for now, the metres left, and the index of the next point.
pub fn progress(r: &Route, p: &GPos) -> Option<(GPos, f32, usize)> {
    if r.pts.is_empty() { return None; }
    // Closest segment to the player (same world).
    let mut best = (f32::MAX, 0usize, 0.0f32);
    for i in 0..r.pts.len().saturating_sub(1) {
        let (a, b) = (r.pts[i], r.pts[i + 1]);
        if a.world != p.world || r.hops[i + 1].stops() { continue; }
        let (dx, dz) = (b.x - a.x, b.z - a.z);
        let l2 = (dx * dx + dz * dz).max(1e-3);
        let t = (((p.x - a.x) * dx + (p.z - a.z) * dz) / l2).clamp(0.0, 1.0);
        let q = GPos { world: a.world, x: a.x + dx * t, y: a.y + (b.y - a.y) * t, z: a.z + dz * t };
        let d = q.dist2d(p) + (q.y - p.y).abs() * 0.5;
        if d < best.0 { best = (d, i, t); }
    }
    if best.0 == f32::MAX { return Some((r.pts[0], r.pts[0].dist2d(p), 0)); }
    let (_, i, t) = best;
    let lerp = |a: GPos, b: GPos, t: f32| GPos { world: a.world, x: a.x + (b.x - a.x) * t, y: a.y + (b.y - a.y) * t, z: a.z + (b.z - a.z) * t };
    let here = lerp(r.pts[i], r.pts[i + 1], t);
    // Walk ahead LOOKAHEAD metres (stopping at a learned hop, where you have to use the lift/portal).
    let (mut left, mut at, mut seg) = (LOOKAHEAD, here, i);
    let aim = loop {
        if seg + 1 >= r.pts.len() { break r.pts[r.pts.len() - 1]; }
        let nxt = r.pts[seg + 1];
        if r.hops[seg + 1].stops() { break r.pts[seg]; }
        let l = at.dist2d(&nxt);
        if l >= left { break lerp(at, nxt, left / l.max(1e-3)); }
        left -= l;
        at = nxt;
        seg += 1;
    };
    let mut remain = here.dist2d(&r.pts[i + 1]);
    for k in i + 1..r.pts.len() - 1 { if !r.hops[k + 1].stops() { remain += r.pts[k].dist2d(&r.pts[k + 1]); } }
    Some((aim, remain, i + 1))
}

#[derive(Default)]
pub struct Tracker { last_to: Option<GPos>, last_req: f64, sample: Option<(GPos, f64)> }

impl Tracker {
    /// Call every frame: asks for a new route when the target changes or you leave the route,
    /// and watches for moves the navmesh can't explain (so the route learns lifts and portals).
    pub fn tick(&mut self, player: Option<GPos>, to: Option<&GPos>, near_grace: impl Fn(&GPos) -> bool, now: f64) {
        let Some(p) = player else { return };
        if let Some(t) = to {
            let changed = self.last_to.is_none_or(|l| l.world != t.world || l.dist2d(t) > 1.0);
            let off = route_to(t).and_then(|r| progress(&r, &p)).is_some_and(|(aim, _, _)| aim.dist2d(&p) > LOOKAHEAD + 20.0);
            if changed || (off && now - self.last_req > 2.0) {
                self.last_to = Some(*t);
                self.last_req = now;
                send(Job::Route(p, *t));
            }
        } else {
            self.last_to = None;
        }
        // Every 1.5 s compare with the last sample. A jump of over 60 m is a teleport (ignored when you
        // arrive at a Site of Grace: fast travel or respawn); a short move is checked against the graph.
        match self.sample {
            Some((a, at)) if now - at >= 1.5 => {
                let d = if a.world == p.world { ((a.x - p.x).powi(2) + (a.y - p.y).powi(2) + (a.z - p.z).powi(2)).sqrt() } else { f32::MAX };
                if d > 60.0 {
                    if !near_grace(&p) && d < f32::MAX { send(Job::Check(a, p, 0.0)); }
                } else if d > 6.0 {
                    send(Job::Check(a, p, d));
                }
                self.sample = Some((p, now));
            }
            None => self.sample = Some((p, now)),
            _ => {}
        }
        if GRAPH.get().is_none() && TX.get().is_none() { send(Job::Check(p, p, 0.0)); } // start loading early
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn big_areas_by_size() {
        // 0-1-2 linked one way only (still one area), 3-4 a fragment, 5 alone; jump bit set on 1->2.
        let first = [0, 1, 2, 2, 3, 3, 3];
        let link = [1, 2 | 0x8000_0000, 4];
        assert_eq!(big_areas(&first, &link, 3), [true, true, true, false, false, false]);
        assert_eq!(big_areas(&first, &link, 2), [true, true, true, true, true, false]);
    }
    #[test]
    fn simplify_keeps_corners() {
        let g = |x: f32, z: f32| (GPos { world: 60, x, y: 0.0, z }, Hop::Walk);
        let pts = vec![g(0.0, 0.0), g(10.0, 0.1), g(20.0, 0.0), g(20.0, 10.0), g(20.0, 20.0)];
        let s = simplify(&pts, 1.0);
        assert_eq!(s.len(), 3);
        assert_eq!(s[1].0.x, 20.0);
        assert_eq!(s[1].0.z, 0.0);
    }
    #[test]
    fn progress_aims_ahead() {
        let p = |x: f32, z: f32| GPos { world: 60, x, y: 0.0, z };
        let r = Route { to: p(0.0, 100.0), pts: vec![p(0.0, 0.0), p(0.0, 100.0)], hops: vec![Hop::Walk; 2], partial: false, found: true };
        let (aim, left, _) = progress(&r, &p(1.0, 10.0)).unwrap();
        assert!((aim.z - (10.0 + LOOKAHEAD)).abs() < 0.5, "{}", aim.z);
        assert!((left - 90.0).abs() < 0.5);
    }

    /// Routes on the real graph (set ERQOL_NAV to erqol_nav.bin; skipped otherwise):
    /// every route step must be a walkable link, found quickly, and never shorter than the straight line.
    #[test]
    fn routes_on_real_graph() {
        let Ok(file) = std::env::var("ERQOL_NAV") else { return };
        let gr = load_from(std::path::Path::new(&file)).expect("graph loads");
        let mut s = Search::new(gr.pos.len());
        let extra = HashMap::new();
        // The tallest lift (the Grand Lift of Rold or Dectus): a route from 40 m off its bottom to 40 m off its
        // top must ride it, named as a lift going up.
        if let Some(pt) = gr.portals.iter().filter(|p| p.lift).max_by(|a, b| (a.hi.y - a.lo.y).total_cmp(&(b.hi.y - b.lo.y))) {
            let off = |p: GPos, dx: f32| GPos { x: p.x + dx, ..p };
            let (a, b) = (gr.nearest(&off(pt.lo, 40.0), 60.0, true).unwrap(), gr.nearest(&off(pt.hi, -40.0), 60.0, true).unwrap());
            let (nodes, reached) = s.run(&gr, &extra, a, b, 3_000_000, f32::MAX);
            assert!(reached, "no route over the lift");
            let nodes = gr.straighten(&nodes);
            let kinds: Vec<Hop> = nodes.windows(2).filter(|w| w[1].1).map(|w| gr.hop_kind(w[0].0, w[1].0)).collect();
            assert!(kinds.contains(&Hop::Lift), "route doesn't ride the lift: {kinds:?}");
            println!("lift of {:.0} m: route of {} points, steps {kinds:?}", pt.hi.y - pt.lo.y, nodes.len());
        }
        // Pairs inside the largest connected area (union-find over the links).
        let n = gr.pos.len();
        let mut parent: Vec<u32> = (0..n as u32).collect();
        fn find(p: &mut [u32], mut x: u32) -> u32 { while p[x as usize] != x { p[x as usize] = p[p[x as usize] as usize]; x = p[x as usize]; } x }
        for u in 0..n {
            for &l in &gr.link[gr.first[u] as usize..gr.first[u + 1] as usize] {
                let (a, b) = (find(&mut parent, u as u32), find(&mut parent, l & 0x7FFF_FFFF));
                if a != b { parent[a as usize] = b; }
            }
        }
        let mut size: HashMap<u32, usize> = HashMap::new();
        for i in 0..n as u32 { *size.entry(find(&mut parent, i)).or_default() += 1; }
        let (&main, &main_n) = size.iter().max_by_key(|e| *e.1).unwrap();
        println!("largest area: {main_n} of {n} nodes");
        let members: Vec<u32> = (0..n as u32).filter(|&i| find(&mut parent, i) == main).collect();
        let seed = members[0];
        let mut out = String::new();
        let mut rng = 12345u64;
        let mut tested = 0;
        for _ in 0..40 {
            rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            let a = members[((rng >> 20) % members.len() as u64) as usize];
            let b = members[((rng >> 40) % members.len() as u64) as usize];
            let _ = seed;
            let t0 = std::time::Instant::now();
            let (nodes, reached) = s.run(&gr, &extra, a, b, 3_000_000, f32::MAX);
            let ms = t0.elapsed().as_millis();
            if !reached { continue; }
            tested += 1;
            let mut len = 0.0;
            for w in nodes.windows(2) {
                let (u, v) = (w[0].0, w[1].0);
                let edge = gr.link[gr.first[u as usize] as usize..gr.first[u as usize + 1] as usize].iter().any(|&l| l & 0x7FFF_FFFF == v);
                assert!(edge, "route step {u}->{v} is not a walkable link");
                len += gr.dist(u, v);
            }
            let st = gr.straighten(&nodes);
            let slen: f32 = st.windows(2).map(|w| gr.dist(w[0].0, w[1].0)).sum();
            let straight = gr.dist(a, b);
            println!("   straightened: {slen:.0} m ({:.2}x), {} points", slen / straight.max(1.0), st.len());
            assert!(slen <= len + 1.0);
            assert!(len + 1e-3 >= straight);
            assert!(ms < 2000, "route took {ms} ms");
            println!("route {tested}: {straight:.0} m straight, {len:.0} m walking ({:.2}x), {} nodes, {ms} ms", len / straight.max(1.0), nodes.len());
            if tested == 1 || len / straight.max(1.0) > 1.4 {
                out += &st.iter().map(|&(n, _)| { let p = gr.pos[n as usize]; format!("{} {}", p[0], p[2]) }).collect::<Vec<_>>().join(" ");
                out += "\n";
            }
        }
        assert!(tested >= 5, "only {tested} reachable pairs");
        if let Ok(o) = std::env::var("ERQOL_ROUTES_OUT") { std::fs::write(o, out).unwrap(); }
    }
}
