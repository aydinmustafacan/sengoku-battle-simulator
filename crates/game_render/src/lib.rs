//! 2D and 3D battle views.
pub mod banner;
pub mod burning;
mod contact;
pub mod effects;
mod grass;
pub mod ground;
pub mod meshes;
pub mod mist;
pub mod nature;
pub mod palette;
mod photo;
pub mod rain;
pub mod render2d;
pub mod render3d;
mod resolution;
mod scenery;
pub mod sky;
pub mod sky_light;
pub mod smoke;
pub mod soldier_anim;
pub mod soldier_model;
pub mod terrain_tex;
pub mod traces;
pub mod tuning;
pub mod water;

pub use render2d::Render2dPlugin;
pub use render3d::Render3dPlugin;
