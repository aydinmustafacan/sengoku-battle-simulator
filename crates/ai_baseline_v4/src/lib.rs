//! FROZEN copy of the `ai` crate as of commit ea80b67 (without its tests), except
//! that its forecasts read the battle's `CombatRules`: by the original rules it
//! gives the same orders as that commit did. Kept as a fixed benchmark opponent
//! (`headless duel --b v4:hard`). Do not edit.
//!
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
//! Layout: [`config`] (difficulty), [`params`] (tunable numbers),
//! [`personality`] (what a general values), [`plan`] (plans and roles), [`view`]
//! (fog-filtered perception), [`influence`] and [`composition`] (what the
//! general makes of it), `commander` (the decision layers), and
//! `army` (army composition under a point budget).

mod army;
mod commander;
pub mod composition;
pub mod config;
pub mod evaluator;
pub mod htn;
pub mod influence;
pub mod odds;
pub mod params;
pub mod personality;
pub mod plan;
pub mod view;

pub use army::{army_cost, compose_army, ArmyStyle};
pub use commander::{AiCommander, Manoeuvre};
pub use composition::ArmyKind;
pub use config::{AiConfig, Difficulty};
pub use params::{AiParams, ParamSpec};
pub use personality::Personality;
pub use plan::{Plan, Role};
pub use view::{Known, SideView};
