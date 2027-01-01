//! Melee: target acquisition, attack resolution, charges.
use crate::army::*;
use crate::battle::{Battle, BattleEvent};
use crate::math::*;
use crate::orders::Gait;
use crate::systems::fatigue::fatigue_combat;
use crate::world::Work;
use crate::DT;
use rand::RngExt;

/// Fraction of base weapon damage that gets through armour.
pub fn armour_factor(armour: f32) -> f32 {
    100.0 / (100.0 + armour * 1.5)
}

/// Speed in m/s at which a rider's blow, following his charge, throws a dead man.
const RIDDEN_DOWN: f32 = 7.0;

impl Battle {
    pub(crate) fn update_melee(&mut self) {
        let n = self.soldiers.len();
        let mut fighting = vec![0u32; self.units.len()];
        for i in 0..n {
            if !self.soldiers[i].alive() {
                continue;
            }
            {
                let s = &mut self.soldiers[i];
                s.cooldown -= DT;
                s.stun = (s.stun - DT).max(0.0);
                s.charge_window = (s.charge_window - DT).max(0.0);
                s.attack_anim = (s.attack_anim - DT).max(0.0);
                s.fire_anim = (s.fire_anim - DT).max(0.0);
            }
            let ui = self.soldiers[i].unit as usize;
            let u = &self.units[ui];
            if !self.defs.rules.steady_fire_binds(self.defs.defs[u.def].class) || self.soldiers[i].is_steady() {
                self.soldiers[i].reload -= DT;
            }
            if u.is_routing() {
                self.soldiers[i].target = None;
                continue;
            }
            let def = &self.defs.defs[u.def];
            let (radius, reach, run_speed) = (def.radius, def.reach, def.run_speed);
            let moving_order = u.marching && !u.engage;
            let engage = u.engage;
            let attack_target = if let Order::Attack { target, .. } = u.order { Some(target) } else { None };

            // Validate current target.
            if let Some(t) = self.soldiers[i].target {
                let ts = &self.soldiers[t as usize];
                let d = ts.pos.distance(self.soldiers[i].pos);
                let leash = if moving_order {
                    2.5
                } else if engage {
                    12.0
                } else {
                    6.0
                };
                if !ts.alive() || d > leash || !self.can_get_at(i, t as usize) {
                    self.soldiers[i].target = None;
                }
            }

            // Acquire a target (staggered).
            if self.soldiers[i].target.is_none() && (i as u64 + self.tick).is_multiple_of(4) {
                let me = self.soldiers[i].pos;
                let side = self.soldiers[i].side;
                let search = if moving_order {
                    radius + 1.4
                } else if engage {
                    6.0
                } else {
                    4.0
                };
                let mut best: Option<(f32, SoldierId)> = None;
                let soldiers = &self.soldiers;
                self.grid.query(me, search, |j, pos| {
                    let d = pos.distance_squared(me);
                    if d < search * search && best.is_none_or(|b| d < b.0) {
                        let o = &soldiers[j as usize];
                        if o.side != side && o.alive() && self.can_get_at(i, j as usize) {
                            best = Some((d, j));
                        }
                    }
                });
                if best.is_none() && engage {
                    if let Some(tu) = attack_target {
                        // Pick nearest soldier in the target unit.
                        for &j in &self.units[tu as usize].soldiers {
                            let o = &self.soldiers[j as usize];
                            if !o.alive() {
                                continue;
                            }
                            let d = o.pos.distance_squared(me);
                            if d < 40.0 * 40.0 && best.is_none_or(|b| d < b.0) {
                                best = Some((d, j));
                            }
                        }
                    }
                }
                self.soldiers[i].target = best.map(|b| b.1);
            }

            let speed = self.soldiers[i].vel.length();
            match self.soldiers[i].target {
                None => {
                    let s = &mut self.soldiers[i];
                    // At a trot or a canter horses hold back: only a gallop has force.
                    let gathers = !matches!(u.gait_now(), Gait::Trot | Gait::Canter);
                    if !gathers {
                        (s.run_time, s.charge_ready) = (0.0, false);
                    } else if speed > run_speed * 0.55 {
                        s.run_time += DT;
                        if s.run_time > 1.0 {
                            s.charge_ready = true;
                        }
                    } else {
                        s.run_time = 0.0;
                        if speed < 1.0 {
                            s.charge_ready = false;
                        }
                    }
                }
                Some(t) => {
                    let ti = t as usize;
                    let d = self.soldiers[ti].pos.distance(self.soldiers[i].pos);
                    let tdef = &self.defs.defs[self.units[self.soldiers[ti].unit as usize].def];
                    let contact = radius + tdef.radius + 0.15;
                    if d < contact + reach * 0.5 + 0.5 {
                        fighting[ui] += 1;
                    }
                    if self.soldiers[i].charge_ready && speed > run_speed * 0.5 && d < contact + 0.8 {
                        self.charge_impact(i, ti, speed);
                    }
                    if d <= contact + reach * 0.5 + 0.35 && self.soldiers[i].cooldown <= 0.0 && self.soldiers[i].stun <= 0.0 {
                        self.resolve_attack(i, ti);
                        let interval = self.defs.defs[self.units[ui].def].attack_interval;
                        let jitter = self.rng.random_range(0.75..1.25);
                        let s = &mut self.soldiers[i];
                        s.cooldown = interval * jitter;
                        s.attack_anim = 0.45;
                    }
                }
            }
        }
        for (ui, u) in self.units.iter_mut().enumerate() {
            u.in_melee = u.alive > 0 && fighting[ui] as f32 >= (u.alive as f32 * 0.08).max(1.0);
        }
    }

