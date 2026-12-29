//! Starting battles, from the menu or the command line.
use crate::Commanders;
use ai::{compose_army, compose_siege_army, AiCommander, AiConfig, ArmyStyle, Difficulty, Personality};
use bevy::prelude::Commands;
use game_core::session::{BattleSession, Selection, SimClock};
use game_core::state::Content;
use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;
use sim_core::*;

pub struct StartArgs {
    pub setup: BattleSetup,
    pub title: String,
    pub difficulty: Difficulty,
    /// Who commands each side when the AI does; None for whoever the seed brings.
    pub generals: [Option<Personality>; 2],
    pub tutorial: bool,
    pub fog: bool,
    pub spectate: bool,
}

/// Sets up the resources of a battle; the caller switches to `AppState::Battle`.
pub fn start_battle(commands: &mut Commands, content: &Content, a: StartArgs) {
    let seed = a.setup.seed;
    let mut battle = Battle::new(a.setup, content.defs.clone());
    let mut commander = |side: u8, seed| {
        let mut ai = AiCommander::new(
            side,
            AiConfig { personality: a.generals[side as usize].unwrap_or(Personality::random(seed)), ..AiConfig::new(a.difficulty) },
            seed,
        );
        ai.deploy(&mut battle);
        ai
    };
    let enemy = commander(1, seed);
    let player = a.spectate.then(|| commander(0, seed + 17));
    let mut session = BattleSession::new(battle, content.units_ron.clone(), a.title);
    session.tutorial = a.tutorial;
    session.fog_of_war = a.fog;
    if let (Some(attacker), Some(ticks)) = (session.battle.setup.attacker, session.battle.ticks_left()) {
        let minutes = ticks / (60 * TICK_HZ as u64);
        let name = &session.battle.setup.armies[attacker as usize].name;
        let line = match &session.battle.setup.map.castle {
            Some(c) => format!("{name} storms {} and has {minutes} min to take it", c.name),
            None => format!("{name} attacks and has {minutes} min to win"),
        };
        session.push_log(line, true);
    }
    session.push_log("Deploy your army, then press Start Battle".into(), true);
    insert(commands, session, Commanders::Live { enemy, player });
}

/// Replaces every per-battle resource, so nothing carries over from the last one.
pub(crate) fn insert(commands: &mut Commands, session: BattleSession, commanders: Commanders) {
    commands.insert_resource(SimClock::new(&session.battle));
    commands.insert_resource(Selection::default());
    commands.insert_resource(commanders);
    commands.insert_resource(session);
}

/// The generals a scenario names.
pub fn scenario_generals(sc: &ScenarioDef) -> [Option<Personality>; 2] {
    [&sc.generals.0, &sc.generals.1].map(|name| Personality::parse(name))
}

/// `attacker` is the attacking side; the player is side 0.
pub fn quick_setup(content: &Content, map_stem: Option<&str>, seed: u64, budget: u32, attacker: u8) -> BattleSetup {
    let map = map_stem.and_then(|s| content.map(s)).unwrap_or(&content.maps[0].1).for_attacker(attacker);
    let army = |side: u8, salt: u64| {
        let attacks = side == attacker;
        let mut rng = ChaCha8Rng::seed_from_u64(seed ^ salt);
        if map.castle.is_some() {
            let (budget, most) = army_limits(&map, budget, attacks);
            return compose_siege_army(&content.defs, budget, attacks, &mut rng, most);
        }
        compose_army(&content.defs, army_budget(budget, attacks), ArmyStyle::Balanced, &mut rng, 40)
    };
    let enemy = army(1, 0xBEEF);
    let mut mine = army(0, 0xF00D);
    mine.retain(|u| u != "hatamoto");
    BattleSetup {
        map,
        armies: [
            ArmySetup { name: "Your army".into(), color: [0.75, 0.12, 0.1], units: mine, no_general: false },
            ArmySetup { name: "Enemy".into(), color: [0.12, 0.25, 0.75], units: enemy, no_general: false },
        ],
        seed,
        weather: Weather::Clear,
        time_of_day: TimeOfDay::Day,
        time_limit_s: TIME_LIMIT_S,
        attacker: Some(attacker),
    }
}
