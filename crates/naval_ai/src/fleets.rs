//! Fleets for a sum of money.
use naval_core::{ShipLibrary, MAX_SHIPS};
use rand::{RngExt, SeedableRng};
use rand_chacha::ChaCha8Rng;

/// A fleet that costs no more than `budget`; the first ship is the flagship.
pub fn compose_fleet(lib: &ShipLibrary, budget: u32, seed: u64) -> Vec<String> {
    let mut rng = ChaCha8Rng::seed_from_u64(seed ^ 0x5EA);
    // Shares of the money for the types from big to small, by the kind of fleet.
    let kinds: [[f32; 4]; 4] = [[0.0, 0.42, 0.42, 0.16], [0.0, 0.24, 0.60, 0.16], [0.0, 0.28, 0.32, 0.40], [0.38, 0.0, 0.42, 0.20]];
    let kind = kinds[rng.random_range(0..kinds.len())];
    let types = ["tekkosen", "atakebune", "sekibune", "kobaya"];
    let mut left = budget;
    let mut fleet: Vec<usize> = vec![];
    let buy = |i: usize, left: &mut u32, fleet: &mut Vec<usize>| {
        let ok = lib.defs[i].cost <= *left && fleet.len() < MAX_SHIPS;
        if ok {
            *left -= lib.defs[i].cost;
            fleet.push(i);
        }
        ok
    };
    for (id, share) in types.iter().zip(kind) {
        let Some(i) = lib.index(id) else { continue };
        let n = (budget as f32 * share * rng.random_range(0.5..1.5) / lib.defs[i].cost as f32).round() as u32;
        for _ in 0..n {
            buy(i, &mut left, &mut fleet);
        }
    }
    // What is left over, for the best that it still buys.
    for id in &types[1..] {
        while lib.index(id).is_some_and(|i| buy(i, &mut left, &mut fleet)) {}
    }
    fleet.sort_by_key(|&i| std::cmp::Reverse(lib.defs[i].cost));
    fleet.into_iter().map(|i| lib.defs[i].id.clone()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use naval_core::fleet_cost;

    #[test]
    fn fleets_spend_what_they_have_and_no_more() {
        let lib = ShipLibrary::builtin();
        for budget in [1200, 2500, 4000] {
            for seed in 0..30 {
                let f = compose_fleet(&lib, budget, seed);
                let cost = fleet_cost(&lib, &f);
                assert!(cost <= budget && f.len() <= MAX_SHIPS, "{f:?}");
                assert!(cost + 100 > budget || f.len() == MAX_SHIPS, "{f:?} costs {cost} of {budget}");
            }
        }
    }
}
