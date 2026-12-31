//! The land around the battlefield, up to the mountains on the horizon.
//!
//! The mountains are carved by rivers, as real ones are: land rises, and water
//! cuts into it the faster the more of it comes together, until valleys branch
//! up to sharp ridges. This only shapes what is seen in the distance.
use crate::meshes::lin;
use crate::stage::hash01;
use crate::terrain_tex::kind_color;
use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::mesh::{Indices, PrimitiveTopology};
use sim_core::mapgen::ValueNoise;
use sim_core::{Terrain, TerrainKind};
use std::sync::{Arc, Mutex};

/// Metres the land runs on past the map. As in ground.wesl.
pub(crate) const SURROUNDINGS: f32 = 5000.0;

/// The rough shape: metres above the plain, `out` metres from the map's edge.
/// The hills start well clear of it, and stay below the lowest path the camera
/// can take.
fn rough_height(noise: &ValueNoise, p: Vec2, out: f32) -> f32 {
    let smooth = |a: f32, b: f32| {
        let t = ((out - a) / (b - a)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    // Ridges: the creases of the noise, turned upwards and rounded off.
    let crease = noise.fbm(p / 1500.0, 5) * 1.5;
    let ridge = 1.0 - (crease * crease + 0.02).sqrt().min(1.0);
    let bulk = (noise.fbm(p / 2600.0 + 40.0, 3) * 1.4 + 0.6).clamp(0.25, 1.0);
    let foothills = (noise.fbm(p / 480.0 - 9.0, 4) + 0.22).max(0.0) * 70.0 * smooth(220.0, 900.0);
    foothills + ridge * bulk * (40.0 * smooth(400.0, 1200.0) + 460.0 * smooth(900.0, 3800.0))
}

/// Heights above the plain on a square grid around the map.
pub(crate) struct Hills {
    /// Size of the map that they surround.
    size: Vec2,
    heights: Vec<f32>,
}

impl Hills {
    /// Places along each side of the grid.
    pub const N: usize = 512;

    /// They depend on nothing but the size of the map, so battles on maps of
    /// one size share them.
    pub fn around(size: Vec2) -> Arc<Hills> {
        static LAST: Mutex<Option<Arc<Hills>>> = Mutex::new(None);
        let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
        match &*last {
            Some(h) if h.size == size => h.clone(),
            _ => last.insert(Arc::new(Hills::carve(size))).clone(),
        }
    }

    fn carve(size: Vec2) -> Hills {
        let noise = ValueNoise::new(1603);
        let step = |n: usize| (size + 2.0 * SURROUNDINGS) / (n - 1) as f32;
        let places = |n: usize| (0..n * n).map(move |i| Vec2::new((i % n) as f32, (i / n) as f32));
        let rough = |n: usize| -> Vec<f32> {
            let heights = places(n).map(|q| {
                let p = q * step(n) - SURROUNDINGS;
                rough_height(&noise, p, (-p).max(p - size).max(Vec2::ZERO).length())
            });
            heights.collect()
        };
        let finer = |grid: &[f32], from: usize, to: usize| -> Vec<f32> {
            places(to).map(|q| bilinear(grid, from, q * (from - 1) as f32 / (to - 1) as f32)).collect()
        };
        // Rivers find their ways on a coarse grid, where that is quick, and
        // a finer one adds their side valleys.
        let (mut carved, mut n) = (vec![0.0; 4], 2);
        for (next, ages) in [(Self::N / 4, 45), (Self::N / 2, 14)] {
            carved = finer(&carved, n, next);
            n = next;
            let rise: Vec<f32> = rough(n).iter().map(|h| (h / 300.0).min(1.0)).collect();
            for (i, h) in carved.iter_mut().enumerate().filter(|(i, _)| rise[*i] > 0.0) {
                *h += 4.0 * hash01(i as u32, 310);
            }
            for age in 0..ages {
                erode(&mut carved, &rise, n, step(n).x.max(step(n).y), age);
            }
        }
        // What the rivers left stands on part of the rough shape. Soil creeps, so
        // that no ridge is quite as sharp as a knife.
        let mut heights = rough(Self::N);
        let carved = softened(&finer(&softened(&carved, n, 0.3), n, Self::N), Self::N, 0.7);
        for (i, q) in places(Self::N).enumerate() {
            let small = noise.fbm(q / 5.0, 2) * 0.10 * carved[i].min(120.0);
            heights[i] = heights[i].min(50.0 + 0.30 * heights[i]) + carved[i] + small;
        }
        Hills { size, heights }
    }

    /// Where a point of the map's coordinates lies on the grid.
    fn on_grid(&self, p: Vec2) -> Vec2 {
        (p + SURROUNDINGS) / (self.size + 2.0 * SURROUNDINGS) * (Self::N - 1) as f32
    }

    pub fn height(&self, p: Vec2) -> f32 {
        bilinear(&self.heights, Self::N, self.on_grid(p))
    }

    /// Metres by which the land there rises above what is `reach` metres off;
    /// less than 0 in valleys.
    pub fn stands_out(&self, p: Vec2, reach: f32) -> f32 {
        let ring = [Vec2::X, Vec2::Y, Vec2::NEG_X, Vec2::NEG_Y, Vec2::ONE * 0.7, Vec2::NEG_ONE * 0.7];
        self.height(p) - ring.iter().map(|d| self.height(p + *d * reach)).sum::<f32>() / ring.len() as f32
    }

    /// For the ground shader, a texel per place. RG: slope east and north up to
    /// `STEEPEST`, B: how far it stands out.
    pub fn texels(&self) -> Vec<[u8; 4]> {
        let n = Self::N;
        let step = (self.size + 2.0 * SURROUNDINGS) / (n - 1) as f32;
        let at = |x: usize, y: usize| self.heights[y.min(n - 1) * n + x.min(n - 1)];
        (0..n * n)
            .map(|i| {
                let (x, y) = (i % n, i / n);
                let east = (at(x + 1, y) - at(x.saturating_sub(1), y)) / (2.0 * step.x);
                let north = (at(x, y + 1) - at(x, y.saturating_sub(1))) / (2.0 * step.y);
                let wide = [(3, 0), (0, 3), (-3, 0), (0, -3), (2, 2), (-2, -2), (2, -2), (-2, 2)];
                let ring = wide.iter().map(|&(dx, dy)| at(x.saturating_add_signed(dx), y.saturating_add_signed(dy))).sum::<f32>() / 8.0;
                [0.5 + 0.5 * east / STEEPEST, 0.5 + 0.5 * north / STEEPEST, 0.5 + (at(x, y) - ring) / 60.0, 1.0]
                    .map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)
            })
            .collect()
    }
}

/// The steepest slope in `Hills::texels`. As in ground.wesl.
const STEEPEST: f32 = 1.5;

/// Every place drawn towards the mean of those beside it.
fn softened(grid: &[f32], n: usize, how: f32) -> Vec<f32> {
    let mut out = grid.to_vec();
    for i in (1..n - 1).flat_map(|y| (1..n - 1).map(move |x| y * n + x)) {
        out[i] = grid[i].lerp((grid[i - 1] + grid[i + 1] + grid[i - n] + grid[i + n]) / 4.0, how);
    }
    out
}

fn bilinear(grid: &[f32], n: usize, q: Vec2) -> f32 {
    let q = q.clamp(Vec2::ZERO, Vec2::splat(n as f32 - 1.001));
    let (x, y, f) = (q.x as usize, q.y as usize, q.fract());
    let i = y * n + x;
    grid[i].lerp(grid[i + 1], f.x).lerp(grid[i + n].lerp(grid[i + n + 1], f.x), f.y)
}

/// One age of rain on a grid whose places are `step` metres apart: the land
/// rises by its share, then every river cuts into it, the faster the more water
/// it carries and the steeper it is. (The stream power law, solved from the
/// mouths upwards as by Braun and Willett, 2013.) Nothing happens where nothing
/// rises.
fn erode(heights: &mut [f32], rise: &[f32], n: usize, step: f32, age: u32) {
    /// Metres that the land rises at most, and how easily it is cut.
    const UPLIFT: f32 = 38.0;
    const SOFT: f32 = 0.75;
    let mut to: Vec<u32> = (0..heights.len() as u32).collect();
    let mut from = vec![0u8; heights.len()];
    for i in 0..heights.len() {
        if rise[i] <= 0.0 {
            continue;
        }
        let (x, y) = ((i % n) as i32, (i / n) as i32);
        let mut steepest = 0.0;
        for (way, (dx, dy)) in [(1, 0), (0, 1), (-1, 0), (0, -1), (1, 1), (-1, 1), (-1, -1), (1, -1)].into_iter().enumerate() {
            let (u, v) = (x + dx, y + dy);
            if u < 0 || v < 0 || u >= n as i32 || v >= n as i32 {
                continue;
            }
            let k = v as usize * n + u as usize;
            let far = if dx != 0 && dy != 0 { std::f32::consts::SQRT_2 } else { 1.0 };
            // Rock is harder here and there, or valleys would follow the grid.
            let fall = (heights[i] - heights[k]) / far * (0.55 + 0.9 * hash01((i * 8 + way) as u32, 311 + age / 9));
            if fall > steepest {
                (steepest, to[i]) = (fall, k as u32);
            }
        }
        if to[i] as usize != i {
            from[to[i] as usize] += 1;
        }
    }
    // From the springs down.
    let mut order: Vec<u32> = (0..heights.len() as u32).filter(|&i| from[i as usize] == 0).collect();
    let mut drained = vec![step * step; heights.len()];
    let mut next = 0;
    while next < order.len() {
        let i = order[next] as usize;
        next += 1;
        let k = to[i] as usize;
        if k != i {
            drained[k] += drained[i];
            from[k] -= 1;
            if from[k] == 0 {
                order.push(k as u32);
            }
        }
    }
    for &i in order.iter().rev() {
        let (i, k) = (i as usize, to[i as usize] as usize);
        heights[i] += UPLIFT * rise[i];
        if k != i {
            let far = if i.abs_diff(k) == 1 || i.abs_diff(k) == n { step } else { step * std::f32::consts::SQRT_2 };
            let cut = SOFT * drained[i].sqrt() / far;
            heights[i] = (heights[i] + cut * heights[k]) / (1.0 + cut);
        }
    }
}

/// Mean height of the map's edge: that of the plain around it.
pub(crate) fn plain_level(t: &Terrain) -> f32 {
    let (cols, rows) = (t.cols, t.rows);
    let sides = (0..rows).map(|y| t.vertex_h(0, y + 1) + t.vertex_h(cols, y));
    let ends = (0..cols).map(|x| t.vertex_h(x, 0) + t.vertex_h(x + 1, rows));
    (sides.sum::<f32>() + ends.sum::<f32>()) / (2 * (cols + rows)) as f32
}

/// Height of the land at a point outside the map, up to where the hills start.
/// `level` is `plain_level`. As in `Outland`.
pub(crate) fn height_outside(t: &Terrain, level: f32, p: Vec2) -> f32 {
    let half = Vec2::new(t.width(), t.depth()) * 0.5;
    let from_mid = p - half;
    let edge = half + from_mid / (from_mid.abs() / half).max_element().max(1.0);
    t.height_at(t.clamp_inside(edge)).lerp(level, (p.distance(edge) / 250.0).min(1.0))
}

/// Land around the battlefield, so the view ends in hazy hills instead of at
/// the map edge: rings of vertices around the map, ever further apart.
pub(crate) struct Outland<'a> {
    t: &'a Terrain,
    edge: Vec<(usize, usize)>,
    level: f32,
    hills: Arc<Hills>,
    noise: ValueNoise,
}

