//! Hard's charges: when to go in, and when a defender should come out. A
//! charge is a race: will enough of us get through their arrows, and win once
//! we are there? Many who go together share the arrows between them.
use super::AiCommander;
use crate::odds::{breaks_after, hits_per_s, hits_to_kill, Troop};
use crate::params::ticks;
use crate::plan::Role;
use crate::view::{Known, SideView};
use sim_core::*;

/// What a unit is worth hand to hand.
fn hand_to_hand(def: &UnitDef) -> f32 {
    let melee = def.melee_attack + def.melee_defence + def.armour * 0.4 + def.charge_bonus * 0.3;
    melee * (def.hp / 40.0) * if def.class.is_cavalry() { 1.6 } else { 1.0 }
}

impl AiCommander {
    /// How a charge by these units would go against everybody near: ln of the
    /// strength that arrives against the strength that awaits it. `None` if
    /// there is nobody to charge.
    pub(super) fn charge_odds(&self, b: &Battle, view: &SideView, units: &[&Unit], within: f32) -> Option<f32> {
        if units.is_empty() {
            return None;
        }
        let gap = |e: &Known| units.iter().map(|u| u.centroid.distance(e.pos)).fold(f32::MAX, f32::min);
        let foes: Vec<(&Known, f32, Troop)> =
            view.active().map(|e| (e, gap(e), self.troop(b, view, e))).filter(|(_, d, _)| *d < within).collect();
        let nearest = foes.iter().map(|f| f.1).reduce(f32::min)?;
        let general = b.units.iter().find(|u| u.side == self.side && u.is_general && u.is_active()).map(|u| u.centroid);
        // Those who aren't fighting already have to get there.
        let run = |u: &Unit| if u.in_melee { 0.0 } else { (nearest - 15.0).max(0.0) / (b.defs.defs[u.def].run_speed * 0.9) };
        let mut arrives = 0.0;
        for u in units {
            let def = &b.defs.defs[u.def];
            let spirit = if general.is_some_and(|g| g.distance(u.centroid) < 90.0) { 12.0 } else { 0.0 };
            let us = Troop { fatigue: u.fatigue, spirit, ..Troop::new(def, u.alive) };
            let (mut hits, mut k, mut opening) = (0.0, 1.0f32, 0.0);
            for (e, d, t) in foes.iter().filter(|f| f.0.class.is_missile() && !f.0.in_melee) {
                // They shoot at one of us each.
                let h = hits_per_s(t.def, e.alive as f32, d.min(90.0), &us) / units.len() as f32;
                hits += h;
                opening += h * t.def.missile.as_ref().map_or(0.0, |m| m.reload);
                k = k.max(hits_to_kill(t.def, def));
            }
            let there = run(u);
            let stands = if there <= 0.0 { 90.0 } else { breaks_after(&us, hits, k, opening) };
            let through = (0.5 + (stands - there) / (there + 4.0)).clamp(0.0, 1.0);
            let tired = fatigue_combat((u.fatigue + there * 0.008).min(1.0));
            arrives += through * u.alive as f32 * hand_to_hand(def) * tired * tired;
        }
        let awaits: f32 = foes.iter().map(|(e, _, t)| e.alive as f32 * hand_to_hand(t.def)).sum();
        Some((arrives.max(1.0) / awaits.max(1.0)).ln())
    }

    /// Everybody who could join a charge now.
    fn chargers<'a>(&self, b: &'a Battle) -> Vec<&'a Unit> {
        [Role::Line, Role::Reserve, Role::Cavalry].into_iter().flat_map(|r| self.own(b, r)).filter(|u| u.fatigue < 0.85).collect()
    }

    /// Whether the line goes in now, going by the forecast.
    pub(super) fn charge_pays(&mut self, b: &Battle, view: &SideView, within: f32, at_least: f32) -> bool {
        let odds = self.charge_odds(b, view, &self.chargers(b), within);
        self.odds = odds;
        odds.is_some_and(|o| o > at_least)
    }

    /// A defender comes out when it would win, and goes back once it is over.
    pub(super) fn sortie(&mut self, b: &Battle, view: &SideView, anchor: Vec2) {
        if !self.skilled("sortie") || self.plan.holds().is_none() {
            self.sortie_until = 0;
            return;
        }
        let near = view.nearest_active(anchor, |e| !e.class.is_cavalry()).is_some_and(|e| e.pos.distance(anchor) < self.p.sortie_reach);
        let out = b.tick < self.sortie_until;
        // Once out there, don't turn round at the first setback.
        let enough = if out { self.p.sortie_odds - 0.5 } else { self.p.sortie_odds };
        if near && self.charge_pays(b, view, self.p.sortie_reach, enough) {
            if !out {
                self.note(format!("[{:.0}s] Counterattack (odds {:+.1})", b.time_s(), self.odds.unwrap_or(0.0)));
            }
            self.sortie_until = b.tick + ticks(20.0);
        }
    }
}
