//! `headless tune`: improves Hard's numbers with CMA-ES by letting it fight.
//!
//!   headless tune --out DIR [--generations 40] [--battles 24] [--only a,b,...]
//!
//! Every candidate of a generation fights the same battles, so that they are
//! compared fairly; the next generation gets new ones. The opponents are mixed,
//! so that it can't learn to beat just one. It never sees the maps in
//! `HELD_OUT` nor seeds from `HELD_OUT_SEED` on: `duel --held-out` checks the
//! result on those.
//!
//! After each generation, DIR/state.ron and DIR/params.txt are written. Running
//! the command again goes on from there.
use crate::cli::wrong;
use crate::cma::Cma;
use crate::duel::{defenders, play, Spec};
use ai::{AiParams, ParamSpec};
use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;
use rayon::prelude::*;
use sim_core::*;
use std::path::Path;
use std::time::Instant;

pub const HELD_OUT: [&str; 2] = ["forest_hills", "shitara_plain"];
pub const HELD_OUT_SEED: u64 = 900_000;
const FIRST_SEED: u64 = 100_000;

const OPPONENTS: [&str; 8] = ["v2:hard", "v2:hard", "hard", "v2:normal", "hard/aggressive", "v2:hard", "base:hard", "hard/cunning"];

/// The numbers that matter most in battles between an attacker and a defender.
const TUNED: [&str; 25] = [
    "assemble",
    "charge",
    "rested",
    "rest_at_most_s",
    "hurry_s",
    "shot_at_s",
    "defended",
    "leave_power",
    "leave_suffering",
    "engage_near",
    "reach",
    "run_from",
    "run_fatigue",
    "rest_hard",
    "matchup",
    "crowding",
    "cav_fatigue",
    "cav_fight_s",
    "cav_withdraw_s",
    "cav_missile",
    "missile_fall_back",
    "hammer",
    "lure",
    "breakthrough",
    "adapt",
];

pub struct Options<'a> {
    pub out: &'a Path,
    pub generations: u32,
    pub battles: usize,
    pub only: Option<&'a str>,
    pub budget: u32,
}

fn specs(only: Option<&str>) -> Result<Vec<ParamSpec>, String> {
    let names: Vec<&str> = only.map_or(TUNED.to_vec(), |o| o.split(',').map(str::trim).collect());
    names.iter().map(|n| AiParams::SPECS.iter().find(|s| s.name == *n).copied().ok_or(format!("no parameter '{n}'"))).collect()
}

fn to_params(specs: &[ParamSpec], point: &[f64]) -> AiParams {
    let mut p = AiParams::default();
    for (s, x) in specs.iter().zip(point) {
        p.set(s.name, s.min + (s.max - s.min) * *x as f32);
    }
    p
}

/// One battle, from the candidate's side: mostly whether it won, and a little
/// how clearly, which tells close candidates apart with fewer battles.
fn score(setup: BattleSetup, defs: &DefLibrary, candidate: &Spec, opponent: &Spec, attacks: bool) -> f64 {
    let (south, north) = if attacks { (candidate, opponent) } else { (opponent, candidate) };
    let us = if attacks { 0u8 } else { 1 };
    let r = play(setup, defs.clone(), south, north);
    let won = match r.winner {
        Some(w) if w == us => 1.0,
        Some(_) => 0.0,
        None => 0.5,
    };
    let margin = r.stats[1 - us as usize].losses - r.stats[us as usize].losses;
    0.75 * won + 0.25 * (0.5 + 0.5 * margin as f64)
}

