//! How ships move: oars that tire, wind, current, going aground, and into each other.
use crate::battle::{NavalBattle, NavalEvent};
use crate::fleet::*;
use crate::route;
use sim_base::math::{right_of, safe_norm, world_to_local, Vec2};
use sim_base::DT;

/// Where a ship wants to go this tick.
#[derive(Clone, Copy, Debug)]
struct Helm {
    /// Heading, and share of full speed; negative backs water.
    heading: Vec2,
    speed: f32,
    /// Sideways and lengthwise nudges with the sculls, m/s, in the world.
    nudge: Vec2,
}

/// Share of her best speed at which a crew rows without tiring.
pub const CRUISE: f32 = 0.62;

impl NavalBattle {
    pub(crate) fn update_sailing(&mut self) {
        let time = self.time_s();
        if self.sea.has_tide() {
            let (now, before) = (self.sea.tide_at(time), self.sea.tide_at(time - DT));
            if now.signum() != before.signum() {
                self.events.push(NavalEvent::TideTurns);
            }
        }
        let helms: Vec<Option<Helm>> = (0..self.ships.len() as ShipId).map(|i| self.steer(i)).collect();
        for (i, helm) in helms.into_iter().enumerate() {
            self.sail(i as ShipId, helm);
        }
        self.collide();
    }

    /// Decides on heading and speed from her orders.
    fn steer(&mut self, id: ShipId) -> Option<Helm> {
        let i = id as usize;
        let s = &self.ships[i];
        if !s.in_the_fight() {
            return None;
        }
        let deck = self.deck_of(id).clone();
        if s.spirit == Spirit::Fleeing {
            return Some(self.flee(id));
        }
        // Tied to another ship there is nothing to steer.
        if self.grappled(id) {
            let facing = s.facing;
            if matches!(s.order, Order::Attack { target, .. } if !self.ships[target as usize].in_the_fight()) {
                self.next_order(id);
            }
            return Some(Helm { heading: facing, speed: 0.0, nudge: Vec2::ZERO });
        }
        match s.order {
            Order::Idle => {
                let (off, turned) = (s.post - s.pos, s.facing.dot(s.post_facing));
                let nudge = off.clamp_length_max(0.8);
                if off.length() > deck.length * 2.0 {
                    let h = safe_norm(off, s.facing);
                    return Some(Helm { heading: self.avoid(id, h), speed: CRUISE, nudge: Vec2::ZERO });
                }
                Some(Helm { heading: if turned > 0.9999 { s.facing } else { s.post_facing }, speed: 0.0, nudge })
            }
            Order::Move { dest, facing } => {
                let to = dest - s.pos;
                let close = to.length() < deck.length * 0.5 + 6.0;
                let last = s.queue.is_empty();
                if close {
                    if !last {
                        self.next_order(id);
                        return self.steer(id);
                    }
                    let want = facing.unwrap_or(s.facing);
                    if to.length() < 5.0 && s.facing.dot(want) > 0.995 {
                        self.next_order(id);
                        let s = &mut self.ships[i];
                        (s.post, s.post_facing) = (dest, want);
                        return Some(Helm { heading: want, speed: 0.0, nudge: Vec2::ZERO });
                    }
                    return Some(Helm { heading: want, speed: 0.0, nudge: to.clamp_length_max(1.0) });
                }
                let pace = if s.row_hard { 1.0 } else { CRUISE };
                let next = self.way_to(id, dest);
                let s = &self.ships[i];
                let heading = safe_norm(next - s.pos, s.facing);
                // Gather less way when nearly there, so as not to overshoot.
                let slow = if last { (to.length() / (deck.length * 3.0)).clamp(0.25, 1.0) } else { 1.0 };
                Some(Helm { heading: self.avoid(id, heading), speed: pace * slow, nudge: Vec2::ZERO })
            }
            Order::Attack { target, board } => {
                if !self.ships[target as usize].in_the_fight() {
                    self.next_order(id);
                    return self.steer(id);
                }
                Some(self.engage(id, target, board))
            }
        }
    }

