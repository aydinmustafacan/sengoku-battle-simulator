//! What crews see, and what they think of it.
use crate::battle::{NavalBattle, NavalEvent};
use crate::fleet::*;
use sim_base::math::Vec2;
use sim_base::{DT, SLOW_TICKS};

/// How far the admiral's presence is felt, and his drum heard.
pub const PRESENCE: f32 = 260.0;
const DRUM_LASTS: f32 = 30.0;
const DRUM_WAIT: f32 = 90.0;

impl NavalBattle {
    /// How far one can see in this weather and light, as a share.
    fn sight_share(&self) -> f32 {
        self.setup.weather.sight_factor() * self.setup.time_of_day.sight_factor()
    }

    pub(crate) fn update_visibility(&mut self) {
        let share = self.sight_share();
        for side in 0..2u8 {
            for t in 0..self.ships.len() {
                let ship = &self.ships[t];
                let seen = ship.side == side
                    || !ship.in_the_fight()
                    || self.ships.iter().filter(|s| s.side == side && s.in_the_fight()).any(|s| {
                        // A ship on fire is seen from afar.
                        let far = self.def_of(s.id).sight * share * if ship.fire > 0.15 { 2.0 } else { 1.0 };
                        s.pos.distance_squared(ship.pos) < far * far && !self.sea.hidden(s.pos, ship.pos, 9.0)
                    });
                self.visible[side as usize][t] = seen;
                if seen {
                    self.last_seen[side as usize][t] = Some(self.ships[t].pos);
                }
            }
        }
    }

    pub fn ship_visible(&self, side: u8, ship: ShipId) -> bool {
        self.visible[side as usize][ship as usize]
    }

    pub(crate) fn beat_drum(&mut self, id: ShipId) {
        if self.ships[id as usize].drum_cooldown > 0.0 {
            return;
        }
        let (side, at) = (self.ships[id as usize].side, self.ships[id as usize].pos);
        self.ships[id as usize].drum_cooldown = DRUM_WAIT;
        for s in self.ships.iter_mut().filter(|s| s.side == side && s.pos.distance(at) < PRESENCE) {
            s.heartened = DRUM_LASTS;
        }
        self.events.push(NavalEvent::Drum { ship: id });
    }

    pub(crate) fn update_morale(&mut self) {
        let rules = self.lib.rules.clone();
        let left = [0, 1].map(|s| self.strength(s) / self.strength_max[s as usize].max(1.0));
        let flagships: [Option<(ShipId, Vec2)>; 2] = [0, 1].map(|s| self.flagship(s).filter(|f| f.active()).map(|f| (f.id, f.pos)));
        for i in 0..self.ships.len() {
            let s = &self.ships[i];
            if !s.in_the_fight() {
                continue;
            }
            let side = s.side as usize;
            let mut why: Vec<(&'static str, f32)> = vec![("Resolve", 70.0)];
            let mut add = |name: &'static str, v: f32| {
                if v.abs() >= 0.5 {
                    why.push((name, v));
                }
            };
            let lost = 1.0 - s.crew as f32 / s.crew_max.max(1) as f32;
            add("Men lost", -rules.fear_losses * lost);
            add("Recent losses", -(s.recent_losses / s.crew_max.max(1) as f32 * 90.0).min(25.0));
            add("Fire", -rules.fear_fire * s.fire);
            add("The hull is failing", -25.0 * (1.0 - 1.6 * s.hull / s.hull_max).max(0.0));
            let (own, foes) = (s.aboard[side] as f32, s.aboard[1 - side] as f32);
            if foes > 0.0 {
                add("Boarded", -rules.fear_boarded * foes / (own + foes));
            }
            add("Shaken", -s.shock.min(25.0));
            if s.flagship {
                add("The admiral is aboard", 12.0);
            } else if flagships[side].is_some_and(|f| f.1.distance(s.pos) < PRESENCE) {
                add("The admiral is near", 7.0);
            }
            if self.flagship_lost[side] {
                add("The flagship is lost", -rules.fear_flagship);
            }
            let near = |of: usize| {
                let around =
                    self.ships.iter().filter(|o| o.side as usize == of && o.active() && o.id != s.id && o.pos.distance(s.pos) < 180.0);
                around.map(|o| self.def_of(o.id).cost as f32).sum::<f32>()
            };
            let (friends, enemies) = (near(side) + self.def_of(s.id).cost as f32, near(1 - side));
            if enemies > 0.0 {
                add("Odds hereabouts", ((friends / enemies).ln() * 7.0).clamp(-12.0, 8.0));
            }
            let trend = left[side] - left[1 - side];
            add(if trend < 0.0 { "The day is going badly" } else { "The day is going well" }, (trend * 26.0).clamp(-22.0, 10.0));
            if s.heartened > 0.0 {
                add("Heartened", 12.0);
            }
            if s.aground {
                add("Aground", -8.0);
            }
            let goal: f32 = why.iter().map(|w| w.1).sum::<f32>().clamp(0.0, 100.0);
            let grappled = self.grappled(s.id);
            let s = &mut self.ships[i];
            let step = SLOW_TICKS as f32 * DT;
            s.morale += (goal - s.morale).clamp(-7.0 * step, 2.5 * step);
            s.morale_breakdown = why;
            let before = s.spirit;
            s.spirit = match before {
                // Nobody rows away with hooks in the hull.
                _ if s.morale < rules.flee && !grappled => Spirit::Fleeing,
                Spirit::Fleeing if s.morale < rules.waver + 6.0 => Spirit::Fleeing,
                _ if s.morale < rules.waver => Spirit::Wavering,
                _ => Spirit::Steady,
            };
            if before != Spirit::Fleeing && s.spirit == Spirit::Fleeing {
                s.queue.clear();
                s.order = Order::Idle;
                s.path.clear();
                s.shoot_at = None;
                self.events.push(NavalEvent::Fleeing { ship: i as ShipId });
            } else if before == Spirit::Fleeing && s.spirit != Spirit::Fleeing {
                (s.post, s.post_facing) = (s.pos, s.facing);
                self.events.push(NavalEvent::Rallied { ship: i as ShipId });
            }
        }
    }
}
