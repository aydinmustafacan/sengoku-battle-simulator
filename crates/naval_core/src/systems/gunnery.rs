//! Shooting: who shoots at what, how it flies, and what it hits.
use crate::battle::{NavalBattle, NavalEvent};
use crate::fleet::*;
use rand::RngExt;
use sim_base::ballistics::{gauss, launch_velocity};
use sim_base::math::{dist_to_segment, right_of, safe_norm, Vec2, Vec3};
use sim_base::{DT, GRAVITY};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShotKind {
    Arrow,
    FireArrow,
    Bullet,
    /// Hōroku: a clay ball of powder on a rope.
    Bomb,
    Ball,
}

impl ShotKind {
    fn speed(self) -> f32 {
        match self {
            ShotKind::Arrow => 48.0,
            ShotKind::FireArrow => 42.0,
            ShotKind::Bullet => 190.0,
            ShotKind::Bomb => 17.0,
            ShotKind::Ball => 130.0,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Shot {
    pub pos: Vec3,
    pub vel: Vec3,
    pub kind: ShotKind,
    pub side: u8,
    pub from: ShipId,
    pub ttl: f32,
}

/// How far above the shields a shot can still hit somebody, in metres.
const TALL: f32 = 1.7;

/// How wide a man is to a missile, who crouches behind shields when he can.
const BODY: f32 = 0.33;

impl NavalBattle {
    /// Has every ship pick what to shoot at.
    pub(crate) fn choose_targets(&mut self) {
        for i in 0..self.ships.len() {
            let pick = self.pick_target(i as ShipId);
            self.ships[i].shoot_at = pick;
        }
    }

    fn pick_target(&self, id: ShipId) -> Option<ShipId> {
        let s = &self.ships[id as usize];
        if !s.active() {
            return None;
        }
        let side = s.side as usize;
        let reach = self.lib.rules.bow_range.max(if s.guns.is_empty() { 0.0 } else { self.lib.rules.cannon_range });
        let can = |t: &Ship| {
            t.in_the_fight()
                && self.visible[side][t.id as usize]
                && t.aboard[side] == 0
                && self.gap(id, t.id) < reach
                && !self.sea.hidden(s.pos, t.pos, 6.0)
        };
        if let Order::Attack { target, .. } = s.order {
            if can(&self.ships[target as usize]) {
                return Some(target);
            }
        }
        if !s.fire_at_will {
            return None;
        }
        let score = |t: &Ship| {
            let mut d = self.gap(id, t.id);
            if t.spirit == Spirit::Fleeing {
                d += 90.0;
            }
            if s.shoot_at == Some(t.id) {
                d -= 25.0;
            }
            d
        };
        self.ships.iter().filter(|t| t.side != s.side && can(t)).min_by(|a, b| score(a).total_cmp(&score(b))).map(|t| t.id)
    }

    /// Whether one of their own lies between two ships.
    fn friend_between(&self, id: ShipId, target: ShipId) -> bool {
        let (s, t) = (&self.ships[id as usize], &self.ships[target as usize]);
        self.ships.iter().any(|o| {
            o.side == s.side
                && o.id != id
                && o.id != target
                && o.afloat()
                && dist_to_segment(o.pos, s.pos, t.pos) < self.deck_of(o.id).beam
                && {
                    let along = (o.pos - s.pos).dot(t.pos - s.pos);
                    along > 0.0 && along < (t.pos - s.pos).length_squared()
                }
        })
    }

    pub(crate) fn update_gunnery(&mut self) {
        for i in 0..self.ships.len() {
            for g in &mut self.ships[i].guns {
                *g = (*g - DT).max(0.0);
            }
            let Some(target) = self.ships[i].shoot_at else { continue };
            let s = &self.ships[i];
            if !s.active() || !self.ships[target as usize].in_the_fight() || self.ships[target as usize].aboard[s.side as usize] > 0 {
                continue;
            }
            self.shoot(i as ShipId, target);
        }
        self.fly();
    }

    fn shoot(&mut self, id: ShipId, target: ShipId) {
        let rules = self.lib.rules.clone();
        let (s, t) = (self.ships[id as usize].clone(), self.ships[target as usize].clone());
        // Nobody burns what he means to take.
        let spare = matches!(s.order, Order::Attack { target: t, board: true } if t == target);
        let deck = self.deck_of(id).clone();
        let there = self.deck_of(target).clone();
        let dist = self.gap(id, target).max(0.0);
        // About to leap across, they put their bows and guns down.
        if spare && dist < 15.0 {
            return;
        }
        let blocked = self.friend_between(id, target);
        let to = s.to_local(t.pos);
        let bearing = safe_norm(to, Vec2::Y);
        let weather = self.setup.weather;
        // A small boat dances on the waves.
        let steady = 1.0 + self.sea.swell * (1.6 - deck.length / 38.0).max(0.4);
        let drift = t.velocity() + self.sea.current_at(t.pos, self.time_s());
        let victims = self.decks[target as usize].clone();
        let mut fired: Option<ShotKind> = None;
        for m in self.decks[id as usize].clone() {
            let man = &self.men[m as usize];
            if man.home != id || man.reload > 0.0 || man.target.is_some() || man.leap > 0.0 || man.speed > 0.1 && man.arm != Arm::Blade {
                continue;
            }
            let rail = deck.stations[man.station as usize].3;
            let kind = match man.arm {
                Arm::Bow if man.ammo > 0 && dist <= rules.bow_range => {
                    // Fire needs time to be lit, and rain puts it out.
                    if s.fire_arrows && !spare && weather.misfire_chance() < 0.3 {
                        ShotKind::FireArrow
                    } else {
                        ShotKind::Arrow
                    }
                }
                // Guns fire over the rail in front of them and not over their fellows' heads.
                Arm::Gun if man.ammo > 0 && dist <= rules.gun_range && !blocked && rail * bearing.x > -0.25 => ShotKind::Bullet,
                Arm::Blade if man.bombs > 0 && !spare && dist <= rules.bomb_range && !blocked => ShotKind::Bomb,
                _ => continue,
            };
            let (reload, scatter) = match kind {
                ShotKind::Arrow => (rules.bow_reload, 1.0),
                ShotKind::FireArrow => (rules.fire_arrow_reload, 1.15),
                ShotKind::Bullet => (rules.gun_reload, 0.8),
                _ => (rules.bomb_reload, 1.0),
            };
            let reload = reload * self.rng.random_range(0.85..1.25);
            if kind == ShotKind::Bullet && self.rng.random::<f32>() < weather.misfire_chance() {
                self.men[m as usize].reload = reload;
                continue;
            }
            let from = s.to_world(self.men[m as usize].pos).extend(deck.deck + 1.45);
            // At a man on deck, or anywhere on the ship.
            let aim = match kind {
                ShotKind::Bomb | ShotKind::FireArrow => {
                    Vec2::new(self.rng.random_range(-0.8..0.8) * there.half, self.rng.random_range(there.stern..there.bow))
                }
                _ if victims.is_empty() => Vec2::ZERO,
                _ => self.men[victims[self.rng.random_range(0..victims.len())] as usize].pos,
            };
            let height = there.deck + if kind == ShotKind::FireArrow { 0.3 } else { 1.1 };
            let lofted =
                matches!(kind, ShotKind::Arrow | ShotKind::FireArrow) && (blocked || dist > 45.0 && there.bulwark - there.deck > 0.5);
            if self.loose(
                id,
                kind,
                from,
                t.to_world(aim).extend(height),
                drift,
                rules.scatter * scatter * steady / weather.accuracy_factor(),
                lofted,
            ) {
                let man = &mut self.men[m as usize];
                man.reload = reload;
                man.fire_anim = 0.6;
                man.facing = safe_norm(t.pos - s.pos, man.facing);
                if kind == ShotKind::Bomb {
                    man.bombs -= 1;
                } else {
                    man.ammo -= 1;
                }
                if fired != Some(ShotKind::Bullet) {
                    fired = Some(kind);
                }
            }
        }
        if let Some(kind) = fired {
            self.events.push(NavalEvent::Fired { ship: id, kind, pos: s.pos.extend(deck.deck + 1.4) });
        }
        // The heavy guns, if they bear and somebody is there to serve them.
        for g in 0..s.guns.len() {
            if s.guns[g] > 0.0 || dist > rules.cannon_range || blocked || s.boarded() || s.aboard[s.side as usize] < 4 {
                continue;
            }
            if deck.gun_facing(g).dot(bearing) < 0.86 {
                continue;
            }
            let (x, y, z) = deck.guns[g];
            let from = s.to_world(Vec2::new(x, y) + deck.gun_facing(g) * 1.6).extend(z + 0.5);
            let aim = t.to_world(Vec2::new(0.0, self.rng.random_range(-0.3..0.3) * there.length)).extend(there.deck * 0.55 + 0.2);
            if self.loose(id, ShotKind::Ball, from, aim, drift, rules.scatter * 0.9 * steady, false) {
                self.ships[id as usize].guns[g] = rules.cannon_reload * self.rng.random_range(0.9..1.15);
                self.events.push(NavalEvent::Fired { ship: id, kind: ShotKind::Ball, pos: from });
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn loose(&mut self, from_ship: ShipId, kind: ShotKind, from: Vec3, at: Vec3, drift: Vec2, scatter: f32, lofted: bool) -> bool {
        let dist = from.truncate().distance(at.truncate());
        // Lofted arrows fall steeply onto the deck behind the shields.
        let speed = if lofted { (dist * GRAVITY * 1.12).sqrt().clamp(16.0, kind.speed()) } else { kind.speed() };
        let flight = dist / speed * if lofted { 1.45 } else { 1.0 };
        let fwd = safe_norm(at.truncate() - from.truncate(), Vec2::Y);
        let stray = right_of(fwd) * gauss(&mut self.rng) * scatter * dist + fwd * gauss(&mut self.rng) * scatter * dist * 1.3;
        let aim = (at.truncate() + drift * flight * 0.85 + stray).extend(at.z);
        let Some(vel) = launch_velocity(from, aim, speed, lofted || kind == ShotKind::Bomb && dist < 12.0) else { return false };
        self.shots.push(Shot { pos: from, vel, kind, side: self.ships[from_ship as usize].side, from: from_ship, ttl: 12.0 });
        true
    }

    fn fly(&mut self) {
        let mut shots = std::mem::take(&mut self.shots);
        shots.retain_mut(|p| {
            let before = p.pos;
            p.vel.z -= GRAVITY * DT;
            p.pos += p.vel * DT;
            p.ttl -= DT;
            if self.strike(p, before) {
                return false;
            }
            if p.pos.z <= 0.0 {
                let t = before.z / (before.z - p.pos.z).max(1e-4);
                self.events.push(NavalEvent::Splash { pos: before.lerp(p.pos, t).truncate(), kind: p.kind });
                return false;
            }
            p.ttl > 0.0 && self.sea.height_at(p.pos.truncate()) < p.pos.z
        });
        self.shots = shots;
    }

    /// Whether a shot hits anything on its way from `before`, and what then.
    fn strike(&mut self, p: &Shot, before: Vec3) -> bool {
        let (a, b) = (before.truncate(), p.pos.truncate());
        for i in 0..self.ships.len() as ShipId {
            let s = &self.ships[i as usize];
            // Not her own ship; a boarded ship is fought over by both sides.
            if i == p.from || !s.afloat() {
                continue;
            }
            let deck = &self.lib.decks[s.def];
            if before.z.min(p.pos.z) > deck.bulwark + TALL || dist_to_segment(s.pos, a, b) > deck.length * 0.5 {
                continue;
            }
            let n = (before.distance(p.pos) / 0.6).ceil().max(1.0) as u32;
            let (la, lb) = (s.to_local(a), s.to_local(b));
            let mut inside = deck.within(la);
            for k in 1..=n {
                let t = k as f32 / n as f32;
                let (l, z) = (la.lerp(lb, t), before.z + (p.pos.z - before.z) * t);
                if !deck.within(l) {
                    inside = false;
                    continue;
                }
                let entering = !inside;
                inside = true;
                let at = before.lerp(p.pos, t);
                if z < deck.deck {
                    self.hit_hull(i, p, at);
                    return true;
                }
                // Shields along the rail, for what comes over it low.
                if entering && z < deck.bulwark {
                    let cover = self.lib.defs[s.def].cover;
                    if p.kind != ShotKind::Ball && self.rng.random::<f32>() < cover {
                        self.hit_hull(i, p, at);
                        return true;
                    }
                }
                if deck.block_at(l) && z < deck.deck + 2.2 {
                    self.hit_hull(i, p, at);
                    return true;
                }
                if z < deck.deck + TALL {
                    let near = self.decks[i as usize].iter().copied().find(|&m| {
                        let man = &self.men[m as usize];
                        man.fit() && man.leap <= 0.0 && man.pos.distance_squared(l) < BODY * BODY
                    });
                    if let Some(m) = near {
                        self.hit_man(m, p, at);
                        return true;
                    }
                }
            }
        }
        false
    }

    fn hit_man(&mut self, m: ManId, p: &Shot, at: Vec3) {
        let r = &self.lib.rules;
        let much = match p.kind {
            ShotKind::Arrow => r.bow_damage,
            ShotKind::FireArrow => r.bow_damage * 0.7,
            ShotKind::Bullet => r.gun_damage,
            ShotKind::Ball => 400.0,
            ShotKind::Bomb => return self.explode(self.men[m as usize].on, p, at),
        } * self.rng.random_range(0.6..1.4);
        self.wound(m, much, Some(p.from));
    }

    fn hit_hull(&mut self, ship: ShipId, p: &Shot, at: Vec3) {
        let rules = &self.lib.rules;
        let armour = 1.0 - self.def_of(ship).armour;
        let burns = self.def_of(ship).burns;
        match p.kind {
            ShotKind::Bomb => return self.explode(ship, p, at),
            ShotKind::Ball => {
                let hurt = rules.cannon_hull * armour * self.rng.random_range(0.7..1.3);
                let s = &mut self.ships[ship as usize];
                s.hull -= hurt;
                s.shock += 5.0 * armour;
                // Splinters among the rowers.
                s.rowers = (s.rowers - 2.5 * armour).max(0.0);
                s.oars = (s.oars - 0.03).max(0.35);
                self.credit(p.from, ship);
            }
            ShotKind::FireArrow => {
                let much = rules.fire_arrow_ember * burns * self.dryness();
                self.kindle(ship, much);
            }
            ShotKind::Arrow | ShotKind::Bullet => {}
        }
        self.events.push(NavalEvent::HullHit { ship, pos: at, kind: p.kind });
    }

    fn explode(&mut self, ship: ShipId, p: &Shot, at: Vec3) {
        let rules = self.lib.rules.clone();
        self.events.push(NavalEvent::Explosion { pos: at });
        let l = self.ships[ship as usize].to_local(at.truncate());
        for m in self.decks[ship as usize].clone() {
            let d = self.men[m as usize].pos.distance(l);
            if d < rules.bomb_radius && self.men[m as usize].fit() {
                let much = rules.bomb_damage * (1.0 - 0.6 * d / rules.bomb_radius) * self.rng.random_range(0.5..1.3);
                self.wound(m, much, Some(p.from));
            }
        }
        let def = self.def_of(ship);
        let (hurt, ember) = (rules.bomb_hull * (1.0 - def.armour), rules.bomb_ember * def.burns * self.dryness());
        let s = &mut self.ships[ship as usize];
        s.hull -= hurt;
        s.shock += 2.5;
        self.credit(p.from, ship);
        self.kindle(ship, ember);
    }

    /// Notes who sank a ship, if that did.
    fn credit(&mut self, by: ShipId, ship: ShipId) {
        if self.ships[ship as usize].hull <= 0.0 && self.ships[ship as usize].in_the_fight() {
            self.ships[by as usize].prizes += 1;
        }
    }
}