    /// Steers to fight a ship.
    fn engage(&mut self, id: ShipId, target: ShipId, board: bool) -> Helm {
        let side = self.ships[id as usize].side as usize;
        let (s, t) = (&self.ships[id as usize], &self.ships[target as usize]);
        // What can't be seen is looked for where it was last.
        let seen = self.visible[side][target as usize];
        let at = if seen { t.pos } else { self.last_seen[side][target as usize].unwrap_or(t.pos) };
        let moving = if seen { t.velocity() } else { Vec2::ZERO };
        let hard = s.row_hard;
        let to = at - s.pos;
        let dist = to.length();
        let deck = self.deck_of(id);
        let reach = self.lib.rules.bow_range;
        let pace = if hard { 1.0 } else { CRUISE };
        if board {
            let fast = self.def_of(id).speed * pace;
            let ahead = at + moving * (dist / fast.max(0.5)).min(25.0);
            // The last bit is rowed for all they are worth, but not into her side.
            let near = self.gap(id, target);
            let speed = if near < 12.0 + fast * 4.0 {
                0.45
            } else if dist < 140.0 {
                1.0
            } else {
                pace
            };
            if near < 14.0 {
                // Swing round to lie side by side, and close the gap.
                let (t_facing, t_pos) = (t.facing, t.pos);
                let along = if s.facing.dot(t_facing) >= 0.0 { t_facing } else { -t_facing };
                // On whichever side she is already.
                let right = right_of(t_facing) * (s.pos - t_pos).dot(right_of(t_facing)).signum();
                let spot = t_pos + right * (deck.beam + self.deck_of(target).beam) * 0.5;
                let heading = safe_norm(along * 0.8 + safe_norm(spot - s.pos, along) * 0.6, along);
                return Helm { heading, speed: 0.35, nudge: (spot - s.pos).clamp_length_max(1.3) };
            }
            let next = if dist > 160.0 { self.way_to(id, ahead) } else { ahead };
            let s = &self.ships[id as usize];
            let heading = safe_norm(next - s.pos, s.facing);
            return Helm { heading: self.avoid_but(id, heading, Some(target)), speed, nudge: Vec2::ZERO };
        }
        // With guns over the bow she keeps her head to the enemy, others show the side.
        // Boats full of hōroku go in close until they have thrown them all.
        let men = self.men[s.men.start as usize..s.men.end as usize].iter();
        let bombs = men.filter(|m| m.fit() && m.on == id && m.bombs > 0).count();
        let thrower = bombs * 4 > s.crew as usize;
        let sides = (deck.beam + self.deck_of(target).beam) * 0.5;
        let (best, far) = if thrower {
            (self.lib.rules.bomb_range * 0.65 + sides, self.lib.rules.bomb_range + sides)
        } else {
            (reach * 0.60, reach * 0.85)
        };
        if dist > far || !seen {
            let next = self.way_to(id, at + moving * 10.0);
            let s = &self.ships[id as usize];
            let heading = safe_norm(next - s.pos, s.facing);
            return Helm { heading: self.avoid(id, heading), speed: pace, nudge: Vec2::ZERO };
        }
        let line = safe_norm(to, s.facing);
        let abeam = if s.facing.dot(right_of(line)) >= 0.0 { right_of(line) } else { -right_of(line) };
        let lean = ((dist - best) / best).clamp(-0.8, 0.8);
        let heading = safe_norm(abeam + line * lean, abeam);
        let speed = (0.25 + moving.length() / self.def_of(id).speed.max(0.1) * 0.8).min(pace);
        Helm { heading: self.avoid(id, heading), speed, nudge: Vec2::ZERO }
    }

    /// Runs for the edge of the map it came from.
    fn flee(&mut self, id: ShipId) -> Helm {
        let s = &self.ships[id as usize];
        let home = if s.side == 0 { 0.0 } else { self.sea.size.y };
        let threat = self
            .ships
            .iter()
            .filter(|o| o.side != s.side && o.active())
            .min_by(|a, b| a.pos.distance_squared(s.pos).total_cmp(&b.pos.distance_squared(s.pos)));
        let mut x = s.pos.x;
        if let Some(t) = threat {
            x += safe_norm(s.pos - t.pos, Vec2::ZERO).x * 150.0;
        }
        let goal = Vec2::new(x.clamp(20.0, self.sea.size.x - 20.0), home);
        if self.grappled(id) {
            return Helm { heading: s.facing, speed: 0.0, nudge: Vec2::ZERO };
        }
        // Past the last point of the way there is only the open sea.
        let near = (s.pos.y - home).abs() < 60.0;
        let next = if near { Vec2::new(s.pos.x, home * 3.0 - self.sea.size.y) } else { self.way_to(id, goal) };
        let s = &self.ships[id as usize];
        let heading = safe_norm(next - s.pos, s.facing);
        Helm { heading: self.avoid(id, heading), speed: 1.0, nudge: Vec2::ZERO }
    }

