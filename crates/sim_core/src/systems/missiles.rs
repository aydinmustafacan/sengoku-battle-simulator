//! Missile fire: targeting, ballistics, projectile flight and hits.
use crate::army::*;
use crate::battle::{Battle, BattleEvent};
use crate::defs::MissileKind;
use crate::math::*;
use crate::systems::melee::armour_factor;
use crate::world::Work;
use crate::{DT, GRAVITY};
use rand::RngExt;

#[derive(Clone, Debug)]
pub struct Projectile {
    pub pos: Vec3,
    pub vel: Vec3,
    pub kind: MissileKind,
    pub damage: f32,
    pub ap: f32,
    pub unit: UnitId,
    pub ttl: f32,
    /// It carries fire, for something that burns.
    pub lit: bool,
}

/// Seconds after which a missile is given up.
pub(super) const FLIGHT: f32 = 10.0;
/// Share of the low missiles that a palisade stops.
const PALISADE_STOPS: f32 = 0.5;

/// Launch velocity to hit `to` from `from` at `speed`; `high` picks the lofted arc.
pub fn launch_velocity(from: Vec3, to: Vec3, speed: f32, high: bool) -> Option<Vec3> {
    let d = to.truncate() - from.truncate();
    let x = d.length();
    if x < 0.5 {
        return None;
    }
    let y = to.z - from.z;
    let v2 = speed * speed;
    let disc = v2 * v2 - GRAVITY * (GRAVITY * x * x + 2.0 * y * v2);
    if disc < 0.0 {
        return None;
    }
    let root = disc.sqrt();
    let tan = if high { (v2 + root) / (GRAVITY * x) } else { (v2 - root) / (GRAVITY * x) };
    let ang = tan.atan();
    let dir = d / x;
    Some((dir * ang.cos() * speed).extend(ang.sin() * speed))
}

pub(super) fn gauss(rng: &mut impl RngExt) -> f32 {
    (rng.random::<f32>() + rng.random::<f32>() + rng.random::<f32>() + rng.random::<f32>() - 2.0) * 1.22
}

impl Battle {
    pub fn unit_ammo(&self, ui: usize) -> u32 {
        self.units[ui].soldiers.iter().map(|&s| &self.soldiers[s as usize]).filter(|s| s.alive()).map(|s| s.ammo).sum()
    }

    fn choose_missile_target(&self, ui: usize) -> Option<UnitId> {
        let u = &self.units[ui];
        let def = &self.defs.defs[u.def];
        let m = def.missile.as_ref()?;
        if let Order::Attack { target, .. } = u.order {
            let t = &self.units[target as usize];
            if t.alive > 0 && self.visible[u.side as usize][target as usize] {
                return Some(target);
            }
        }
        if let Some(t) = u.missile_target {
            let tu = &self.units[t as usize];
            if tu.alive > 0
                && !tu.is_routing()
                && self.visible[u.side as usize][t as usize]
                && tu.centroid.distance(u.centroid) <= m.range * 1.05
            {
                return Some(t);
            }
        }
        if !u.fire_at_will {
            return None;
        }
        let mut best: Option<(f32, UnitId)> = None;
        for t in &self.units {
            if t.side == u.side || t.alive == 0 || !self.visible[u.side as usize][t.id as usize] {
                continue;
            }
            let d = t.centroid.distance(u.centroid);
            if d > m.range {
                continue;
            }
            let mut score = d;
            if t.is_routing() {
                score += 150.0;
            }
            if t.in_melee {
                score += if m.kind == MissileKind::Bullet { 400.0 } else { 120.0 };
            }
            if m.kind == MissileKind::Bullet && self.defs.defs[t.def].class.is_cavalry() {
                score -= 30.0;
            }
            if best.is_none_or(|b| score < b.0) {
                best = Some((score, t.id));
            }
        }
        best.map(|b| b.1)
    }

    /// Fraction of a firing line obstructed by friendly soldiers.
    fn friendly_block(&self, ui: usize, to: Vec2) -> bool {
        let u = &self.units[ui];
        let from = u.centroid;
        let d = from.distance(to);
        let n = (d / 4.0) as usize;
        let mut count = 0;
        let level = self.terrain.castle.is_some().then(|| (self.terrain.height_at(from) + 1.6, self.terrain.height_at(to) + 1.0));
        for k in 2..n.saturating_sub(1) {
            let p = from.lerp(to, k as f32 / n as f32);
            let line = level.map(|(a, b)| a + (b - a) * k as f32 / n as f32);
            self.grid.query(p, 2.0, |j, _| {
                let s = &self.soldiers[j as usize];
                // From a wall one shoots over those below.
                if line.is_some_and(|z| (self.terrain.height_at(s.pos) + 1.0 - z).abs() > 2.0) {
                    return;
                }
                if s.side == u.side && s.unit != u.id && s.alive() && s.pos.distance(p) < 2.0 {
                    count += 1;
                }
            });
            if count > 4 {
                return true;
            }
        }
        false
    }

