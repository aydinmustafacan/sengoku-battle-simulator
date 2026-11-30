use crate::math::{Vec2, Vec3};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TerrainKind {
    Grass,
    Forest,
    Road,
    ShallowWater,
    DeepWater,
    Rough,
    Paddy,
}

impl TerrainKind {
    pub fn passable(self) -> bool {
        self != TerrainKind::DeepWater
    }
    /// Movement speed multiplier.
    pub fn speed_factor(self, cavalry: bool) -> f32 {
        match (self, cavalry) {
            (TerrainKind::Grass, _) => 1.0,
            (TerrainKind::Road, _) => 1.15,
            (TerrainKind::Forest, false) => 0.7,
            (TerrainKind::Forest, true) => 0.45,
            (TerrainKind::ShallowWater, false) => 0.45,
            (TerrainKind::ShallowWater, true) => 0.5,
            (TerrainKind::Rough, false) => 0.8,
            (TerrainKind::Rough, true) => 0.65,
            (TerrainKind::Paddy, false) => 0.6,
            (TerrainKind::Paddy, true) => 0.45,
            (TerrainKind::DeepWater, _) => 0.0,
        }
    }
    /// Extra fatigue multiplier from moving or fighting here.
    pub fn fatigue_factor(self) -> f32 {
        match self {
            TerrainKind::ShallowWater | TerrainKind::Paddy => 1.8,
            TerrainKind::Forest | TerrainKind::Rough => 1.3,
            _ => 1.0,
        }
    }
    /// Melee defence multiplier for soldiers standing here.
    pub fn defence_factor(self) -> f32 {
        match self {
            TerrainKind::ShallowWater => 0.75,
            TerrainKind::Paddy => 0.85,
            _ => 1.0,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            TerrainKind::Grass => "Grassland",
            TerrainKind::Forest => "Forest",
            TerrainKind::Road => "Road",
            TerrainKind::ShallowWater => "Ford / shallows",
            TerrainKind::DeepWater => "Deep water",
            TerrainKind::Rough => "Rough ground",
            TerrainKind::Paddy => "Rice paddy",
        }
    }
}

/// Grid terrain: a heightmap on cell corners plus a terrain kind per cell.
#[derive(Clone, Debug)]
pub struct Terrain {
    pub cols: usize,
    pub rows: usize,
    pub cell: f32,
    /// (cols + 1) * (rows + 1) corner heights.
    pub heights: Vec<f32>,
    pub kinds: Vec<TerrainKind>,
    /// Water surface height per cell (only meaningful for water cells).
    pub water: Vec<f32>,
}

impl Terrain {
    pub fn width(&self) -> f32 {
        self.cols as f32 * self.cell
    }
    pub fn depth(&self) -> f32 {
        self.rows as f32 * self.cell
    }
    #[inline]
    pub fn vertex_h(&self, ix: usize, iy: usize) -> f32 {
        self.heights[iy.min(self.rows) * (self.cols + 1) + ix.min(self.cols)]
    }
    pub fn height_at(&self, p: Vec2) -> f32 {
        let fx = (p.x / self.cell).clamp(0.0, self.cols as f32 - 0.0001);
        let fy = (p.y / self.cell).clamp(0.0, self.rows as f32 - 0.0001);
        let ix = fx as usize;
        let iy = fy as usize;
        let tx = fx - ix as f32;
        let ty = fy - iy as f32;
        let h00 = self.vertex_h(ix, iy);
        let h10 = self.vertex_h(ix + 1, iy);
        let h01 = self.vertex_h(ix, iy + 1);
        let h11 = self.vertex_h(ix + 1, iy + 1);
        let a = h00 + (h10 - h00) * tx;
        let b = h01 + (h11 - h01) * tx;
        a + (b - a) * ty
    }
    /// Height gradient (rise per metre along x and y).
    pub fn gradient_at(&self, p: Vec2) -> Vec2 {
        let e = self.cell * 0.5;
        Vec2::new(
            (self.height_at(p + Vec2::X * e) - self.height_at(p - Vec2::X * e)) / (2.0 * e),
            (self.height_at(p + Vec2::Y * e) - self.height_at(p - Vec2::Y * e)) / (2.0 * e),
        )
    }
    pub fn in_bounds(&self, p: Vec2) -> bool {
        p.x >= 0.0 && p.y >= 0.0 && p.x < self.width() && p.y < self.depth()
    }
    #[inline]
    pub fn cell_of(&self, p: Vec2) -> Option<(usize, usize)> {
        if !self.in_bounds(p) {
            return None;
        }
        Some(((p.x / self.cell) as usize, (p.y / self.cell) as usize))
    }
    #[inline]
    pub fn kind_cell(&self, cx: usize, cy: usize) -> TerrainKind {
        self.kinds[cy * self.cols + cx]
    }
    pub fn kind_at(&self, p: Vec2) -> TerrainKind {
        match self.cell_of(p) {
            Some((x, y)) => self.kind_cell(x, y),
            None => TerrainKind::Grass,
        }
    }
    pub fn passable(&self, p: Vec2) -> bool {
        self.in_bounds(p) && self.kind_at(p).passable()
    }
    pub fn cell_center(&self, cx: usize, cy: usize) -> Vec2 {
        Vec2::new((cx as f32 + 0.5) * self.cell, (cy as f32 + 0.5) * self.cell)
    }
    pub fn clamp_inside(&self, p: Vec2) -> Vec2 {
        Vec2::new(
            p.x.clamp(1.0, self.width() - 1.0),
            p.y.clamp(1.0, self.depth() - 1.0),
        )
    }
    /// Speed multiplier from slope when moving in direction `dir` (unit).
    pub fn slope_factor(&self, p: Vec2, dir: Vec2) -> f32 {
        let rise = self.gradient_at(p).dot(dir);
        1.0 - (rise * 1.5).clamp(-0.1, 0.45)
    }
    /// Line of sight between two 3D points (z is absolute height).
    /// Blocked by terrain and by long stretches of forest.
    pub fn line_of_sight(&self, a: Vec3, b: Vec3) -> bool {
        let a2 = a.truncate();
        let b2 = b.truncate();
        let dist = a2.distance(b2);
        if dist < 1.0 {
            return true;
        }
        let step = self.cell * 0.75;
        let n = (dist / step).ceil() as usize;
        let mut forest_run = 0.0;
        for i in 1..n {
            let t = i as f32 / n as f32;
            let p = a2.lerp(b2, t);
            let line_h = a.z + (b.z - a.z) * t;
            let ground = self.height_at(p);
            if ground > line_h {
                return false;
            }
            // Forest blocks once the ray has passed through a deep belt of trees
            // (soldiers at the forest edge can still see out / be seen).
            let d_from_ends = (t * dist).min((1.0 - t) * dist);
            if self.kind_at(p) == TerrainKind::Forest && line_h < ground + 10.0
                && d_from_ends > 10.0 {
                    forest_run += step;
                    if forest_run > 28.0 {
                        return false;
                    }
                }
        }
        true
    }
    /// Snap a point to the nearest passable location (spiral search).
    pub fn nearest_passable(&self, p: Vec2) -> Vec2 {
        let p = self.clamp_inside(p);
        if self.passable(p) {
            return p;
        }
        for r in 1..60 {
            let rf = r as f32 * self.cell;
            for k in 0..(8 * r) {
                let ang = k as f32 / (8 * r) as f32 * std::f32::consts::TAU;
                let q = p + Vec2::new(ang.cos(), ang.sin()) * rf;
                if self.passable(q) {
                    return q;
                }
            }
        }
        p
    }
}
