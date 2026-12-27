//! A real battle with the sound systems running, but no window, files or
//! device: sound must stay within its budget and leave the battle alone.
use bevy::prelude::*;
use bevy::state::app::StatesPlugin;
use bevy::time::TimeUpdateStrategy;
use game_audio::assets::{Clip, Sound};
use game_audio::engine::AudioEngine;
use game_audio::mixer::{Category, BLOCK, RATE};
use game_audio::DirectorPlugin;
use game_core::camera::{Cam2d, CamRig};
use game_core::feedback::CommandFeedback;
use game_core::session::{BattleSession, SimClock};
use game_core::state::{AppState, ViewMode};
use sim_core::content::{find_assets_dir, load_maps};
use sim_core::Command;
use sim_core::*;
use std::time::Duration;

const FRAME: f32 = 1.0 / 30.0;

/// Two big armies already face to face, all ordered to attack.
fn battle() -> Battle {
    let map = load_maps(&find_assets_dir()).into_iter().find(|(stem, _)| stem == "open_plains").unwrap().1;
    let units = ["yari_ashigaru", "teppo_ashigaru", "yumi_ashigaru", "katana_samurai", "yari_cavalry"];
    let army = |name: &str| ArmySetup {
        name: name.into(),
        color: [1.0; 3],
        units: units.iter().cycle().take(20).map(|u| u.to_string()).collect(),
        no_general: false,
    };
    let armies = [army("A"), army("B")];
    let setup =
        BattleSetup { map, armies, seed: 7, weather: Weather::Clear, time_of_day: TimeOfDay::Day, time_limit_s: 0.0, attacker: None };
    let mut b = Battle::new(setup, DefLibrary::builtin());
    let middle = b.map().depth * 0.5;
    for id in 0..b.units.len() as UnitId {
        let (x, side) = (b.units[id as usize].anchor.x, b.units[id as usize].side);
        let forward = if side == 0 { Vec2::Y } else { -Vec2::Y };
        b.teleport_unit(id, Vec2::new(x, middle) - forward * 25.0, forward);
    }
    b.issue(0, Command::StartBattle).unwrap();
    let foe = |side: u8| b.units.iter().filter(|u| u.side != side).map(|u| u.id).collect::<Vec<_>>();
    let foes = [foe(0), foe(1)];
    for id in 0..b.units.len() as UnitId {
        let side = b.units[id as usize].side;
        let targets = &foes[side as usize];
        b.issue(side, Command::Attack { unit: id, target: targets[id as usize % targets.len()], run: true }).unwrap();
    }
    b
}

/// The director with clips of silence a second long.
fn app(battle: Battle) -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, StatesPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(FRAME)))
        .insert_state(AppState::Menu)
        .init_state::<ViewMode>()
        .init_resource::<CamRig>()
        .insert_resource(Cam2d { center: Vec2::new(battle.map().width, battle.map().depth) * 0.5, scale: 0.1 })
        .add_message::<CommandFeedback>()
        .add_plugins(DirectorPlugin);
    let mut engine = app.world_mut().resource_mut::<AudioEngine>();
    for &s in Sound::ALL.iter().filter(|s| !s.files().is_empty()) {
        engine.add_clip(s, Clip::mono(&vec![0.0; RATE as usize], RATE));
    }
    app.insert_resource(SimClock::new(&battle));
    app.insert_resource(BattleSession::new(battle, String::new(), "test".into()));
    app.update();
    app.world_mut().resource_mut::<NextState<AppState>>().set(AppState::Battle);
    app.update();
    app
}

/// One frame of the game: a tick, the sound systems, and the mix.
fn frame(app: &mut App) {
    let mut session = app.world_mut().resource_mut::<BattleSession>();
    session.battle.step();
    session.frame_events = session.battle.events.clone();
    app.update();
    let mut block = [[0.0; 2]; BLOCK];
    let engine = app.world().resource::<AudioEngine>();
    for _ in 0..(FRAME * RATE as f32) as usize / BLOCK {
        engine.mixer().render(&mut block);
    }
}

#[test]
fn a_big_battle_stays_within_the_budget_and_plays_out_the_same() {
    let mut silent = battle();
    let mut app = app(battle());
    let mut most = [0; Category::ALL.len()];
    let mut most_voices = 0;
    let mut events = 0;
    for _ in 0..600 {
        frame(&mut app);
        silent.step();
        events += silent.events.len();
        let mixer = app.world().resource::<AudioEngine>().mixer();
        for (m, c) in most.iter_mut().zip(Category::ALL) {
            *m = (*m).max(mixer.playing(c));
            assert!(mixer.playing(c) <= c.budget(), "{} voices of {c:?}", mixer.playing(c));
        }
        most_voices = most_voices.max(mixer.voices());
    }
    println!("{events} events, at most {most_voices} voices: {most:?}");
    assert!(events > 2000, "only {events} events: not much of a battle");
    assert!(most_voices <= 64, "{most_voices} voices with those fading out");
    for c in
        [Category::Melee, Category::Gunfire, Category::Archery, Category::Marching, Category::Cavalry, Category::Ambience, Category::Music]
    {
        assert!(most[c as usize] > 0, "no {c:?} was heard");
    }
    let heard = &app.world().resource::<BattleSession>().battle;
    assert_eq!((heard.tick, heard.state_hash()), (silent.tick, silent.state_hash()), "sound changed the battle");
}

#[test]
fn many_messages_in_a_frame_get_one_cue() {
    let mut app = app(battle());
    let id = app.world().resource::<BattleSession>().battle.units[0].id;
    let mut messages = app.world_mut().resource_mut::<Messages<CommandFeedback>>();
    messages.write_batch([CommandFeedback::GroupSelected, CommandFeedback::Attack, CommandFeedback::UnitSelected(id)]);
    app.update();
    let mixer = app.world().resource::<AudioEngine>().mixer();
    assert_eq!((mixer.playing(Category::Feedback), mixer.playing(Category::Voice)), (1, 1));
}
