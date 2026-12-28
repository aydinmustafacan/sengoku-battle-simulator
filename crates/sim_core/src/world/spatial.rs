//! Uniform-grid spatial hash rebuilt every tick with a counting sort. Only the
//! part of the map between the outermost soldiers has cells.
use crate::math::Vec2;

#[derive(Clone, Debug, Default)]
pub struct SpatialGrid {
    pub cell: f32,
    /// The whole map's size in cells.
    map: (usize, usize),
    /// The cells in use: the first one and how many.
    origin: (usize, usize),
    cols: usize,
    rows: usize,
    /// Where each cell's items begin; the last entry is the number of items.
    starts: Vec<u32>,
    /// Positions are kept here too, so that a query doesn't have to look them up.
    items: Vec<(u32, Vec2)>,
    tmp: Vec<(u32, u32, u32, Vec2)>,
}

impl SpatialGrid {
    pub fn new(width: f32, depth: f32, cell: f32) -> Self {
        let map = ((width / cell).ceil() as usize + 1, (depth / cell).ceil() as usize + 1);
        SpatialGrid { cell, map, ..Default::default() }
    }

    #[inline]
    fn cell_of(&self, p: Vec2) -> (usize, usize) {
        (((p.x / self.cell).max(0.0) as usize).min(self.map.0 - 1), ((p.y / self.cell).max(0.0) as usize).min(self.map.1 - 1))
    }

    /// Rebuild from (id, position) pairs.
    pub fn rebuild(&mut self, it: impl Iterator<Item = (u32, Vec2)>) {
        self.tmp.clear();
        let (mut lo, mut hi) = ((u32::MAX, u32::MAX), (0, 0));
        for (id, p) in it {
            let (x, y) = self.cell_of(p);
            let (x, y) = (x as u32, y as u32);
            lo = (lo.0.min(x), lo.1.min(y));
            hi = (hi.0.max(x), hi.1.max(y));
            self.tmp.push((x, y, id, p));
        }
        self.starts.clear();
        self.items.clear();
        if self.tmp.is_empty() {
            (self.cols, self.rows) = (0, 0);
            return;
        }
        self.origin = (lo.0 as usize, lo.1 as usize);
        self.cols = (hi.0 - lo.0) as usize + 1;
        self.rows = (hi.1 - lo.1) as usize + 1;
        // Counted two places on: after the sums, `starts[c + 1]` is where cell c
        // begins, and once it is filled, where it ends.
        self.starts.resize(self.cols * self.rows + 2, 0);
        let cols = self.cols;
        let index = |x: u32, y: u32| (y - lo.1) as usize * cols + (x - lo.0) as usize;
        for &(x, y, ..) in &self.tmp {
            self.starts[index(x, y) + 2] += 1;
        }
        let mut sum = 0;
        for s in self.starts.iter_mut() {
            sum += *s;
            *s = sum;
        }
        self.items.resize(self.tmp.len(), (0, Vec2::ZERO));
        for &(x, y, id, p) in &self.tmp {
            let slot = &mut self.starts[index(x, y) + 1];
            self.items[*slot as usize] = (id, p);
            *slot += 1;
        }
    }

    /// Calls `f` for each item in cells overlapping the circle (p, r), with the
    /// position it had at the last rebuild. The caller must filter by exact distance.
    #[inline]
    pub fn query(&self, p: Vec2, r: f32, mut f: impl FnMut(u32, Vec2)) {
        let (lo, hi) = (self.cell_of(p - Vec2::splat(r)), self.cell_of(p + Vec2::splat(r)));
        let x0 = lo.0.max(self.origin.0);
        let x1 = (hi.0 + 1).min(self.origin.0 + self.cols);
        let y0 = lo.1.max(self.origin.1);
        let y1 = (hi.1 + 1).min(self.origin.1 + self.rows);
        if x0 >= x1 {
            return;
        }
        for cy in y0..y1 {
            let row = (cy - self.origin.1) * self.cols;
            // Cells beside each other are also beside each other in `items`.
            let s = self.starts[row + x0 - self.origin.0] as usize;
            let e = self.starts[row + x1 - self.origin.0] as usize;
            for &(id, pos) in &self.items[s..e] {
                f(id, pos);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn finds_neighbours() {
        let mut g = SpatialGrid::new(100.0, 100.0, 2.0);
        let pts = [Vec2::new(10.0, 10.0), Vec2::new(11.0, 10.0), Vec2::new(50.0, 50.0)];
        g.rebuild(pts.iter().enumerate().map(|(i, p)| (i as u32, *p)));
        let mut found = vec![];
        g.query(Vec2::new(10.5, 10.0), 1.5, |id, _| found.push(id));
        assert!(found.contains(&0) && found.contains(&1) && !found.contains(&2));
    }

    #[test]
    fn finds_everything_near_and_works_at_the_edges() {
        let mut g = SpatialGrid::new(100.0, 60.0, 2.0);
        assert_eq!(
            {
                let mut n = 0;
                g.query(Vec2::ZERO, 200.0, |_, _| n += 1);
                n
            },
            0,
            "empty"
        );
        // Some of them outside the map, as those who flee are.
        let pts: Vec<Vec2> = (0..400).map(|i| Vec2::new((i * 37 % 113) as f32 - 5.0, (i * 53 % 71) as f32 - 4.0)).collect();
        g.rebuild(pts.iter().enumerate().map(|(i, p)| (i as u32, *p)));
        for (at, r) in
            [(Vec2::new(50.0, 30.0), 6.0), (Vec2::new(0.0, 0.0), 9.0), (Vec2::new(104.0, 64.0), 5.0), (Vec2::new(-30.0, 9.0), 3.0)]
        {
            let mut found = vec![];
            g.query(at, r, |id, p| {
                assert_eq!(p, pts[id as usize]);
                if p.distance(at) <= r {
                    found.push(id);
                }
            });
            found.sort();
            let expected: Vec<u32> = (0..pts.len() as u32).filter(|&i| pts[i as usize].distance(at) <= r).collect();
            assert_eq!(found, expected);
        }
    }
}
