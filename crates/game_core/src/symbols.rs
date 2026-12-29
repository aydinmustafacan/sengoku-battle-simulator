//! Pictograms for the kinds of units and the crests of both clans, drawn from
//! a few lines and discs. Banners and unit cards show the same ones.
use sim_core::{EngineKind, MissileKind, UnitClass, UnitDef, Vec2};

/// The order is that of the cells in [`sheet`]; `banner.wesl` relies on it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Symbol {
    Spear,
    Sword,
    Naginata,
    Bow,
    Gun,
    Lancer,
    HorseArcher,
    General,
    /// Three stars, side 0's crest.
    Stars,
    /// Six coins, side 1's.
    Coins,
    /// A mounted swordsman.
    Rider,
}

impl Symbol {
    pub const ALL: [Symbol; 11] = {
        use Symbol::*;
        [Spear, Sword, Naginata, Bow, Gun, Lancer, HorseArcher, General, Stars, Coins, Rider]
    };

    pub fn of(def: &UnitDef) -> Symbol {
        let gun = def.missile.as_ref().is_some_and(|m| m.kind == MissileKind::Bullet)
            || def.engine.as_ref().is_some_and(|e| e.kind == EngineKind::Cannon);
        match def.class {
            UnitClass::SpearInfantry => Symbol::Spear,
            UnitClass::SwordInfantry => Symbol::Sword,
            UnitClass::PolearmInfantry => Symbol::Naginata,
            UnitClass::MissileInfantry if gun => Symbol::Gun,
            UnitClass::MissileInfantry => Symbol::Bow,
            UnitClass::Cavalry if def.is_mounted_swordsman() => Symbol::Rider,
            UnitClass::Cavalry => Symbol::Lancer,
            UnitClass::MissileCavalry => Symbol::HorseArcher,
            UnitClass::General => Symbol::General,
        }
    }

    pub fn crest(side: u8) -> Symbol {
        if side == 0 {
            Symbol::Stars
        } else {
            Symbol::Coins
        }
    }

    /// Whether ink covers a point of the unit square, y up.
    fn covers(self, p: Vec2) -> bool {
        let v = Vec2::new;
        let line = |a: Vec2, b: Vec2, w: f32| near_line(p, a, b) < w * 0.5;
        let disc = |c: Vec2, r: f32| p.distance(c) < r;
        // A blade: thick in the middle and pointed at both ends.
        let blade = |a: Vec2, b: Vec2, w: f32| {
            let along = ((p - a).dot(b - a) / (b - a).length_squared()).clamp(0.0, 1.0);
            p.distance(a.lerp(b, along)) < w * 0.5 * (4.0 * along * (1.0 - along)).sqrt()
        };
        // An arc of a circle around `c`, between two angles in turns.
        let arc = |c: Vec2, r: f32, from: f32, to: f32, w: f32| {
            let d = p - c;
            let turn = (d.y.atan2(d.x) / std::f32::consts::TAU).rem_euclid(1.0);
            (d.length() - r).abs() < w * 0.5 && turn >= from && turn <= to
        };
        let bow = |c: Vec2, s: f32| {
            arc(c - v(0.30, 0.0) * s, 0.50 * s, 0.0, 0.17, 0.075 * s)
                || arc(c - v(0.30, 0.0) * s, 0.50 * s, 0.83, 1.0, 0.075 * s)
                || line(c + v(-0.06, 0.43) * s, c + v(-0.06, -0.43) * s, 0.03 * s)
                || line(c + v(-0.30, 0.0) * s, c + v(0.36, 0.0) * s, 0.045 * s)
                || inside(p, &[c + v(0.34, 0.09) * s, c + v(0.50, 0.0) * s, c + v(0.34, -0.09) * s])
        };
        match self {
            Symbol::Spear => line(v(0.22, 0.10), v(0.66, 0.70), 0.065) || blade(v(0.60, 0.62), v(0.86, 0.97), 0.17),
            Symbol::Sword => {
                // A shallow curve, guard and hilt.
                let c = v(1.18, -0.30);
                (arc(c, 1.12, 0.29, 0.42, 0.080) && p.y > 0.34)
                    || line(v(0.17, 0.36), v(0.38, 0.27), 0.065)
                    || (arc(c, 1.12, 0.38, 0.48, 0.105) && p.y > 0.02 && p.y < 0.29)
            }
            Symbol::Naginata => {
                line(v(0.24, 0.06), v(0.52, 0.60), 0.065)
                    || inside(p, &[v(0.45, 0.60), v(0.58, 0.54), v(0.72, 0.72), v(0.74, 0.96), v(0.60, 0.86), v(0.50, 0.72)])
            }
            Symbol::Bow => bow(v(0.48, 0.5), 1.0),
            Symbol::Gun => {
                line(v(0.10, 0.58), v(0.95, 0.66), 0.075)
                    || inside(p, &[v(0.42, 0.61), v(0.44, 0.52), v(0.24, 0.46), v(0.12, 0.28), v(0.02, 0.34), v(0.10, 0.62)])
                    || line(v(0.34, 0.50), v(0.38, 0.38), 0.045)
                    || line(v(0.34, 0.64), v(0.28, 0.78), 0.05)
            }
            Symbol::Lancer => horse(p) || line(v(0.86, 0.06), v(0.86, 0.72), 0.05) || blade(v(0.86, 0.66), v(0.86, 0.98), 0.12),
            Symbol::Rider => {
                // A drawn sword beside the horse's neck.
                let c = v(0.10, 0.62);
                horse((p - v(-0.06, 0.0)) / 0.86)
                    || (arc(c, 0.80, 0.0, 0.10, 0.075) || arc(c, 0.80, 0.93, 1.0, 0.075)) && p.y > 0.30
                    || line(v(0.72, 0.27), v(0.95, 0.33), 0.055)
                    || line(v(0.80, 0.26), v(0.73, 0.08), 0.085)
            }
            Symbol::HorseArcher => horse((p - v(-0.06, 0.0)) / 0.86) || bow(v(0.76, 0.60), 0.46),
            Symbol::General => {
                // A war fan.
                let hinge = v(0.5, 0.14);
                let d = p - hinge;
                let turn = d.y.atan2(d.x) / std::f32::consts::TAU;
                let leaf = d.length() > 0.34 && d.length() < 0.78 && turn > 0.07 && turn < 0.43 && !disc(v(0.5, 0.70), 0.13);
                let rib = [0.09, 0.17, 0.25, 0.33, 0.41]
                    .iter()
                    .any(|&t| line(hinge, hinge + Vec2::from_angle(t * std::f32::consts::TAU) * 0.40, 0.035));
                leaf || rib || disc(hinge, 0.055)
            }
            // The same as on the flags, see `crest` in tools/blender/atlas.py.
            Symbol::Stars => {
                (0..3).any(|k| disc(v(0.5, 0.44) + Vec2::from_angle((0.25 + k as f32 / 3.0) * std::f32::consts::TAU) * 0.27, 0.195))
            }
            Symbol::Coins => (0..6).any(|k| {
                let c = v(0.19 + 0.31 * (k % 3) as f32, 0.34 + 0.32 * (k / 3) as f32);
                let d = (p - c).abs();
                disc(c, 0.135) && d.x.max(d.y) > 0.045
            }),
        }
    }

