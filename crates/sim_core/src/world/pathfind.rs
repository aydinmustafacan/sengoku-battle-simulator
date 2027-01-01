//! A* pathfinding over terrain cells with string-pulling.
use super::air::TOO_HOT;
use super::castle::{Step, Walker};
use crate::math::Vec2;
use crate::world::{Terrain, Work};
use std::cmp::Ordering;
use std::collections::BinaryHeap;

#[derive(Copy, Clone, PartialEq)]
pub(super) struct Node {
    pub f: f32,
    pub idx: u32,
}
impl Eq for Node {}
impl Ord for Node {
    fn cmp(&self, o: &Self) -> Ordering {
        o.f.partial_cmp(&self.f).unwrap_or(Ordering::Equal).then(o.idx.cmp(&self.idx))
    }
}
impl PartialOrd for Node {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

/// Costs per metre of wall, by hand and by ladder: a company would rather walk
/// sixty cells to an open gate than climb eight metres.
const CLIMB: (f32, f32) = (7.5, 3.0);
/// Cells worth less than this are ground to walk on.
const WALK: f32 = 5.0;

pub(super) fn cell_cost(t: &Terrain, cx: usize, cy: usize, w: Walker) -> f32 {
    /// A company takes its time over a palisade: a short way round is better.
    const PALISADE: f32 = 10.0;
    let k = t.kind_cell(cx, cy);
    let cavalry = !w.foot;
    let heat = t.castle.as_ref().map_or(0.0, |c| c.air.dread_cell(cx, cy));
    if heat > TOO_HOT {
        // Men run past a fire if the way round is long, but not into it.
        return if t.step_onto(cx, cy, w) == Step::Shut { f32::INFINITY } else { WALK + 60.0 * heat };
    }
    match t.work_cell(cx, cy) {
        Work::House | Work::Keep => return f32::INFINITY,
        Work::Face if cavalry => return f32::INFINITY,
        Work::Face => {
            let (low, high) = t.face_span(cx, cy);
            let ladder = t.castle.as_ref().is_some_and(|c| c.has_ladder(cx, cy));
            return (high - low).max(1.0) * if ladder { CLIMB.1 } else { CLIMB.0 };
        }
        Work::Gate if t.castle.as_ref().is_some_and(|c| c.piece_at(cx, cy).is_some_and(|p| !c.lets_through(p, w.side))) => {
            return f32::INFINITY;
        }
        Work::Tower | Work::Palisade if t.castle.is_some() && t.step_onto(cx, cy, w) == Step::Shut => return f32::INFINITY,
        Work::Rubble => return if cavalry { 8.0 } else { 4.0 },
        Work::Ruin if t.step_onto(cx, cy, w) == Step::Shut => return f32::INFINITY,
        Work::Ruin => return if cavalry { 9.0 } else { WALK + 0.5 },
        Work::Palisade => return if cavalry { f32::INFINITY } else { PALISADE },
        _ if !k.passable() => return f32::INFINITY,
        _ => {}
    }
    1.0 / k.speed_factor(cavalry).max(0.05)
}

/// What it costs to go from one cell to the next, which costs `c` in itself.
pub(super) fn step_cost(t: &Terrain, from: (usize, usize), to: (usize, usize), c: f32) -> f32 {
    let step = if from.0 != to.0 && from.1 != to.1 { std::f32::consts::SQRT_2 } else { 1.0 };
    // Bridges are level, unlike the river bed below, and faces have their own price.
    let own = |(x, y): (usize, usize)| matches!(t.work_cell(x, y), Work::Bridge { .. } | Work::Face | Work::Rubble);
    let climb = if own(from) || own(to) { 0.0 } else { (t.vertex_h(to.0, to.1) - t.vertex_h(from.0, from.1)).max(0.0) / t.cell };
    step * c * (1.0 + climb * 3.0)
}

/// True if a straight segment stays on passable ground no worse than `max_cost`.
fn segment_ok(t: &Terrain, a: Vec2, b: Vec2, w: Walker, max_cost: f32) -> bool {
    let d = a.distance(b);
    let n = (d / (t.cell * 0.5)).ceil().max(1.0) as usize;
    for i in 0..=n {
        let p = a.lerp(b, i as f32 / n as f32);
        match t.cell_of(p) {
            Some((cx, cy)) => {
                if cell_cost(t, cx, cy, w) > max_cost + 1e-3 {
                    return false;
                }
            }
            None => return false,
        }
    }
    true
}

/// Finds a path from `from` to `to`. Returns waypoints excluding the start,
/// always ending at (a passable approximation of) `to`.
pub fn find_path(t: &Terrain, from: Vec2, to: Vec2, w: Walker) -> Vec<Vec2> {
    let from = t.nearest_passable(from);
    let to = t.nearest_passable(to);
    // Fast path: straight line over ground that is no worse than both ends.
    let (Some(fc), Some(tc)) = (t.cell_of(from), t.cell_of(to)) else {
        return vec![to];
    };
    let end_cost = cell_cost(t, fc.0, fc.1, w).max(cell_cost(t, tc.0, tc.1, w));
    if segment_ok(t, from, to, w, end_cost.max(1.0)) {
        return vec![to];
    }

    let cols = t.cols;
    let n = cols * t.rows;
    let start = fc.1 * cols + fc.0;
    let goal = tc.1 * cols + tc.0;
    let mut g = vec![f32::INFINITY; n];
    let mut came = vec![u32::MAX; n];
    let mut closed = vec![false; n];
    let mut open = BinaryHeap::new();
    let h = |i: usize| -> f32 {
        let (x, y) = ((i % cols) as f32, (i / cols) as f32);
        let (gx, gy) = ((goal % cols) as f32, (goal / cols) as f32);
        let dx = (x - gx).abs();
        let dy = (y - gy).abs();
        (dx.max(dy) + 0.4142 * dx.min(dy)) * 0.87
    };
    g[start] = 0.0;
    open.push(Node { f: h(start), idx: start as u32 });
    let mut expanded = 0usize;
    let mut found = false;
    while let Some(Node { idx, .. }) = open.pop() {
        let i = idx as usize;
        if closed[i] {
            continue;
        }
        if i == goal {
            found = true;
            break;
        }
        closed[i] = true;
        expanded += 1;
        if expanded > 120_000 {
            break;
        }
        let (x, y) = ((i % cols) as i32, (i / cols) as i32);
        for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1), (-1, -1), (1, -1), (-1, 1), (1, 1)] {
            let nx = x + dx;
            let ny = y + dy;
            if nx < 0 || ny < 0 || nx >= cols as i32 || ny >= t.rows as i32 {
                continue;
            }
            let j = ny as usize * cols + nx as usize;
            if closed[j] {
                continue;
            }
            let c = cell_cost(t, nx as usize, ny as usize, w);
            if !c.is_finite() {
                continue;
            }
            // Don't cut corners past impassable cells.
            if dx != 0 && dy != 0 {
                let c1 = cell_cost(t, (x + dx) as usize, y as usize, w);
                let c2 = cell_cost(t, x as usize, (y + dy) as usize, w);
                // Nor along a wall's face.
                let most = if t.castle.is_some() { WALK } else { f32::MAX };
                if c1 > most || c2 > most {
                    continue;
                }
            }
            let ng = g[i] + step_cost(t, (x as usize, y as usize), (nx as usize, ny as usize), c);
            if ng < g[j] {
                g[j] = ng;
                came[j] = i as u32;
                open.push(Node { f: ng + h(j), idx: j as u32 });
            }
        }
    }
    let (mut to, mut goal) = (to, goal);
    if !found {
        if t.castle.is_none() {
            return vec![to];
        }
        // Walls and gates are in the way: as close as one gets.
        let near = |i: usize| t.cell_center(i % cols, i / cols).distance_squared(to);
        goal = (0..n).filter(|&i| closed[i]).min_by(|&a, &b| near(a).total_cmp(&near(b))).unwrap_or(start);
        to = t.cell_center(goal % cols, goal / cols);
        if goal == start {
            return vec![to];
        }
    }
    let mut cells = vec![goal];
    let mut cur = goal;
    while cur != start {
        cur = came[cur] as usize;
        cells.push(cur);
    }
    cells.reverse();
    let raw: Vec<Vec2> = cells.iter().map(|&c| t.cell_center(c % cols, c / cols)).collect();
    let costs: Vec<f32> = cells.iter().map(|&c| cell_cost(t, c % cols, c / cols, w)).collect();

    // String pulling.
    let mut out = Vec::new();
    let mut i = 0;
    let mut cur_p = from;
    while i < raw.len() - 1 {
        let mut best = i + 1;
        let lim = (i + 60).min(raw.len() - 1);
        let mut j = lim;
        while j > i + 1 {
            let max_c = costs[i..=j].iter().cloned().fold(1.0, f32::max);
            // Where men have to climb, they keep to the way that was found.
            if t.castle.is_some() && max_c > WALK {
                j -= 1;
                continue;
            }
            if segment_ok(t, cur_p, raw[j], w, max_c) {
                best = j;
                break;
            }
            j -= 1;
        }
        out.push(raw[best]);
        cur_p = raw[best];
        i = best;
    }
    if let Some(last) = out.last_mut() {
        *last = to;
    } else {
        out.push(to);
    }
    out
}

pub fn path_length(start: Vec2, path: &[Vec2]) -> f32 {
    let mut p = start;
    let mut l = 0.0;
    for &q in path {
        l += p.distance(q);
        p = q;
    }
    l
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::mapgen::{MapDef, River};
    #[test]
    fn paths_around_deep_river_through_ford() {
        let mut m = MapDef::test_field();
        m.forests.clear();
        m.rivers.push(River { points: vec![(0.0, 400.0), (800.0, 400.0)], width: 20.0, deep: true, fords: vec![(700.0, 400.0)] });
        let t = m.build();
        let p = find_path(&t, Vec2::new(100.0, 300.0), Vec2::new(100.0, 500.0), Walker { side: 0, foot: true });
        assert!(p.len() > 1);
        let near_ford = p.iter().any(|q| q.distance(Vec2::new(700.0, 400.0)) < 40.0);
        assert!(near_ford, "{p:?}");
    }
}
