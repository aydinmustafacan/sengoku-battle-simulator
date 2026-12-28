//! Army composition for AI opponents under a point budget.
use rand::RngExt;
use sim_core::DefLibrary;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArmyStyle {
    Balanced,
    Missile,
    Shock,
}

impl ArmyStyle {
    pub fn label(self) -> &'static str {
        match self {
            ArmyStyle::Balanced => "Balanced",
            ArmyStyle::Missile => "Missile-heavy",
            ArmyStyle::Shock => "Shock (samurai & horse)",
        }
    }
    fn weights(self) -> &'static [(&'static str, f32)] {
        match self {
            ArmyStyle::Balanced => &[
                ("yari_ashigaru", 30.0),
                ("yumi_ashigaru", 14.0),
                ("teppo_ashigaru", 8.0),
                ("yari_samurai", 10.0),
                ("katana_samurai", 10.0),
                ("naginata_samurai", 5.0),
                ("yumi_samurai", 6.0),
                ("naginata_monk", 4.0),
                ("yumi_monk", 3.0),
                ("teppo_samurai", 4.0),
                ("yari_cavalry", 8.0),
                ("katana_cavalry", 5.0),
                ("bow_cavalry", 6.0),
            ],
            ArmyStyle::Missile => &[
                ("yari_ashigaru", 28.0),
                ("yumi_ashigaru", 22.0),
                ("teppo_ashigaru", 18.0),
                ("yumi_samurai", 9.0),
                ("yumi_monk", 6.0),
                ("teppo_samurai", 9.0),
                ("yari_samurai", 8.0),
                ("bow_cavalry", 8.0),
                ("yari_cavalry", 4.0),
            ],
            ArmyStyle::Shock => &[
                ("yari_ashigaru", 14.0),
                ("katana_samurai", 22.0),
                ("naginata_samurai", 12.0),
                ("yari_samurai", 14.0),
                ("naginata_monk", 12.0),
                ("yari_cavalry", 14.0),
                ("katana_cavalry", 12.0),
                ("bow_cavalry", 8.0),
                ("yumi_samurai", 8.0),
            ],
        }
    }
}

/// Builds a list of unit ids within `budget` (the general is always included).
pub fn compose_army(defs: &DefLibrary, budget: u32, style: ArmyStyle, rng: &mut impl RngExt, max_units: usize) -> Vec<String> {
    let mut out = vec!["hatamoto".to_string()];
    let mut left = budget.saturating_sub(defs.get("hatamoto").map(|d| d.cost).unwrap_or(0)) as i64;
    let weights: Vec<(&str, f32, i64)> =
        style.weights().iter().filter_map(|(id, w)| defs.get(id).map(|d| (*id, *w, d.cost as i64))).collect();
    // A battle line needs spears: guarantee two levy spear units first.
    for _ in 0..2 {
        if let Some(c) = defs.get("yari_ashigaru").map(|d| d.cost as i64) {
            if left >= c {
                out.push("yari_ashigaru".into());
                left -= c;
            }
        }
    }
    while out.len() < max_units {
        let affordable: Vec<&(&str, f32, i64)> = weights.iter().filter(|w| w.2 <= left).collect();
        if affordable.is_empty() {
            break;
        }
        let total: f32 = affordable.iter().map(|w| w.1).sum();
        let mut r = rng.random::<f32>() * total;
        let mut pick = affordable[0];
        for w in &affordable {
            r -= w.1;
            if r <= 0.0 {
                pick = w;
                break;
            }
        }
        out.push(pick.0.to_string());
        left -= pick.2;
    }
    out
}

/// An army to storm a castle with, or to hold one.
pub fn compose_siege_army(defs: &DefLibrary, budget: u32, attacks: bool, rng: &mut impl RngExt, max_units: usize) -> Vec<String> {
    let (always, more): (&[&str], &[(&str, f32)]) = if attacks {
        (
            &["hatamoto", "ozutsu", "yari_ashigaru", "yumi_ashigaru", "katana_samurai", "mangonel", "yari_ashigaru", "teppo_ashigaru"],
            &[
                ("yari_ashigaru", 26.0),
                ("katana_samurai", 20.0),
                ("naginata_samurai", 10.0),
                ("yari_samurai", 12.0),
                ("yumi_ashigaru", 12.0),
                ("teppo_ashigaru", 6.0),
                ("yumi_samurai", 5.0),
                ("ozutsu", 4.0),
                ("yari_cavalry", 3.0),
            ],
        )
    } else {
        (
            &["hatamoto", "yari_ashigaru", "yumi_ashigaru", "teppo_ashigaru", "yari_ashigaru", "yumi_ashigaru"],
            &[
                ("yari_ashigaru", 24.0),
                ("yumi_ashigaru", 18.0),
                ("teppo_ashigaru", 14.0),
                ("yumi_samurai", 10.0),
                ("yari_samurai", 14.0),
                ("naginata_samurai", 12.0),
                ("katana_samurai", 8.0),
            ],
        )
    };
    let mut left = budget as i64;
    let mut out = Vec::new();
    let cost = |id: &str| defs.get(id).map(|d| d.cost as i64);
    for id in always {
        if let Some(c) = cost(id).filter(|&c| c <= left && out.len() < max_units) {
            left -= c;
            out.push(id.to_string());
        }
    }
    while out.len() < max_units {
        let can: Vec<(&str, f32, i64)> = more.iter().filter_map(|&(id, w)| cost(id).map(|c| (id, w, c))).filter(|w| w.2 <= left).collect();
        let mut r = rng.random::<f32>() * can.iter().map(|w| w.1).sum::<f32>();
        let Some(pick) = can.iter().find(|w| {
            r -= w.1;
            r <= 0.0
        }) else {
            break;
        };
        out.push(pick.0.to_string());
        left -= pick.2;
    }
    out
}

pub fn army_cost(defs: &DefLibrary, units: &[String]) -> u32 {
    units.iter().filter_map(|u| defs.get(u)).map(|d| d.cost).sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::SeedableRng;
    use rand_chacha::ChaCha8Rng;

    #[test]
    fn every_unit_is_fielded_by_some_style() {
        let defs = DefLibrary::builtin();
        for d in &defs.defs {
            let fielded = [ArmyStyle::Balanced, ArmyStyle::Missile, ArmyStyle::Shock].into_iter().any(|style| {
                (0..60).any(|seed| compose_army(&defs, 9000, style, &mut ChaCha8Rng::seed_from_u64(seed), 20).contains(&d.id))
            });
            // Guns and mangonels only go where there are walls.
            let besieges =
                d.engine.is_some() && compose_siege_army(&defs, 9000, true, &mut ChaCha8Rng::seed_from_u64(0), 20).contains(&d.id);
            assert!(fielded || besieges, "nobody fields {}", d.id);
        }
    }

    #[test]
    fn styles_name_units_that_exist() {
        let defs = DefLibrary::builtin();
        for style in [ArmyStyle::Balanced, ArmyStyle::Missile, ArmyStyle::Shock] {
            assert!(style.weights().iter().all(|(id, _)| defs.get(id).is_some()));
        }
    }
}
