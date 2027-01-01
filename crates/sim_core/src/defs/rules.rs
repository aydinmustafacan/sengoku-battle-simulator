//! How deadly weapons are and how fast nerves go: the numbers that set the pace
//! of a battle. They stand in `units.ron` beside the units, so a replay carries
//! the rules it was fought by. The defaults are the original balance, by which older
//! files and replays, which don't mention any rules, are played.
use crate::orders::Gait;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct CombatRules {
    /// Share of the arrows and bullets that got through armour which wound.
    pub missile_lethality: f32,
    /// The same for arrows alone, on top of it: armour stops them sooner than bullets.
    pub arrow_lethality: f32,
    /// Morale lost to being shot at: the fire itself, bullets' noise, and the
    /// shock of men just killed by it.
    pub missile_morale: f32,
    /// Chance to land a blow hand to hand.
    pub melee_lethality: f32,
    /// Morale lost to men just killed hand to hand, and to being charged.
    pub melee_morale: f32,
    /// What a charge on horseback does: the impact, the blows after it and the fright.
    pub cavalry_charge: f32,
    /// How far a charge on horseback throws the men it hits.
    pub cavalry_shove: f32,
    /// Morale lost to being attacked in the flank or the rear.
    pub flank_morale: f32,
    /// How long a unit that fled needs to rally.
    pub rally_time: f32,
    /// Above 0, men on foot stand still to shoot and to reload. By the original
    /// rules (0) those still running to their places shoot, and all reload on the march.
    pub steady_fire: f32,
    /// What burning castles do. By the original rules (all 0) fire hurts only
    /// those who stand in it. How badly its heat wounds those near it: men keep away.
    pub fire_heat: f32,
    /// How thick smoke lies on the ground, where it blocks sight and chokes men.
    pub fire_smoke: f32,
    /// How hard the wind blows that carries sparks and smoke.
    pub fire_wind: f32,
    /// How far a fire by night gives away those near it.
    pub fire_light: f32,
    /// How many of those beside a building that falls it kills. By the original
    /// rules (0) it is gone at once, and only those right at its foot are hurt.
    pub collapse: f32,
    /// How fast horses gather speed, in m/s each second. By the original rules (0)
    /// they are at a gallop at once, and too tired for it they fall back to a slow trot.
    pub horse_gathers: f32,
    /// How much a horse tires each second at each gait; below 0 it gets its breath
    /// back. By the original rules a gallop costs about the same per metre as a walk.
    pub horse_walk: f32,
    pub horse_trot: f32,
    pub horse_canter: f32,
    pub horse_gallop: f32,
}

impl Default for CombatRules {
    fn default() -> Self {
        CombatRules {
            missile_lethality: 1.0,
            arrow_lethality: 1.0,
            missile_morale: 1.0,
            melee_lethality: 1.0,
            melee_morale: 1.0,
            cavalry_charge: 1.0,
            cavalry_shove: 1.0,
            flank_morale: 1.0,
            rally_time: 1.0,
            steady_fire: 0.0,
            fire_heat: 0.0,
            fire_smoke: 0.0,
            fire_wind: 0.0,
            fire_light: 0.0,
            collapse: 0.0,
            horse_gathers: 0.0,
            horse_walk: 0.0012,
            horse_trot: 0.0025,
            horse_canter: 0.004,
            horse_gallop: 0.006,
        }
    }
}

