//! Strategic layer: choose and revise the battle plan from the army's make-up,
//! the ground and what can be seen of the enemy.
use super::AiCommander;
use crate::config::{ablated, Difficulty};
use crate::plan::Plan;
use crate::view::{Known, SideView};
use sim_core::math::right_of;
use sim_core::*;

impl AiCommander {
    pub(super) fn prefers_defence(&self, b: &Battle, view: Option<&SideView>) -> bool {
        let mine: Vec<&Unit> = b.units.iter().filter(|u| u.side == self.side && u.is_active()).collect();
        let my_power: f32 = mine.iter().map(|u| Self::power(b, u)).sum();
        let missile_power: f32 = mine.iter().filter(|u| b.defs.defs[u.def].class.is_missile()).map(|u| Self::power(b, u)).sum();
        let enemy_power = view.map(|v| v.active().map(|e| e.power).sum::<f32>()).unwrap_or(0.0);
        missile_power > my_power * 0.35 || enemy_power > my_power * 1.25
    }

    /// Highest point within `radius` of `around` (coarse search).
    pub(super) fn find_high_ground(&self, b: &Battle, around: Vec2, radius: f32) -> Option<Vec2> {
        let t = &b.terrain;
        let base = t.height_at(around);
        let mut best = (base + 6.0, None);
        let step = 20.0;
        let n = (radius / step) as i32;
        for iy in -n..=n {
            for ix in -n..=n {
                let p = around + Vec2::new(ix as f32 * step, iy as f32 * step);
                if !t.in_bounds(p) || p.distance(around) > radius || !t.passable(p) {
                    continue;
                }
                if t.kind_at(p) == TerrainKind::Forest {
                    continue;
                }
                let h = t.height_at(p);
                if h > best.0 {
                    best = (h, Some(p));
                }
            }
        }
        best.1
    }

    pub(super) fn general_layer(&mut self, b: &Battle, view: &SideView) {
        let my_power: f32 = b.units.iter().filter(|u| u.side == self.side && u.is_active()).map(|u| Self::power(b, u)).sum();
        let enemy_power: f32 = view.active().map(|e| e.power).sum::<f32>() + 0.0; // (an empty sum is -0.0)
        if !view.enemies.is_empty() && self.first_contact.is_none() {
            self.first_contact = Some(b.tick);
        }
        let held_long = b.tick.saturating_sub(self.plan_since) > 20 * 240;
        let enemy_close = self.line_anchor.and_then(|a| view.nearest_active(a, |_| true).map(|e| e.pos.distance(a))).unwrap_or(f32::MAX);
        let new_plan = match self.plan {
            Plan::HoldHighGround { pos } => {
                // Give up holding if the enemy won't come or we clearly outnumber them.
                if (held_long && enemy_close > 200.0) || (enemy_power > 0.0 && my_power > enemy_power * 1.8) {
                    Plan::AdvanceInLine
                } else {
                    Plan::HoldHighGround { pos }
                }
            }
            Plan::HoldPosition { pos } => self.keep_defending(b, view, pos),
            Plan::MissileDefence { pos } => {
                // Stop waiting once the arrows are spent, the enemy refuses to
                // come, or we have clearly won the exchange.
                let ammo = self.missile_ammo_share(b);
                if ammo < 0.3 || (held_long && enemy_close > 180.0) || (enemy_power > 0.0 && my_power > enemy_power * 1.6) {
                    Plan::AdvanceInLine
                } else {
                    Plan::MissileDefence { pos }
                }
            }
            Plan::RefuseFlank { side } => {
                // Once the fight is on, or their horse is spent, straighten the line.
                if self.engaged || self.enemy_cavalry_wing(b, view).is_none() {
                    Plan::AdvanceInLine
                } else {
                    Plan::RefuseFlank { side }
                }
            }
            Plan::AdvanceInLine => {
                if !self.engaged && self.plan_since == 0 {
                    self.opening_plan(b, view)
                } else if !self.engaged && !self.sighted && !view.enemies.is_empty() {
                    // On first sight of the enemy: stand and shoot if we have
                    // clearly more archers and guns (Normal, Hard); refuse a
                    // wing if their horse outweighs ours (Hard).
                    self.sighted = true;
                    let theirs = Self::missile_share_seen(view);
                    let centre = self.line_anchor.unwrap_or_else(|| self.own_centre(b));
                    if self.cfg.difficulty != Difficulty::Easy
                        && !self.attacks(b)
                        && !ablated("missile_defence")
                        && self.missile_share(b) > 0.35
                        && theirs < self.missile_share(b) - 0.15
                    {
                        Plan::MissileDefence { pos: centre }
                    } else if self.cfg.difficulty == Difficulty::Hard && !ablated("refuse_flank") {
                        match self.enemy_cavalry_wing(b, view) {
                            Some(side) => Plan::RefuseFlank { side },
                            None => Plan::AdvanceInLine,
                        }
                    } else {
                        Plan::AdvanceInLine
                    }
                } else {
                    Plan::AdvanceInLine
                }
            }
        };
        if new_plan != self.plan || self.plan_since == 0 {
            self.plan = new_plan;
            self.plan_since = b.tick.max(1);
            let label = self.plan.label().to_string();
            self.note(format!("[{:.0}s] Plan: {label} (us {:.0} vs them {:.0})", b.time_s(), my_power, enemy_power));
        }
    }

