//! Unit-level manoeuvre (anchors, paths, approach) and soldier steering.
use crate::army::*;
use crate::battle::Battle;
use crate::defs::UnitDef;
use crate::math::*;
use crate::pathfind::{find_path, path_length};
use crate::terrain::{Terrain, TerrainKind, Work};
use crate::DT;
use rayon::prelude::*;

pub fn fatigue_speed(f: f32) -> f32 {
    1.0 - 0.35 * ((f - 0.5).max(0.0) / 0.5)
}
pub fn fatigue_combat(f: f32) -> f32 {
    1.0 - 0.3 * ((f - 0.4).max(0.0) / 0.6)
}
pub fn can_run(f: f32) -> bool {
    f < 0.92
}

fn base_speed(def: &UnitDef, run: bool, fatigue: f32) -> f32 {
    let s = if run && can_run(fatigue) {
        def.run_speed
    } else if run {
        def.walk_speed * 1.6
    } else {
        def.walk_speed
    };
    s * fatigue_speed(fatigue)
}

impl Battle {
    /// Compute a path for a fresh Move order and choose between marching
    /// (anchor travels the path) and reforming in place.
    pub(crate) fn plan_move(&mut self, ui: usize) {
        let Order::Move { dest, facing, .. } = self.units[ui].order.clone() else { return };
        let def = &self.defs.defs[self.units[ui].def];
        let cav = def.class.is_cavalry();
        let start = self.units[ui].centroid;
        let path = find_path(&self.terrain, start, dest, cav);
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

    fn advance_anchor(&mut self, ui: usize, run: bool) -> bool {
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
        let mut speed = base_speed(def, run, u.fatigue) * ground * self.terrain.slope_factor(u.anchor, dir);
        if u.cohesion_err > 2.5 {
            speed *= (2.5 / u.cohesion_err).clamp(0.25, 1.0);
        }
        let half_w = (u.files as f32 * def.spacing_x * 0.5).max(1.0);
        let turn_rate = (base_speed(def, run, u.fatigue) * 1.3 / half_w).clamp(0.05, 1.5);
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
                self.update_flee(ui);
                continue;
            }
            let order = self.units[ui].order.clone();
            match order {
                Order::Idle | Order::Flee => {
                    let u = &mut self.units[ui];
                    u.marching = false;
                    u.engage = false;
                }
                Order::Move { facing, run, .. } => {
                    if self.units[ui].marching {
                        if self.advance_anchor(ui, run) {
                            let u = &mut self.units[ui];
                            u.marching = false;
                            if u.facing.dot(facing) < 0.85 {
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
                Order::Attack { target, run } => {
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
                            self.approach(ui, goal, run);
                        }
                    } else if gap > 25.0 || !seen || class.is_cavalry() && self.terrain.between(u.centroid, tpos, Work::Palisade) {
                        self.units[ui].engage = false;
                        self.approach(ui, tpos, run);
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
            u.braced = def.can_brace && !u.marching && !u.engage && matches!(u.order, Order::Idle) && u.fatigue < 0.9;
        }
    }

    /// March toward a moving goal, re-pathing periodically.
    fn approach(&mut self, ui: usize, goal: Vec2, run: bool) {
        let need = {
            let u = &self.units[ui];
            !u.marching || u.repath_timer <= 0.0 || u.path_goal.distance(goal) > 8.0
        };
        if need {
            let def = &self.defs.defs[self.units[ui].def];
            let cav = def.class.is_cavalry();
            let start = self.units[ui].anchor;
            let path = find_path(&self.terrain, start, goal, cav);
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
            u.repath_timer = 1.0;
        }
        if self.advance_anchor(ui, run) {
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
            let def = &self.defs.defs[u.def];
            let mut path = find_path(&self.terrain, u.anchor, goal, def.class.is_cavalry());
            path.push(Vec2::new(goal.x, edge_y));
            let u = &mut self.units[ui];
            u.path = path;
            u.repath_timer = 6.0;
            u.marching = true;
        }
        self.advance_anchor(ui, true);
        let u = &mut self.units[ui];
        u.engage = false;
        u.braced = false;
    }

    /// Men walk straight at their places in the formation. On a wide front that
    /// takes those beside a ford up to the deep water, where they would stay.
    pub(crate) fn update_detours(&mut self) {
        /// Closer than this, men are only dressing their ranks.
        const FAR: f32 = 5.0;
        for ui in 0..self.units.len() {
            let u = &self.units[ui];
            let def = &self.defs.defs[u.def];
            let cavalry = def.class.is_cavalry();
            let mut worst: Option<(f32, Vec2, Vec2)> = None;
            if u.alive > 0 && !u.is_routing() && !u.engage {
                for s in u.soldiers.iter().map(|&s| &self.soldiers[s as usize]).filter(|s| s.alive()) {
                    let place = u.anchor + local_to_world(slot_offset(s.slot, u.files, u.alive, def), u.facing);
                    let d = place.distance(s.pos);
                    if d > worst.map_or(FAR, |(w, ..)| w) && cut_off(&self.terrain, s.pos, place, cavalry) {
                        worst = Some((d, s.pos, place));
                    }
                }
            }
            self.units[ui].detour = worst.map(|(_, from, to)| find_path(&self.terrain, from, to, cavalry)).unwrap_or_default();
        }
    }

    pub fn unit_ammo(&self, ui: usize) -> u32 {
        self.units[ui].soldiers.iter().map(|&s| &self.soldiers[s as usize]).filter(|s| s.alive()).map(|s| s.ammo).sum()
    }

    /// Soldier steering, separation and integration. The heavy part runs in
    /// parallel; it reads only the previous state so it stays deterministic.
    pub(crate) fn update_soldier_motion(&mut self) {
        let soldiers = &self.soldiers;
        let units = &self.units;
        let defs = &self.defs.defs;
        let terrain = &self.terrain;
        let grid = &self.grid;
        let widest = units.iter().map(|u| defs[u.def].radius).fold(0.0, f32::max);

        let results: Vec<Option<(Vec2, Vec2, Vec2, f32)>> = (0..soldiers.len())
            .into_par_iter()
            .with_min_len(256)
            .map(|i| {
                let s = &soldiers[i];
                if !s.alive() {
                    return None;
                }
                let u = &units[s.unit as usize];
                let def = &defs[u.def];
                let cav = def.class.is_cavalry();
                let routing = u.is_routing();
                let run = u.run || routing;
                let unit_speed = base_speed(def, run, u.fatigue);
                let mut desired = s.pos;
                let mut max_speed = unit_speed;
                let mut face_to: Option<Vec2> = None;
                let mut slot_err = 0.0;

                if routing {
                    let off = s.loose_offset * (def.spacing_x * 4.0);
                    desired = u.path.first().copied().unwrap_or(u.anchor) + off;
                    max_speed = base_speed(def, true, u.fatigue);
                } else if let Some(t) = s.target {
                    let ts = &soldiers[t as usize];
                    let tdef = &defs[units[ts.unit as usize].def];
                    let to = ts.pos - s.pos;
                    let d = to.length();
                    let contact = def.radius + tdef.radius + 0.15 + def.reach * 0.3;
                    let n = safe_norm(to, s.facing);
                    // Whoever holds a palisade stays behind it.
                    let holds = !u.engage && terrain.between(s.pos, ts.pos, Work::Palisade);
                    desired = if holds { s.pos } else { ts.pos - n * contact };
                    face_to = Some(n);
                    max_speed =
                        if d > 3.0 { base_speed(def, true, u.fatigue).min(def.walk_speed * 2.5).max(unit_speed) } else { def.walk_speed };
                } else if u.engage {
                    if let Order::Attack { target, .. } = u.order {
                        desired = units[target as usize].centroid;
                    }
                } else {
                    let off = slot_offset(s.slot, u.files, u.alive, def);
                    desired = u.anchor + local_to_world(off, u.facing);
                    slot_err = desired.distance(s.pos);
                    if !u.detour.is_empty() && slot_err > 1.5 && cut_off(terrain, s.pos, desired, cav) {
                        // As far along the way round as he can walk straight to.
                        let next = u.detour.iter().rev().find(|&&p| !cut_off(terrain, s.pos, p, cav));
                        desired = *next.unwrap_or(&u.detour[0]);
                    }
                    if slot_err > 1.5 {
                        let catch_up = if u.run && can_run(u.fatigue) { def.run_speed } else { (def.walk_speed * 1.8).min(def.run_speed) };
                        max_speed = (unit_speed * 1.6).min(catch_up).max(unit_speed);
                    }
                }

                desired = way_round(terrain, s.pos, desired, cav, i);
                let to = desired - s.pos;
                let dist = to.length();
                let dir = safe_norm(to, s.facing);
                let kind_f = terrain.speed_factor(s.pos, cav).max(0.2);
                let speed = if dist * 2.5 < max_speed * kind_f * 0.5 {
                    dist * 2.5 // so close that no slope can slow him down
                } else {
                    (max_speed * (kind_f * terrain.slope_factor(s.pos, dir))).min(dist * 2.5)
                };
                let mut v_des = dir * speed;
                if s.stun > 0.0 {
                    v_des = Vec2::ZERO;
                }
                let accel = if cav { 2.0 } else { 5.0 };
                let mut vel = s.vel + (v_des - s.vel) * (accel * DT).min(1.0);

                // Separation (position-based).
                let mut corr = Vec2::ZERO;
                let qr = def.radius + 0.9;
                let widest = def.radius + widest + 0.1;
                grid.query(s.pos, qr, |j, pos| {
                    let delta = s.pos - pos;
                    let d2 = delta.length_squared();
                    if d2 >= widest * widest || j as usize == i {
                        return;
                    }
                    let o = &soldiers[j as usize];
                    let od = &defs[units[o.unit as usize].def];
                    let min_d = def.radius + od.radius + 0.1;
                    if d2 < min_d * min_d {
                        let d = d2.sqrt();
                        let n = if d > 1e-4 {
                            delta / d
                        } else {
                            // Deterministic tie-break for coincident soldiers.
                            if i < j as usize {
                                Vec2::X
                            } else {
                                -Vec2::X
                            }
                        };
                        let w = od.mass / (def.mass + od.mass);
                        corr += n * (min_d - d) * w * 0.6;
                    }
                });
                let corr_len = corr.length();
                if corr_len > 0.6 {
                    corr *= 0.6 / corr_len;
                }

                let mut new_pos = s.pos + vel * DT + corr;
                if routing {
                    // Routers may leave the map; elsewhere avoid deep water.
                    if terrain.in_bounds(new_pos) && !terrain.can_enter(new_pos, cav) {
                        new_pos = slide(terrain, s.pos, new_pos, cav);
                        vel *= 0.5;
                    }
                } else {
                    new_pos = terrain.clamp_inside(new_pos);
                    if !terrain.can_enter(new_pos, cav) {
                        new_pos = slide(terrain, s.pos, new_pos, cav);
                        vel *= 0.5;
                    }
                }

                let spd = vel.length();
                let target_face = face_to.unwrap_or(if spd > 0.4 { vel / spd } else { u.facing });
                let facing = rotate_toward(s.facing, target_face, if cav { 3.0 } else { 6.0 } * DT);
                Some((new_pos, vel, facing, slot_err))
            })
            .collect();

        let mut err_sum = vec![0.0f32; self.units.len()];
        let mut err_n = vec![0u32; self.units.len()];
        let width = self.terrain.width();
        let depth = self.terrain.depth();
        for (i, r) in results.into_iter().enumerate() {
            let Some((p, v, f, e)) = r else { continue };
            let s = &mut self.soldiers[i];
            s.pos = p;
            s.vel = v;
            s.facing = f;
            let ui = s.unit as usize;
            err_sum[ui] += e;
            err_n[ui] += 1;
            if (p.x < -5.0 || p.y < -5.0 || p.x > width + 5.0 || p.y > depth + 5.0) && self.units[ui].is_routing() {
                s.state = SoldierState::Escaped;
                s.target = None;
            }
        }
        for (ui, u) in self.units.iter_mut().enumerate() {
            u.cohesion_err = if err_n[ui] > 0 { err_sum[ui] / err_n[ui] as f32 } else { 0.0 };
        }
    }

    pub(crate) fn update_fatigue(&mut self) {
        let weather = self.setup.weather.fatigue_factor();
        for u in self.units.iter_mut() {
            if u.alive == 0 {
                continue;
            }
            let def = &self.defs.defs[u.def];
            let moving = u.marching || (u.engage && !u.in_melee);
            let running = (u.run || u.is_routing()) && moving;
            let mut rate = if u.in_melee {
                0.005
            } else if running {
                if def.class.is_cavalry() {
                    0.006
                } else {
                    0.008
                }
            } else if moving {
                0.0012
            } else {
                -0.006
            };
            if moving {
                let dir = if let Some(&wp) = u.path.first() { safe_norm(wp - u.anchor, u.facing) } else { u.facing };
                let rise = self.terrain.gradient_at(u.anchor).dot(dir);
                if rise > 0.02 {
                    rate += rise * 0.012;
                }
            }
            if rate > 0.0 {
                rate *= self.terrain.kind_at(u.centroid).fatigue_factor() * weather / def.stamina;
            }
            u.fatigue = (u.fatigue + rate * DT).clamp(0.0, 1.0);
        }
    }
}

/// Whether something he can't cross lies on a man's straight way to `to`.
fn cut_off(t: &Terrain, from: Vec2, to: Vec2, cavalry: bool) -> bool {
    let n = (from.distance(to) / t.cell).ceil().max(1.0) as usize;
    (1..=n).any(|i| !t.can_enter(from.lerp(to, i as f32 / n as f32), cavalry))
}

/// Where a man heads who wants to get to `to`: aside, if a building is right
/// in front of him. Men differ in which side they try first.
fn way_round(t: &Terrain, from: Vec2, to: Vec2, cavalry: bool, idx: usize) -> Vec2 {
    /// How far he looks ahead.
    const AHEAD: f32 = 8.0;
    let way = to - from;
    let reach = way.length().min(AHEAD);
    if t.works.is_empty() || reach < 0.5 {
        return to;
    }
    let ahead = way.normalize() * reach;
    let steps = reach.ceil() as usize;
    // Off the map is fine: those who flee are going there.
    let open = |v: Vec2| (1..=steps).map(|k| from + v * (k as f32 / steps as f32)).all(|p| !t.in_bounds(p) || t.can_enter(p, cavalry));
    if open(ahead) {
        return to;
    }
    let side = if idx.is_multiple_of(2) { 1.0 } else { -1.0 };
    let turns = (1..=7).flat_map(|k| [side, -side].map(|s| s * k as f32 * 20f32.to_radians()));
    turns.map(|a| Vec2::from_angle(a).rotate(ahead)).find(|&v| open(v)).map_or(to, |v| from + v)
}

fn slide(t: &Terrain, from: Vec2, to: Vec2, cavalry: bool) -> Vec2 {
    let a = Vec2::new(to.x, from.y);
    if t.can_enter(a, cavalry) {
        return a;
    }
    let b = Vec2::new(from.x, to.y);
    if t.can_enter(b, cavalry) {
        return b;
    }
    from
}
