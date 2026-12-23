//! Whole AI-vs-AI battles through the public API, the way `headless` and the
//! game drive the AI.
use ai::{AiCommander, AiConfig, Difficulty};
use sim_core::*;

// Small but combined-arms, so every layer (line, missiles, cavalry, general) runs.
const ARMY: &[&str] = &["yari_ashigaru", "katana_samurai", "yumi_ashigaru", "yari_cavalry", "hatamoto"];

struct Outcome {
    winner: Option<u8>,
    reason: String,
    ticks: u64,
    hash: u64,
}

fn fight(seed: u64, a: Difficulty, b: Difficulty) -> Outcome {
    let army = |name: &str| ArmySetup {
        name: name.into(),
        color: [1.0, 1.0, 1.0],
        units: ARMY.iter().map(|s| s.to_string()).collect(),
        no_general: true,
    };
    let mut map = MapDef::test_field();
    map.forests.clear();
    let setup = BattleSetup {
        map,
        armies: [army("South"), army("North")],
        seed,
        weather: Weather::Clear,
        time_of_day: TimeOfDay::Day,
        time_limit_s: 600.0,
    };
    let mut bt = Battle::new(setup, DefLibrary::builtin());
    let mut ais = [
        AiCommander::new(0, AiConfig { difficulty: a, cheat_vision: false }, seed),
        AiCommander::new(1, AiConfig { difficulty: b, cheat_vision: false }, seed + 1),
    ];
    for ai in ais.iter_mut() {
        ai.deploy(&mut bt);
    }
    bt.issue(0, Command::StartBattle).unwrap();
    while bt.phase == Phase::Battle {
        for ai in ais.iter_mut() {
            for c in ai.think(&bt) {
                // The AI must only give orders the rules accept.
                if let Err(e) = bt.issue(ai.side, c.clone()) {
                    panic!("side {} issued a rejected order {c:?}: {e:?}", ai.side);
                }
            }
        }
        bt.step();
    }
    let r = bt.result.clone().expect("finished battle has a result");
    Outcome { winner: r.winner, reason: r.reason, ticks: bt.tick, hash: bt.state_hash() }
}

#[test]
fn ai_battle_is_fought_to_a_decision() {
    // The AIs must close and fight it out; a mirror match may end with both
    // armies broken, but never with the clock running out.
    let o = fight(11, Difficulty::Normal, Difficulty::Normal);
    assert!(!o.reason.contains("Time"), "armies never closed: {} after {} ticks (winner {:?})", o.reason, o.ticks, o.winner);
}

#[test]
fn ai_battle_replays_identically() {
    let a = fight(4, Difficulty::Hard, Difficulty::Easy);
    let b = fight(4, Difficulty::Hard, Difficulty::Easy);
    assert_eq!((a.winner, a.ticks, a.hash), (b.winner, b.ticks, b.hash));
}
