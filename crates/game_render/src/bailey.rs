//! What stands in the baileys of a castle, and the ways men have trodden from
//! gate to gate. The simulation knows nothing of it and soldiers walk through
//! it, so it keeps clear of where they go: those ways, the strip behind the
//! parapets, the foot of the next wall.
use crate::nature::{Growth, Plant};
use crate::stage::hash01;
use bevy::prelude::*;
use sim_core::mapgen::CASTLE_CELL;
use sim_core::math::dist_to_polyline;
use sim_core::{Castle, MapDef, PieceKind, Rect, Terrain, Work};

/// Metres above its foot at which a brazier burns, as `brazier` in castle_yard.py.
pub(crate) const FLAMES: f32 = 1.3;
/// Width of the ways, for the ground.
pub(crate) const WAY: f32 = 5.0;
/// Metres behind the edge of a storey where its garrison stands.
const RANKS: f32 = 11.0;
/// The same for buildings behind the wall that looks at the enemy, where most
/// of the fighting is.
const FRONT: f32 = 20.0;
/// Metres before the next wall where ladders go up.
const FOOT: f32 = 7.0;

/// Shapes of `Plant::House`, with half their widths and depths.
const BARRACKS: (usize, Vec2) = (0, Vec2::new(7.5, 3.4));
const STOREHOUSE: (usize, Vec2) = (1, Vec2::new(3.4, 3.4));
const STABLE: (usize, Vec2) = (2, Vec2::new(6.2, 3.3));
const HALL: (usize, Vec2) = (3, Vec2::new(9.5, 8.4));
/// All of them, by shape.
pub(crate) const HOUSES: [(usize, Vec2); 4] = [BARRACKS, STOREHOUSE, STABLE, HALL];
/// Shapes of `Plant::Stores`.
const SPEARS: usize = 0;
const BALES: usize = 1;
const TUBS: usize = 2;
const FIREWOOD: usize = 3;
const DRUM: usize = 4;
const ARROWS: usize = 5;

/// The shortest way from `a` to `b` around a storey, `off` metres from it.
fn around(a: Vec2, b: Vec2, block: Option<&Rect>, off: f32) -> Vec<Vec2> {
    let Some(block) = block else { return vec![a, b] };
    let (min, max) = block.metres();
    let clear = |p: Vec2, q: Vec2| {
        let n = (p.distance(q) / 2.0).ceil().max(1.0) as i32;
        (0..=n).all(|k| block.distance(p.lerp(q, k as f32 / n as f32)) >= off * 0.6)
    };
    let (lo, hi) = (min - off, max + off);
    let corners = [lo, Vec2::new(hi.x, lo.y), hi, Vec2::new(lo.x, hi.y)];
    let mut ways = vec![vec![a, b]];
    for first in 0..4 {
        for turn in [1, 3] {
            for n in 1..=3 {
                let mut way = vec![a];
                way.extend((0..n).map(|k| corners[(first + k * turn) % 4]));
                way.push(b);
                ways.push(way);
            }
        }
    }
    let long = |w: &Vec<Vec2>| w.windows(2).map(|p| p[0].distance(p[1])).sum::<f32>();
    ways.retain(|w| w.windows(2).all(|p| clear(p[0], p[1])));
    ways.into_iter().min_by(|a, b| long(a).total_cmp(&long(b))).unwrap_or_default()
}

/// The ways from every gate to those of the next storey, and to the keep's door.
pub(crate) fn ways(c: &Castle) -> Vec<Vec<Vec2>> {
    let gates = |tier: usize| c.pieces.iter().filter(move |p| p.kind == PieceKind::Gate && p.tier as usize == tier);
    let mut out = Vec::new();
    for tier in 0..c.storeys.len() {
        let next = c.storeys.get(tier + 1);
        for g in gates(tier) {
            let sill = g.centre();
            let from = sill - g.facing.dir() * 5.0;
            let mut to: Vec<(Vec2, Vec2)> =
                gates(tier + 1).map(|n| (n.centre() + n.facing.dir() * (n.wall * 2.0 + 7.0), n.centre())).collect();
            if next.is_none() {
                let keep = c.keep();
                to = vec![(keep.centre() + keep.facing.dir() * 14.0, keep.centre())];
            }
            for (b, end) in to {
                // Some strips are narrow.
                let mut tries = [10.0, 7.0, 4.0].into_iter().map(|off| around(from, b, next.map(|s| &s.cells), off));
                if let Some(mut way) = tries.find(|w| !w.is_empty()) {
                    way.insert(0, sill);
                    way.push(end);
                    out.push(way);
                }
            }
        }
    }
    out
}

