//! Siege engines: guns that break walls, mangonels that throw stones and fire.
use super::missiles::FLIGHT;
use crate::army::*;
use crate::battle::{Battle, BattleEvent};
use crate::defs::{EngineKind, UnitDef};
use crate::math::*;
use crate::world::{PieceKind, Work};
use crate::{DT, GRAVITY};
use rand::RngExt;
use sim_base::ballistics::{gauss, launch_velocity};

/// A ball or a stone in the air.
#[derive(Clone, Debug)]
pub struct Shot {
    pub kind: EngineKind,
    pub pos: Vec3,
    pub vel: Vec3,
    pub unit: UnitId,
    pub ttl: f32,
}

/// Metres between two engines of a unit.
const GAP: f32 = 7.0;
/// A gun's ball goes through this many men at most.
const FILE: u32 = 3;

/// Where the `k`th of a unit's engines stands.
pub fn engine_place(u: &Unit, k: usize) -> Vec2 {
    let n = u.engines.len() as f32;
    u.anchor + local_to_world(Vec2::new((k as f32 - (n - 1.0) * 0.5) * GAP, -2.0), u.facing)
}

/// How many of its engines a unit still has the men for.
pub fn engines_served(u: &Unit, def: &UnitDef) -> usize {
    let crew = def.engine.as_ref().map_or(1, |e| e.crew.max(1));
    (u.alive.div_ceil(crew) as usize).min(u.engines.len())
}

impl Battle {
    /// What a unit's engines are to hit.
    fn engine_target(&mut self, ui: usize) -> Option<Vec3> {
        let u = &self.units[ui];
        let e = self.defs.defs[u.def].engine.as_ref()?;
        let (min, max) = (e.min_range, e.range);
        let in_range = |p: Vec2| (min..=max).contains(&p.distance(u.centroid));
        if let Order::Assault { piece, .. } = u.order {
            let castle = self.terrain.castle.as_ref()?;
            let p = &castle.pieces[piece as usize];
            let c = p.centre();
            let up = match p.kind {
                // Low enough to hit the stones, not what stands on them.
                PieceKind::Wall | PieceKind::Flank | PieceKind::Corner => -0.2 * p.wall,
                PieceKind::Gate => 2.5,
                PieceKind::Keep => 8.0,
                PieceKind::Building(b) => 0.5 * b.make().high,
                _ => 1.5,
            };
            return in_range(c).then(|| c.extend(self.terrain.height_at(c) + up));
        }
        let ordered = if let Order::Attack { target, .. } = u.order { Some(target) } else { None };
        let seen = |t: UnitId| self.visible[u.side as usize][t as usize] && self.units[t as usize].alive > 0;
        let target = ordered.filter(|&t| seen(t) && in_range(self.units[t as usize].centroid)).or_else(|| {
            let foes = self.units.iter().filter(|t| t.side != u.side && u.fire_at_will && seen(t.id) && !t.is_routing() && !t.in_melee);
            let near = foes.map(|t| (t.centroid.distance(u.centroid), t.id)).filter(|&(d, _)| (min..=max * 0.8).contains(&d));
            near.min_by(|a, b| a.0.total_cmp(&b.0)).map(|n| n.1)
        })?;
        let men: Vec<SoldierId> =
            self.units[target as usize].soldiers.iter().copied().filter(|&s| self.soldiers[s as usize].alive()).collect();
        let p = self.soldiers[men[self.rng.random_range(0..men.len())] as usize].pos;
        Some(p.extend(self.terrain.height_at(p) + 0.8))
    }

    pub(crate) fn update_engines(&mut self) {
        for ui in 0..self.units.len() {
            let u = &self.units[ui];
            let def = &self.defs.defs[u.def];
            let Some(e) = def.engine.clone() else { continue };
            if u.alive == 0 || u.is_routing() {
                continue;
            }
            let served = engines_served(u, def);
            let busy = u.marching || u.in_melee || u.cohesion_err > 4.0 && u.cohesion_err < 1e6;
            for k in 0..self.units[ui].engines.len() {
                let g = &mut self.units[ui].engines[k];
                g.fired += DT;
                if k < served && !busy {
                    g.reload = (g.reload - DT).max(0.0);
                }
                if k >= served || busy || g.reload > 0.0 || g.ammo == 0 {
                    continue;
                }
                let Some(at) = self.engine_target(ui) else {
                    // Look again in half a second.
                    self.units[ui].engines[k].reload = 0.5;
                    continue;
                };
                let u = &self.units[ui];
                let place = engine_place(u, k);
                let way = safe_norm(at.truncate() - place, u.facing);
                if way.dot(u.facing) < 0.9 {
                    self.units[ui].facing = rotate_toward(self.units[ui].facing, way, 0.4 * DT);
                    continue;
                }
                let from = place.extend(self.terrain.height_at(place) + if e.kind == EngineKind::Cannon { 1.1 } else { 4.5 });
                let off = e.spread * at.truncate().distance(place) / 100.0;
                let aim = at + (right_of(way) * gauss(&mut self.rng) * off).extend(0.0);
                let far = if e.kind == EngineKind::Cannon { Vec3::Z * 0.5 } else { (way * 1.5).extend(0.0) };
                let aim = aim + far * gauss(&mut self.rng) * off;
                let Some(vel) = launch_velocity(from, aim, e.speed, e.kind == EngineKind::Mangonel) else {
                    self.units[ui].engines[k].reload = 1.0;
                    continue;
                };
                let reload = e.reload * self.rng.random_range(0.85..1.2);
                let g = &mut self.units[ui].engines[k];
                *g = Engine { reload, ammo: g.ammo - 1, fired: 0.0 };
                self.units[ui].fired_recently = 6.0;
                self.shots.push(Shot { kind: e.kind, pos: from + vel.normalize() * 1.5, vel, unit: ui as UnitId, ttl: FLIGHT * 1.5 });
                self.events.push(BattleEvent::EngineFired { pos: place, unit: ui as UnitId });
            }
        }
        self.step_shots();
    }

