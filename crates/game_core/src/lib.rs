//! Shared game layer: the running battle as Bevy resources, input,
//! camera state and CLI args. Every other game crate builds on this one. It
//! must not depend on `ai`: see `game_session`.
pub mod args;
pub mod camera;
pub mod feedback;
pub mod graphics;
pub mod input;
pub mod plans;
pub mod relief;
pub mod session;
pub mod state;
pub mod symbols;
