//! Horses walk, trot, canter and gallop.
use sim_core::replay::{Replay, ReplayPlayer};
use sim_core::*;

const GAITS: [Gait; 4] = [Gait::Walk, Gait::Trot, Gait::Canter, Gait::Gallop];

/// Horsemen, spearmen on foot, and an enemy far away.
fn battle_by(units_ron: &str) -> Battle {
    let army = |units: &[&str]| ArmySetup {
        name: "Test".into(),
        color: [1.0, 0.0, 0.0],
        units: units.iter().map(|u| u.to_string()).collect(),
        no_general: true,
    };
    let setup = BattleSetup {
        map: MapDef::test_field(),
        armies: [army(&["yari_cavalry", "yari_ashigaru"]), army(&["yumi_ashigaru"])],
        seed: 5,
        weather: Weather::Clear,
        time_of_day: TimeOfDay::Day,
        time_limit_s: 0.0,
        attacker: None,
    };
    let mut b = Battle::new(setup, DefLibrary::from_ron(units_ron).unwrap());
    b.issue(0, Command::StartBattle).unwrap();
    b
}

fn battle() -> Battle {
    battle_by(BUILTIN_UNITS)
}

fn ahead(b: &Battle, unit: UnitId, by: f32) -> Command {
    Command::Move { unit, dest: b.units[unit as usize].anchor + Vec2::Y * by, facing: None, files: None, run: false }
}

fn speed(b: &Battle, unit: usize) -> f32 {
    let men = &b.units[unit].soldiers;
    men.iter().map(|&s| b.soldiers[s as usize].vel.length()).sum::<f32>() / men.len() as f32
}

#[test]
fn each_gait_is_faster_and_tires_more() {
    let ridden = GAITS.map(|gait| {
        let mut b = battle();
        b.units[0].fatigue = 0.3;
        b.issue(0, ahead(&b, 0, 250.0).at(gait)).unwrap();
        b.run_ticks(20 * 12);
        assert_eq!(b.units[0].gait, gait);
        // In their ranks they ride somewhat slower, waiting for those behind.
        let wanted = b.def_of(0).speed_at(gait);
        assert!((0.7..1.05).contains(&(speed(&b, 0) / wanted)), "{gait:?}: {} instead of {wanted}", speed(&b, 0));
        (speed(&b, 0), b.units[0].fatigue - 0.3)
    });
    assert!(ridden.windows(2).all(|w| w[0].0 < w[1].0 && w[0].1 < w[1].1), "{ridden:?}");
    assert!(ridden[0].1 < 0.0, "a walk rests horses");
    // Also over the same way.
    assert!(ridden[1].1 / ridden[1].0 < ridden[3].1 / ridden[3].0 * 0.5);
}

#[test]
fn horses_go_through_the_gaits_on_their_way_to_a_gallop() {
    let mut b = battle();
    b.issue(0, ahead(&b, 0, 300.0).at(Gait::Gallop)).unwrap();
    let mut reached = [0; 4];
    for tick in 1..=20 * 8 {
        b.step();
        for (at, least) in reached.iter_mut().zip([2.0, 3.5, 6.0, 8.0]) {
            if *at == 0 && speed(&b, 0) > least {
                *at = tick;
            }
        }
    }
    assert!(reached.windows(2).all(|w| w[1] >= w[0] + 5), "each lasts long enough to be seen: {reached:?}");
    assert!((20 * 2..20 * 6).contains(&reached[3]), "{reached:?}");
}

#[test]
fn men_on_foot_neither_trot_nor_canter() {
    let mut b = battle();
    assert_eq!(b.issue(0, Command::SetGait { unit: 1, gait: Gait::Trot }), Err(CommandError::UnitCannotObey));
    b.issue(0, ahead(&b, 1, 100.0).at(Gait::Canter)).unwrap();
    b.run_ticks(40);
    assert_eq!((b.units[1].gait, b.pace(1)), (Gait::Walk, Pace::Walking));
    b.issue(0, Command::SetGait { unit: 1, gait: Gait::Gallop }).unwrap();
    b.run_ticks(2);
    assert_eq!(b.pace(1), Pace::Running);
}

