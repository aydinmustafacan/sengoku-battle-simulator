//! The way to one place from everywhere in and around a castle. Its walls and
//! gates send the men of one company different ways, so that a single path for
//! all of them would not do.
use super::castle::{Step, Walker};
use super::pathfind::{cell_cost, step_cost, Node};
use super::Terrain;
use crate::math::Vec2;
use std::collections::BinaryHeap;

#[derive(Clone, Debug)]
pub struct Flow {
    /// The cell it leads to, and the castle's version it was made for.
    pub goal: (usize, usize),
    pub version: u32,
    x0: usize,
    y0: usize,
    w: usize,
    h: usize,
    cost: Vec<f32>,
}

impl Flow {
    /// None without a castle.
    pub fn new(t: &Terrain, to: Vec2, walker: Walker) -> Option<Flow> {
        let castle = t.castle.as_ref()?;
        let to = t.clamp_inside(to);
        let goal = t.cell_of(to)?;
        let a = castle.area;
        let (w, h) = (a.x1 - a.x0, a.y1 - a.y0);
        let mut cost = vec![f32::INFINITY; w * h];
        let mut open = BinaryHeap::new();
        let mut start = |x: usize, y: usize, c: f32| {
            let i = (y - a.y0) * w + (x - a.x0);
            cost[i] = c;
            open.push(Node { f: c, idx: i as u32 });
        };
        if a.has(goal.0, goal.1) {
            start(goal.0, goal.1, 0.0);
        } else {
            // From the edge on, it is a walk over open ground.
            for (x, y) in a.cells().filter(|&(x, y)| x == a.x0 || y == a.y0 || x + 1 == a.x1 || y + 1 == a.y1) {
                start(x, y, t.cell_center(x, y).distance(to) / t.cell);
            }
        }
        let mut done = vec![false; w * h];
        while let Some(Node { idx, .. }) = open.pop() {
            let i = idx as usize;
            if std::mem::replace(&mut done[i], true) {
                continue;
            }
            let (x, y) = (i % w + a.x0, i / w + a.y0);
            // Backwards: from a neighbour onto this cell.
            let here = cell_cost(t, x, y, walker).min(400.0);
            for (dx, dy) in NEIGHBOURS {
                let (nx, ny) = (x.wrapping_add_signed(dx), y.wrapping_add_signed(dy));
                if !a.has(nx, ny) {
                    continue;
                }
                let j = (ny - a.y0) * w + (nx - a.x0);
                if done[j] || !cell_cost(t, nx, ny, walker).is_finite() || cuts_corner(t, (nx, ny), (x, y), walker) {
                    continue;
                }
                let c = cost[i] + step_cost(t, (nx, ny), (x, y), here);
                if c < cost[j] {
                    cost[j] = c;
                    open.push(Node { f: c, idx: j as u32 });
                }
            }
        }
        Some(Flow { goal, version: castle.version, x0: a.x0, y0: a.y0, w, h, cost })
    }

    fn at(&self, x: usize, y: usize) -> f32 {
        if x < self.x0 || y < self.y0 || x >= self.x0 + self.w || y >= self.y0 + self.h {
            return f32::INFINITY;
        }
        self.cost[(y - self.y0) * self.w + (x - self.x0)]
    }

    /// The cell to go to next, and whether that means climbing. None outside its
    /// area and where no way leads on.
    pub fn next(&self, t: &Terrain, from: Vec2, walker: Walker) -> Option<((usize, usize), bool)> {
        let (x, y) = t.cell_of(from)?;
        let here = self.at(x, y);
        let mut best: Option<(f32, (usize, usize))> = None;
        for (dx, dy) in NEIGHBOURS {
            let (nx, ny) = (x.wrapping_add_signed(dx), y.wrapping_add_signed(dy));
            let c = self.at(nx, ny);
            if !c.is_finite() || c >= here || cuts_corner(t, (x, y), (nx, ny), walker) {
                continue;
            }
            let c = c + step_cost(t, (x, y), (nx, ny), cell_cost(t, nx, ny, walker));
            if best.is_none_or(|b| c < b.0) {
                best = Some((c, (nx, ny)));
            }
        }
        best.map(|(_, c)| (c, t.step_onto(c.0, c.1, walker) == Step::Climb))
    }
}

const NEIGHBOURS: [(isize, isize); 8] = [(-1, 0), (1, 0), (0, -1), (0, 1), (-1, -1), (1, -1), (-1, 1), (1, 1)];

/// A step aslant needs both cells beside it, and neither may be a climb unless
/// both ends are: nobody brushes along a wall and falls off it.
fn cuts_corner(t: &Terrain, from: (usize, usize), to: (usize, usize), w: Walker) -> bool {
    if from.0 == to.0 || from.1 == to.1 {
        return false;
    }
    [(from.0, to.1), (to.0, from.1)].iter().any(|&(x, y)| t.step_onto(x, y, w) != Step::Open)
}
