//! Running a battle: starting one (or a replay), stepping the simulation on
//! a fixed timestep, and letting the AI or a recording give the orders.
//!
//! The only game crate besides the UI that knows the `ai` crate; `game_core`
//! and the renderers don't, so AI edits don't recompile them.
mod commanders;
mod drive;
mod hot_reload;
mod replays;
mod start;

pub use commanders::Commanders;
pub use drive::SessionPlugin;
pub use replays::{save_replay, start_replay};
pub use start::{quick_setup, scenario_generals, start_battle, StartArgs};
