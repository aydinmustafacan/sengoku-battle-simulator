//! Rivers: the water's surface and its material.
use crate::render3d::View3d;
use crate::sky::Sky;
use bevy::asset::{embedded_asset, RenderAssetUsages};
use bevy::light::NotShadowCaster;
use bevy::mesh::MeshVertexBufferLayoutRef;
use bevy::pbr::{ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline};
use bevy::prelude::*;
use bevy::render::mesh::{Indices, PrimitiveTopology};
use bevy::render::render_resource::{AsBindGroup, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError};
use bevy::shader::ShaderRef;
use game_core::state::AppState;
use sim_core::{MapDef, Terrain, TerrainKind};
use std::collections::HashMap;

pub type WaterMaterial = ExtendedMaterial<StandardMaterial, WaterExt>;

pub struct WaterPlugin;

impl Plugin for WaterPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "water.wesl");
        app.add_plugins(MaterialPlugin::<WaterMaterial>::default());
    }
}

#[derive(Asset, AsBindGroup, TypePath, Clone, Debug)]
pub struct WaterExt {
    #[texture(100)]
    #[sampler(101)]
    noise: Handle<Image>,
    #[uniform(102)]
    params: WaterParams,
}

#[derive(ShaderType, Clone, Debug)]
struct WaterParams {
    /// x: how hard it rains, 0..1.
    params: Vec4,
    /// What it mirrors: the sky at the horizon and overhead, and woods.
    skies: [Vec4; 2],
    woods: Vec4,
}

impl MaterialExtension for WaterExt {
    fn fragment_shader() -> ShaderRef {
        "embedded://game_render/water.wesl".into()
    }

    /// The base material's `depth_bias` is there to draw water before mist and
    /// smoke. Bevy also pushes the surface back by it, a hundredth of the way to
    /// the camera, and from afar rivers would lie under their beds.
    fn specialize(
        _: &MaterialExtensionPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        _: MaterialExtensionKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        if let Some(depth) = &mut descriptor.depth_stencil {
            depth.bias.constant = 0;
        }
        Ok(())
    }
}

pub fn spawn_water(
    commands: &mut Commands,
    map: &MapDef,
    t: &Terrain,
    sky: &Sky,
    rain: f32,
    noise: &Handle<Image>,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<WaterMaterial>,
) {
    let Some(mesh) = water_mesh(map, t) else { return };
    let skies = sky.reflected();
    // Trees on a bank are as dark against their sky as these.
    let woods = skies[0] * Vec4::new(0.16, 0.21, 0.15, 1.0);
    let params = WaterParams { params: Vec4::X * rain, skies, woods };
    let material = materials.add(WaterMaterial {
        base: StandardMaterial { reflectance: 0.5, alpha_mode: AlphaMode::Blend, depth_bias: -2.0e5, ..default() },
        extension: WaterExt { noise: noise.clone(), params },
    });
    let scene = (NotShadowCaster, View3d, DespawnOnExit(AppState::Battle));
    commands.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(material), scene));
}

/// Which way the nearest river runs at a point: along its line on the map.
fn current(map: &MapDef, p: Vec2) -> Vec2 {
    let segments = map.rivers.iter().flat_map(|r| r.points.windows(2));
    let nearest = segments.map(|w| {
        let (a, b) = (Vec2::from(w[0]), Vec2::from(w[1]));
        let along = ((p - a).dot(b - a) / (b - a).length_squared()).clamp(0.0, 1.0);
        (p.distance(a.lerp(b, along)), (b - a).normalize_or_zero())
    });
    nearest.min_by(|a, b| a.0.total_cmp(&b.0)).map_or(Vec2::X, |(_, d)| d)
}

