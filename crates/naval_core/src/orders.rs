use crate::fleet::ShipId;
use serde::{Deserialize, Serialize};
use sim_base::math::Vec2;

/// Everything a commander (player or AI) can tell a fleet.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum NavalCommand {
    /// Go there and turn to `facing`. `queue`: after what she is doing now.
    Move {
        ship: ShipId,
        dest: Vec2,
        facing: Option<Vec2>,
        queue: bool,
    },
    /// Fight a ship: from a distance, or lay alongside and board her.
    Attack {
        ship: ShipId,
        target: ShipId,
        board: bool,
        queue: bool,
    },
    Halt {
        ship: ShipId,
    },
    /// Row for all they are worth.
    SetRowHard {
        ship: ShipId,
        on: bool,
    },
    SetSail {
        ship: ShipId,
        on: bool,
    },
    FireAtWill {
        ship: ShipId,
        on: bool,
    },
    /// Burning arrows instead of plain ones.
    FireArrows {
        ship: ShipId,
        on: bool,
    },
    /// Cut the ropes that tie her to others.
    CutLoose {
        ship: ShipId,
    },
    /// The admiral's drum: heartens the ships around the flagship.
    Drum {
        ship: ShipId,
    },
    /// Instant placement during deployment.
    Deploy {
        ship: ShipId,
        pos: Vec2,
        facing: Vec2,
    },
    StartBattle,
}

impl NavalCommand {
    pub fn ship(&self) -> Option<ShipId> {
        use NavalCommand::*;
        match *self {
            Move { ship, .. }
            | Attack { ship, .. }
            | Halt { ship }
            | SetRowHard { ship, .. }
            | SetSail { ship, .. }
            | FireAtWill { ship, .. }
            | FireArrows { ship, .. }
            | CutLoose { ship }
            | Drum { ship }
            | Deploy { ship, .. } => Some(ship),
            StartBattle => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NavalLogged {
    pub tick: u64,
    pub side: u8,
    pub cmd: NavalCommand,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavalCommandError {
    NoSuchShip,
    NotYourShip,
    /// Fleeing, taken or sunk.
    CannotObey,
    BadTarget,
    WrongPhase,
    OutsideDeployment,
    TooShallow,
    NotReady,
}

/// Whoever leads a fleet without a player: it gets the battle to look at and
/// gives the same orders that a player could.
pub trait Commander: Send + Sync {
    fn side(&self) -> u8;
    /// Called every tick, and once before the battle starts.
    fn command(&mut self, battle: &crate::NavalBattle) -> Vec<NavalCommand>;
}
