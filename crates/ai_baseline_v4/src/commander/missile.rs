//! Foot missile units: screen ahead of the line, fall back when threatened, focus fire.
use super::AiCommander;
use crate::config::Difficulty;
use crate::plan::{Plan, Role};
use crate::view::SideView;
use sim_core::math::right_of;
use sim_core::*;

impl AiCommander {
    pub(super) fn missile_layer(&mut self, b: &Battle, view: &SideView, out: &mut Vec<(UnitId, Command)>) {
        let missiles = self.own(b, Role::Missile);
        if missiles.is_empty() {
            return;
        }
        let anchor = self.line_anchor.unwrap_or_else(|| self.own_centre(b));
        let facing = self.line_facing;
        let right = right_of(facing);
        let hw = self.line_half_width(b);
        let n = missiles.len();
        for (i, u) in missiles.iter().enumerate() {
            let def = &b.defs.defs[u.def];
            let ammo = b.unit_ammo(u.id as usize);
            let threat = view
                .nearest_active(u.centroid, |e| !e.class.is_missile() || e.class == UnitClass::MissileCavalry)
                .map(|e| (e.pos.distance(u.centroid) - e.radius, e.id));
            let slot_x = if n == 1 { 0.0 } else { -hw * 0.8 + 1.6 * hw * i as f32 / (n - 1) as f32 };
            // Archers beside each other share the danger: lean toward the side
            // of the slot where fewer can shoot back.
            let slot_x = [0.0, -30.0, 30.0]
                .into_iter()
                .map(|dx| {
                    let there = anchor + right * (slot_x + dx) + facing * 30.0;
                    (
                        self.influence.missiles(there) / Self::power(b, u).max(1.0) * self.p.missile_wary
                            + if dx == 0.0 { 0.0 } else { 0.3 },
                        slot_x + dx,
                    )
                })
                .min_by(|a, c| a.0.total_cmp(&c.0))
                .map_or(slot_x, |best| best.1);
            // An attacker's missiles follow the line: ahead of it they would draw
            // all the arrows, and panic the others when they run.
            let follow = self.attacks(b);
            let ahead = anchor + right * slot_x + facing * if follow { -30.0 } else { 30.0 };
            let behind = anchor + right * slot_x - facing * 30.0;
            if u.in_melee {
                continue;
            }
            if ammo == 0 {
                // Out of ammunition: join the line from behind as a weak reserve.
                out.push((
                    u.id,
                    Command::Move { unit: u.id, dest: b.terrain.nearest_passable(behind), facing: Some(facing), files: None, run: false },
                ));
                continue;
            }
            match threat {
                Some((d, _)) if d < self.p.missile_fall_back && self.cfg.difficulty != Difficulty::Easy => {
                    // Fall back behind the line.
                    out.push((
                        u.id,
                        Command::Move { unit: u.id, dest: Self::inside(b, behind, 40.0), facing: Some(facing), files: None, run: true },
                    ));
                }
                _ => {
                    // An assault needs its arrows: go close enough to shoot.
                    if self.engaged && self.plan.holds().is_none() {
                        let range = def.missile.as_ref().map_or(0.0, |m| m.range);
                        let target = view.nearest_active(u.centroid, |e| e.visible && !e.class.is_cavalry());
                        if let Some(t) = target.filter(|t| follow || t.pos.distance(u.centroid) > range * 0.95) {
                            out.push((u.id, Command::Attack { unit: u.id, target: t.id, run: false }));
                            continue;
                        }
                    }
                    let in_front = u.centroid.distance(behind) > u.centroid.distance(ahead);
                    let bullets = def.missile.as_ref().is_some_and(|m| m.kind == MissileKind::Bullet);
                    // In a missile defence, arrows shoot over the line from
                    // behind it from the start; guns need a clear line of fire.
                    let arrows_behind = matches!(self.plan, Plan::MissileDefence { .. }) && !bullets;
                    // Stay ahead until the fight starts, then keep shooting from wherever we are.
                    if !self.engaged || in_front || arrows_behind {
                        let dest = if arrows_behind {
                            behind
                        } else if self.engaged && bullets {
                            ahead
                        } else if self.engaged {
                            behind
                        } else {
                            ahead
                        };
                        out.push((
                            u.id,
                            Command::Move {
                                unit: u.id,
                                dest: b.terrain.nearest_passable(dest),
                                facing: Some(facing),
                                files: None,
                                run: false,
                            },
                        ));
                    }
                    if !u.fire_at_will {
                        out.push((u.id, Command::FireAtWill { unit: u.id, on: true }));
                    }
                    // Hard: concentrate missiles on the most threatening enemy in range.
                    if self.cfg.difficulty == Difficulty::Hard {
                        if let Some(m) = def.missile.as_ref() {
                            let focus = view
                                .active()
                                .filter(|e| e.visible && e.pos.distance(u.centroid) < m.range * 0.95)
                                .filter(|e| m.kind == MissileKind::Arrow || !e.in_melee)
                                .min_by(|a, c| {
                                    let sa = a.pos.distance(anchor) - if a.class.is_missile() { 40.0 } else { 0.0 };
                                    let sc = c.pos.distance(anchor) - if c.class.is_missile() { 40.0 } else { 0.0 };
                                    sa.partial_cmp(&sc).unwrap()
                                });
                            if let Some(f) = focus {
                                out.push((u.id, Command::Attack { unit: u.id, target: f.id, run: false }));
                            }
                        }
                    }
                }
            }
        }
    }
}
