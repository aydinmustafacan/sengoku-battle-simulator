//! The main battle line: formation slots, advancing, engaging and resting.
use super::AiCommander;
use crate::config::{ablated, Difficulty};
use crate::plan::{Plan, Role};
use crate::view::SideView;
use sim_core::math::{right_of, safe_norm};
use sim_core::*;

/// How far the line advances before it dresses its ranks again.
const STEP: f32 = 35.0;
/// How far from the enemy the advancing line stops, for the missiles to work.
pub(super) const STAND_OFF: f32 = 140.0;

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
                p -= facing * (along.abs() / (total * 0.5).max(1.0)) * 45.0;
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
        let line = self.own(b, Role::Line);
        if line.is_empty() {
            return;
        }
        let line_centre = line.iter().map(|u| u.centroid).sum::<Vec2>() / line.len() as f32;
        let anchor = *self.line_anchor.get_or_insert(line_centre + self.line_facing * 2.0);
        let settled = line.iter().all(|u| !u.marching && u.cohesion_err < 3.0);
        let target = self.search_target(b, view, anchor, settled).unwrap_or_else(|| self.enemy_target_point(b, view));
        let facing = safe_norm(target - anchor, self.line_facing);
        let nearest_enemy = view.nearest_active(anchor, |e| !e.class.is_cavalry() || e.in_melee).map(|e| e.pos.distance(anchor));
        let any_melee = line.iter().any(|u| u.in_melee);

        // Engagement decision: close in once the enemy is near, or after the
        // missiles have had time to work.
        let have_missiles = !self.own(b, Role::Missile).is_empty();
        let contact_time = self.first_contact.map(|t| b.tick.saturating_sub(t)).unwrap_or(0);
        let enemy_dist = nearest_enemy.unwrap_or(f32::MAX);
        let should_engage = any_melee
            || enemy_dist < 70.0
            || (self.cfg.difficulty == Difficulty::Easy && view.active().any(|e| e.visible))
            || (matches!(self.plan, Plan::AdvanceInLine | Plan::RefuseFlank { .. })
                && enemy_dist < 220.0
                && (!have_missiles || contact_time > 20 * 75));
        if should_engage && !self.engaged {
            self.engaged = true;
            self.note(format!("[{:.0}s] Line engages", b.time_s()));
        }

        if self.engaged {
            let disciplined = self.cfg.difficulty != Difficulty::Easy && !ablated("no_chase");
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
                    let threatened = closest.is_some_and(|(d, _)| d < 45.0);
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
                    // Foot soldiers can't catch horsemen: don't chase cavalry
                    // (or the general) that isn't already fighting.
                    .filter(|e| {
                        !(disciplined
                            && foot
                            && (e.class.is_cavalry() || e.class == UnitClass::General)
                            && !e.in_melee
                            && e.pos.distance(u.centroid) > e.radius + 25.0)
                    })
                    .map(|e| {
                        let d = e.pos.distance(u.centroid);
                        let ahead = safe_norm(e.pos - u.centroid, u.facing).dot(facing);
                        let mut score = d - ahead * 30.0;
                        if e.class.is_cavalry() && !e.in_melee {
                            score += 80.0; // don't chase horses
                        }
                        if self.cfg.difficulty != Difficulty::Easy {
                            score -= matchup(b.defs.defs[u.def].class, e.class)
                                * if self.cfg.difficulty == Difficulty::Hard { 40.0 } else { 15.0 };
                        }
                        if self.cfg.difficulty == Difficulty::Easy {
                            score = d; // just the nearest
                        }
                        (score, e)
                    })
                    .min_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
                match best {
                    Some((_, e)) if e.pos.distance(u.centroid) < 260.0 => {
                        // Charge only the last stretch, and only with breath left.
                        let run = e.pos.distance(u.centroid) < 45.0 && (!disciplined || u.fatigue < 0.5);
                        out.push((u.id, Command::Attack { unit: u.id, target: e.id, run }));
                    }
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
        let receive = self.cfg.difficulty == Difficulty::Hard && !ablated("receive") && self.enemy_closing && enemy_dist < 450.0;
        if receive && !self.receiving {
            self.note(format!("[{:.0}s] Enemy advancing: wait for them", b.time_s()));
        }
        self.receiving = receive;
        let new_anchor = match self.plan {
            Plan::HoldHighGround { pos } | Plan::MissileDefence { pos } => pos,
            Plan::AdvanceInLine | Plan::RefuseFlank { .. } => {
                if self.searching.is_some() {
                    // Nobody in sight to keep a distance from: go right up to it.
                    if settled {
                        anchor + facing * STEP.min((target - anchor).length())
                    } else {
                        anchor
                    }
                } else if settled && enemy_dist > 150.0 && !receive {
                    let step = STEP.min((target - anchor).length() - STAND_OFF).max(0.0);
                    anchor + facing * step
                } else {
                    anchor
                }
            }
        };
        let new_anchor = b.terrain.nearest_passable(new_anchor);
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
