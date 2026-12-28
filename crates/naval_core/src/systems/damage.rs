//! Fire, leaks, sinking, and men who fall.
use crate::battle::{NavalBattle, NavalEvent};
use crate::fleet::*;
use rand::RngExt;
use sim_base::conditions::Weather;
use sim_base::math::{safe_norm, Vec2};
use sim_base::{DT, TICK_HZ};

/// Fire that can be seen, and that needs putting out.
const ALIGHT: f32 = 0.06;
/// Seconds from the last plank's giving way until she is gone.
pub const SINKING_S: f32 = 24.0;

impl NavalBattle {
    /// How well things burn in this weather.
    pub(crate) fn dryness(&self) -> f32 {
        match self.setup.weather {
            Weather::Rain => 0.35,
            Weather::Fog => 0.8,
            _ => 1.0,
        }
    }

    pub(crate) fn kindle(&mut self, ship: ShipId, much: f32) {
        let s = &mut self.ships[ship as usize];
        let before = s.fire;
        s.fire = (s.fire + much).min(1.0);
        if before < ALIGHT && s.fire >= ALIGHT {
            self.events.push(NavalEvent::OnFire { ship });
        }
    }

    pub(crate) fn wound(&mut self, m: ManId, much: f32, by: Option<ShipId>) {
        let man = &mut self.men[m as usize];
        if !man.fit() {
            return;
        }
        man.hp -= much;
        if man.hp > 0.0 {
            return;
        }
        let (on, home, side, pos) = (man.on, man.home, man.side, man.pos);
        // Those at the rail may go over it.
        let deck = self.deck_of(on);
        let at_rail = pos.x.abs() > deck.half - 0.7;
        let over = at_rail && self.rng.random::<f32>() < 0.4;
        self.remove(m, if over { ManState::Drowned } else { ManState::Dead });
        self.ships[home as usize].recent_losses += 1.0;
        if let Some(by) = by {
            if self.ships[by as usize].side != side {
                self.ships[by as usize].kills += 1;
            }
        }
        let at = self.man_pos(m).truncate();
        self.events.push(NavalEvent::Killed { side, pos: at, overboard: over });
    }

    /// Takes a man out of the fight. Over the side he lands in the water.
    pub(crate) fn remove(&mut self, m: ManId, state: ManState) {
        let on = self.men[m as usize].on;
        let ship = &self.ships[on as usize];
        let man = &mut self.men[m as usize];
        if matches!(state, ManState::Overboard(_) | ManState::Drowned) {
            let out = Vec2::new(man.pos.x.signum() * (self.lib.decks[ship.def].beam * 0.5 + 1.0), man.pos.y);
            man.from = ship.to_world(man.pos).extend(self.lib.decks[ship.def].deck);
            man.pos = ship.to_world(out);
        }
        (man.state, man.died_at, man.target, man.leap) = (state, self.tick, None, 0.0);
        self.decks[on as usize].retain(|&x| x != m);
        self.ships[on as usize].aboard[self.men[m as usize].side as usize] -= 1;
        let home = self.men[m as usize].home;
        self.ships[home as usize].crew -= 1;
    }