    /// The same with a margin, so that neighbours in the sheet don't touch.
    fn inks(self, p: Vec2) -> bool {
        let q = (p - 0.5) / 0.88 + 0.5;
        q.cmpge(Vec2::ZERO).all() && q.cmple(Vec2::ONE).all() && self.covers(q)
    }

    /// How much ink covers each pixel of an `n` by `n` picture, from the top.
    pub fn draw(self, n: usize) -> Vec<u8> {
        const SUB: usize = 4;
        let at = |i: usize| (i as f32 + 0.5) / (n * SUB) as f32;
        (0..n * n)
            .map(|i| {
                let (x, y) = (i % n * SUB, i / n * SUB);
                let hits = (0..SUB * SUB).filter(|k| self.inks(Vec2::new(at(x + k % SUB), 1.0 - at(y + k / SUB)))).count();
                (hits * 255 / (SUB * SUB)) as u8
            })
            .collect()
    }
}

/// A horse's head and neck, facing left.
fn horse(p: Vec2) -> bool {
    let outline = [
        (0.10, 0.44),
        (0.16, 0.38),
        (0.26, 0.41),
        (0.38, 0.50),
        (0.42, 0.40),
        (0.30, 0.08),
        (0.74, 0.08),
        (0.76, 0.34),
        (0.68, 0.62),
        (0.54, 0.82),
        (0.47, 0.96),
        (0.42, 0.84),
        (0.32, 0.78),
        (0.20, 0.62),
    ]
    .map(|(x, y)| Vec2::new(x, y));
    inside(p, &outline) && p.distance(Vec2::new(0.35, 0.68)) > 0.028
}

fn near_line(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    p.distance(a.lerp(b, ((p - a).dot(b - a) / (b - a).length_squared()).clamp(0.0, 1.0)))
}

fn inside(p: Vec2, polygon: &[Vec2]) -> bool {
    let next = polygon.iter().cycle().skip(1);
    polygon.iter().zip(next).filter(|(a, b)| (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x)).count() % 2
        == 1
}

/// Cells in a row of the sheet.
pub const COLUMNS: usize = 4;
pub const ROWS: usize = 3;

/// All symbols in rows of [`COLUMNS`], `n` pixels each. Returns width, height
/// and ink.
pub fn sheet(n: usize) -> (usize, usize, Vec<u8>) {
    let (w, h) = (n * COLUMNS, n * ROWS);
    let mut out = vec![0; w * h];
    for (k, s) in Symbol::ALL.into_iter().enumerate() {
        let (x, y) = (k % COLUMNS * n, k / COLUMNS * n);
        for (row, line) in s.draw(n).chunks(n).enumerate() {
            let o = (y + row) * w + x;
            out[o..o + n].copy_from_slice(line);
        }
    }
    (w, h, out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn symbols_are_legible_and_differ() {
        let drawn = Symbol::ALL.map(|s| s.draw(32));
        for (s, ink) in Symbol::ALL.iter().zip(&drawn) {
            let share = ink.iter().map(|&v| v as f32 / 255.0).sum::<f32>() / ink.len() as f32;
            assert!((0.05..0.6).contains(&share), "{s:?} covers {share}");
            // Neighbours in the sheet would bleed into ink at the edge.
            let edge = (0..32).flat_map(|i| [ink[i], ink[31 * 32 + i], ink[i * 32], ink[i * 32 + 31]]);
            assert_eq!(edge.max(), Some(0), "{s:?} touches the edge");
        }
        for (i, a) in drawn.iter().enumerate() {
            for (j, b) in drawn.iter().enumerate().skip(i + 1) {
                let different = a.iter().zip(b).filter(|(a, b)| a.abs_diff(**b) > 128).count();
                assert!(different > 60, "{:?} looks like {:?}", Symbol::ALL[i], Symbol::ALL[j]);
            }
        }
    }
}
