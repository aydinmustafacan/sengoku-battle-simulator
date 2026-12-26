//! Hard's charges as one decision: who goes for whom, so that as much of the
//! enemy as possible breaks. The forecast says who would win each fight, alone
//! or together; a second unit goes where it turns a fight, not where it is lost
//! or won anyway. Those whose rout would shake others count for more.
use super::AiCommander;
use crate::odds::{melee, Side, Troop};
use crate::view::{Known, SideView};
use sim_core::math::safe_norm;
use sim_core::*;
use std::collections::BTreeMap;

/// Which side of the enemy a unit comes from.
fn side_of(e: &Known, from: Vec2) -> Side {
    match safe_norm(from - e.pos, e.facing).dot(e.facing) {
        c if c > 0.5 => Side::Front,
        c if c > -0.5 => Side::Flank,
        _ => Side::Rear,
    }
}

impl AiCommander {
    /// The chance that these units break an enemy before it breaks them.
    fn breaks(us: &[(Troop, Side)], them: &Troop) -> f32 {
        // It faces the first who comes at its front.
        let Some(front) = us.iter().find(|(_, s)| *s == Side::Front).or(us.first()) else { return 0.0 };
        1.0 / (1.0 + (-melee(us, them, &front.0) / 5.0).exp())
    }

    /// An enemy for each unit that can reach one of those `allowed`.
    pub(super) fn share_out(
        &self,
        b: &Battle,
        view: &SideView,
        units: &[&Unit],
        allowed: impl Fn(&Unit, &Known) -> bool,
    ) -> BTreeMap<UnitId, UnitId> {
        let us = |u: &Unit| Troop { fatigue: u.fatigue, ..Troop::new(&b.defs.defs[u.def], u.alive, &b.defs.rules) };
        let foes: Vec<(&Known, Troop, f32)> = view
            .active()
            .filter(|e| e.visible)
            .map(|e| {
                let shaken = view.active().filter(|o| o.id != e.id && o.visible && o.pos.distance(e.pos) < 90.0).count();
                let worth = e.power / 1000.0 * (1.0 + self.p.spread * shaken.min(6) as f32);
                (e, self.troop(b, view, e), worth)
            })
            .collect();
        // Who is at them already.
        let mut at: Vec<Vec<(Troop, Side)>> = foes
            .iter()
            .map(|(e, ..)| {
                let near = |u: &&Unit| u.centroid.distance(e.pos) < u.radius + e.radius + 5.0;
                let fighting = b.units.iter().filter(|u| u.side == self.side && u.in_melee && u.is_active() && !u.is_general);
                fighting.filter(near).map(|u| (us(u), side_of(e, u.centroid))).collect()
            })
            .collect();
        let mut free: Vec<&Unit> = units.iter().copied().filter(|u| !u.in_melee).collect();
        let mut orders = BTreeMap::new();
        let mut now: Vec<f32> = foes.iter().zip(&at).map(|((_, t, _), us)| Self::breaks(us, t)).collect();
        while !free.is_empty() {
            let mut best: Option<(f32, usize, usize, f32)> = None;
            for (i, u) in free.iter().enumerate() {
                for (k, (e, t, worth)) in foes.iter().enumerate() {
                    let d = e.pos.distance(u.centroid);
                    if d > self.p.reach || !allowed(u, e) {
                        continue;
                    }
                    let mut with = at[k].clone();
                    with.push((us(u), side_of(e, u.centroid)));
                    let then = Self::breaks(&with, t);
                    let mut gain = (then - now[k]) * worth - d * self.p.far;
                    if matches!(u.order, Order::Attack { target, .. } if target == e.id) {
                        gain += 0.1 * worth; // no dithering
                    }
                    if best.is_none_or(|(g, ..)| gain > g) {
                        best = Some((gain, i, k, then));
                    }
                }
            }
            let Some((_, i, k, then)) = best else { break };
            let u = free.swap_remove(i);
            at[k].push((us(u), side_of(foes[k].0, u.centroid)));
            now[k] = then;
            orders.insert(u.id, foes[k].0.id);
        }
        orders
    }
}
