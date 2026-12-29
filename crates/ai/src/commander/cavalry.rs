//! Cavalry: wait on the wings, ride round to the rear, charge, withdraw and repeat.
//! Horse archers skirmish and turn into light cavalry when out of arrows.
use super::AiCommander;
use crate::config::{ablated, Difficulty};
use crate::params::ticks;
use crate::plan::Role;
use crate::view::{Known, SideView};
use sim_core::math::{right_of, safe_norm};
use sim_core::*;

/// Per-unit cavalry state machine.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum CavState {
    Wait,
    /// Ride to the target's rear, first by way of `via` to stay clear of its
    /// friends. `side` is -1 (left) or 1 (right).
    Flank {
        target: UnitId,
        waypoint: Vec2,
        via: Option<Vec2>,
        side: f32,
    },
    Charge {
        target: UnitId,
        since: u64,
    },
    Withdraw {
        until: u64,
    },
}

/// How much longer horsemen with swords stay in a fight than those with spears.
const SWORDS_STAY: f32 = 3.0;

impl AiCommander {
    pub(super) fn cavalry_layer(&mut self, b: &Battle, view: &SideView, out: &mut Vec<(UnitId, Command)>) {
        let cav = self.own(b, Role::Cavalry);
        let p = self.p.clone();
        let anchor = self.line_anchor.unwrap_or_else(|| self.own_centre(b));
        let facing = self.line_facing;
        let right = right_of(facing);
        let hw = self.line_half_width(b);
        let line_engaged = b.units.iter().any(|u| u.side == self.side && u.in_melee && self.roles.get(&u.id) == Some(&Role::Line));
        for (i, u) in cav.iter().enumerate() {
            let flank_side = if i % 2 == 0 { -1.0 } else { 1.0 };
            let wait_pos = b.terrain.nearest_passable(anchor + right * flank_side * (hw + 40.0 + 30.0 * (i / 2) as f32) - facing * 10.0);
            let state = *self.cav.get(&u.id).unwrap_or(&CavState::Wait);
            let simple = self.cfg.difficulty == Difficulty::Easy;
            let next = match state {
                CavState::Wait => {
                    let ready = line_engaged || self.engaged || simple;
                    if ready && u.fatigue < p.cav_fatigue {
                        match self.pick_cav_target(view, u) {
                            Some(t) => {
                                let te = view.enemies.iter().find(|e| e.id == t).unwrap();
                                // Ride around to the target's rear.
                                let rear = te.pos - te.facing * (te.radius + p.cav_rear);
                                let (flank_side, via) = self.safer_side(b, u, te, flank_side);
                                let wp = b.terrain.nearest_passable(rear + right * flank_side * 30.0);
                                if simple || u.centroid.distance(rear) < 50.0 {
                                    CavState::Charge { target: t, since: b.tick }
                                } else {
                                    CavState::Flank { target: t, waypoint: wp, via, side: flank_side }
                                }
                            }
                            None => CavState::Wait,
                        }
                    } else {
                        CavState::Wait
                    }
                }
                CavState::Flank { target, waypoint, via, side } => {
                    let te = view.enemies.iter().find(|e| e.id == target && !e.routing);
                    match te {
                        None => CavState::Wait,
                        Some(te) => {
                            let rear = te.pos - te.facing * (te.radius + p.cav_rear);
                            if u.centroid.distance(waypoint) < 25.0 || u.centroid.distance(rear) < 40.0 || u.in_melee {
                                CavState::Charge { target, since: b.tick }
                            } else {
                                CavState::Flank {
                                    target,
                                    waypoint: b.terrain.nearest_passable(rear + right * side * 20.0),
                                    via: via.filter(|v| u.centroid.distance(*v) > 40.0),
                                    side,
                                }
                            }
                        }
                    }
                }
                CavState::Charge { target, since } => {
                    let te = view.enemies.iter().find(|e| e.id == target);
                    // Swordsmen are at their best after the charge.
                    let stays = p.cav_fight_s * if b.def_of(u.id).is_mounted_swordsman() { SWORDS_STAY } else { 1.0 };
                    let fighting_long = b.tick.saturating_sub(since) > ticks(stays) && u.in_melee;
                    match te {
                        None => CavState::Wait,
                        Some(te) if te.routing => {
                            // Chase the routers for a short while, then come back.
                            if b.tick.saturating_sub(since) > 20 * 30 {
                                CavState::Withdraw { until: b.tick + 20 * 10 }
                            } else {
                                CavState::Charge { target, since }
                            }
                        }
                        Some(te)
                            if !simple
                                && te.braced
                                && !te.in_melee
                                && te.pos.distance(u.centroid) < 60.0
                                && safe_norm(u.centroid - te.pos, te.facing).dot(te.facing) > 0.3 =>
                        {
                            // Never charge a braced spear wall head-on.
                            CavState::Withdraw { until: b.tick + 20 * 8 }
                        }
                        _ if fighting_long && (u.fatigue > 0.5 || u.morale_state == MoraleState::Wavering) => {
                            CavState::Withdraw { until: b.tick + 20 * 15 }
                        }
                        _ if fighting_long && !simple => CavState::Withdraw { until: b.tick + ticks(p.cav_withdraw_s) }, // cycle charge
                        _ => CavState::Charge { target, since },
                    }
                }
                CavState::Withdraw { until } => {
                    if b.tick >= until && !u.in_melee {
                        CavState::Wait
                    } else {
                        CavState::Withdraw { until }
                    }
                }
            };
            if next != state {
                self.cav.insert(u.id, next);
            }
            match next {
                CavState::Wait => {
                    out.push((u.id, Command::Move { unit: u.id, dest: wait_pos, facing: Some(facing), files: None, run: false }))
                }
                CavState::Flank { waypoint, via, .. } => {
                    let dest = via.unwrap_or(waypoint);
                    out.push((u.id, Command::Move { unit: u.id, dest, facing: None, files: None, run: true }))
                }
                CavState::Charge { target, .. } => out.push((u.id, Command::Attack { unit: u.id, target, run: true })),
                CavState::Withdraw { .. } => {
                    let away = view.nearest_active(u.centroid, |_| true).map(|e| safe_norm(u.centroid - e.pos, -facing)).unwrap_or(-facing);
                    let dest = Self::inside(b, u.centroid + away * 70.0, 40.0);
                    if !matches!(u.order, Order::Move { .. }) || u.centroid.distance(dest) > 60.0 {
                        out.push((u.id, Command::Move { unit: u.id, dest, facing: Some(facing), files: None, run: true }));
                    }
                }
            }
        }
    }

