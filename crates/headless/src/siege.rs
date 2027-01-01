//! Sieges between two AIs: who wins, how, and how long it takes.
use crate::cli::Args;
use crate::{difficulty, map_flag, weather};
use ai::{compose_siege_army, AiCommander, AiConfig};
use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;
use rayon::prelude::*;
use sim_core::*;

struct Outcome {
    attacker_won: bool,
    reason: String,
    minutes: f32,
    breaches: usize,
    burnt: usize,
    /// Buildings burnt down or shot to pieces, and powder stores that blew up.
    houses: usize,
    blasts: usize,
    gates: usize,
    fallen: usize,
    losses: [f32; 2],
}

pub fn run(maps: &[(String, MapDef)], defs: &DefLibrary, args: &Args) {
    let n: u64 = args.num("--battles", 12);
    let (seed0, budget): (u64, u32) = (args.num("--seed", 1), args.num("--budget", 6000));
    let more: u32 = args.num("--attacker-more", STORMERS_MORE);
    let trace = args.has("--trace").then(|| args.num("--every", 60u64));
    let wanted = map_flag(args, maps);
    let ais = [difficulty(args.get("--a")), difficulty(args.get("--b"))];
    for (stem, map) in maps.iter().filter(|(s, _)| wanted.is_none_or(|w| w == s)) {
        let play = |k: u64| {
            let seed = seed0 + k;
            let mut rng = ChaCha8Rng::seed_from_u64(seed);
            let mut army = |attacks: bool| ArmySetup {
                name: if attacks { "Attacker" } else { "Garrison" }.into(),
                color: [0.5; 3],
                units: compose_siege_army(defs, if attacks { budget * (100 + more) / 100 } else { budget }, attacks, &mut rng, 30),
                no_general: false,
            };
            let setup = BattleSetup {
                map: map.clone(),
                armies: [army(true), army(false)],
                seed,
                weather: weather(),
                time_of_day: TimeOfDay::Day,
                time_limit_s: TIME_LIMIT_S,
                attacker: Some(0),
            };
            fight(setup, defs, ais, trace)
        };
        let all: Vec<Outcome> = if trace.is_some() { (0..n).map(play).collect() } else { (0..n).into_par_iter().map(play).collect() };
        let mean = |f: &dyn Fn(&Outcome) -> f32| all.iter().map(f).sum::<f32>() / n as f32;
        println!(
            "{stem}: the attacker won {} of {n}, avg {:.0} min | walls breached {:.1}, burnt down {:.1}, buildings lost {:.1}, powder blown up {:.1}, gates taken {:.1}, men fallen {:.0} | lost {:.0}% and {:.0}%",
            all.iter().filter(|o| o.attacker_won).count(),
            mean(&|o| o.minutes),
            mean(&|o| o.breaches as f32),
            mean(&|o| o.burnt as f32),
            mean(&|o| o.houses as f32),
            mean(&|o| o.blasts as f32),
            mean(&|o| o.gates as f32),
            mean(&|o| o.fallen as f32),
            mean(&|o| o.losses[0] * 100.0),
            mean(&|o| o.losses[1] * 100.0),
        );
        for (k, o) in all.iter().enumerate() {
            println!("  #{k:<2} {:>4.1} min  {}", o.minutes, o.reason);
        }
    }
}

fn fight(setup: BattleSetup, defs: &DefLibrary, ais: [ai::Difficulty; 2], trace: Option<u64>) -> Outcome {
    let seed = setup.seed;
    let mut b = Battle::new(setup, defs.clone());
    let mut ais = [0, 1].map(|s| AiCommander::new(s as u8, AiConfig::new(ais[s]), seed + s as u64));
    for ai in &mut ais {
        ai.deploy(&mut b);
    }
    b.issue(0, Command::StartBattle).expect("a battle in deployment can start");
    let (mut burnt, mut gates, mut blasts) = (0, 0, 0);
    while b.phase == Phase::Battle {
        for ai in &mut ais {
            for c in ai.think(&b) {
                let _ = b.issue(ai.side, c);
            }
        }
        b.step();
        for e in &b.events {
            match e {
                BattleEvent::PieceFell { burnt: true, .. } => burnt += 1,
                BattleEvent::GateTaken { .. } => gates += 1,
                BattleEvent::Explosion { .. } => blasts += 1,
                _ => {}
            }
        }
        if trace.is_some_and(|every| b.tick.is_multiple_of(every * TICK_HZ as u64)) {
            report(&b, &ais);
        }
    }
    let r = b.result.as_ref().expect("the battle is over");
    let castle = b.terrain.castle.as_ref().expect("a siege has a castle");
    let lost = |s: usize| r.dead[s] as f32 / r.initial[s] as f32;
    Outcome {
        attacker_won: r.winner == Some(0),
        reason: r.reason.clone(),
        minutes: r.duration_s / 60.0,
        breaches: castle.pieces.iter().filter(|p| p.kind == PieceKind::Wall && !p.stands()).count(),
        burnt,
        houses: castle.pieces.iter().filter(|p| p.building().is_some() && !p.stands()).count(),
        blasts,
        gates,
        fallen: b.soldiers.iter().filter(|s| s.fall.is_some()).count(),
        losses: [lost(0), lost(1)],
    }
}

fn report(b: &Battle, ais: &[AiCommander; 2]) {
    println!("== {:.0} s, top held {:.0} s", b.time_s(), b.top_held);
    for ai in ais {
        println!("   {:?}", ai.thoughts);
    }
    for u in b.units.iter().filter(|u| u.alive > 0) {
        println!(
            "  s{} {:<24} {:>3}/{:<3} {:<9} mor {:>5.1} fat {:.2} {} level {} ({:.0},{:.0}) {:?}",
            u.side,
            u.name,
            u.alive,
            u.initial,
            u.morale_state.label(),
            u.morale,
            u.fatigue,
            if u.in_melee { "melee" } else { "     " },
            b.terrain.level_at(u.centroid),
            u.centroid.x,
            u.centroid.y,
            u.order
        );
    }
    let castle = b.terrain.castle.as_ref().expect("a siege has a castle");
    for p in castle.pieces.iter().filter(|p| p.alight() || p.hp < p.max_hp && p.hp > 0.0) {
        println!(
            "  {:?} of storey {} at {} hp {:.0}/{:.0} fire {:.2} burnt {:.2}",
            p.kind,
            p.tier,
            p.centre(),
            p.hp,
            p.max_hp,
            p.fire,
            p.burnt
        );
    }
}
