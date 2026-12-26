//! A short look ahead: how the next 40 seconds would go if we charged, shot it
//! out or pulled back. Units are single points that march, shoot and fight by
//! the forecasts in `odds.rs`.
use super::AiCommander;
use crate::evaluator::Stance;
use crate::odds::{breaks_after, hits_per_s, hits_to_kill, melee, Side, Troop, HORIZON_S};
use crate::view::SideView;
use sim_core::math::safe_norm;
use sim_core::*;

const STEP_S: f32 = 2.0;
const STEPS: usize = 20;

struct Piece<'a> {
    ours: bool,
    troop: Troop<'a>,
    at: Vec2,
    worth: f32,
    bows: bool,
    /// How far it is from breaking, from 0 to 1 (broken).
    shaken: f32,
}

impl AiCommander {
    /// What each stance leads to: our share of the army that still stands
    /// minus theirs, in the order of `Stance::ALL`.
    pub fn look_ahead(&self, b: &Battle, view: &SideView) -> [f32; Stance::ALL.len()] {
        let mut start: Vec<Piece> = Vec::new();
        for u in b.units.iter().filter(|u| u.side == self.side && u.is_active() && !u.is_general) {
            let def = &b.defs.defs[u.def];
            let troop = Troop { fatigue: u.fatigue, ..Troop::new(def, u.alive) };
            let bows = def.missile.is_some() && b.unit_ammo(u.id as usize) > 0;
            start.push(Piece { ours: true, troop, at: u.centroid, worth: Self::power(b, u), bows, shaken: 0.0 });
        }
        for e in view.active().filter(|e| e.class != UnitClass::General) {
            let troop = self.troop(b, view, e);
            start.push(Piece { ours: false, troop, at: e.pos, worth: e.power, bows: e.class.is_missile(), shaken: 0.0 });
        }
        Stance::ALL.map(|s| Self::roll(&start, s))
    }

    fn roll(start: &[Piece], stance: Stance) -> f32 {
        let mut now: Vec<(Vec2, f32)> = start.iter().map(|p| (p.at, p.shaken)).collect();
        // Nobody has to think about the far side of the field.
        const NEAR: f32 = 300.0;
        for _ in 0..STEPS {
            let mut next = now.clone();
            let mut hits = vec![(0.0f32, 1.0f32); start.len()];
            for (i, p) in start.iter().enumerate().filter(|(i, _)| now[*i].1 < 1.0) {
                let at = now[i].0;
                let foe = |j: &usize| start[*j].ours != p.ours && now[*j].1 < 1.0;
                let near = (0..start.len()).filter(foe).map(|j| (now[j].0.distance(at), j)).min_by(|a, c| a.0.total_cmp(&c.0));
                let Some((d, j)) = near.filter(|(d, _)| *d < NEAR) else { continue };
                let def = p.troop.def;
                let range = if p.bows { def.missile.as_ref().map_or(0.0, |m| m.range) } else { 0.0 };
                let towards = safe_norm(now[j].0 - at, Vec2::Y);
                let (go, shoots) = match (p.ours, stance) {
                    (true, Stance::Back) => (-def.walk_speed, false),
                    (true, Stance::Charge) if !p.bows => (def.run_speed * 0.9, false),
                    // They stand, but for whoever is close enough to charge.
                    (false, _) if !p.bows => (if d < 70.0 { def.run_speed * 0.9 } else { 0.0 }, false),
                    _ if p.bows => (if d > range * 0.9 { def.walk_speed } else { 0.0 }, d <= range),
                    _ => (0.0, false),
                };
                if d < 20.0 {
                    // Hand to hand: whoever breaks first does so in so many seconds.
                    let other = &start[j].troop;
                    let better = melee(&[(p.troop, Side::Front)], other, &p.troop);
                    let lasts = (8.0 + better.min(0.0) * 0.5).max(3.0);
                    next[i].1 += if better < 2.0 { STEP_S / lasts } else { 0.0 };
                    continue;
                }
                if shoots {
                    hits[j].0 += hits_per_s(def, p.troop.alive, d, &start[j].troop);
                    hits[j].1 = hits[j].1.max(hits_to_kill(def, start[j].troop.def));
                }
                next[i].0 = at + towards * go.min((d - 15.0).max(0.0) / STEP_S) * STEP_S;
            }
            for (i, (h, k)) in hits.into_iter().enumerate().filter(|(_, h)| h.0 > 0.0) {
                let s = breaks_after(&start[i].troop, h, k, 0.0);
                if s < HORIZON_S {
                    next[i].1 += STEP_S / s;
                }
            }
            now = next;
        }
        let share = |ours: bool| {
            let all: f32 = start.iter().filter(|p| p.ours == ours).map(|p| p.worth).sum();
            let left = |(p, n): (&Piece, &(Vec2, f32))| p.worth * (1.0 - n.1.min(1.0));
            start.iter().zip(&now).filter(|(p, _)| p.ours == ours).map(left).sum::<f32>() / all.max(1.0)
        };
        share(true) - share(false)
    }
}