    /// The next point on the way to `dest`.
    fn way_to(&mut self, id: ShipId, dest: Vec2) -> Vec2 {
        let deck = self.deck_of(id);
        let (need, width, long) = (deck.draught + 0.8, deck.beam * 0.5 + 3.0, deck.length);
        let s = &mut self.ships[id as usize];
        s.path_age = s.path_age.saturating_add(1);
        let stale = s.path.is_empty() || s.path_goal.distance(dest) > 25.0 || s.path_age > 200;
        if stale {
            let from = s.pos;
            let path = route::find(&self.sea, from, dest, need, width);
            let s = &mut self.ships[id as usize];
            (s.path, s.path_goal, s.path_age) = (path, dest, id % 20);
        }
        let s = &mut self.ships[id as usize];
        while s.path.len() > 1 && s.path[0].distance(s.pos) < long * 0.6 + 8.0 {
            s.path.remove(0);
        }
        s.path.first().copied().unwrap_or(dest)
    }

    fn avoid(&self, id: ShipId, heading: Vec2) -> Vec2 {
        self.avoid_but(id, heading, None)
    }

    /// The heading nearest to the wanted one that runs into neither land nor a
    /// ship, apart from the one she means to meet.
    fn avoid_but(&self, id: ShipId, heading: Vec2, but: Option<ShipId>) -> Vec2 {
        let (s, deck) = (&self.ships[id as usize], self.deck_of(id));
        let speed = self.def_of(id).speed;
        let look = deck.length * 1.1 + 22.0;
        let danger = |h: Vec2| {
            let mut sum: f32 = 0.0;
            for k in 1..=3 {
                let p = s.pos + h * look * k as f32 / 3.0;
                if self.sea.inside(p) && self.sea.depth_at(p) < deck.draught + 0.6 {
                    sum += 3.0;
                }
            }
            for o in self.ships.iter().filter(|o| o.id != id && Some(o.id) != but && o.afloat()) {
                let to = o.pos - s.pos;
                let other = self.deck_of(o.id);
                let room = (deck.beam + other.beam) * 0.5 + other.length * 0.30 + 7.0;
                if to.length_squared() > (look + 60.0) * (look + 60.0) {
                    continue;
                }
                // Closest approach within the next half minute.
                let rel = o.velocity() - h * speed * CRUISE;
                let t = (-to.dot(rel) / rel.length_squared().max(0.05)).clamp(0.0, 28.0);
                let miss = (to + rel * t).length();
                if miss < room {
                    sum += (1.0 - miss / room) * (1.0 - t / 40.0) * 2.0;
                }
            }
            sum
        };
        let mut best = (danger(heading), heading);
        if best.0 < 0.05 {
            return heading;
        }
        // To starboard first, as is the custom.
        for deg in [15.0f32, -15.0, 30.0, -30.0, 50.0, -50.0, 75.0, -75.0, 110.0, -110.0] {
            let a = -deg.to_radians();
            let h = Vec2::new(a.cos(), a.sin()).rotate(heading);
            let d = danger(h) + deg.abs() / 180.0;
            if d < best.0 {
                best = (d, h);
            }
        }
        best.1
    }

