//! What the player just did, for the sounds that confirm it, and what the
//! renderer alone knows has happened.
use bevy::prelude::*;
use sim_core::UnitId;

/// One per action of the player, however many units it concerns: twenty units
/// told to attack are one `Attack`.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommandFeedback {
    UnitSelected(UnitId),
    GroupSelected,
    Move,
    Attack,
    /// An attack at the run.
    Charge,
    Halt,
    /// A line drawn out, or a frontage changed.
    FormationChanged,
    /// Run or walk, hold fire or fire at will.
    StanceChanged,
    Rally,
    /// Every unit refused.
    InvalidOrder,
}

/// A fence or a stretch of palisade went down. Only the 3D view breaks them,
/// and only for the eye: to the simulation they still stand.
#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct FenceBroken {
    pub pos: Vec2,
}

/// A building inside a castle came down, which the simulation doesn't know.
#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct BuildingFell {
    pub pos: Vec2,
}
