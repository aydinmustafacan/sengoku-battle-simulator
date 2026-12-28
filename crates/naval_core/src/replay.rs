//! Replays: setup and command log reproduce a battle exactly.
use crate::battle::{NavalBattle, Phase};
use crate::defs::ShipLibrary;
use crate::orders::NavalLogged;
use crate::setup::NavalSetup;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NavalReplay {
    pub version: u32,
    pub setup: NavalSetup,
    /// `ships.ron` and `decks.ron` as they were.
    pub ships_ron: String,
    pub decks_ron: String,
    pub log: Vec<NavalLogged>,
    pub final_tick: u64,
    pub final_hash: u64,
}

impl NavalReplay {
    pub fn from_battle(b: &NavalBattle, files: &[String; 2]) -> Self {
        NavalReplay {
            version: 1,
            setup: b.setup.clone(),
            ships_ron: files[0].clone(),
            decks_ron: files[1].clone(),
            log: b.log.clone(),
            final_tick: b.tick,
            final_hash: b.state_hash(),
        }
    }
    pub fn to_ron(&self) -> String {
        ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::default()).unwrap_or_default()
    }
    pub fn from_ron(s: &str) -> Result<Self, String> {
        ron::from_str(s).map_err(|e| e.to_string())
    }
}

/// Feeds a recorded battle its orders, tick by tick.
#[derive(Clone)]
pub struct NavalReplayPlayer {
    log: Vec<NavalLogged>,
    next: usize,
    pub final_tick: u64,
    pub final_hash: u64,
}

impl NavalReplayPlayer {
    /// The recorded battle, deployed as it was, and the player for the rest.
    pub fn start(r: &NavalReplay) -> Result<(NavalBattle, Self), String> {
        let mut battle = NavalBattle::new(r.setup.clone(), ShipLibrary::from_ron(&r.ships_ron, &r.decks_ron)?);
        let mut player = NavalReplayPlayer { log: r.log.clone(), next: 0, final_tick: r.final_tick, final_hash: r.final_hash };
        while battle.phase == Phase::Deployment && player.apply_next(&mut battle) {}
        Ok((battle, player))
    }

    /// Gives the battle everything recorded for its current tick; call before
    /// each `step`. False once the recording is over.
    pub fn feed(&mut self, battle: &mut NavalBattle) -> bool {
        if battle.phase != Phase::Battle || battle.tick >= self.final_tick {
            return false;
        }
        while self.apply_next(battle) {}
        true
    }

    pub fn run_to_end(&mut self, battle: &mut NavalBattle) -> bool {
        while self.feed(battle) {
            battle.step();
        }
        battle.tick == self.final_tick && battle.state_hash() == self.final_hash
    }

    fn apply_next(&mut self, battle: &mut NavalBattle) -> bool {
        let Some(c) = self.log.get(self.next).filter(|c| c.tick <= battle.tick) else { return false };
        // Only accepted orders are in the log.
        let _ = battle.issue(c.side, c.cmd.clone());
        self.next += 1;
        true
    }
}
