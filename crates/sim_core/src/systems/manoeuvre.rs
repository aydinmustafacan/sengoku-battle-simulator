//! Units as a whole: they march, approach the enemy and flee by moving their anchor.
use super::fatigue::base_speed;
use crate::army::*;
use crate::battle::Battle;
use crate::math::*;
use crate::orders::Gait;
use crate::world::{find_path, path_length, TerrainKind, Walker, Work};
use crate::DT;

/// Metres from the enemy at which horsemen who came at a trot or a canter break
/// into a gallop, to be at full speed when they hit him.
const CHARGE_HOME: f32 = 60.0;

impl Battle {
    /// Compute a path for a fresh Move order and choose between marching
    /// (anchor travels the path) and reforming in place.
    pub(crate) fn plan_move(&mut self, ui: usize) {
        let Order::Move { dest, facing, .. } = self.units[ui].order.clone() else { return };
        let def = &self.defs.defs[self.units[ui].def];
        let start = self.units[ui].centroid;
        let path = find_path(&self.terrain, start, dest, self.walker(ui));
        self.units[ui].path_version = self.castle_version();
        let len = path_length(start, &path);
        let u = &mut self.units[ui];
        let front = u.files as f32 * def.spacing_x;
        if len < (front * 0.8).max(20.0) {
            u.marching = false;
            u.path.clear();
            u.anchor = dest;
            u.facing = facing;
            // The slots just moved: the old cohesion error no longer applies.
            // Mark it unknown so the order isn't completed before soldiers move.
            u.cohesion_err = f32::MAX;
            self.reassign_slots_by_position(ui);
        } else {
            let first = path[0];
            let dir = safe_norm(first - start, u.facing);
            let depth = formation_depth(u.files, u.alive, def);
            // If the new direction is very different, about-face/re-sort first.
            if dir.dot(u.facing) < 0.3 {
                u.facing = dir;
                u.anchor = start + dir * depth * 0.5;
                u.path = path;
                u.marching = true;
                self.reassign_slots_by_position(ui);
            } else {
                u.path = path;
                u.marching = true;
            }
        }
        self.units[ui].path_goal = dest;
    }

    pub(crate) fn walker(&self, ui: usize) -> Walker {
        let u = &self.units[ui];
        Walker { side: u.side, foot: self.defs.defs[u.def].on_foot() }
    }

    pub(crate) fn castle_version(&self) -> u32 {
        self.terrain.castle.as_ref().map_or(0, |c| c.version)
    }

    /// Whether men on foot could go straight from here to there.
    fn open_way(&self, ui: usize, from: Vec2, to: Vec2) -> bool {
        self.terrain.castle.is_none() || self.terrain.straight_way(from, to, self.walker(ui), false, self.tick) == to
    }

    fn advance_anchor(&mut self, ui: usize) -> bool {
        let def = &self.defs.defs[self.units[ui].def];
        let u = &self.units[ui];
        let Some(&wp) = u.path.first() else { return true };
        let to = wp - u.anchor;
        let dist = to.length();
        let dir = safe_norm(to, u.facing);
        let kind = match self.terrain.kind_at(u.anchor) {
            // The way was planned for the men, not for this point, which may cut
            // a corner over deep water. It must not get stuck there.
            TerrainKind::DeepWater => TerrainKind::ShallowWater,
            kind => kind,
        };
        let cavalry = def.class.is_cavalry();
        let ground = match self.terrain.work_at(u.anchor) {
            Work::Palisade => self.terrain.speed_factor(u.anchor, cavalry),
            _ => kind.speed_factor(cavalry),
        };
        let mut speed = u.speed_now(&self.defs.rules, def) * ground * self.terrain.slope_factor(u.anchor, dir);
        if u.cohesion_err > 2.5 {
            speed *= (2.5 / u.cohesion_err).clamp(0.25, 1.0);
        }
        if let Some(climbing) = self.terrain.climbing_speed(u.anchor, self.tick) {
            speed = speed.min(climbing);
        }
        let half_w = (u.files as f32 * def.spacing_x * 0.5).max(1.0);
        let turn_rate = (base_speed(&self.defs.rules, def, u.gait_now(), u.fatigue) * 1.3 / half_w).clamp(0.05, 1.5);
        let new_facing = rotate_toward(u.facing, dir, turn_rate * DT);
        let align = new_facing.dot(dir);
        if align < 0.8 {
            speed *= 0.25;
        }
        let u = &mut self.units[ui];
        u.facing = new_facing;
        let step = speed * DT;
        if step >= dist {
            u.anchor = wp;
            u.path.remove(0);
            u.path.is_empty()
        } else {
            u.anchor += dir * step;
            false
        }
    }

