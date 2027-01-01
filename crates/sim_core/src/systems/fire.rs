//! What burning castles do to those near them: heat, smoke, sparks on the wind
//! and powder. How pieces catch fire, burn and are put out is in `siege.rs`.
use crate::army::*;
use crate::battle::{Battle, BattleEvent};
use crate::math::*;
use crate::world::air::{TOO_HOT, WOUNDS};
use crate::world::{Building, PieceKind, Rect, Weather};
use crate::{DT, SLOW_TICKS};
use rand::RngExt;

/// Seconds between two looks.
const SLOW: f32 = DT * SLOW_TICKS as f32;
/// Health a man loses in a second for each bit of heat beyond what he can bear.
const SEARS: f32 = 10.0;
/// Looks at the fire between two searches for new ways around it.
const REPLAN: u64 = 6;
/// Seconds for which a ruin stays hot in dry weather.
const COOLS: f32 = 150.0;
/// Cells around a castle over which its smoke is followed.
const DRIFT: isize = 16;

/// Chance in a second that a house in full flames lights the one beside it in a
/// calm, and how much of that is then alight.
const SPARKS: f32 = 0.016;
const BRAND: f32 = 0.03;
/// Metres that sparks fly in a calm, and how much further on a strong breeze.
const SPARKS_FLY: (f32, f32) = (9.0, 16.0);

/// How much of a powder store burns when it blows up.
const BLOWS_UP: f32 = 0.35;
/// Metres within which the explosion kills, throws men down, and is felt.
const BLAST: (f32, f32, f32) = (15.0, 26.0, 90.0);
/// Its damage to what stands beside it.
const BREAKS: f32 = 1300.0;

/// The wind of a battle. It has no part in the luck of the fighting.
pub(crate) fn wind_of(seed: u64, weather: Weather, given: Option<(f32, f32)>, force: f32) -> Vec2 {
    if force <= 0.0 {
        return Vec2::ZERO;
    }
    if let Some(w) = given {
        return Vec2::from(w) * force;
    }
    let mix = |salt: u64| {
        let mut z = seed.wrapping_add(salt.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) >> 40) as f32 / (1u64 << 24) as f32
    };
    let (least, most) = match weather {
        Weather::Clear => (0.15, 0.9),
        Weather::Rain => (0.5, 1.1),
        // Fog lies only where no wind blows.
        Weather::Fog => (0.0, 0.15),
    };
    Vec2::from_angle(mix(1) * std::f32::consts::TAU) * (least + (most - least) * mix(2)) * force
}

impl Battle {
    /// Whether a man may be told by his fear of the fire where to go. He who
    /// sets a building alight stays until it burns.
    pub(crate) fn keeps_at_it(&self, u: &Unit) -> bool {
        let Order::Assault { piece, .. } = u.order else { return false };
        self.terrain.castle.as_ref().is_some_and(|c| {
            let p = &c.pieces[piece as usize];
            p.stands() && p.fire < if p.building() == Some(Building::Powder) { 0.04 } else { 0.4 } && self.defs.defs[u.def].on_foot()
        })
    }

    /// Heat, smoke and light of what burns now, and what they do.
    pub(super) fn update_air(&mut self) {
        let rules = self.defs.rules.clone();
        if !rules.real_fire() && rules.fire_smoke <= 0.0 && rules.fire_light <= 0.0 {
            return;
        }
        let (wind, cell) = (self.wind, self.terrain.cell);
        let (cols, rows) = (self.terrain.cols, self.terrain.rows);
        let Some(castle) = &mut self.terrain.castle else { return };
        let quench = if self.setup.weather == Weather::Rain { 2.0 } else { 1.0 };
        for p in castle.pieces.iter_mut().filter(|p| p.embers > 0.0) {
            p.embers = (p.embers - SLOW * quench / COOLS).max(0.0);
        }
        let mut area = castle.area.grown(DRIFT);
        (area.x1, area.y1) = (area.x1.min(cols), area.y1.min(rows));
        let heights = &self.terrain.heights;
        let height = |x: usize, y: usize| heights[y.min(rows) * (cols + 1) + x.min(cols)];
        let counts = (rules.real_fire(), rules.fire_smoke, rules.fire_light > 0.0);
        // What burns creaks long enough before it falls for men to look up. What
        // is shot to pieces doesn't. Powder that is on fire.
        let perils: Vec<(Rect, f32)> = castle
            .pieces
            .iter()
            .filter_map(|p| match p.kind {
                _ if p.lands_at.is_some() && p.burnt >= 1.0 => Some((p.cells, (1.0 * castle.height_of(p)).min(14.0))),
                PieceKind::Building(Building::Powder) if p.stands() && p.alight() => Some((p.cells, BLAST.1)),
                _ => None,
            })
            .collect();
        let mut air = std::mem::take(&mut castle.air);
        let changed = air.renew(&castle.pieces, &perils, area, cell, height, wind, counts);
        castle.air = air;
        castle.ways_changed |= changed;
        if castle.ways_changed && (self.tick / SLOW_TICKS).is_multiple_of(REPLAN) {
            castle.ways_changed = false;
            castle.version += 1;
        }
        self.scorch(rules.fire_heat);
    }

