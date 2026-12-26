//! Drives whole battles through the Bevy plugin, without a window.
use ai::Difficulty;
use bevy::prelude::*;
use bevy::state::app::StatesPlugin;
use bevy::time::TimeUpdateStrategy;
use game_core::session::{BattleSession, Selection, SimClock};
use game_core::state::{AppState, Content};
use game_session::{quick_setup, start_battle, start_replay, SessionPlugin, StartArgs};
use sim_core::replay::Replay;
use sim_core::{army_budget, Command, Phase};
use std::time::Duration;

fn app() -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, StatesPlugin, SessionPlugin))
        .init_state::<AppState>()
        .insert_resource(Content::load())
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)));
    app
}

fn start(app: &mut App, spectate: bool) {
    let world = app.world_mut();
    world.resource_scope(|world, content: Mut<Content>| {
        let setup = quick_setup(&content, Some("open_plains"), 3, 3000, 0);
        let args = StartArgs {
            setup,
            title: "Test".into(),
            difficulty: Difficulty::Normal,
            generals: [None; 2],
            tutorial: false,
            fog: true,
            spectate,
        };
        start_battle(&mut world.commands(), &content, args);
    });
    world.flush();
    world.resource_mut::<NextState<AppState>>().set(AppState::Battle);
    app.update();
}

fn session(app: &App) -> &BattleSession {
    app.world().resource()
}

#[test]
fn a_saved_battle_replays_to_the_same_state() {
    let mut app = app();
    start(&mut app, true);
    app.world_mut().resource_mut::<BattleSession>().issue(Command::StartBattle);
    app.world_mut().resource_mut::<SimClock>().speed = 8.0;
    while session(&app).battle.tick < 1200 {
        app.update();
    }
    let live = session(&app);
    assert!(live.battle.log.iter().any(|c| c.side == 0) && live.battle.log.iter().any(|c| c.side == 1), "both AIs give orders");
    let (tick, hash) = (live.battle.tick, live.battle.state_hash());
    let file = std::env::temp_dir().join(format!("battle-sim-test-{}.ron", std::process::id()));
    std::fs::write(&file, Replay::from_battle(&live.battle, &live.units_ron).to_ron()).unwrap();

    app.world_mut().resource_mut::<Selection>().units.push(0);
    let started = start_replay(&mut app.world_mut().commands(), &file);
    std::fs::remove_file(&file).unwrap();
    started.unwrap();
    app.world_mut().flush();
    assert!(app.world().resource::<Selection>().units.is_empty(), "nothing carries over from the last battle");
    app.world_mut().resource_mut::<SimClock>().speed = 8.0;
    // The viewer can't interfere with a recording.
    app.world_mut().resource_mut::<BattleSession>().issue(Command::Halt { unit: 0 });
    while session(&app).battle.phase != Phase::Ended {
        app.update();
    }
    let again = session(&app);
    assert_eq!((again.battle.tick, again.battle.state_hash()), (tick, hash));
}

#[test]
fn a_paused_battle_stands_still() {
    let mut app = app();
    start(&mut app, false);
    app.world_mut().resource_mut::<BattleSession>().issue(Command::StartBattle);
    app.world_mut().resource_mut::<SimClock>().paused = true;
    for _ in 0..30 {
        app.update();
    }
    assert_eq!(session(&app).battle.tick, 0);
}

#[test]
fn the_attacker_gets_the_bigger_army() {
    let content = Content::load();
    for attacker in [0, 1] {
        let setup = quick_setup(&content, None, 3, 6000, attacker);
        assert_eq!(setup.attacker, Some(attacker));
        // The battle adds a general to an army without one.
        let general = content.defs.get("hatamoto").unwrap().cost;
        let cost = |side: u8| {
            let units = &setup.armies[side as usize].units;
            ai::army_cost(&content.defs, units) + if units.iter().any(|u| u == "hatamoto") { 0 } else { general }
        };
        assert!(cost(attacker) > 6000 && cost(attacker) <= army_budget(6000, true), "attacker {}", cost(attacker));
        assert!(cost(1 - attacker) <= 6000, "defender {}", cost(1 - attacker));
    }
}
