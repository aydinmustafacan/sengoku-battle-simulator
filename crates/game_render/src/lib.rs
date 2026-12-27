//! 2D and 3D battle views.
mod grass;
pub mod ground;
pub mod meshes;
pub mod nature;
pub mod render2d;
pub mod render3d;
pub mod sky_light;
pub mod smoke;
pub mod soldier_anim;
pub mod soldier_model;
pub mod terrain_tex;
pub mod tuning;
pub mod water;

pub use render2d::Render2dPlugin;
pub use render3d::Render3dPlugin;
