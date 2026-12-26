//! How deadly weapons are and how fast nerves go: the numbers that set the pace
//! of a battle. They stand in `units.ron` beside the units, so a replay carries
//! the rules it was fought by. 1 is always the original balance, by which older
//! files and replays, which don't mention any rules, are played.
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct CombatRules {
    /// Share of the arrows and bullets that got through armour which wound.
    pub missile_lethality: f32,
    /// Morale lost to being shot at: the fire itself, bullets' noise, and the
    /// shock of men just killed by it.
    pub missile_morale: f32,
    /// Chance to land a blow hand to hand.
    pub melee_lethality: f32,
    /// Morale lost to men just killed hand to hand, and to being charged.
    pub melee_morale: f32,
    /// What a charge on horseback does: the impact, the blows after it and the fright.
    pub cavalry_charge: f32,
    /// Morale lost to being attacked in the flank or the rear.
    pub flank_morale: f32,
    /// How long a unit that fled needs to rally.
    pub rally_time: f32,
}

impl Default for CombatRules {
    fn default() -> Self {
        CombatRules {
            missile_lethality: 1.0,
            missile_morale: 1.0,
            melee_lethality: 1.0,
            melee_morale: 1.0,
            cavalry_charge: 1.0,
            flank_morale: 1.0,
            rally_time: 1.0,
        }
    }
}

impl CombatRules {
    fn fields(&mut self) -> [(&'static str, &mut f32); 7] {
        [
            ("missile_lethality", &mut self.missile_lethality),
            ("missile_morale", &mut self.missile_morale),
            ("melee_lethality", &mut self.melee_lethality),
            ("melee_morale", &mut self.melee_morale),
            ("cavalry_charge", &mut self.cavalry_charge),
            ("flank_morale", &mut self.flank_morale),
            ("rally_time", &mut self.rally_time),
        ]
    }

    /// These rules with some of them changed: `"melee_lethality=0.5,rally_time=2"`.
    /// `"original"` sets all of them back to 1 first.
    pub fn with(&self, changes: &str) -> Result<Self, String> {
        let mut rules = self.clone();
        for change in changes.split(',').map(str::trim).filter(|c| !c.is_empty()) {
            if change == "original" {
                rules = CombatRules::default();
                continue;
            }
            let (name, value) = change.split_once('=').ok_or_else(|| format!("'{change}' is not NAME=NUMBER"))?;
            let value: f32 = value.parse().map_err(|_| format!("'{value}' is not a number"))?;
            if !(0.0..=10.0).contains(&value) {
                return Err(format!("{name} must be from 0 to 10"));
            }
            let mut fields = rules.fields();
            let (_, field) = fields.iter_mut().find(|(n, _)| *n == name).ok_or_else(|| format!("no rule '{name}'"))?;
            **field = value;
        }
        Ok(rules)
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
        assert!(r.with("melee=1").is_err() && r.with("rally_time").is_err() && r.with("rally_time=-1").is_err());
    }

    #[test]
    fn losses_weigh_by_what_caused_them() {
        let r = CombatRules { missile_morale: 0.5, melee_morale: 0.0, ..Default::default() };
        assert_eq!(CombatRules::default().recent_losses(7.3, 2.1, 100.0), 7.3 / 100.0 * 180.0);
        assert!((r.recent_losses(10.0, 4.0, 100.0) - 3.6).abs() < 1e-4);
    }
}