    /// The opening plan, from the army's make-up and the ground.
    fn opening_plan(&self, b: &Battle, view: &SideView) -> Plan {
        let centre = self.line_anchor.unwrap_or_else(|| self.own_centre(b));
        if self.defends(b) {
            return Plan::HoldPosition { pos: self.defensive_position(b) };
        }
        // An attacker who waits for the enemy to come only loses time.
        if !self.attacks(b) && self.prefers_defence(b, Some(view)) {
            if let Some(h) = self.find_high_ground(b, centre, 200.0) {
                return Plan::HoldHighGround { pos: h };
            }
        }
        if self.cfg.difficulty == Difficulty::Hard && !ablated("refuse_flank") {
            if let Some(side) = self.enemy_cavalry_wing(b, view) {
                return Plan::RefuseFlank { side };
            }
        }
        Plan::AdvanceInLine
    }

    /// Share of our power that shoots.
    pub(super) fn missile_share(&self, b: &Battle) -> f32 {
        let mine: Vec<&Unit> = b.units.iter().filter(|u| u.side == self.side && u.is_active()).collect();
        let total: f32 = mine.iter().map(|u| Self::power(b, u)).sum();
        let missile: f32 = mine.iter().filter(|u| b.defs.defs[u.def].class.is_missile()).map(|u| Self::power(b, u)).sum();
        missile / total.max(1.0)
    }

    /// Share of the seen enemy's power that shoots.
    pub(super) fn missile_share_seen(view: &SideView) -> f32 {
        let total: f32 = view.active().map(|e| e.power).sum();
        let missile: f32 = view.active().filter(|e| e.class.is_missile()).map(|e| e.power).sum();
        missile / total.max(1.0)
    }

    /// Ammunition left across our missile units (1 = full).
    pub(super) fn missile_ammo_share(&self, b: &Battle) -> f32 {
        let (mut left, mut full) = (0u32, 0u32);
        for u in b.units.iter().filter(|u| u.side == self.side && u.is_active()) {
            if let Some(m) = b.defs.defs[u.def].missile.as_ref() {
                left += b.unit_ammo(u.id as usize);
                full += m.ammo * u.alive;
            }
        }
        if full == 0 {
            0.0
        } else {
            left as f32 / full as f32
        }
    }

    /// If the enemy's cavalry clearly outweighs ours and sits on one wing,
    /// that wing (-1 left, 1 right of our facing).
    fn enemy_cavalry_wing(&self, b: &Battle, view: &SideView) -> Option<f32> {
        let mine: f32 = b
            .units
            .iter()
            .filter(|u| u.side == self.side && u.is_active() && b.defs.defs[u.def].class.is_cavalry() && !u.is_general)
            .map(|u| Self::power(b, u))
            .sum();
        let theirs: Vec<&Known> = view.active().filter(|e| e.class.is_cavalry() && e.class != UnitClass::General).collect();
        let their_power: f32 = theirs.iter().map(|e| e.power).sum();
        if their_power < mine * 1.5 || their_power <= 0.0 {
            return None;
        }
        let anchor = self.line_anchor.unwrap_or_else(|| self.own_centre(b));
        let right = right_of(self.line_facing);
        let lean: f32 = theirs.iter().map(|e| (e.pos - anchor).dot(right).signum() * e.power).sum::<f32>() / their_power;
        (lean.abs() > 0.5).then_some(lean.signum())
    }

    pub(super) fn enemy_target_point(&self, b: &Battle, view: &SideView) -> Vec2 {
        view.centre().unwrap_or_else(|| {
            let z = b.map().deploy_zone(1 - self.side);
            (z.0 + z.1) * 0.5
        })
    }
}
