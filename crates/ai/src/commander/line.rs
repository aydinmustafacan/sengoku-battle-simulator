//! The main battle line: formation slots, advancing, engaging and resting.
use super::AiCommander;
use crate::config::{ablated, Difficulty};
use crate::evaluator::Stance;
use crate::params::ticks;
use crate::plan::{Plan, Role};
use crate::view::{Known, SideView};
use sim_core::math::{right_of, safe_norm};
use sim_core::*;
use std::collections::BTreeMap;

/// How favourable it is for `ours` to fight `theirs` in melee (-1..1).
fn matchup(ours: UnitClass, theirs: UnitClass) -> f32 {
    use UnitClass::*;
    match (ours, theirs) {
        (SpearInfantry, Cavalry | General | MissileCavalry) => 1.0,
        (SwordInfantry, SpearInfantry) => 0.8,
        (SwordInfantry | PolearmInfantry | SpearInfantry, MissileInfantry) => 0.9,
        (SwordInfantry, Cavalry | General) => -0.8,
        (PolearmInfantry, Cavalry | General) => 0.6,
        (PolearmInfantry, SwordInfantry) => 0.3,
        (SpearInfantry, SwordInfantry) => -0.5,
        _ => 0.0,
    }
}

impl AiCommander {
    /// Slot positions along the main line for line units.
    pub(super) fn formation_orders(&self, b: &Battle, anchor: Vec2, facing: Vec2) -> Vec<(UnitId, Command)> {
        let mut line = self.own(b, Role::Line);
        // Spears on the outside protect the flanks against cavalry; swords centre.
        line.sort_by_key(|u| {
            let c = b.defs.defs[u.def].class;
            match c {
                UnitClass::SpearInfantry => 0,
                UnitClass::PolearmInfantry => 1,
                _ => 2,
            }
        });
        let mut ordered: Vec<&Unit> = Vec::new();
        for (i, u) in line.into_iter().enumerate() {
            if i % 2 == 0 {
                ordered.push(u);
            } else {
                ordered.insert(0, u);
            }
        }
        // Put strongest in the middle: reorder so non-spears sit centrally.
        let gap = 4.0;
        let widths: Vec<f32> = ordered.iter().map(|u| u.files as f32 * b.defs.defs[u.def].spacing_x).collect();
        let total: f32 = widths.iter().sum::<f32>() + gap * ordered.len().saturating_sub(1) as f32;
        let right = right_of(facing);
        let mut x = -total * 0.5;
        let mut out = Vec::new();
        let refused = match self.plan {
            Plan::RefuseFlank { side } => side,
            _ => 0.0,
        };
        for (u, w) in ordered.iter().zip(widths) {
            let along = x + w * 0.5;
            let mut p = anchor + right * along;
            // Echelon: the refused wing stands progressively further back.
            if refused != 0.0 && along * refused > 0.0 {
                p -= facing * (along.abs() / (total * 0.5).max(1.0)) * self.p.echelon;
            }
            let dest = self.clear_ground(b, p, facing);
            out.push((u.id, Command::Move { unit: u.id, dest, facing: Some(facing), files: None, run: false }));
            x += w + gap;
        }
        out
    }

    /// Formations fight badly in woods: move a slot that falls in forest to
    /// the nearest open ground just behind or beside it (Normal and Hard).
    pub(super) fn clear_ground(&self, b: &Battle, p: Vec2, facing: Vec2) -> Vec2 {
        let t = &b.terrain;
        let p = t.nearest_passable(p);
        if self.cfg.difficulty == Difficulty::Easy || ablated("forest") || t.kind_at(p) != TerrainKind::Forest {
            return p;
        }
        let right = right_of(facing);
        for r in [10.0, 20.0, 30.0, 45.0] {
            for dir in [-facing, right, -right, -facing + right, -facing - right, facing] {
                let q = p + dir.normalize() * r;
                if t.in_bounds(q) && t.passable(q) && t.kind_at(q) != TerrainKind::Forest {
                    return q;
                }
            }
        }
        p
    }

