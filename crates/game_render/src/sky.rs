//! The sky where Bevy's atmosphere has none: clouds, stars and the moon.
//!
//! In clear weather by day the atmosphere paints the sky and this only lays
//! clouds over it. Otherwise it paints all of it, and the distance fog takes
//! the colour of its horizon, so that the hills fade into the sky.
use crate::render3d::View3d;
use bevy::asset::{embedded_asset, RenderAssetUsages};
use bevy::camera::visibility::NoFrustumCulling;
use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use bevy::render::mesh::{Indices, PrimitiveTopology};
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::shader::ShaderRef;
use game_core::state::AppState;
use sim_core::{TimeOfDay, Weather};

pub struct SkyPlugin;

impl Plugin for SkyPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "sky.wesl");
        app.add_plugins(MaterialPlugin::<SkyMaterial>::default());
    }
}

const SHADER: &str = "embedded://game_render/sky.wesl";

#[derive(Asset, AsBindGroup, TypePath, Clone, Debug)]
pub struct SkyMaterial {
    #[uniform(0)]
    params: SkyParams,
    #[texture(1)]
    #[sampler(2)]
    noise: Handle<Image>,
    /// Whether the atmosphere shows between the clouds.
    overlay: bool,
}

#[derive(ShaderType, Clone, Debug)]
struct SkyParams {
    horizon: Vec4,
    zenith: Vec4,
    /// Clouds in the light and in the shade.
    lit: Vec4,
    shade: Vec4,
    /// Towards the sun or moon.
    light: Vec4,
    /// Share of the sky under clouds, brightness of the stars, overlay.
    amounts: Vec4,
}

impl Material for SkyMaterial {
    fn vertex_shader() -> ShaderRef {
        SHADER.into()
    }
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }
    fn alpha_mode(&self) -> AlphaMode {
        if self.overlay {
            AlphaMode::Blend
        } else {
            AlphaMode::Opaque
        }
    }
    /// Behind every other transparent thing.
    fn depth_bias(&self) -> f32 {
        -1.0e6
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
}

/// Only the sky right around a low sun is as red as its horizon is painted;
/// mist and water take their light from all of it.
fn muted(c: Vec3) -> Vec3 {
    let red = ((c.x - c.z) / c.x.max(1e-4)).clamp(0.0, 1.0);
    let grey = Vec3::new(0.95, 0.92, 1.0) * c.dot(Vec3::new(0.21, 0.72, 0.07));
    c.lerp(grey, 0.75 * red) * (1.0 - 0.3 * red)
}

/// Colours of the sky for a time of day and weather.
pub struct Sky {
    /// Also the colour of the distance.
    pub horizon: Color,
    zenith: Color,
    lit: Color,
    shade: Color,
    cover: f32,
    stars: f32,
}

impl Sky {
    pub fn of(time: TimeOfDay, weather: Weather) -> Sky {
        let c = Color::srgb;
        let (horizon, zenith, lit, shade) = match (time, weather) {
            (TimeOfDay::Day, Weather::Clear) => (c(0.62, 0.74, 0.88), c(0.30, 0.48, 0.78), c(0.97, 0.96, 0.94), c(0.66, 0.71, 0.79)),
            (TimeOfDay::Day, Weather::Rain) => (c(0.42, 0.46, 0.51), c(0.29, 0.33, 0.38), c(0.50, 0.54, 0.58), c(0.25, 0.28, 0.33)),
            (TimeOfDay::Day, Weather::Fog) => (c(0.71, 0.74, 0.76), c(0.62, 0.66, 0.70), c(0.74, 0.77, 0.79), c(0.60, 0.64, 0.68)),
            (TimeOfDay::Dusk, Weather::Clear) => (c(0.90, 0.58, 0.38), c(0.36, 0.36, 0.52), c(1.0, 0.70, 0.48), c(0.50, 0.40, 0.46)),
            (TimeOfDay::Dusk, Weather::Rain) => (c(0.42, 0.37, 0.37), c(0.33, 0.32, 0.36), c(0.62, 0.50, 0.44), c(0.30, 0.28, 0.32)),
            (TimeOfDay::Dusk, Weather::Fog) => (c(0.72, 0.62, 0.55), c(0.55, 0.51, 0.52), c(0.76, 0.65, 0.57), c(0.54, 0.50, 0.50)),
            (TimeOfDay::Night, Weather::Clear) => (c(0.125, 0.165, 0.265), c(0.035, 0.05, 0.115), c(0.24, 0.28, 0.38), c(0.07, 0.09, 0.16)),
            (TimeOfDay::Night, Weather::Rain) => (c(0.125, 0.145, 0.185), c(0.06, 0.07, 0.10), c(0.17, 0.19, 0.24), c(0.06, 0.07, 0.10)),
            (TimeOfDay::Night, Weather::Fog) => (c(0.19, 0.22, 0.28), c(0.12, 0.14, 0.20), c(0.22, 0.25, 0.31), c(0.13, 0.15, 0.20)),
        };
        let cover = match (weather, time) {
            (Weather::Clear, TimeOfDay::Night) => 0.60,
            (Weather::Clear, _) => 0.76,
            _ => 1.0,
        };
        let stars = if time == TimeOfDay::Night && weather == Weather::Clear { 1.0 } else { 0.0 };
        Sky { horizon, zenith, lit, shade, cover, stars }
    }

    /// What mist and still water show of it, as linear colours.
    pub fn mist(&self) -> Vec3 {
        let [a, b] = [self.horizon, self.lit].map(|c| c.to_linear().to_vec3());
        muted(a.lerp(b, 0.35))
    }

    pub fn reflected(&self) -> [Vec4; 2] {
        [self.horizon, self.zenith].map(|c| muted(c.to_linear().to_vec3()).extend(1.0))
    }

    /// Fog that thins out gradually: what is far never quite disappears.
    pub fn fog(&self, weather: Weather) -> DistanceFog {
        let falloff = match weather {
            Weather::Fog => FogFalloff::ExponentialSquared { density: 0.0045 },
            Weather::Rain => FogFalloff::Exponential { density: 0.0017 },
            Weather::Clear => FogFalloff::Exponential { density: 0.00042 },
        };
        DistanceFog { color: self.horizon, falloff, ..default() }
    }

    pub fn spawn(
        &self,
        commands: &mut Commands,
        overlay: bool,
        sun_dir: Vec3,
        noise: &Handle<Image>,
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<SkyMaterial>,
    ) {
        let linear = |c: Color| c.to_linear().to_vec4();
        let params = SkyParams {
            horizon: linear(self.horizon),
            zenith: linear(self.zenith),
            lit: linear(self.lit),
            shade: linear(self.shade),
            light: (-sun_dir.normalize()).extend(0.0),
            amounts: Vec4::new(self.cover, self.stars, overlay as u32 as f32, 0.0),
        };
        // One triangle that covers the screen.
        let corners = vec![[-1.0, -1.0, 0.0], [3.0, -1.0, 0.0], [-1.0, 3.0, 0.0]];
        let mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, corners)
            .with_inserted_indices(Indices::U32(vec![0, 1, 2]));
        commands.spawn((
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(materials.add(SkyMaterial { params, noise: noise.clone(), overlay })),
            Transform::default(),
            (NoFrustumCulling, NotShadowCaster),
            View3d,
            DespawnOnExit(AppState::Battle),
        ));
    }
}