    /// Whether nothing built keeps a man from fighting another: a spear reaches
    /// over a palisade, and men on foot climb it if they have been sent.
    fn can_get_at(&self, i: usize, foe: usize) -> bool {
        if self.terrain.works.is_empty() {
            return true;
        }
        let (a, b) = (&self.soldiers[i], &self.soldiers[foe]);
        let u = &self.units[a.unit as usize];
        let (def, foe_def) = (&self.defs.defs[u.def], &self.defs.defs[self.units[b.unit as usize].def]);
        let in_reach = a.pos.distance(b.pos) <= def.radius + foe_def.radius + def.reach * 0.5 + 0.5;
        let climbs = u.engage && !def.class.is_cavalry();
        if let Some(castle) = &self.terrain.castle {
            // One stands above the other, or a shut gate is between them.
            const REACH_UP: f32 = 2.2;
            let height = |p: Vec2| self.terrain.height_at(p);
            if (height(a.pos) - height(b.pos)).abs() > REACH_UP + a.pos.distance(b.pos) * 0.5 {
                return false;
            }
            let shut = |p: Vec2| {
                let gate = self.terrain.work_at(p) == Work::Gate;
                gate && self.terrain.piece_at(p).is_some_and(|i| {
                    let g = &castle.pieces[i as usize];
                    g.stands() && g.open_until <= self.tick
                })
            };
            let n = a.pos.distance(b.pos).ceil().max(1.0) as usize;
            if (0..=n).map(|i| a.pos.lerp(b.pos, i as f32 / n as f32)).any(|p| shut(p) || self.terrain.work_at(p) == Work::Keep) {
                return false;
            }
        }
        !self.terrain.between(a.pos, b.pos, Work::House) && (in_reach || climbs || !self.terrain.between(a.pos, b.pos, Work::Palisade))
    }

