//! Hard's archers and gunners. Most units that break have never been in melee:
//! a full volley or two is enough. So whoever shoots first, with everybody, and
//! at as many different enemies as will break, wins (docs/AI_RESULTS.md).
use super::AiCommander;
use crate::config::{ablated, Difficulty};
use crate::evaluator::Stance;
use crate::odds::{breaks_after, hits_per_s, hits_to_kill, Troop, HORIZON_S};
use crate::params::ticks;
use crate::plan::{Plan, Role};
use crate::view::{Known, SideView};
use sim_core::math::{right_of, safe_norm};
use sim_core::*;
use std::collections::BTreeMap;

impl AiCommander {
    /// Whether this general uses one of Hard's skills.
    pub(super) fn skilled(&self, skill: &str) -> bool {
        self.cfg.difficulty == Difficulty::Hard && !ablated(skill)
    }

    /// An enemy as the forecasts see it: its men, and what lifts or lowers its
    /// spirit, as far as we can see that.
    pub(super) fn troop<'a>(&self, b: &'a Battle, view: &SideView, e: &Known) -> Troop<'a> {
        let general = view.active().any(|g| g.class == UnitClass::General && g.id != e.id && g.pos.distance(e.pos) < 75.0);
        let fleeing = view.enemies.iter().filter(|r| r.routing && r.visible && r.pos.distance(e.pos) < 100.0).count();
        let def_of = |k: &Known| &b.defs.defs[b.units[k.id as usize].def];
        let inspired = inspiration(e.pos, e.radius, view.active().filter(|f| f.id != e.id).map(|f| (f.pos, def_of(f))));
        let def = def_of(e);
        let shaken = if def.fearless { 0.0 } else { (fleeing as f32 * 6.0).min(24.0) };
        let spirit = if general { 12.0 } else { 0.0 } + inspired - shaken;
        Troop { spirit, ..Troop::new(def, e.alive, &b.defs.rules) }
    }

    fn range_of(b: &Battle, u: &Unit) -> f32 {
        b.defs.defs[u.def].missile.as_ref().map_or(0.0, |m| m.range)
    }

    /// Our archers have work to do before anybody charges.
    pub(super) fn shooting_it_out(&self, b: &Battle, view: &SideView) -> bool {
        if !self.skilled("fire") || self.in_a_hurry(b) || self.missile_ammo_share(b) < self.p.fire_until {
            return false;
        }
        let archers = self.own(b, Role::Missile);
        let us: f32 = archers.iter().map(|u| Self::power(b, u)).sum();
        let all: f32 = b.units.iter().filter(|u| u.side == self.side && u.is_active()).map(|u| Self::power(b, u)).sum();
        let them: f32 = view.active().map(|e| e.power).sum();
        us > all * 0.08 && them > all * self.p.fire_beaten
    }

    pub(super) fn fire_layer(&mut self, b: &Battle, view: &SideView, out: &mut Vec<(UnitId, Command)>) {
        let mut archers = self.own(b, Role::Missile);
        if archers.is_empty() {
            return;
        }
        let anchor = self.line_anchor.unwrap_or_else(|| self.own_centre(b));
        let facing = self.line_facing;
        let right = right_of(facing);
        let along = |p: Vec2| (p - anchor).dot(facing);
        // Go up to them? An attacker does once its line is behind it; a
        // defender lets them come, and shoots first at whoever walks up, unless
        // they stop.
        let near = view.nearest_active(anchor, |e| !e.class.is_cavalry()).map_or(f32::MAX, |e| e.pos.distance(anchor));
        let came_closer = match self.closest {
            Some((since, d)) if near > d - 5.0 && near < d + 40.0 => since,
            _ => {
                self.closest = Some((b.tick, near));
                b.tick
            }
        };
        let holding = self.plan.holds().is_some();
        let alone = self.own(b, Role::Line).is_empty();
        let go = if self.stance.is_some() {
            !self.stance_is(Stance::Back)
        } else if holding {
            near < self.p.sally && b.tick > came_closer + ticks(self.p.sally_after_s)
        } else {
            alone || near < self.p.assemble + 60.0
        };
        // Side by side, from left to right, so that nobody arrives alone.
        archers.sort_by(|a, c| (a.centroid - anchor).dot(right).total_cmp(&(c.centroid - anchor).dot(right)));
        let rearmost = archers.iter().filter(|u| !u.in_melee).map(|u| along(u.centroid)).fold(f32::MAX, f32::min);
        let hw = self.line_half_width(b).max(archers.len() as f32 * 22.0);
        let n = archers.len();
        // Hits per second already meant for each enemy, and by whom.
        let mut load: BTreeMap<UnitId, f32> = BTreeMap::new();
        for (i, u) in archers.iter().enumerate() {
            if u.in_melee {
                continue;
            }
            let def = &b.defs.defs[u.def];
            let range = Self::range_of(b, u);
            let bullets = def.missile.as_ref().is_some_and(|m| m.kind == MissileKind::Bullet);
            let slot_x = if n == 1 { 0.0 } else { -hw * 0.9 + 1.8 * hw * i as f32 / (n - 1) as f32 };
            let in_range = |e: &&Known| e.visible && e.pos.distance(u.centroid) < range * 0.98;
            // Whom to shoot at: who breaks soonest for the arrows it takes,
            // first of all those who shoot back or are nearly upon us.
            let mut best: Option<(f32, UnitId, f32)> = None;
            for e in view.active().filter(in_range) {
                let t = self.troop(b, view, e);
                let d = e.pos.distance(u.centroid);
                let hits = hits_per_s(def, u.alive as f32, d, &t);
                let k = hits_to_kill(def, t.def);
                let reload = def.missile.as_ref().map_or(1.0, |m| m.reload);
                let before = load.get(&e.id).copied().unwrap_or(0.0);
                let soon = |h: f32| 1.0 / (breaks_after(&t, h, k, h * reload * 0.5) + 2.0);
                let gain = soon(before + hits) - if before > 0.0 { soon(before) } else { 1.0 / (HORIZON_S + 2.0) };
                let mut worth = e.power;
                if e.class.is_missile() {
                    worth *= self.p.fire_at_archers;
                } else if d - e.radius < 90.0 {
                    worth *= self.p.fire_at_charge;
                }
                if e.in_melee {
                    worth *= if bullets { 0.02 } else { 0.15 }; // half of it would hit our own men
                }
                if u.missile_target == Some(e.id) {
                    worth *= 1.3; // turning to another target costs time
                }
                let score = gain * worth;
                if best.is_none_or(|(s, ..)| score > s) {
                    best = Some((score, e.id, hits));
                }
            }
            // Those we can't stop before they are here: behind the line with us.
            let threat = view
                .active()
                .filter(|e| e.visible && !e.in_melee && !e.class.is_missile() && !e.class.is_cavalry())
                .map(|e| (e.pos.distance(u.centroid) - e.radius - u.radius, e))
                .min_by(|a, c| a.0.total_cmp(&c.0));
            if let Some((d, e)) = threat.filter(|(d, _)| (5.0..self.p.fire_give_way).contains(d)) {
                let t = self.troop(b, view, e);
                let hits = archers
                    .iter()
                    .filter(|a| a.missile_target == Some(e.id) || a.id == u.id)
                    .map(|a| hits_per_s(&b.defs.defs[a.def], a.alive as f32, a.centroid.distance(e.pos), &t))
                    .sum::<f32>();
                let sheltered = along(u.centroid) < -20.0;
                if !sheltered && breaks_after(&t, hits, hits_to_kill(def, t.def), 0.0) > d / 3.0 + 2.0 {
                    let behind = Self::inside(b, anchor + right * slot_x - facing * 35.0, 40.0);
                    out.push((u.id, Command::Move { unit: u.id, dest: behind, facing: Some(facing), files: None, run: true }));
                    continue;
                }
            }
            if !u.fire_at_will {
                out.push((u.id, Command::FireAtWill { unit: u.id, on: true }));
            }
            if let Some((_, target, hits)) = best {
                // Men in front of the guns: step forward between them.
                if bullets && u.missile_blocked && !holding {
                    let dest = b.terrain.nearest_passable(u.centroid + facing * 25.0);
                    out.push((u.id, Command::Move { unit: u.id, dest, facing: Some(facing), files: None, run: false }));
                    continue;
                }
                *load.entry(target).or_default() += hits;
                // Close enough already: shoot from here instead of walking up.
                let e = view.enemies.iter().find(|e| e.id == target);
                let far = e.is_some_and(|e| e.pos.distance(u.centroid) > range * 0.9);
                if far && self.skilled("stand") {
                    if u.marching || matches!(u.order, Order::Attack { .. }) {
                        out.push((u.id, Command::Halt { unit: u.id }));
                    }
                    continue;
                }
                out.push((u.id, Command::Attack { unit: u.id, target, run: false }));
                continue;
            }
            // Nobody in range: up to them together, or wait before the line.
            let next = view.nearest_active(u.centroid, |e| !e.class.is_cavalry());
            let dest = match next {
                Some(e) if go => {
                    let to = e.pos - u.centroid;
                    let step = (to.length() - range * 0.86).max(0.0);
                    let ahead = along(u.centroid) - rearmost;
                    if ahead > 25.0 && !holding {
                        u.centroid // the others will catch up in a moment
                    } else {
                        u.centroid + safe_norm(to, facing) * step.min(40.0)
                    }
                }
                _ => {
                    let front = if matches!(self.plan, Plan::MissileDefence { .. }) && !bullets { -20.0 } else { self.p.fire_front };
                    anchor + right * slot_x + facing * front
                }
            };
            let dest = b.terrain.nearest_passable(dest);
            if dest.distance(u.centroid) < 4.0 {
                if u.marching {
                    out.push((u.id, Command::Halt { unit: u.id }));
                }
            } else {
                out.push((u.id, Command::Move { unit: u.id, dest, facing: Some(facing), files: None, run: false }));
            }
        }
    }
}
