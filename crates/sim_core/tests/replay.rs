//! A saved battle must play back to exactly the recorded state.
use sim_core::replay::{Replay, ReplayPlayer};
use sim_core::*;

fn battle() -> Battle {
    let army = || ArmySetup {
        name: "Test".into(),
        color: [1.0, 0.0, 0.0],
        units: vec!["yari_ashigaru".into(), "yumi_ashigaru".into()],
        no_general: true,
    };
    let setup = BattleSetup {
        map: MapDef::test_field(),
        armies: [army(), army()],
        seed: 5,
        weather: Weather::Clear,
        time_of_day: TimeOfDay::Day,
        time_limit_s: 600.0,
        attacker: None,
    };
    Battle::new(setup, DefLibrary::builtin())
}

/// The built-in stats with every occurrence of one field set to `value`.
fn edited_stats(field: &str, value: &str) -> String {
    let edited: Vec<String> = BUILTIN_UNITS
        .lines()
        .map(|l| if l.trim_start().starts_with(&format!("{field}:")) { format!("{field}: {value},") } else { l.into() })
        .collect();
    edited.join("\n")
}

fn plays_back(r: &Replay) -> bool {
    let (mut again, mut player) = ReplayPlayer::start(&Replay::from_ron(&r.to_ron()).unwrap()).unwrap();
    player.run_to_end(&mut again)
}

/// The replay is exact, and only because it repeats the reloads.
fn assert_exact_thanks_to_reloads(b: &Battle) {
    let mut r = Replay::from_battle(b, BUILTIN_UNITS);
    assert!(plays_back(&r), "replay diverged");
    r.stat_reloads.clear();
    assert!(!plays_back(&r), "the stat edit had no effect, so this test proves nothing");
}

#[test]
fn seasons_change_nothing_but_looks() {
    let end = |season| {
        let mut b = battle();
        let mut setup = b.setup.clone();
        setup.map.season = season;
        b = Battle::new(setup, DefLibrary::builtin());
        b.issue(0, Command::StartBattle).unwrap();
        b.run_ticks(300);
        b.state_hash()
    };
    assert!(Season::ALL.map(end).iter().all(|h| *h == end(Season::Summer)));
}

#[test]
fn replay_repeats_stat_reloads_made_during_the_battle() {
    let mut b = battle();
    b.issue(0, Command::StartBattle).unwrap();
    b.issue(0, Command::Move { unit: 0, dest: Vec2::new(400.0, 300.0), facing: None, files: None, run: false }).unwrap();
    b.run_ticks(100);
    b.reload_stats(&edited_stats("walk_speed", "3.0")).unwrap();
    b.run_ticks(100);
    assert_exact_thanks_to_reloads(&b);
}

#[test]
fn replay_keeps_the_order_of_reloads_and_deployment_orders() {
    // Placing a unit uses its spacing, so a reload between two placements
    // affects only the second one.
    let mut b = battle();
    let (lo, hi) = b.map().deploy_zone(0);
    let place = |b: &mut Battle, unit| b.issue(0, Command::Deploy { unit, pos: (lo + hi) * 0.5, facing: Vec2::Y, files: None }).unwrap();
    place(&mut b, 0);
    b.reload_stats(&edited_stats("spacing_x", "2.5")).unwrap();
    place(&mut b, 1);
    b.issue(0, Command::StartBattle).unwrap();
    assert_exact_thanks_to_reloads(&b);
}

#[test]
fn version_1_replays_still_load() {
    let mut b = battle();
    b.issue(0, Command::StartBattle).unwrap();
    b.run_ticks(20);
    let text = Replay::from_battle(&b, BUILTIN_UNITS).to_ron();
    let old: String = text.lines().filter(|l| !l.trim_start().starts_with("stat_reloads:")).collect::<Vec<_>>().join("\n");
    assert_ne!(text.lines().count(), old.lines().count());
    let (mut again, mut player) = ReplayPlayer::start(&Replay::from_ron(&old).unwrap()).unwrap();
    assert!(player.run_to_end(&mut again));
}

#[test]
fn a_replay_is_fought_by_its_own_rules() {
    let fought = |units_ron: &str| {
        let mut b = Battle::new(battle().setup, DefLibrary::from_ron(units_ron).unwrap());
        b.issue(0, Command::StartBattle).unwrap();
        let dest = b.units[3].centroid - Vec2::Y * 60.0;
        b.issue(0, Command::Move { unit: 0, dest, facing: None, files: None, run: false }).unwrap();
        b.run_ticks(20 * 500);
        Replay::from_battle(&b, units_ron)
    };
    let (today, other) = (fought(BUILTIN_UNITS), fought(&edited_stats("missile_lethality", "1.0")));
    assert_ne!(today.final_hash, other.final_hash, "nobody was hit, so this test proves nothing");
    assert!(plays_back(&today) && plays_back(&other));
}
