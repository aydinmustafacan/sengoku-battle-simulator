//! Hooks and ropes, men who leap from ship to ship, and the fight on deck.
use crate::battle::{Grapple, NavalBattle, NavalEvent};
use crate::defs::DeckPlan;
use crate::fleet::*;
use rand::RngExt;
use sim_base::math::{right_of, safe_norm, world_to_local, Vec2};
use sim_base::DT;

/// How near two ships must be to throw hooks, and how slowly they may pass, in m and m/s.
const HOOK_GAP: f32 = 3.2;
const HOOK_SPEED: f32 = 1.9;
/// Seconds before the ropes hold and anyone dares to jump.
const HOLD_S: f32 = 2.5;
/// Seconds a leap takes on the level.
pub const LEAP_S: f32 = 0.8;
const REACH: f32 = 1.7;
/// Walking and running on deck.
const RUN: f32 = 2.6;

/// Where to walk to get from `p` to `t` round whatever stands on deck.
fn way_on_deck(deck: &DeckPlan, p: Vec2, t: Vec2) -> Vec2 {
    const AROUND: f32 = 0.3;
    let crosses = |a: Vec2, b: Vec2, k: &(f32, f32, f32, f32)| {
        // Slab test, a little inside so that walking along the wall is fine.
        let (lo, hi) = (Vec2::new(k.0, k.1) + 0.05, Vec2::new(k.2, k.3) - 0.05);
        let d = b - a;
        let (mut t0, mut t1) = (0.0f32, 1.0f32);
        for axis in 0..2 {
            if d[axis].abs() < 1e-5 {
                if a[axis] <= lo[axis] || a[axis] >= hi[axis] {
                    return false;
                }
                continue;
            }
            let (u, v) = ((lo[axis] - a[axis]) / d[axis], (hi[axis] - a[axis]) / d[axis]);
            t0 = t0.max(u.min(v));
            t1 = t1.min(u.max(v));
        }
        t0 < t1
    };
    let Some(k) = deck.blocks.iter().find(|k| crosses(p, t, k)) else { return t };
    let corners = [(k.0 - AROUND, k.1 - AROUND), (k.2 + AROUND, k.1 - AROUND), (k.2 + AROUND, k.3 + AROUND), (k.0 - AROUND, k.3 + AROUND)];
    let clear = corners.map(|(x, y)| Vec2::new(x, y)).into_iter().filter(|&c| c.distance_squared(p) > 0.02 && !crosses(p, c, k));
    clear.min_by(|a, b| (p.distance(*a) + a.distance(t)).total_cmp(&(p.distance(*b) + b.distance(t)))).unwrap_or(t)
}

impl NavalBattle {
    pub(crate) fn cut_loose(&mut self, id: ShipId) {
        // Nobody hacks at ropes with a sword at his own throat.
        if self.ships[id as usize].boarded() || !self.grappled(id) {
            return;
        }
        self.grapples.retain(|g| g.other(id).is_none());
        self.events.push(NavalEvent::CutLoose { ship: id });
        let s = &mut self.ships[id as usize];
        if let Order::Attack { board: true, .. } = s.order {
            s.order = Order::Idle;
            (s.post, s.post_facing) = (s.pos, s.facing);
        }
    }

    /// Whether `id` wants her men on `other`.
    fn boards(&self, id: ShipId, other: ShipId) -> bool {
        let s = &self.ships[id as usize];
        let t = &self.ships[other as usize];
        s.active() && s.side != t.side && t.in_the_fight() && matches!(s.order, Order::Attack { target, board: true } if target == other)
    }

