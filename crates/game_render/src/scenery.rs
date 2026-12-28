//! What stands around the battlefield: hamlets along the roads, a shrine, the
//! armies' camps, groves. The simulation knows nothing of any of it, so all of
//! it stays outside the map, where nobody can go.
use crate::nature::{Growth, Plant};
use crate::render3d::hash01;
use bevy::prelude::*;
use sim_core::mapgen::ValueNoise;
use sim_core::math::dist_to_polyline;
use sim_core::{MapDef, Terrain};

/// Metres from the map's edge that stay empty.
pub const MARGIN: f32 = 6.0;
/// How far out things still stand.
const BELT: f32 = 150.0;

struct Builder<'a> {
    map: &'a MapDef,
    size: Vec2,
    roads: Vec<(Vec<Vec2>, f32)>,
    river_mouths: Vec<Vec2>,
    /// What stands already, with its radius.
    taken: Vec<(Vec2, f32)>,
    out: Vec<Growth>,
}

fn points(v: &[(f32, f32)]) -> Vec<Vec2> {
    v.iter().map(|&(x, y)| Vec2::new(x, y)).collect()
}

/// Metres outside the map; negative inside.
pub fn outside(size: Vec2, p: Vec2) -> f32 {
    (-p).max(p - size).max_element()
}

/// Which way is out, from a point on or near the edge.
fn outward(size: Vec2, p: Vec2) -> Vec2 {
    let gaps = [(p.x, Vec2::NEG_X), (size.x - p.x, Vec2::X), (p.y, Vec2::NEG_Y), (size.y - p.y, Vec2::Y)];
    gaps.into_iter().min_by(|a, b| a.0.total_cmp(&b.0)).unwrap().1
}

