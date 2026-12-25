//! Enemy commander. Three layers, all issuing ordinary [`Command`]s:
//!
//! 1. **General** (strategic): picks a battle plan from what it can see.
//! 2. **Groups** (tactical): keeps the line together, positions missiles,
//!    runs cavalry flanking and charge cycles, commits the reserve.
//! 3. **Unit reflexes**: retreat skirmishers, avoid braced spears, rally.
//!
//! The AI reads the battle only through a [`SideView`] filtered by its own
//! line of sight unless `cheat_vision` is enabled.
//!
//! Layout: [`config`] (difficulty), [`params`] (tunable numbers), [`plan`] (plans and roles), [`view`]
//! (fog-filtered perception), `commander` (the decision layers), and
//! `army` (army composition under a point budget).

mod army;
mod commander;
pub mod config;
pub mod params;
pub mod plan;
#[cfg(test)]
mod test_util;
pub mod view;

pub use army::{army_cost, compose_army, ArmyStyle};
pub use commander::AiCommander;
pub use config::{AiConfig, Difficulty};
pub use params::{AiParams, ParamSpec};
pub use plan::{Plan, Role};
pub use view::{Known, SideView};
