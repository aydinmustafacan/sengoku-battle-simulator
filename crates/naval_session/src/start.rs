//! Starting battles at sea.
use crate::{NavalContent, NavalSession, Selection};
use bevy::prelude::*;
use game_core::session::{BattleSession, SimClock};
use naval_core::replay::NavalReplayPlayer;
use naval_core::*;

pub struct StartArgs {
    pub setup: NavalSetup,
    pub title: String,
    /// Whoever doesn't get orders from the player.
    pub admirals: Vec<Box<dyn Commander>>,
    pub fog: bool,
}

/// Who gives the orders that don't come from the player.
#[derive(Resource)]
pub enum Admirals {
    Live(Vec<Box<dyn Commander>>),
    Replay(NavalReplayPlayer),
}

impl Admirals {
    /// Gives this tick's orders. False once a recording has run out.
    pub fn give_orders(&mut self, battle: &mut NavalBattle) -> bool {
        match self {
            Admirals::Live(all) => {
                for a in all {
                    for cmd in a.command(battle) {
                        let _ = battle.issue(a.side(), cmd);
                    }
                }
                true
            }
            Admirals::Replay(recording) => recording.feed(battle),
        }
    }
}

/// Sets up the resources of a battle; the caller switches to `AppState::NavalBattle`.
pub fn start_battle(commands: &mut Commands, content: &NavalContent, a: StartArgs) {
    let mut battle = NavalBattle::new(a.setup, content.ships.clone());
    let mut admirals = Admirals::Live(a.admirals);
    // They draw up their fleets.
    admirals.give_orders(&mut battle);
    let mut session = NavalSession::new(battle, content.files.clone(), a.title);
    session.fog_of_war = a.fog;
    if let (Some(attacker), Some(ticks)) = (session.battle.setup.attacker, session.battle.ticks_left()) {
        let line =
            format!("{} attacks and has {} min to win", session.battle.setup.fleets[attacker as usize].name, ticks / (60 * TICK_HZ as u64));
        session.push_log(line, true);
    }
    session.push_log("Draw up your fleet, then press Start Battle", true);
    insert(commands, session, admirals);
}

/// Replaces every per-battle resource, so nothing carries over from the last one.
pub(crate) fn insert(commands: &mut Commands, session: NavalSession, admirals: Admirals) {
    commands.insert_resource(SimClock::at_sea());
    commands.insert_resource(Selection::default());
    commands.insert_resource(admirals);
    commands.insert_resource(session);
    // The sounds of a battle on land last as long as its session.
    commands.remove_resource::<BattleSession>();
}
