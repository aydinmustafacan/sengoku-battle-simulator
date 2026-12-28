//! The way round islands and shoals: A* over a coarse grid, then the corners
//! cut wherever the straight way is deep enough.
use crate::sea::Sea;
use sim_base::math::Vec2;
use std::cmp::Reverse;
use std::collections::BinaryHeap;

const CELL: f32 = 24.0;

/// Points to go through, the last being `to` or the nearest place that can be
/// reached. `need`: metres of water; `width`: room to either side.
pub fn find(sea: &Sea, from: Vec2, to: Vec2, need: f32, width: f32) -> Vec<Vec2> {
    let to = sea.clamp_inside(to);
    if sea.clear(from, to, need, width) {
        return vec![to];
    }
    let (cols, rows) = ((sea.size.x / CELL) as i32 + 1, (sea.size.y / CELL) as i32 + 1);
    let cell = |p: Vec2| (((p.x / CELL) as i32).clamp(0, cols - 1), ((p.y / CELL) as i32).clamp(0, rows - 1));
    let middle = |(x, y): (i32, i32)| sea.clamp_inside(Vec2::new(x as f32 + 0.5, y as f32 + 0.5) * CELL);
    let index = |(x, y): (i32, i32)| (y * cols + x) as usize;
    let open = |c: (i32, i32)| {
        let p = middle(c);
        let r = width + 4.0;
        [Vec2::ZERO, Vec2::X * r, -Vec2::X * r, Vec2::Y * r, -Vec2::Y * r].into_iter().all(|o| sea.depth_at(p + o) >= need)
    };
    let (start, goal) = (cell(from), cell(to));
    let far = |c: (i32, i32)| {
        let (dx, dy) = ((c.0 - goal.0).unsigned_abs(), (c.1 - goal.1).unsigned_abs());
        10 * dx.max(dy) + 4 * dx.min(dy)
    };
    let n = (cols * rows) as usize;
    let (mut cost, mut came) = (vec![u32::MAX; n], vec![(-1, -1); n]);
    let mut heap = BinaryHeap::new();
    cost[index(start)] = 0;
    heap.push(Reverse((far(start), start)));
    let mut best = (far(start), start);
    while let Some(Reverse((_, c))) = heap.pop() {
        if far(c) < best.0 {
            best = (far(c), c);
        }
        if c == goal {
            break;
        }
        for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)] {
            let d = (c.0 + dx, c.1 + dy);
            if d.0 < 0 || d.1 < 0 || d.0 >= cols || d.1 >= rows || !open(d) {
                continue;
            }
            let g = cost[index(c)] + if dx != 0 && dy != 0 { 14 } else { 10 };
            if g < cost[index(d)] {
                cost[index(d)] = g;
                came[index(d)] = c;
                heap.push(Reverse((g + far(d), d)));
            }
        }
    }
    let mut way = vec![];
    let mut c = best.1;
    if c == goal && sea.depth_at(to) >= need {
        way.push(to);
    } else {
        way.push(middle(c));
    }
    while c != start && came[index(c)] != (-1, -1) {
        c = came[index(c)];
        way.push(middle(c));
    }
    way.reverse();
    // Cut corners.
    let mut out = vec![];
    let (mut at, mut i) = (from, 0);
    while i < way.len() {
        let next = (i..way.len()).rev().find(|&k| sea.clear(at, way[k], need, width)).unwrap_or(i);
        out.push(way[next]);
        at = way[next];
        i = next + 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sea::{Island, SeaMap};

    #[test]
    fn goes_round_an_island_and_never_ashore() {
        let mut m = SeaMap::open(1200.0, 1200.0);
        m.islands = vec![Island { x: 600.0, y: 600.0, radius: 150.0, height: 30.0 }];
        let sea = m.build();
        let (a, b) = (Vec2::new(600.0, 200.0), Vec2::new(600.0, 1000.0));
        let way = find(&sea, a, b, 2.5, 6.0);
        assert!(way.len() > 1 && way.last() == Some(&b), "{way:?}");
        let mut p = a;
        for &q in &way {
            assert!(sea.clear(p, q, 2.0, 2.0), "{p} to {q}");
            p = q;
        }
        // Nobody can go up the mountain, but as near as there is water.
        let way = find(&sea, a, Vec2::new(600.0, 600.0), 2.5, 6.0);
        assert!(sea.depth_at(*way.last().unwrap()) >= 2.5);
        assert_eq!(find(&sea, a, Vec2::new(100.0, 200.0), 2.5, 6.0).len(), 1);
    }
}
