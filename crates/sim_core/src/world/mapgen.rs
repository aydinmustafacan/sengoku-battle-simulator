//! Procedural map construction from a small declarative description.
use super::castle::lay_out;
pub use super::castle::{CastleDef, Corner, GateDef, KeepDef, Tier, CASTLE_CELL, GATE_HEIGHT, KEEP_HEIGHTS, PARAPET_HEIGHT, WALL_HEIGHTS};
use super::terrain::{Deck, Terrain, TerrainKind, Work};
use crate::math::{dist_to_polyline, Vec2};
use crate::world::Season;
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

/// Leads over a river; its ends should lie on firm ground.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Bridge {
    pub from: (f32, f32),
    pub to: (f32, f32),
    pub width: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Facing {
    North,
    East,
    South,
    West,
}

impl Facing {
    pub const ALL: [Facing; 4] = [Facing::North, Facing::East, Facing::South, Facing::West];
    /// North is towards the second side's edge of the map.
    pub fn dir(self) -> Vec2 {
        match self {
            Facing::North => Vec2::Y,
            Facing::East => Vec2::X,
            Facing::South => Vec2::NEG_Y,
            Facing::West => Vec2::NEG_X,
        }
    }
    /// Whether a wall that faces this way runs from west to east.
    pub fn is_along_x(self) -> bool {
        matches!(self, Facing::North | Facing::South)
    }
    pub(super) fn mirrored(self) -> Facing {
        match self {
            Facing::North => Facing::South,
            Facing::South => Facing::North,
            other => other,
        }
    }
}

/// A farmhouse of three cells by two.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct House {
    pub x: f32,
    pub y: f32,
    pub facing: Facing,
}

