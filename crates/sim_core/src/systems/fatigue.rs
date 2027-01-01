//! Tiredness: how units come by it, and what it does to their speed and fighting.
use crate::army::{Pace, Unit, UnitId};
use crate::battle::Battle;
use crate::defs::{CombatRules, UnitDef};
use crate::math::*;
use crate::orders::Gait;
use crate::DT;

pub fn fatigue_speed(f: f32) -> f32 {
    1.0 - 0.35 * ((f - 0.5).max(0.0) / 0.5)
}
pub fn fatigue_combat(f: f32) -> f32 {
    1.0 - 0.3 * ((f - 0.4).max(0.0) / 0.6)
}
pub fn can_run(f: f32) -> bool {
    f < 0.92
}

/// How tired a horse may be that still canters. Any can trot.
const CANTERS: f32 = 0.97;

/// The gait that a unit keeps up, told to go at `gait`.
fn kept_up(rules: &CombatRules, def: &UnitDef, gait: Gait, fatigue: f32) -> Gait {
    if !def.class.is_cavalry() || rules.horse_gathers <= 0.0 {
        return gait;
    }
    let most = match fatigue {
        f if can_run(f) => Gait::Gallop,
        f if f < CANTERS => Gait::Canter,
        _ => Gait::Trot,
    };
    gait.min(most)
}

pub(super) fn base_speed(rules: &CombatRules, def: &UnitDef, gait: Gait, fatigue: f32) -> f32 {
    let s = match kept_up(rules, def, gait, fatigue) {
        // The exhausted can't run, whatever they were told.
        Gait::Gallop if !can_run(fatigue) => def.walk_speed * 1.6,
        gait => def.speed_at(gait),
    };
    s * fatigue_speed(fatigue)
}

impl Unit {
    /// What it goes at, if it goes: whoever flees runs.
    pub(super) fn gait_now(&self) -> Gait {
        if self.is_routing() {
            Gait::Gallop
        } else {
            self.gait
        }
    }

    /// `base_speed`, as far as its horses have worked up to it.
    pub(super) fn speed_now(&self, rules: &CombatRules, def: &UnitDef) -> f32 {
        let speed = base_speed(rules, def, self.gait_now(), self.fatigue);
        if def.class.is_cavalry() && rules.horse_gathers > 0.0 {
            speed.min(self.gathered)
        } else {
            speed
        }
    }
}

impl Battle {
    /// How a unit gets along at the moment, as tired as it is.
    pub fn pace(&self, unit: UnitId) -> Pace {
        let u = &self.units[unit as usize];
        if !u.is_routing() && !u.is_moving() {
            return Pace::Standing;
        }
        match kept_up(&self.defs.rules, self.def_of(unit), u.gait_now(), u.fatigue) {
            Gait::Gallop if !u.is_routing() && !can_run(u.fatigue) => Pace::Walking,
            Gait::Gallop => Pace::Running,
            Gait::Canter => Pace::Cantering,
            Gait::Trot => Pace::Trotting,
            Gait::Walk => Pace::Walking,
        }
    }

    /// Horses on the move go faster from moment to moment, through all the gaits,
    /// and slow down twice as fast.
    pub(super) fn gather_speed(&mut self, ui: usize) {
        let rules = &self.defs.rules;
        let u = &mut self.units[ui];
        let def = &self.defs.defs[u.def];
        if rules.horse_gathers <= 0.0 || !def.class.is_cavalry() {
            return;
        }
        let step = rules.horse_gathers * DT;
        let moving = (u.marching || u.engage) && !u.in_melee;
        let wanted = if moving { base_speed(rules, def, u.gait_now(), u.fatigue) } else { def.walk_speed };
        u.gathered = if u.gathered < wanted { (u.gathered + step).min(wanted) } else { (u.gathered - 2.0 * step).max(wanted) };
    }

    pub(crate) fn update_fatigue(&mut self) {
        let weather = self.setup.weather.fatigue_factor();
        let rules = &self.defs.rules;
        for u in self.units.iter_mut() {
            if u.alive == 0 {
                continue;
            }
            let def = &self.defs.defs[u.def];
            let moving = u.marching || (u.engage && !u.in_melee);
            let mut rate = if u.in_melee {
                0.005
            } else if !moving {
                -0.006
            } else if def.class.is_cavalry() {
                rules.horse_tires(kept_up(rules, def, u.gait_now(), u.fatigue))
            } else if u.gait_now() == Gait::Gallop {
                0.008
            } else {
                0.0012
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
            if u.choked > 0.0 || u.scorched > 0.0 {
                // Nobody gets his breath back in smoke.
                rate += 0.009 * u.choked + 0.006 * u.scorched.min(1.0);
            }
            u.fatigue = (u.fatigue + rate * DT).clamp(0.0, 1.0);
        }
    }
}
