//! The battle at sea as the player sees it: the sea and its coasts, ships and
//! their crews, shot, fire and smoke in 3D, and a plain chart in 2D. Camera,
//! light and sky are `game_render::stage`'s; nothing here changes the battle.
mod chart;
mod coast;
mod crew;
mod effects;
mod foam;
mod gear;
mod lanterns;
mod marks;
mod mirror;
mod scene;
mod sea;
mod ship_model;
mod ships;
mod stains;
mod surf;
mod waves;
mod whitecaps;
mod wreckage;

pub use scene::NavalRenderPlugin;

use bevy::prelude::*;

/// A place in the rules' axes, in the scene's.
fn world(p: Vec2, height: f32) -> Vec3 {
    Vec3::new(p.x, height, -p.y)
}

/// The turn that brings what looks along -z to look that way.
fn heading(facing: Vec2) -> Quat {
    Transform::IDENTITY.looking_to(Vec3::new(facing.x, 0.0, -facing.y), Vec3::Y).rotation
}
