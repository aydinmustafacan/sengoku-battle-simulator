use crate::army::UnitId;
use crate::math::Vec2;
use serde::{Deserialize, Serialize};

/// Everything a commander (player or AI) can tell the battle.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Command {
    /// Move so that the front-rank centre ends at `dest`, facing `facing`,
    /// optionally with a new frontage of `files` soldiers.
    Move {
        unit: UnitId,
        dest: Vec2,
        facing: Option<Vec2>,
        files: Option<u32>,
        run: bool,
    },
    Attack {
        unit: UnitId,
        target: UnitId,
        run: bool,
    },
    /// Bring down a piece of the castle: archers and mangonels set it alight,
    /// guns break it, all others ram a gate or put torches to it. For men on
    /// foot a wall is something to climb over.
    Assault {
        unit: UnitId,
        piece: u16,
        run: bool,
    },
    Halt {
        unit: UnitId,
    },
    SetRun {
        unit: UnitId,
        run: bool,
    },
    FireAtWill {
        unit: UnitId,
        on: bool,
    },
    /// General's ability: steadies nearby wavering and routing units.
    Rally {
        unit: UnitId,
    },
    /// Instant placement during deployment.
    Deploy {
        unit: UnitId,
        pos: Vec2,
        facing: Vec2,
        files: Option<u32>,
    },
    StartBattle,
    /// Carry out a `Move`, `Attack` or `Assault` once the unit is done with all it was
    /// told before. Any such order without `Queue`, or a `Halt`, drops the rest.
    Queue(Box<Command>),
}

impl Command {
    pub fn unit(&self) -> Option<UnitId> {
        match *self.order() {
            Command::Move { unit, .. }
            | Command::Attack { unit, .. }
            | Command::Assault { unit, .. }
            | Command::Halt { unit }
            | Command::SetRun { unit, .. }
            | Command::FireAtWill { unit, .. }
            | Command::Rally { unit }
            | Command::Deploy { unit, .. } => Some(unit),
            Command::StartBattle | Command::Queue(_) => None,
        }
    }

    /// What is to be done, now or later.
    pub fn order(&self) -> &Command {
        match self {
            Command::Queue(next) => next,
            now => now,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LoggedCommand {
    pub tick: u64,
    pub side: u8,
    pub cmd: Command,
}

/// A mid-battle change of unit stats: made at `tick`, once the first
/// `after_commands` entries of the command log had been issued.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StatReload {
    pub tick: u64,
    pub after_commands: usize,
    pub units_ron: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CommandError {
    NoSuchUnit,
    NotYourUnit,
    UnitCannotObey,
    BadTarget,
    WrongPhase,
    OutsideDeployment,
    /// Only moves and attacks can wait their turn.
    CannotQueue,
}
