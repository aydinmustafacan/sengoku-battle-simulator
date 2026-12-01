//! Shared game layer: battle state as Bevy resources, the sim bridge, input,
//! camera state and CLI args. Every other game crate builds on this one and
//! none of them depend on each other except `game_devtools -> game_ui`.
pub mod args;
pub mod bridge;
pub mod camera;
pub mod input;
pub mod state;