#[test]
fn queued_orders_keep_their_own_gait_until_told_otherwise() {
    let mut b = battle();
    let far = ahead(&b, 0, 200.0);
    b.issue(0, ahead(&b, 0, 20.0)).unwrap();
    b.issue(0, Command::Queue(Box::new(far.clone().at(Gait::Trot)))).unwrap();
    b.step();
    assert_eq!((b.units[0].gait, b.plan_of(0).len()), (Gait::Walk, 2));
    b.run_ticks(20 * 15);
    assert_eq!((b.units[0].gait, b.pace(0)), (Gait::Trot, Pace::Trotting));
    b.issue(0, Command::Queue(Box::new(far.at(Gait::Trot)))).unwrap();
    b.issue(0, Command::SetGait { unit: 0, gait: Gait::Canter }).unwrap();
    b.step();
    assert!(matches!(&b.units[0].queue[0], Command::AtGait(Gait::Canter, _)));
    // A new order that isn't queued drops the rest, at whatever gait.
    b.issue(0, ahead(&b, 0, 30.0).at(Gait::Trot)).unwrap();
    b.step();
    assert!(b.units[0].queue.is_empty());
    // Only what has a way can have a gait.
    let halt = Command::AtGait(Gait::Trot, Box::new(Command::Halt { unit: 0 }));
    assert_eq!(b.issue(0, halt.clone()), Err(CommandError::CannotQueue));
    assert_eq!(b.issue(0, Command::Queue(Box::new(halt))), Err(CommandError::CannotQueue));
}

#[test]
fn the_tired_drop_a_gait_at_a_time() {
    let mut b = battle();
    b.issue(0, ahead(&b, 0, 300.0).at(Gait::Gallop)).unwrap();
    b.run_ticks(60);
    for (fatigue, pace) in [(0.5, Pace::Running), (0.94, Pace::Cantering), (0.99, Pace::Trotting)] {
        b.units[0].fatigue = fatigue;
        assert_eq!(b.pace(0), pace, "at {fatigue}");
    }
}

/// Whether a charge at archers struck anybody, and the gait it ended at.
fn charge(gait: Gait, from: f32) -> (bool, Gait) {
    let mut b = battle();
    let foe = b.units[2].centroid;
    for &s in &b.units[0].soldiers.clone() {
        b.soldiers[s as usize].pos += foe - Vec2::Y * from - b.units[0].centroid;
    }
    b.units[0].anchor = foe - Vec2::Y * from;
    b.run_ticks(2);
    b.issue(0, Command::Attack { unit: 0, target: 2, run: false }.at(gait)).unwrap();
    for _ in 0..20 * 60 {
        b.step();
        if b.soldiers.iter().any(|s| s.charge_window > 3.5) {
            return (true, b.units[0].gait);
        }
    }
    (false, b.units[0].gait)
}

#[test]
fn only_a_gallop_has_force_and_horsemen_break_into_it() {
    for gait in [Gait::Trot, Gait::Canter, Gait::Gallop] {
        assert_eq!(charge(gait, 130.0), (true, Gait::Gallop), "{gait:?}");
    }
    assert_eq!(charge(Gait::Walk, 130.0), (false, Gait::Walk));
}

#[test]
fn gaits_are_replayed() {
    let mut b = battle();
    b.issue(0, ahead(&b, 0, 150.0).at(Gait::Canter)).unwrap();
    b.run_ticks(100);
    b.issue(0, Command::SetGait { unit: 0, gait: Gait::Trot }).unwrap();
    b.run_ticks(100);
    let saved = Replay::from_battle(&b, BUILTIN_UNITS).to_ron();
    let (mut again, mut player) = ReplayPlayer::start(&Replay::from_ron(&saved).unwrap()).unwrap();
    assert!(player.run_to_end(&mut again));
    assert!(again.units[0].gait == Gait::Trot && again.units[0].gathered == b.units[0].gathered);
}

/// Older replays carry a units file that knows nothing of gaits.
#[test]
fn by_the_old_rules_a_gallop_starts_at_once_and_a_walk_tires() {
    let old: Vec<&str> =
        BUILTIN_UNITS.lines().filter(|l| !["horse_", "trot_speed", "canter_speed"].iter().any(|f| l.trim_start().starts_with(f))).collect();
    let mut b = battle_by(&old.join("\n"));
    assert_eq!(b.def_of(0).speed_at(Gait::Trot), 2.5 + 8.5 * 0.25);
    b.issue(0, ahead(&b, 0, 250.0)).unwrap();
    b.run_ticks(40);
    assert!(b.units[0].fatigue > 0.0);
    b.issue(0, Command::SetRun { unit: 0, run: true }).unwrap();
    b.run_ticks(30);
    assert!(speed(&b, 0) > 8.0, "{}", speed(&b, 0));
}
