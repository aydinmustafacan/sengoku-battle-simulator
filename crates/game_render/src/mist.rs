//! Mist in the low places: thin sheets that follow the valley floor, one above
//! the other. Where the ground rises through a sheet it thins out, so no edge
//! shows, and there is nothing at all where the land is high and dry.
use crate::render3d::plain_level;
use crate::sky::Sky;
use crate::stage::View3d;
use bevy::asset::{embedded_asset, RenderAssetUsages};
use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use bevy::render::mesh::{Indices, PrimitiveTopology};
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::shader::ShaderRef;
use game_core::state::AppState;
use sim_core::mapgen::ValueNoise;
use sim_core::{BattleSetup, Terrain, TerrainKind, TimeOfDay, Weather};

pub struct MistPlugin;

impl Plugin for MistPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "mist.wesl");
        app.add_plugins(MaterialPlugin::<MistMaterial>::default());
    }
}

#[derive(Asset, AsBindGroup, TypePath, Clone, Debug)]
pub struct MistMaterial {
    /// Final colour, and how thick it is.
    #[uniform(0)]
    color: Vec4,
    #[texture(1)]
    #[sampler(2)]
    noise: Handle<Image>,
    /// What it gains when you look towards the sun.
    #[uniform(3)]
    glow: Vec4,
}

impl Material for MistMaterial {
    fn fragment_shader() -> ShaderRef {
        "embedded://game_render/mist.wesl".into()
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Premultiplied
    }
    /// Over the water, which lies in the same places, but behind smoke.
    fn depth_bias(&self) -> f32 {
        -1.0e5
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
}

/// How thick it is, 0 for none.
fn thickness(setup: &BattleSetup) -> f32 {
    match (setup.weather, setup.time_of_day) {
        (Weather::Fog, _) => 1.3,
        (Weather::Rain, _) => 0.45,
        (_, TimeOfDay::Day) => 0.34,
        (_, TimeOfDay::Dusk) => 0.85,
        (_, TimeOfDay::Night) => 0.90,
    }
}

/// What mist gains towards the sun, as a linear colour.
fn glow(setup: &BattleSetup) -> Vec4 {
    let c = match (setup.weather, setup.time_of_day) {
        (Weather::Clear, TimeOfDay::Day) => Vec3::new(0.22, 0.19, 0.13),
        (Weather::Clear, TimeOfDay::Dusk) => Vec3::new(0.62, 0.30, 0.11),
        (Weather::Clear, TimeOfDay::Night) => Vec3::new(0.020, 0.025, 0.035),
        _ => Vec3::ZERO,
    };
    c.extend(0.0)
}

/// Mist between the hills around the field, for `valley.wesl`.
#[derive(ShaderType, Clone, Debug)]
pub struct Valley {
    /// Final colour, and how much of it there is in a metre of air.
    mist: Vec4,
    glow: Vec4,
    /// Map width and depth, height of the plain, metres in which it thins to a third.
    lie: Vec4,
}

impl Valley {
    /// No mist at all.
    pub fn clear() -> Valley {
        Valley { mist: Vec4::ZERO, glow: Vec4::ZERO, lie: Vec4::ONE }
    }

    pub fn of(setup: &BattleSetup, t: &Terrain, sky: &Sky) -> Valley {
        let density = match (setup.weather, setup.time_of_day) {
            // The distance fog hides the hills already.
            (Weather::Fog, _) => 0.0004,
            (Weather::Rain, _) => 0.0009,
            (_, TimeOfDay::Day) => 0.0009,
            (_, TimeOfDay::Dusk) => 0.0014,
            (_, TimeOfDay::Night) => 0.0010,
        };
        Valley { mist: sky.mist().extend(density), glow: glow(setup), lie: Vec4::new(t.width(), t.depth(), plain_level(t), 34.0) }
    }
}

/// Metres of the sheets above the smoothed ground.
const SHEETS: [f32; 4] = [0.8, 2.2, 4.4, 7.4];
/// Terrain cells to a cell of the sheets.
const STEP: usize = 2;

pub fn spawn_mist(
    commands: &mut Commands,
    setup: &BattleSetup,
    t: &Terrain,
    sky: &Sky,
    noise: &Handle<Image>,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<MistMaterial>,
) {
    let color = sky.mist().extend(thickness(setup));
    let material = materials.add(MistMaterial { color, noise: noise.clone(), glow: glow(setup) });
    // By day only the deepest hollows keep some.
    let share = if color.w < 0.4 { 0.55 } else { 1.0 };
    if let Some(mesh) = mist_mesh(t, share) {
        let scene = (NotShadowCaster, View3d, DespawnOnExit(AppState::Battle));
        commands.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(material), scene));
    }
}