    /// Moves a ship through the water, and with it.
    fn sail(&mut self, id: ShipId, helm: Option<Helm>) {
        let i = id as usize;
        if !self.ships[i].afloat() {
            return;
        }
        let time = self.time_s();
        let def = self.def_of(id).clone();
        let deck = self.deck_of(id).clone();
        let current = self.sea.current_at(self.ships[i].pos, time);
        let wind = self.sea.wind;
        let s = &mut self.ships[i];
        let (mut thrust, mut nudge, mut heading) = (0.0, Vec2::ZERO, s.facing);
        if let Some(h) = helm {
            (thrust, nudge, heading) = (h.speed, h.nudge, h.heading);
        }
        // Rowers: fewer hands, broken oars and tired arms.
        let hands = (s.rowers / s.rowers_max * 1.4).min(1.0) * s.oars;
        let force = thrust.abs().min(1.0);
        let over = (force - CRUISE) / (1.0 - CRUISE);
        s.stamina = if over > 0.02 {
            s.stamina - over * DT / def.stamina
        } else {
            // At a cruising pace they hold their own; at rest they recover.
            s.stamina + DT * (CRUISE - force).max(0.04) / 260.0
        }
        .clamp(0.0, 1.0);
        // Spent, they can't do much more than cruise.
        let limit = CRUISE * 0.8 + (1.0 - CRUISE * 0.8) * (s.stamina * 4.0).min(1.0);
        let wounded = 0.55 + 0.45 * (s.hull / s.hull_max).clamp(0.0, 1.0);
        let row = thrust.clamp(-0.4, 1.0).min(limit) * def.speed * hands * wounded;
        s.stroke = if helm.is_some() { (force.max(nudge.length() * 0.25) * hands).min(1.0) } else { 0.0 };
        // The sail takes a while to go up or down.
        let want = if s.sail && s.in_the_fight() { 1.0 } else { 0.0 };
        s.sail_up += (want - s.sail_up).clamp(-DT / 8.0, DT / 14.0);
        let breeze = wind.length();
        let astern = s.facing.dot(safe_norm(wind, Vec2::ZERO));
        // A square sail: best from behind, useless from ahead of the beam.
        let push = if thrust > 0.05 || s.spirit == Spirit::Fleeing {
            ((astern + 0.25) / 1.25).max(0.0) * breeze * def.sail_speed * s.sail_up
        } else {
            0.0
        };
        // Against the wind the mast and sail only hold her back.
        let drag = (-astern).max(0.0) * breeze * (0.12 + 0.35 * s.sail_up);
        // Oars and sail don't simply add up.
        let ahead = (row.max(0.0).powi(2) + push * push).sqrt() * (1.0 - 0.3 * drag) + row.min(0.0);
        let on_beam = right_of(s.facing).dot(wind) * 0.10 * (1.0 + 2.0 * s.sail_up);
        let local = world_to_local(nudge * hands, s.facing);
        let goal = Vec2::new(ahead + local.y, local.x + on_beam);
        // The hull resists the water sideways much more than lengthwise.
        let ease = |gather: f32| 1.0 - (-DT / gather).exp();
        s.way.x += (goal.x - s.way.x) * ease(def.gather * if goal.x.abs() < s.way.x.abs() { 1.3 } else { 1.0 });
        s.way.y += (goal.y - s.way.y) * ease(2.5);
        // Rudder needs way on the ship; the sculls can turn her on the spot, slowly.
        let bite = 0.38 + 0.62 * (s.way.x.abs() / (def.speed * CRUISE)).min(1.0);
        let most = def.turn.to_radians() * bite * hands.max(0.25);
        let off = s.facing.angle_to(heading);
        let want = if helm.is_some() { (off * 0.6).clamp(-most, most) } else { 0.0 };
        s.yaw += (want - s.yaw) * ease(1.6);
        s.facing = Vec2::from_angle(s.yaw * DT).rotate(s.facing).normalize();
        let before = s.pos;
        s.pos += (s.velocity() + current) * DT;
        // Bow, middle and stern must float.
        let ends = [s.pos + s.facing * deck.length * 0.42, s.pos, s.pos - s.facing * deck.length * 0.42];
        let sea = &self.sea;
        let shallow = ends.into_iter().find(|&p| sea.inside(p) && sea.depth_at(p) < deck.draught * 0.95);
        if let Some(p) = shallow {
            // Slides back towards deeper water, a little at a time.
            let e = 14.0;
            let slope = Vec2::new(
                sea.depth_at(p + Vec2::X * e) - sea.depth_at(p - Vec2::X * e),
                sea.depth_at(p + Vec2::Y * e) - sea.depth_at(p - Vec2::Y * e),
            );
            s.pos = before + safe_norm(slope, s.pos - p) * 0.35 * DT;
            let hit = s.way.length();
            s.way *= 0.90;
            if !s.aground {
                s.aground = true;
                s.hull -= s.hull_max * 0.012 * hit * hit;
                self.events.push(NavalEvent::Aground { ship: id });
            }
        } else {
            s.aground = false;
        }
        let fleeing = s.spirit == Spirit::Fleeing || s.fate != Fate::Afloat;
        let out = !self.sea.inside(s.pos);
        if out && !fleeing {
            s.pos = self.sea.clamp_inside(s.pos);
        } else if out && s.fate == Fate::Afloat {
            s.fate = Fate::Escaped;
            self.events.push(NavalEvent::Escaped { ship: id });
            self.leave(id);
        }
    }

