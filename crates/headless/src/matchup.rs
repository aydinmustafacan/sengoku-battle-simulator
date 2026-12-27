//! `headless matchup`: can an army without a single bow take a hill of archers?
//! Armies of one kind against armies of another, for the same price but for
//! what an attacker may spend more.
//!
//!   headless matchup [--ai v4:hard] [--seeds 40] [--seed 1] [--budget 8000] [--only "70% bows"]
//!
//! The defender is always the AI. The attacker is the AI, or somebody simple who
//! walks up in line and then has everybody charge whoever is nearest.
use crate::arena::dice;
use crate::cli::check_only;
use crate::duel::{attacker_more, Game, Spec};
use crate::stats::grouped_ci;
use rand::RngExt;
use rayon::prelude::*;
use sim_core::*;

type Mix = &'static [&'static str];
/// What is spent on the first mix, and the two mixes.
type Army = (f32, [Mix; 2]);
/// Whether the attacker won, whether time ran out, and what each side lost, in %.
type Outcome = (bool, bool, [f32; 2]);
const SPEARS: Mix = &["yari_ashigaru"];
const MELEE: Mix = &["yari_ashigaru", "yari_samurai", "katana_samurai", "katana_samurai", "naginata_samurai", "yari_cavalry"];
const BOWS: Mix = &["yumi_ashigaru", "yumi_ashigaru", "yumi_samurai"];
const GUNS: Mix = &["teppo_ashigaru"];
const MISSILES: Mix = &["yumi_ashigaru", "teppo_ashigaru", "yumi_samurai"];

/// Spends the budget: this share of it on the first mix, the rest on the second.
fn army(defs: &DefLibrary, budget: u32, max: usize, share: f32, mixes: [Mix; 2], seed: u64) -> Vec<String> {
    let cost = |id: &str| defs.get(id).map_or(u32::MAX, |d| d.cost);
    let mut rng = dice(11, seed);
    let mut units = vec!["hatamoto".to_string()];
    let all = budget.saturating_sub(cost("hatamoto"));
    let first = (all as f32 * share) as u32;
    for (mix, mut left) in mixes.into_iter().zip([first, all - first]) {
        while units.len() < max {
            let can: Vec<_> = mix.iter().filter(|id| cost(id) <= left).collect();
            if can.is_empty() {
                break;
            }
            let id = can[rng.random_range(0..can.len())];
            left -= cost(id);
            units.push(id.to_string());
        }
    }
    units
}

/// Orders of the simple attacker, given every second.
fn rush(b: &Battle) -> Vec<Command> {
    /// From here everybody runs.
    const CHARGE_M: f32 = 90.0;
    let foes: Vec<&Unit> = b.units.iter().filter(|u| u.side == 1 && u.is_active()).collect();
    b.units
        .iter()
        .filter(|u| u.side == 0 && u.is_active() && !u.is_general && !u.in_melee)
        .filter_map(|u| {
            let near = foes.iter().min_by(|x, y| x.centroid.distance(u.centroid).total_cmp(&y.centroid.distance(u.centroid)))?;
            if !b.visible[0][near.id as usize] {
                // An attack on somebody out of sight would be called off.
                let ahead = near.centroid - u.centroid;
                let dest = u.centroid + ahead * (1.0 - (100.0 / ahead.length().max(1.0)).min(0.9));
                let going = matches!(u.order, Order::Move { .. });
                return (!going).then_some(Command::Move {
                    unit: u.id,
                    dest,
                    facing: Some(ahead.normalize_or_zero()),
                    files: None,
                    run: false,
                });
            }
            let run = near.centroid.distance(u.centroid) < CHARGE_M;
            let same = matches!(u.order, Order::Attack { target, run: r } if r == run && b.units[target as usize].is_active());
            (!same).then_some(Command::Attack { unit: u.id, target: near.id, run })
        })
        .collect()
}