    /// Per-tick unit decisions: anchor travel, attack approach, rout.
    pub(crate) fn update_unit_orders(&mut self) {
        for ui in 0..self.units.len() {
            if self.units[ui].alive == 0 {
                continue;
            }
            {
                let u = &mut self.units[ui];
                u.rally_cooldown = (u.rally_cooldown - DT).max(0.0);
                u.repath_timer -= DT;
                u.fired_recently = (u.fired_recently - DT).max(0.0);
            }
            let def_idx = self.units[ui].def;
            let class = self.defs.defs[def_idx].class;
            if self.units[ui].is_routing() {
                self.gather_speed(ui);
                self.update_flee(ui);
                continue;
            }
            if self.units[ui].order == Order::Idle && !self.units[ui].queue.is_empty() {
                self.next_order(ui);
            }
            if self.units[ui].marching && self.units[ui].path_version != self.castle_version() {
                // A gate or a breach has opened, or a way is shut.
                let u = &self.units[ui];
                let path = find_path(&self.terrain, u.anchor, u.path_goal, self.walker(ui));
                let version = self.castle_version();
                let u = &mut self.units[ui];
                (u.path, u.path_version) = (path, version);
            }
            self.gather_speed(ui);
            let order = self.units[ui].order.clone();
            match order {
                Order::Assault { piece, .. } => self.advance_assault(ui, piece),
                Order::Idle | Order::Flee => {
                    let u = &mut self.units[ui];
                    u.marching = false;
                    u.engage = false;
                }
                Order::Move { facing, .. } => {
                    if self.units[ui].marching {
                        if self.advance_anchor(ui) {
                            let u = &mut self.units[ui];
                            u.marching = false;
                            if !u.queue.is_empty() {
                                // Only passing through: no need to form up here.
                                u.order = Order::Idle;
                            } else if u.facing.dot(facing) < 0.85 {
                                u.facing = facing;
                                self.reassign_slots_by_position(ui);
                            }
                        }
                    } else {
                        let u = &mut self.units[ui];
                        u.facing = rotate_toward(u.facing, facing, 1.5 * DT);
                        if u.cohesion_err < 1.2 {
                            u.order = Order::Idle;
                        }
                    }
                }
                Order::Attack { target, .. } => {
                    let t = &self.units[target as usize];
                    if t.alive == 0 || t.morale_state == MoraleState::Shattered && t.centroid.distance(self.units[ui].centroid) > 150.0 {
                        self.halt(ui);
                        continue;
                    }
                    let side = self.units[ui].side as usize;
                    let seen = self.visible[side][target as usize];
                    let tpos = if seen {
                        t.centroid
                    } else {
                        match self.last_seen[side][target as usize] {
                            Some(p) => p,
                            None => {
                                self.halt(ui);
                                continue;
                            }
                        }
                    };
                    let t_radius = t.radius;
                    let u = &self.units[ui];
                    let gap = (u.centroid.distance(tpos) - t_radius - u.radius).max(0.0);
                    let def = &self.defs.defs[def_idx];
                    let has_ammo = def.missile.is_some() && self.unit_ammo(ui) > 0;
                    if seen && !has_ammo && gap < CHARGE_HOME && matches!(u.gait, Gait::Trot | Gait::Canter) {
                        self.set_gait(ui, Gait::Gallop);
                    }
                    let (u, def) = (&self.units[ui], &self.defs.defs[def_idx]);
                    if has_ammo {
                        let range = def.missile.as_ref().unwrap().range;
                        let d = u.centroid.distance(tpos);
                        if d <= range * 0.9 {
                            let u = &mut self.units[ui];
                            u.marching = false;
                            u.path.clear();
                            u.engage = false;
                            u.facing = rotate_toward(u.facing, safe_norm(tpos - u.centroid, u.facing), 1.0 * DT);
                            u.missile_target = Some(target);
                        } else {
                            let goal = tpos + safe_norm(u.centroid - tpos, u.facing) * range * 0.8;
                            self.approach(ui, goal);
                        }
                    } else if gap > 25.0
                        || !seen
                        || class.is_cavalry() && self.terrain.between(u.centroid, tpos, Work::Palisade)
                        || !self.open_way(ui, u.centroid, tpos)
                    {
                        self.units[ui].engage = false;
                        self.approach(ui, tpos);
                    } else {
                        let u = &mut self.units[ui];
                        u.engage = true;
                        u.marching = false;
                        u.path.clear();
                        u.facing = rotate_toward(u.facing, safe_norm(tpos - u.centroid, u.facing), 1.0 * DT);
                        if !class.is_missile() || !has_ammo {
                            u.missile_target = None;
                        }
                        if !seen && u.centroid.distance(tpos) < 10.0 {
                            self.halt(ui);
                        }
                    }
                }
            }
            // Bracing: spear units standing still brace against charges.
            let u = &mut self.units[ui];
            let def = &self.defs.defs[u.def];
            u.braced = def.can_brace && !u.marching && !u.engage && u.order == Order::Idle && u.queue.is_empty() && u.fatigue < 0.9;
        }
    }

