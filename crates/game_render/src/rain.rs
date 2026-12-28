//! What falls: rain with its splashes, snow, petals and leaves, in one draw.
//! The vertex shader moves every drop, so the CPU does nothing for them.
use crate::stage::{hash01, View3d};
use bevy::asset::{embedded_asset, RenderAssetUsages};
use bevy::camera::visibility::NoFrustumCulling;
use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use bevy::render::mesh::{Indices, PrimitiveTopology};
use bevy::render::render_resource::AsBindGroup;
use bevy::shader::ShaderRef;
use sim_core::{Season, TimeOfDay, Weather};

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
    /// Colour, and how it falls: see `Falling`.
    #[uniform(2)]
    look: Vec4,
}

/// The numbers are known to rain.wesl.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Falling {
    Rain = 0,
    Snow = 1,
    /// Cherry petals in spring, leaves in autumn.
    Petals = 2,
    Leaves = 3,
}

impl Falling {
    fn of(season: Season, weather: Weather) -> Option<Falling> {
        match (season, weather) {
            (Season::Winter, Weather::Rain) => Some(Falling::Snow),
            (_, Weather::Rain) => Some(Falling::Rain),
            (Season::Spring, _) => Some(Falling::Petals),
            (Season::Autumn, _) => Some(Falling::Leaves),
            _ => None,
        }
    }

    /// How many hang in the air, and how many splashes they make.
    fn count(self) -> (u32, u32) {
        match self {
            Falling::Rain => (STREAKS, SPLASHES),
            Falling::Snow => (9000, 0),
            Falling::Petals => (420, 0),
            Falling::Leaves => (300, 0),
        }
    }

    fn color(self) -> Vec3 {
        match self {
            Falling::Rain => Vec3::new(0.62, 0.67, 0.74),
            Falling::Snow => Vec3::new(0.86, 0.89, 0.94),
            Falling::Petals => Vec3::new(0.80, 0.56, 0.60),
            Falling::Leaves => Vec3::new(0.62, 0.17, 0.05),
        }
    }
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

/// `size` of the map in metres and that of its cells; `corners` is how high
/// the ground lies at theirs.
pub fn spawn_falling(
    commands: &mut Commands,
    size: Vec2,
    cell: f32,
    season: Season,
    weather: Weather,
    time: TimeOfDay,
    corners: &Handle<Image>,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<RainMaterial>,
) {
    let Some(what) = Falling::of(season, weather) else { return };
    let light = match time {
        TimeOfDay::Day => 1.0,
        TimeOfDay::Dusk => 0.75,
        TimeOfDay::Night => 0.32,
    };
    let params = Vec4::new(size.x, size.y, cell, light);
    commands.spawn((
        Mesh3d(meshes.add(drops(what.count()))),
        MeshMaterial3d(materials.add(RainMaterial { params, corners: corners.clone(), look: what.color().extend(what as u32 as f32) })),
        Transform::default(),
        // The shader puts it around the camera.
        (NoFrustumCulling, NotShadowCaster),
        View3d,
    ));
}

/// Four corners a drop. Position: three random numbers of its own; normal: the
/// corner, and 1 for splashes.
fn drops((falling, splashes): (u32, u32)) -> Mesh {
    let (mut pos, mut corner, mut idx) = (vec![], vec![], vec![]);
    for i in 0..falling + splashes {
        let own = [41, 42, 43].map(|salt| hash01(i, salt));
        let base = pos.len() as u32;
        for (x, y) in [(-1.0, 0.0), (1.0, 0.0), (1.0, 1.0), (-1.0, 1.0)] {
            pos.push(own);
            corner.push([x, y, (i >= falling) as u32 as f32]);
        }
        idx.extend([0, 1, 2, 0, 2, 3].map(|k| base + k));
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, corner)
        .with_inserted_indices(Indices::U32(idx))
}