impl<'a> Outland<'a> {
    const RINGS: usize = 120;
    /// How much further apart they get. High mountains are far off, and need
    /// many rings for their ridges.
    const SPREAD: f32 = 1.5;

    pub fn new(t: &'a Terrain) -> Self {
        let (cols, rows) = (t.cols, t.rows);
        let edge = (0..cols)
            .map(|x| (x, 0))
            .chain((0..rows).map(|y| (cols, y)))
            .chain((1..=cols).rev().map(|x| (x, rows)))
            .chain((1..=rows).rev().map(|y| (0, y)))
            .collect();
        Outland { t, edge, level: plain_level(t), hills: Hills::around(Vec2::new(t.width(), t.depth())), noise: ValueNoise::new(1603) }
    }

    /// Metres from the map's edge of the ring `k`.
    fn distance(k: f32) -> f32 {
        SURROUNDINGS * (k / (Self::RINGS - 1) as f32).powf(Self::SPREAD)
    }

    /// A vertex in world space, and how densely wooded it is there, 0 to 1.
    fn vertex(&self, i: usize, k: usize) -> (Vec3, f32) {
        let (x, y) = self.edge[i % self.edge.len()];
        let p = Vec2::new(x as f32 * self.t.cell, y as f32 * self.t.cell);
        let mid = Vec2::new(self.t.width(), self.t.depth()) * 0.5;
        let dist = Self::distance(k as f32);
        let q = p + (p - mid).normalize() * dist;
        // A gentle slope from the map's edge to the average level.
        let plain = self.t.vertex_h(x, y).lerp(self.level, (dist / 250.0).min(1.0));
        let hill = self.hills.height(q);
        // Woods cover the hills, and stand here and there in the plain.
        let wild = self.noise.fbm(q / 420.0 + 70.0, 3) * 0.34 + self.noise.noise(q / 110.0) * 0.10;
        let woods = ((hill * 0.0021 + wild - 0.055) / 0.13).clamp(0.0, 1.0) * ((dist - 60.0) / 90.0).clamp(0.0, 1.0);
        (Vec3::new(q.x, plain + hill, -q.y), woods)
    }

