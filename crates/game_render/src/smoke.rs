//! Material of gun smoke, dust, spray and fire. Every puff shares one mesh and one material;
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
    /// Direction towards the sun; w is 1 where snow lies.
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

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PuffKind {
    Smoke,
    Dust,
    /// Water thrown up by feet and hooves.
    Splash,
    /// Fire from a muzzle.
    Flash,
    /// Burns on; its age doesn't matter.
    Flame,
    /// Smoke of many shots that hangs over the field and drifts away.
    Bank,
    /// A ring spreading on water, on a square that lies flat.
    Ring,
    /// Earth thrown up by a bullet.
    Kick,
    /// What a charge leaves in the air.
    Cloud,
    /// Black smoke of a burning house.
    Soot,
    /// Sparks that a fire throws up.
    Ember,
    /// A great ragged flame, one of many on a burning house.
    Blaze,
    /// A column of water that something falling into the sea throws up. Its
    /// place is that of its foot.
    Plume,
    /// A sheet of water that a bow throws aside; it falls back.
    Spray,
    /// What a cannon coughs out: thick, fast at first, then it rolls and hangs.
    Gust,
    /// Lumps of earth that a hoof throws up behind it.
    Clods,
}

/// Bits: 0-11 age (0..1), 12-19 seed, 20-23 kind. Must match `smoke.wesl`.
pub fn puff_tag(age: f32, seed: u8, kind: PuffKind) -> MeshTag {
    MeshTag::new((age.clamp(0.0, 1.0) * 4095.0) as u32 | (seed as u32) << 12 | (kind as u32) << 20)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tag_fields_do_not_overlap() {
        assert_eq!(puff_tag(2.0, 0, PuffKind::Smoke).value, 0xfff);
        assert_eq!(puff_tag(0.0, 255, PuffKind::Smoke).value, 0xff000);
        assert_eq!(puff_tag(0.0, 0, PuffKind::Flame).value, 0x400000);
        assert!(PuffKind::Clods as u32 <= 15, "four bits");
    }
}
