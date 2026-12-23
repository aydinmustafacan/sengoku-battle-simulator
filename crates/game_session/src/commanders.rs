//! Who gives the orders that don't come from the player.
use ai::AiCommander;
use bevy::prelude::Resource;
use sim_core::replay::ReplayPlayer;
use sim_core::Battle;

/// Only one ever exists, so the variants' sizes don't matter.
#[allow(clippy::large_enum_variant)]
#[derive(Resource)]
pub enum Commanders {
    Live {
        enemy: AiCommander,
        /// When spectating, the player's side is commanded by this AI.
        player: Option<AiCommander>,
    },
    /// Watching a replay: every order comes from the recording.
    Replay(ReplayPlayer),
}

impl Commanders {
    /// Issue this tick's orders. False once a recording has run out.
    pub fn give_orders(&mut self, battle: &mut Battle) -> bool {
        match self {
            Commanders::Live { enemy, player } => {
                for ai in std::iter::once(enemy).chain(player) {
                    for c in ai.think(battle) {
                        let _ = battle.issue(ai.side, c);
                    }
                }
                true
            }
            Commanders::Replay(recording) => recording.feed(battle),
        }
    }
}
