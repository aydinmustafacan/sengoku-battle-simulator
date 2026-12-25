//! Shared fixtures for the AI's unit tests.
use crate::view::Known;
use sim_core::mapgen::Hill;
use sim_core::*;

/// The test field with no hills, forests or height noise.
pub fn flat_map() -> MapDef {
    let mut m = MapDef::test_field();
    m.hills.clear();
    m.forests.clear();
    m.noise_amp = 0.0;
    m
}

/// A flat map with a hill inside side 0's deployment zone, off to one side
/// (the AI looks for ground well above the zone's centre).
pub fn hill_map() -> MapDef {
    let mut m = flat_map();
    m.hills.push(Hill { x: 200.0, y: 100.0, radius: 80.0, height: 25.0 });
    m
}

pub fn army(units: &[&str], general: bool) -> ArmySetup {
    ArmySetup { name: "Test".into(), color: [1.0, 0.0, 0.0], units: units.iter().map(|s| s.to_string()).collect(), no_general: !general }
}

/// A battle still in deployment.
pub fn battle(map: MapDef, a: &[&str], b: &[&str], seed: u64) -> Battle {
    let setup = BattleSetup {
        map,
        armies: [army(a, false), army(b, false)],
        seed,
        weather: Weather::Clear,
        time_of_day: TimeOfDay::Day,
        time_limit_s: 600.0,
        attacker: None,
    };
    Battle::new(setup, DefLibrary::builtin())
}

pub fn started(mut b: Battle) -> Battle {
    b.issue(0, Command::StartBattle).unwrap();
    b
}

/// A hand-made sighting, for testing `SideView` queries without a battle.
pub fn known(id: UnitId, x: f32, y: f32, class: UnitClass, alive: u32) -> Known {
    Known {
        id,
        pos: Vec2::new(x, y),
        radius: 10.0,
        facing: Vec2::Y,
        class,
        alive,
        power: alive as f32,
        routing: false,
        in_melee: false,
        braced: false,
        can_brace: false,
        visible: true,
    }
}
