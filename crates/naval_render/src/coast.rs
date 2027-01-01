//! Islands, coasts and what stands on them, and the bottom where it is shallow.
use crate::mirror;
use crate::sea::{Relief, Wash, FINE};
use crate::world;
use bevy::asset::{embedded_asset, RenderAssetUsages};
use bevy::light::NotShadowCaster;
use bevy::mesh::MeshVertexBufferLayoutRef;
use bevy::pbr::{ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline};
use bevy::prelude::*;
use bevy::render::mesh::{Indices, PrimitiveTopology};
use bevy::render::render_resource::{AsBindGroup, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError};
use bevy::shader::ShaderRef;
use game_render::ground::{matte_light, GroundTextures};
use game_render::mist::Valley;
use game_render::nature::{Growth, NatureMaterial, NatureModels, Plant};
use game_render::palette::Palette;
use game_render::stage::{hash01, View3d};
use naval_core::noise::ValueNoise;
use naval_core::{NavalBattle, Weather};

pub type CoastMaterial = ExtendedMaterial<StandardMaterial, CoastExt>;

pub struct CoastPlugin;

impl Plugin for CoastPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "coast.wesl");
        app.add_plugins(MaterialPlugin::<CoastMaterial>::default());
    }
}

#[derive(Asset, AsBindGroup, TypePath, Clone, Debug)]
pub struct CoastExt {
    #[uniform(100)]
    params: CoastParams,
    /// The scanned materials of the ground on land, one per layer.
    #[texture(101, dimension = "2d_array")]
    #[sampler(102)]
    colors: Handle<Image>,
    #[texture(103)]
    #[sampler(104)]
    noise: Handle<Image>,
    /// When waves get to a place, see surf.rs.
    #[texture(105)]
    #[sampler(106)]
    surf_map: Handle<Image>,
}

#[derive(ShaderType, Clone, Debug)]
struct CoastParams {
    /// From the map's `Palette`; in w: how much snow lies, and how wet it is.
    grass: Vec4,
    rock: Vec4,
    /// Woods, as seen from afar; in w: 1 for how the water mirrors the land.
    canopy: Vec4,
    /// The sky at the horizon.
    haze: Vec4,
    /// See `Wash`.
    chart: Vec4,
    surf: Vec4,
    /// For the mirror image: the light in the sun, in the shade, and where it
    /// comes from; in the last w, how thick the air is.
    light: [Vec4; 3],
}

impl MaterialExtension for CoastExt {
    fn fragment_shader() -> ShaderRef {
        "embedded://naval_render/coast.wesl".into()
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

/// Below this the bottom can't be seen, and isn't there.
const UNSEEN: f32 = -5.0;

pub fn spawn_coast(
    commands: &mut Commands,
    b: &NavalBattle,
    relief: &Relief,
    (horizon, light): (Vec4, [Vec4; 3]),
    wetness: f32,
    wash: &Wash,
    textures: &GroundTextures,
    noise: &Handle<Image>,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<CoastMaterial>,
) {
    let palette = Palette::new(b.map().seed, b.map().season);
    // As the sky's `fog`, near enough: what the water mirrors has none of its own.
    let mut light = light;
    light[2].w = match b.setup.weather {
        Weather::Fog => 0.004,
        Weather::Rain => 0.0017,
        Weather::Clear => 0.0004,
    };
    let whole = CoastMaterial {
        base: StandardMaterial { perceptual_roughness: 0.95, reflectance: 0.15, ..default() },
        extension: CoastExt {
            params: CoastParams {
                grass: palette.grass.extend(palette.snow),
                rock: palette.rock.extend(wetness),
                canopy: palette.canopy.extend(0.0),
                haze: horizon,
                chart: wash.chart,
                surf: wash.surf,
                light,
            },
            colors: textures.colors.clone(),
            noise: noise.clone(),
            surf_map: wash.map.clone(),
        },
    };
    let mut image = whole.clone();
    image.extension.params.canopy.w = 1.0;
    if let Some(mesh) = mirrored_mesh(b, relief) {
        commands.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(materials.add(image)), mirror::only_mirrored(), NotShadowCaster, View3d));
    }
    let material = materials.add(whole);
    if let Some(mesh) = land_mesh(relief) {
        commands.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(material.clone()), View3d));
    }
    let far = far_islands(b.sea.size, b.map().seed);
    commands.spawn((Mesh3d(meshes.add(far)), MeshMaterial3d(material), NotShadowCaster, View3d));
}