struct Yard<'a> {
    t: &'a Terrain,
    c: &'a Castle,
    seed: u32,
    ways: Vec<Vec<Vec2>>,
    /// Middle, front, and half the width and depth of what stands.
    taken: Vec<(Vec2, Vec2, Vec2)>,
    out: Vec<Growth>,
}

fn right(front: Vec2) -> Vec2 {
    Vec2::new(front.y, -front.x)
}

impl Yard<'_> {
    fn r(&self, k: u32, salt: u32) -> f32 {
        hash01(self.seed ^ k.wrapping_mul(0x9E37), salt)
    }

    /// Metres from the nearest way.
    fn off_the_way(&self, p: Vec2) -> f32 {
        self.ways.iter().map(|w| dist_to_polyline(p, w)).fold(99.0, f32::min)
    }

    /// Whether the open ground of a storey is at `p`, `ranks` behind its edge.
    fn open(&self, tier: usize, p: Vec2, ranks: f32) -> bool {
        let (min, max) = self.c.storeys[tier].cells.metres();
        let inside = (p - min).min(max - p).min_element() >= ranks;
        inside
            && self.t.work_at(p) == Work::Bailey
            && self.t.level_at(p) as usize == tier + 1
            && self.c.storeys.get(tier + 1).is_none_or(|s| s.cells.distance(p) >= FOOT)
            && self.c.pieces.iter().all(|q| !matches!(q.kind, PieceKind::Barricade | PieceKind::Keep) || q.cells.distance(p) >= 4.0)
    }

    /// Whether there is room for a rectangle.
    fn free(&self, tier: usize, at: Vec2, front: Vec2, half: Vec2, ranks: f32, way: f32) -> bool {
        let side = right(front);
        let n = (half / 2.0).ceil().max(Vec2::ONE);
        let apart = |(p, f, h): &(Vec2, Vec2, Vec2)| {
            // All stand along x or y.
            let box_of = |f: Vec2, h: Vec2| if f.x.abs() > 0.5 { h.yx() } else { h };
            let gap = (*p - at).abs() - box_of(*f, *h) - box_of(front, half);
            gap.max_element() >= 0.8
        };
        self.taken.iter().all(apart)
            && (-n.x as i32..=n.x as i32).all(|i| {
                (-n.y as i32..=n.y as i32).all(|j| {
                    let p = at + side * half.x * i as f32 / n.x + front * half.y * j as f32 / n.y;
                    self.open(tier, p, ranks) && self.off_the_way(p) >= way
                })
            })
    }

    fn put(&mut self, plant: Plant, shape: Option<usize>, at: Vec2, front: Vec2, scale: f32) {
        // Far from the numbers of plants, scenery, works and castles.
        let seed = 0x7000_0000 + self.out.len() as u32;
        self.out.push(Growth { shape, ..Growth::new(plant, at, seed, scale).facing(front) });
    }

    /// Something small, if there is room.
    fn set(&mut self, tier: usize, plant: Plant, shape: Option<usize>, at: Vec2, front: Vec2, half: Vec2) -> bool {
        let free = self.free(tier, at, front, half, RANKS - 1.5, 3.5);
        if free {
            self.taken.push((at, front, half));
            self.put(plant, shape, at, front, 1.0);
        }
        free
    }

    /// The best place for a building, off the ways but not hidden away,
    /// along the nearest wall of the storey. `far`: metres from a way beyond
    /// which more doesn't matter.
    fn site(&self, tier: usize, half: Vec2, far: f32, k: u32) -> Option<(Vec2, Vec2)> {
        let cells = self.c.storeys[tier].cells;
        let (min, max) = cells.metres();
        // The enemy comes from the other end of the map.
        let behind = |at: Vec2| if self.c.side == 1 { at.y - min.y } else { max.y - at.y };
        let mut best: Option<(f32, Vec2, Vec2)> = None;
        for (x, y) in cells.cells() {
            let at = Vec2::new(x as f32, y as f32) * CASTLE_CELL;
            let sides = [(at.x - min.x, Vec2::X), (max.x - at.x, Vec2::NEG_X), (at.y - min.y, Vec2::Y), (max.y - at.y, Vec2::NEG_Y)];
            let front = sides.into_iter().min_by(|a, b| a.0.total_cmp(&b.0)).unwrap().1;
            let deep = if front.x.abs() > 0.5 { half.x } else { half.y };
            if tier == 0 && behind(at) < FRONT + deep {
                continue;
            }
            let id = (y * 1024 + x) as u32;
            let score = self.off_the_way(at).min(far) + 16.0 * self.r(id, 300 + k);
            if best.is_none_or(|b| score > b.0) && self.free(tier, at, front, half + 0.8, RANKS, 4.5) {
                best = Some((score, at, front));
            }
        }
        // Its door looks at the nearer way.
        let door = |at: Vec2, front: Vec2| self.off_the_way(at + front * 8.0);
        best.map(|(_, at, front)| (at, if door(at, -front) < door(at, front) { -front } else { front }))
    }

    fn build(&mut self, tier: usize, (shape, half): (usize, Vec2), far: f32, k: u32) -> Option<(Vec2, Vec2)> {
        let (at, front) = self.site(tier, half, far, k)?;
        self.taken.push((at, front, half));
        self.put(Plant::House, Some(shape), at, front, 1.0);
        Some((at, front))
    }

    fn storey(&mut self, tier: usize) {
        let area = |r: &Rect| ((r.x1 - r.x0) * (r.y1 - r.y0)) as f32 * CASTLE_CELL * CASTLE_CELL;
        let room = area(&self.c.storeys[tier].cells) - self.c.storeys.get(tier + 1).map_or(0.0, |s| area(&s.cells));
        let many = |each: f32, most: u32| ((room / each) as u32).min(most);
        let salt = tier as u32 * 1000;
        // The lord lives further in.
        if tier > 0 {
            if let Some((at, front)) = self.build(tier, HALL, 12.0, salt) {
                for s in [-1.0, 1.0] {
                    self.set(tier, Plant::Brazier, Some(0), at + front * 10.5 + right(front) * 4.5 * s, front, Vec2::splat(0.6));
                    self.set(tier, Plant::Cherry, None, at + front * 9.5 + right(front) * 11.0 * s, front, Vec2::splat(1.5));
                }
            }
        }
        // Rice and powder in rows of white storehouses.
        for k in 0..many(13000.0, 4) {
            let row = Vec2::new(STOREHOUSE.1.x * 3.0 + 1.6, STOREHOUSE.1.y);
            let Some((at, front)) = self.site(tier, row, 26.0, salt + 10 + k) else { break };
            for i in [-1.0, 0.0, 1.0] {
                self.put(Plant::House, Some(STOREHOUSE.0), at + right(front) * i * (STOREHOUSE.1.x * 2.0 + 0.8), front, 1.0);
            }
            self.taken.push((at, front, row));
            for (x, shape) in [(-7.2, BALES), (0.4, TUBS), (7.0, BALES)] {
                self.set(tier, Plant::Stores, Some(shape), at + right(front) * x + front * 5.6, front, Vec2::new(1.7, 0.8));
            }
            self.set(tier, Plant::Cart, None, at + right(front) * 3.6 + front * 7.5, right(front), Vec2::new(1.2, 2.4));
        }
        for k in 0..many(4800.0, 12) {
            let Some((at, front)) = self.build(tier, BARRACKS, 20.0, salt + 20 + k) else { break };
            let side = right(front);
            let [racks, well, tree] = [330, 331, 332].map(|j| self.r(salt + k, j));
            self.set(tier, Plant::Stores, Some(SPEARS), at + front * 5.2 + side * (racks * 8.0 - 4.0), front, Vec2::new(2.4, 0.8));
            self.set(tier, Plant::Stores, Some(TUBS), at + side * 9.6, side, Vec2::new(1.1, 0.6));
            if racks < 0.6 {
                self.set(tier, Plant::Stores, Some(FIREWOOD), at - front * 5.0 - side * (well * 6.0 - 3.0), -front, Vec2::new(1.6, 0.7));
            }
            if well < 0.5 {
                self.set(tier, Plant::Well, None, at + front * 7.5 - side * 6.5, front, Vec2::splat(1.4));
            }
            if tree < 0.6 {
                self.set(tier, Plant::Pine, None, at - side * 11.0, front, Vec2::splat(1.6));
            }
        }
        for k in 0..many(15000.0, 3) {
            let Some((at, front)) = self.build(tier, STABLE, 16.0, salt + 40 + k) else { break };
            self.set(tier, Plant::Stores, Some(FIREWOOD), at - right(front) * 8.6, right(front), Vec2::new(1.6, 0.7));
            self.set(tier, Plant::Stack, None, at + right(front) * 8.8, front, Vec2::splat(1.4));
            self.set(tier, Plant::Cart, None, at + front * 6.6 - right(front) * 3.0, front, Vec2::new(1.2, 2.4));
        }
        self.gates(tier);
        self.watch(tier);
        // Trees, and a few vegetables.
        let cells: Vec<_> = self.c.storeys[tier].cells.cells().collect();
        for k in 0..many(750.0, 60) {
            let q = [340, 341, 342, 343, 344].map(|j| self.r(salt + 200 + k, j));
            let (x, y) = cells[(q[0] * cells.len() as f32) as usize % cells.len()];
            let at = (Vec2::new(x as f32, y as f32) + Vec2::new(q[1], q[2])) * CASTLE_CELL;
            let (plant, half) = match q[3] {
                v if v < 0.52 => (Plant::Pine, Vec2::splat(1.6)),
                v if v < 0.78 => (Plant::Cherry, Vec2::splat(1.6)),
                v if v < 0.88 => (Plant::Bush, Vec2::splat(0.8)),
                _ => (Plant::Garden, Vec2::new(2.6, 2.1)),
            };
            if self.free(tier, at, Vec2::Y, half, RANKS + 1.0, 5.0) {
                self.taken.push((at, Vec2::Y, half));
                self.put(plant, None, at, Vec2::Y, if plant == Plant::Pine { 0.45 + 0.2 * q[4] } else { 0.65 + 0.2 * q[4] });
            }
        }
    }

    /// Fires and banners on both sides of the way in.
    fn gates(&mut self, tier: usize) {
        let gates: Vec<_> = self.c.pieces.iter().filter(|p| p.kind == PieceKind::Gate && p.tier as usize == tier).cloned().collect();
        for g in gates {
            let (inward, side) = (-g.facing.dir(), right(-g.facing.dir()));
            for s in [-1.0, 1.0] {
                self.set(tier, Plant::Brazier, Some(0), g.centre() + inward * 9.7 + side * 6.0 * s, inward, Vec2::splat(0.5));
                // A drum to call the garrison, and what it shoots.
                let store = if s > 0.0 { DRUM } else { ARROWS };
                self.set(tier, Plant::Stores, Some(store), g.centre() + inward * 9.9 + side * 8.4 * s, inward, Vec2::new(1.1, 0.7));
                let banners = |x: f32| g.centre() + inward * 12.0 + side * x * s;
                if [12.0, 16.0, 21.0].into_iter().any(|x| self.set(tier, Plant::Nobori, None, banners(x), inward, Vec2::new(4.9, 0.8))) {
                    self.out.last_mut().unwrap().side = Some(self.c.side);
                }
            }
        }
        if tier + 1 == self.c.storeys.len() {
            let k = self.c.keep().clone();
            for s in [-1.0, 1.0] {
                let at = k.centre() + k.facing.dir() * 14.6 + right(k.facing.dir()) * 4.2 * s;
                self.set(tier, Plant::Brazier, Some(0), at, k.facing.dir(), Vec2::splat(0.5));
            }
        }
    }

    /// Fires for those who watch the walls.
    fn watch(&mut self, tier: usize) {
        const APART: f32 = 34.0;
        let (min, max) = self.c.storeys[tier].cells.metres();
        let (lo, hi) = (min + RANKS - 1.0, max - RANKS + 1.0);
        for (a, b) in [(lo, Vec2::new(hi.x, lo.y)), (Vec2::new(hi.x, lo.y), hi), (hi, Vec2::new(lo.x, hi.y)), (Vec2::new(lo.x, hi.y), lo)] {
            let n = (a.distance(b) / APART).round().max(1.0) as i32;
            for k in 0..n {
                let at = a.lerp(b, (k as f32 + 0.5) / n as f32);
                let along = (b - a).normalize();
                if self.set(tier, Plant::Brazier, Some(0), at, Vec2::Y, Vec2::splat(0.45)) && k % 2 == 0 {
                    self.set(tier, Plant::Stores, Some(ARROWS), at + along * 2.4, along.perp(), Vec2::new(1.1, 0.7));
                }
            }
        }
    }
}

