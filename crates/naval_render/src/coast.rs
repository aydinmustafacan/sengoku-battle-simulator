//! Islands, coasts and what stands on them, and the bottom where it is shallow.
use crate::sea::Relief;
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
use naval_core::NavalBattle;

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
}

#[derive(ShaderType, Clone, Debug)]
struct CoastParams {
    /// From the map's `Palette`; in w: how much snow lies, and how wet it is.
    grass: Vec4,
    rock: Vec4,
    /// Woods, as seen from afar.
    canopy: Vec4,
    /// The sky at the horizon.
    haze: Vec4,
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
    horizon: Vec4,
    wetness: f32,
    textures: &GroundTextures,
    noise: &Handle<Image>,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<CoastMaterial>,
) {
    let palette = Palette::new(b.map().seed, b.map().season);
    let material = materials.add(CoastMaterial {
        base: StandardMaterial { perceptual_roughness: 0.95, reflectance: 0.15, ..default() },
        extension: CoastExt {
            params: CoastParams {
                grass: palette.grass.extend(palette.snow),
                rock: palette.rock.extend(wetness),
                canopy: palette.canopy.extend(0.0),
                haze: horizon,
            },
            colors: textures.colors.clone(),
            noise: noise.clone(),
        },
    });
    if let Some(mesh) = land_mesh(relief) {
        commands.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(material.clone()), View3d));
    }
    let far = far_islands(b.sea.size, b.map().seed);
    commands.spawn((Mesh3d(meshes.add(far)), MeshMaterial3d(material), NotShadowCaster, View3d));
}

/// Whatever lies above water or shows through it. None in the open sea.
fn land_mesh(r: &Relief) -> Option<Mesh> {
    let mut number = vec![u32::MAX; r.heights.len()];
    let (mut pos, mut nor, mut idx) = (vec![], vec![], vec![]);
    for j in 0..r.rows {
        for i in 0..r.cols {
            let corners = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)];
            if corners.iter().all(|&(i, j)| r.at(i, j) < UNSEEN) {
                continue;
            }
            let [a, b, c, d] = corners.map(|(i, j)| {
                let n = &mut number[j * (r.cols + 1) + i];
                if *n == u32::MAX {
                    *n = pos.len() as u32;
                    pos.push(world(r.place(i, j), r.at(i, j)).to_array());
                    let x = r.at(i + 1, j) - r.at(i.saturating_sub(1), j);
                    let y = r.at(i, j + 1) - r.at(i, j.saturating_sub(1));
                    nor.push(Vec3::new(-x, 2.0 * r.cell, y).normalize().to_array());
                }
                *n
            });
            idx.extend([a, b, c, a, c, d]);
        }
    }
    (!pos.is_empty()).then(|| mesh(pos, nor, idx))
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
    let noise = ValueNoise::new(b.map().seed ^ 0x77);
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
                // Woods are thick inland and thin towards the beach.
                let wild = noise.fbm(p / 70.0, 3);
                let thick = ((h - 2.5) / 9.0).clamp(0.0, 1.0) * (0.55 + 0.9 * wild).clamp(0.0, 0.85);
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