    /// The surface at a share `around` of the way round the map and `dist`
    /// metres out, as `vertex` gives it.
    pub fn at(&self, around: f32, dist: f32) -> (Vec3, f32) {
        let i = around.fract() * self.edge.len() as f32;
        let ring = (dist / SURROUNDINGS).powf(1.0 / Self::SPREAD) * (Self::RINGS - 1) as f32;
        let k = ring.min((Self::RINGS - 2) as f32).floor();
        let (u, v) = (i.fract(), ((dist - Self::distance(k)) / (Self::distance(k + 1.0) - Self::distance(k))).clamp(0.0, 1.0));
        let [a, b, c, d] = [(0, 0), (0, 1), (1, 1), (1, 0)].map(|(di, dk)| self.vertex(i as usize + di, k as usize + dk));
        // On the same two triangles as the mesh.
        let [wa, wb, wc, wd] = if v > u { [1.0 - v, v - u, u, 0.0] } else { [1.0 - u, 0.0, v, u - v] };
        (a.0 * wa + b.0 * wb + c.0 * wc + d.0 * wd, a.1 * wa + b.1 * wb + c.1 * wc + d.1 * wd)
    }

    /// Whether a ridge runs through a point, given as for `at`. Much quicker than
    /// that is.
    pub fn on_ridge(&self, around: f32, dist: f32) -> bool {
        let (x, y) = self.edge[(around.fract() * self.edge.len() as f32) as usize % self.edge.len()];
        let p = Vec2::new(x as f32, y as f32) * self.t.cell;
        let q = p + (p - Vec2::new(self.t.width(), self.t.depth()) * 0.5).normalize() * dist;
        self.hills.stands_out(q, 45.0) > 6.0
    }