impl Builder<'_> {
    /// Puts something there unless it is in the way of something else. `facing`
    /// is where its front looks.
    fn place(&mut self, plant: Plant, at: Vec2, facing: Vec2, radius: f32, scale: f32) -> bool {
        let clear = outside(self.size, at) >= MARGIN + radius
            && self.taken.iter().all(|(p, r)| p.distance(at) > r + radius)
            && self.river_mouths.iter().all(|p| p.distance(at) > 45.0 + radius)
            && self.roads.iter().all(|(line, width)| dist_to_polyline(at, line) > width * 0.5 + radius);
        if clear {
            self.taken.push((at, radius));
            self.put(plant, at, facing, scale, None);
        }
        clear
    }

    fn put(&mut self, plant: Plant, at: Vec2, facing: Vec2, scale: f32, side: Option<u8>) {
        // Far from the numbers of the map's own plants.
        let seed = 0x4000_0000 + self.out.len() as u32;
        self.out.push(Growth { side, ..Growth::new(plant, at, seed, scale).facing(facing) });
    }

    /// Farmhouses on both sides of a road that leaves the map at `end`.
    fn hamlet(&mut self, end: Vec2, id: u32) {
        let ahead = outward(self.size, end);
        let aside = ahead.perp();
        let r = |k: u32, salt| hash01(id * 64 + k, salt);
        for k in 0..6u32 {
            let s = if k % 2 == 0 { 1.0 } else { -1.0 };
            let front = -aside * s;
            let at = end + ahead * (24.0 + 13.0 * k as f32 + 7.0 * r(k, 110)) + aside * s * (17.0 + 9.0 * r(k, 111));
            if r(k, 112) < 0.25 || !self.place(Plant::Farmhouse, at, front, 7.5, 0.95 + 0.12 * r(k, 113)) {
                continue;
            }
            if k == 0 {
                // Where the village draws its water.
                self.place(Plant::Well, at + front * 11.5 + ahead * 2.5, front, 1.3, 1.0);
            }
            if r(k, 146) < 0.45 {
                self.place(Plant::Cart, at + front * 11.2 - ahead * 4.5, ahead, 1.6, 1.0);
            }
            // The headman and a few others live behind walls, with a storehouse.
            if k == 1 || r(k, 147) < 0.22 {
                for x in [-8.0, -4.0, 4.0, 8.0] {
                    self.put(Plant::Wall, at + front * 9.0 + ahead * x, front, 1.0, None);
                }
                for (x, y) in [(-10.0, 7.0), (-10.0, 3.0), (10.0, 7.0), (10.0, 3.0)] {
                    self.put(Plant::Wall, at + front * y + ahead * x, ahead, 1.0, None);
                }
                self.place(Plant::Storehouse, at - front * 12.0 + ahead * 2.0, front, 3.6, 1.0);
                continue;
            }
            // A fence towards the road, vegetables beside the house.
            for x in [-3.1, 3.1] {
                self.put(Plant::Fence, at + front * 9.0 + ahead * x, front, 1.0, None);
            }
            self.place(Plant::Garden, at + ahead * 10.0 - front * 3.2, front, 2.4, 1.0);
            self.place(Plant::Stack, at + ahead * 9.5 + front * 2.0, front, 1.3, 0.9 + 0.3 * r(k, 114));
            if r(k, 115) < 0.55 {
                self.place(Plant::Cherry, at - ahead * 10.5 + front * (3.0 * r(k, 116)), front, 2.5, 0.85 + 0.35 * r(k, 117));
            }
            for j in 0..3 {
                let spread = ahead * (j as f32 - 1.0) * 4.2 + front * 2.0 * (r(k * 8 + j, 118) - 0.5);
                self.place(Plant::Bamboo, at - front * 11.5 + spread, front, 1.9, 0.85 + 0.35 * r(k * 8 + j, 119));
            }
        }
    }

    /// A gate, lanterns along the way, the shrine and its cherry trees.
    fn shrine(&mut self, gate: Vec2, ahead: Vec2) {
        let aside = ahead.perp();
        if !self.place(Plant::Shrine, gate + ahead * 27.0, -ahead, 6.0, 1.15) {
            return;
        }
        self.place(Plant::Torii, gate, -ahead, 4.0, 1.0);
        for k in 0..3 {
            for s in [-3.2, 3.2] {
                self.place(Plant::Lantern, gate + ahead * (6.0 + 5.5 * k as f32) + aside * s, -ahead, 0.5, 1.0);
            }
        }
        for (x, y) in [(-9.0, 14.0), (9.5, 17.0), (-10.0, 27.0), (11.0, 30.0), (-4.0, 38.0), (5.0, 39.0)] {
            self.place(Plant::Cherry, gate + ahead * y + aside * x, -ahead, 2.5, 0.95 + 0.25 * hash01(y as u32, 120));
        }
    }

    /// An army's camp behind its deployment zone.
    fn camp(&mut self, side: u8) {
        let (y, ahead) = if side == 0 { (0.0, Vec2::Y) } else { (self.size.y, Vec2::NEG_Y) };
        // As near the middle as roads and rivers allow.
        for k in 0..16 {
            let off = (k as f32 / 2.0).ceil() * 26.0 * if k % 2 == 0 { 1.0 } else { -1.0 };
            let at = Vec2::new(self.size.x * 0.5 + off, y) - ahead * 21.0;
            if !self.place(Plant::Curtain, at, ahead, 10.5, 1.0) {
                continue;
            }
            self.out.last_mut().unwrap().side = Some(side);
            let right = Vec2::new(ahead.y, -ahead.x);
            for (x, y) in [(0.0, 0.5), (-15.0, 5.0), (15.5, 3.0), (-24.0, 1.0), (25.0, 6.0)] {
                self.put(Plant::Campfire, at + right * x + ahead * y, ahead, 1.0, None);
            }
            self.put(Plant::Command, at, ahead, 1.0, Some(side));
            // Banners, tents of the guard and what a camp eats.
            for x in [-17.0, 17.0] {
                if self.place(Plant::Nobori, at + right * x - ahead * 4.0, ahead, 4.6, 1.0) {
                    self.out.last_mut().unwrap().side = Some(side);
                }
            }
            for (x, y) in [(-13.0, -11.0), (13.5, -12.0), (-9.0, -13.0)] {
                self.place(Plant::Cart, at + right * x + ahead * y, right, 1.6, 1.0);
            }
            return;
        }
    }

    /// The one great building in the land: a castle or a temple beyond the
    /// farther army, where the camera looks first.
    fn landmark(&mut self) {
        const SCALE: f32 = 6.0;
        let r = |salt| hash01(self.map.seed as u32, salt);
        let plant = if r(150) < 0.6 { Plant::Castle } else { Plant::Temple };
        // Near the middle, but clear of roads and rivers that leave the map.
        let ways: Vec<f32> = self
            .roads
            .iter()
            .flat_map(|(line, _)| line)
            .chain(&self.river_mouths)
            .filter(|p| p.y > self.size.y - 60.0)
            .map(|p| p.x)
            .collect();
        let clear = |x: f32| ways.iter().map(|w| (w - x).abs()).fold(130.0, f32::min);
        let spots = [0.12, 0.88, 0.24, 0.76, 0.36, 0.64].map(|f| self.size.x * (f + 0.05 * (r(151) - 0.5)));
        let x = spots.into_iter().max_by(|a, b| clear(*a).total_cmp(&clear(*b))).unwrap();
        let at = Vec2::new(x, self.size.y + 215.0 + 40.0 * r(152));
        self.put(plant, at, Vec2::new(self.size.x * 0.5 - x, -900.0).normalize(), SCALE, None);
        // Old trees at its foot.
        for k in 0..26u32 {
            let q = |salt| hash01(self.map.seed as u32 ^ k << 8, salt);
            let off = Vec2::new((q(153) - 0.5) * 150.0, -24.0 - 26.0 * q(154));
            self.place(if q(155) < 0.7 { Plant::Pine } else { Plant::Cedar }, at + off, Vec2::NEG_Y, 2.2, 0.75 + 0.45 * q(156));
        }
    }

    /// A few cliffs, where the hills around come close.
    fn cliffs(&mut self) {
        let r = |k: u32, salt| hash01(self.map.seed as u32 ^ k << 8, salt);
        let spots: Vec<(Vec2, Vec2)> = (0..5u32)
            .map(|k| {
                // Around the map, but not behind the armies, where the camera starts.
                let along = 0.15 + 0.70 * r(k, 140);
                let west = k % 2 == 0;
                let x = if west { -1.0 } else { 1.0 };
                let out = 78.0 + 46.0 * r(k, 141);
                (Vec2::new(if west { -out } else { self.size.x + out }, self.size.y * along), Vec2::new(-x, 0.3 * (r(k, 142) - 0.5)))
            })
            .collect();
        for (k, (at, front)) in spots.into_iter().enumerate() {
            let k = k as u32;
            let aside = front.perp();
            for j in 0..5u32 {
                let q = r(k * 8 + j, 143);
                let p = at + aside * ((j as f32 - 2.0) * 9.0 + 4.0 * q) - front * (6.0 * r(k * 8 + j, 144) - 1.5 * (j as f32 - 2.0).abs());
                let scale = (3.4 - 0.65 * (j as f32 - 2.0).abs()) * (0.75 + 0.5 * r(k * 8 + j, 145));
                if self.place(Plant::Crag, p, front, 3.0, scale) && q > 0.35 {
                    self.place(if q > 0.7 { Plant::Pine } else { Plant::Cedar }, p + front * 10.0 + aside * 3.0, front, 2.0, 0.8 + 0.4 * q);
                }
            }
        }
    }

    /// Trees that carry the map's woods on past its edge.
    fn groves(&mut self) {
        const STEP: f32 = 8.0;
        let noise = ValueNoise::new(4243);
        let cells = ((self.size + 2.0 * BELT) / STEP).as_uvec2();
        for id in 0..cells.x * cells.y {
            let r = |salt| hash01(id, salt);
            let at = (UVec2::new(id % cells.x, id / cells.x).as_vec2() + Vec2::new(r(121), r(122))) * STEP - BELT;
            let out = outside(self.size, at);
            if !(MARGIN..BELT).contains(&out) || noise.noise(at / 70.0) + 0.8 * noise.noise(at / 26.0) < 0.22 || r(123) > 0.62 {
                continue;
            }
            let plant = match r(124) {
                k if k < 0.34 => Plant::Cedar,
                k if k < 0.60 => Plant::Pine,
                k if k < 0.80 => Plant::Broadleaf,
                k if k < 0.92 => Plant::Bamboo,
                _ => Plant::Cherry,
            };
            let turn = Vec2::from_angle(r(125) * std::f32::consts::TAU);
            self.place(plant, at, turn, 2.2, 0.75 + 0.5 * r(126));
        }
    }
}

