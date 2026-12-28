//! Where the ships of a fleet go when they are told to go somewhere together.
use crate::battle::NavalBattle;
use crate::fleet::ShipId;
use sim_base::math::{local_to_world, right_of, safe_norm, Vec2};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Formation {
    /// As they are to each other now.
    #[default]
    Keep,
    /// Side by side: all bows to the enemy.
    Abreast,
    /// One behind the other: all broadsides.
    Ahead,
    /// Kakuyoku, the crane's wing: a crescent with its horns forward, big ships
    /// in the middle.
    CraneWing,
    /// Gyorin, the fish scale: a wedge led by the biggest.
    Wedge,
}

impl Formation {
    pub const ALL: [Formation; 5] = [Formation::Keep, Formation::Abreast, Formation::Ahead, Formation::CraneWing, Formation::Wedge];

    pub fn label(self) -> &'static str {
        match self {
            Formation::Keep => "Keep places",
            Formation::Abreast => "Line abreast",
            Formation::Ahead => "Line ahead",
            Formation::CraneWing => "Crane's wing",
            Formation::Wedge => "Fish scale",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub ship: ShipId,
    pub dest: Vec2,
    pub facing: Vec2,
}

impl NavalBattle {
    /// Places for `ships` around `dest`, bows towards `facing`.
    pub fn place(&self, ships: &[ShipId], formation: Formation, dest: Vec2, facing: Vec2) -> Vec<Placement> {
        let ids: Vec<ShipId> = ships.iter().copied().filter(|&s| (s as usize) < self.ships.len()).collect();
        if ids.is_empty() {
            return vec![];
        }
        let deck = |s: ShipId| self.deck_of(s);
        let middle = ids.iter().map(|&s| self.ships[s as usize].pos).sum::<Vec2>() / ids.len() as f32;
        let right = right_of(facing);
        // From left to right as they lie now, so that nobody has to cross.
        let across = |s: &ShipId| (self.ships[*s as usize].pos - middle).dot(right);
        let mut row = ids.clone();
        row.sort_by(|a, b| across(a).total_cmp(&across(b)).then(a.cmp(b)));
        let gap = |s: ShipId| deck(s).beam + 14.0 + deck(s).length * 0.45;
        let offsets: Vec<(ShipId, Vec2)> = match formation {
            Formation::Keep => ids.iter().map(|&s| (s, self.ships[s as usize].pos - middle)).collect(),
            Formation::Ahead => {
                row.sort_by(|a, b| {
                    let along = |s: &ShipId| (self.ships[*s as usize].pos - middle).dot(facing);
                    along(b).total_cmp(&along(a)).then(a.cmp(b))
                });
                let mut y = 0.0;
                let mut out = vec![];
                for &s in &row {
                    y -= deck(s).length * 0.5 + 9.0;
                    out.push((s, Vec2::new(0.0, y)));
                    y -= deck(s).length * 0.5 + 9.0;
                }
                out.iter().map(|&(s, o)| (s, local_to_world(o - Vec2::Y * y * 0.5, facing))).collect()
            }
            _ => {
                if matches!(formation, Formation::CraneWing | Formation::Wedge) {
                    // The biggest in the middle, then outwards, left and right in turn.
                    let mut by_size = row.clone();
                    by_size.sort_by(|a, b| deck(*b).length.total_cmp(&deck(*a).length).then(a.cmp(b)));
                    let mut wings: [Vec<ShipId>; 2] = [vec![], vec![]];
                    for (k, s) in by_size.into_iter().enumerate() {
                        wings[k % 2].push(s);
                    }
                    let [left, right] = &mut wings;
                    left.reverse();
                    left.append(right);
                    row = std::mem::take(left);
                }
                let mut xs = vec![];
                let mut x = 0.0;
                for &s in &row {
                    x += gap(s) * 0.5;
                    xs.push(x);
                    x += gap(s) * 0.5;
                }
                row.iter()
                    .zip(xs)
                    .map(|(&s, at)| {
                        let off = at - x * 0.5;
                        let y = match formation {
                            Formation::CraneWing => off * off / (x * 0.5).max(1.0) * 0.55,
                            Formation::Wedge => -off.abs() * 0.75,
                            _ => 0.0,
                        };
                        (s, local_to_world(Vec2::new(off, y), facing))
                    })
                    .collect()
            }
        };
        offsets.into_iter().map(|(ship, o)| Placement { ship, dest: self.water_near(ship, dest + o), facing }).collect()
    }

    /// A line drawn by the player from its left end to its right; the ships
    /// look ahead of it.
    pub fn place_line(&self, ships: &[ShipId], a: Vec2, b: Vec2) -> Vec<Placement> {
        // Ahead is to the left of the way from the left end to the right one.
        let facing = safe_norm((b - a).perp(), Vec2::Y);
        let mut row = self.place(ships, Formation::Abreast, (a + b) * 0.5, facing);
        let n = row.len();
        let right = right_of(facing);
        let along = |p: &Placement| (p.dest - a).dot(right);
        row.sort_by(|p, q| along(p).total_cmp(&along(q)).then(p.ship.cmp(&q.ship)));
        // As wide as drawn, but never closer together than is safe.
        let width: f32 = row.iter().map(|p| self.deck_of(p.ship).beam + 8.0).sum();
        let (a, b) =
            if a.distance(b) < width { ((a + b) * 0.5 - right * width * 0.5, (a + b) * 0.5 + right * width * 0.5) } else { (a, b) };
        for (k, p) in row.iter_mut().enumerate() {
            p.dest = self.water_near(p.ship, a.lerp(b, (k as f32 + 0.5) / n as f32));
        }
        row
    }

    /// The nearest place to `p` where the ship floats.
    pub fn water_near(&self, ship: ShipId, p: Vec2) -> Vec2 {
        let need = self.deck_of(ship).draught + 0.8;
        let p = self.sea.clamp_inside(p);
        if self.sea.depth_at(p) >= need {
            return p;
        }
        for ring in 1..40 {
            let r = ring as f32 * 12.0;
            for k in 0..16 {
                let a = k as f32 / 16.0 * std::f32::consts::TAU;
                let q = self.sea.clamp_inside(p + Vec2::new(a.cos(), a.sin()) * r);
                if self.sea.depth_at(q) >= need {
                    return q;
                }
            }
        }
        p
    }
}