    /// Heat wounds and frightens, smoke chokes.
    fn scorch(&mut self, much: f32) {
        let clear = self.terrain.castle.as_ref().is_none_or(|c| c.air.is_clear());
        let mut burnt = Vec::new();
        for u in &mut self.units {
            (u.scorched, u.choked) = (0.0, 0.0);
            if clear || u.alive == 0 {
                continue;
            }
            for &id in &u.soldiers {
                let s = &mut self.soldiers[id as usize];
                if !s.alive() {
                    continue;
                }
                let heat = self.terrain.heat_at(s.pos);
                u.scorched += heat;
                u.choked += self.terrain.smoke_at(s.pos);
                if heat > WOUNDS && much > 0.0 {
                    s.hp -= SEARS * much * (heat - WOUNDS) * SLOW;
                    u.shock += 0.03;
                    if s.hp <= 0.0 {
                        burnt.push(id);
                    }
                }
            }
            let n = u.alive.max(1) as f32;
            (u.scorched, u.choked) = (u.scorched / n, (u.choked / n).min(1.0));
        }
        for id in burnt {
            self.kill(id, None);
        }
    }

    /// Burning shingles fly to what stands near, furthest downwind.
    pub(super) fn throw_sparks(&mut self, burning: &[usize]) {
        let (wind, dry) = (self.wind, self.dryness());
        let Some(castle) = &self.terrain.castle else { return };
        let mut lit = Vec::new();
        for (j, q) in castle.pieces.iter().enumerate() {
            let sound = q.kind.burns() && q.fire <= 0.0 && q.burnt < 1.0 && if q.has_parapet() { q.parapet > 0.0 } else { q.stands() };
            if !sound {
                continue;
            }
            let mut rate = 0.0;
            for p in burning.iter().map(|&i| &castle.pieces[i]).filter(|p| p.flames() > 0.3) {
                let carried = wind.dot(safe_norm(q.centre() - p.centre(), Vec2::ZERO));
                let reach = SPARKS_FLY.0 + if carried > 0.0 { SPARKS_FLY.1 * carried } else { 4.0 * carried };
                let near = 1.0 - p.cells.gap(&q.cells) / reach;
                if near > 0.0 {
                    rate += SPARKS * p.flames() * (0.3 + 0.7 * p.fuel().min(1.5)) * near * (1.0 + 1.5 * carried).max(0.2);
                }
            }
            if rate > 0.0 {
                // Of a wall only the parapet can burn, and that under tiles.
                lit.push((j as u16, rate * dry * q.kind.catches() * if q.has_parapet() { 0.25 } else { 1.0 }));
            }
        }
        for (j, rate) in lit {
            if self.rng.random::<f32>() < rate * SLOW {
                if let Some(castle) = &mut self.terrain.castle {
                    castle.pieces[j as usize].fire = BRAND;
                }
            }
        }
    }

    /// Powder that is on fire.
    pub(super) fn blow_up(&mut self) {
        let Some(castle) = &self.terrain.castle else { return };
        let stores = castle.pieces.iter().enumerate();
        let stores = stores.filter(|(_, p)| p.building() == Some(Building::Powder) && p.stands() && p.fire > BLOWS_UP);
        let stores: Vec<(u16, Vec2)> = stores.map(|(i, p)| (i as u16, p.centre())).collect();
        for (store, at) in stores {
            self.events.push(BattleEvent::Explosion { pos: at });
            let level = self.terrain.height_at(at);
            self.raze(store, true);
            for i in 0..self.soldiers.len() {
                let s = &self.soldiers[i];
                let d = s.pos.distance(at);
                if !s.alive() || d > BLAST.1 || (self.terrain.height_at(s.pos) - level).abs() > 8.0 {
                    continue;
                }
                let dies = self.rng.random::<f32>() < 1.05 * (1.0 - d / BLAST.0);
                let s = &mut self.soldiers[i];
                let hard = 1.0 - d / BLAST.1;
                s.stun = s.stun.max(3.0 * hard);
                s.vel = safe_norm(s.pos - at, Vec2::Y) * 14.0 * hard;
                if dies {
                    s.hp = 0.0;
                    self.kill(i as SoldierId, None);
                } else {
                    s.hp *= 1.0 - 0.6 * hard;
                }
            }
            for u in self.units.iter_mut().filter(|u| u.alive > 0) {
                u.shock += 9.0 * (1.0 - u.centroid.distance(at) / BLAST.2).max(0.0);
            }
            let Some(castle) = &self.terrain.castle else { return };
            let near = castle.pieces.iter().enumerate().filter(|(i, p)| *i as u16 != store && p.stands());
            let near: Vec<(u16, f32, bool)> = near
                .map(|(i, p)| (i as u16, 1.0 - p.cells.distance(at) / BLAST.0, p.kind == PieceKind::Keep))
                .filter(|n| n.1 > 0.0)
                .collect();
            for (i, hard, _) in near {
                self.damage_piece(i, BREAKS * hard, level + 99.0);
                self.ignite(i, 0.3 * hard);
            }
        }
    }

    /// Sight of a unit by the light of a fire, as a share of sight by day.
    pub(crate) fn sight_by_firelight(&self, at: Vec2, in_the_dark: f32) -> f32 {
        let much = self.defs.rules.fire_light;
        let Some(castle) = self.terrain.castle.as_ref().filter(|c| much > 0.0 && !c.air.is_clear()) else { return in_the_dark };
        in_the_dark + (1.0 - in_the_dark) * (1.6 * much * castle.air.light_at(at)).clamp(0.0, 1.0)
    }
}

/// Whether fire lets a man go to a place, or stay there.
pub(crate) fn bearable(dread: f32) -> bool {
    dread <= TOO_HOT
}

/// Whether he looks up in time when something is about to fall on him.
pub(crate) fn notices(man: usize) -> bool {
    (man as u32).wrapping_mul(2_654_435_761) >> 30 != 0
}
