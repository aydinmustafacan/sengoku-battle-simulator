//! The naval battle on screen: its resources and clock, the player's
//! selection and orders, and replays. What `game_core` and `game_session` are to
//! battles on land, and like them it knows neither renderer nor AI: whoever
//! starts a battle hands over the admirals as [`naval_core::Commander`]s.
mod camera;
mod drive;
mod input;
mod narrate;
pub mod plans;
mod replays;
mod session;
mod start;

pub use drive::NavalSessionPlugin;
pub use input::{DragState, Selection};
pub use replays::{is_naval, save_replay, start_replay};
pub use session::{NavalContent, NavalSession};
pub use start::{start_battle, Admirals, StartArgs};