    fn charge_impact(&mut self, ai: usize, ti: usize, speed: f32) {
        self.soldiers[ai].charge_ready = false;
        self.soldiers[ai].charge_window = 4.0;
        let au = self.soldiers[ai].unit as usize;
        let tu = self.soldiers[ti].unit as usize;
        let adef = self.defs.defs[self.units[au].def].clone();
        let tdef = self.defs.defs[self.units[tu].def].clone();
        let to_attacker = safe_norm(self.soldiers[ai].pos - self.soldiers[ti].pos, Vec2::X);
        let frontal = self.soldiers[ti].facing.dot(to_attacker) > 0.3;
        let braced = self.units[tu].braced && frontal && adef.class.is_cavalry();
        let pos = self.soldiers[ti].pos;
        if braced {
            // Riding into a spear wall: the horse is stopped and hurt.
            let dmg = (tdef.bonus_vs_cavalry * 0.9 + tdef.weapon_damage * 0.5) * armour_factor(adef.armour);
            self.soldiers[ai].hp -= dmg;
            self.soldiers[ai].stun = 1.2;
            self.soldiers[ai].vel *= 0.1;
            self.soldiers[ai].charge_window = 0.0;
            self.units[au].shock += 0.4;
            if self.soldiers[ai].hp <= 0.0 {
                self.kill(ai as SoldierId, Some(tu as UnitId));
            }
            if self.rng.random::<f32>() < 0.15 {
                self.events.push(BattleEvent::Charge { pos, braced: true });
            }
            return;
        }
        let rules = &self.defs.rules;
        let (force, shove) = if adef.class.is_cavalry() { (rules.cavalry_charge, rules.cavalry_shove) } else { (1.0, 1.0) };
        let momentum = adef.mass * speed;
        let resist = tdef.mass * 4.0 * if self.units[tu].braced { 2.0 } else { 1.0 };
        let ratio = momentum / resist;
        if ratio > 1.0 {
            let dir = safe_norm(self.soldiers[ti].pos - self.soldiers[ai].pos, Vec2::X);
            let push = ratio.min(4.0) * 1.6 * shove;
            self.soldiers[ti].vel += dir * push;
            self.soldiers[ti].stun = self.soldiers[ti].stun.max(0.8 + 0.3 * ratio.min(3.0));
            let dmg = adef.charge_bonus * 0.5 * armour_factor(tdef.armour) * ratio.min(2.5) * 0.5 * force;
            self.soldiers[ti].hp -= dmg;
            if self.soldiers[ti].hp <= 0.0 {
                self.kill(ti as SoldierId, Some(au as UnitId));
            }
        }
        self.units[tu].shock += if adef.class.is_cavalry() { 0.6 * force } else { 0.15 } * self.defs.rules.melee_morale;
        if self.rng.random::<f32>() < 0.12 {
            self.events.push(BattleEvent::Charge { pos, braced: false });
        }
    }

