//! Strategic layer: choose and revise the battle plan from the army's make-up,
//! the ground and what can be seen of the enemy.
use super::utility::best;
use super::AiCommander;
use crate::plan::Plan;
use crate::view::{Known, SideView};
use sim_core::math::right_of;
use sim_core::*;

impl AiCommander {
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
        if !view.enemies.is_empty() && self.first_contact.is_none() {
            self.first_contact = Some(b.tick);
        }
        let hill = self.hill_nearby(b);
        let situation = self.situation(b, Some(view));
        self.scores = self.score_plans(b, Some(view), &situation, hill);
        let new_plan = best(&self.scores).unwrap_or(self.plan);
        if situation.waited > 0.0 && new_plan.holds().is_none() {
            self.lost_patience = true;
        }
        if !new_plan.same_kind(&self.plan) || self.plan_since == 0 {
            self.plan_since = b.tick.max(1);
            let label = new_plan.label();
            self.note(format!("[{:.0}s] Plan: {label} (power {:+.2}, missiles {:+.2})", b.time_s(), situation.power, situation.edge));
        }
        self.plan = new_plan;
    }

    /// High ground worth waiting on, for an army without a role. The search is
    /// slow, so it is only repeated once the line has moved on.
    fn hill_nearby(&mut self, b: &Battle) -> Option<Vec2> {
        if let Plan::HoldHighGround { pos } = self.plan {
            return Some(pos);
        }
        if self.attacks(b) || self.defends(b) || self.engaged {
            return None;
        }
        let centre = self.line_anchor.unwrap_or_else(|| self.own_centre(b));
        if self.hill.is_none_or(|(from, _)| from.distance(centre) > 60.0) {
            self.hill = Some((centre, self.find_high_ground(b, centre, 200.0)));
        }
        self.hill.and_then(|(_, hill)| hill)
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
    /// that wing (-1 left, 1 right of our facing) and how far they lean to it.
    pub(super) fn enemy_cavalry_wing(&self, b: &Battle, view: &SideView) -> Option<(f32, f32)> {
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
        (lean.abs() > 0.5).then_some((lean.signum(), lean.abs()))
    }

    pub(super) fn enemy_target_point(&self, b: &Battle, view: &SideView) -> Vec2 {
        view.centre().unwrap_or_else(|| {
            let z = b.map().deploy_zone(1 - self.side);
            (z.0 + z.1) * 0.5
        })
    }
}