/// One connected sheet along each river. It runs on under the banks, so the
/// shoreline is where the ground rises through it, not the edge of a grid cell.
/// First UV: depth in metres; second: direction of the current.
fn water_mesh(map: &MapDef, t: &Terrain) -> Option<Mesh> {
    /// Cells the sheet extends past the water.
    const REACH: usize = 3;
    /// The stored level lies almost at the top of the banks. This far below it,
    /// the visible shore is close to the edge the simulation uses.
    const DROP: f32 = 0.5;
    let wet = |cx: usize, cy: usize| matches!(t.ground_kind(cx, cy), TerrainKind::ShallowWater | TerrainKind::DeepWater);
    // Mean level of the water cells around a corner, and the share that is deep.
    let sheet = |x: usize, y: usize| {
        let (mut sum, mut deep, mut n) = (0.0, 0.0, 0);
        for cy in y.saturating_sub(REACH + 1)..(y + REACH + 1).min(t.rows) {
            for cx in x.saturating_sub(REACH + 1)..(x + REACH + 1).min(t.cols) {
                if wet(cx, cy) {
                    sum += t.water[cy * t.cols + cx];
                    deep += if t.ground_kind(cx, cy) == TerrainKind::DeepWater { 1.0 } else { 0.0 };
                    n += 1;
                }
            }
        }
        // Every corner of a `near` cell has water in range, so n > 0.
        let n = n.max(1) as f32;
        (sum / n - DROP, deep / n)
    };
    // Fords must stand out: they are pale and show the river bed. Alpha tells
    // the shader how deep the river is meant to be.
    let ford = Vec4::new(0.070, 0.112, 0.092, 0.0);
    let deep_color = Vec4::new(0.020, 0.046, 0.038, 1.0);
    let mut index = HashMap::new();
    let mut pos = Vec::new();
    let (mut col, mut depth, mut flow) = (Vec::new(), Vec::new(), Vec::new());
    let mut idx = Vec::new();
    for cy in 0..t.rows {
        for cx in 0..t.cols {
            let near = (cy.saturating_sub(REACH)..(cy + REACH + 1).min(t.rows))
                .any(|y| (cx.saturating_sub(REACH)..(cx + REACH + 1).min(t.cols)).any(|x| wet(x, y)));
            if !near {
                continue;
            }
            let [a, b, c, d] = [(cx, cy), (cx + 1, cy), (cx + 1, cy + 1), (cx, cy + 1)].map(|(x, y)| {
                *index.entry((x, y)).or_insert_with(|| {
                    let (h, deep) = sheet(x, y);
                    pos.push([x as f32 * t.cell, h, -(y as f32) * t.cell]);
                    depth.push([h - t.vertex_h(x, y), 0.0]);
                    flow.push(current(map, Vec2::new(x as f32, y as f32) * t.cell).to_array());
                    col.push(ford.lerp(deep_color, deep).to_array());
                    pos.len() as u32 - 1
                })
            });
            idx.extend_from_slice(&[a, b, c, a, c, d]);
        }
    }
    if pos.is_empty() {
        return None;
    }
    let n = pos.len();
    Some(
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; n])
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, depth)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_1, flow)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, col)
            .with_inserted_indices(Indices::U32(idx)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn water_flows_along_the_river() {
        let mut map = MapDef::test_field();
        assert!(water_mesh(&map, &map.build()).is_none());
        let points = vec![(0.0, 400.0), (400.0, 400.0), (400.0, 800.0)];
        map.rivers = vec![sim_core::mapgen::River { points, width: 24.0, deep: true, fords: vec![] }];
        assert_eq!(current(&map, Vec2::new(200.0, 410.0)), Vec2::X);
        assert_eq!(current(&map, Vec2::new(390.0, 700.0)), Vec2::Y);
        let mesh = water_mesh(&map, &map.build()).unwrap();
        let Some(bevy::mesh::VertexAttributeValues::Float32x2(depth)) = mesh.attribute(Mesh::ATTRIBUTE_UV_0) else { panic!() };
        // Under water in the middle, under the ground beyond the banks.
        assert!(depth.iter().any(|d| d[0] > 0.3) && depth.iter().any(|d| d[0] < 0.0));
    }
}