    /// In sectors around the map, so that only those in view are drawn. Slightly
    /// darker than the map, to keep its border readable.
    pub fn meshes(&self) -> Vec<Mesh> {
        const SECTORS: usize = 16;
        let g = kind_color(TerrainKind::Grass);
        let [r, g, b, _] = lin([g[0] * 0.92, g[1] * 0.92, g[2] * 0.92]);
        let (n, rings) = (self.edge.len(), Self::RINGS);
        let (mut pos, mut col) = (vec![], vec![]);
        for i in 0..n {
            for k in 0..rings {
                let (p, woods) = self.vertex(i, k);
                pos.push(p);
                // On the map alpha is the river distance. Out here there is none, and
                // low values, which mean "far from it", tell the shader about woods.
                col.push([r, g, b, woods * 0.3]);
            }
        }
        // Over the edges between the sectors, or they would show.
        let normal = |i: usize, k: usize| {
            let at = |i: usize, k: usize| pos[i % n * rings + k];
            let along = at(i + 1, k) - at(i + n - 1, k);
            let out = at(i, (k + 1).min(rings - 1)) - at(i, k.saturating_sub(1));
            out.cross(along).normalize_or(Vec3::Y)
        };
        let sector = |s: usize| {
            let (from, to) = (s * n / SECTORS, (s + 1) * n / SECTORS);
            let places = || (from..=to).flat_map(|i| (0..rings).map(move |k| (i % n, k)));
            let mut idx = vec![];
            for i in 0..(to - from) as u32 {
                for k in 0..rings as u32 - 1 {
                    let a = i * rings as u32 + k;
                    let d = a + rings as u32;
                    idx.extend_from_slice(&[a, a + 1, d + 1, a, d + 1, d]);
                }
            }
            Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
                .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, places().map(|(i, k)| pos[i * rings + k].to_array()).collect::<Vec<_>>())
                .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, places().map(|(i, k)| normal(i, k).to_array()).collect::<Vec<_>>())
                .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, places().map(|(i, k)| col[i * rings + k]).collect::<Vec<_>>())
                .with_inserted_indices(Indices::U32(idx))
        };
        (0..SECTORS).map(sector).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mountains_stand_clear_of_the_map() {
        let size = Vec2::new(1000.0, 1200.0);
        let hills = Hills::around(size);
        let highest = |out: f32| {
            let all = (0..720).map(|i| {
                let way = Vec2::from_angle(i as f32 * 0.5f32.to_radians());
                let edge = way / (way.abs() / (size * 0.5)).max_element();
                hills.height(size * 0.5 + edge + way * out)
            });
            all.fold(0.0, f32::max)
        };
        assert!(highest(0.0) == 0.0 && highest(150.0) < 0.5, "{} beside the map", highest(150.0));
        assert!(highest(500.0) < 30.0, "{} close to it", highest(500.0));
        assert!((350.0..750.0).contains(&highest(3800.0)), "{} far off", highest(3800.0));
    }

    #[test]
    fn water_finds_its_way_out_of_the_mountains() {
        let n = 48;
        let edge = |i: usize| [i % n, i / n].iter().any(|&v| v == 0 || v == n - 1);
        let rise: Vec<f32> = (0..n * n).map(|i| if edge(i) { 0.0 } else { 1.0 }).collect();
        let mut heights: Vec<f32> = (0..n * n).map(|i| if edge(i) { 0.0 } else { 4.0 * hash01(i as u32, 1) }).collect();
        for age in 0..60 {
            erode(&mut heights, &rise, n, 40.0, age);
        }
        let around = |i: usize| [i - 1, i + 1, i - n, i + n, i - n - 1, i - n + 1, i + n - 1, i + n + 1].map(|k| heights[k]);
        let inner: Vec<usize> = (0..n * n).filter(|&i| !edge(i)).collect();
        let pits = inner.iter().filter(|&&i| around(i).iter().all(|&h| h >= heights[i])).count();
        assert_eq!(pits, 0, "of {} places", inner.len());
        // Ridges between valleys, not one dome.
        let tops = inner.iter().filter(|&&i| around(i).iter().all(|&h| h <= heights[i])).count();
        assert!(tops > 10, "{tops} tops");
    }

    #[test]
    fn the_land_around_faces_up() {
        let t = sim_core::MapDef::test_field().build();
        for mesh in Outland::new(&t).meshes() {
            let normals = mesh.attribute(Mesh::ATTRIBUTE_NORMAL).and_then(|n| n.as_float3()).unwrap();
            assert!(normals.iter().all(|n| n[1] > 0.0));
        }
    }
}