    /// March toward a moving goal, re-pathing periodically.
    pub(super) fn approach(&mut self, ui: usize, goal: Vec2) {
        let need = {
            let u = &self.units[ui];
            !u.marching || u.repath_timer <= 0.0 || u.path_goal.distance(goal) > 8.0
        };
        if need {
            let start = self.units[ui].anchor;
            let path = find_path(&self.terrain, start, goal, self.walker(ui));
            self.units[ui].path_version = self.castle_version();
            let u = &mut self.units[ui];
            if !u.marching {
                let dir = safe_norm(path[0] - u.centroid, u.facing);
                if dir.dot(u.facing) < 0.3 {
                    let depth = formation_depth(u.files, u.alive, &self.defs.defs[u.def]);
                    u.facing = dir;
                    u.anchor = u.centroid + dir * depth * 0.5;
                    self.reassign_slots_by_position(ui);
                }
            }
            let u = &mut self.units[ui];
            u.path = path;
            u.marching = true;
            u.path_goal = goal;
            u.repath_timer = if self.terrain.castle.is_some() { 3.0 } else { 1.0 };
        }
        if self.advance_anchor(ui) {
            self.units[ui].marching = false;
        }
    }

    fn update_flee(&mut self, ui: usize) {
        let side = self.units[ui].side;
        let depth = self.terrain.depth();
        let edge_y = if side == 0 { -30.0 } else { depth + 30.0 };
        let near_edge = {
            let a = self.units[ui].anchor;
            if side == 0 {
                a.y < 25.0
            } else {
                a.y > depth - 25.0
            }
        };
        if near_edge {
            // Last stretch: run straight off the map.
            let u = &mut self.units[ui];
            u.path = vec![Vec2::new(u.anchor.x, edge_y)];
            u.marching = true;
        }
        let need = {
            let u = &self.units[ui];
            !near_edge && (u.path.is_empty() || u.repath_timer <= 0.0)
        };
        if need {
            let u = &self.units[ui];
            let inside_y = if side == 0 { 2.0 } else { depth - 2.0 };
            let goal = Vec2::new(u.centroid.x, inside_y);
            let mut path = find_path(&self.terrain, u.anchor, goal, self.walker(ui));
            path.push(Vec2::new(goal.x, edge_y));
            let u = &mut self.units[ui];
            u.path = path;
            u.repath_timer = 6.0;
            u.marching = true;
        }
        self.advance_anchor(ui);
        let u = &mut self.units[ui];
        u.engage = false;
        u.braced = false;
    }
}
