//! `headless evaluate`: how good is an AI where nothing was developed? One kind
//! of novelty at a time, so that a failure says what the AI can't cope with.
//! Look at it to check a result, never to choose between versions.
//!
//!   headless evaluate [--a hard] [--b v4:hard] [--seeds 50] [--only NAME]
use crate::cli::check_only;
use crate::duel::{attacker_more, duel, Spec};
use crate::exam;
use ai::army_cost;
use rand::{RngExt, SeedableRng};
use rand_chacha::ChaCha8Rng;
use sim_core::*;
use std::path::Path;

/// Seeds from here on are played by nothing else.
const SEEDS: u64 = 5_000_000;

/// Other generals than those that Hard's skills were chosen against.
const OPPONENTS: [&str; 6] =
    ["v4:hard/aggressive", "v4:hard/defensive", "v4:hard/cunning", "v3:hard/opportunistic", "v2:hard", "base:hard"];

/// Maps that aren't in the game.
pub fn new_maps() -> Vec<(String, MapDef)> {
    content::load_maps(Path::new(env!("CARGO_MANIFEST_DIR")))
}

/// An army of any mix at all: the game's styles know only three.
fn any_mix(defs: &DefLibrary, budget: u32, max_units: usize, seed: u64) -> Vec<String> {
    let mut rng = ChaCha8Rng::seed_from_u64(seed ^ 0xA2B4);
    let general = "hatamoto".to_string();
    // Cubed: a few kinds make up most of the army.
    let kinds: Vec<(&UnitDef, f32)> =
        defs.defs.iter().filter(|d| d.class != UnitClass::General).map(|d| (d, rng.random::<f32>().powi(3))).collect();
    let mut left = budget.saturating_sub(army_cost(defs, std::slice::from_ref(&general)));
    let mut army = vec![general];
    while army.len() < max_units {
        let can: Vec<_> = kinds.iter().filter(|k| k.0.cost <= left).collect();
        let mut at = rng.random::<f32>() * can.iter().map(|k| k.1).sum::<f32>();
        let next = can.iter().find(|k| {
            at -= k.1;
            at <= 0.0
        });
        let Some((def, _)) = next.or(can.last()) else { break };
        left -= def.cost;
        army.push(def.id.clone());
    }
    army
}

pub fn run(
    maps: &[(String, MapDef)],
    defs: &DefLibrary,
    a: &Spec,
    b: &Spec,
    seeds: u64,
    only: Option<&str>,
    make_setup: impl Fn(MapDef, &DefLibrary, u32, u64) -> BattleSetup + Sync,
) {
    check_only(only, ["new seeds", "new maps", "new mixes", "new opponents", "new starts", "new situations"]);
    let wanted = |name: &str| only.is_none_or(|o| name.contains(o));
    let mixed = |map, defs: &DefLibrary, budget, seed| {
        let mut setup = make_setup(map, defs, budget, seed);
        // The defender gets a smaller one of the same mix, as in every duel.
        let attackers = |x: u32| x * (100 + attacker_more()) / 100;
        setup.armies[0].units = any_mix(defs, attackers(budget), attackers(20) as usize, seed);
        setup
    };
    let show = |what: &str, foe: &Spec, s: crate::duel::Summary| {
        let share = |(sum, n): (f32, u32)| sum / n.max(1) as f32 * 100.0;
        println!(
            "{what:<14} {} v {:<22} {:>5.1}% ± {:>4.1} of {:>3}, attacking {:>5.1}%, defending {:>5.1}%, {} on time",
            a.label(),
            foe.label(),
            s.score * 100.0,
            s.ci95 * 100.0,
            s.wins + s.draws + s.losses,
            share(s.by_role[0]),
            share(s.by_role[1]),
            s.timeouts
        );
    };
    if wanted("new seeds") {
        show("new seeds", b, duel(maps, defs, a, b, seeds, SEEDS, 9000, &make_setup));
    }
    if wanted("new maps") {
        show("new maps", b, duel(&new_maps(), defs, a, b, seeds, SEEDS + 100_000, 9000, &make_setup));
    }
    if wanted("new mixes") {
        show("new mixes", b, duel(maps, defs, a, b, seeds, SEEDS + 200_000, 9000, mixed));
    }
    if wanted("new opponents") {
        for (k, foe) in OPPONENTS.iter().map(|o| Spec::parse(o)).enumerate() {
            let few = seeds.div_ceil(OPPONENTS.len() as u64);
            show("new opponents", &foe, duel(maps, defs, a, &foe, few, SEEDS + 300_000 + 1000 * k as u64, 9000, &make_setup));
        }
    }
    let both = [a.clone(), b.clone()];
    for (name, new) in [("new starts", false), ("new situations", true)] {
        if wanted(name) {
            println!("\nexam, {name}:");
            exam::run(defs, &both, exam::Options { variations: 20, only: None, held_out: true, new, csv: None });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_new_maps_load_and_are_not_in_the_game() {
        let game = content::load_maps(&content::find_assets_dir());
        let new = new_maps();
        assert_eq!(new.len(), 3);
        assert!(new.iter().all(|(stem, _)| game.iter().all(|(g, _)| g != stem)));
    }

    #[test]
    fn any_mix_keeps_to_the_budget() {
        let defs = DefLibrary::builtin();
        let armies: Vec<_> = (0..30).map(|s| any_mix(&defs, 9000, 20, s)).collect();
        assert!(armies.iter().all(|a| army_cost(&defs, a) <= 9000 && a.len() > 8 && a.len() <= 20));
        assert_ne!(armies[0], armies[1]);
    }
}