fn play(setup: BattleSetup, defs: &DefLibrary, ai: &Spec, simple: bool) -> Outcome {
    let mut g = Game::new(setup, defs.clone(), ai, ai);
    while g.b.phase == Phase::Battle {
        if !simple {
            g.step();
            continue;
        }
        for c in g.ais[1].think(&g.b) {
            let _ = g.b.issue(1, c);
        }
        if g.b.tick.is_multiple_of(TICK_HZ as u64) {
            for c in rush(&g.b) {
                let _ = g.b.issue(0, c);
            }
        }
        g.b.step();
    }
    let lost = [0, 1].map(|s| {
        let mine = || g.b.units.iter().filter(|u| u.side == s);
        100.0 - mine().map(|u| u.alive).sum::<u32>() as f32 / mine().map(|u| u.initial).sum::<u32>().max(1) as f32 * 100.0
    });
    let won = g.b.result.as_ref().and_then(|r| r.winner) == Some(0);
    (won, g.b.time_s() >= TIME_LIMIT_S - 1.0, lost)
}

pub fn run(maps: &[(String, MapDef)], defs: &DefLibrary, ai: &Spec, seeds: u64, seed0: u64, budget: u32, only: Option<&str>) {
    let more = attacker_more();
    let rows: [(&str, Army, Army); 6] = [
        ("melee v 70% bows", (1.0, [MELEE, SPEARS]), (0.7, [BOWS, SPEARS])),
        ("melee v 70% guns", (1.0, [MELEE, SPEARS]), (0.7, [GUNS, SPEARS])),
        ("melee v 70% missiles", (1.0, [MELEE, SPEARS]), (0.7, [MISSILES, SPEARS])),
        ("melee v 35% missiles", (1.0, [MELEE, SPEARS]), (0.35, [MISSILES, MELEE])),
        ("melee v melee", (1.0, [MELEE, SPEARS]), (1.0, [MELEE, SPEARS])),
        ("70% missiles v melee", (0.7, [MISSILES, SPEARS]), (1.0, [MELEE, SPEARS])),
    ];
    check_only(only, rows.iter().map(|r| r.0));
    println!("attacker (+{more}%) v defender, {seeds} battles each | attacker wins | time up | lost by attacker, defender");
    for (name, (share, mixes), (d_share, d_mixes)) in rows {
        if only.is_some_and(|o| !name.contains(o)) {
            continue;
        }
        for simple in [false, true] {
            // Without archers in front of him the simple one tells nothing.
            if simple && name.ends_with("v melee") {
                continue;
            }
            let played: Vec<(u64, Outcome)> = (seed0..seed0 + seeds)
                .into_par_iter()
                .map(|seed| {
                    let side = |name: &str, units| ArmySetup { name: name.into(), color: [0.5; 3], units, no_general: false };
                    let setup = BattleSetup {
                        map: maps[seed as usize % maps.len()].1.clone(),
                        armies: [
                            side("South", army(defs, budget * (100 + more) / 100, max_units(true), share, mixes, seed)),
                            side("North", army(defs, budget, max_units(false), d_share, d_mixes, seed + 1_000_000)),
                        ],
                        seed,
                        weather: Weather::Clear,
                        time_of_day: TimeOfDay::Day,
                        time_limit_s: TIME_LIMIT_S,
                        attacker: Some(0),
                    };
                    (seed, play(setup, defs, ai, simple))
                })
                .collect();
            let wins: Vec<(u64, f32)> = played.iter().map(|(s, p)| (*s, p.0 as u32 as f32 * 100.0)).collect();
            let (mean, ci) = grouped_ci(&wins);
            let share = |f: &dyn Fn(&Outcome) -> f32| played.iter().map(|p| f(&p.1)).sum::<f32>() / played.len().max(1) as f32;
            println!(
                "{name:<21} {:<8} | {mean:>5.1}% ± {ci:>4.1} | {:>3.0}% | {:>3.0}% {:>3.0}%",
                if simple { "charges" } else { "AI" },
                share(&|p| p.1 as u32 as f32 * 100.0),
                share(&|p| p.2[0]),
                share(&|p| p.2[1]),
            );
        }
    }
}
