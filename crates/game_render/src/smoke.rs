//! Gun smoke and dust material. Every puff shares one mesh and one material;
//! its age, look and type travel in the [`MeshTag`], so puffs next to each
//! other in depth order draw together.
use bevy::asset::embedded_asset;
use bevy::mesh::MeshTag;
use bevy::prelude::*;
use bevy::render::render_resource::AsBindGroup;
use bevy::shader::ShaderRef;

pub struct SmokePlugin;

impl Plugin for SmokePlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "smoke.wesl");
        app.add_plugins(MaterialPlugin::<SmokeMaterial>::default());
    }
}

#[derive(Asset, AsBindGroup, TypePath, Clone, Debug)]
pub struct SmokeMaterial {
    /// Colour of the sunlit side.
    #[uniform(0)]
    pub lit: LinearRgba,
    /// Colour of the shaded side.
    #[uniform(0)]
    pub shade: LinearRgba,
    /// Direction towards the sun.
    #[uniform(0)]
    pub sun: Vec4,
    /// Tiling noise; only the alpha channel is used.
    #[texture(1)]
    #[sampler(2)]
    pub noise: Handle<Image>,
}

impl Material for SmokeMaterial {
    fn fragment_shader() -> ShaderRef {
        "embedded://game_render/smoke.wesl".into()
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Premultiplied
    }
}

/// Bits: 0-11 age (0..1), 12-19 seed, 20 dust. Must match `smoke.wesl`.
pub fn puff_tag(age: f32, seed: u8, dust: bool) -> MeshTag {
    MeshTag::new((age.clamp(0.0, 1.0) * 4095.0) as u32 | (seed as u32) << 12 | (dust as u32) << 20)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tag_fields_do_not_overlap() {
        assert_eq!(puff_tag(2.0, 0, false).value, 0xfff);
        assert_eq!(puff_tag(0.0, 255, false).value, 0xff000);
        assert_eq!(puff_tag(0.0, 0, true).value, 0x100000);
    }
}