    pub(crate) fn update_missiles(&mut self) {
        let slow = self.tick.is_multiple_of(crate::SLOW_TICKS);
        for ui in 0..self.units.len() {
            let u = &self.units[ui];
            let def = &self.defs.defs[u.def];
            let Some(m) = def.missile.clone() else { continue };
            if u.alive == 0 || u.is_routing() {
                continue;
            }
            if slow {
                let t = self.choose_missile_target(ui);
                let blocked = t.map(|t| self.friendly_block(ui, self.units[t as usize].centroid)).unwrap_or(false);
                let u = &mut self.units[ui];
                u.missile_target = t;
                u.missile_blocked = blocked;
            }
            let u = &self.units[ui];
            let Some(tid) = u.missile_target else { continue };
            let horse_archer = def.class == crate::defs::UnitClass::MissileCavalry;
            if (u.marching && !horse_archer) || u.in_melee {
                continue;
            }
            let t = &self.units[tid as usize];
            if t.alive == 0 {
                continue;
            }
            if m.kind == MissileKind::Bullet && u.missile_blocked {
                continue;
            }
            let eye = u.centroid.extend(self.terrain.height_at(u.centroid) + 1.6);
            let teye = t.centroid.extend(self.terrain.height_at(t.centroid) + 1.4);
            if m.kind == MissileKind::Bullet && slow && !self.terrain.line_of_sight(eye, teye) {
                self.units[ui].missile_blocked = true;
                continue;
            }
            let high_arc = m.kind == MissileKind::Arrow && (u.missile_blocked || !self.terrain.line_of_sight(eye, teye));
            let height_bonus = ((eye.z - teye.z) / 60.0).clamp(-0.1, 0.25);
            let range = m.range * (1.0 + height_bonus);
            let soldier_ids = u.soldiers.clone();
            let target_ids: Vec<SoldierId> = t.soldiers.iter().copied().filter(|&s| self.soldiers[s as usize].alive()).collect();
            if target_ids.is_empty() {
                continue;
            }
            let steady = self.defs.rules.steady_fire_binds(def.class);
            let accuracy = m.accuracy * self.setup.weather.accuracy_factor();
            let mut fired = false;
            for sid in soldier_ids {
                let s = &self.soldiers[sid as usize];
                if !s.alive() || s.target.is_some() || s.reload > 0.0 || s.ammo == 0 || steady && !s.is_steady() {
                    continue;
                }
                let tsid = target_ids[self.rng.random_range(0..target_ids.len())];
                let ts = &self.soldiers[tsid as usize];
                let dist = ts.pos.distance(s.pos);
                if dist > range {
                    continue;
                }
                let reload = m.reload * self.rng.random_range(0.85..1.25);
                if m.kind == MissileKind::Bullet && self.rng.random::<f32>() < self.setup.weather.misfire_chance() {
                    self.soldiers[sid as usize].reload = reload;
                    continue;
                }
                let from = s.pos.extend(self.terrain.height_at(s.pos) + 1.5);
                let tdef_h = self.defs.defs[self.units[ts.unit as usize].def].body_height();
                let flight = dist / m.speed;
                let lead = ts.vel * flight * 0.8;
                let err = (1.0 - accuracy).max(0.02);
                let fwd = safe_norm(ts.pos - s.pos, Vec2::Y);
                let side_err = right_of(fwd) * gauss(&mut self.rng) * err * dist * 0.06;
                let long_err = fwd * gauss(&mut self.rng) * err * dist * 0.10;
                let aim2 = ts.pos + lead + side_err + long_err;
                let aim = aim2.extend(self.terrain.height_at(aim2) + tdef_h * 0.6);
                let Some(vel) = launch_velocity(from, aim, m.speed, high_arc) else { continue };
                let s = &mut self.soldiers[sid as usize];
                s.ammo -= 1;
                s.reload = reload;
                s.fire_anim = 0.6;
                s.facing = fwd;
                self.projectiles.push(Projectile {
                    pos: from + vel.normalize() * 1.0,
                    vel,
                    kind: m.kind,
                    damage: m.damage,
                    ap: m.ap_damage,
                    unit: ui as UnitId,
                    ttl: FLIGHT,
                    lit: false,
                });
                fired = true;
            }
            if fired {
                let u = &mut self.units[ui];
                u.fired_recently = if m.kind == MissileKind::Bullet { 6.0 } else { 2.0 };
                self.events.push(BattleEvent::Fired { pos: u.centroid, kind: m.kind, unit: ui as UnitId });
            }
        }
        self.step_projectiles();
    }