    pub(crate) fn update_grapples(&mut self) {
        // Throwing hooks.
        for i in 0..self.ships.len() as ShipId {
            let Order::Attack { target, board: true } = self.ships[i as usize].order else { continue };
            if !self.boards(i, target) || self.grapples.iter().any(|g| g.other(i) == Some(target)) {
                continue;
            }
            let (s, t) = (&self.ships[i as usize], &self.ships[target as usize]);
            if s.pos.distance(t.pos) > 60.0 || self.gap(i, target) > HOOK_GAP || (s.velocity() - t.velocity()).length() > HOOK_SPEED {
                continue;
            }
            // It takes a few throws.
            if s.aboard[s.side as usize] > 0 && self.rng.random::<f32>() < DT / 1.5 {
                self.grapples.push(Grapple { by: i, to: target, since: self.tick });
                self.events.push(NavalEvent::Grappled { by: i, ship: target });
            }
        }
        // Ropes pull ships together and end up holding them side by side.
        for k in 0..self.grapples.len() {
            let g = self.grapples[k];
            let (p, q) = self.nearest_points(g.by, g.to);
            let gap = self.gap(g.by, g.to);
            let normal = safe_norm(q - p, Vec2::X);
            let mass = [g.by, g.to].map(|x| self.def_of(x).mass);
            let share = mass[1] / (mass[0] + mass[1]);
            let (a, b) = (&self.ships[g.by as usize], &self.ships[g.to as usize]);
            let (va, vb) = (a.velocity(), b.velocity());
            let mean = va * (1.0 - share) + vb * share;
            let pull = (gap - 0.4).clamp(-0.5, 1.2) * 0.5;
            let along = if a.facing.dot(b.facing) >= 0.0 { b.facing } else { -b.facing };
            let turn = a.facing.angle_to(along);
            for (id, v, dir, part, turn) in [(g.by, va, normal, share, turn), (g.to, vb, -normal, 1.0 - share, -turn)] {
                let s = &mut self.ships[id as usize];
                let v = v + (mean + dir * pull * part - v) * (DT / 0.8);
                let l = world_to_local(v, s.facing);
                s.way = Vec2::new(l.y, l.x);
                s.yaw += (turn * 0.12 * part - s.yaw) * (DT / 1.0);
            }
        }
        // Torn or cast off.
        let (ships, tick) = (&self.ships, self.tick);
        let gaps: Vec<f32> = self.grapples.iter().map(|g| self.gap(g.by, g.to)).collect();
        let away: Vec<bool> = self.grapples.iter().map(|g| self.has_men_over(g)).collect();
        let wants: Vec<bool> = self.grapples.iter().map(|g| self.boards(g.by, g.to) || self.boards(g.to, g.by)).collect();
        let mut k = 0;
        self.grapples.retain(|g| {
            let keep = gaps[k] < 9.0
                && [g.by, g.to].iter().all(|&s| ships[s as usize].afloat() && !matches!(ships[s as usize].fate, Fate::Sinking(_)))
                // Once she is taken and everyone is back, on to the next.
                && (away[k] || wants[k] || tick < g.since + 40);
            k += 1;
            keep
        });
    }

    fn has_men_over(&self, g: &Grapple) -> bool {
        [(g.by, g.to), (g.to, g.by)].iter().any(|&(a, b)| self.decks[b as usize].iter().any(|&m| self.men[m as usize].home == a))
    }

    pub(crate) fn update_men(&mut self) {
        for g in self.grapples.clone() {
            if (self.tick - g.since) as f32 * DT >= HOLD_S {
                self.cross(g.by, g.to);
                self.cross(g.to, g.by);
            }
        }
        for i in 0..self.ships.len() {
            if self.ships[i].afloat() {
                self.fight_on(i as ShipId);
            }
        }
        for i in 0..self.ships.len() as ShipId {
            self.settle(i);
        }
    }

