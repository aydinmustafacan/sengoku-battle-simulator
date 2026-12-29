//! What castles are made of: textures that repeat, unlike the plants' atlas.
//! See `tools/blender/castle_paint.py` for what they hold, and `castle.py` for
//! which of them a vertex shows.
use crate::ground::matte_light;
use crate::mist::Valley;
use bevy::asset::{embedded_asset, LoadState};
use bevy::image::{ImageAddressMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor};
use bevy::mesh::MeshVertexBufferLayoutRef;
use bevy::pbr::{ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, RenderPipelineDescriptor, SpecializedMeshPipelineError};
use bevy::shader::ShaderRef;

pub(crate) type CastleMaterial = ExtendedMaterial<StandardMaterial, CastleExt>;

pub(crate) struct CastleMaterialPlugin;

impl Plugin for CastleMaterialPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "castle.wesl");
        app.add_plugins(MaterialPlugin::<CastleMaterial>::default());
    }
}

const SHADER: &str = "embedded://game_render/castle.wesl";

/// How many textures there are, in the order of `LAYERS` in `castle_paint.py`.
pub const LAYERS: u32 = 7;

#[derive(Asset, AsBindGroup, TypePath, Clone, Debug)]
pub(crate) struct CastleExt {
    /// The plants', for what there is little of.
    #[texture(100)]
    #[sampler(101)]
    atlas: Handle<Image>,
    /// Colour, and how open to the sky.
    #[texture(102, dimension = "2d_array")]
    #[sampler(103)]
    color: Handle<Image>,
    /// Slope.
    #[texture(104, dimension = "2d_array")]
    normal: Handle<Image>,
    /// x: how much snow lies on what looks up, y: how bright lamps shine
    /// behind the windows.
    #[uniform(105)]
    season: Vec4,
    #[uniform(106)]
    valley: Valley,
}

impl MaterialExtension for CastleExt {
    fn vertex_shader() -> ShaderRef {
        SHADER.into()
    }
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }
    fn prepass_vertex_shader() -> ShaderRef {
        SHADER.into()
    }
    /// Some faces are seen but cast no shadow, as with the plants.
    fn enable_prepass() -> bool {
        false
    }
    fn specialize(
        _: &MaterialExtensionPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        _: MaterialExtensionKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        matte_light(descriptor);
        Ok(())
    }
}

pub(crate) struct CastleTextures {
    color: Handle<Image>,
    normal: Handle<Image>,
}

impl CastleTextures {
    pub(crate) fn load(assets: &AssetServer) -> CastleTextures {
        let load = |path: &'static str, is_srgb: bool| {
            let settings = move |s: &mut ImageLoaderSettings| {
                s.is_srgb = is_srgb;
                s.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                    address_mode_u: ImageAddressMode::Repeat,
                    address_mode_v: ImageAddressMode::Repeat,
                    anisotropy_clamp: 8,
                    ..ImageSamplerDescriptor::linear()
                });
            };
            assets.load_builder().with_settings(settings).load(path)
        };
        CastleTextures { color: load("textures/castle_color.ktx2", true), normal: load("textures/castle_normal.ktx2", false) }
    }

    pub(crate) fn ready(&self, assets: &AssetServer) -> bool {
        [&self.color, &self.normal].iter().all(|t| matches!(assets.load_state(t.id().untyped()), LoadState::Loaded))
    }

    pub(crate) fn material(&self, atlas: &Handle<Image>, snow: f32, lit: f32, valley: Valley) -> CastleMaterial {
        CastleMaterial {
            base: StandardMaterial { perceptual_roughness: 0.92, reflectance: 0.18, cull_mode: None, ..default() },
            extension: CastleExt {
                atlas: atlas.clone(),
                color: self.color.clone(),
                normal: self.normal.clone(),
                season: Vec4::new(snow, lit, 0.0, 0.0),
                valley,
            },
        }
    }
}
