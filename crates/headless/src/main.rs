//! Headless tools: AI-vs-AI batches, benchmarks and replay verification.
//!
//!   headless ai-vs-ai [--battles N] [--map STEM] [--budget B] [--seed S] [--a easy|normal|hard] [--b ...]
//!   headless bench [--budget B]
//!   headless replay-check [--seed S]
//!   headless duel --a hard --b base:hard [--seeds N] [--map STEM] [--budget B] [--seed S]
//!   headless tune --out DIR [--generations N] [--battles N] [--only a,b]
//!   headless lab [--fights N] [--only NAME] [--csv FILE]
//!   headless balance --try "RULES; RULES" [--seeds N] [--csv FILE]
//!   headless matchup [--ai v4:hard] [--seeds N] [--budget N]   # melee against missile armies
//!   headless evaluate [--a hard] [--b v4:hard] [--seeds N] [--only NAME]
//!   headless siege [--battles N] [--map STEM] [--budget B] [--trace]   # AIs around castles
//!   headless naval [--battles N] [--a easy|normal|hard] [--b ...] [--map STEM] [--budget B]
//!                  [--fleet-a kobaya,sekibune] [--fleet-b ...] [--mirror] [--scenarios] [--check]
//!   headless scenarios [--battles N] [--a ...] [--b ...]
//!
//! `--rules missile_lethality=0.7,rally_time=2` plays by other combat rules than
//! those in units.ron (see `sim_core::CombatRules`); `original` stands for the
//! first balance. `--units FILE` reads another units.ron.
//!
//! Exit codes: 0 done, 1 the check failed, 2 wrong arguments (see `cli`).
mod anatomy;
mod arena;
mod balance;
mod cli;
mod cma;
mod contact;
mod duel;
mod evaluate;
mod exam;
mod fights;
mod lab;
mod learn;
mod matchup;
mod naval;
mod regret;
mod siege;
mod stats;
mod tune;

use ai::{compose_army, AiCommander, AiConfig, AiParams, ArmyStyle, Difficulty};
use cli::{wrong, Args};
use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;
use rayon::prelude::*;
use sim_core::content::*;
use sim_core::replay::{Replay, ReplayPlayer};
use sim_core::*;
use std::collections::BTreeMap;
use std::time::Instant;

fn difficulty(s: Option<&str>) -> Difficulty {
    match s {
        Some("easy") => Difficulty::Easy,
        Some("hard") => Difficulty::Hard,
        Some("normal") | None => Difficulty::Normal,
        Some(other) => wrong(format_args!("no difficulty '{other}': easy, normal or hard")),
    }
}

/// The numbers in `--params FILE`, if given.
fn params_file(args: &Args) -> Option<AiParams> {
    let path = args.get("--params")?;
    let read = std::fs::read_to_string(path).map_err(|e| e.to_string());
    Some(read.and_then(|t| AiParams::from_text(&t)).unwrap_or_else(|e| wrong(format_args!("{path}: {e}"))))
}

/// The map in `--map STEM`, if given.
fn map_flag<'a>(args: &'a Args, maps: &[(String, MapDef)]) -> Option<&'a str> {
    let stem = args.get("--map")?;
    if !maps.iter().any(|(s, _)| s == stem) {
        let all: Vec<&str> = maps.iter().map(|(s, _)| s.as_str()).collect();
        wrong(format_args!("no map '{stem}'; there are: {}", all.join(", ")));
    }
    Some(stem)
}

/// `--weather`, clear by default.
fn weather() -> Weather {
    let args: Vec<String> = std::env::args().collect();
    match args.iter().position(|a| a == "--weather").and_then(|i| args.get(i + 1)).map(String::as_str) {
        Some("rain") => Weather::Rain,
        Some("fog") => Weather::Fog,
        Some("clear") | None => Weather::Clear,
        Some(other) => wrong(format_args!("no weather '{other}': clear, rain or fog")),
    }
}

pub struct Outcome {
    winner: Option<u8>,
    duration: f32,
    reason: String,
    hash: u64,
    kills_by_type: BTreeMap<String, (u32, u32)>,
}

fn setup_for(map: MapDef, defs: &DefLibrary, budget: u32, seed: u64) -> BattleSetup {
    // South attacks.
    let attackers = |x: u32| x * (100 + duel::attacker_more()) / 100;
    setup_sized(map, defs, [attackers(budget), budget], seed, [attackers(20), 20].map(|n| n as usize))
}