    pub(super) fn line_layer(&mut self, b: &Battle, view: &SideView, out: &mut Vec<(UnitId, Command)>) {
        self.update_roles(b);
        let p = self.p.clone();
        let line = self.own(b, Role::Line);
        if line.is_empty() {
            return;
        }
        let line_centre = if self.attacks(b) {
            // Where most of them are, whoever has been left behind.
            let middle = |mut v: Vec<f32>| {
                v.sort_by(f32::total_cmp);
                (v[(v.len() - 1) / 2] + v[v.len() / 2]) * 0.5
            };
            Vec2::new(middle(line.iter().map(|u| u.centroid.x).collect()), middle(line.iter().map(|u| u.centroid.y).collect()))
        } else {
            line.iter().map(|u| u.centroid).sum::<Vec2>() / line.len() as f32
        };
        let anchor = *self.line_anchor.get_or_insert(line_centre + self.line_facing * 2.0);
        let settled = line.iter().all(|u| !u.marching && u.cohesion_err < 3.0) || self.waited_enough(b);
        let target = self.search_target(b, view, anchor, settled).unwrap_or_else(|| self.enemy_target_point(b, view));
        let facing = safe_norm(target - anchor, self.line_facing);
        let nearest_enemy = view.nearest_active(anchor, |e| !e.class.is_cavalry() || e.in_melee).map(|e| e.pos.distance(anchor));
        let any_melee = line.iter().any(|u| u.in_melee);

        self.fought |= any_melee;
        let holding = matches!(self.plan, Plan::HoldPosition { .. });

        // Engagement decision: close in once the enemy is near, or after the
        // missiles have had time to work.
        let have_missiles = !self.own(b, Role::Missile).is_empty();
        let contact_time = self.first_contact.map(|t| b.tick.saturating_sub(t)).unwrap_or(0);
        let enemy_dist = nearest_enemy.unwrap_or(f32::MAX);
        let attacking = self.attacks(b);
        let charge = self.stance_is(Stance::Charge);
        let defended = if charge { p.sortie_reach } else { p.defended };
        let should_engage = any_melee
            || attacking && !self.engaged && self.assault_now(b, view, line_centre)
            || enemy_dist < p.engage_near
            || charge
            || (self.cfg.difficulty == Difficulty::Easy && !holding && view.active().any(|e| e.visible))
            || (!attacking
                && matches!(self.plan, Plan::AdvanceInLine | Plan::RefuseFlank { .. })
                && enemy_dist < p.engage_far
                && (!have_missiles || contact_time > ticks(p.contact_s)));
        let stay = !any_melee && enemy_dist > p.engage_near && (self.stance_is(Stance::Shoot) || self.stance_is(Stance::Back));
        if stay {
            self.engaged = false;
        } else if should_engage && !self.engaged {
            self.engaged = true;
            self.note(format!("[{:.0}s] Line engages", b.time_s()));
        }

        // The attack is beaten off: a defender goes back to its position.
        if self.engaged && holding && !any_melee && enemy_dist > defended {
            self.engaged = false;
            self.note(format!("[{:.0}s] Nobody near: back to our position", b.time_s()));
        }

        if self.engaged && attacking && !any_melee && self.assault_over(b, view, line_centre) {
            self.engaged = false;
            self.line_anchor = Some(line_centre);
            self.note(format!("[{:.0}s] Gather for another assault", b.time_s()));
            return;
        }

        if self.engaged {
            if attacking {
                // The reserve, the missiles and the general go with the line.
                self.line_anchor = Some(line_centre);
                self.line_facing = facing;
                if !any_melee && self.walking_up(view, line_centre) {
                    // In one dressed line, and walking: whoever runs all the
                    // way arrives tired and alone.
                    let ahead = b.terrain.nearest_passable(line_centre + facing * 30.0);
                    out.extend(self.formation_orders(b, ahead, facing));
                    return;
                }
            }
            // How many of our units go for each enemy.
            let mut taken: BTreeMap<UnitId, u32> = BTreeMap::new();
            let right = right_of(facing);
            // Through their arrows at a run.
            let shot_at = self.skilled("assault") && view.active().any(|e| e.visible && e.class.is_missile());
            let run_from = if shot_at { p.dash } else { p.run_from };
            let disciplined = self.cfg.difficulty != Difficulty::Easy && !ablated("no_chase");
            // Foot soldiers can't catch horsemen: don't chase cavalry (or the
            // general) that isn't already fighting.
            let sensible = |u: &Unit, e: &Known| {
                !(disciplined
                    && !b.defs.defs[u.def].class.is_cavalry()
                    && (e.class.is_cavalry() || e.class == UnitClass::General)
                    && !e.in_melee
                    && e.pos.distance(u.centroid) > e.radius + 25.0)
            };
            let in_bounds = |e: &Known| !holding || e.pos.distance(anchor) < defended;
            let shared = self.skilled("targets").then(|| self.share_out(b, view, &line, |u, e| in_bounds(e) && sensible(u, e)));
            for u in &line {
                if u.in_melee {
                    continue;
                }
                let my_class = b.defs.defs[u.def].class;
                let foot = !my_class.is_cavalry();
                let closest =
                    view.nearest_active(u.centroid, |e| e.visible).map(|e| (e.pos.distance(u.centroid) - e.radius - u.radius, e.class));
                // Exhausted infantry that chases routers into arrow fire loses
                // battles it had won: rest instead, unless the enemy is upon us.
                if let Some(rest_at) = self.rest_threshold() {
                    // In an assault, stopping under their arrows is worse.
                    let threatened = closest.is_some_and(|(d, _)| d < if attacking { 200.0 } else { 45.0 });
                    if u.fatigue > rest_at && !threatened {
                        let shot_at = u.under_fire > 2.0;
                        if shot_at && u.fatigue > 0.85 {
                            // Too tired to charge the shooters: step back out of range.
                            let back = Self::inside(b, u.centroid - facing * 45.0, 40.0);
                            out.push((u.id, Command::Move { unit: u.id, dest: back, facing: Some(facing), files: None, run: false }));
                        } else if !shot_at && !matches!(u.order, Order::Idle) {
                            out.push((u.id, Command::Halt { unit: u.id }));
                        }
                        if !shot_at {
                            continue;
                        }
                    }
                }
                // Attack the enemy unit nearest this unit, preferring what's in front.
                let best = view
                    .active()
                    .filter(|e| e.visible)
                    .filter(|e| in_bounds(e) && sensible(u, e))
                    .filter(|e| shared.as_ref().is_none_or(|s| s.get(&u.id) == Some(&e.id)))
                    .map(|e| {
                        let d = e.pos.distance(u.centroid);
                        let ahead = safe_norm(e.pos - u.centroid, u.facing).dot(facing);
                        let mut score = d - ahead * 30.0;
                        if e.class.is_cavalry() && !e.in_melee {
                            score += 80.0; // don't chase horses
                        }
                        if self.cfg.difficulty != Difficulty::Easy {
                            score -= matchup(b.defs.defs[u.def].class, e.class)
                                * if self.cfg.difficulty == Difficulty::Hard { p.matchup } else { 15.0 };
                        }
                        if attacking {
                            // Everyone their own opponent, the one straight ahead.
                            score += (e.pos - u.centroid).dot(right).abs();
                            score += taken.get(&e.id).copied().unwrap_or(0) as f32 * p.crowding;
                        }
                        if self.cfg.difficulty == Difficulty::Easy {
                            score = d; // just the nearest
                        }
                        (score, e)
                    })
                    .min_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
                match best {
                    Some((_, e)) if e.pos.distance(u.centroid) < p.reach => {
                        *taken.entry(e.id).or_default() += 1;
                        // Charge only the last stretch, and only with breath left.
                        let run = e.pos.distance(u.centroid) < run_from && (!disciplined || u.fatigue < p.run_fatigue);
                        out.push((u.id, Command::Attack { unit: u.id, target: e.id, run }));
                    }
                    // A defender's unit with nobody to fight stands by.
                    _ if holding => {}
                    _ => {
                        // Nothing in reach: press on toward the enemy's foot
                        // soldiers (marching after horsemen only exhausts us).
                        let foot_targets = view.active().any(|e| !e.class.is_cavalry() && e.class != UnitClass::General);
                        if disciplined && foot && !foot_targets {
                            if !matches!(u.order, Order::Idle) && !u.marching {
                                out.push((u.id, Command::Halt { unit: u.id }));
                            }
                            continue;
                        }
                        if !u.marching {
                            let dir = safe_norm(target - u.centroid, facing);
                            let dest = b.terrain.nearest_passable(u.centroid + dir * 60.0);
                            out.push((u.id, Command::Move { unit: u.id, dest, facing: Some(dir), files: None, run: false }));
                        }
                    }
                }
            }
            return;
        }

        // Timing (Hard): if the enemy is marching at us, let them come. They
        // arrive tired and strung out; we meet them fresh with a counter-charge.
        // Compare with the distance 5 s ago: walking infantry closes ~7 m.
        if enemy_dist < f32::MAX {
            match self.last_enemy_dist {
                Some((t, d)) if b.tick >= t + 100 => {
                    self.enemy_closing = d - enemy_dist > 3.0;
                    self.last_enemy_dist = Some((b.tick, enemy_dist));
                }
                None => self.last_enemy_dist = Some((b.tick, enemy_dist)),
                _ => {}
            }
        }
        let receive =
            !attacking && self.cfg.difficulty == Difficulty::Hard && !ablated("receive") && self.enemy_closing && enemy_dist < p.receive;
        if receive && !self.receiving {
            self.note(format!("[{:.0}s] Enemy advancing: wait for them", b.time_s()));
        }
        self.receiving = receive;
        let new_anchor = match self.plan {
            Plan::HoldHighGround { pos } | Plan::HoldPosition { pos } | Plan::MissileDefence { pos } => pos,
            Plan::AdvanceInLine | Plan::RefuseFlank { .. } => {
                if self.searching.is_some() {
                    // Nobody in sight to keep a distance from: go right up to it.
                    if settled {
                        let step = if attacking { p.march } else { p.step };
                        anchor + facing * step.min((target - anchor).length())
                    } else {
                        anchor
                    }
                } else if attacking && enemy_dist < f32::MAX {
                    if settled {
                        self.next_step(b, anchor, facing, p.step.min(enemy_dist - p.assemble).max(0.0))
                    } else {
                        anchor
                    }
                } else if settled && enemy_dist > 150.0 && !receive {
                    let step = p.step.min((target - anchor).length() - p.stand_off).max(0.0);
                    if attacking {
                        // Where there are horsemen there are foot soldiers, even
                        // if fog hides them: don't stop at a distance from those.
                        let only_horse = !self.fought && view.active().any(|e| e.visible);
                        let stand_off = if only_horse { 0.0 } else { p.stand_off };
                        let step = p.march.min((target - anchor).length() - stand_off).max(0.0);
                        self.next_step(b, anchor, facing, step)
                    } else {
                        anchor + facing * step
                    }
                } else {
                    anchor
                }
            }
        };
        let new_anchor = b.terrain.nearest_passable(new_anchor);
        if new_anchor.distance(anchor) > 1.0 {
            self.form_up_by(b, new_anchor.distance(anchor));
        }
        self.line_anchor = Some(new_anchor);
        self.line_facing = facing;
        out.extend(self.formation_orders(b, new_anchor, facing));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [UnitClass; 7] = [
        UnitClass::SpearInfantry,
        UnitClass::SwordInfantry,
        UnitClass::PolearmInfantry,
        UnitClass::MissileInfantry,
        UnitClass::Cavalry,
        UnitClass::MissileCavalry,
        UnitClass::General,
    ];

    #[test]
    fn matchups_follow_the_unit_triangle() {
        use UnitClass::*;
        assert!(matchup(SpearInfantry, Cavalry) > 0.0, "spears beat horse");
        assert!(matchup(SwordInfantry, Cavalry) < 0.0, "swords fear horse");
        assert!(matchup(SwordInfantry, SpearInfantry) > 0.0, "swords beat spears");
        assert!(matchup(SpearInfantry, SwordInfantry) < 0.0);
        assert!(matchup(SpearInfantry, MissileInfantry) > 0.0, "any melee foot beats archers");
    }

    #[test]
    fn matchups_are_bounded() {
        for a in ALL {
            for b in ALL {
                let m = matchup(a, b);
                assert!((-1.0..=1.0).contains(&m), "{a:?} vs {b:?} = {m}");
            }
        }
    }
}
