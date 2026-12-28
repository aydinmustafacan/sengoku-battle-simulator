//! Orders given ahead: carried out one after another, dropped by a new one.
use sim_core::replay::{Replay, ReplayPlayer};
use sim_core::*;

fn battle() -> Battle {
    let army = || ArmySetup { name: "Test".into(), color: [1.0; 3], units: vec!["yari_ashigaru".into()], no_general: true };
    let mut map = MapDef::test_field();
    (map.hills, map.forests, map.noise_amp) = (vec![], vec![], 0.0);
    let setup = BattleSetup {
        map,
        armies: [army(), army()],
        seed: 5,
        weather: Weather::Clear,
        time_of_day: TimeOfDay::Day,
        time_limit_s: 0.0,
        attacker: None,
    };
    let mut b = Battle::new(setup, DefLibrary::builtin());
    b.issue(0, Command::Deploy { unit: 0, pos: START, facing: Vec2::Y, files: None }).unwrap();
    b
}

const START: Vec2 = Vec2::new(300.0, 120.0);
const A: Vec2 = Vec2::new(300.0, 190.0);
const B: Vec2 = Vec2::new(380.0, 190.0);
const C: Vec2 = Vec2::new(380.0, 130.0);

fn go(dest: Vec2) -> Command {
    Command::Move { unit: 0, dest, facing: None, files: None, run: false }
}

fn then(cmd: Command) -> Command {
    Command::Queue(Box::new(cmd))
}

fn dests(b: &Battle) -> Vec<Vec2> {
    let dest = |c: &Command| match c {
        Command::Move { dest, .. } => *dest,
        c => panic!("{c:?}"),
    };
    b.plan_of(0).iter().map(dest).collect()
}

#[test]
fn a_unit_goes_from_point_to_point() {
    let mut b = battle();
    b.issue(0, Command::StartBattle).unwrap();
    for cmd in [go(A), then(go(B)), then(go(C))] {
        b.issue(0, cmd).unwrap();
    }
    assert_eq!(dests(&b), [A, B, C], "shown before the next tick, as when paused");
    b.step();
    assert_eq!(dests(&b), [A, B, C]);
    assert_eq!(b.units[0].pace(), Pace::Walking);
    let mut nearest = [f32::MAX; 3];
    for _ in 0..20 * 300 {
        b.step();
        for (n, p) in nearest.iter_mut().zip([A, B, C]) {
            *n = n.min(b.units[0].anchor.distance(p));
        }
    }
    assert!(nearest.iter().all(|&d| d < 1.0), "{nearest:?}");
    let u = &b.units[0];
    assert!(u.order == Order::Idle && u.queue.is_empty() && u.anchor.distance(C) < 1.0 && u.pace() == Pace::Standing);

    let r = Replay::from_battle(&b, BUILTIN_UNITS);
    let (mut again, mut player) = ReplayPlayer::start(&Replay::from_ron(&r.to_ron()).unwrap()).unwrap();
    assert!(player.run_to_end(&mut again), "replay diverged");
}

#[test]
fn a_plain_order_or_a_halt_drops_the_queue() {
    for (cmd, left) in [(go(C), vec![C]), (Command::Halt { unit: 0 }, vec![])] {
        let mut b = battle();
        b.issue(0, Command::StartBattle).unwrap();
        b.issue(0, go(A)).unwrap();
        b.issue(0, then(go(B))).unwrap();
        b.step();
        b.issue(0, cmd).unwrap();
        assert_eq!(dests(&b), left);
        b.step();
        assert_eq!(dests(&b), left);
        assert!(b.units[0].queue.is_empty());
    }
}

#[test]
fn a_queued_attack_follows_a_move_and_running_applies_to_all() {
    let mut b = battle();
    // Near enough to be seen.
    b.teleport_unit(1, Vec2::new(300.0, 330.0), -Vec2::Y);
    b.issue(0, Command::StartBattle).unwrap();
    b.issue(0, go(A)).unwrap();
    b.issue(0, then(Command::Attack { unit: 0, target: 1, run: false })).unwrap();
    b.issue(0, Command::SetRun { unit: 0, run: true }).unwrap();
    b.step();
    assert!(matches!(b.units[0].order, Order::Move { run: true, .. }));
    assert_eq!(b.units[0].pace(), Pace::Running);
    for _ in 0..20 * 60 {
        if !matches!(b.units[0].order, Order::Move { .. }) {
            break;
        }
        b.step();
    }
    b.step();
    assert_eq!(b.units[0].order, Order::Attack { target: 1, run: true });
}

#[test]
fn orders_queued_during_deployment_wait_for_the_battle() {
    let mut b = battle();
    let at = b.units[0].anchor;
    b.issue(0, then(go(A))).unwrap();
    assert_eq!((b.units[0].anchor, dests(&b)), (at, vec![A]));
    b.issue(0, Command::StartBattle).unwrap();
    b.step();
    assert!(b.units[0].marching && b.units[0].queue.is_empty());
}

#[test]
fn only_sensible_orders_can_be_queued() {
    let mut b = battle();
    b.issue(0, Command::StartBattle).unwrap();
    assert_eq!(b.issue(0, then(Command::Halt { unit: 0 })), Err(CommandError::CannotQueue));
    assert_eq!(b.issue(0, then(then(go(A)))), Err(CommandError::CannotQueue));
    assert_eq!(b.issue(0, then(Command::StartBattle)), Err(CommandError::CannotQueue));
    assert_eq!(b.issue(1, then(go(A))), Err(CommandError::NotYourUnit));
    assert_eq!(b.issue(0, then(Command::Attack { unit: 0, target: 0, run: false })), Err(CommandError::BadTarget));
}