    /// Lets men jump from one ship to the other.
    fn cross(&mut self, from: ShipId, to: ShipId) {
        if self.gap(from, to) > 2.6 {
            return;
        }
        let up = self.deck_of(to).deck - self.deck_of(from).deck;
        // Climbing a high side takes time, and only a few get up it at once.
        let climb = 1.0 + up.max(0.0) * 0.45;
        let attack = self.boards(from, to) && self.ships[to as usize].in_the_fight();
        let (p, q) = self.nearest_points(from, to);
        let here = self.ships[from as usize].to_local(q);
        let there = self.ships[to as usize].to_local(p);
        let aboard = self.ships[from as usize].aboard;
        let mut jump: Vec<(f32, ManId)> = vec![];
        for &m in &self.decks[from as usize] {
            let man = &self.men[m as usize];
            if man.leap > 0.0 {
                continue;
            }
            // First the foes on this deck.
            if aboard[1 - man.side as usize] > 0 {
                continue;
            }
            let home = man.home == to && !attack;
            let assault = attack && man.home == from && man.arm == Arm::Blade;
            // Those who came over stay until the ship is taken.
            let done = !self.ships[from as usize].in_the_fight() || self.ships[from as usize].side == man.side;
            if assault || home && done {
                jump.push((man.pos.distance_squared(here), m));
            }
        }
        jump.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let rate = 11.0 / climb * DT;
        let n = rate as usize + usize::from(self.rng.random::<f32>() < rate.fract());
        let first = attack && self.ships[to as usize].aboard[self.ships[from as usize].side as usize] == 0;
        for &(_, m) in jump.iter().take(n) {
            let start = self.man_pos(m);
            let spread = self.rng.random_range(-4.0..4.0);
            let (deck, facing) = (self.deck_of(to), self.ships[to as usize].facing);
            // Over the rail that is nearest to the other ship.
            let mut land = Vec2::new(there.x.clamp(-deck.half, deck.half), there.y + spread);
            if there.x.abs() > deck.half * 0.3 {
                land.x = there.x.signum() * (deck.half - 0.3);
            }
            let land = deck.stand(land);
            let man = &mut self.men[m as usize];
            (man.on, man.pos, man.from, man.leap, man.target) = (to, land, start, LEAP_S * climb, None);
            man.facing = safe_norm(self.ships[to as usize].to_world(land) - start.truncate(), facing);
            let side = man.side as usize;
            self.decks[from as usize].retain(|&x| x != m);
            self.decks[to as usize].push(m);
            self.ships[from as usize].aboard[side] -= 1;
            self.ships[to as usize].aboard[side] += 1;
        }
        if first && n > 0 && !jump.is_empty() {
            self.events.push(NavalEvent::Boarded { by: from, ship: to });
            self.ships[to as usize].shock += 4.0;
        }
    }