    pub(crate) fn update_damage(&mut self) {
        let rules = self.lib.rules.clone();
        let dry = self.dryness();
        for i in 0..self.ships.len() {
            let id = i as ShipId;
            if !self.ships[i].afloat() {
                continue;
            }
            if let Fate::Sinking(since) = self.ships[i].fate {
                self.go_down(id, since);
                continue;
            }
            let def = self.def_of(id).clone();
            let s = &mut self.ships[i];
            s.recent_losses = (s.recent_losses - s.recent_losses * DT / 12.0).max(0.0);
            s.shock = (s.shock - s.shock * DT / 9.0).max(0.0);
            s.drum_cooldown = (s.drum_cooldown - DT).max(0.0);
            s.heartened = (s.heartened - DT).max(0.0);
            // Everybody who isn't fighting for his life carries water.
            let side = s.side as usize;
            let hands = if s.aboard[1 - side] > 0 {
                0.15
            } else {
                (s.aboard[side] as f32 + s.rowers * 0.6) / (s.crew_max as f32 + s.rowers_max * 0.6)
            };
            if s.fire > 0.0 {
                let before = s.fire;
                s.fire += (rules.fire_spread * def.burns * dry * s.fire * (1.0 - s.fire)
                    - rules.fire_douse * hands.min(1.0) * (1.0 - 0.75 * s.fire))
                    * DT;
                s.fire = s.fire.clamp(0.0, 1.0);
                if before >= ALIGHT && s.fire < ALIGHT {
                    self.events.push(NavalEvent::FireOut { ship: id });
                }
                let f = s.fire;
                s.hull -= s.hull_max * rules.fire_hull * f * f * DT;
                if f > 0.3 {
                    s.oars = (s.oars - 0.006 * f * DT).max(0.3);
                    s.sail_up = s.sail_up.min(1.3 - f);
                    // Men who can't get out of its way.
                    let n = self.decks[i].len();
                    if n > 0 && self.rng.random::<f32>() < f * f * n as f32 * 0.010 * DT {
                        let m = self.decks[i][self.rng.random_range(0..n)];
                        self.wound(m, 200.0, None);
                    }
                    // Sparks fly across to whoever lies alongside.
                    if f > 0.45 && self.tick.is_multiple_of(TICK_HZ as u64) {
                        for o in 0..self.ships.len() as ShipId {
                            if o != id
                                && self.ships[o as usize].afloat()
                                && self.ships[o as usize].pos.distance(self.ships[i].pos) < 45.0
                                && self.gap(id, o) < 4.0
                            {
                                let much = 0.022 * f * self.def_of(o).burns * dry;
                                self.kindle(o, much);
                            }
                        }
                    }
                }
            }
            // Below a third of her strength water comes in faster than few hands bail it.
            let s = &mut self.ships[i];
            if s.hull < s.hull_max * 0.33 {
                s.hull -= s.hull_max * 0.0022 * (1.15 - hands.min(1.0)) * DT;
            }
            if s.hull <= 0.0 {
                s.hull = 0.0;
                let was = s.fate;
                s.fate = Fate::Sinking(self.tick);
                self.events.push(NavalEvent::Sinking { ship: id });
                if was == Fate::Afloat {
                    self.lost(id);
                }
                self.grapples.retain(|g| g.other(id).is_none());
            }
        }
        self.swim();
    }

    /// Her last half minute: men jump, then she is gone.
    fn go_down(&mut self, id: ShipId, since: u64) {
        let age = (self.tick - since) as f32 * DT;
        let gone = age >= SINKING_S;
        for m in self.decks[id as usize].clone() {
            if gone || age > 3.0 && self.rng.random::<f32>() < DT / 5.0 {
                self.remove(m, ManState::Overboard(self.tick));
            }
        }
        if gone {
            self.ships[id as usize].fate = Fate::Sunk;
        }
    }

    /// Men in the water: friends pull them out, or their armour pulls them down.
    fn swim(&mut self) {
        if !self.tick.is_multiple_of(5) {
            return;
        }
        let time = self.time_s();
        for i in 0..self.men.len() {
            let ManState::Overboard(since) = self.men[i].state else { continue };
            let man = &self.men[i];
            let step = DT * 5.0;
            let near = self
                .ships
                .iter()
                .filter(|s| s.side == man.side && s.in_the_fight())
                .map(|s| (s.pos.distance(man.pos) - self.deck_of(s.id).beam * 0.5, s.pos))
                .min_by(|a, b| a.0.total_cmp(&b.0));
            let current = self.sea.current_at(man.pos, time);
            let mut go = current;
            let mut state = man.state;
            if let Some((d, at)) = near {
                if d < 9.0 {
                    state = ManState::Safe;
                } else if d < 70.0 {
                    go += safe_norm(at - man.pos, Vec2::ZERO) * 0.6;
                }
            }
            // Each man lasts his own time.
            let lasts = 35.0 + (i * 37 % 60) as f32;
            if state == man.state && (self.tick - since) as f32 * DT > lasts {
                state = ManState::Drowned;
            }
            let tick = self.tick;
            let man = &mut self.men[i];
            man.pos += go * step;
            man.facing = safe_norm(go - current, man.facing);
            if state != man.state {
                (man.state, man.died_at) = (state, tick);
            }
        }
    }

    /// Her side has lost her, one way or another.
    pub(crate) fn lost(&mut self, id: ShipId) {
        let (side, flagship, at) = (self.ships[id as usize].side, self.ships[id as usize].flagship, self.ships[id as usize].pos);
        if flagship && !self.flagship_lost[side as usize] {
            self.flagship_lost[side as usize] = true;
            self.events.push(NavalEvent::FlagshipLost { side });
        }
        for s in self.ships.iter_mut().filter(|s| s.side == side && s.id != id && s.pos.distance(at) < 220.0) {
            s.shock += 5.0;
        }
        let s = &mut self.ships[id as usize];
        s.queue.clear();
        s.order = Order::Idle;
        s.shoot_at = None;
    }
}
