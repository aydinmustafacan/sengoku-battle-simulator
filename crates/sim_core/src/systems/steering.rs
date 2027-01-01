//! Soldiers walk to their places, around obstacles and each other.
use super::fatigue::{base_speed, can_run};
use super::fire::{bearable, notices};
use crate::army::*;
use crate::battle::Battle;
use crate::math::*;
use crate::orders::Gait;
use crate::world::{find_path, Flow, Step, Terrain, Walker, Work};
use crate::DT;
use rayon::prelude::*;

impl Battle {
    /// Men walk straight at their places in the formation. On a wide front that
    /// takes those beside a ford up to the deep water, where they would stay.
    pub(crate) fn update_detours(&mut self) {
        /// Closer than this, men are only dressing their ranks.
        const FAR: f32 = 5.0;
        if self.terrain.castle.is_some() {
            return self.update_flows();
        }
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
            self.units[ui].detour = worst
                .map(|(_, from, to)| find_path(&self.terrain, from, to, Walker { side: self.units[ui].side, foot: !cavalry }))
                .unwrap_or_default();
        }
    }

    /// In a castle a [`Flow`] leads every man of a company, wherever he is.
    fn update_flows(&mut self) {
        let Some(castle) = &self.terrain.castle else { return };
        let flows: Vec<Option<Option<Flow>>> = (0..self.units.len())
            .into_par_iter()
            .map(|ui| {
                let u = &self.units[ui];
                let (min, max) = castle.area.metres();
                let reach = u.radius + 10.0;
                let near = |p: Vec2| p.cmpgt(min - reach).all() && p.cmplt(max + reach).all();
                if u.alive == 0 || !near(u.centroid) && !near(u.anchor) {
                    return Some(None);
                }
                let goal = match u.order {
                    _ if u.is_routing() => {
                        // The last point lies outside the map.
                        let n = u.path.len();
                        if n >= 2 {
                            u.path[n - 2]
                        } else {
                            u.path.last().copied().unwrap_or(u.anchor)
                        }
                    }
                    Order::Attack { target, .. } if u.engage => self.units[target as usize].centroid,
                    _ => u.anchor,
                };
                let cell = self.terrain.cell_of(self.terrain.clamp_inside(goal))?;
                let same = |f: &Flow| f.version == castle.version && f.goal == cell;
                if u.flow.as_ref().is_some_and(same) {
                    return None;
                }
                Some(Flow::new(&self.terrain, goal, self.walker(ui)))
            })
            .collect();
        for (u, flow) in self.units.iter_mut().zip(flows) {
            if let Some(flow) = flow {
                u.flow = flow;
            }
        }
    }

    /// Soldier steering, separation and integration. The heavy part runs in
    /// parallel; it reads only the previous state so it stays deterministic.
    pub(crate) fn update_soldier_motion(&mut self) {
        let soldiers = &self.soldiers;
        let units = &self.units;
        let (defs, rules) = (&self.defs.defs, &self.defs.rules);
        let terrain = &self.terrain;
        let grid = &self.grid;
        let tick = self.tick;
        // Who doesn't heed the fire, as long as anything burns.
        let hot = terrain.castle.as_ref().is_some_and(|c| !c.air.is_clear());
        let bold: Vec<bool> = units.iter().map(|u| !hot || self.keeps_at_it(u)).collect();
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
                let walker = Walker { side: s.side, foot: def.on_foot() };
                let unit_speed = u.speed_now(rules, def);
                let mut desired = s.pos;
                let mut max_speed = unit_speed;
                let mut face_to: Option<Vec2> = None;
                let mut slot_err = 0.0;

                if routing {
                    let off = s.loose_offset * (def.spacing_x * 4.0);
                    desired = u.path.first().copied().unwrap_or(u.anchor) + off;
                    max_speed = unit_speed;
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
                    max_speed = if d > 3.0 {
                        base_speed(rules, def, Gait::Gallop, u.fatigue).min(def.walk_speed * 2.5).max(unit_speed)
                    } else {
                        def.walk_speed
                    };
                } else if u.engage {
                    if let Order::Attack { target, .. } = u.order {
                        desired = units[target as usize].centroid;
                    }
                } else {
                    let off = slot_offset(s.slot, u.files, u.alive, def);
                    desired = u.anchor + local_to_world(off, u.facing);
                    if terrain.castle.is_some() {
                        // Places beyond a wall or a gate are taken on this side of it.
                        let climbing = terrain.climbed(u.anchor).is_some();
                        let place = terrain.straight_way(u.anchor, desired, walker, climbing, tick);
                        if place != desired {
                            desired = place + s.loose_offset * 0.8;
                        }
                    }
                    slot_err = desired.distance(s.pos);
                    if !u.detour.is_empty() && slot_err > 1.5 && cut_off(terrain, s.pos, desired, cav) {
                        // As far along the way round as he can walk straight to.
                        let next = u.detour.iter().rev().find(|&&p| !cut_off(terrain, s.pos, p, cav));
                        desired = *next.unwrap_or(&u.detour[0]);
                    }
                    if slot_err > 1.5 {
                        let catch_up = match u.gait {
                            Gait::Trot | Gait::Canter => def.speed_at(u.gait.faster()),
                            Gait::Gallop if can_run(u.fatigue) => def.run_speed,
                            _ => (def.walk_speed * 1.8).min(def.run_speed),
                        };
                        max_speed = (unit_speed * 1.6).min(catch_up).max(unit_speed);
                    }
                }

                // On a wall's face, and whether his way leads up or down one.
                let on_face = terrain.climbing_speed(s.pos, tick);
                let mut climbs = on_face.is_some();
                if terrain.castle.is_some() {
                    let blocked = s.target.is_none() && terrain.straight_way(s.pos, desired, walker, false, tick) != desired;
                    if on_face.is_some() || blocked {
                        match u.flow.as_ref().and_then(|f| f.next(terrain, s.pos, walker)) {
                            Some(((x, y), climb)) => {
                                climbs |= climb;
                                let spread = if climb { 0.9 } else { 1.3 };
                                desired = terrain.cell_center(x, y) + s.loose_offset * spread;
                            }
                            None if on_face.is_some() => {
                                desired = terrain.foot_below(s.pos) - terrain.slope_of_cell(s.pos).normalize_or_zero()
                            }
                            None => {}
                        }
                    }
                }
                let stuck = terrain.castle.is_some() && terrain.step_at(s.pos, walker, tick) == Step::Shut;
                let can_enter = |p: Vec2| {
                    if terrain.castle.is_none() {
                        return terrain.can_enter(p, cav);
                    }
                    match terrain.step_at(p, walker, tick) {
                        Step::Open => true,
                        Step::Climb => climbs,
                        // A gate that closed on him, or a tower on fire: out.
                        Step::Shut => stuck && !matches!(terrain.work_at(p), Work::House | Work::Keep | Work::Face),
                    }
                };

                if !bold[s.unit as usize] && s.target.is_none() && on_face.is_none() {
                    if !bearable(if notices(i) { terrain.dread_at(s.pos) } else { terrain.heat_at(s.pos) }) {
                        // Away from it first, whatever he was told.
                        desired = s.pos + terrain.away_from_heat(s.pos) * 6.0;
                        max_speed = base_speed(rules, def, Gait::Gallop, u.fatigue);
                    } else if !routing && !bearable(terrain.dread_at(desired)) {
                        // His place is too hot: he stays as near to it as he can.
                        desired = terrain.cool_place(desired);
                        slot_err = desired.distance(s.pos);
                    }
                }

                desired = way_round(terrain, s.pos, desired, can_enter, i);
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
                if let Some(most) = on_face {
                    v_des = v_des.clamp_length_max(most);
                    face_to = Some(terrain.slope_of_cell(s.pos).normalize_or(s.facing));
                }
                if s.stun > 0.0 {
                    v_des = Vec2::ZERO;
                }
                let accel = if cav { 2.0 } else { 5.0 };
                let mut vel = s.vel + (v_des - s.vel) * (accel * DT).min(1.0);

                if let Some(most) = on_face {
                    vel = vel.clamp_length_max(most * 1.3);
                }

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
                if on_face.is_some() {
                    // Pushing gets nobody up a wall.
                    corr = corr.clamp_length_max(0.04);
                }

                let mut new_pos = s.pos + vel * DT + corr;
                if routing {
                    // Routers may leave the map; elsewhere avoid deep water.
                    if terrain.in_bounds(new_pos) && !can_enter(new_pos) {
                        new_pos = slide(s.pos, new_pos, can_enter);
                        vel *= 0.5;
                    }
                } else {
                    new_pos = terrain.clamp_inside(new_pos);
                    if !can_enter(new_pos) {
                        new_pos = slide(s.pos, new_pos, can_enter);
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
}

/// Whether something he can't cross lies on a man's straight way to `to`.
fn cut_off(t: &Terrain, from: Vec2, to: Vec2, cavalry: bool) -> bool {
    let n = (from.distance(to) / t.cell).ceil().max(1.0) as usize;
    (1..=n).any(|i| !t.can_enter(from.lerp(to, i as f32 / n as f32), cavalry))
}

/// Where a man heads who wants to get to `to`: aside, if a building is right
/// in front of him. Men differ in which side they try first.
fn way_round(t: &Terrain, from: Vec2, to: Vec2, can_enter: impl Fn(Vec2) -> bool, idx: usize) -> Vec2 {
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
    let open = |v: Vec2| (1..=steps).map(|k| from + v * (k as f32 / steps as f32)).all(|p| !t.in_bounds(p) || can_enter(p));
    if open(ahead) {
        return to;
    }
    let side = if idx.is_multiple_of(2) { 1.0 } else { -1.0 };
    let turns = (1..=7).flat_map(|k| [side, -side].map(|s| s * k as f32 * 20f32.to_radians()));
    turns.map(|a| Vec2::from_angle(a).rotate(ahead)).find(|&v| open(v)).map_or(to, |v| from + v)
}

fn slide(from: Vec2, to: Vec2, can_enter: impl Fn(Vec2) -> bool) -> Vec2 {
    let a = Vec2::new(to.x, from.y);
    if can_enter(a) {
        return a;
    }
    let b = Vec2::new(from.x, to.y);
    if can_enter(b) {
        return b;
    }
    from
}