pub fn tune(
    maps: &[(String, MapDef)],
    defs: &DefLibrary,
    o: Options,
    make_setup: impl Fn(MapDef, &DefLibrary, u32, u64) -> BattleSetup + Sync,
) -> Result<(), String> {
    let specs = specs(o.only).unwrap_or_else(|e| wrong(format_args!("--only: {e}")));
    let maps: Vec<&(String, MapDef)> = maps.iter().filter(|m| !HELD_OUT.contains(&m.0.as_str())).collect();
    std::fs::create_dir_all(o.out).map_err(|e| e.to_string())?;
    let state = o.out.join("state.ron");
    let mut cma = match std::fs::read_to_string(&state) {
        Ok(text) => {
            let cma: Cma = ron::from_str(&text).map_err(|e| format!("{}: {e}", state.display()))?;
            if cma.mean.len() != specs.len() {
                return Err(format!("{} is about {} numbers, not {}", state.display(), cma.mean.len(), specs.len()));
            }
            println!("going on after generation {}", cma.generation);
            cma
        }
        Err(_) => Cma::new(specs.iter().map(|s| ((s.default - s.min) / (s.max - s.min)) as f64).collect(), 0.2),
    };
    while cma.generation < o.generations {
        let t = Instant::now();
        let g = cma.generation as u64;
        let points = cma.ask(cma.population(), &mut ChaCha8Rng::seed_from_u64(0xC3A + g));
        let candidates: Vec<Spec> = points.iter().map(|p| Spec { params: Some(to_params(&specs, p)), ..Spec::parse("hard") }).collect();
        // Also today's numbers, as a yardstick: scores of different
        // generations can't be compared, for the battles differ.
        let today = Spec::parse("hard");
        let everyone: Vec<&Spec> = candidates.iter().chain([&today]).collect();
        let jobs: Vec<(usize, usize)> = (0..o.battles).flat_map(|k| (0..everyone.len()).map(move |c| (c, k))).collect();
        let results: Vec<(usize, f64)> = jobs
            .par_iter()
            .map(|&(c, k)| {
                let seed = FIRST_SEED + g * o.battles as u64 + k as u64;
                let mut setup = make_setup(maps[seed as usize % maps.len()].1.clone(), defs, o.budget, seed);
                if k % 3 != 0 {
                    // Otherwise two armies that have nothing to do with each other.
                    setup.armies[1].units = defenders(&setup.armies[0].units);
                }
                let opponent = Spec::parse(OPPONENTS[(k / 2 + g as usize) % OPPONENTS.len()]);
                (c, score(setup, defs, everyone[c], &opponent, k % 2 == 0))
            })
            .collect();
        let mut totals = vec![0.0; everyone.len()];
        for (c, s) in results {
            totals[c] += s / o.battles as f64;
        }
        let yardstick = totals.pop().unwrap_or(0.0);
        cma.tell(&points, &totals);
        let mean = totals.iter().sum::<f64>() / totals.len() as f64;
        let best = totals.iter().copied().fold(f64::MIN, f64::max);
        println!(
            "generation {:>3}: mean {mean:.3}, best {best:.3}, today's numbers {yardstick:.3}, sigma {:.3}, {:.0?}",
            cma.generation,
            cma.sigma,
            t.elapsed()
        );
        // The state last: it says that the rest is complete.
        let params = to_params(&specs, &cma.mean);
        std::fs::write(o.out.join("params.txt"), params.to_text()).map_err(|e| e.to_string())?;
        let next = o.out.join("state.tmp");
        std::fs::write(&next, ron::to_string(&cma).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        std::fs::rename(&next, &state).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tuned_number_exists_and_starts_at_its_default() {
        let specs = specs(None).unwrap();
        let start: Vec<f64> = specs.iter().map(|s| ((s.default - s.min) / (s.max - s.min)) as f64).collect();
        let (p, d) = (to_params(&specs, &start), AiParams::default());
        for s in AiParams::SPECS {
            let (a, b) = (p.get(s.name).unwrap(), d.get(s.name).unwrap());
            assert!((a - b).abs() < 1e-3 * (s.max - s.min), "{}: {a} vs {b}", s.name);
        }
    }

    #[test]
    fn opponents_and_held_out_maps_exist() {
        for o in OPPONENTS {
            assert!(o.contains(&Spec::parse(o).label()));
        }
        let maps = content::load_maps(&content::find_assets_dir());
        for h in HELD_OUT {
            assert!(maps.iter().any(|m| m.0 == h), "{h}");
        }
    }
}
