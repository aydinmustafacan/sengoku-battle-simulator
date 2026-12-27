//! Rain: streaks around the camera and splashes on the ground, in one draw.
//! The vertex shader moves every drop, so the CPU does nothing for them.
use crate::render3d::{hash01, View3d};
use bevy::asset::{embedded_asset, RenderAssetUsages};
use bevy::camera::visibility::NoFrustumCulling;
use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use bevy::render::mesh::{Indices, PrimitiveTopology};
use bevy::render::render_resource::AsBindGroup;
use bevy::shader::ShaderRef;
use game_core::state::AppState;
use sim_core::{Terrain, TimeOfDay};

pub struct RainPlugin;

impl Plugin for RainPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "rain.wesl");
        app.add_plugins(MaterialPlugin::<RainMaterial>::default());
    }
}

const SHADER: &str = "embedded://game_render/rain.wesl";
const STREAKS: u32 = 5000;
const SPLASHES: u32 = 1600;

#[derive(Asset, AsBindGroup, TypePath, Clone, Debug)]
pub struct RainMaterial {
    /// Map width and depth, terrain cell size, brightness.
    #[uniform(0)]
    params: Vec4,
    /// Height per terrain corner, see `corner_image` in grass.rs.
    #[texture(1, sample_type = "float", filterable = false)]
    corners: Handle<Image>,
}

impl Material for RainMaterial {
    fn vertex_shader() -> ShaderRef {
        SHADER.into()
    }
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Blend
    }
    /// In front of smoke and water.
    fn depth_bias(&self) -> f32 {
        1.0e5
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
}

pub fn spawn_rain(
    commands: &mut Commands,
    t: &Terrain,
    time: TimeOfDay,
    corners: &Handle<Image>,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<RainMaterial>,
) {
    let light = match time {
        TimeOfDay::Day => 1.0,
        TimeOfDay::Dusk => 0.75,
        TimeOfDay::Night => 0.32,
    };
    let params = Vec4::new(t.width(), t.depth(), t.cell, light);
    commands.spawn((
        Mesh3d(meshes.add(drops())),
        MeshMaterial3d(materials.add(RainMaterial { params, corners: corners.clone() })),
        Transform::default(),
        // The shader puts it around the camera.
        (NoFrustumCulling, NotShadowCaster),
        View3d,
        DespawnOnExit(AppState::Battle),
    ));
}

/// Four corners a drop. Position: three random numbers of its own; normal: the
/// corner, and 1 for splashes.
fn drops() -> Mesh {
    let (mut pos, mut corner, mut idx) = (vec![], vec![], vec![]);
    for i in 0..STREAKS + SPLASHES {
        let own = [41, 42, 43].map(|salt| hash01(i, salt));
        let base = pos.len() as u32;
        for (x, y) in [(-1.0, 0.0), (1.0, 0.0), (1.0, 1.0), (-1.0, 1.0)] {
            pos.push(own);
            corner.push([x, y, (i >= STREAKS) as u32 as f32]);
        }
        idx.extend([0, 1, 2, 0, 2, 3].map(|k| base + k));
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, corner)
        .with_inserted_indices(Indices::U32(idx))
}
