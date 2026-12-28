//! From what the player chose, or wrote on the command line, to a battle.
use crate::lessons::Lessons;
use bevy::prelude::*;
use game_core::args::CliArgs;
use game_core::state::{AppState, ViewMode};
use naval_ai::{compose_fleet, Admiral, Difficulty};
use naval_core::*;
use naval_session::{start_battle, NavalContent, StartArgs};

/// Seconds that a battle of the player's own making lasts at most.
pub const TIME_LIMIT_S: f32 = 1500.0;

const PLAYER: (&str, [f32; 3]) = ("Your fleet", [0.80, 0.16, 0.12]);
const ENEMY: (&str, [f32; 3]) = ("Enemy fleet", [0.88, 0.70, 0.14]);

/// How a battle is to be fought, apart from where and by whom.
#[derive(Clone, Copy)]
pub struct Terms {
    pub difficulty: Difficulty,
    pub fog: bool,
    pub spectate: bool,
    /// Show the list of things to try.
    pub lessons: bool,
}

/// A battle of the player's own making. An empty fleet is made up from the seed.
pub fn custom(content: &NavalContent, map: SeaMap, mut fleets: [Vec<String>; 2], budget: u32, seed: u64) -> NavalSetup {
    for (side, fleet) in fleets.iter_mut().enumerate() {
        if fleet.is_empty() {
            *fleet = compose_fleet(&content.ships, budget, seed.wrapping_mul(2) + side as u64);
        }
    }
    let [own, foe] = fleets;
    let fleet = |(name, color): (&str, [f32; 3]), ships| FleetSetup { name: name.into(), color, ships };
    NavalSetup {
        map,
        fleets: [fleet(PLAYER, own), fleet(ENEMY, foe)],
        seed,
        weather: Weather::Clear,
        time_of_day: TimeOfDay::Day,
        time_limit_s: TIME_LIMIT_S,
        attacker: None,
    }
}

/// Begins a battle against the computer, or between two of them.
pub fn launch(commands: &mut Commands, content: &NavalContent, setup: NavalSetup, title: String, terms: Terms) {
    let sides = if terms.spectate { vec![0, 1] } else { vec![1] };
    let seed = setup.seed;
    let admirals = sides.into_iter().map(|side| Box::new(Admiral::new(side, terms.difficulty, seed)) as Box<dyn Commander>).collect();
    commands.insert_resource(Lessons::new(terms.lessons && !terms.spectate));
    start_battle(commands, content, StartArgs { setup, title, admirals, fog: terms.fog });
}

/// `--naval` and `--naval-scenario STEM`, with the flags they share with
/// battles on land.
pub fn quick_start(
    cli: Res<CliArgs>,
    mut started: Local<bool>,
    mut commands: Commands,
    content: Res<NavalContent>,
    mut next: ResMut<NextState<AppState>>,
    mut view: ResMut<NextState<ViewMode>>,
) {
    let scenario = cli.get("--naval-scenario");
    if *started || !(cli.has("--naval") || scenario.is_some()) {
        return;
    }
    *started = true;
    let number = |flag: &str| cli.get(flag).and_then(|s| s.parse::<f32>().ok());
    let seed = cli.get("--seed").and_then(|s| s.parse().ok());
    let named = scenario.and_then(|stem| content.scenarios.iter().find(|(s, _)| s == stem));
    let (mut setup, title) = match named {
        Some((_, sc)) => {
            let Some(map) = content.map(&sc.map) else {
                error!("map '{}' not found", sc.map);
                return;
            };
            (sc.setup(map.clone()), sc.name.clone())
        }
        None => {
            if let Some(stem) = scenario {
                error!("no naval scenario '{stem}'");
                return;
            }
            let map = cli.get("--map").and_then(|m| content.map(m)).unwrap_or(&content.maps[0].1).clone();
            let budget = number("--budget").unwrap_or(6000.0) as u32;
            (custom(&content, map, [vec![], vec![]], budget, seed.unwrap_or(3)), "Quick naval battle".into())
        }
    };
    if let Some(seed) = seed {
        setup.seed = seed;
    }
    match cli.get("--weather") {
        Some("rain") => setup.weather = Weather::Rain,
        Some("fog") => setup.weather = Weather::Fog,
        _ => {}
    }
    if let Some(season) = cli.get("--season").and_then(Season::parse) {
        setup.map.season = season;
    }
    if cli.has("--night") {
        setup.time_of_day = TimeOfDay::Night;
    }
    if cli.has("--dusk") {
        setup.time_of_day = TimeOfDay::Dusk;
    }
    if let Some(s) = number("--time-limit") {
        setup.time_limit_s = s;
    }
    launch(
        &mut commands,
        &content,
        setup,
        title,
        Terms { difficulty: Difficulty::Normal, fog: true, spectate: cli.has("--spectate"), lessons: false },
    );
    view.set(if cli.has("--3d") { ViewMode::ThreeD } else { ViewMode::TwoD });
    next.set(AppState::NavalBattle);
}