fn setup_sized(map: MapDef, defs: &DefLibrary, budget: [u32; 2], seed: u64, max_units: [usize; 2]) -> BattleSetup {
    let mut rng = ChaCha8Rng::seed_from_u64(seed);
    let styles = [ArmyStyle::Balanced, ArmyStyle::Missile, ArmyStyle::Shock];
    let sa = styles[(seed % 3) as usize];
    let sb = styles[((seed / 3) % 3) as usize];
    BattleSetup {
        map,
        armies: [
            ArmySetup {
                name: format!("South ({})", sa.label()),
                color: [0.8, 0.15, 0.1],
                units: compose_army(defs, budget[0], sa, &mut rng, max_units[0]),
                no_general: false,
            },
            ArmySetup {
                name: format!("North ({})", sb.label()),
                color: [0.1, 0.25, 0.8],
                units: compose_army(defs, budget[1], sb, &mut rng, max_units[1]),
                no_general: false,
            },
        ],
        seed,
        weather: weather(),
        time_of_day: TimeOfDay::Day,
        time_limit_s: TIME_LIMIT_S,
        attacker: Some(0),
    }
}

fn run_ai_battle(setup: BattleSetup, defs: DefLibrary, da: Difficulty, db: Difficulty) -> (Battle, Outcome) {
    let seed = setup.seed;
    let mut b = Battle::new(setup, defs);
    let mut ais = [AiCommander::new(0, AiConfig::new(da), seed), AiCommander::new(1, AiConfig::new(db), seed + 1)];
    for ai in ais.iter_mut() {
        ai.deploy(&mut b);
    }
    b.issue(0, Command::StartBattle).unwrap();
    while b.phase == Phase::Battle {
        for ai in ais.iter_mut() {
            for c in ai.think(&b) {
                let _ = b.issue(ai.side, c);
            }
        }
        b.step();
    }
    let r = b.result.clone().unwrap();
    let mut kills_by_type: BTreeMap<String, (u32, u32)> = BTreeMap::new();
    for u in &b.units {
        let e = kills_by_type.entry(b.defs.defs[u.def].id.clone()).or_default();
        e.0 += u.kills;
        e.1 += u.initial;
    }
    let out = Outcome { winner: r.winner, duration: r.duration_s, reason: r.reason.clone(), hash: b.state_hash(), kills_by_type };
    (b, out)
}

