//! Two AIs around a castle, whichever side has it.
use ai::{compose_siege_army, AiCommander, AiConfig, Difficulty};
use rand::SeedableRng;
use sim_core::*;

/// What came of a siege.
#[derive(Debug)]
#[allow(dead_code)] // `reason` is for the messages of failed tests
struct Siege {
    winner: Option<u8>,
    /// Somebody of the attackers got into the castle.
    inside: bool,
    reason: String,
    /// Orders to burn a building: of the attacker, and of the garrison.
    burns: [usize; 2],
    /// Orders to walk into flames.
    into_fire: usize,
}

fn siege(castle: &str, player_defends: bool, seed: u64) -> Siege {
    let maps = content::load_maps(&content::find_assets_dir());
    let map = maps.into_iter().find(|(stem, _)| stem == castle).expect("the castle").1;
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
    let (mut inside, mut burns, mut into_fire) = (false, [0; 2], 0);
    while b.phase == Phase::Battle {
        for ai in &mut ais {
            for c in ai.think(&b) {
                match &c {
                    Command::Assault { piece, .. } => {
                        let castle = b.terrain.castle.as_ref().unwrap();
                        burns[usize::from(ai.side != attacker)] += usize::from(castle.pieces[*piece as usize].building().is_some());
                    }
                    Command::Move { dest, .. } => into_fire += usize::from(b.terrain.is_deadly(*dest)),
                    _ => {}
                }
                let _ = b.issue(ai.side, c);
            }
        }
        b.step();
        inside |=
            b.tick.is_multiple_of(100) && b.units.iter().any(|u| u.side == attacker && u.alive > 0 && b.terrain.level_at(u.centroid) > 0);
    }
    let r = b.result.unwrap();
    Siege { winner: r.winner, inside, reason: r.reason, burns, into_fire }
}

#[test]
fn ais_storm_and_hold_a_castle_on_either_side_of_the_map() {
    for player_defends in [false, true] {
        let all: Vec<_> = (0..4).map(|seed| siege("castle_hill_fort", player_defends, seed)).collect();
        println!("player defends {player_defends}: {all:?}");
        assert!(all.iter().filter(|o| o.inside).count() >= 3, "they hardly get in: {all:?}");
        assert!(all.iter().all(|o| o.winner.is_some()), "{all:?}");
    }
}

#[test]
fn ais_use_fire_and_keep_out_of_it() {
    let all: Vec<_> = (0..2).map(|seed| siege("castle_great", false, seed)).collect();
    println!("{all:?}");
    for who in 0..2 {
        assert!(all.iter().any(|o| o.burns[who] > 0), "side {who} burns nothing: {all:?}");
    }
    assert!(all.iter().all(|o| o.into_fire == 0), "{all:?}");
}
