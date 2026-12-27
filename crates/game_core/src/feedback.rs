//! What the player just did, for the sounds that confirm it.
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