    /// Pushes ships apart that touch, and breaks what breaks.
    fn collide(&mut self) {
        let n = self.ships.len() as ShipId;
        for a in 0..n {
            for b in a + 1..n {
                if !self.ships[a as usize].afloat() || !self.ships[b as usize].afloat() {
                    continue;
                }
                let long = (self.deck_of(a).length + self.deck_of(b).length) * 0.5;
                if self.ships[a as usize].pos.distance_squared(self.ships[b as usize].pos) > long * long {
                    continue;
                }
                let gap = self.gap(a, b);
                if gap >= 0.0 {
                    continue;
                }
                let (p, q) = self.nearest_points(a, b);
                let (sa, sb) = (&self.ships[a as usize], &self.ships[b as usize]);
                let normal = safe_norm(q - p, safe_norm(sb.pos - sa.pos, Vec2::X));
                let mass = [a, b].map(|k| self.def_of(k).mass);
                let share = mass[1] / (mass[0] + mass[1]);
                let closing = (sa.velocity() - sb.velocity()).dot(normal);
                // Is it the bow that strikes?
                let bows = [sa.facing.dot(normal) > 0.6, sb.facing.dot(-normal) > 0.6];
                let contact = (p + q) * 0.5;
                let push = (-gap).min(1.0) * 0.35;
                self.ships[a as usize].pos -= normal * push * share;
                self.ships[b as usize].pos += normal * push * (1.0 - share);
                if closing <= 0.02 {
                    continue;
                }
                let kick = |s: &mut Ship, dv: Vec2| {
                    let v = s.velocity() + dv;
                    let l = world_to_local(v, s.facing);
                    s.way = Vec2::new(l.y, l.x);
                };
                kick(&mut self.ships[a as usize], -normal * closing * share);
                kick(&mut self.ships[b as usize], normal * closing * (1.0 - share));
                // The blow turns whoever is not struck in the middle.
                for (k, dir, part) in [(a, -normal, share), (b, normal, 1.0 - share)] {
                    let s = &mut self.ships[k as usize];
                    let arm = (contact - s.pos).perp_dot(dir) / 40.0;
                    s.yaw = (s.yaw + arm * closing * part * 0.05).clamp(-0.25, 0.25);
                }
                if closing < 0.9 {
                    continue;
                }
                let joint = mass[0] * mass[1] / (mass[0] + mass[1]);
                let force = self.lib.rules.ram * joint * closing * closing;
                for (k, other) in [(0, 1), (1, 0)] {
                    let id = [a, b][k];
                    let tough = 1.0 - self.def_of(id).armour;
                    let s = &mut self.ships[id as usize];
                    // A bow is made to strike, a side is not.
                    let much = if bows[k] && !bows[other] { 0.25 } else { 1.0 };
                    s.hull -= force * much * tough;
                    if !bows[k] {
                        s.oars = (s.oars - 0.035 * closing).max(0.35);
                    }
                    s.shock += (force * much / s.hull_max * 60.0).min(12.0);
                }
                if closing > 1.6 {
                    let (by, ship) = if bows[0] { (a, b) } else { (b, a) };
                    if self.ships[a as usize].side != self.ships[b as usize].side {
                        self.events.push(NavalEvent::Rammed { by, ship, force });
                    }
                }
            }
        }
    }

    /// Her men are out of the battle with her.
    pub(crate) fn leave(&mut self, id: ShipId) {
        self.grapples.retain(|g| g.other(id).is_none());
        let at = self.ships[id as usize].pos;
        for m in self.men.iter_mut().filter(|m| m.on == id && m.fit()) {
            (m.state, m.pos) = (ManState::Safe, at);
        }
    }
}
