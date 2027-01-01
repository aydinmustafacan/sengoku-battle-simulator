//! What a battle tells the outside: events of the last tick and the final result.
use super::{Battle, Phase};
use crate::army::*;
use crate::defs::{EngineKind, MissileKind};
use crate::math::{Vec2, Vec3};

/// Things that happened during the last tick, for effects, audio and logs.
#[derive(Clone, Debug, PartialEq)]
pub enum BattleEvent {
    Killed {
        pos: Vec2,
        side: u8,
    },
    MeleeHit {
        pos: Vec2,
    },
    Fired {
        pos: Vec2,
        kind: MissileKind,
        unit: UnitId,
    },
    Impact {
        pos: Vec2,
        kind: MissileKind,
    },
    Charge {
        pos: Vec2,
        braced: bool,
    },
    Routed {
        unit: UnitId,
    },
    Rallied {
        unit: UnitId,
    },
    Shattered {
        unit: UnitId,
    },
    GeneralKilled {
        side: u8,
    },
    RallyCry {
        unit: UnitId,
    },
    /// A siege engine shot, and what it threw came down.
    EngineFired {
        pos: Vec2,
        unit: UnitId,
    },
    EngineHit {
        pos: Vec2,
        piece: Option<u16>,
        kind: EngineKind,
        /// How high it struck, and how fast it came.
        z: f32,
        vel: Vec3,
    },
    /// Men are ramming a gate or hacking at a barricade.
    Rammed {
        pos: Vec2,
    },
    /// A piece of the castle fell, by fire or by force.
    PieceFell {
        piece: u16,
        burnt: bool,
    },
    /// A building creaks and will come down in a moment, burnt or shot to pieces.
    PieceGivesWay {
        piece: u16,
        burnt: bool,
    },
    /// A powder store blew up.
    Explosion {
        pos: Vec2,
    },
    GateTaken {
        piece: u16,
        side: u8,
    },
    LadderRaised {
        pos: Vec2,
    },
    LadderFell {
        pos: Vec2,
    },
    /// A man lost his hold on a wall.
    Fell {
        pos: Vec2,
        height: f32,
    },
    BattleEnded {
        winner: Option<u8>,
    },
}

#[derive(Clone, Debug)]
pub struct UnitResult {
    pub name: String,
    pub side: u8,
    pub initial: u32,
    pub alive: u32,
    pub kills: u32,
    pub state: MoraleState,
}

#[derive(Clone, Debug)]
pub struct BattleResult {
    pub winner: Option<u8>,
    pub reason: String,
    pub duration_s: f32,
    pub initial: [u32; 2],
    pub dead: [u32; 2],
    pub escaped: [u32; 2],
    pub units: Vec<UnitResult>,
}

impl Battle {
    /// End the battle now (also used for "retreat" / surrender).
    pub fn finish(&mut self, winner: Option<u8>, reason: String) {
        let mut initial = [0; 2];
        let mut dead = [0; 2];
        let mut escaped = [0; 2];
        for s in &self.soldiers {
            initial[s.side as usize] += 1;
            match s.state {
                SoldierState::Dead => dead[s.side as usize] += 1,
                SoldierState::Escaped => escaped[s.side as usize] += 1,
                _ => {}
            }
        }
        let units = self
            .units
            .iter()
            .map(|u| UnitResult {
                name: u.name.clone(),
                side: u.side,
                initial: u.initial,
                alive: u.alive,
                kills: u.kills,
                state: u.morale_state,
            })
            .collect();
        self.result = Some(BattleResult { winner, reason, duration_s: self.time_s(), initial, dead, escaped, units });
        self.phase = Phase::Ended;
        self.events.push(BattleEvent::BattleEnded { winner });
    }
}
