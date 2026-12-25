//! The reserve: plug threats to the line and, on Hard, hit locked enemies in the flank.
use super::AiCommander;
use crate::config::{ablated, Difficulty};
use crate::plan::Role;
use crate::view::SideView;
use sim_core::math::right_of;
use sim_core::*;

impl AiCommander {
    pub(super) fn reserve_layer(&mut self, b: &Battle, view: &SideView, out: &mut Vec<(UnitId, Command)>) {
        let reserves = self.own(b, Role::Reserve);
        let anchor = self.line_anchor.unwrap_or_else(|| self.own_centre(b));
        let facing = self.line_facing;
        for u in reserves {
            if u.in_melee {
                continue;
            }
            // Threats: enemies attacking our missiles or the line's flanks.
            let threat = b
                .units
                .iter()
                .filter(|o| o.side == self.side && o.alive > 0 && (o.in_melee || o.flanked > 0))
                .filter_map(|o| {
                    view.nearest_active(o.centroid, |e| e.visible).filter(|e| e.pos.distance(o.centroid) < o.radius + e.radius + 25.0).map(
                        |e| {
                            let priority = if b.defs.defs[o.def].class.is_missile() {
                                0.0
                            } else if o.flanked > 0 {
                                20.0
                            } else {
                                60.0
                            };
                            (priority + e.pos.distance(u.centroid) * 0.3, e.id)
                        },
                    )
                })
                .min_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
            if let Some((_, target)) = threat {
                if self.engaged || self.plan.holds().is_some() {
                    out.push((u.id, Command::Attack { unit: u.id, target, run: true }));
                    continue;
                }
            }
            // Hard: counterattack. Swing round and hit the flank of an enemy
            // unit that is locked in melee with our line.
            if self.cfg.difficulty == Difficulty::Hard && !ablated("reserve") && self.engaged && u.fatigue < self.cfg.params.reserve_fatigue
            {
                let locked = view
                    .active()
                    .filter(|e| e.visible && e.in_melee && !e.class.is_cavalry())
                    .min_by(|a, c| a.pos.distance(u.centroid).partial_cmp(&c.pos.distance(u.centroid)).unwrap());
                if let Some(e) = locked.filter(|e| e.pos.distance(u.centroid) < self.cfg.params.reserve_reach) {
                    let side = if (u.centroid - e.pos).dot(right_of(e.facing)) >= 0.0 { 1.0 } else { -1.0 };
                    let flank = Self::inside(b, e.pos + right_of(e.facing) * side * (e.radius + 25.0), 30.0);
                    if u.centroid.distance(flank) > 30.0 && u.centroid.distance(e.pos) > e.radius + 30.0 {
                        out.push((
                            u.id,
                            Command::Move { unit: u.id, dest: flank, facing: None, files: None, run: u.centroid.distance(flank) < 90.0 },
                        ));
                    } else {
                        out.push((u.id, Command::Attack { unit: u.id, target: e.id, run: true }));
                    }
                    continue;
                }
            }
            if !matches!(u.order, Order::Attack { .. }) {
                let dest = b.terrain.nearest_passable(anchor - facing * 45.0);
                out.push((u.id, Command::Move { unit: u.id, dest, facing: Some(facing), files: None, run: false }));
            }
        }
    }
}
