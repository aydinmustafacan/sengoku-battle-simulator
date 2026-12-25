//! Battles that end by the clock, or because one side has too few left.
use sim_core::replay::{Replay, ReplayPlayer};
use sim_core::*;

/// Two armies of ten units that stay where they are.
fn battle(attacker: Option<u8>, time_limit_s: f32) -> Battle {
    let army =
        |name: &str| ArmySetup { name: name.into(), color: [1.0, 0.0, 0.0], units: vec!["yari_ashigaru".into(); 10], no_general: true };
    let setup = BattleSetup {
        map: MapDef::test_field(),
        armies: [army("South"), army("North")],
        seed: 5,
        weather: Weather::Clear,
        time_of_day: TimeOfDay::Day,
        time_limit_s,
        attacker,
    };
    let mut b = Battle::new(setup, DefLibrary::builtin());
    b.issue(0, Command::StartBattle).unwrap();
    b
}

#[test]
fn the_defender_wins_when_nobody_attacks() {
    for attacker in [0, 1] {
        let mut b = battle(Some(attacker), 5.0);
        b.run_ticks(1000);
        let r = b.result.clone().expect("the time is up");
        assert_eq!((r.winner, b.tick), (Some(1 - attacker), 101), "{}", r.reason);
        assert!(r.reason.contains("holds the field"), "{}", r.reason);
        let (mut again, mut player) = ReplayPlayer::start(&Replay::from_battle(&b, BUILTIN_UNITS)).unwrap();
        assert!(player.run_to_end(&mut again));
        assert_eq!(again.result.unwrap().winner, r.winner);
    }
}

#[test]
fn zero_means_no_time_limit() {
    let mut b = battle(Some(0), 0.0);
    b.run_ticks(200);
    assert_eq!((b.phase, b.ticks_left()), (Phase::Battle, None));
}

#[test]
fn a_beaten_army_leaves_before_the_time_is_up() {
    let mut b = battle(Some(0), 1200.0);
    b.run_ticks(20 * 61);
    assert_eq!(b.phase, Phase::Battle);
    for u in b.units.iter_mut().filter(|u| u.side == 1).take(8) {
        u.morale_state = MoraleState::Shattered;
    }
    b.step();
    let r = b.result.expect("80% of the defenders are gone and nobody is fighting");
    assert_eq!((r.winner, r.reason.as_str()), (Some(0), "North has lost 80% of its force and retreats"));
}

#[test]
fn replays_from_before_the_roles_end_in_a_draw() {
    let mut b = battle(None, 5.0);
    b.run_ticks(1000);
    assert_eq!(b.result.as_ref().unwrap().winner, None);
    let text = Replay::from_battle(&b, BUILTIN_UNITS).to_ron();
    let old: String = text.lines().filter(|l| !l.trim_start().starts_with("attacker:")).collect::<Vec<_>>().join("\n");
    assert_ne!(text.lines().count(), old.lines().count());
    let (mut again, mut player) = ReplayPlayer::start(&Replay::from_ron(&old).unwrap()).unwrap();
    assert!(player.run_to_end(&mut again));
    assert_eq!(again.result.unwrap().winner, None);
}
