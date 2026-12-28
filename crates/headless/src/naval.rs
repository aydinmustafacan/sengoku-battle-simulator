//! Battles at sea, admiral against admiral: who wins, how long it takes, what
//! becomes of the ships, how fast it runs, and whether replays hold.
use crate::cli::{wrong, Args};
use naval_ai::{compose_fleet, Admiral, Difficulty};
use naval_core::content::*;
use naval_core::replay::{NavalReplay, NavalReplayPlayer};
use naval_core::*;
use rayon::prelude::*;
use std::time::Instant;

fn difficulty(s: Option<&str>) -> Difficulty {
    match s {
        Some("easy") => Difficulty::Easy,
        Some("hard") => Difficulty::Hard,
        Some("normal") | None => Difficulty::Normal,
        Some(other) => wrong(format_args!("no difficulty '{other}': easy, normal or hard")),
    }
}

/// Fights a battle to its end, or for forty minutes.
fn fight(setup: NavalSetup, lib: ShipLibrary, by: [Difficulty; 2]) -> (NavalBattle, f64) {
    let seed = setup.seed;
    let mut b = NavalBattle::new(setup, lib);
    let mut admirals = [Admiral::new(0, by[0], seed), Admiral::new(1, by[1], seed)];
    let mut order = |b: &mut NavalBattle| {
        for a in &mut admirals {
            for c in a.command(b) {
                let _ = b.issue(a.side(), c);
            }
        }
    };
    order(&mut b);
    let _ = b.issue(0, NavalCommand::StartBattle);
    let mut worst = 0.0f64;
    while b.phase == Phase::Battle && b.tick < 40 * 60 * TICK_HZ as u64 {
        let t = Instant::now();
        order(&mut b);
        b.step();
        worst = worst.max(t.elapsed().as_secs_f64() * 1000.0);
    }
    (b, worst)
}

pub fn run(args: &Args, weather: Weather) {
    let assets = find_assets_dir();
    let (lib, files) = load_ships(&assets);
    let maps = load_sea_maps(&assets);
    let by = [difficulty(args.get("--a")), difficulty(args.get("--b"))];
    let n: u64 = args.num("--battles", 20);
    let budget: u32 = args.num("--budget", 2600);
    let seed: u64 = args.num("--seed", 1);
    let fleet = |flag: &str| {
        args.get(flag).map(|s| {
            let ids: Vec<String> = s.split(',').map(String::from).collect();
            if let Some(bad) = ids.iter().find(|i| lib.index(i).is_none()) {
                wrong(format_args!("no ship '{bad}'"));
            }
            ids
        })
    };
    let given = [fleet("--fleet-a"), fleet("--fleet-b")];
    let only: Vec<&(String, SeaMap)> = match args.get("--map") {
        Some(m) => vec![maps.iter().find(|x| x.0 == m).unwrap_or_else(|| wrong(format_args!("no sea map '{m}'")))],
        None => maps.iter().collect(),
    };
    let mut kinds: Vec<(String, Vec<NavalSetup>)> = vec![];
    if args.has("--scenarios") {
        for (stem, s) in load_naval_scenarios(&assets) {
            let map = &maps.iter().find(|m| m.0 == s.map).unwrap_or_else(|| wrong(format_args!("no sea map '{}'", s.map))).1;
            kinds.push((stem, (0..n).map(|k| NavalSetup { seed: seed + k, ..s.setup(map.clone()) }).collect()));
        }
    } else {
        for (stem, map) in only {
            // Every pair of fleets fights twice, with the sides changed.
            let setups = (0..n)
                .map(|k| {
                    let pick = |i: usize| {
                        given[i].clone().unwrap_or_else(|| {
                            // From battle to battle the fleets differ in size as well.
                            let pair = seed + k / 2 * 2;
                            compose_fleet(&lib, budget * (70 + pair as u32 * 37 % 61) / 100, pair + i as u64)
                        })
                    };
                    let mut ships = [pick(0), pick(if args.has("--mirror") { 0 } else { 1 })];
                    if k % 2 == 1 && given.iter().all(Option::is_none) {
                        ships.reverse();
                    }
                    let [a, b] = ships;
                    NavalSetup {
                        map: map.clone(),
                        fleets: [
                            FleetSetup { name: "South".into(), color: [0.8, 0.1, 0.1], ships: a },
                            FleetSetup { name: "North".into(), color: [0.1, 0.2, 0.8], ships: b },
                        ],
                        seed: seed + k,
                        weather,
                        time_of_day: TimeOfDay::Day,
                        time_limit_s: 1800.0,
                        attacker: None,
                    }
                })
                .collect();
            kinds.push((stem.clone(), setups));
        }
    }
    println!(
        "{:<28} {:>5} {:>5} {:>5} {:>7} {:>6} {:>6} {:>6} {:>6} {:>7} {:>8}",
        "", "south", "north", "draw", "minutes", "sunk", "taken", "adrift", "fled", "men lost", "worst ms"
    );
    let mut broken = 0;
    for (name, setups) in kinds {
        let done: Vec<(NavalBattle, f64)> = setups.into_par_iter().map(|s| fight(s, lib.clone(), by)).collect();
        let wins = |w: Option<u8>| done.iter().filter(|(b, _)| b.result.as_ref().and_then(|r| r.winner) == w).count();
        let m = done.len() as f32;
        let ships = done.iter().map(|(b, _)| b.ships.len()).sum::<usize>() as f32;
        let share = |f: &dyn Fn(&Ship) -> bool| done.iter().flat_map(|(b, _)| &b.ships).filter(|s| f(s)).count() as f32 / ships * 100.0;
        let lost: f32 = done
            .iter()
            .map(|(b, _)| {
                b.men.iter().filter(|m| matches!(m.state, ManState::Dead | ManState::Drowned)).count() as f32 / b.men.len() as f32
            })
            .sum::<f32>()
            / m
            * 100.0;
        println!(
            "{name:<28} {:>5} {:>5} {:>5} {:>7.1} {:>5.0}% {:>5.0}% {:>5.0}% {:>5.0}% {:>7.0}% {:>8.2}",
            wins(Some(0)),
            wins(Some(1)),
            wins(None),
            done.iter().map(|(b, _)| b.time_s()).sum::<f32>() / m / 60.0,
            share(&|s| matches!(s.fate, Fate::Sunk | Fate::Sinking(_))),
            share(&|s| matches!(s.fate, Fate::Taken(_))),
            share(&|s| s.fate == Fate::Adrift),
            share(&|s| s.fate == Fate::Escaped || s.spirit == Spirit::Fleeing && s.in_the_fight()),
            lost,
            done.iter().map(|d| d.1).fold(0.0, f64::max),
        );
        if args.has("--check") {
            for (b, _) in &done {
                let replay = NavalReplay::from_ron(&NavalReplay::from_battle(b, &files).to_ron()).expect("a replay can be read back");
                let (mut again, mut player) = NavalReplayPlayer::start(&replay).expect("a replay starts");
                if !player.run_to_end(&mut again) {
                    println!(
                        "  seed {}: the replay ends in {:016x} instead of {:016x}",
                        b.setup.seed,
                        again.state_hash(),
                        replay.final_hash
                    );
                    broken += 1;
                }
            }
        }
    }
    if args.has("--check") {
        println!("replays: {}", if broken == 0 { "MATCH".to_string() } else { format!("{broken} DIFFER") });
    }
    if broken > 0 {
        std::process::exit(1);
    }
}