/// Means over a square of `reach` corners each way.
pub(crate) fn blurred(grid: &[f32], cols: usize, reach: usize) -> Vec<f32> {
    let rows = grid.len() / cols;
    let line = |get: &dyn Fn(usize) -> f32, n: usize| -> Vec<f32> {
        let mut sums = vec![0.0f64; n + 1];
        (0..n).for_each(|i| sums[i + 1] = sums[i] + get(i) as f64);
        (0..n)
            .map(|i| {
                let (a, b) = (i.saturating_sub(reach), (i + reach + 1).min(n));
                ((sums[b] - sums[a]) / (b - a) as f64) as f32
            })
            .collect()
    };
    let across: Vec<f32> = (0..rows).flat_map(|y| line(&|x| grid[y * cols + x], cols)).collect();
    let mut out = vec![0.0; grid.len()];
    for x in 0..cols {
        for (y, v) in line(&|y| across[y * cols + x], rows).into_iter().enumerate() {
            out[y * cols + x] = v;
        }
    }
    out
}

/// Per corner, how much mist gathers there, 0..1.
fn gathering(t: &Terrain) -> Vec<f32> {
    let cols = t.cols + 1;
    let wide = blurred(&t.heights, cols, (90.0 / t.cell) as usize);
    // Valleys that a whole army fits into.
    let valley = blurred(&t.heights, cols, (230.0 / t.cell) as usize);
    let water: Vec<f32> = (0..t.heights.len())
        .map(|i| {
            let kind = t.ground_kind((i % cols).min(t.cols - 1), (i / cols).min(t.rows - 1));
            match kind {
                TerrainKind::DeepWater | TerrainKind::ShallowWater => 1.0,
                TerrainKind::Paddy => 0.45,
                _ => 0.0,
            }
        })
        .collect();
    let damp = blurred(&water, cols, (28.0 / t.cell) as usize);
    (0..t.heights.len())
        .map(|i| {
            let low = ((wide[i] - t.heights[i] - 0.8) / 4.5).max(((valley[i] - t.heights[i] - 5.0) / 14.0).min(0.8));
            // None at the map's edge, where the sheets end.
            let (x, y) = (i % cols, i / cols);
            let edge = x.min(y).min(cols - 1 - x).min(t.rows - y) as f32 * t.cell / 40.0;
            ((low + damp[i] * 1.6).clamp(0.0, 1.0)) * edge.min(1.0)
        })
        .collect()
}

/// Colour alpha: how thick; UV0.x: which sheet.
fn mist_mesh(t: &Terrain, share: f32) -> Option<Mesh> {
    let cols = t.cols + 1;
    let floor = blurred(&t.heights, cols, 4);
    let much = gathering(t);
    let noise = ValueNoise::new(1573);
    let (mut pos, mut uv, mut col, mut idx) = (vec![], vec![], vec![], vec![]);
    for (k, lift) in SHEETS.into_iter().enumerate() {
        // None of them is flat.
        let billow =
            |x: usize, y: usize| lift * (1.0 + 0.30 * noise.noise(Vec2::new(x as f32, y as f32) * t.cell / 37.0 + 11.0 * k as f32));
        let thick = |x: usize, y: usize| {
            let i = y * cols + x;
            let above = floor[i] + billow(x, y) - t.heights[i];
            // Higher sheets only over the lowest ground.
            let there = ((much[i] - (1.0 - share)) / share - 0.17 * k as f32).clamp(0.0, 1.0);
            there * (above / (0.9 + 0.35 * lift)).clamp(0.0, 1.0)
        };
        for y in (0..t.rows + 1 - STEP).step_by(STEP) {
            for x in (0..t.cols + 1 - STEP).step_by(STEP) {
                let corners = [(x, y), (x + STEP, y), (x + STEP, y + STEP), (x, y + STEP)];
                if corners.iter().all(|&(x, y)| thick(x, y) < 0.01) {
                    continue;
                }
                let base = pos.len() as u32;
                for (x, y) in corners {
                    pos.push([x as f32 * t.cell, floor[y * cols + x] + billow(x, y), -(y as f32) * t.cell]);
                    uv.push([k as f32, 0.0]);
                    col.push([1.0, 1.0, 1.0, thick(x, y)]);
                }
                idx.extend([0, 1, 2, 0, 2, 3].map(|k| base + k));
            }
        }
    }
    let n = pos.len();
    (n > 0).then(|| {
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; n])
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, col)
            .with_inserted_indices(Indices::U32(idx))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mist_lies_low() {
        let mut map = sim_core::MapDef::test_field();
        map.rivers = vec![sim_core::mapgen::River { points: vec![(0.0, 200.0), (800.0, 200.0)], width: 24.0, deep: true, fords: vec![] }];
        let t = map.build();
        let much = gathering(&t);
        let at = |x: f32, y: f32| much[(y / t.cell) as usize * (t.cols + 1) + (x / t.cell) as usize];
        assert!(at(400.0, 200.0) > 0.7, "over the river");
        assert_eq!(at(250.0, 420.0), 0.0, "on the hill");
        assert_eq!(at(0.0, 200.0), 0.0, "at the edge");
        assert!(mist_mesh(&t, 1.0).is_some());
    }

    #[test]
    fn means_of_an_even_grid_are_even() {
        assert!(blurred(&[2.5; 35], 7, 2).iter().all(|v| (v - 2.5).abs() < 1e-5));
    }
}
