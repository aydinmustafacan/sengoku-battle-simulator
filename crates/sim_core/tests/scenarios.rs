//! Scripted mini-battles asserting that the rules produce sensible outcomes.
use sim_core::mapgen::{Hill, MapDef};
use sim_core::*;

fn flat_map() -> MapDef {
    let mut m = MapDef::test_field();
    m.hills.clear();
    m.forests.clear();
    m.noise_amp = 0.0;
    m
}

fn army(units: &[&str]) -> ArmySetup {
    ArmySetup { name: "Test".into(), color: [1.0, 0.0, 0.0], units: units.iter().map(|s| s.to_string()).collect(), no_general: true }
}

fn battle(map: MapDef, a: &[&str], b: &[&str], seed: u64) -> Battle {
    let setup = BattleSetup {
        map,
        armies: [army(a), army(b)],
        seed,
        weather: Weather::Clear,
        time_of_day: TimeOfDay::Day,
        time_limit_s: 600.0,
        attacker: None,
    };
    let mut bt = Battle::new(setup, DefLibrary::builtin());
    bt.issue(0, Command::StartBattle).unwrap();
    bt
}

fn loss(b: &Battle, u: usize) -> f32 {
    1.0 - b.units[u].alive as f32 / b.units[u].initial as f32
}

fn broken(b: &Battle, u: usize) -> bool {
    b.units[u].alive == 0 || b.units[u].is_routing()
}

#[test]
fn deterministic_with_same_seed() {
    let run = || {
        let mut b = battle(flat_map(), &["yari_ashigaru", "yumi_ashigaru"], &["katana_samurai", "yari_cavalry"], 42);
        b.issue(0, Command::Attack { unit: 0, target: 2, run: false }).unwrap();
        b.issue(1, Command::Attack { unit: 3, target: 1, run: true }).unwrap();
        b.issue(1, Command::Attack { unit: 2, target: 0, run: true }).unwrap();
        b.run_ticks(1200);
        b.state_hash()
    };
    assert_eq!(run(), run());
}

/// What the unit panel says about a unit's morale.
fn cause(b: &Battle, u: usize, why: &str) -> Option<f32> {
    b.units[u].morale_breakdown.iter().find(|m| m.0 == why).map(|m| m.1)
}

#[test]
fn monks_inspire_friends_nearby_but_not_themselves() {
    const WHY: &str = "Inspired by friends nearby";
    let mut b = battle(flat_map(), &["yari_ashigaru", "naginata_monk", "yumi_monk", "yari_ashigaru"], &["yari_ashigaru"], 1);
    b.teleport_unit(0, Vec2::new(400.0, 200.0), Vec2::Y);
    b.teleport_unit(1, Vec2::new(440.0, 200.0), Vec2::Y);
    b.teleport_unit(2, Vec2::new(360.0, 200.0), Vec2::Y);
    b.teleport_unit(3, Vec2::new(700.0, 200.0), Vec2::Y);
    // An enemy beside them gets nothing.
    b.teleport_unit(4, Vec2::new(400.0, 250.0), -Vec2::Y);
    b.run_ticks(20);
    let gift = b.defs.get("naginata_monk").unwrap().inspires;
    assert_eq!(cause(&b, 0, WHY), Some(gift), "two inspiring units count once");
    assert_eq!(cause(&b, 3, WHY), None, "too far away");
    assert_eq!(cause(&b, 4, WHY), None, "an enemy");
    b.teleport_unit(2, Vec2::new(100.0, 600.0), Vec2::Y);
    b.run_ticks(20);
    assert_eq!(cause(&b, 1, WHY), None, "nobody inspires himself");
}

#[test]
fn only_the_fearless_ignore_friends_in_flight() {
    const WHY: &str = "Allies fleeing";
    let mut b = battle(flat_map(), &["yari_samurai", "naginata_monk", "yari_ashigaru"], &["yari_cavalry"], 1);
    b.teleport_unit(0, Vec2::new(380.0, 200.0), Vec2::Y);
    b.teleport_unit(1, Vec2::new(430.0, 200.0), Vec2::Y);
    b.teleport_unit(2, Vec2::new(400.0, 230.0), Vec2::Y);
    b.teleport_unit(3, Vec2::new(400.0, 700.0), -Vec2::Y);
    b.units[2].morale_state = MoraleState::Routing;
    b.run_ticks(20);
    assert_eq!(cause(&b, 0, WHY), Some(-6.0));
    assert_eq!(cause(&b, 1, WHY), None);
}

#[test]
fn braced_spears_beat_frontal_cavalry_charge() {
    let mut wins = 0;
    for seed in 0..10 {
        let mut b = battle(flat_map(), &["yari_ashigaru"], &["yari_cavalry"], seed);
        b.teleport_unit(0, Vec2::new(400.0, 400.0), Vec2::Y);
        b.teleport_unit(1, Vec2::new(400.0, 520.0), -Vec2::Y);
        b.issue(1, Command::Attack { unit: 1, target: 0, run: true }).unwrap();
        b.run_ticks(20 * 90);
        if broken(&b, 1) || loss(&b, 1) > loss(&b, 0) {
            wins += 1;
        }
    }
    assert!(wins >= 8, "spears won {wins}/10");
}