fn main() {
    let args = Args::from_env();
    let problems = args.problems();
    if !problems.is_empty() {
        wrong(problems.join("\n"));
    }
    // Read deep inside the battles: a mistake should show before they start.
    weather();
    duel::attacker_more();
    let cmd = args.command();
    let assets = find_assets_dir();
    // Castles have a command of their own; all others are about open fields.
    let (castles, maps): (Vec<_>, Vec<_>) = load_maps(&assets).into_iter().partition(|(_, m)| m.castle.is_some());
    let (mut defs, units_ron) = load_units(&assets);
    if let Some(file) = args.get("--units") {
        let read = std::fs::read_to_string(file).map_err(|e| e.to_string()).and_then(|t| DefLibrary::from_ron(&t));
        defs = read.unwrap_or_else(|e| wrong(format_args!("--units {file}: {e}")));
    }
    if let Some(changes) = args.get("--rules") {
        // A replay takes its rules from units.ron.
        let changed = if cmd == "replay-check" { Err("replays go by units.ron".into()) } else { defs.rules.with(changes) };
        defs.rules = changed.unwrap_or_else(|e| wrong(format_args!("--rules: {e}")));
    }
    match cmd {
        "ai-vs-ai" => {
            let n: u64 = args.num("--battles", 12);
            let budget: u32 = args.num("--budget", 9000);
            let seed0: u64 = args.num("--seed", 1);
            let da = difficulty(args.get("--a"));
            let db = difficulty(args.get("--b"));
            let map_filter = map_flag(&args, &maps);
            let pool: Vec<&(String, MapDef)> = maps.iter().filter(|(s, _)| map_filter.is_none_or(|f| f == s)).collect();
            let mut wins = [0u32; 3];
            let mut total_dur = 0.0;
            let mut timeouts = 0;
            let mut kills: BTreeMap<String, (u32, u32)> = BTreeMap::new();
            let t0 = Instant::now();
            for k in 0..n {
                let (stem, map) = pool[(k as usize) % pool.len()];
                let mut setup = setup_for(map.clone(), &defs, budget, seed0 + k);
                if args.has("--mirror") {
                    setup.armies[1].units = setup.armies[0].units.clone();
                    setup.armies[1].name = setup.armies[1].name.replace("North", "North mirror");
                }
                let names = [setup.armies[0].name.clone(), setup.armies[1].name.clone()];
                let (_, o) = run_ai_battle(setup, defs.clone(), da, db);
                let w = match o.winner {
                    Some(0) => 0,
                    Some(1) => 1,
                    _ => 2,
                };
                wins[w] += 1;
                total_dur += o.duration;
                if o.reason.contains("Time") {
                    timeouts += 1;
                }
                for (t, (kk, s)) in o.kills_by_type {
                    let e = kills.entry(t).or_default();
                    e.0 += kk;
                    e.1 += s;
                }
                println!(
                    "#{k:<3} {stem:<16} {} vs {} -> {} ({:.0}s) {}",
                    names[0],
                    names[1],
                    match o.winner {
                        Some(s) => names[s as usize].clone(),
                        None => "draw".into(),
                    },
                    o.duration,
                    o.reason
                );
            }
            println!(
                "\n== {n} battles in {:.1?}: South({}) {} / North({}) {} / draw {} | avg {:.0}s | timeouts {timeouts}",
                t0.elapsed(),
                da.label(),
                wins[0],
                db.label(),
                wins[1],
                wins[2],
                total_dur / n as f32
            );
            println!("kills per soldier fielded:");
            for (t, (k, s)) in kills {
                println!("  {t:<18} {:.2}  ({k} kills / {s} fielded)", k as f32 / s.max(1) as f32);
            }
        }
        "bench" => {
            let budget: u32 = args.num("--budget", 22000);
            let map = maps.iter().find(|(s, _)| s == "open_plains").map(|m| m.1.clone()).unwrap_or(MapDef::test_field());
            let setup = setup_sized(map, &defs, [budget; 2], 5, [40; 2]);
            let mut b = Battle::new(setup, defs.clone());
            let mut ais =
                [AiCommander::new(0, AiConfig::new(Difficulty::Hard), 1), AiCommander::new(1, AiConfig::new(Difficulty::Hard), 2)];
            b.issue(0, Command::StartBattle).unwrap();
            println!("soldiers: {}  units: {}", b.soldiers.len(), b.units.len());
            let mut worst = 0.0f64;
            let mut total = 0.0f64;
            let mut thinking = 0.0f64;
            let ticks = 20 * 240;
            let mut done = 0;
            for _ in 0..ticks {
                if b.phase != Phase::Battle {
                    break;
                }
                for ai in ais.iter_mut() {
                    let t = Instant::now();
                    let orders = ai.think(&b);
                    thinking = thinking.max(t.elapsed().as_secs_f64() * 1000.0);
                    for c in orders {
                        let _ = b.issue(ai.side, c);
                    }
                }
                let t = Instant::now();
                b.step();
                let ms = t.elapsed().as_secs_f64() * 1000.0;
                worst = worst.max(ms);
                total += ms;
                done += 1;
            }
            println!(
                "ticks {done}: avg {:.2} ms/tick, worst {:.2} ms  (budget at 20 Hz = 50 ms; realtime x{:.1})",
                total / done as f64,
                worst,
                50.0 / (total / done as f64)
            );
            println!("one Hard AI thinking: worst {thinking:.2} ms");
        }
        "replay-check" => {
            let seed: u64 = args.num("--seed", 77);
            let map = maps[0].1.clone();
            let setup = setup_for(map, &defs, 7000, seed);
            let (b, o) = run_ai_battle(setup, defs.clone(), Difficulty::Normal, Difficulty::Normal);
            let replay = Replay::from_battle(&b, &units_ron);
            let text = replay.to_ron();
            let back = Replay::from_ron(&text).expect("replay parses");
            let (mut b2, mut p) = ReplayPlayer::start(&back).expect("replay loads");
            let ok = p.run_to_end(&mut b2);
            println!("battle: {} after {:.0}s, {} commands, hash {:x}", o.reason, o.duration, b.log.len(), o.hash);
            println!("replay: tick {} hash {:x} -> {}", b2.tick, b2.state_hash(), if ok { "MATCH" } else { "MISMATCH" });
            if !ok {
                std::process::exit(1);
            }
        }
        "trace" => {
            let seed: u64 = args.num("--seed", 1);
            let every: u64 = args.num("--every", 60);
            let stem = map_flag(&args, &maps).unwrap_or("open_plains");
            let map = maps.iter().find(|(s, _)| s == stem).map(|m| m.1.clone()).unwrap_or(MapDef::test_field());
            let setup = setup_for(map, &defs, args.num("--budget", 9000), seed);
            let mut b = Battle::new(setup, defs.clone());
            let mut ais = [AiCommander::new(0, AiConfig::default(), seed), AiCommander::new(1, AiConfig::default(), seed + 1)];
            for ai in ais.iter_mut() {
                ai.deploy(&mut b);
            }
            b.issue(0, Command::StartBattle).unwrap();
            while b.phase == Phase::Battle {
                for ai in ais.iter_mut() {
                    for c in ai.think(&b) {
                        let _ = b.issue(ai.side, c);
                    }
                }
                b.step();
                if b.tick.is_multiple_of(20 * every) {
                    println!("===== t={:.0}s", b.time_s());
                    for ai in &ais {
                        println!(
                            " side {} plan {:?} thoughts {:?}",
                            ai.side,
                            ai.plan,
                            ai.thoughts.iter().rev().take(3).collect::<Vec<_>>()
                        );
                    }
                    for u in &b.units {
                        if u.alive == 0 {
                            continue;
                        }
                        println!(
                            "  s{} {:<22} {:?} {:>3}/{:<3} {:<9} mor {:>5.1} fat {:.2} melee {} ({:.0},{:.0}) {:?}",
                            u.side,
                            u.name,
                            ais[u.side as usize].role_of(u.id),
                            u.alive,
                            u.initial,
                            u.morale_state.label(),
                            u.morale,
                            u.fatigue,
                            u.in_melee,
                            u.centroid.x,
                            u.centroid.y,
                            u.order
                        );
                    }
                }
            }
            println!("{:?}", b.result.map(|r| (r.winner, r.reason, r.duration_s)));
        }
        "duel" => {
            let mut a = duel::Spec::parse(args.get("--a").unwrap_or("hard"));
            let bspec = duel::Spec::parse(args.get("--b").unwrap_or("base:hard"));
            a.params = params_file(&args);
            let seeds: u64 = args.num("--seeds", 40);
            let budget: u32 = args.num("--budget", 9000);
            // The maps and seeds that `tune` never uses.
            let held_out = args.has("--held-out");
            let seed0: u64 = args.num("--seed", 1) + if held_out { tune::HELD_OUT_SEED } else { 0 };
            let map_filter = map_flag(&args, &maps);
            let wanted = |s: &str| map_filter.is_none_or(|f| f == s) && (!held_out || tune::HELD_OUT.contains(&s));
            let pool: Vec<(String, MapDef)> = maps.iter().filter(|(s, _)| wanted(s)).cloned().collect();
            if pool.is_empty() {
                wrong(format_args!("--held-out only plays on: {}", tune::HELD_OUT.join(", ")));
            }
            let t0 = Instant::now();
            let s = duel::duel(&pool, &defs, &a, &bspec, seeds, seed0, budget, setup_for);
            println!(
                "{} vs {}: score {:.1}% ± {:.1} (95% CI) | W {} D {} L {} | {} battles in {:.0?} | avg {:.0}s, timeouts {}",
                a.label(),
                bspec.label(),
                s.score * 100.0,
                s.ci95 * 100.0,
                s.wins,
                s.draws,
                s.losses,
                s.wins + s.draws + s.losses,
                t0.elapsed(),
                s.avg_duration,
                s.timeouts
            );
            let share = |(sum, n): (f32, u32)| sum / n.max(1) as f32 * 100.0;
            let attacker = share(s.by_role[0]);
            // Against itself an AI plays both roles in every battle.
            let defender = if a == bspec { 100.0 - attacker } else { share(s.by_role[1]) };
            println!("  losses: {} lost {:+.1} ± {:.1} points less of its army", a.label(), s.margin * 100.0, s.margin_ci95 * 100.0);
            println!("  {} score as attacker {attacker:.1}%, as defender {defender:.1}%", a.label());
            println!("  {} score by the plans it used:", a.label());
            for (k, (sum, n)) in &s.by_plan {
                println!("    {:>5.1}% of {:>3}  {k}", sum / *n as f32 * 100.0, n);
            }
            for (k, (sum, n)) in &s.by_manoeuvre {
                let ends: Vec<String> = s.outcomes.iter().filter(|o| &o.0 .0 == k).map(|(o, n)| format!("{} x{n}", o.1)).collect();
                println!("    {:>5.1}% of {:>3}  {k}: {}", sum / *n as f32 * 100.0, n, ends.join(", "));
            }
            for (who, spec) in [(0, &a), (1, &bspec)] {
                println!(
                    "  {:<12} infantry time in forest {:>4.1}% | soldiers lost {:>4.1}% | plans {:?}",
                    spec.label(),
                    s.forest[who] * 100.0,
                    s.loss_rate[who] * 100.0,
                    s.plan_counts[who]
                );
                let [walk, trot, canter, gallop] = s.gaits[who].map(|x| x / s.gaits[who].iter().sum::<f32>().max(1.0) * 100.0);
                let (tired, fights) = s.horse_tired[who];
                println!(
                    "  {:<12} horses on the move: walk {walk:.0}% trot {trot:.0}% canter {canter:.0}% gallop {gallop:.0}% | {fights} fights, begun {:.0}% tired",
                    spec.label(),
                    tired / fights.max(1) as f32 * 100.0
                );
            }
        }
        "tune" => {
            let options = tune::Options {
                out: std::path::Path::new(args.get("--out").unwrap_or("target/tune")),
                generations: args.num("--generations", 40),
                battles: args.num("--battles", 24),
                only: args.get("--only"),
                budget: args.num("--budget", 9000),
            };
            if let Err(e) = tune::tune(&maps, &defs, options, setup_for) {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
        "duel-trace" => {
            // One battle of a duel, printed: --a/--b/--map as for duel, --seed S, --swap, --every SECS.
            let mut a = duel::Spec::parse(args.get("--a").unwrap_or("hard"));
            let bspec = duel::Spec::parse(args.get("--b").unwrap_or("easy"));
            a.params = params_file(&args);
            let seed: u64 = args.num("--seed", 1);
            let mut pool: Vec<(String, MapDef)> = maps.clone();
            if let Some(m) = map_flag(&args, &maps) {
                pool.retain(|(s, _)| s == m);
            }
            let (stem, map) = &pool[(seed as usize) % pool.len()];
            let mut setup = setup_for(map.clone(), &defs, args.num("--budget", 9000), seed);
            setup.armies[1].units = duel::defenders(&setup.armies[0].units);
            let swap = args.has("--swap");
            let (s, n) = if swap { (bspec, a) } else { (a, bspec) };
            println!("map {stem}, south {} north {}", s.label(), n.label());
            let r = duel::play_traced(setup, defs.clone(), &s, &n, args.num("--every", 60));
            println!("winner {:?} after {:.0}s: {}", r.winner, r.duration, r.reason);
        }
        "lab" => lab::run(&defs, args.num("--fights", 60), args.get("--only"), args.get("--csv")),
        "anatomy" => {
            let spec = |k| duel::Spec::parse(args.get(k).unwrap_or("v4:hard"));
            anatomy::run(&maps, &defs, (&spec("--a"), &spec("--b")), args.num("--seeds", 20), args.get("--csv"), setup_for);
        }
        "exam" => {
            let mut a = duel::Spec::parse(args.get("--a").unwrap_or("hard"));
            a.params = params_file(&args);
            let ais: Vec<duel::Spec> = [Some(a), args.get("--b").map(duel::Spec::parse)].into_iter().flatten().collect();
            let o = exam::Options {
                variations: args.num("--variations", 20),
                only: args.get("--only"),
                held_out: args.has("--held-out"),
                new: args.has("--new"),
                csv: args.get("--csv"),
            };
            exam::run(&defs, &ais, o);
        }
        "balance" => {
            let o = balance::Options {
                ai: duel::Spec::parse(args.get("--ai").unwrap_or("v4:hard")),
                tries: args.get("--try").unwrap_or(""),
                seeds: args.num("--seeds", 40),
                seed: args.num("--seed", 1),
                fights: args.num("--fights", 40),
                budget: args.num("--budget", 9000),
                csv: args.get("--csv"),
            };
            if let Err(e) = balance::run(&maps, &defs, o, setup_for) {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
        "matchup" => {
            let ai = duel::Spec::parse(args.get("--ai").unwrap_or("v4:hard"));
            matchup::run(&maps, &defs, &ai, args.num("--seeds", 40), args.num("--seed", 1), args.num("--budget", 8000), args.get("--only"));
        }
        "evaluate" => {
            let spec = |k, d| duel::Spec::parse(args.get(k).unwrap_or(d));
            evaluate::run(
                &maps,
                &defs,
                &spec("--a", "hard"),
                &spec("--b", "v4:hard"),
                args.num("--seeds", 50),
                args.get("--only"),
                setup_for,
            );
        }
        "regret" => {
            let spec = |k| duel::Spec::parse(args.get(k).unwrap_or("v3:hard"));
            let side = match args.get("--role") {
                Some("attacker") | None => 0,
                Some("defender") => 1,
                Some(other) => wrong(format_args!("no role '{other}': attacker or defender")),
            };
            let o = regret::Options {
                battles: args.num("--battles", 14),
                csv: args.get("--csv"),
                for_s: args.num("--for", 60.0),
                horizon_s: args.num("--horizon", 150.0),
            };
            regret::run(&maps, &defs, (&spec("--a"), &spec("--b")), side, o, setup_for);
        }
        "forks" => {
            let ours: Vec<(String, MapDef)> = maps.iter().filter(|(m, _)| !tune::HELD_OUT.contains(&m.as_str())).cloned().collect();
            let foes: Vec<duel::Spec> = args.get("--foes").unwrap_or("v3:hard,v3:hard,hard").split(',').map(duel::Spec::parse).collect();
            let o = learn::ForkOptions {
                battles: args.num("--battles", 20),
                seed: args.num("--seed", 20_000),
                tries: args.num("--tries", 2),
                for_s: args.num("--for", 20.0),
                horizon_s: args.num("--horizon", 120.0),
                csv: args.get("--csv").unwrap_or("forks.csv"),
            };
            learn::forks(&ours, &defs, &duel::Spec::parse(args.get("--a").unwrap_or("hard")), &foes, o, setup_for);
        }
        "learn" => {
            let fresh = args.get("--fresh").map(learn::read);
            learn::learn(&learn::read(args.get("--data").unwrap_or("forks.csv")), fresh.as_deref(), args.get("--out"));
        }
        "fights" => fights::run(&defs, args.num("--n", 2000), args.num("--seed", 1), args.get("--csv")),
        "naval" => naval::run(&args, weather()),
        "scenarios" => {
            // Who wins the historical battles, over many seeds.
            let n: u64 = args.num("--battles", 20);
            let (da, db) = (difficulty(args.get("--a")), difficulty(args.get("--b")));
            for (stem, sc) in load_scenarios(&assets).into_iter().filter(|(_, sc)| !sc.tutorial) {
                let map = &maps.iter().chain(&castles).find(|(m, _)| *m == sc.map).expect("the scenario's map").1;
                let outcomes: Vec<Outcome> = (0..n)
                    .into_par_iter()
                    .map(|seed| {
                        let setup = BattleSetup {
                            map: map.clone(),
                            armies: sc.armies.clone(),
                            seed,
                            weather: sc.weather,
                            time_of_day: sc.time_of_day,
                            time_limit_s: sc.time_limit_s,
                            attacker: Some(sc.attacker),
                        };
                        run_ai_battle(setup, defs.clone(), da, db).1
                    })
                    .collect();
                let won = outcomes.iter().filter(|o| o.winner == Some(sc.attacker)).count();
                let timeouts = outcomes.iter().filter(|o| o.reason.contains("Time")).count();
                let minutes = outcomes.iter().map(|o| o.duration).sum::<f32>() / n as f32 / 60.0;
                println!(
                    "{stem}: the attacker ({}) won {won} of {n}, {timeouts} on time, avg {minutes:.0} min",
                    sc.armies[sc.attacker as usize].name
                );
            }
        }
        "siege" => siege::run(&castles, &defs, &args),
        other => unreachable!("{other} is in cli::COMMANDS but not here"),
    }
}
