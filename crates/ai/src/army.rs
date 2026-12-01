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
                ("yari_cavalry", 11.0),
                ("bow_cavalry", 6.0),
            ],
            ArmyStyle::Missile => &[
                ("yari_ashigaru", 28.0),
                ("yumi_ashigaru", 22.0),
                ("teppo_ashigaru", 18.0),
                ("yumi_samurai", 12.0),
                ("yari_samurai", 8.0),
                ("bow_cavalry", 8.0),
                ("yari_cavalry", 4.0),
            ],
            ArmyStyle::Shock => &[
                ("yari_ashigaru", 14.0),
                ("katana_samurai", 22.0),
                ("naginata_samurai", 12.0),
                ("yari_samurai", 14.0),
                ("yari_cavalry", 22.0),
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
    let weights: Vec<(&str, f32, i64)> = style
        .weights()
        .iter()
        .filter_map(|(id, w)| defs.get(id).map(|d| (*id, *w, d.cost as i64)))
        .collect();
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

pub fn army_cost(defs: &DefLibrary, units: &[String]) -> u32 {
    units.iter().filter_map(|u| defs.get(u)).map(|d| d.cost).sum()
}