    fn step_projectiles(&mut self) {
        let mut projectiles = std::mem::take(&mut self.projectiles);
        let mut keep = Vec::with_capacity(projectiles.len());
        let lasting = self.defs.rules.missile_morale;
        for mut p in projectiles.drain(..) {
            let p0 = p.pos;
            p.vel.z -= GRAVITY * DT;
            let p1 = p0 + p.vel * DT;
            p.ttl -= DT;
            let seg = p1 - p0;
            let len = seg.length();
            let n = (len / 0.8).ceil().max(1.0) as usize;
            let mut done = false;
            let mut fenced = self.terrain.in_the_way(p0) == Work::Palisade;
            let mut before = self.terrain.work_at(p0.truncate());
            let from = p0;
            for k in 1..=n {
                let q = p0 + seg * (k as f32 / n as f32);
                let q2 = q.truncate();
                if !self.terrain.in_bounds(q2) {
                    done = true;
                    break;
                }
                let ground = self.terrain.height_at(q2);
                if q.z <= ground {
                    if p.kind == MissileKind::Bullet || self.rng.random::<f32>() < 0.05 {
                        self.events.push(BattleEvent::Impact { pos: q2, kind: p.kind });
                    }
                    if p.lit {
                        self.burning_arrow(q2);
                    }
                    done = true;
                    break;
                }
                if !self.terrain.works.is_empty() {
                    let was_fenced = fenced;
                    let work = self.terrain.in_the_way(q);
                    fenced = work == Work::Palisade;
                    // A company standing right behind a palisade shoots through its gaps.
                    let flown = (FLIGHT - p.ttl) * p.vel.truncate().length();
                    let stopped = match work {
                        Work::House | Work::Keep => true,
                        Work::Gate => self.gate_stops(from.truncate(), q2),
                        Work::Palisade if !was_fenced && flown > 16.0 => self.rng.random::<f32>() < PALISADE_STOPS,
                        _ => {
                            let here = self.terrain.work_at(q2);
                            let over = std::mem::replace(&mut before, here) == Work::Face && matches!(here, Work::Rampart | Work::Tower);
                            over && self.cover_stops(q, ground)
                        }
                    };
                    if stopped {
                        if p.lit {
                            self.burning_arrow(q2);
                        }
                        self.events.push(BattleEvent::Impact { pos: q2, kind: p.kind });
                        done = true;
                        break;
                    }
                }
                if q.z > ground + 3.0 {
                    continue;
                }
                let mut hit: Option<SoldierId> = None;
                let soldiers = &self.soldiers;
                let units = &self.units;
                let defs = &self.defs.defs;
                self.grid.query(q2, 1.0, |j, _| {
                    if hit.is_some() {
                        return;
                    }
                    let s = &soldiers[j as usize];
                    if !s.alive() || s.unit == p.unit {
                        return;
                    }
                    let d = &defs[units[s.unit as usize].def];
                    if s.pos.distance(q2) < d.radius + 0.2 && q.z <= ground + d.body_height() {
                        hit = Some(j);
                    }
                });
                if let Some(j) = hit {
                    let tu = self.soldiers[j as usize].unit as usize;
                    let tdef = &self.defs.defs[self.units[tu].def];
                    let deflect = (tdef.armour / 300.0).min(0.35);
                    if self.rng.random::<f32>() > deflect {
                        let dmg = p.damage * armour_factor(tdef.armour) + p.ap;
                        // Only asked when it matters: the original balance needs no dice.
                        let lethality = self.defs.rules.wounds(p.kind);
                        let wounds = lethality >= 1.0 || self.rng.random::<f32>() < lethality;
                        if wounds {
                            self.soldiers[j as usize].hp -= dmg;
                        }
                        let u = &mut self.units[tu];
                        u.under_fire += 1.0;
                        if p.kind == MissileKind::Bullet {
                            u.shock += 0.35 * lasting;
                        }
                        if self.soldiers[j as usize].hp <= 0.0 {
                            self.units[tu].recent_shot += 1.0;
                            self.kill(j, Some(p.unit));
                        }
                    }
                    done = true;
                    break;
                }
            }
            if !done && p.ttl > 0.0 {
                p.pos = p1;
                keep.push(p);
            }
        }
        self.projectiles = keep;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ballistic_solution_hits_target() {
        let from = Vec3::new(0.0, 0.0, 1.5);
        let to = Vec3::new(100.0, 0.0, 1.0);
        let v = launch_velocity(from, to, 55.0, false).unwrap();
        let mut p = from;
        let mut vel = v;
        let dt = 0.001;
        while p.x < 100.0 {
            vel.z -= GRAVITY * dt;
            p += vel * dt;
        }
        assert!((p.z - 1.0).abs() < 0.3, "{p:?}");
    }
}
