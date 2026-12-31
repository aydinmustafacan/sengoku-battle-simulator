//! Shafts of sunlight that fall through gaps in the woods, while the sun is out.
//!
//! Each is one narrow quad along the sun's direction that turns to face the
//! camera, and all of a map's are one mesh. Marching through the shadow maps for
//! every pixel would look the same here and cost milliseconds.
use crate::nature::growths;
use crate::render3d::w3;
use crate::stage::{hash01, View3d};
use bevy::asset::{embedded_asset, RenderAssetUsages};
use bevy::camera::visibility::NoFrustumCulling;
use bevy::light::NotShadowCaster;
use bevy::mesh::MeshVertexBufferLayoutRef;
use bevy::pbr::{MaterialPipeline, MaterialPipelineKey};
use bevy::prelude::*;
use bevy::render::mesh::{Indices, PrimitiveTopology};
use bevy::render::render_resource::{AsBindGroup, RenderPipelineDescriptor, SpecializedMeshPipelineError};
use bevy::shader::ShaderRef;
use game_core::state::AppState;
use sim_core::{BattleSetup, Terrain, TerrainKind, TimeOfDay, Weather};

pub struct ShaftPlugin;

impl Plugin for ShaftPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "shafts.wesl");
        app.add_plugins(MaterialPlugin::<ShaftMaterial>::default());
    }
}

const SHADER: &str = "embedded://game_render/shafts.wesl";

#[derive(Asset, AsBindGroup, TypePath, Clone, Debug)]
pub struct ShaftMaterial {
    /// Colour and brightness.
    #[uniform(0)]
    light: Vec4,
    /// Towards the sun.
    #[uniform(1)]
    sun: Vec4,
}

impl Material for ShaftMaterial {
    fn vertex_shader() -> ShaderRef {
        SHADER.into()
    }
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Premultiplied
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
    /// They turn about their length, so either side may face the camera.
    fn specialize(
        _: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        _: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        descriptor.primitive.cull_mode = None;
        Ok(())
    }
}

/// Metres above the ground where the light comes through the crowns.
const CROWNS: f32 = 12.0;

pub fn spawn_shafts(
    commands: &mut Commands,
    setup: &BattleSetup,
    t: &Terrain,
    sun_dir: Vec3,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<ShaftMaterial>,
) {
    let light = match (setup.weather, setup.time_of_day) {
        (Weather::Clear, TimeOfDay::Day) => Vec4::new(1.0, 0.90, 0.68, 0.42),
        (Weather::Clear, TimeOfDay::Dusk) => Vec4::new(1.0, 0.56, 0.27, 0.55),
        _ => return,
    };
    let to_sun = -sun_dir.normalize();
    let Some(mesh) = shaft_mesh(t, to_sun) else { return };
    let material = materials.add(ShaftMaterial { light, sun: to_sun.extend(0.0) });
    // The mesh's bounds know only where the shafts meet the ground.
    let scene = (NoFrustumCulling, NotShadowCaster, View3d, DespawnOnExit(AppState::Battle));
    commands.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(material), scene));
}

/// Gaps in the woods, with trees around them: cells of the terrain.
fn gaps(t: &Terrain) -> Vec<(usize, usize)> {
    let mut trees = vec![false; t.cols * t.rows];
    for g in growths(t).iter().filter(|g| g.plant.is_tree()) {
        let (x, y) = ((g.at.x / t.cell) as usize, (g.at.y / t.cell) as usize);
        trees[y.min(t.rows - 1) * t.cols + x.min(t.cols - 1)] = true;
    }
    let around = |cx: usize, cy: usize, reach: usize| {
        let rows = cy.saturating_sub(reach)..(cy + reach + 1).min(t.rows);
        rows.map(|y| trees[y * t.cols + cx.saturating_sub(reach)..y * t.cols + (cx + reach + 1).min(t.cols)].iter().filter(|x| **x).count())
            .sum::<usize>()
    };
    (0..t.rows)
        .flat_map(|y| (0..t.cols).map(move |x| (x, y)))
        .filter(|&(x, y)| t.kind_cell(x, y) == TerrainKind::Forest && around(x, y, 1) <= 1 && around(x, y, 4) >= 12)
        .collect()
}

/// UV0: across and along; UV1: half the width and the length in metres;
/// colour: brightness and a number of its own.
fn shaft_mesh(t: &Terrain, to_sun: Vec3) -> Option<Mesh> {
    let (mut pos, mut uv, mut size, mut col, mut idx) = (vec![], vec![], vec![], vec![], vec![]);
    // With a low sun they would reach far out of the woods.
    let length = (CROWNS / to_sun.y).min(32.0);
    for (cx, cy) in gaps(t) {
        let id = (cy * t.cols + cx) as u32;
        let r = |salt| hash01(id, salt);
        if r(301) > 0.75 {
            continue;
        }
        let at = t.clamp_inside(t.cell_center(cx, cy) + (Vec2::new(r(302), r(303)) - 0.5) * t.cell);
        let base = pos.len() as u32;
        for (s, along) in [(-1.0, 0.0), (1.0, 0.0), (1.0, 1.0), (-1.0, 1.0)] {
            pos.push(w3(t, at, 0.05).to_array());
            uv.push([s, along]);
            size.push([0.5 + 1.3 * r(304) * r(304), length * (0.8 + 0.3 * r(305))]);
            col.push([0.45 + 0.55 * r(306), r(307), 0.0, 1.0]);
        }
        idx.extend([0, 1, 2, 0, 2, 3].map(|k| base + k));
    }
    let n = pos.len();
    (n > 0).then(|| {
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; n])
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_1, size)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, col)
            .with_inserted_indices(Indices::U32(idx))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn light_falls_into_the_woods_only() {
        let mut map = sim_core::MapDef::test_field();
        let t = map.build();
        let found = gaps(&t);
        assert!(found.len() > 5, "{} gaps", found.len());
        assert!(found.iter().all(|&(x, y)| t.kind_cell(x, y) == TerrainKind::Forest));
        assert!(shaft_mesh(&t, Vec3::new(0.65, 0.5, 0.45).normalize()).is_some());
        map.forests.clear();
        assert!(shaft_mesh(&map.build(), Vec3::Y).is_none());
    }
}
