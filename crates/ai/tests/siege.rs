//! Two AIs around a castle, whichever side has it.
use ai::{compose_siege_army, AiCommander, AiConfig, Difficulty};
use rand::SeedableRng;
use sim_core::*;

/// Plays a siege of the hill fort and tells who won, whether anybody of the
/// attackers got into it, and how it ended.
fn siege(player_defends: bool, seed: u64) -> (Option<u8>, bool, String) {
    let maps = content::load_maps(&content::find_assets_dir());
    let map = maps.into_iter().find(|(stem, _)| stem == "castle_hill_fort").expect("the hill fort").1;
    let map = if player_defends { map.mirrored() } else { map };
    let defs = DefLibrary::builtin();
    let mut rng = rand_chacha::ChaCha8Rng::seed_from_u64(seed);
    let attacker = u8::from(player_defends);
    let mut army = |side: u8| ArmySetup {
        name: format!("side {side}"),
        color: [1.0; 3],
        units: compose_siege_army(&defs, if side == attacker { 9600 } else { 6000 }, side == attacker, &mut rng, 30),
        no_general: false,
    };
    let setup = BattleSetup {
        map,
        armies: [army(0), army(1)],
        seed,
        weather: Weather::Clear,
        time_of_day: TimeOfDay::Day,
        time_limit_s: TIME_LIMIT_S,
        attacker: Some(attacker),
    };
    let mut b = Battle::new(setup, defs);
    let mut ais = [0, 1].map(|s| AiCommander::new(s, AiConfig::new(Difficulty::Hard), seed + s as u64));
    for ai in &mut ais {
        ai.deploy(&mut b);
    }
    b.issue(0, Command::StartBattle).unwrap();
    let mut inside = false;
    while b.phase == Phase::Battle {
        for ai in &mut ais {
            for c in ai.think(&b) {
                let _ = b.issue(ai.side, c);
            }
        }
        b.step();
        inside |=
            b.tick.is_multiple_of(100) && b.units.iter().any(|u| u.side == attacker && u.alive > 0 && b.terrain.level_at(u.centroid) > 0);
    }
    let r = b.result.unwrap();
    (r.winner, inside, r.reason)
}

#[test]
fn ais_storm_and_hold_a_castle_on_either_side_of_the_map() {
    for player_defends in [false, true] {
        let all: Vec<_> = (0..4).map(|seed| siege(player_defends, seed)).collect();
        println!("player defends {player_defends}: {all:?}");
        assert!(all.iter().filter(|o| o.1).count() >= 3, "they hardly get in: {all:?}");
        assert!(all.iter().all(|o| o.0.is_some()), "{all:?}");
    }
}