impl CombatRules {
    fn fields(&mut self) -> [(&'static str, &mut f32); 20] {
        [
            ("missile_lethality", &mut self.missile_lethality),
            ("arrow_lethality", &mut self.arrow_lethality),
            ("missile_morale", &mut self.missile_morale),
            ("melee_lethality", &mut self.melee_lethality),
            ("melee_morale", &mut self.melee_morale),
            ("cavalry_charge", &mut self.cavalry_charge),
            ("cavalry_shove", &mut self.cavalry_shove),
            ("flank_morale", &mut self.flank_morale),
            ("rally_time", &mut self.rally_time),
            ("steady_fire", &mut self.steady_fire),
            ("fire_heat", &mut self.fire_heat),
            ("fire_smoke", &mut self.fire_smoke),
            ("fire_wind", &mut self.fire_wind),
            ("fire_light", &mut self.fire_light),
            ("collapse", &mut self.collapse),
            ("horse_gathers", &mut self.horse_gathers),
            ("horse_walk", &mut self.horse_walk),
            ("horse_trot", &mut self.horse_trot),
            ("horse_canter", &mut self.horse_canter),
            ("horse_gallop", &mut self.horse_gallop),
        ]
    }

    /// These rules with some of them changed: `"melee_lethality=0.5,rally_time=2"`.
    /// `"original"` sets all of them back to the first balance.
    pub fn with(&self, changes: &str) -> Result<Self, String> {
        let mut rules = self.clone();
        for change in changes.split(',').map(str::trim).filter(|c| !c.is_empty()) {
            if change == "original" {
                rules = CombatRules::default();
                continue;
            }
            let (name, value) = change.split_once('=').ok_or_else(|| format!("'{change}' is not NAME=NUMBER"))?;
            let value: f32 = value.parse().map_err(|_| format!("'{value}' is not a number"))?;
            // A walk may rest horses.
            let least = if name == "horse_walk" { -1.0 } else { 0.0 };
            if !(least..=10.0).contains(&value) {
                return Err(format!("{name} must be from {least} to 10"));
            }
            let mut fields = rules.fields();
            let (_, field) = fields.iter_mut().find(|(n, _)| *n == name).ok_or_else(|| format!("no rule '{name}'"))?;
            **field = value;
        }
        Ok(rules)
    }

    /// The chance that an arrow or a bullet which got through armour wounds.
    pub fn wounds(&self, kind: crate::defs::MissileKind) -> f32 {
        match kind {
            crate::defs::MissileKind::Arrow => self.missile_lethality * self.arrow_lethality,
            crate::defs::MissileKind::Bullet => self.missile_lethality,
        }
    }

    /// How much a horse tires each second at a gait.
    pub(crate) fn horse_tires(&self, gait: Gait) -> f32 {
        match gait {
            Gait::Walk => self.horse_walk,
            Gait::Trot => self.horse_trot,
            Gait::Canter => self.horse_canter,
            Gait::Gallop => self.horse_gallop,
        }
    }

    /// Whether fire spreads, wounds and smoulders as it does now.
    pub(crate) fn real_fire(&self) -> bool {
        self.fire_heat > 0.0
    }

    /// Whether men of this class have to stand still to shoot and reload.
    pub(crate) fn steady_fire_binds(&self, class: crate::defs::UnitClass) -> bool {
        self.steady_fire > 0.0 && !class.is_cavalry()
    }

    /// Morale lost to men who fell a moment ago, `shot` of them by missiles.
    pub fn recent_losses(&self, recent: f32, shot: f32, initial: f32) -> f32 {
        // Written so that the original balance comes out to the last bit.
        let felt = recent - (1.0 - self.missile_morale) * shot - (1.0 - self.melee_morale) * (recent - shot);
        (felt / initial * 180.0).min(40.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules_can_be_changed_by_name() {
        let r = CombatRules::default().with("melee_lethality=0.5, rally_time=2").unwrap();
        assert_eq!((r.melee_lethality, r.rally_time, r.missile_morale), (0.5, 2.0, 1.0));
        assert_eq!(r.with("original").unwrap(), CombatRules::default());
        assert_eq!(r.with("horse_walk=-0.001").unwrap().horse_walk, -0.001);
        assert!(r.with("melee=1").is_err() && r.with("rally_time").is_err() && r.with("rally_time=-1").is_err());
    }

    #[test]
    fn losses_weigh_by_what_caused_them() {
        let r = CombatRules { missile_morale: 0.5, melee_morale: 0.0, ..Default::default() };
        assert_eq!(CombatRules::default().recent_losses(7.3, 2.1, 100.0), 7.3 / 100.0 * 180.0);
        assert!((r.recent_losses(10.0, 4.0, 100.0) - 3.6).abs() < 1e-4);
    }
}