    fn resolve_attack(&mut self, ai: usize, ti: usize) {
        let au = self.soldiers[ai].unit as usize;
        let tu = self.soldiers[ti].unit as usize;
        let adef = &self.defs.defs[self.units[au].def];
        let tdef = &self.defs.defs[self.units[tu].def];
        let a_unit = &self.units[au];
        let t_unit = &self.units[tu];
        let a = &self.soldiers[ai];
        let t = &self.soldiers[ti];

        let mut atk = adef.melee_attack * fatigue_combat(a_unit.fatigue);
        if a_unit.morale_state == MoraleState::Wavering {
            atk *= 0.85;
        }
        if a.charge_window > 0.0 {
            let force = if adef.class.is_cavalry() { self.defs.rules.cavalry_charge } else { 1.0 };
            atk += adef.charge_bonus * (a.charge_window / 4.0) * force;
        }
        let t_cav = tdef.class.is_cavalry();
        if t_cav {
            atk += adef.bonus_vs_cavalry;
        }
        let mut def = tdef.melee_defence * fatigue_combat(t_unit.fatigue) * self.terrain.defence_factor(t.pos);
        if self.terrain.castle.is_some() && self.terrain.climbed(a.pos).is_some() {
            // One hand for the wall, one for the sword; those above hold the parapet.
            atk -= 15.0;
            if matches!(self.terrain.work_at(t.pos), Work::Rampart | Work::Tower) {
                def *= 1.0 + 0.35 * self.parapet_at(t.pos);
            }
        }
        let to_attacker = safe_norm(a.pos - t.pos, Vec2::X);
        let cosang = t.facing.dot(to_attacker);
        if t.target.is_some_and(|x| x as usize != ai) || t.target.is_none() {
            // Not fighting this attacker: much easier to hit.
            def *= 0.7;
        }
        if cosang < -0.4 {
            def *= 0.0;
        } else if cosang < 0.25 {
            def *= 0.5;
        }
        if t_unit.is_routing() {
            def = 0.0;
        }
        if t.stun > 0.0 {
            def *= 0.5;
        }
        // Fighting uphill is hard, striking downhill is easy.
        let rise = self.terrain.gradient_at(a.pos).dot(-to_attacker);
        atk -= (rise * 55.0).clamp(-15.0, 15.0);
        let hit_chance = (0.35 + (atk - def) / 100.0).clamp(0.08, 0.92) * self.defs.rules.melee_lethality;
        let roll: f32 = self.rng.random();
        if roll < hit_chance {
            let mut dmg = adef.weapon_damage * armour_factor(tdef.armour) + adef.ap_damage;
            if t_cav {
                dmg += adef.bonus_vs_cavalry * 0.35;
            }
            if a.charge_window > 0.0 {
                dmg *= 1.25;
            }
            let pos = t.pos;
            // Cut down by a rider while still reeling from the charge, he is
            // carried along by it, though not as far as by the impact itself.
            let ridden_down = self.defs.defs[self.units[au].def].class.is_cavalry() && a.charge_window > 0.0 && t.stun > 0.0;
            self.soldiers[ti].hp -= dmg;
            if self.soldiers[ti].hp <= 0.0 {
                let v = &mut self.soldiers[ti].vel;
                if ridden_down && v.length() < RIDDEN_DOWN {
                    *v = -to_attacker * RIDDEN_DOWN;
                }
                self.kill(ti as SoldierId, Some(au as UnitId));
            }
            if self.rng.random::<f32>() < 0.05 {
                self.events.push(BattleEvent::MeleeHit { pos });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::*;

    /// One unit against another on a bare field, the battle begun.
    fn duel(attacker: &str, defender: &str) -> Battle {
        let army = |unit: &str| ArmySetup { name: "Test".into(), color: [1.0; 3], units: vec![unit.into()], no_general: true };
        let mut map = mapgen::MapDef::test_field();
        (map.hills, map.forests, map.noise_amp) = (vec![], vec![], 0.0);
        let setup = BattleSetup {
            map,
            armies: [army(attacker), army(defender)],
            seed: 1,
            weather: Weather::Clear,
            time_of_day: TimeOfDay::Day,
            time_limit_s: 600.0,
            attacker: None,
        };
        let mut b = Battle::new(setup, DefLibrary::builtin());
        b.issue(0, Command::StartBattle).unwrap();
        b
    }

    /// How many metres a samurai slides when one of `attacker` runs into him.
    fn thrown(attacker: &str, cavalry_shove: f32) -> f32 {
        let mut b = duel(attacker, "katana_samurai");
        b.defs.rules.cavalry_shove = cavalry_shove;
        // Alone in the field, so that nobody stands in his way.
        let target = b.soldiers.iter().position(|s| s.unit == 1).unwrap();
        let from = Vec2::new(400.0, 400.0);
        b.soldiers[target].pos = from;
        b.charge_impact(0, target, 9.0);
        assert!(b.soldiers[target].alive());
        b.run_ticks(20);
        assert!(b.soldiers[target].stun > 0.0, "he walks again");
        b.soldiers[target].pos.distance(from)
    }

    /// A unit of `attacker` charges archers from behind for `seconds`.
    fn charged(attacker: &str, seconds: u64) -> Battle {
        let mut b = duel(attacker, "yumi_ashigaru");
        b.teleport_unit(1, Vec2::new(400.0, 400.0), Vec2::Y);
        b.teleport_unit(0, Vec2::new(400.0, 330.0), Vec2::Y);
        b.issue(0, Command::Attack { unit: 0, target: 1, run: true }).unwrap();
        b.run_ticks(20 * seconds);
        b
    }

    #[test]
    fn a_cavalry_charge_throws_the_dead_and_men_on_foot_do_not() {
        let b = charged("yari_cavalry", 12);
        let dead: Vec<&Soldier> = b.soldiers.iter().filter(|s| s.side == 1 && s.state == SoldierState::Dead).collect();
        let flown = dead.iter().filter(|s| s.thrown.length() > 1.5).count();
        assert!(dead.len() >= 5 && flown * 2 > dead.len(), "{flown} of {} flew", dead.len());
        for s in dead {
            assert!(s.thrown.length() <= 7.01 && b.terrain.can_enter(s.pos + s.thrown, false));
            assert_eq!(s.body(0.0), (s.pos, 0.0));
            let (at, height) = s.body(5.0);
            assert!(at.distance(s.pos + s.thrown) < 0.01 && height == 0.0);
            assert!(s.thrown == Vec2::ZERO || s.body(0.25).1 > 0.3, "he stays on the ground");
        }
        let b = charged("katana_samurai", 40);
        assert!(b.units[1].alive < b.units[1].initial, "nobody died, so this test proves nothing");
        assert!(b.soldiers.iter().all(|s| s.thrown == Vec2::ZERO));
    }

    #[test]
    fn only_riders_throw_men_further_by_the_shove_rule() {
        let (before, now) = (thrown("yari_cavalry", 1.0), thrown("yari_cavalry", 2.2));
        assert!((0.8..1.3).contains(&before) && (2.0..2.9).contains(&now), "{before} m, then {now} m");
        assert_eq!(thrown("katana_samurai", 2.2), thrown("katana_samurai", 1.0));
    }
}