#[test]
fn cavalry_in_the_rear_routs_archers() {
    let mut wins = 0;
    for seed in 0..10 {
        let mut b = battle(flat_map(), &["yumi_ashigaru"], &["yari_cavalry"], seed);
        b.teleport_unit(0, Vec2::new(400.0, 400.0), Vec2::Y);
        b.teleport_unit(1, Vec2::new(400.0, 330.0), Vec2::Y);
        b.issue(0, Command::FireAtWill { unit: 0, on: false }).unwrap();
        b.issue(1, Command::Attack { unit: 1, target: 0, run: true }).unwrap();
        b.run_ticks(20 * 60);
        if broken(&b, 0) {
            wins += 1;
        }
    }
    assert!(wins >= 8, "cavalry won {wins}/10");
}

#[test]
fn archers_thin_an_approaching_unit() {
    let mut b = battle(flat_map(), &["yumi_ashigaru"], &["yari_ashigaru"], 3);
    b.teleport_unit(0, Vec2::new(400.0, 300.0), Vec2::Y);
    b.teleport_unit(1, Vec2::new(400.0, 440.0), -Vec2::Y);
    b.issue(1, Command::Move { unit: 1, dest: Vec2::new(400.0, 330.0), facing: None, files: None, run: false }).unwrap();
    b.run_ticks(20 * 40);
    let dead = b.units[1].initial - b.units[1].alive;
    assert!(dead >= 8, "only {dead} killed by arrows");
}

#[test]
fn uphill_defender_has_the_edge() {
    let mut map = flat_map();
    map.hills.push(Hill { x: 400.0, y: 450.0, radius: 140.0, height: 25.0 });
    let mut def_wins = 0;
    for seed in 0..10 {
        let mut b = battle(map.clone(), &["yari_samurai"], &["yari_samurai"], seed);
        b.teleport_unit(0, Vec2::new(400.0, 300.0), Vec2::Y);
        b.teleport_unit(1, Vec2::new(400.0, 440.0), -Vec2::Y);
        b.issue(0, Command::Attack { unit: 0, target: 1, run: false }).unwrap();
        b.run_ticks(20 * 240);
        if loss(&b, 0) > loss(&b, 1) || broken(&b, 0) {
            def_wins += 1;
        }
    }
    assert!(def_wins >= 6, "defender won {def_wins}/10");
}

#[test]
fn full_battle_ends_by_rout() {
    let units = ["yari_ashigaru", "yari_ashigaru", "yumi_ashigaru", "katana_samurai", "yari_cavalry"];
    let mut m = MapDef::test_field();
    m.forests.clear();
    let setup = BattleSetup {
        map: m,
        armies: [
            ArmySetup { name: "A".into(), color: [1.0, 0.0, 0.0], units: units.iter().map(|s| s.to_string()).collect(), no_general: false },
            ArmySetup { name: "B".into(), color: [0.0, 0.0, 1.0], units: units.iter().map(|s| s.to_string()).collect(), no_general: false },
        ],
        seed: 9,
        weather: Weather::Clear,
        time_of_day: TimeOfDay::Day,
        time_limit_s: 1800.0,
        attacker: None,
    };
    let mut b = Battle::new(setup, DefLibrary::builtin());
    b.issue(0, Command::StartBattle).unwrap();
    for t in 0..(20 * 1800) {
        if b.phase != Phase::Battle {
            break;
        }
        if t % 100 == 0 {
            // Every unit attacks the nearest enemy.
            for ui in 0..b.units.len() {
                let u = &b.units[ui];
                if !u.is_active() || matches!(u.order, Order::Attack { .. }) {
                    continue;
                }
                let target = b
                    .units
                    .iter()
                    .filter(|v| v.side != u.side && v.is_active() && b.visible[u.side as usize][v.id as usize])
                    .min_by(|x, y| x.centroid.distance(u.centroid).partial_cmp(&y.centroid.distance(u.centroid)).unwrap())
                    .map(|v| v.id);
                if let Some(t) = target {
                    let _ = b.issue(u.side, Command::Attack { unit: u.id, target: t, run: false });
                } else if !u.marching {
                    let dest = Vec2::new(u.centroid.x, 400.0);
                    let _ = b.issue(u.side, Command::Move { unit: u.id, dest, facing: None, files: None, run: false });
                }
            }
        }
        b.step();
    }
    let r = b.result.as_ref().expect("battle should end");
    assert!(r.winner.is_some(), "{r:?}");
    let total_dead = r.dead[0] + r.dead[1];
    let total = r.initial[0] + r.initial[1];
    assert!((total_dead as f32) < total as f32 * 0.8, "too many died: {r:?}");
    println!("result: {} after {:.0}s, dead {:?} escaped {:?}", r.reason, r.duration_s, r.dead, r.escaped);
}