/// Whatever lies above water or shows through it, with small faces where the
/// sea ends. None in the open sea.
fn land_mesh(r: &Relief) -> Option<Mesh> {
    let wide = r.cols * FINE + 1;
    let mut number = vec![u32::MAX; wide * (r.rows * FINE + 1)];
    let (mut pos, mut nor, mut idx) = (vec![], vec![], vec![]);
    for j in 0..r.rows {
        for i in 0..r.cols {
            let corners = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)];
            if corners.iter().all(|&(i, j)| r.at(i, j) < UNSEEN) {
                continue;
            }
            let step = if r.at_edge(i, j) { 1 } else { FINE };
            for k in 0..(FINE / step).pow(2) {
                let (x, y) = (i * FINE + k % (FINE / step) * step, j * FINE + k / (FINE / step) * step);
                let [a, b, c, d] = [(x, y), (x + step, y), (x + step, y + step), (x, y + step)].map(|(x, y)| {
                    let n = &mut number[y * wide + x];
                    if *n == u32::MAX {
                        *n = pos.len() as u32;
                        let fine = r.cell / FINE as f32;
                        pos.push(world(r.corner + Vec2::new(x as f32, y as f32) * fine, r.fine_at(x, y)).to_array());
                        // As far to both sides for all, or cells would show.
                        let east = r.fine_at(x + FINE, y) - r.fine_at(x.saturating_sub(FINE), y);
                        let north = r.fine_at(x, y + FINE) - r.fine_at(x, y.saturating_sub(FINE));
                        nor.push(Vec3::new(-east, 2.0 * r.cell, north).normalize().to_array());
                    }
                    *n
                });
                idx.extend([a, b, c, a, c, d]);
            }
        }
    }
    (!pos.is_empty()).then(|| mesh(pos, nor, idx))
}

/// The share of a place that trees take, 0 to 1. Woods are thick inland and thin
/// towards the beach. `wild` is noise.
fn woods(h: f32, wild: f32) -> f32 {
    ((h - 2.5) / 9.0).clamp(0.0, 1.0) * (0.55 + 0.9 * wild).clamp(0.0, 0.85)
}

/// The land as the water mirrors it: waves leave so little of it that the tops of
/// woods will do for their trees. There are thousands of those.
fn mirrored_mesh(b: &NavalBattle, r: &Relief) -> Option<Mesh> {
    /// Metres from the ground to the top of most trees.
    const TREES: f32 = 9.0;
    let noise = growth_noise(b);
    let mut number = vec![u32::MAX; r.heights.len()];
    let (mut pos, mut nor, mut uv, mut idx) = (vec![], vec![], vec![], vec![]);
    for j in 0..r.rows {
        for i in 0..r.cols {
            let corners = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)];
            if corners.iter().all(|&(i, j)| r.at(i, j) < 0.0) {
                continue;
            }
            let [a, b, c, d] = corners.map(|(i, j)| {
                let n = &mut number[j * (r.cols + 1) + i];
                if *n == u32::MAX {
                    *n = pos.len() as u32;
                    let (p, h) = (r.place(i, j), r.at(i, j));
                    let x = r.at(i + 1, j) - r.at(i.saturating_sub(1), j);
                    let y = r.at(i, j + 1) - r.at(i, j.saturating_sub(1));
                    let steep = Vec2::new(x, y).length() / (2.0 * r.cell);
                    let thick = if steep < 1.1 { (woods(h, noise.fbm(p / 70.0, 3)) * 5.0).min(1.0) } else { 0.0 };
                    let top = thick * TREES * (0.8 + 0.35 * hash01(*n, 350));
                    pos.push(world(p, h + top).to_array());
                    nor.push(Vec3::new(-x, 2.0 * r.cell, y).normalize().to_array());
                    // How much of it is woods, for the shader.
                    uv.push([thick, 0.0]);
                }
                *n
            });
            idx.extend([a, b, c, a, c, d]);
        }
    }
    (!pos.is_empty()).then(|| mesh(pos, nor, idx).with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv))
}

fn growth_noise(b: &NavalBattle) -> ValueNoise {
    ValueNoise::new(b.map().seed ^ 0x77)
}

fn mesh(pos: Vec<[f32; 3]>, nor: Vec<[f32; 3]>, idx: Vec<u32>) -> Mesh {
    let n = pos.len();
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nor)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0, 0.0]; n])
        .with_inserted_indices(Indices::U32(idx))
}

