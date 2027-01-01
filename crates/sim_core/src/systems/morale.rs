//! Morale, rout and rally. Runs every SLOW_TICKS (0.5 s).
use crate::army::*;
use crate::battle::{Battle, BattleEvent};
use crate::defs::UnitDef;
use crate::math::*;
use crate::orders::Gait;
use crate::systems::siege::HOLD_S;
use crate::{DT, SLOW_TICKS};

pub const STEADY_THRESHOLD: f32 = 15.0;
pub const GENERAL_AURA: f32 = 70.0;
/// How near a unit must be to be inspired by another.
pub const INSPIRING_RANGE: f32 = 50.0;

/// The morale a unit gets from friends that inspire others: each with its
/// place. The best of them counts, not their sum.
pub fn inspiration<'a>(at: Vec2, radius: f32, friends: impl Iterator<Item = (Vec2, &'a UnitDef)>) -> f32 {
    friends.filter(|(p, _)| p.distance(at) < INSPIRING_RANGE + radius).map(|(_, d)| d.inspires).fold(0.0, f32::max)
}

impl Battle {
    pub(crate) fn update_morale(&mut self) {
        let dt = DT * SLOW_TICKS as f32;
        let n = self.units.len();
        let slow = self.defs.rules.rally_time;

        // Flank / rear attack counts per unit.
        let mut flank = vec![0u32; n];
        let mut rear = vec![0u32; n];
        for a in &self.soldiers {
            let Some(t) = a.target else { continue };
            if !a.alive() {
                continue;
            }
            let ts = &self.soldiers[t as usize];
            let tu = &self.units[ts.unit as usize];
            if a.pos.distance(ts.pos) > 4.0 {
                continue;
            }
            let c = tu.facing.dot(safe_norm(a.pos - ts.pos, tu.facing));
            if c < -0.5 {
                rear[ts.unit as usize] += 1;
            } else if c < 0.2 {
                flank[ts.unit as usize] += 1;
            }
        }

        let mut generals: [Option<Vec2>; 2] = [None, None];
        for u in &self.units {
            if u.is_general && u.is_active() && !self.general_dead[u.side as usize] {
                generals[u.side as usize] = Some(u.centroid);
            }
        }
        let mut army_initial = [0f32; 2];
        let mut army_alive = [0f32; 2];
        for u in &self.units {
            army_initial[u.side as usize] += u.initial as f32;
            // Routing units count as half lost: they may still rally.
            army_alive[u.side as usize] += u.alive as f32 * if u.is_routing() { 0.5 } else { 1.0 };
        }
        let routers: Vec<(u8, Vec2)> = self.units.iter().filter(|u| u.alive > 0 && u.is_routing()).map(|u| (u.side, u.centroid)).collect();

        for ui in 0..n {
            let u = &self.units[ui];
            if u.alive == 0 {
                continue;
            }
            let def = &self.defs.defs[u.def];
            let side = u.side as usize;
            let mut mods: Vec<(&'static str, f32)> = Vec::new();
            mods.push(("Base", def.morale));
            let lost = 1.0 - u.alive as f32 / u.initial as f32;
            if lost > 0.01 {
                mods.push(("Casualties", -lost * 45.0));
            }
            let recent = self.defs.rules.recent_losses(u.recent_losses, u.recent_shot, u.initial as f32);
            if recent > 0.5 {
                mods.push(("Heavy recent losses", -recent));
            }
            if u.shock > 0.5 {
                mods.push(("Shock", -u.shock.min(35.0)));
            }
            let fl = flank[ui] as f32 / u.alive as f32;
            let rr = rear[ui] as f32 / u.alive as f32;
            let flanked = if rr > 0.1 {
                2
            } else if fl > 0.15 {
                1
            } else {
                0
            };
            if flanked == 2 {
                mods.push(("Attacked from the rear", -20.0 * self.defs.rules.flank_morale));
            } else if flanked == 1 {
                mods.push(("Attacked in the flank", -10.0 * self.defs.rules.flank_morale));
            }
            if u.is_general {
                mods.push(("Commanded by the general", 10.0));
            } else if let Some(g) = generals[side] {
                if g.distance(u.centroid) < GENERAL_AURA + u.radius {
                    mods.push(("General nearby", 12.0));
                }
            }
            if let Some(castle) = &self.terrain.castle {
                let own = castle.side == u.side;
                if own && self.terrain.level_at(u.centroid) > 0 {
                    mods.push(("Behind castle walls", 10.0));
                }
                if own && self.top_held > 5.0 {
                    mods.push(("The castle is falling", -8.0 - 10.0 * self.top_held / HOLD_S));
                }
            }
            let friends = self.units.iter().filter(|f| f.side == u.side && f.id != u.id && f.is_active());
            let inspired = inspiration(u.centroid, u.radius, friends.map(|f| (f.centroid, &self.defs.defs[f.def])));
            if inspired > 0.0 {
                mods.push(("Inspired by friends nearby", inspired));
            }
            if self.general_dead[side] {
                mods.push(("General killed", -15.0));
            }
            if !u.is_routing() && !def.fearless {
                let rcount = routers.iter().filter(|(s, p)| *s as usize == side && p.distance(u.centroid) < 100.0).count();
                if rcount > 0 {
                    mods.push(("Allies fleeing", -(rcount as f32 * 6.0).min(24.0)));
                }
            }
            let fire = (u.under_fire / u.alive as f32 * 40.0).min(12.0) * self.defs.rules.missile_morale;
            if fire > 0.5 {
                mods.push(("Under missile fire", -fire));
            }
            if u.scorched > 0.03 {
                // Horses fear it more than men.
                let horse = def.class.is_cavalry();
                let fear = u.scorched * if horse { 110.0 } else { 45.0 };
                mods.push((if horse { "Horses shy at the fire" } else { "Close to a fire" }, -fear.min(14.0)));
            }
            if u.choked > 0.15 {
                mods.push(("Choking in the smoke", -6.0 * u.choked));
            }
            if u.fatigue > 0.9 {
                mods.push(("Exhausted", -14.0));
            } else if u.fatigue > 0.7 {
                mods.push(("Tired", -6.0));
            }
            if u.in_melee && u.recent_kills > u.recent_losses * 1.5 && u.recent_kills > 2.0 {
                mods.push(("Winning the fight", 8.0));
            }
            let army_lost = 1.0 - army_alive[side] / army_initial[side].max(1.0);
            if army_lost > 0.3 {
                mods.push(("Army losing", -(army_lost - 0.3) * 30.0));
            }
            if u.rally_boost > 0.5 {
                mods.push(("Rallied by the general", u.rally_boost));
            }
            let total: f32 = mods.iter().map(|m| m.1).sum();

            let alive = u.alive;
            let initial = u.initial;
            let u = &mut self.units[ui];
            u.flanked = flanked;
            u.morale = total;
            u.morale_breakdown = mods;
            u.recent_losses *= 0.93;
            u.recent_shot *= 0.93;
            u.recent_kills *= 0.93;
            u.shock *= 0.88;
            u.under_fire *= 0.7;
            u.rally_boost *= 0.92;

            match u.morale_state {
                MoraleState::Steady | MoraleState::Wavering => {
                    if total < 0.0 {
                        u.morale_state = MoraleState::Routing;
                        u.rout_count += 1;
                        u.rout_time = 0.0;
                        u.rally_progress = 0.0;
                        u.order = Order::Flee;
                        u.queue.clear();
                        u.path.clear();
                        u.engage = false;
                        u.missile_target = None;
                        self.events.push(BattleEvent::Routed { unit: ui as UnitId });
                    } else if total < STEADY_THRESHOLD {
                        u.morale_state = MoraleState::Wavering;
                    } else {
                        u.morale_state = MoraleState::Steady;
                    }
                }
                MoraleState::Routing => {
                    u.rout_time += dt;
                    if u.rout_count >= 3 || (alive as f32) < initial as f32 * 0.2 {
                        u.morale_state = MoraleState::Shattered;
                        self.events.push(BattleEvent::Shattered { unit: ui as UnitId });
                    } else {
                        let c = u.centroid;
                        let s = u.side;
                        let safe =
                            self.units.iter().filter(|v| v.side != s && v.is_active()).all(|v| v.centroid.distance(c) - v.radius > 60.0);
                        let u = &mut self.units[ui];
                        // Panic itself does not count against rallying.
                        if safe && u.rout_time > 8.0 * slow && total + 12.0 > STEADY_THRESHOLD {
                            u.rally_progress += dt;
                        } else {
                            u.rally_progress = 0.0;
                        }
                        if u.rally_progress >= 4.0 * slow {
                            u.morale_state = MoraleState::Wavering;
                            u.shock = 0.0;
                            u.recent_losses = 0.0;
                            u.recent_shot = 0.0;
                            self.events.push(BattleEvent::Rallied { unit: ui as UnitId });
                            self.rally_in_place(ui);
                        }
                    }
                }
                MoraleState::Shattered => {}
            }
        }
    }

    fn rally_in_place(&mut self, ui: usize) {
        let c = self.units[ui].centroid;
        let side = self.units[ui].side;
        let nearest = self
            .units
            .iter()
            .filter(|v| v.side != side && v.is_active())
            .min_by(|a, b| a.centroid.distance(c).partial_cmp(&b.centroid.distance(c)).unwrap())
            .map(|v| v.centroid);
        let u = &mut self.units[ui];
        if let Some(e) = nearest {
            u.facing = safe_norm(e - c, u.facing);
        }
        u.path.clear();
        u.marching = false;
        u.gait = Gait::Walk;
        self.halt(ui);
    }
}