    /// Which side to ride round (-1 left, 1 right): the planned one, unless the
    /// other is clearly safer. Also a place to go by if the straight way is worse.
    fn safer_side(&self, b: &Battle, u: &Unit, target: &Known, planned: f32) -> (f32, Option<Vec2>) {
        if self.cfg.difficulty == Difficulty::Easy || ablated("influence") {
            return (planned, None);
        }
        let right = right_of(self.line_facing);
        let rear = target.pos - target.facing * (target.radius + self.p.cav_rear);
        let via = |side: f32| Self::inside(b, target.pos + right * side * (target.radius + 120.0), 40.0);
        let danger = |side: f32| self.influence.danger_along(&[u.centroid, via(side), rear]);
        let side = if danger(-planned) < danger(planned) * 0.7 { -planned } else { planned };
        let straight = self.influence.danger_along(&[u.centroid, rear]);
        (side, (danger(side) < straight * 0.7).then(|| via(side)))
    }

    fn pick_cav_target(&self, view: &SideView, u: &Unit) -> Option<UnitId> {
        let careful = self.cfg.difficulty != Difficulty::Easy;
        view.active()
            .filter(|e| e.visible)
            .filter(|e| !careful || !(e.can_brace && !e.in_melee))
            .map(|e| {
                let d = e.pos.distance(u.centroid);
                let mut score = d;
                if e.class.is_missile() && !e.class.is_cavalry() {
                    score -= self.p.cav_missile;
                }
                if e.in_melee {
                    score -= self.p.cav_locked;
                }
                // Alone out there, or in the middle of its friends?
                let friends = self.influence.theirs(e.pos) - e.power;
                score += self.p.cav_wary * (friends / (self.influence.ours(e.pos) + e.power).max(1.0)).clamp(0.0, 2.0);
                if e.class == UnitClass::General {
                    score -= 40.0;
                }
                if e.class.is_cavalry() && !e.in_melee {
                    score += 60.0;
                }
                (score, e.id)
            })
            .min_by(|a, b| a.0.partial_cmp(&b.0).unwrap())
            .map(|x| x.1)
    }

    pub(super) fn horse_archer_layer(&mut self, b: &Battle, view: &SideView, out: &mut Vec<(UnitId, Command)>) {
        let anchor = self.line_anchor.unwrap_or_else(|| self.own_centre(b));
        let facing = self.line_facing;
        for (i, u) in self.own(b, Role::HorseArcher).into_iter().enumerate() {
            let ammo = b.unit_ammo(u.id as usize);
            let threat = view.nearest_active(u.centroid, |e| !e.class.is_missile() || e.class.is_cavalry());
            if let Some(t) = threat {
                let d = t.pos.distance(u.centroid) - t.radius;
                if d < 70.0 && !u.in_melee {
                    let away = safe_norm(u.centroid - t.pos, -facing);
                    let dest = Self::inside(b, u.centroid + away * 80.0, 40.0);
                    out.push((u.id, Command::Move { unit: u.id, dest, facing: Some(-away), files: None, run: true }));
                    continue;
                }
            }
            if ammo == 0 {
                // Becomes light cavalry: chase routers or wait on the flank.
                if let Some(r) = view
                    .enemies
                    .iter()
                    .filter(|e| e.routing && e.visible)
                    .min_by(|a, c| a.pos.distance(u.centroid).partial_cmp(&c.pos.distance(u.centroid)).unwrap())
                {
                    out.push((u.id, Command::Attack { unit: u.id, target: r.id, run: true }));
                }
                continue;
            }
            let target = view.nearest_active(u.centroid, |e| e.visible && !e.class.is_cavalry());
            match target {
                Some(t) if self.engaged || t.pos.distance(anchor) < 300.0 => {
                    out.push((u.id, Command::Attack { unit: u.id, target: t.id, run: true }));
                }
                _ => {
                    let side = if i % 2 == 0 { 1.0 } else { -1.0 };
                    let dest = b.terrain.nearest_passable(anchor + right_of(facing) * side * (self.line_half_width(b) + 90.0));
                    out.push((u.id, Command::Move { unit: u.id, dest, facing: Some(facing), files: None, run: false }));
                }
            }
        }
    }
}