/// Mountains around the horizon, as the Inland Sea has them on every side.
fn far_islands(size: Vec2, seed: u64) -> Mesh {
    const AROUND: usize = 420;
    const DEEP: usize = 24;
    let noise = ValueNoise::new(seed ^ 0x51);
    let (mut pos, mut idx) = (vec![], vec![]);
    for i in 0..=AROUND {
        let turn = (i % AROUND) as f32 / AROUND as f32 * std::f32::consts::TAU;
        let way = Vec2::from_angle(turn);
        for k in 0..DEEP {
            let out = 2500.0 + k as f32 * 120.0;
            let p = size * 0.5 + way * out;
            let crease = noise.fbm(p / 620.0, 6) * 1.7;
            let ridge = 1.0 - (crease * crease + 0.02).sqrt().min(1.0);
            let bulk = noise.fbm(way * 1.7 + 9.0, 2) * 1.5 + 0.18;
            let rise = (std::f32::consts::PI * k as f32 / (DEEP - 1) as f32).sin();
            let h = (bulk.clamp(-0.2, 0.9) * rise * (210.0 + 330.0 * ridge)) - 14.0;
            pos.push(world(p, h).to_array());
        }
    }
    for i in 0..AROUND as u32 {
        for k in 0..DEEP as u32 - 1 {
            let (a, d) = (i * DEEP as u32 + k, (i + 1) * DEEP as u32 + k);
            idx.extend([a, a + 1, d + 1, a, d + 1, d]);
        }
    }
    let n = pos.len();
    let mut m = mesh(pos, vec![[0.0, 1.0, 0.0]; n], idx);
    m.compute_smooth_normals();
    m
}

/// What stands on the land; each with its height.
fn growths(b: &NavalBattle, r: &Relief) -> Vec<(Growth, f32)> {
    let noise = growth_noise(b);
    let (mut out, mut houses) = (vec![], 0);
    for j in 1..r.rows {
        for i in 1..r.cols {
            let id = (j * r.cols + i) as u32;
            if r.at(i, j) < -1.5 {
                continue;
            }
            for k in 0..3u32 {
                let roll = |salt| hash01(id * 3 + k, salt);
                let p = r.place(i, j) + Vec2::new(roll(1) - 0.5, roll(2) - 0.5) * r.cell;
                let h = r.height(p);
                let steep = Vec2::new(
                    r.height(p + Vec2::X * 4.0) - r.height(p - Vec2::X * 4.0),
                    r.height(p + Vec2::Y * 4.0) - r.height(p - Vec2::Y * 4.0),
                )
                .length()
                    / 8.0;
                let wild = noise.fbm(p / 70.0, 3);
                let thick = woods(h, wild);
                let plant = match () {
                    _ if (-1.0..2.4).contains(&h) && steep > 0.22 && roll(3) < 0.10 => Plant::Crag,
                    _ if (-0.8..2.2).contains(&h) && roll(3) < 0.05 => Plant::Rock,
                    _ if h > 2.6 && steep < 0.10 && h < 14.0 && houses < 9 && roll(4) < 0.012 && wild < 0.05 => {
                        houses += 1;
                        Plant::Farmhouse
                    }
                    _ if h > 2.2 && steep < 1.1 && roll(5) < thick => match roll(6) {
                        // Pines stand where the wind is.
                        v if v < 0.62 - 0.012 * h => Plant::Pine,
                        v if v < 0.80 => Plant::Broadleaf,
                        _ => Plant::Cedar,
                    },
                    _ if h > 1.8 && steep < 1.0 && roll(7) < 0.10 => Plant::Bush,
                    _ => continue,
                };
                let scale = match plant {
                    Plant::Farmhouse => 1.0,
                    Plant::Crag => 0.7 + 0.8 * roll(8),
                    Plant::Rock => 1.0 + 1.6 * roll(8),
                    _ => 0.85 + 0.5 * roll(8),
                };
                out.push((Growth::new(plant, p, id * 3 + k, scale), h));
            }
        }
    }
    out
}

/// Plants everything once the models have loaded.
pub fn plant(
    models: Res<NatureModels>,
    assets: Res<AssetServer>,
    session: Res<naval_session::NavalSession>,
    mut scene: ResMut<crate::scene::Scene>,
    mut materials: ResMut<Assets<NatureMaterial>>,
    mut commands: Commands,
) {
    if !scene.spawned || scene.planted || !models.ready(&assets) {
        return;
    }
    scene.planted = true;
    let Some(relief) = &scene.relief else { return };
    let b = &session.battle;
    let season = b.map().season;
    let snow = Palette::new(b.map().seed, season).snow;
    let material = materials.add(models.material(snow, Valley::clear()));
    for (g, h) in growths(b, relief) {
        let sunk = if g.plant == Plant::Farmhouse { 0.0 } else { 0.25 };
        if let Some(plant) = models.grow(&g, world(g.at, h - sunk), season, &material) {
            commands.spawn(plant);
        }
    }
}
