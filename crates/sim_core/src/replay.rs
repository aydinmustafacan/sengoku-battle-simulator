//! Replays: setup + command log reproduce a battle exactly.
use crate::battle::{Battle, Phase};
use crate::defs::DefLibrary;
use crate::orders::LoggedCommand;
use crate::setup::BattleSetup;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Replay {
    pub version: u32,
    pub setup: BattleSetup,
    /// Raw unit-definition file used, so stat edits don't break old replays.
    pub units_ron: String,
    pub log: Vec<LoggedCommand>,
    pub final_tick: u64,
    pub final_hash: u64,
}

impl Replay {
    pub fn from_battle(b: &Battle, units_ron: &str) -> Self {
        Replay {
            version: 1,
            setup: b.setup.clone(),
            units_ron: units_ron.to_string(),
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

/// Plays a replay incrementally (usable by a renderer frame by frame).
pub struct ReplayPlayer {
    pub battle: Battle,
    log: Vec<LoggedCommand>,
    cursor: usize,
    pub final_tick: u64,
    pub final_hash: u64,
}

impl ReplayPlayer {
    pub fn new(r: &Replay) -> Result<Self, String> {
        let defs = DefLibrary::from_ron(&r.units_ron)?;
        let mut battle = Battle::new(r.setup.clone(), defs);
        let mut cursor = 0;
        // Deployment-phase commands.
        while cursor < r.log.len() && battle.phase == Phase::Deployment {
            let c = &r.log[cursor];
            let _ = battle.issue(c.side, c.cmd.clone());
            cursor += 1;
        }
        Ok(ReplayPlayer { battle, log: r.log.clone(), cursor, final_tick: r.final_tick, final_hash: r.final_hash })
    }
    /// Advance one tick, feeding logged commands for this tick.
    pub fn step(&mut self) -> bool {
        if self.battle.phase != Phase::Battle || self.battle.tick >= self.final_tick {
            return false;
        }
        while self.cursor < self.log.len() && self.log[self.cursor].tick <= self.battle.tick {
            let c = self.log[self.cursor].clone();
            let _ = self.battle.issue(c.side, c.cmd);
            self.cursor += 1;
        }
        self.battle.step();
        true
    }
    pub fn run_to_end(&mut self) -> bool {
        while self.step() {}
        self.battle.state_hash() == self.final_hash
    }
}