    /// Everybody on one deck: fights if there are foes, else goes to his place.
    fn fight_on(&mut self, id: ShipId) {
        let deck = self.deck_of(id).clone();
        let facing = self.ships[id as usize].facing;
        let both = self.ships[id as usize].aboard.iter().all(|&n| n > 0);
        let rules = self.lib.rules.clone();
        let all = self.decks[id as usize].clone();
        for (k, &m) in all.iter().enumerate() {
            let man = &mut self.men[m as usize];
            man.reload = (man.reload - DT).max(0.0);
            man.attack_anim = (man.attack_anim - DT).max(0.0);
            man.fire_anim = (man.fire_anim - DT).max(0.0);
            man.speed = 0.0;
            if man.leap > 0.0 {
                man.leap = (man.leap - DT).max(0.0);
                continue;
            }
            if !man.fit() {
                continue;
            }
            let man = &self.men[m as usize];
            let mut goal = None;
            let mut foe = None;
            if both {
                // Nobody reaches a man in the air.
                let valid = |t: ManId| self.men[t as usize].fit() && self.men[t as usize].on == id && self.men[t as usize].leap <= 0.0;
                // Looks round now and then for someone nearer.
                let keep = man.target.filter(|&t| valid(t) && !(self.tick + m as u64).is_multiple_of(8));
                foe = keep.or_else(|| {
                    let near = |t: &ManId| self.men[*t as usize].pos.distance_squared(man.pos);
                    all.iter()
                        .copied()
                        .filter(|&t| self.men[t as usize].side != man.side && valid(t))
                        .min_by(|a, b| near(a).total_cmp(&near(b)).then(a.cmp(b)))
                });
                if let Some(t) = foe {
                    let at = self.men[t as usize].pos;
                    if man.pos.distance(at) > REACH * 0.75 {
                        goal = Some(at);
                    }
                }
            } else if man.home == id {
                let s = deck.stations[man.station as usize];
                let place = Vec2::new(s.0, s.1);
                if place.distance_squared(man.pos) > 0.04 {
                    goal = Some(place);
                }
            }
            let mut pos = man.pos;
            let mut speed = 0.0;
            let mut look = man.facing;
            if let Some(goal) = goal {
                let to = way_on_deck(&deck, pos, goal) - pos;
                let step = to.clamp_length_max(RUN * if both { 1.0 } else { 0.6 } * DT);
                pos = deck.stand(pos + step);
                speed = step.length() / DT;
                look = Vec2::new(to.x, to.y).try_normalize().map_or(look, |l| sim_base::math::local_to_world(l, facing));
            } else if !both {
                // At his place he looks to the enemy, or out over the rail.
                let rail = if man.home == id { deck.stations[man.station as usize].3 } else { 0.0 };
                let out = if rail == 0.0 { facing } else { right_of(facing) * rail };
                look = match self.ships[id as usize].shoot_at {
                    Some(t) if man.home == id => safe_norm(self.ships[t as usize].pos - self.ships[id as usize].pos, out),
                    _ => out,
                };
            }
            if both {
                // Keeps a little room.
                for &o in all.iter().skip(k + 1).chain(all.iter().take(k)) {
                    let d = pos - self.men[o as usize].pos;
                    let l = d.length_squared();
                    if l < 0.49 && l > 1e-6 {
                        pos += d / l.sqrt() * (0.7 - l.sqrt()) * 0.25;
                    }
                }
                pos = deck.stand(pos);
            }
            let man = &mut self.men[m as usize];
            (man.pos, man.speed, man.facing, man.target) = (pos, speed, look, foe);
            let Some(t) = foe else { continue };
            let at = self.men[t as usize].pos;
            if pos.distance(at) > REACH || self.men[m as usize].reload > 0.0 {
                continue;
            }
            // A blow. Archers and gunners have only their short swords.
            let skill = |a: Arm| if a == Arm::Blade { 1.0 } else { 0.35 };
            let (mine, theirs) = (skill(self.men[m as usize].arm), skill(self.men[t as usize].arm));
            let brave = |s: &Ship| 0.75 + 0.35 * (s.morale / 80.0).clamp(0.0, 1.0);
            let heart = brave(&self.ships[self.men[m as usize].home as usize]);
            let much = rules.blade_damage * mine / (0.5 + 0.5 * theirs) * heart * self.rng.random_range(0.2..1.8);
            let wait = rules.blade_interval * self.rng.random_range(0.75..1.3);
            let man = &mut self.men[m as usize];
            (man.reload, man.attack_anim) = (wait, 0.7);
            man.swings += 1;
            man.facing = sim_base::math::local_to_world(safe_norm(at - pos, Vec2::Y), facing);
            let home = man.home;
            // Pushed over the rail alive.
            let victim = &self.men[t as usize];
            if victim.pos.x.abs() > deck.half - 0.5 && self.rng.random::<f32>() < 0.05 {
                let (side, on) = (victim.side, victim.home);
                self.remove(t, ManState::Overboard(self.tick));
                self.ships[on as usize].recent_losses += 1.0;
                self.ships[home as usize].kills += 1;
                let pos = self.men[t as usize].pos;
                self.events.push(NavalEvent::Killed { side, pos, overboard: true });
            } else {
                self.wound(t, much, Some(home));
            }
        }
    }

    /// Has a ship changed hands, or nobody left?
    fn settle(&mut self, id: ShipId) {
        let s = &self.ships[id as usize];
        if s.fate != Fate::Afloat || s.aboard[s.side as usize] > 0 {
            return;
        }
        let foes = s.aboard[1 - s.side as usize];
        if foes > 0 {
            let by = 1 - s.side;
            self.ships[id as usize].fate = Fate::Taken(by);
            self.ships[id as usize].sail = false;
            self.events.push(NavalEvent::Taken { ship: id, by });
            // The ship with the most men on her has the honour.
            let mut homes = vec![0; self.ships.len()];
            for &m in &self.decks[id as usize] {
                homes[self.men[m as usize].home as usize] += 1;
            }
            if let Some(best) = (0..homes.len()).max_by_key(|&h| (homes[h], std::cmp::Reverse(h))) {
                self.ships[best].prizes += 1;
                self.ships[best].shock = 0.0;
                self.ships[best].heartened = 25.0;
            }
            self.lost(id);
        } else if s.crew == 0 {
            self.ships[id as usize].fate = Fate::Adrift;
            self.lost(id);
        }
    }
}
