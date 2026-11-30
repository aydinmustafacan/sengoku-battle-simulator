//! Procedural map construction from a small declarative description.
use crate::math::{dist_to_polyline, Vec2};
use crate::terrain::{Terrain, TerrainKind};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Hill {
    pub x: f32,
    pub y: f32,
    pub radius: f32,
    pub height: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Ridge {
    pub points: Vec<(f32, f32)>,
    pub width: f32,
    pub height: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Area {
    pub x: f32,
    pub y: f32,
    pub radius: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RectArea {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct River {
    pub points: Vec<(f32, f32)>,
    pub width: f32,
    /// Deep rivers can only be crossed at fords.
    #[serde(default)]
    pub deep: bool,
    #[serde(default)]
    pub fords: Vec<(f32, f32)>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Road {
    pub points: Vec<(f32, f32)>,
    pub width: f32,
}

fn d_cell() -> f32 {
    4.0
}
fn d_deploy() -> f32 {
    160.0
}
fn d_scale() -> f32 {
    220.0
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MapDef {
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub width: f32,
    pub depth: f32,
    #[serde(default = "d_cell")]
    pub cell: f32,
    #[serde(default)]
    pub seed: u64,
    #[serde(default)]
    pub base_height: f32,
    #[serde(default)]
    pub noise_amp: f32,
    #[serde(default = "d_scale")]
    pub noise_scale: f32,
    #[serde(default)]
    pub hills: Vec<Hill>,
    #[serde(default)]
    pub ridges: Vec<Ridge>,
    #[serde(default)]
    pub forests: Vec<Area>,
    #[serde(default)]
    pub rough: Vec<Area>,
    #[serde(default)]
    pub paddies: Vec<RectArea>,
    #[serde(default)]
    pub rivers: Vec<River>,
    #[serde(default)]
    pub roads: Vec<Road>,
    /// Depth of each side's deployment zone from its map edge.
    #[serde(default = "d_deploy")]
    pub deploy_depth: f32,
}

impl MapDef {
    pub fn from_ron(text: &str) -> Result<Self, String> {
        ron::from_str(text).map_err(|e| e.to_string())
    }
    /// A small default map used by tests and as a fallback.
    pub fn test_field() -> Self {
        MapDef {
            name: "Test Field".into(),
            description: String::new(),
            width: 800.0,
            depth: 800.0,
            cell: 4.0,
            seed: 7,
            base_height: 10.0,
            noise_amp: 3.0,
            noise_scale: 220.0,
            hills: vec![Hill { x: 250.0, y: 420.0, radius: 120.0, height: 18.0 }],
            ridges: vec![],
            forests: vec![Area { x: 600.0, y: 400.0, radius: 60.0 }],
            rough: vec![],
            paddies: vec![],
            rivers: vec![],
            roads: vec![],
            deploy_depth: 160.0,
        }
    }
    /// Deployment rectangle (min, max) for a side. Side 0 deploys at the south
    /// edge (low y), side 1 at the north edge.
    pub fn deploy_zone(&self, side: u8) -> (Vec2, Vec2) {
        let m = 20.0;
        if side == 0 {
            (Vec2::new(m, m), Vec2::new(self.width - m, m + self.deploy_depth))
        } else {
            (
                Vec2::new(m, self.depth - m - self.deploy_depth),
                Vec2::new(self.width - m, self.depth - m),
            )
        }
    }

    pub fn build(&self) -> Terrain {
        let cols = (self.width / self.cell).round() as usize;
        let rows = (self.depth / self.cell).round() as usize;
        let cell = self.cell;
        let noise = ValueNoise::new(self.seed);
        let ridge_pts: Vec<Vec<Vec2>> = self.ridges.iter().map(|r| pts(&r.points)).collect();
        let river_pts: Vec<Vec<Vec2>> = self.rivers.iter().map(|r| pts(&r.points)).collect();
        let road_pts: Vec<Vec<Vec2>> = self.roads.iter().map(|r| pts(&r.points)).collect();

        // Base height without river carving (also water surface reference).
        let base_h = |p: Vec2| -> f32 {
            let mut h = self.base_height + noise.fbm(p / self.noise_scale, 4) * self.noise_amp;
            for hill in &self.hills {
                let d = p.distance(Vec2::new(hill.x, hill.y)) / hill.radius;
                if d < 1.0 {
                    h += hill.height * 0.5 * (1.0 + (d * std::f32::consts::PI).cos());
                }
            }
            for (r, rp) in self.ridges.iter().zip(&ridge_pts) {
                let d = dist_to_polyline(p, rp) / (r.width * 0.5);
                if d < 1.0 {
                    h += r.height * 0.5 * (1.0 + (d * std::f32::consts::PI).cos());
                }
            }
            h
        };
        let river_carve = |p: Vec2| -> f32 {
            let mut carve: f32 = 0.0;
            for (r, rp) in self.rivers.iter().zip(&river_pts) {
                let d = dist_to_polyline(p, rp);
                let bank = r.width * 0.5 + 8.0;
                if d < bank {
                    let depth = if r.deep { 2.6 } else { 1.4 };
                    let t = (d / bank).clamp(0.0, 1.0);
                    carve = carve.max(depth * (1.0 - t * t));
                }
            }
            carve
        };

        let mut heights = Vec::with_capacity((cols + 1) * (rows + 1));
        for iy in 0..=rows {
            for ix in 0..=cols {
                let p = Vec2::new(ix as f32 * cell, iy as f32 * cell);
                heights.push(base_h(p) - river_carve(p));
            }
        }

        let mut kinds = vec![TerrainKind::Grass; cols * rows];
        let mut water = vec![0.0; cols * rows];
        for cy in 0..rows {
            for cx in 0..cols {
                let p = Vec2::new((cx as f32 + 0.5) * cell, (cy as f32 + 0.5) * cell);
                let edge = noise.fbm(p / 35.0, 2) * 0.35;
                let mut k = TerrainKind::Grass;
                for a in &self.rough {
                    if p.distance(Vec2::new(a.x, a.y)) < a.radius * (0.85 + edge) {
                        k = TerrainKind::Rough;
                    }
                }
                for r in &self.paddies {
                    if p.x >= r.x && p.x <= r.x + r.w && p.y >= r.y && p.y <= r.y + r.h {
                        k = TerrainKind::Paddy;
                    }
                }
                for a in &self.forests {
                    if p.distance(Vec2::new(a.x, a.y)) < a.radius * (0.8 + edge) {
                        k = TerrainKind::Forest;
                    }
                }
                for (r, rp) in self.roads.iter().zip(&road_pts) {
                    if dist_to_polyline(p, rp) < r.width * 0.5 {
                        k = TerrainKind::Road;
                    }
                }
                for (r, rp) in self.rivers.iter().zip(&river_pts) {
                    if dist_to_polyline(p, rp) < r.width * 0.5 {
                        let at_ford = r
                            .fords
                            .iter()
                            .any(|f| p.distance(Vec2::new(f.0, f.1)) < r.width.max(14.0) * 0.9);
                        k = if r.deep && !at_ford {
                            TerrainKind::DeepWater
                        } else {
                            TerrainKind::ShallowWater
                        };
                        water[cy * cols + cx] = base_h(p) - 0.6;
                    }
                }
                kinds[cy * cols + cx] = k;
            }
        }
        Terrain { cols, rows, cell, heights, kinds, water }
    }
}

fn pts(v: &[(f32, f32)]) -> Vec<Vec2> {
    v.iter().map(|&(x, y)| Vec2::new(x, y)).collect()
}

/// Deterministic 2D value noise.
pub struct ValueNoise {
    seed: u64,
}

impl ValueNoise {
    pub fn new(seed: u64) -> Self {
        ValueNoise { seed }
    }
    fn hash(&self, x: i32, y: i32) -> f32 {
        let mut h = self.seed ^ 0x9E3779B97F4A7C15;
        h ^= (x as u64).wrapping_mul(0xBF58476D1CE4E5B9);
        h = h.rotate_left(31).wrapping_mul(0x94D049BB133111EB);
        h ^= (y as u64).wrapping_mul(0xD6E8FEB86659FD93);
        h ^= h >> 29;
        h = h.wrapping_mul(0xBF58476D1CE4E5B9);
        h ^= h >> 32;
        (h & 0xFFFFFF) as f32 / 0xFFFFFF as f32 * 2.0 - 1.0
    }
    pub fn noise(&self, p: Vec2) -> f32 {
        let x0 = p.x.floor();
        let y0 = p.y.floor();
        let tx = p.x - x0;
        let ty = p.y - y0;
        let sx = tx * tx * (3.0 - 2.0 * tx);
        let sy = ty * ty * (3.0 - 2.0 * ty);
        let (ix, iy) = (x0 as i32, y0 as i32);
        let a = self.hash(ix, iy);
        let b = self.hash(ix + 1, iy);
        let c = self.hash(ix, iy + 1);
        let d = self.hash(ix + 1, iy + 1);
        let ab = a + (b - a) * sx;
        let cd = c + (d - c) * sx;
        ab + (cd - ab) * sy
    }
    pub fn fbm(&self, p: Vec2, octaves: u32) -> f32 {
        let mut sum = 0.0;
        let mut amp = 0.5;
        let mut freq = 1.0;
        for _ in 0..octaves {
            sum += self.noise(p * freq) * amp;
            amp *= 0.5;
            freq *= 2.03;
        }
        sum
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn builds_and_has_hill() {
        let m = MapDef::test_field();
        let t = m.build();
        assert_eq!(t.cols, 200);
        let top = t.height_at(Vec2::new(250.0, 420.0));
        let flat = t.height_at(Vec2::new(500.0, 100.0));
        assert!(top > flat + 10.0, "top {top} flat {flat}");
        assert_eq!(t.kind_at(Vec2::new(600.0, 400.0)), TerrainKind::Forest);
    }
    #[test]
    fn hill_blocks_los() {
        let m = MapDef::test_field();
        let t = m.build();
        let a = Vec2::new(250.0, 250.0);
        let b = Vec2::new(250.0, 600.0);
        let a3 = a.extend(t.height_at(a) + 1.7);
        let b3 = b.extend(t.height_at(b) + 1.7);
        assert!(!t.line_of_sight(a3, b3));
        let c = Vec2::new(500.0, 250.0);
        let c3 = c.extend(t.height_at(c) + 1.7);
        assert!(t.line_of_sight(a3, c3));
    }
}