    fn step_shots(&mut self) {
        let mut shots = std::mem::take(&mut self.shots);
        shots.retain_mut(|s| {
            let start = s.pos;
            s.vel.z -= GRAVITY * DT;
            s.ttl -= DT;
            let way = s.vel * DT;
            let n = (way.length() / 0.8).ceil().max(1.0) as usize;
            let mut through = 0;
            for k in 1..=n {
                let q = start + way * (k as f32 / n as f32);
                let p = q.truncate();
                if !self.terrain.in_bounds(p) {
                    return false;
                }
                let ground = self.terrain.height_at(p);
                let hit = q.z <= ground || matches!(self.terrain.in_the_way(q), Work::House | Work::Gate | Work::Keep) || {
                    let work = self.terrain.work_at(p);
                    let low = |h: f32| q.z < ground + h;
                    work == Work::Rampart && low(1.2) && self.parapet_at(p) > 0.0
                        || work == Work::Tower && low(8.0) && self.parapet_at(p) > 0.0
                        || work == Work::Palisade && low(1.2)
                };
                if hit {
                    self.engine_hit(s, q);
                    return false;
                }
                if s.kind == EngineKind::Cannon && q.z < ground + 1.8 && through < FILE {
                    let mut struck = None;
                    self.grid.query(p, 0.9, |j, at| {
                        let own = self.soldiers[j as usize].unit == s.unit;
                        if struck.is_none() && !own && at.distance(p) < 0.55 && self.soldiers[j as usize].alive() {
                            struck = Some(j);
                        }
                    });
                    if let Some(j) = struck {
                        through += 1;
                        let man = &mut self.soldiers[j as usize];
                        man.hp -= 200.0;
                        man.stun = 1.0;
                        man.vel = s.vel.truncate().normalize_or_zero() * 9.0;
                        let tu = man.unit as usize;
                        self.units[tu].recent_shot += 1.0;
                        self.units[tu].shock += 0.4;
                        self.kill(j, Some(s.unit));
                    }
                }
            }
            s.pos = start + way;
            s.ttl > 0.0
        });
        // Nothing in there shoots, but to be safe.
        shots.append(&mut self.shots);
        self.shots = shots;
    }

    fn engine_hit(&mut self, s: &Shot, at: Vec3) {
        let Some(e) = self.defs.defs[self.units[s.unit as usize].def].engine.clone() else { return };
        let p = at.truncate();
        let piece = self.terrain.piece_at(p);
        self.events.push(BattleEvent::EngineHit { pos: p, piece, kind: s.kind, z: at.z, vel: s.vel });
        if let Some(i) = piece {
            let damage = e.structure * self.rng.random_range(0.8..1.2);
            self.damage_piece(i, damage, at.z);
            self.ignite(i, e.ignites);
        }
        let mut near = Vec::new();
        self.grid.query(p, e.splash + 1.0, |j, q| {
            let d = q.distance(p);
            if d < e.splash && self.soldiers[j as usize].alive() && (self.terrain.height_at(q) - at.z).abs() < 3.0 {
                near.push((j, d, q));
            }
        });
        for (j, d, q) in near {
            let dmg = e.damage * (1.0 - 0.7 * d / e.splash) * self.rng.random_range(0.4..1.4);
            let man = &mut self.soldiers[j as usize];
            man.hp -= dmg;
            man.stun = man.stun.max(0.7);
            man.vel += safe_norm(q - p, Vec2::X) * 4.0;
            let (dead, tu) = (man.hp <= 0.0, man.unit as usize);
            self.units[tu].under_fire += 2.0;
            self.units[tu].shock += 0.25;
            if dead {
                self.units[tu].recent_shot += 1.0;
                self.kill(j, Some(s.unit));
            }
        }
    }
}
