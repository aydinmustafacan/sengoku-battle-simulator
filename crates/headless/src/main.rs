//! Headless tools: AI-vs-AI batches, benchmarks and replay verification.
//!
//!   headless ai-vs-ai [--battles N] [--map STEM] [--budget B] [--seed S] [--a easy|normal|hard] [--b ...]
//!   headless bench [--budget B]
//!   headless replay-check [--seed S]
use ai::{compose_army, AiCommander, AiConfig, ArmyStyle, Difficulty};
use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;
use sim_core::content::*;
use sim_core::replay::{Replay, ReplayPlayer};
use sim_core::*;
use std::collections::BTreeMap;
use std::time::Instant;

struct Args(Vec<String>);
impl Args {
    fn get(&self, k: &str) -> Option<&str> {
        self.0.iter().position(|a| a == k).and_then(|i| self.0.get(i + 1)).map(|s| s.as_str())
    }
    fn num<T: std::str::FromStr>(&self, k: &str, d: T) -> T {
        self.get(k).and_then(|v| v.parse().ok()).unwrap_or(d)
    }
}

fn difficulty(s: Option<&str>) -> Difficulty {
    match s {
        Some("easy") => Difficulty::Easy,
        Some("hard") => Difficulty::Hard,
        _ => Difficulty::Normal,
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
    setup_sized(map, defs, budget, seed, 20)
}

fn setup_sized(map: MapDef, defs: &DefLibrary, budget: u32, seed: u64, max_units: usize) -> BattleSetup {
    let mut rng = ChaCha8Rng::seed_from_u64(seed);
    let styles = [ArmyStyle::Balanced, ArmyStyle::Missile, ArmyStyle::Shock];
    let sa = styles[(seed % 3) as usize];
    let sb = styles[((seed / 3) % 3) as usize];
    BattleSetup {
        map,
        armies: [
            ArmySetup { name: format!("South ({})", sa.label()), color: [0.8, 0.15, 0.1], units: compose_army(defs, budget, sa, &mut rng, max_units), no_general: false },
            ArmySetup { name: format!("North ({})", sb.label()), color: [0.1, 0.25, 0.8], units: compose_army(defs, budget, sb, &mut rng, max_units), no_general: false },
        ],
        seed,
        weather: Weather::Clear,
        time_of_day: TimeOfDay::Day,
        time_limit_s: 40.0 * 60.0,
    }
}

fn run_ai_battle(setup: BattleSetup, defs: DefLibrary, da: Difficulty, db: Difficulty) -> (Battle, Outcome) {
    let seed = setup.seed;
    let mut b = Battle::new(setup, defs);
    let mut ais = [
        AiCommander::new(0, AiConfig { difficulty: da, cheat_vision: false }, seed),
        AiCommander::new(1, AiConfig { difficulty: db, cheat_vision: false }, seed + 1),
    ];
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
    let args = Args(std::env::args().skip(1).collect());
    let cmd = args.0.first().cloned().unwrap_or_else(|| "ai-vs-ai".into());
    let assets = find_assets_dir();
    let maps = load_maps(&assets);
    let (defs, units_ron) = load_units(&assets);
    match cmd.as_str() {
        "ai-vs-ai" => {
            let n: u64 = args.num("--battles", 12);
            let budget: u32 = args.num("--budget", 9000);
            let seed0: u64 = args.num("--seed", 1);
            let da = difficulty(args.get("--a"));
            let db = difficulty(args.get("--b"));
            let map_filter = args.get("--map");
            let pool: Vec<&(String, MapDef)> = maps.iter().filter(|(s, _)| map_filter.is_none_or(|f| f == s)).collect();
            let mut wins = [0u32; 3];
            let mut total_dur = 0.0;
            let mut timeouts = 0;
            let mut kills: BTreeMap<String, (u32, u32)> = BTreeMap::new();
            let t0 = Instant::now();
            for k in 0..n {
                let (stem, map) = pool[(k as usize) % pool.len()];
                let mut setup = setup_for(map.clone(), &defs, budget, seed0 + k);
                if args.0.iter().any(|a| a == "--mirror") {
                    setup.armies[1].units = setup.armies[0].units.clone();
                    setup.armies[1].name = setup.armies[1].name.replace("North", "North mirror");
                }
                let names = [setup.armies[0].name.clone(), setup.armies[1].name.clone()];
                let (_, o) = run_ai_battle(setup, defs.clone(), da, db);
                let w = match o.winner { Some(0) => 0, Some(1) => 1, _ => 2 };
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
                    names[0], names[1],
                    match o.winner { Some(s) => names[s as usize].clone(), None => "draw".into() },
                    o.duration, o.reason
                );
            }
            println!("\n== {n} battles in {:.1?}: South({}) {} / North({}) {} / draw {} | avg {:.0}s | timeouts {timeouts}",
                t0.elapsed(), da.label(), wins[0], db.label(), wins[1], wins[2], total_dur / n as f32);
            println!("kills per soldier fielded:");
            for (t, (k, s)) in kills {
                println!("  {t:<18} {:.2}  ({k} kills / {s} fielded)", k as f32 / s.max(1) as f32);
            }
        }
        "bench" => {
            let budget: u32 = args.num("--budget", 22000);
            let map = maps.iter().find(|(s, _)| s == "open_plains").map(|m| m.1.clone()).unwrap_or(MapDef::test_field());
            let setup = setup_sized(map, &defs, budget, 5, 40);
            let mut b = Battle::new(setup, defs.clone());
            let mut ais = [AiCommander::new(0, AiConfig::default(), 1), AiCommander::new(1, AiConfig::default(), 2)];
            b.issue(0, Command::StartBattle).unwrap();
            println!("soldiers: {}  units: {}", b.soldiers.len(), b.units.len());
            let mut worst = 0.0f64;
            let mut total = 0.0f64;
            let ticks = 20 * 240;
            let mut done = 0;
            for _ in 0..ticks {
                if b.phase != Phase::Battle { break; }
                for ai in ais.iter_mut() {
                    for c in ai.think(&b) { let _ = b.issue(ai.side, c); }
                }
                let t = Instant::now();
                b.step();
                let ms = t.elapsed().as_secs_f64() * 1000.0;
                worst = worst.max(ms);
                total += ms;
                done += 1;
            }
            println!("ticks {done}: avg {:.2} ms/tick, worst {:.2} ms  (budget at 20 Hz = 50 ms; realtime x{:.1})", total / done as f64, worst, 50.0 / (total / done as f64));
        }
        "replay-check" => {
            let seed: u64 = args.num("--seed", 77);
            let map = maps[0].1.clone();
            let setup = setup_for(map, &defs, 7000, seed);
            let (b, o) = run_ai_battle(setup, defs.clone(), Difficulty::Normal, Difficulty::Normal);
            let replay = Replay::from_battle(&b, &units_ron);
            let text = replay.to_ron();
            let back = Replay::from_ron(&text).expect("replay parses");
            let mut p = ReplayPlayer::new(&back).expect("replay loads");
            let ok = p.run_to_end();
            println!("battle: {} after {:.0}s, {} commands, hash {:x}", o.reason, o.duration, b.log.len(), o.hash);
            println!("replay: tick {} hash {:x} -> {}", p.battle.tick, p.battle.state_hash(), if ok { "MATCH" } else { "MISMATCH" });
            if !ok { std::process::exit(1); }
        }
        "trace" => {
            let seed: u64 = args.num("--seed", 1);
            let every: u64 = args.num("--every", 60);
            let stem = args.get("--map").unwrap_or("open_plains");
            let map = maps.iter().find(|(s, _)| s == stem).map(|m| m.1.clone()).unwrap_or(MapDef::test_field());
            let setup = setup_for(map, &defs, args.num("--budget", 9000), seed);
            let mut b = Battle::new(setup, defs.clone());
            let mut ais = [AiCommander::new(0, AiConfig::default(), seed), AiCommander::new(1, AiConfig::default(), seed + 1)];
            for ai in ais.iter_mut() { ai.deploy(&mut b); }
            b.issue(0, Command::StartBattle).unwrap();
            while b.phase == Phase::Battle {
                for ai in ais.iter_mut() {
                    for c in ai.think(&b) { let _ = b.issue(ai.side, c); }
                }
                b.step();
                if b.tick.is_multiple_of(20 * every) {
                    println!("===== t={:.0}s", b.time_s());
                    for ai in &ais {
                        println!(" side {} plan {:?} thoughts {:?}", ai.side, ai.plan, ai.thoughts.iter().rev().take(3).collect::<Vec<_>>());
                    }
                    for u in &b.units {
                        if u.alive == 0 { continue; }
                        println!("  s{} {:<22} {:?} {:>3}/{:<3} {:<9} mor {:>5.1} fat {:.2} melee {} ({:.0},{:.0}) {:?}",
                            u.side, u.name, ais[u.side as usize].role_of(u.id), u.alive, u.initial, u.morale_state.label(), u.morale, u.fatigue, u.in_melee, u.centroid.x, u.centroid.y, u.order);
                    }
                }
            }
            println!("{:?}", b.result.map(|r| (r.winner, r.reason, r.duration_s)));
        }
        other => eprintln!("unknown command {other}"),
    }
}