pub fn scenery(map: &MapDef, t: &Terrain) -> Vec<Growth> {
    let size = Vec2::new(t.width(), t.depth());
    let on_edge = |p: &Vec2| outside(size, *p) > -6.0;
    let ends = |v: &[Vec2]| -> Vec<Vec2> { [v[0], v[v.len() - 1]].into_iter().filter(on_edge).collect() };
    let mut b = Builder { map, size, roads: vec![], river_mouths: vec![], taken: vec![], out: vec![] };
    b.river_mouths = b.map.rivers.iter().flat_map(|r| ends(&points(&r.points))).collect();
    let mut exits: Vec<Vec2> = Vec::new();
    for road in &map.roads {
        let mut line = points(&road.points);
        let leaving = ends(&line);
        for end in leaving {
            // The road goes on: nothing may stand on it.
            let beyond = end.clamp(Vec2::ZERO, size) + outward(size, end) * BELT;
            if line[0] == end {
                line.insert(0, beyond);
            } else {
                line.push(beyond);
            }
            exits.push(end.clamp(Vec2::ZERO, size));
        }
        b.roads.push((line, road.width));
    }
    b.camp(0);
    b.camp(1);
    // Without roads people still live to the west and east.
    if exits.is_empty() {
        exits = vec![Vec2::new(0.0, size.y * 0.42), Vec2::new(size.x, size.y * 0.61)];
    }
    let gate = exits[exits.len() / 2];
    let ahead = outward(size, gate);
    b.shrine(gate + ahead * 14.0 + ahead.perp() * 52.0, ahead);
    for (k, &end) in exits.iter().take(6).enumerate() {
        b.hamlet(end, k as u32);
    }
    b.landmark();
    b.cliffs();
    b.groves();
    b.out
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim_core::mapgen::{River, Road};

    fn count(all: &[Growth], plant: Plant) -> usize {
        all.iter().filter(|g| g.plant == plant).count()
    }

    #[test]
    fn everything_stands_outside_the_map() {
        let mut map = MapDef::test_field();
        map.roads = vec![Road { points: vec![(0.0, 300.0), (400.0, 380.0), (800.0, 300.0)], width: 8.0 }];
        map.rivers = vec![River { points: vec![(400.0, 0.0), (400.0, 800.0)], width: 24.0, deep: true, fords: vec![] }];
        for map in [map, MapDef::test_field()] {
            let t = map.build();
            let size = Vec2::new(t.width(), t.depth());
            let all = scenery(&map, &t);
            for g in &all {
                assert!(outside(size, g.at) >= MARGIN * 0.5, "{g:?}");
                if !map.roads.is_empty() && !matches!(g.plant, Plant::Fence) {
                    assert!((g.at.y - 300.0).abs() > 4.0, "on the road: {g:?}");
                }
            }
            assert_eq!((count(&all, Plant::Curtain), count(&all, Plant::Command)), (2, 2));
            assert_eq!(count(&all, Plant::Castle) + count(&all, Plant::Temple), 1, "one landmark");
            assert!(count(&all, Plant::Wall) >= 8 && count(&all, Plant::Well) >= 1);
            assert!(count(&all, Plant::Farmhouse) >= 3 && count(&all, Plant::Shrine) == 1 && count(&all, Plant::Cherry) > 3);
            // Growing on a server or on a second look must give the same.
            assert_eq!(format!("{all:?}"), format!("{:?}", scenery(&map, &t)));
        }
    }
}