/// Everything in the baileys of the map's castle, if it has one.
pub(crate) fn bailey(map: &MapDef, t: &Terrain) -> Vec<Growth> {
    let Some(c) = &t.castle else { return Vec::new() };
    let mut y = Yard { t, c, seed: map.seed as u32, ways: ways(c), taken: Vec::new(), out: Vec::new() };
    for tier in 0..c.storeys.len() {
        y.storey(tier);
    }
    y.out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn castles() -> Vec<MapDef> {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/maps");
        let maps = std::fs::read_dir(dir).unwrap().map(|e| std::fs::read_to_string(e.unwrap().path()).unwrap());
        maps.map(|s| ron::from_str::<MapDef>(&s).unwrap()).filter(|m| m.castle.is_some()).collect()
    }

    #[test]
    fn baileys_are_lived_in_but_clear_where_men_go() {
        let maps = castles();
        assert!(maps.len() >= 3);
        for map in maps {
            let t = map.build();
            let c = t.castle.as_ref().unwrap();
            let all = bailey(&map, &t);
            if let Ok(dir) = std::env::var("BAILEY_OUT") {
                let lines: Vec<String> =
                    all.iter().map(|g| format!("{:?} {} {} {}", g.plant, g.shape.unwrap_or(9), g.at.x, g.at.y)).collect();
                std::fs::write(format!("{dir}/{}.txt", map.name.replace(' ', "_")), lines.join("\n")).unwrap();
            }
            let count = |p: Plant| all.iter().filter(|g| g.plant == p).count();
            assert!(
                count(Plant::House) >= 2 && count(Plant::Brazier) >= 8,
                "{}: {} houses, {} fires",
                map.name,
                count(Plant::House),
                count(Plant::Brazier)
            );
            let ways = ways(c);
            for g in &all {
                assert!(t.work_at(g.at) == Work::Bailey, "{:?} at {} is not on open ground", g.plant, g.at);
                let off = ways.iter().map(|w| dist_to_polyline(g.at, w)).fold(99.0, f32::min);
                assert!(off > if g.plant == Plant::House { 7.0 } else { 3.0 }, "{:?} at {} stands in the way", g.plant, g.at);
            }
            assert_eq!(format!("{all:?}"), format!("{:?}", bailey(&map, &t)));
        }
    }

    #[test]
    fn a_way_leads_from_every_gate_and_around_the_walls() {
        for map in castles() {
            let t = map.build();
            let c = t.castle.as_ref().unwrap();
            let ways = ways(c);
            for g in c.pieces.iter().filter(|p| p.kind == PieceKind::Gate) {
                assert!(ways.iter().any(|w| w[0] == g.centre()), "{}: no way from the gate at {}", map.name, g.centre());
            }
            for w in &ways {
                let level = |p: Vec2| t.level_at(p);
                // Between its ends, which lie in the gates.
                for p in w[1..w.len() - 1].windows(2) {
                    for k in 0..=20 {
                        let q = p[0].lerp(p[1], k as f32 / 20.0);
                        assert_eq!(level(q), level(p[0]), "{}: {q} on {w:?}", map.name);
                    }
                }
            }
        }
    }
}
