//! Hard's horsemen after the fleeing. A unit that has broken comes back in most
//! cases, unless somebody stays on its heels; and it can't defend itself.
use super::cavalry::CavState;
use super::AiCommander;
use crate::params::ticks;
use crate::plan::Role;
use crate::view::{Known, SideView};
use sim_core::*;

impl AiCommander {
    /// Horsemen who have somebody to ride down get their orders here. Returns
    /// who they are, so that they don't get others.
    pub(super) fn pursuit_layer(&mut self, b: &Battle, view: &SideView, out: &mut Vec<(UnitId, Command)>) -> Vec<UnitId> {
        if !self.skilled("pursuit") {
            return Vec::new();
        }
        let mut busy = Vec::new();
        let mut taken: Vec<UnitId> = Vec::new();
        let horse: Vec<&Unit> = [Role::Cavalry, Role::HorseArcher].into_iter().flat_map(|r| self.own(b, r)).collect();
        for u in horse {
            let bows = b.defs.defs[u.def].missile.is_some() && b.unit_ammo(u.id as usize) > 0;
            if u.in_melee || bows || u.fatigue > self.p.hunt_fatigue {
                continue;
            }
            let after = |e: &Known| matches!(u.order, Order::Attack { target, .. } if target == e.id);
            let worth = |e: &&Known| {
                // The way there, and whatever could shoot or catch us on it.
                let danger = self.influence.danger_along(&[u.centroid, e.pos]) / Self::power(b, u).max(1.0);
                let d = e.pos.distance(u.centroid);
                let mut cost = d + danger * self.p.hunt_wary - (e.alive as f32).min(100.0) * 0.5;
                if after(e) {
                    cost -= 60.0;
                }
                cost + 150.0 * taken.contains(&e.id) as u8 as f32
            };
            // Those beyond the edge of the map are gone anyway.
            let on_field = |e: &&Known| b.terrain.in_bounds(e.pos) && e.alive >= 8;
            let prey = view
                .enemies
                .iter()
                .filter(|e| e.routing && e.visible)
                .filter(on_field)
                .map(|e| (worth(&e), e))
                .filter(|(cost, _)| *cost < self.p.hunt_reach)
                .min_by(|a, c| a.0.total_cmp(&c.0));
            if let Some((_, e)) = prey {
                taken.push(e.id);
                busy.push(u.id);
                self.cav.insert(u.id, CavState::Withdraw { until: b.tick + ticks(3.0) });
                out.push((u.id, Command::Attack { unit: u.id, target: e.id, run: true }));
            }
        }
        busy
    }
}
