//! Replays: setup, command log and stat reloads reproduce a battle exactly.
use crate::battle::{Battle, Phase};
use crate::defs::DefLibrary;
use crate::orders::{LoggedCommand, StatReload};
use crate::setup::BattleSetup;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Replay {
    pub version: u32,
    pub setup: BattleSetup,
    /// Raw unit-definition file the battle started with, so stat edits don't break old replays.
    pub units_ron: String,
    pub log: Vec<LoggedCommand>,
    /// Absent from version 1 replays.
    #[serde(default)]
    pub stat_reloads: Vec<StatReload>,
    pub final_tick: u64,
    pub final_hash: u64,
}

impl Replay {
    pub fn from_battle(b: &Battle, units_ron: &str) -> Self {
        Replay {
            version: 2,
            setup: b.setup.clone(),
            units_ron: units_ron.to_string(),
            log: b.log.clone(),
            stat_reloads: b.stat_reloads.clone(),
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

/// Feeds a recorded battle its orders, tick by tick. The caller owns the
/// battle, so the game can render it like a live one.
pub struct ReplayPlayer {
    log: Vec<LoggedCommand>,
    stat_reloads: Vec<StatReload>,
    next_command: usize,
    next_reload: usize,
    pub final_tick: u64,
    pub final_hash: u64,
}

impl ReplayPlayer {
    /// The recorded battle, deployed as it was, and the player for the rest.
    pub fn start(r: &Replay) -> Result<(Battle, Self), String> {
        let mut battle = Battle::new(r.setup.clone(), DefLibrary::from_ron(&r.units_ron)?);
        let mut player = ReplayPlayer {
            log: r.log.clone(),
            stat_reloads: r.stat_reloads.clone(),
            next_command: 0,
            next_reload: 0,
            final_tick: r.final_tick,
            final_hash: r.final_hash,
        };
        while battle.phase == Phase::Deployment && player.apply_next(&mut battle) {}
        Ok((battle, player))
    }

    /// Give the battle everything recorded for its current tick; call before
    /// each `Battle::step`. False once the recording is over.
    pub fn feed(&mut self, battle: &mut Battle) -> bool {
        if battle.phase != Phase::Battle || battle.tick >= self.final_tick {
            return false;
        }
        while self.apply_next(battle) {}
        true
    }

    /// Plays the rest of the recording; true if it ends in the recorded state.
    pub fn run_to_end(&mut self, battle: &mut Battle) -> bool {
        while self.feed(battle) {
            battle.step();
        }
        battle.state_hash() == self.final_hash
    }

    /// Applies the next recorded command or stat reload due by this tick.
    fn apply_next(&mut self, battle: &mut Battle) -> bool {
        if let Some(r) = self.stat_reloads.get(self.next_reload) {
            if r.tick <= battle.tick && r.after_commands <= self.next_command {
                // The text was valid when it was recorded.
                let _ = battle.reload_stats(&r.units_ron);
                self.next_reload += 1;
                return true;
            }
        }
        match self.log.get(self.next_command) {
            Some(c) if c.tick <= battle.tick => {
                let _ = battle.issue(c.side, c.cmd.clone());
                self.next_command += 1;
                true
            }
            _ => false,
        }
    }
}
