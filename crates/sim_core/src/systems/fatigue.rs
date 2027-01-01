//! Tiredness: how units come by it, and what it does to their speed and fighting.
use crate::battle::Battle;
use crate::defs::UnitDef;
use crate::math::*;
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

pub(super) fn base_speed(def: &UnitDef, run: bool, fatigue: f32) -> f32 {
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
            if u.choked > 0.0 || u.scorched > 0.0 {
                // Nobody gets his breath back in smoke.
                rate += 0.009 * u.choked + 0.006 * u.scorched.min(1.0);
            }
            u.fatigue = (u.fatigue + rate * DT).clamp(0.0, 1.0);
        }
    }
}
