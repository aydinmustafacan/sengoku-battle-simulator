//! Uniform-grid spatial hash rebuilt every tick with a counting sort.
use crate::math::Vec2;

#[derive(Clone, Debug, Default)]
pub struct SpatialGrid {
    pub cell: f32,
    cols: usize,
    rows: usize,
    starts: Vec<u32>,
    items: Vec<u32>,
    tmp_cell: Vec<u32>,
}

impl SpatialGrid {
    pub fn new(width: f32, depth: f32, cell: f32) -> Self {
        let cols = (width / cell).ceil() as usize + 1;
        let rows = (depth / cell).ceil() as usize + 1;
        SpatialGrid {
            cell,
            cols,
            rows,
            starts: vec![0; cols * rows + 1],
            items: Vec::new(),
            tmp_cell: Vec::new(),
        }
    }

    #[inline]
    fn cell_index(&self, p: Vec2) -> usize {
        let cx = ((p.x / self.cell).max(0.0) as usize).min(self.cols - 1);
        let cy = ((p.y / self.cell).max(0.0) as usize).min(self.rows - 1);
        cy * self.cols + cx
    }

    /// Rebuild from (id, position) pairs.
    pub fn rebuild<I: Iterator<Item = (u32, Vec2)> + Clone>(&mut self, it: I) {
        self.starts.iter_mut().for_each(|s| *s = 0);
        self.tmp_cell.clear();
        let mut ids = Vec::new();
        for (id, p) in it {
            let c = self.cell_index(p);
            self.tmp_cell.push(c as u32);
            ids.push(id);
            self.starts[c + 1] += 1;
        }
        for i in 1..self.starts.len() {
            self.starts[i] += self.starts[i - 1];
        }
        self.items.clear();
        self.items.resize(ids.len(), 0);
        let mut cursor = self.starts.clone();
        for (k, &c) in self.tmp_cell.iter().enumerate() {
            let slot = &mut cursor[c as usize];
            self.items[*slot as usize] = ids[k];
            *slot += 1;
        }
    }

    /// Calls `f` for each item in cells overlapping the circle (p, r).
    /// The caller must filter by exact distance.
    #[inline]
    pub fn query(&self, p: Vec2, r: f32, mut f: impl FnMut(u32)) {
        let x0 = (((p.x - r) / self.cell).max(0.0) as usize).min(self.cols - 1);
        let x1 = (((p.x + r) / self.cell).max(0.0) as usize).min(self.cols - 1);
        let y0 = (((p.y - r) / self.cell).max(0.0) as usize).min(self.rows - 1);
        let y1 = (((p.y + r) / self.cell).max(0.0) as usize).min(self.rows - 1);
        for cy in y0..=y1 {
            let row = cy * self.cols;
            for cx in x0..=x1 {
                let c = row + cx;
                let (s, e) = (self.starts[c] as usize, self.starts[c + 1] as usize);
                for &id in &self.items[s..e] {
                    f(id);
                }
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
        g.query(Vec2::new(10.5, 10.0), 1.5, |id| found.push(id));
        assert!(found.contains(&0) && found.contains(&1) && !found.contains(&2));
    }
}
