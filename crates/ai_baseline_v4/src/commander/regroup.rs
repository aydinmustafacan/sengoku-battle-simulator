//! Hard keeps its army together: whoever has fled and come to again gathers out
//! of reach and goes back with others, and nobody stands in the enemy's arrows
//! who neither shoots nor charges.
use super::AiCommander;
use crate::evaluator::Stance;
use crate::params::ticks;
use crate::view::SideView;
use sim_core::math::safe_norm;
use sim_core::*;

impl AiCommander {
    /// Whether a unit is getting its breath back, and takes no other part.
    pub(super) fn regrouping(&self, id: UnitId) -> bool {
        self.regroup.contains(&id)
    }

    /// The way out of reach of everybody who shoots, if this place isn't.
    pub(super) fn out_of_range(b: &Battle, view: &SideView, at: Vec2, spare: f32) -> Option<Vec2> {
        let mut to = at;
        let mut moved = false;
        for e in view.active().filter(|e| e.visible) {
            let Some(m) = &b.defs.defs[b.units[e.id as usize].def].missile else { continue };
            let away = to - e.pos;
            let reach = m.range + spare + 10.0;
            if away.length() < reach {
                to = e.pos + safe_norm(away, Vec2::Y) * (reach + 5.0);
                moved = true;
            }
        }
        moved.then(|| Self::inside(b, to, 40.0))
    }

    pub(super) fn regroup_layer(&mut self, b: &Battle, view: &SideView, out: &mut Vec<(UnitId, Command)>) {
        if !self.skilled("regroup") {
            return;
        }
        for u in b.units.iter().filter(|u| u.side == self.side && !u.is_general) {
            if u.is_routing() {
                self.regroup.insert(u.id);
            }
        }
        self.regroup.retain(|&id| b.units[id as usize].alive > 0);
        let back: Vec<&Unit> = self.regroup.iter().map(|&id| &b.units[id as usize]).filter(|u| u.is_active()).collect();
        if back.is_empty() {
            return;
        }
        // Go when there are enough of us, rested and in good heart, or when it
        // can't wait.
        let everybody: f32 = b.units.iter().filter(|u| u.side == self.side && !u.is_general).map(|u| u.initial as f32).sum();
        let men: f32 = back.iter().map(|u| u.alive as f32).sum();
        let fit = back.iter().filter(|u| u.fatigue < 0.35 && u.morale_state == MoraleState::Steady).map(|u| u.alive as f32).sum::<f32>();
        let still_fighting = b.units.iter().any(|u| u.side == self.side && !u.is_general && u.is_active() && !self.regrouping(u.id));
        let coming = b.units.iter().any(|u| u.side == self.side && u.is_routing() && u.morale_state != MoraleState::Shattered);
        let last_chance = self.attacks(b) && b.ticks_left().is_some_and(|t| t < ticks(self.p.regroup_last_s));
        let enough = men > everybody * self.p.regroup_share || !coming && !still_fighting;
        if last_chance || enough && fit > men * 0.7 {
            let ids: Vec<UnitId> = back.iter().map(|u| u.id).collect();
            self.note(format!("[{:.0}s] {} units have rallied and go back in", b.time_s(), ids.len()));
            self.regroup.retain(|id| !ids.contains(id));
            return;
        }
        for u in back {
            if u.in_melee {
                continue;
            }
            let near = view.nearest_active(u.centroid, |e| e.visible);
            // Whoever is caught up with had better fight.
            if let Some(e) = near.filter(|e| e.pos.distance(u.centroid) - e.radius - u.radius < 25.0 && !e.class.is_cavalry()) {
                out.push((u.id, Command::Attack { unit: u.id, target: e.id, run: false }));
                continue;
            }
            let safe = Self::out_of_range(b, view, u.centroid, 30.0);
            let dest = match (safe, near) {
                (Some(p), _) => Some(p),
                (None, Some(e)) if e.pos.distance(u.centroid) < 120.0 => {
                    Some(Self::inside(b, u.centroid + safe_norm(u.centroid - e.pos, -self.line_facing) * 60.0, 40.0))
                }
                _ => None,
            };
            match dest {
                Some(dest) => {
                    out.push((u.id, Command::Move { unit: u.id, dest, facing: Some(self.line_facing), files: None, run: u.fatigue < 0.6 }))
                }
                None if !matches!(u.order, Order::Idle) => out.push((u.id, Command::Halt { unit: u.id })),
                None => {}
            }
        }
    }

    /// Units that would only stand in their arrows step back out of range.
    pub(super) fn dodge(&self, b: &Battle, view: &SideView, out: &mut Vec<(UnitId, Command)>) {
        if !self.skilled("dodge") || self.engaged || self.stance_is(Stance::Charge) {
            return;
        }
        let going_in: Vec<UnitId> = out.iter().filter(|o| matches!(o.1, Command::Attack { .. })).map(|o| o.0).collect();
        for u in b.units.iter().filter(|u| u.side == self.side && u.is_active() && !u.in_melee) {
            if going_in.contains(&u.id) || self.claimed(u.id) || self.regrouping(u.id) {
                continue;
            }
            let shoots = b.defs.defs[u.def].missile.is_some() && b.unit_ammo(u.id as usize) > 0;
            if shoots {
                continue;
            }
            let at =
                out.iter().rev().find(|o| o.0 == u.id).and_then(|o| if let Command::Move { dest, .. } = o.1 { Some(dest) } else { None });
            let Some(dest) = Self::out_of_range(b, view, at.unwrap_or(u.centroid), self.p.dodge) else { continue };
            // Not so far that the archers stand alone.
            let anchor = self.line_anchor.unwrap_or(dest);
            if dest.distance(anchor) > 90.0 {
                continue;
            }
            out.retain(|o| o.0 != u.id);
            out.push((u.id, Command::Move { unit: u.id, dest, facing: Some(self.line_facing), files: None, run: false }));
        }
    }
}
