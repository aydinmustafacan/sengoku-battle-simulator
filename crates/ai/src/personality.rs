//! Generals with a character. It shifts what a general values and dares, never
//! what the units can do, and applies at every difficulty.
use crate::params::AiParams;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Personality {
    /// The AI's own numbers, as tuned.
    #[default]
    Balanced,
    /// Goes at them early and doesn't stop to rest.
    Aggressive,
    /// High ground and arrows; lets the enemy come.
    Defensive,
    /// Works round the flanks and sets traps.
    Cunning,
    /// Keeps strong reserves and strikes back late.
    Cautious,
    /// Bold when ahead, careful when behind; goes for weak spots.
    Opportunistic,
}

impl Personality {
    /// Those with a character, as offered to the player.
    pub const ALL: [Personality; 5] =
        [Personality::Aggressive, Personality::Defensive, Personality::Cunning, Personality::Cautious, Personality::Opportunistic];

    pub fn label(self) -> &'static str {
        match self {
            Personality::Balanced => "Balanced",
            Personality::Aggressive => "Aggressive",
            Personality::Defensive => "Defensive",
            Personality::Cunning => "Cunning",
            Personality::Cautious => "Cautious",
            Personality::Opportunistic => "Opportunistic",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Personality::Balanced => "No particular habits.",
            Personality::Aggressive => "Attacks early and hard, and rarely stops to rest.",
            Personality::Defensive => "Prefers high ground and arrows, and lets you come.",
            Personality::Cunning => "Works round your flanks and sets traps.",
            Personality::Cautious => "Keeps strong reserves and strikes back late.",
            Personality::Opportunistic => "Bold when ahead, careful when behind; looks for weak spots.",
        }
    }

    /// By its label, in any case.
    pub fn parse(name: &str) -> Option<Personality> {
        std::iter::once(Personality::Balanced).chain(Self::ALL).find(|p| p.label().eq_ignore_ascii_case(name))
    }

    /// The same battle seed always meets the same general.
    pub fn random(seed: u64) -> Personality {
        // Consecutive seeds should not go through the list in order.
        let mixed = (seed ^ 0x9E37_79B9).wrapping_mul(0xBF58_476D_1CE4_E5B9) >> 33;
        Self::ALL[(mixed % Self::ALL.len() as u64) as usize]
    }

    /// `base` as this general sees it.
    pub fn apply(self, base: &AiParams) -> AiParams {
        let mut p = base.clone();
        let mut change = |name: &str, by: fn(f32) -> f32| {
            let v = p.get(name).unwrap_or_else(|| panic!("no parameter {name}"));
            p.set(name, by(v));
        };
        match self {
            Personality::Balanced => {}
            Personality::Aggressive => {
                change("advance", |v| v + 0.5);
                change("patience_s", |v| v * 0.4);
                change("rested", |v| v + 0.12);
                change("rest_at_most_s", |v| v * 0.5);
                change("contact_s", |v| v * 0.4);
                change("engage_far", |v| v * 1.2);
                change("defended", |v| v * 1.2);
                change("leave_power", |v| v * 1.25);
                change("cav_wary", |v| v * 0.4);
                change("breakthrough", |v| v + 0.25);
                change("lure", |v| v - 0.4);
            }
            Personality::Defensive => {
                change("high_ground", |v| v + 0.3);
                change("shoot", |v| v + 0.25);
                change("patience_s", |v| v * 1.4);
                change("contact_s", |v| v * 1.4);
                change("defended", |v| v * 0.85);
                change("leave_power", |v| v * 0.8);
                change("missile_wary", |v| v * 1.3);
                change("breakthrough", |v| v - 0.3);
            }
            Personality::Cunning => {
                change("refuse", |v| v + 0.3);
                change("cav_rear", |v| v * 1.3);
                change("hammer", |v| v + 0.25);
                change("lure", |v| v + 0.4);
                change("cav_wary", |v| v * 1.6);
                change("cav_missile", |v| v * 1.2);
                change("cav_withdraw_s", |v| v * 1.3);
            }
            Personality::Cautious => {
                change("rested", |v| v * 0.8);
                change("counter", |v| v + 0.3);
                change("breakthrough", |v| v - 0.3);
                change("rest_at_most_s", |v| v * 1.4);
                change("reserve_fatigue", |v| v * 0.8);
                change("leave_power", |v| v * 0.85);
                change("missile_fall_back", |v| v * 1.2);
                change("cav_wary", |v| v * 1.4);
            }
            Personality::Opportunistic => {
                change("advance_power", |v| v * 1.8);
                change("wait_power", |v| v * 1.6);
                change("cav_locked", |v| v * 1.4);
                change("cav_wary", |v| v * 2.0);
                change("reserve_reach", |v| v * 1.3);
                change("commitment", |v| v * 0.7);
                change("breakthrough", |v| v + 0.3);
            }
        }
        p
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_general_is_different_and_can_be_named() {
        let base = AiParams::default();
        assert_eq!(Personality::Balanced.apply(&base), base);
        for (i, p) in Personality::ALL.into_iter().enumerate() {
            assert_ne!(p.apply(&base), base, "{p:?}");
            assert!(Personality::ALL[..i].iter().all(|q| q.apply(&base) != p.apply(&base)), "{p:?}");
            assert_eq!(Personality::parse(&p.label().to_lowercase()), Some(p));
        }
        assert_eq!(Personality::parse("nobody"), None);
    }

    #[test]
    fn random_generals_depend_on_the_seed_only_and_all_turn_up() {
        assert_eq!(Personality::random(5), Personality::random(5));
        for p in Personality::ALL {
            let n = (0..500).filter(|&s| Personality::random(s) == p).count();
            assert!((60..140).contains(&n), "{p:?}: {n} of 500");
        }
    }

    #[test]
    fn the_generals_of_the_historical_battles_exist() {
        use sim_core::content::*;
        let scenarios = load_scenarios(&find_assets_dir());
        assert!(!scenarios.is_empty());
        for (stem, sc) in scenarios {
            for name in [&sc.generals.0, &sc.generals.1] {
                assert!(Personality::parse(name).is_some(), "{stem}: unknown personality '{name}'");
            }
        }
    }
}