impl House {
    /// Corners of its ground, on the grid.
    pub fn footprint(&self, cell: f32) -> (Vec2, Vec2) {
        let size = match self.facing {
            Facing::North | Facing::South => Vec2::new(3.0, 2.0),
            Facing::East | Facing::West => Vec2::new(2.0, 3.0),
        } * cell;
        let min = ((Vec2::new(self.x, self.y) - size * 0.5) / cell).round() * cell;
        (min, min + size)
    }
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
    #[serde(default)]
    pub bridges: Vec<Bridge>,
    /// Lines of stakes, best along the grid. Roads and water leave gaps in them.
    #[serde(default)]
    pub palisades: Vec<Vec<(f32, f32)>>,
    #[serde(default)]
    pub houses: Vec<House>,
    /// Held by the side in whose half it stands, which deploys inside.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub castle: Option<CastleDef>,
    /// Depth of each side's deployment zone from its map edge.
    #[serde(default = "d_deploy")]
    pub deploy_depth: f32,
    /// The time of year the map shows unless the player picks another.
    #[serde(default)]
    pub season: Season,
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
            bridges: vec![],
            palisades: vec![],
            houses: vec![],
            castle: None,
            deploy_depth: 160.0,
            season: Season::default(),
        }
    }
    /// Deployment rectangle (min, max) for a side. Side 0 deploys at the south
    /// edge (low y), side 1 at the north edge.
    pub fn deploy_zone(&self, side: u8) -> (Vec2, Vec2) {
        if let Some(c) = self.castle.as_ref().filter(|_| self.castle_side() == Some(side)) {
            return c.bounds();
        }
        let m = 20.0;
        if side == 0 {
            (Vec2::new(m, m), Vec2::new(self.width - m, m + self.deploy_depth))
        } else {
            (Vec2::new(m, self.depth - m - self.deploy_depth), Vec2::new(self.width - m, self.depth - m))
        }
    }

    /// Who holds the castle, if there is one.
    pub fn castle_side(&self) -> Option<u8> {
        self.castle.as_ref().map(|c| u8::from(c.centre().y > self.depth * 0.5))
    }

    /// The map for a battle in which this side attacks: if it would have the
    /// castle, the other way round.
    pub fn for_attacker(&self, attacker: u8) -> MapDef {
        if self.castle_side() == Some(attacker) {
            self.mirrored()
        } else {
            self.clone()
        }
    }

    /// The same map with north and south exchanged, so that the other side has
    /// the castle.
    pub fn mirrored(&self) -> MapDef {
        let mut m = self.clone();
        let flip = |y: &mut f32| *y = self.depth - *y;
        m.hills.iter_mut().for_each(|h| flip(&mut h.y));
        m.forests.iter_mut().chain(&mut m.rough).for_each(|a| flip(&mut a.y));
        m.paddies.iter_mut().for_each(|r| r.y = self.depth - r.y - r.h);
        let lines = m.ridges.iter_mut().map(|r| &mut r.points).chain(m.roads.iter_mut().map(|r| &mut r.points));
        let lines = lines.chain(m.rivers.iter_mut().flat_map(|r| [&mut r.points, &mut r.fords])).chain(&mut m.palisades);
        lines.flatten().for_each(|p| flip(&mut p.1));
        for b in &mut m.bridges {
            flip(&mut b.from.1);
            flip(&mut b.to.1);
        }
        for h in &mut m.houses {
            flip(&mut h.y);
            h.facing = h.facing.mirrored();
        }
        m.castle = m.castle.map(|c| c.mirrored(self.depth));
        m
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

        let decks: Vec<Deck> = self
            .bridges
            .iter()
            .map(|b| {
                let (from, to) = (Vec2::from(b.from), Vec2::from(b.to));
                Deck { from, to, heights: (base_h(from), base_h(to)) }
            })
            .collect();
        // Banks of earth lead up to the bridges.
        let embanked = |p: Vec2, h: f32| -> f32 {
            let in_river = self.rivers.iter().zip(&river_pts).any(|(r, rp)| dist_to_polyline(p, rp) < r.width * 0.5 - cell * 0.8);
            if in_river {
                return h;
            }
            self.bridges.iter().zip(&decks).fold(h, |h, (b, d)| {
                let aside = dist_to_polyline(p, &[d.from, d.to]) - b.width * 0.5;
                h.max(d.height_at(p) - 0.1 - aside.max(0.0) * 0.6)
            })
        };

        let mut heights = Vec::with_capacity((cols + 1) * (rows + 1));
        for iy in 0..=rows {
            for ix in 0..=cols {
                let p = Vec2::new(ix as f32 * cell, iy as f32 * cell);
                heights.push(embanked(p, base_h(p) - river_carve(p)));
            }
        }

        let castle = self.castle.as_ref().and_then(|def| match def.problem(self.width, self.depth, cell) {
            None => Some(lay_out(def, cols, rows, cell, base_h(def.centre()))),
            Some(problem) => {
                eprintln!("{}: no castle: {problem}", self.name);
                None
            }
        });
        if let Some(l) = &castle {
            // The land around rises or falls to the castle's ground.
            const BLEND: f32 = 56.0;
            let level = |x: usize, y: usize| l.heights[y * (cols + 1) + x].is_some();
            let ends = (0..l.heights.len()).filter(|&i| l.heights[i].is_some()).map(|i| (i % (cols + 1), i / (cols + 1)));
            let (lo, hi) = ends.fold(((cols, rows), (0, 0)), |(lo, hi), (x, y)| ((x.min(lo.0), y.min(lo.1)), (x.max(hi.0), y.max(hi.1))));
            let (lo, hi) = (Vec2::new(lo.0 as f32, lo.1 as f32) * cell, Vec2::new(hi.0 as f32, hi.1 as f32) * cell);
            for iy in 0..=rows {
                for ix in 0..=cols {
                    let i = iy * (cols + 1) + ix;
                    if level(ix, iy) {
                        heights[i] = l.heights[i].unwrap_or(l.ground);
                        continue;
                    }
                    let p = Vec2::new(ix as f32, iy as f32) * cell;
                    let away = (p.distance(p.clamp(lo, hi)) / BLEND).min(1.0);
                    let much = 1.0 - away * away * (3.0 - 2.0 * away);
                    heights[i] += (l.ground - heights[i]) * much;
                }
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
                        let at_ford = r.fords.iter().any(|f| p.distance(Vec2::new(f.0, f.1)) < r.width.max(14.0) * 0.9);
                        k = if r.deep && !at_ford { TerrainKind::DeepWater } else { TerrainKind::ShallowWater };
                        water[cy * cols + cx] = base_h(p) - 0.6;
                    }
                }
                kinds[cy * cols + cx] = k;
            }
        }
        let mut works = self.build_works(cols, rows, &mut kinds);
        let castle = castle.map(|l| {
            if works.is_empty() {
                works = vec![Work::None; cols * rows];
            }
            // Nothing grows close to the walls, where it would give cover.
            let cleared = l.castle.storeys[0].cells.grown(8);
            for (x, y) in cleared.cells().filter(|&(x, y)| x < cols && y < rows) {
                let k = &mut kinds[y * cols + x];
                if matches!(k, TerrainKind::Forest | TerrainKind::Rough | TerrainKind::Paddy) {
                    *k = TerrainKind::Grass;
                }
            }
            for (i, work) in l.works {
                works[i] = work;
                kinds[i] = TerrainKind::Grass;
            }
            l.castle
        });
        Terrain { cols, rows, cell, heights, kinds, water, works, decks, castle }
    }

    /// Puts up what people built. Bridges turn water into road.
    fn build_works(&self, cols: usize, rows: usize, kinds: &mut [TerrainKind]) -> Vec<Work> {
        if self.bridges.is_empty() && self.palisades.is_empty() && self.houses.is_empty() {
            return Vec::new();
        }
        let cell = self.cell;
        let mut works = vec![Work::None; cols * rows];
        let is_way = |k: TerrainKind| matches!(k, TerrainKind::Road | TerrainKind::ShallowWater | TerrainKind::DeepWater);
        for line in &self.palisades {
            for (a, b) in line.iter().zip(line.iter().skip(1)).map(|(a, b)| (Vec2::from(*a), Vec2::from(*b))) {
                let n = (a.distance(b) / cell * 4.0).ceil().max(1.0) as usize;
                for p in (0..=n).map(|i| a.lerp(b, i as f32 / n as f32) / cell) {
                    let (cx, cy) = (p.x as usize, p.y as usize);
                    if cx < cols && cy < rows && !is_way(kinds[cy * cols + cx]) {
                        works[cy * cols + cx] = Work::Palisade;
                    }
                }
            }
        }
        for cy in 0..rows {
            for cx in 0..cols {
                let (i, p) = (cy * cols + cx, Vec2::new(cx as f32 + 0.5, cy as f32 + 0.5) * cell);
                let inside = |(min, max): (Vec2, Vec2)| p.cmpgt(min).all() && p.cmplt(max).all();
                if self.houses.iter().any(|h| inside(h.footprint(cell))) {
                    works[i] = Work::House;
                }
                let on = |b: &Bridge| dist_to_polyline(p, &[b.from.into(), b.to.into()]) <= b.width * 0.5;
                if let Some(deck) = self.bridges.iter().position(on) {
                    if matches!(kinds[i], TerrainKind::ShallowWater | TerrainKind::DeepWater) {
                        works[i] = Work::Bridge { deck: deck as u8, over: kinds[i] };
                        kinds[i] = TerrainKind::Road;
                    }
                }
            }
        }
        works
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
