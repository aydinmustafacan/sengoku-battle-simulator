//! What the whole army does for the next while, chosen by a learned judge
//! (`evaluator.rs`) among a few things that are possible at the moment.
use super::AiCommander;
use crate::evaluator::{Features, Judge, Stance};
use crate::params::ticks;
use crate::plan::Role;
use crate::view::SideView;
use sim_core::*;

impl AiCommander {
    /// Take a stance for so long, whatever the judge thinks (experiments).
    pub fn force(&mut self, stance: Option<Stance>, until: u64) {
        self.stance = stance;
        self.stance_until = until;
    }

    pub(super) fn stance_is(&self, stance: Stance) -> bool {
        self.stance == Some(stance)
    }

    /// What the judge would look at now (experiments).
    pub fn judged_on(&self, b: &Battle) -> Option<Features> {
        self.features(b, &SideView::new(b, self.side, self.cfg.cheat_vision))
    }

    /// The situation in numbers, about -2 to 2 each; None before there is an
    /// enemy to speak of.
    fn features(&self, b: &Battle, view: &SideView) -> Option<Features> {
        let anchor = self.line_anchor.unwrap_or_else(|| self.own_centre(b));
        let mine: Vec<&Unit> = b.units.iter().filter(|u| u.side == self.side && !u.is_general && u.alive > 0).collect();
        let active: Vec<&&Unit> = mine.iter().filter(|u| u.is_active()).collect();
        let bows = |u: &Unit| b.defs.defs[u.def].missile.is_some() && b.unit_ammo(u.id as usize) > 0;
        let foes: Vec<_> = view.active().filter(|e| e.class != UnitClass::General).collect();
        let near = foes.iter().filter(|e| !e.class.is_cavalry()).map(|e| e.pos.distance(anchor)).reduce(f32::min)?;
        let sum = |f: &dyn Fn(&Unit) -> bool| active.iter().filter(|u| f(u)).map(|u| Self::power(b, u)).sum::<f32>();
        let (us, our_bows) = (sum(&|_| true), sum(&bows));
        let them: f32 = foes.iter().map(|e| e.power).sum();
        let their_bows: f32 = foes.iter().filter(|e| e.class.is_missile()).map(|e| e.power).sum();
        let log = |a: f32, c: f32| ((a + 500.0) / (c + 500.0)).ln().clamp(-2.0, 2.0);
        let share = |n: usize, of: usize| n as f32 / of.max(1) as f32;
        let initial: f32 = b.units.iter().filter(|u| u.side == self.side && !u.is_general).map(|u| u.initial as f32).sum();
        let shot_at = active.iter().filter(|u| u.under_fire > 2.0).count();
        let in_range = active.iter().filter(|u| {
            let range = b.defs.defs[u.def].missile.as_ref().map_or(0.0, |m| m.range);
            bows(u) && foes.iter().any(|e| e.visible && e.pos.distance(u.centroid) < range)
        });
        let ours: Vec<&Unit> = active.iter().map(|u| **u).filter(|u| !bows(u)).collect();
        let enemy_at = view.centre().unwrap_or(anchor);
        let routing = view.enemies.iter().filter(|e| e.routing).count();
        Some([
            if self.attacks(b) { 1.0 } else { 0.0 },
            b.ticks_left().map_or(1.0, |t| t as f32 / ticks(TIME_LIMIT_S) as f32),
            log(us, them),
            log(us - our_bows, them - their_bows),
            log(our_bows, their_bows),
            our_bows / us.max(1.0),
            their_bows / them.max(1.0),
            self.missile_ammo_share(b),
            (near / 200.0).min(3.0),
            active.iter().map(|u| u.fatigue).sum::<f32>() / active.len().max(1) as f32,
            self.charge_odds(b, view, &ours, 260.0).unwrap_or(2.0).clamp(-2.0, 2.0),
            share(mine.len() - active.len(), mine.len()),
            share(routing, view.enemies.len()),
            share(self.regroup.len(), mine.len()),
            share(shot_at, active.len()),
            share(in_range.count(), active.len()),
            ((b.terrain.height_at(anchor) - b.terrain.height_at(enemy_at)) / 10.0).clamp(-2.0, 2.0),
            share(active.iter().filter(|u| u.in_melee).count(), active.len()),
            1.0 - mine.iter().map(|u| u.alive as f32).sum::<f32>() / initial.max(1.0),
            share(foes.iter().filter(|e| !e.visible).count(), foes.len()),
        ])
    }

    /// Think about the stance again, now and then.
    pub(super) fn consider_stance(&mut self, b: &Battle, view: &SideView) {
        if b.tick < self.stance_until {
            return;
        }
        let before = self.stance.take();
        // It learned what is left of the armies after a few minutes, not what the
        // clock asks: attackers under it never came to the point.
        if !self.skilled("judge") || self.attacks(b) {
            return;
        }
        self.stance_until = b.tick + ticks(20.0);
        let Some(x) = self.features(b, view).filter(|x| x[8] < 1.7) else { return };
        let judge = Judge::learned();
        let best = Stance::ALL
            .into_iter()
            .map(|s| (judge.value(s, &x) + if before == Some(s) { self.p.judge_sure * 0.5 } else { 0.0 }, s))
            .max_by(|a, c| a.0.total_cmp(&c.0));
        if let Some((value, stance)) = best.filter(|(v, _)| *v > self.p.judge_sure) {
            if before != Some(stance) {
                self.note(format!("[{:.0}s] {} ({value:+.2})", b.time_s(), stance.label()));
            }
            self.stance = Some(stance);
            self.stance_until = b.tick + ticks(60.0);
        }
    }

    /// Pulling back: whoever isn't fighting leaves their range, but never the
    /// position.
    pub(super) fn pull_back(&self, b: &Battle, view: &SideView, out: &mut Vec<(UnitId, Command)>) {
        if !self.stance_is(Stance::Back) {
            return;
        }
        let position = self.plan.holds();
        let near = |p: Vec2| position.is_none_or(|at| p.distance(at) < self.line_half_width(b));
        for u in b.units.iter().filter(|u| u.side == self.side && u.is_active() && !u.in_melee) {
            if self.regrouping(u.id) || self.role_of(u.id) == Some(Role::General) {
                continue;
            }
            out.retain(|o| o.0 != u.id);
            if let Some(dest) = Self::out_of_range(b, view, u.centroid, 30.0).filter(|d| near(*d)) {
                out.push((u.id, Command::Move { unit: u.id, dest, facing: Some(self.line_facing), files: None, run: u.fatigue < 0.5 }));
            } else if !matches!(u.order, Order::Idle) {
                out.push((u.id, Command::Halt { unit: u.id }));
            }
        }
    }
}
