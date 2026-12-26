//! The general's own unit: rally shaky units, stay safe behind the centre.
use super::AiCommander;
use crate::config::Difficulty;
use crate::plan::Role;
use crate::view::SideView;
use rand::RngExt;
use sim_core::math::safe_norm;
use sim_core::*;

impl AiCommander {
    pub(super) fn general_unit_layer(&mut self, b: &Battle, view: &SideView, out: &mut Vec<(UnitId, Command)>) {
        let Some(g) = self.own(b, Role::General).into_iter().next() else { return };
        let anchor = self.line_anchor.unwrap_or_else(|| self.own_centre(b));
        let facing = self.line_facing;
        // Rally wavering or routing units nearby.
        if g.rally_cooldown <= 0.0 && self.cfg.difficulty != Difficulty::Easy {
            let shaky = b
                .units
                .iter()
                .filter(|u| u.side == self.side && u.id != g.id && u.alive > 0)
                .filter(|u| matches!(u.morale_state, MoraleState::Wavering | MoraleState::Routing))
                .filter(|u| u.centroid.distance(g.centroid) < 85.0)
                .count();
            if shaky >= 1 {
                out.push((g.id, Command::Rally { unit: g.id }));
                self.last.remove(&g.id);
            }
        }
        let danger = view.nearest_active(g.centroid, |e| e.visible).map(|e| (e.pos.distance(g.centroid) - e.radius, e));
        if let Some((d, e)) = danger {
            let my_power: f32 = b.units.iter().filter(|u| u.side == self.side && u.is_active()).map(|u| Self::power(b, u)).sum();
            let enemy_power: f32 = view.active().map(|e| e.power).sum();
            if my_power > enemy_power * 2.5 && e.in_melee && self.cfg.difficulty == Difficulty::Hard {
                out.push((g.id, Command::Attack { unit: g.id, target: e.id, run: true }));
                return;
            }
            if d < 45.0 && !g.in_melee {
                let away = safe_norm(g.centroid - e.pos, -facing);
                let dest = Self::inside(b, g.centroid + away * 60.0, 40.0);
                out.push((g.id, Command::Move { unit: g.id, dest, facing: Some(facing), files: None, run: true }));
                return;
            }
        }
        // Stay behind the centre, where the aura covers the most units.
        let jitter = Vec2::new(self.rng.random_range(-3.0..3.0), 0.0);
        // An assault needs him close: it is out there alone.
        let behind = if self.attacks(b) { 25.0 } else { 55.0 };
        let dest = b.terrain.nearest_passable(anchor - facing * behind + jitter);
        if g.centroid.distance(dest) > 15.0 {
            out.push((g.id, Command::Move { unit: g.id, dest, facing: Some(facing), files: None, run: false }));
        }
    }
}
