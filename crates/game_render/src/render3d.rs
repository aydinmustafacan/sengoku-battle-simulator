//! 3D presentation of the same battle: terrain mesh, forests, water,
//! instanced low-poly soldiers with LOD and procedural animation, banners,
//! projectiles, smoke, dust, rain, weather and time-of-day lighting.
use crate::grass::{self, GrassMaterial, GrassPlugin};
use crate::ground::{ground_material, river_alpha, GroundMaterial, GroundPlugin, GroundTextures};
use crate::meshes::*;
use crate::smoke::{puff_tag, SmokeMaterial, SmokePlugin};
use crate::soldier_anim::{Fall, Gait, SoldierAnimPlugin, SoldierExt, SoldierMaterial};
use crate::soldier_model::{Doing, ModelMaterial, Motion, SoldierModelPlugin, SoldierModels, Weapon, LEVELS};
use crate::terrain_tex::{grass_color, kind_color};
use crate::tuning::{LodCounts, RenderTuning, Soldiers};
use bevy::anti_alias::smaa::{Smaa, SmaaPreset};
use bevy::asset::RenderAssetUsages;
use bevy::camera::primitives::Aabb;
use bevy::camera::visibility::NoAutoAabb;
use bevy::camera::{Exposure, Hdr};
use bevy::core_pipeline::prepass::{DepthPrepass, NormalPrepass};
use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll};
use bevy::light::atmosphere::{Falloff, PhaseFunction, ScatteringMedium, ScatteringTerm};
use bevy::light::{
    Atmosphere, AtmosphereEnvironmentMapLight, CascadeShadowConfig, CascadeShadowConfigBuilder, NotShadowCaster, ShadowFilteringMethod,
};
use bevy::mesh::MeshTag;
use bevy::pbr::{AtmosphereSettings, ScreenSpaceAmbientOcclusion, ScreenSpaceAmbientOcclusionQualityLevel};
use bevy::post_process::bloom::Bloom;
use bevy::prelude::*;
use bevy::render::mesh::{Indices, PrimitiveTopology};
use bevy::render::view::{ColorGrading, ColorGradingGlobal, ColorGradingSection};
use bevy::window::PrimaryWindow;
use bevy_egui::input::EguiWantsInput;
use game_core::camera::*;
use game_core::input::{CursorSet, CursorWorld, DragState, ScriptCursor};
use game_core::session::*;
use game_core::state::*;
use sim_core::mapgen::ValueNoise;
use sim_core::*;
use std::collections::HashMap;

pub struct Render3dPlugin;

#[derive(Component)]
pub struct View3d;
#[derive(Component)]
struct Soldier3d {
    idx: usize,
    /// Level of detail, 0 the finest, and the mesh it stands for.
    lod: usize,
    mesh: SoldierMesh,
    triangles: u32,
    look: Look,
    /// His model, once it has loaded.
    model: Option<Weapon>,
    gait: Gait,
    motion: Motion,
}

/// Which soldier mesh an entity uses: side, kind and variant.
type Look = (u8, Kind, usize);
/// Stands for all of them.
const ANY_LOOK: Look = (0, Kind::Spear, 0);

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum SoldierMesh {
    /// Boxes, for those without a model.
    Near,
    Far,
    /// From Blender, at one of its levels of detail.
    Model(Weapon, usize),
}

fn mesh_for(model: Option<Weapon>, level: usize) -> SoldierMesh {
    match model {
        Some(weapon) => SoldierMesh::Model(weapon, level),
        None if level <= 1 => SoldierMesh::Near,
        None => SoldierMesh::Far,
    }
}

#[derive(Component)]
struct Banner3d(UnitId);
#[derive(Component)]
struct Proj3d(usize);
#[derive(Component)]
struct Puff {
    age: f32,
    life: f32,
    grow: f32,
    dust: bool,
    seed: u8,
}
#[derive(Component)]
struct RainDrop;

#[derive(Resource, Default)]
struct Scene3d {
    spawned: bool,
    /// Whether soldiers wear their models.
    modelled: bool,
    /// Soldier meshes and their triangle counts.
    soldiers: HashMap<(SoldierMesh, Look), (Handle<Mesh>, u32)>,
    proj_pool: usize,
    arrow_mesh: Handle<Mesh>,
    bullet_mesh: Handle<Mesh>,
    arrow_mat: Handle<StandardMaterial>,
    bullet_mat: Handle<StandardMaterial>,
    puff_mesh: Handle<Mesh>,
    puff_mat: Handle<SmokeMaterial>,
    /// Puffs spawned so far, to vary their looks.
    puffs: u32,
    dust_timer: f32,
}

impl Plugin for Render3dPlugin {
    fn build(&self, app: &mut App) {
        let in_3d = in_state(AppState::Battle).and_then(in_state(ViewMode::ThreeD));
        app.add_plugins((GroundPlugin, GrassPlugin, SoldierAnimPlugin, SoldierModelPlugin, SmokePlugin, crate::sky_light::SkyLightPlugin))
            .init_resource::<Scene3d>()
            .init_resource::<RenderTuning>()
            .init_resource::<LodCounts>()
            .add_systems(OnExit(ViewMode::ThreeD), despawn_3d)
            .add_systems(OnExit(AppState::Battle), despawn_3d)
            .add_systems(Update, spawn_scene.run_if(in_3d.clone()))
            .add_systems(Update, (camera_3d, cursor_3d).chain().in_set(CursorSet).run_if(in_3d.clone()))
            .add_systems(
                Update,
                (
                    (
                        apply_tuning,
                        adopt_models,
                        sync_soldiers.run_if(|t: Res<RenderTuning>| t.soldiers != Soldiers::Frozen),
                        soldier_shadows,
                    )
                        .chain(),
                    grass::follow_camera.after(CursorSet),
                    sync_banners,
                    sync_projectiles,
                    puffs,
                    rain,
                    gizmos_3d,
                )
                    .after(game_core::session::SimSet)
                    .run_if(in_3d),
            );
    }
}

fn w3(t: &Terrain, p: Vec2, lift: f32) -> Vec3 {
    Vec3::new(p.x, t.height_at(p) + lift, -p.y)
}

fn despawn_3d(mut commands: Commands, q: Query<Entity, With<View3d>>, mut scene: ResMut<Scene3d>) {
    for e in &q {
        commands.entity(e).despawn();
    }
    scene.spawned = false;
    scene.modelled = false;
    scene.proj_pool = 0;
}

/// Stable pseudo-random number in 0..1 for cosmetic variation. The renderer
/// must never draw from the simulation's RNG.
pub(crate) fn hash01(i: u32, salt: u32) -> f32 {
    let mut h = i.wrapping_mul(0x9E37_79B1) ^ salt.wrapping_mul(0x85EB_CA77);
    h = (h ^ (h >> 15)).wrapping_mul(0x2C1B_3C6D);
    h = (h ^ (h >> 12)).wrapping_mul(0x297A_2D39);
    ((h ^ (h >> 15)) >> 8) as f32 / (1u32 << 24) as f32
}

fn sky_color(b: &Battle) -> Color {
    let base = match b.setup.time_of_day {
        TimeOfDay::Day => Vec3::new(0.55, 0.7, 0.88),
        TimeOfDay::Dusk => Vec3::new(0.85, 0.55, 0.38),
        TimeOfDay::Night => Vec3::new(0.05, 0.07, 0.14),
    };
    let c = match b.setup.weather {
        Weather::Clear => base,
        Weather::Rain => base.lerp(Vec3::splat(0.45), 0.6),
        Weather::Fog => base.lerp(Vec3::splat(0.75), 0.75),
    };
    Color::srgb(c.x, c.y, c.z)
}

/// Earth's atmosphere with a layer of haze near the ground. On its own the air
/// only starts to show over tens of kilometres, and the view ends after five.
fn hazy_air() -> ScatteringMedium {
    let mut air = ScatteringMedium::earth(1024, 256);
    air.terms.push(ScatteringTerm {
        absorption: Vec3::ZERO,
        scattering: Vec3::new(6.0e-5, 6.6e-5, 7.6e-5),
        falloff: Falloff::Exponential { scale: 0.6 / 100.0 },
        phase: PhaseFunction::Mie { asymmetry: 0.55 },
    });
    air.with_label("hazy_atmosphere")
}

/// Sun, sky and grading for a time of day and weather.
struct Lighting {
    /// Physically based sky, which also lights the scene. Only for clear
    /// weather: it can't draw overcast, and at night there is no sun.
    atmosphere: bool,
    /// Distance fog range, used when there is no atmosphere.
    fog: (f32, f32),
    sun_dir: Vec3,
    sun_color: Color,
    illuminance: f32,
    /// Gun smoke on the sunlit and shaded side. Final colours: smoke isn't lit
    /// by the scene, so it has to be told how dark it is.
    smoke: (Color, Color),
    /// Flat ambient, on top of whatever the atmosphere supplies.
    ambient: f32,
    ev100: f32,
    temperature: f32,
    saturation: f32,
    contrast: f32,
}

impl Lighting {
    fn of(time: TimeOfDay, weather: Weather) -> Lighting {
        use bevy::light::light_consts::lux;
        let clear = weather == Weather::Clear;
        let atmosphere = clear && time != TimeOfDay::Night;
        let bounce = if time == TimeOfDay::Dusk { 1000.0 } else { 7000.0 };
        let (sun_color, illuminance, ambient) = match time {
            // The atmosphere tints and dims raw sunlight itself, and lights the shade.
            // It leaves out the light bouncing off the ground, so shade needs a little more.
            _ if atmosphere => (Color::WHITE, lux::RAW_SUNLIGHT, bounce),
            TimeOfDay::Day => (Color::srgb(1.0, 0.97, 0.9), 9000.0, 450.0),
            TimeOfDay::Dusk => (Color::srgb(1.0, 0.65, 0.4), 3500.0, 250.0),
            TimeOfDay::Night => (Color::srgb(0.6, 0.7, 1.0), 1100.0, 200.0),
        };
        Lighting {
            atmosphere,
            fog: match weather {
                Weather::Fog => (25.0, 260.0),
                Weather::Rain => (150.0, 900.0),
                Weather::Clear => (120.0, 700.0),
            },
            sun_dir: match time {
                TimeOfDay::Dusk => Vec3::new(-1.0, -0.2, -0.3),
                _ => Vec3::new(-0.6, -0.75, -0.4),
            },
            smoke: match (time, clear) {
                (TimeOfDay::Day, true) => (Color::srgb(0.95, 0.94, 0.91), Color::srgb(0.6, 0.64, 0.7)),
                (TimeOfDay::Day, false) => (Color::srgb(0.76, 0.77, 0.78), Color::srgb(0.6, 0.62, 0.65)),
                (TimeOfDay::Dusk, _) => (Color::srgb(0.86, 0.72, 0.56), Color::srgb(0.4, 0.38, 0.4)),
                (TimeOfDay::Night, _) => (Color::srgb(0.27, 0.31, 0.39), Color::srgb(0.13, 0.16, 0.22)),
            },
            sun_color,
            illuminance: if clear { illuminance } else { illuminance * 0.45 },
            ambient,
            ev100: match time {
                _ if !atmosphere => Exposure::EV100_BLENDER,
                TimeOfDay::Dusk => 12.2,
                _ => 13.5,
            },
            temperature: match time {
                TimeOfDay::Dusk if clear => 0.015,
                _ => 0.0,
            },
            saturation: if clear { 1.05 } else { 0.85 },
            // Contrast pivots on mid-grey, so it would crush dim scenes to black.
            contrast: if atmosphere { 1.06 } else { 1.0 },
        }
    }

    fn grading(&self) -> ColorGrading {
        let section = ColorGradingSection { contrast: self.contrast, ..default() };
        ColorGrading {
            global: ColorGradingGlobal { temperature: self.temperature, post_saturation: self.saturation, ..default() },
            shadows: section,
            midtones: section,
            highlights: section,
        }
    }
}

/// The vertex colour is the grass tint, with the river distance in its alpha;
/// the ground shader paints everything else.
fn terrain_mesh(map: &MapDef, t: &Terrain) -> Mesh {
    let noise = ValueNoise::new(99);
    let (cols, rows) = (t.cols, t.rows);
    let river = river_alpha(map, t);
    let mut pos = Vec::with_capacity((cols + 1) * (rows + 1));
    let mut nor = Vec::with_capacity(pos.capacity());
    let mut col = Vec::with_capacity(pos.capacity());
    for iy in 0..=rows {
        for ix in 0..=cols {
            let p = Vec2::new(ix as f32 * t.cell, iy as f32 * t.cell);
            let h = t.vertex_h(ix, iy);
            pos.push([p.x, h, -p.y]);
            let g = t.gradient_at(p);
            nor.push(Vec3::new(-g.x, 1.0, g.y).normalize().to_array());
            let q = Vec2::new(p.x.min(t.width() - 0.1), p.y.min(t.depth() - 0.1));
            let [r, g, b, _] = lin(grass_color(t, &noise, q));
            col.push([r, g, b, river[iy * (cols + 1) + ix]]);
        }
    }
    let mut idx = Vec::with_capacity(cols * rows * 6);
    for iy in 0..rows {
        for ix in 0..cols {
            let a = (iy * (cols + 1) + ix) as u32;
            let b = a + 1;
            let c = a + (cols + 1) as u32;
            let d = c + 1;
            idx.extend_from_slice(&[a, b, d, a, d, c]);
        }
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nor)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, col)
        .with_inserted_indices(Indices::U32(idx))
}

/// Metres the land runs on past the map.
const SURROUNDINGS: f32 = 5000.0;

/// Height of the hills above the plain, `out` metres from the map's edge. They
/// start well clear of it, and stay below the lowest path the camera can take.
fn hill_height(noise: &ValueNoise, p: Vec2, out: f32) -> f32 {
    let smooth = |a: f32, b: f32| {
        let t = ((out - a) / (b - a)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    // Ridges: the creases of the noise, turned upwards and rounded off.
    let crease = noise.fbm(p / 1500.0, 5) * 1.5;
    let ridge = 1.0 - (crease * crease + 0.02).sqrt().min(1.0);
    let bulk = (noise.fbm(p / 2600.0 + 40.0, 3) * 1.4 + 0.6).clamp(0.25, 1.0);
    let foothills = (noise.fbm(p / 480.0 - 9.0, 4) + 0.22).max(0.0) * 70.0 * smooth(220.0, 900.0);
    foothills + ridge * bulk * (40.0 * smooth(400.0, 1200.0) + 460.0 * smooth(900.0, 3800.0))
}

/// Land around the battlefield, so the view ends in hazy hills instead of at
/// the map edge. Slightly darker than the map, to keep its border readable.
fn surroundings_mesh(t: &Terrain) -> Mesh {
    /// Rings of vertices around the map, ever further apart.
    const RINGS: usize = 30;
    let (cols, rows) = (t.cols, t.rows);
    let edge: Vec<(usize, usize)> = (0..cols)
        .map(|x| (x, 0))
        .chain((0..rows).map(|y| (cols, y)))
        .chain((1..=cols).rev().map(|x| (x, rows)))
        .chain((1..=rows).rev().map(|y| (0, y)))
        .collect();
    let level = edge.iter().map(|&(x, y)| t.vertex_h(x, y)).sum::<f32>() / edge.len() as f32;
    let mid = Vec2::new(t.width(), t.depth()) * 0.5;
    let noise = ValueNoise::new(1603);
    let g = kind_color(TerrainKind::Grass);
    let [r, g, b, _] = lin([g[0] * 0.92, g[1] * 0.92, g[2] * 0.92]);
    let mut pos = Vec::with_capacity(edge.len() * RINGS);
    let mut col = Vec::with_capacity(edge.len() * RINGS);
    for &(x, y) in &edge {
        let p = Vec2::new(x as f32 * t.cell, y as f32 * t.cell);
        let out = (p - mid).normalize();
        for k in 0..RINGS {
            let dist = SURROUNDINGS * (k as f32 / (RINGS - 1) as f32).powf(2.2);
            let q = p + out * dist;
            // A gentle slope from the map's edge to the average level.
            let plain = t.vertex_h(x, y).lerp(level, (dist / 250.0).min(1.0));
            let hill = hill_height(&noise, q, dist);
            pos.push([q.x, plain + hill, -q.y]);
            // On the map alpha is the river distance. Out here there is none, and
            // low values, which mean "far from it", tell the shader the height.
            col.push([r, g, b, (hill / 300.0).min(1.0) * 0.3]);
        }
    }
    let (n, rings) = (edge.len() as u32, RINGS as u32);
    let mut idx = Vec::with_capacity(edge.len() * RINGS * 6);
    for i in 0..n {
        let j = (i + 1) % n;
        for k in 0..rings - 1 {
            let (a, b, c, d) = (i * rings + k, i * rings + k + 1, j * rings + k + 1, j * rings + k);
            idx.extend_from_slice(&[a, b, c, a, c, d]);
        }
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, col)
        .with_inserted_indices(Indices::U32(idx))
        .with_computed_smooth_normals()
}

/// One connected sheet along each river. It runs on under the banks, so the
/// shoreline is where the ground rises through it, not the edge of a grid cell.
fn water_mesh(t: &Terrain) -> Option<Mesh> {
    /// Cells the sheet extends past the water.
    const REACH: usize = 3;
    /// The stored level lies almost at the top of the banks. This far below it,
    /// the visible shore is close to the edge the simulation uses.
    const DROP: f32 = 0.5;
    let wet = |cx: usize, cy: usize| matches!(t.kind_cell(cx, cy), TerrainKind::ShallowWater | TerrainKind::DeepWater);
    // Mean level of the water cells around a corner, and the share that is deep.
    let sheet = |x: usize, y: usize| {
        let (mut sum, mut deep, mut n) = (0.0, 0.0, 0);
        for cy in y.saturating_sub(REACH + 1)..(y + REACH + 1).min(t.rows) {
            for cx in x.saturating_sub(REACH + 1)..(x + REACH + 1).min(t.cols) {
                if wet(cx, cy) {
                    sum += t.water[cy * t.cols + cx];
                    deep += if t.kind_cell(cx, cy) == TerrainKind::DeepWater { 1.0 } else { 0.0 };
                    n += 1;
                }
            }
        }
        // Every corner of a `near` cell has water in range, so n > 0.
        let n = n.max(1) as f32;
        (sum / n - DROP, deep / n)
    };
    // Fords must stand out: they are pale and show the river bed.
    let ford = Vec4::new(0.13, 0.24, 0.27, 0.5);
    let deep_color = Vec4::new(0.03, 0.085, 0.17, 0.86);
    let mut index = HashMap::new();
    let mut pos = Vec::new();
    let mut col = Vec::new();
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
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, col)
            .with_inserted_indices(Indices::U32(idx)),
    )
}

/// Forest meshes, merged per 128 m chunk.
fn forest_meshes(t: &Terrain) -> Vec<Mesh> {
    let chunk = 32usize;
    let mut out = Vec::new();
    let noise = ValueNoise::new(4242);
    for by in (0..t.rows).step_by(chunk) {
        for bx in (0..t.cols).step_by(chunk) {
            let mut m = MeshB::default();
            for cy in by..(by + chunk).min(t.rows) {
                for cx in bx..(bx + chunk).min(t.cols) {
                    if t.kind_cell(cx, cy) != TerrainKind::Forest {
                        continue;
                    }
                    let id = (cy * t.cols + cx) as u32;
                    let roll = hash01(id, 10);
                    if roll > 0.62 {
                        continue;
                    }
                    let jitter = Vec2::new(hash01(id, 11) - 0.5, hash01(id, 12) - 0.5) * t.cell * 0.9;
                    let p = t.cell_center(cx, cy) + jitter;
                    let base = Vec3::new(p.x, t.height_at(p) - 0.2, -p.y);
                    let (hue, size) = (hash01(id, 13), hash01(id, 14));
                    // Groves: each stretch of forest favours cedar or mixed wood.
                    let grove = noise.noise(p / 45.0) * 0.5 + 0.5;
                    let kind = if roll > 0.42 {
                        Tree::Bush
                    } else if hash01(id, 15) < 0.2 + grove * 0.6 {
                        Tree::Cedar
                    } else if hash01(id, 16) < 0.4 {
                        Tree::Pine
                    } else {
                        Tree::Broadleaf
                    };
                    tree(&mut m, kind, base, 0.75 + size * 0.5, hue);
                }
            }
            if m.vertex_count() > 0 {
                out.push(m.build());
            }
        }
    }
    out
}

fn team_rgb(session: &BattleSession, side: u8) -> [f32; 3] {
    session.battle.setup.armies[side as usize].color
}

fn spawn_scene(
    mut commands: Commands,
    mut scene: ResMut<Scene3d>,
    session: Res<BattleSession>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    (mut grounds, ground_textures, mut grasses): (ResMut<Assets<GroundMaterial>>, Res<GroundTextures>, ResMut<Assets<GrassMaterial>>),
    mut soldiers: ResMut<Assets<SoldierMaterial>>,
    mut smokes: ResMut<Assets<SmokeMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut media: ResMut<Assets<ScatteringMedium>>,
    rig: Res<CamRig>,
) {
    if scene.spawned {
        return;
    }
    scene.spawned = true;
    let b = &session.battle;
    let t = &b.terrain;
    let sky = sky_color(b);
    let ss = DespawnOnExit(AppState::Battle);
    let look = Lighting::of(b.setup.time_of_day, b.setup.weather);
    let mut cam = commands.spawn((
        Camera3d::default(),
        Camera { clear_color: ClearColorConfig::Custom(sky), ..default() },
        Projection::Perspective(PerspectiveProjection { far: 6000.0, ..default() }),
        Transform::from_translation(w3(t, rig.focus, 150.0)).looking_at(w3(t, rig.focus, 0.0) + Vec3::Z, Vec3::Y),
        // SSAO can't run with MSAA, so SMAA does the anti-aliasing.
        (Hdr, Msaa::Off, Smaa { preset: SmaaPreset::Medium }),
        ssao(RenderTuning::default().ssao),
        bloom(RenderTuning::default().bloom),
        ShadowFilteringMethod::Hardware2x2,
        look.grading(),
        Exposure { ev100: look.ev100 },
        MainCam,
        View3d,
        ss.clone(),
    ));
    if look.atmosphere {
        cam.insert((
            // The map is about a kilometre across; the default 32 km haze range wastes the LUT.
            // The sky tables are redrawn every frame. They hold smooth gradients,
            // so they can be coarser than the defaults.
            AtmosphereSettings {
                aerial_view_lut_max_distance: 6000.0,
                transmittance_lut_size: UVec2::new(128, 64),
                transmittance_lut_samples: 20,
                multiscattering_lut_size: UVec2::splat(16),
                multiscattering_lut_dirs: 32,
                multiscattering_lut_samples: 10,
                sky_view_lut_size: UVec2::new(200, 100),
                ..default()
            },
            AtmosphereEnvironmentMapLight { size: UVec2::splat(64), ..default() },
        ));
        commands.spawn((Atmosphere::earth(media.add(hazy_air())), View3d, ss.clone()));
    } else {
        let (start, end) = look.fog;
        cam.insert(DistanceFog { color: sky, falloff: FogFalloff::Linear { start, end }, ..default() });
    }
    commands.insert_resource(GlobalAmbientLight { color: Color::srgb(0.75, 0.8, 1.0), brightness: look.ambient, ..default() });
    commands.spawn((
        DirectionalLight { illuminance: look.illuminance, color: look.sun_color, shadow_maps_enabled: true, ..default() },
        shadow_cascades(RenderTuning::default().shadow_distance),
        Transform::default().looking_to(look.sun_dir, Vec3::Y),
        View3d,
        ss.clone(),
    ));

    let wetness = if b.setup.weather == Weather::Rain { 1.0 } else { 0.0 };
    let ground = ground_material(&b.setup.map, t, wetness, &ground_textures, &mut images);
    let noise = ground.extension.noise.clone();
    grass::spawn_grass(&mut commands, t, &ground.extension, &mut meshes, &mut grasses, &mut images);
    let ground_mat = grounds.add(ground);
    commands.spawn((Mesh3d(meshes.add(terrain_mesh(&b.setup.map, t))), MeshMaterial3d(ground_mat.clone()), View3d, ss.clone()));
    commands.spawn((Mesh3d(meshes.add(surroundings_mesh(t))), MeshMaterial3d(ground_mat), NotShadowCaster, View3d, ss.clone()));
    if let Some(wm) = water_mesh(t) {
        let water_mat = mats.add(StandardMaterial {
            base_color: Color::WHITE, // the mesh's vertex colours tell deep from shallow
            perceptual_roughness: 0.08,
            reflectance: 0.6,
            alpha_mode: AlphaMode::Blend,
            ..default()
        });
        commands.spawn((Mesh3d(meshes.add(wm)), MeshMaterial3d(water_mat), NotShadowCaster, View3d, ss.clone()));
    }
    let tree_mat = mats.add(StandardMaterial { base_color: Color::WHITE, perceptual_roughness: 0.95, reflectance: 0.15, ..default() });
    for fm in forest_meshes(t) {
        commands.spawn((Mesh3d(meshes.add(fm)), MeshMaterial3d(tree_mat.clone()), View3d, ss.clone()));
    }

    // Soldiers.
    let unit_mat = mats.add(StandardMaterial { base_color: Color::WHITE, perceptual_roughness: 0.8, ..default() });
    let soldier_mat = soldiers.add(SoldierMaterial {
        base: StandardMaterial { base_color: Color::WHITE, perceptual_roughness: 0.8, ..default() },
        extension: SoldierExt {},
    });
    for side in 0..2u8 {
        let team = team_rgb(&session, side);
        for kind in [Kind::Spear, Kind::Sword, Kind::Polearm, Kind::Bow, Kind::Gun, Kind::CavSpear, Kind::CavBow, Kind::General] {
            for v in 0..VARIANTS {
                let look = (side, kind, v);
                for (level, mesh) in [(SoldierMesh::Near, soldier_mesh(kind, team, v)), (SoldierMesh::Far, soldier_lod_mesh(kind, team, v))]
                {
                    add_soldier_mesh(&mut scene, &mut meshes, level, look, mesh);
                }
            }
        }
    }
    for (i, s) in b.soldiers.iter().enumerate() {
        let u = &b.units[s.unit as usize];
        let def = &b.defs.defs[u.def];
        let kind = Kind::of(def.class, def.missile.as_ref().map(|m| m.kind));
        let kind = if s.is_general {
            Kind::General
        } else if kind == Kind::General {
            Kind::CavSpear
        } else {
            kind
        };
        let look = (s.side, kind, (hash01(i as u32, 1) * VARIANTS as f32) as usize);
        let (mesh, triangles) = scene.soldiers[&(SoldierMesh::Far, look)].clone();
        commands.spawn((
            Mesh3d(mesh),
            MeshMaterial3d(soldier_mat.clone()),
            MeshTag::default(),
            // sync_soldiers only writes position and rotation, so the height stays.
            Transform::from_translation(w3(t, s.pos, 0.0)).with_scale(Vec3::splat(0.94 + 0.12 * hash01(i as u32, 2))),
            Soldier3d {
                idx: i,
                lod: 3,
                mesh: SoldierMesh::Far,
                triangles,
                look,
                model: None,
                gait: Gait::new(hash01(i as u32, 4)),
                motion: Motion::new(i as u32, s.side, look.2),
            },
            View3d,
            ss.clone(),
        ));
    }
    // Banners.
    for u in &b.units {
        let def = &b.defs.defs[u.def];
        let accent = match def.class {
            c if c.is_cavalry() => [0.95, 0.95, 0.9],
            c if c.is_missile() => [0.1, 0.1, 0.1],
            _ => [0.95, 0.8, 0.2],
        };
        commands.spawn((
            Mesh3d(meshes.add(banner_mesh(team_rgb(&session, u.side), accent))),
            MeshMaterial3d(unit_mat.clone()),
            Transform::from_translation(w3(t, u.centroid, 0.0)),
            Banner3d(u.id),
            View3d,
            ss.clone(),
        ));
    }
    // Projectile / effect assets.
    scene.arrow_mesh = meshes.add(Cuboid::new(0.04, 0.04, 1.0));
    scene.bullet_mesh = meshes.add(Cuboid::new(0.08, 0.08, 1.6));
    scene.arrow_mat = mats.add(StandardMaterial { base_color: Color::srgb(0.9, 0.85, 0.7), unlit: true, ..default() });
    scene.bullet_mat = mats.add(StandardMaterial {
        // Unlit materials ignore `emissive`; an over-bright base colour is what blooms.
        base_color: Color::linear_rgb(6.0, 3.8, 1.2),
        unlit: true,
        ..default()
    });
    scene.puff_mesh = meshes.add(Rectangle::new(2.0, 2.0));
    scene.puff_mat = smokes.add(SmokeMaterial {
        lit: look.smoke.0.into(),
        shade: look.smoke.1.into(),
        sun: (-look.sun_dir.normalize()).extend(0.0),
        noise,
    });
    if b.setup.weather == Weather::Rain {
        let drop_mesh = meshes.add(Cuboid::new(0.015, 0.9, 0.015));
        let drop_mat = mats.add(StandardMaterial {
            base_color: Color::srgba(0.8, 0.85, 0.95, 0.45),
            alpha_mode: AlphaMode::Blend,
            unlit: true,
            ..default()
        });
        let noise = ValueNoise::new(7);
        for k in 0..1500 {
            let f = k as f32;
            let off =
                Vec3::new(noise.noise(Vec2::new(f * 0.37, 1.0)) * 90.0, (f * 7.31) % 60.0, noise.noise(Vec2::new(2.0, f * 0.53)) * 90.0);
            commands.spawn((
                Mesh3d(drop_mesh.clone()),
                MeshMaterial3d(drop_mat.clone()),
                Transform::from_translation(w3(t, rig.focus, 0.0) + off),
                RainDrop,
                NotShadowCaster,
                View3d,
                ss.clone(),
            ));
        }
    }
}

fn camera_3d(
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    scroll: Res<AccumulatedMouseScroll>,
    time: Res<Time>,
    egui: Res<EguiWantsInput>,
    session: Res<BattleSession>,
    mut rig: ResMut<CamRig>,
    mut q: Query<&mut Transform, With<MainCam>>,
) {
    let dt = time.delta_secs();
    let t = &session.battle.terrain;
    if !egui.wants_any_keyboard_input() {
        let mut f = 0.0;
        let mut r = 0.0;
        if keys.pressed(KeyCode::KeyW) || keys.pressed(KeyCode::ArrowUp) {
            f += 1.0;
        }
        if keys.pressed(KeyCode::KeyS) || keys.pressed(KeyCode::ArrowDown) {
            f -= 1.0;
        }
        if keys.pressed(KeyCode::KeyD) || keys.pressed(KeyCode::ArrowRight) {
            r += 1.0;
        }
        if keys.pressed(KeyCode::KeyA) || keys.pressed(KeyCode::ArrowLeft) {
            r -= 1.0;
        }
        let fwd = Vec2::new(rig.yaw.sin(), rig.yaw.cos());
        let right = Vec2::new(rig.yaw.cos(), -rig.yaw.sin());
        let speed = (rig.dist * 1.2).max(25.0);
        rig.focus += (fwd * f + right * r) * speed * dt;
        if keys.pressed(KeyCode::KeyQ) {
            rig.yaw -= 1.5 * dt;
        }
        if keys.pressed(KeyCode::KeyE) {
            rig.yaw += 1.5 * dt;
        }
        if keys.pressed(KeyCode::KeyZ) {
            rig.pitch = (rig.pitch + 0.8 * dt).min(1.45);
        }
        if keys.pressed(KeyCode::KeyX) {
            rig.pitch = (rig.pitch - 0.8 * dt).max(0.12);
        }
    }
    if mouse.pressed(MouseButton::Middle) {
        rig.yaw += motion.delta.x * 0.005;
        rig.pitch = (rig.pitch + motion.delta.y * 0.004).clamp(0.12, 1.45);
    }
    if !egui.wants_any_pointer_input() && scroll.delta.y != 0.0 {
        rig.dist = (rig.dist * (1.0 - scroll.delta.y.clamp(-5.0, 5.0) * 0.1)).clamp(8.0, 900.0);
    }
    rig.focus = rig.focus.clamp(Vec2::ZERO, Vec2::new(t.width(), t.depth()));
    let focus3 = w3(t, rig.focus, 1.5);
    let back = -Vec2::new(rig.yaw.sin(), rig.yaw.cos());
    let horiz = back * rig.dist * rig.pitch.cos();
    let cam_xy = rig.focus + horiz;
    let mut y = focus3.y + rig.dist * rig.pitch.sin();
    y = y.max(t.height_at(t.clamp_inside(cam_xy)) + 3.0);
    let pos = Vec3::new(cam_xy.x, y, -cam_xy.y);
    for mut tf in &mut q {
        *tf = Transform::from_translation(pos).looking_at(focus3, Vec3::Y);
    }
}

fn cursor_3d(
    windows: Query<&Window, With<PrimaryWindow>>,
    cams: Query<(&Camera, &GlobalTransform), With<MainCam>>,
    session: Res<BattleSession>,
    script: Res<ScriptCursor>,
    mut cursor: ResMut<CursorWorld>,
) {
    cursor.pos = None;
    cursor.screen = None;
    let Ok(win) = windows.single() else { return };
    let Some(sp) = script.screen(win) else { return };
    cursor.screen = Some(sp);
    let Ok((cam, gt)) = cams.single() else { return };
    let Ok(ray) = cam.viewport_to_world(gt, sp) else { return };
    let t = &session.battle.terrain;
    let below = |p: Vec3| p.y <= t.height_at(Vec2::new(p.x, -p.z));
    let mut prev = 0.0;
    let step = 2.0;
    let mut d = step;
    while d < 4000.0 {
        let p = ray.get_point(d);
        if below(p) {
            let (mut lo, mut hi) = (prev, d);
            for _ in 0..10 {
                let mid = (lo + hi) * 0.5;
                if below(ray.get_point(mid)) {
                    hi = mid
                } else {
                    lo = mid
                }
            }
            let hit = ray.get_point(hi);
            let sim = Vec2::new(hit.x, -hit.z);
            if t.in_bounds(sim) {
                cursor.pos = Some(sim);
            }
            return;
        }
        prev = d;
        d += step * (1.0 + d / 300.0);
    }
}

fn sync_soldiers(
    session: Res<BattleSession>,
    clock: Res<SimClock>,
    scene: Res<Scene3d>,
    time: Res<Time>,
    cams: Query<&GlobalTransform, With<MainCam>>,
    tuning: Res<RenderTuning>,
    models: Res<SoldierModels>,
    mut counts: ResMut<LodCounts>,
    mut q: Query<(&mut Soldier3d, &mut Transform, &mut Visibility, &mut Mesh3d, &mut MeshTag)>,
) {
    let b = &session.battle;
    let t = &b.terrain;
    let cam = cams.single().map(|g| g.translation()).unwrap_or(Vec3::ZERO);
    let dt = time.delta_secs();
    // The simulation's timers step at its tick rate; carry them between ticks.
    let since_tick = clock.alpha * DT;
    *counts = LodCounts::default();
    // Models move at the battle's pace, whatever its speed.
    let battle_dt = if clock.paused { 0.0 } else { dt * clock.speed };
    let strides = Weapon::ALL.map(|w| models.strides(w));
    for (mut s3, mut tf, mut vis, mut mesh, mut tag) in &mut q {
        let s = &b.soldiers[s3.idx];
        if tuning.soldiers == Soldiers::Hidden || s.state == SoldierState::Escaped || (s.alive() && !session.unit_visible(s.unit)) {
            vis.set_if_neq(Visibility::Hidden);
            continue;
        }
        vis.set_if_neq(Visibility::Inherited);
        let p = clock.soldier_pos(&session.battle, s3.idx);
        let dir = Vec3::new(s.facing.x, 0.0, -s.facing.y);
        let mut rot = Transform::IDENTITY.looking_to(dir, Vec3::Y).rotation;
        let mounted = s3.look.1.mounted();
        let pos;
        if s.alive() {
            pos = w3(t, p, 0.0);
            // Nobody stands perfectly square in the ranks.
            rot *= Quat::from_rotation_y((hash01(s3.idx as u32, 3) - 0.5) * 0.24);
            // Jumps (spawning, coming back into view) are not steps.
            let moved = Vec2::new(tf.translation.x, tf.translation.z).distance(Vec2::new(pos.x, pos.z));
            let (moved, speed) = (if moved < 3.0 { moved } else { 0.0 }, s.vel.length());
            let (attack, fire) = (s.attack_anim - since_tick, s.fire_anim - since_tick);
            tag.set_if_neq(if let Some(weapon) = s3.model {
                let u = &b.units[s.unit as usize];
                let fighting = s.target.is_some() || u.in_melee;
                let doing = Doing { moved, speed, attack, fire, reload: s.reload - since_tick, hp: s.hp, fighting };
                s3.motion.advance(doing, strides[weapon as usize], battle_dt)
            } else {
                s3.gait.advance(moved, speed, mounted, dt);
                s3.gait.tag(attack, fire, mounted)
            });
        } else if if s3.model.is_some() { Motion::is_settled(&tag) } else { Fall::is_settled(&tag) } {
            pos = tf.translation;
            rot = tf.rotation;
        } else {
            let age = b.tick.saturating_sub(s.died_at) as f32 * DT + since_tick;
            // Lie along the slope, not level with the horizon.
            let slope =
                Vec3::new(t.height_at(p - Vec2::X) - t.height_at(p + Vec2::X), 2.0, t.height_at(p + Vec2::Y) - t.height_at(p - Vec2::Y));
            let slope = Quat::from_rotation_arc(Vec3::Y, slope.normalize());
            let fall = Fall::new(s3.idx as u32, age, mounted);
            if s3.model.is_some() {
                // The clip does the falling.
                let idx = s3.idx as u32;
                tag.set_if_neq(s3.motion.die(idx, age, battle_dt));
                pos = w3(t, p, 0.0);
                rot = Quat::IDENTITY.slerp(slope, fall.tilt()) * rot * fall.turn();
            } else {
                tag.set_if_neq(fall.tag());
                pos = w3(t, p, fall.lift());
                rot = Quat::IDENTITY.slerp(slope, fall.tilt()) * rot * fall.rotation();
            }
        }
        // Leave the standing and the fallen untouched: Bevy re-uploads whatever changes.
        let scale = tf.scale;
        tf.set_if_neq(Transform { translation: pos, rotation: rot, scale });
        // LOD swap with hysteresis.
        let d = cam.distance(pos);
        s3.lod = tuning.lods.level(d, s3.lod);
        let want = mesh_for(s3.model, s3.lod);
        if want != s3.mesh {
            s3.mesh = want;
            // The model is the same for everyone with that weapon.
            let look = if s3.model.is_some() { ANY_LOOK } else { s3.look };
            (mesh.0, s3.triangles) = scene.soldiers[&(want, look)].clone();
        }
        counts.soldiers[s3.lod] += 1;
        counts.triangles += s3.triangles as u64;
    }
}

/// Dresses soldiers in their models once those have loaded. Until then, and if
/// they are missing, everyone is made of boxes.
fn adopt_models(
    models: Res<SoldierModels>,
    assets: Res<AssetServer>,
    session: Res<BattleSession>,
    mut scene: ResMut<Scene3d>,
    meshes: Res<Assets<Mesh>>,
    mut materials: ResMut<Assets<ModelMaterial>>,
    mut commands: Commands,
    mut q: Query<(Entity, &mut Soldier3d)>,
) {
    if scene.modelled || q.is_empty() || !models.ready(&assets) {
        return;
    }
    scene.modelled = true;
    let clans = [0, 1].map(|side| {
        let [r, g, b] = team_rgb(&session, side);
        Color::srgb(r, g, b).to_linear()
    });
    let mut dress = HashMap::new();
    for weapon in Weapon::ALL {
        for level in 0..LEVELS {
            let handle = models.mesh(weapon, level).clone();
            let triangles = meshes.get(&handle).map_or(0, triangles);
            scene.soldiers.insert((SoldierMesh::Model(weapon, level), ANY_LOOK), (handle, triangles));
        }
        dress.extend(models.material(weapon, clans).map(|m| (weapon, materials.add(m))));
    }
    for (e, mut s) in &mut q {
        s.model = Weapon::of(s.look.1);
        let Some(material) = s.model.and_then(|w| dress.get(&w)) else { continue };
        commands.entity(e).remove::<MeshMaterial3d<SoldierMaterial>>().insert((
            MeshMaterial3d(material.clone()),
            // The mesh's own bounds are those of the resting pose, with the
            // weapon at the feet. A levelled spear reaches three metres ahead.
            NoAutoAabb,
            Aabb::from_min_max(Vec3::new(-1.5, -0.3, -3.6), Vec3::new(1.5, 4.4, 1.9)),
        ));
    }
}

fn triangles(mesh: &Mesh) -> u32 {
    mesh.indices().map_or(0, |i| i.len() as u32 / 3)
}

fn add_soldier_mesh(scene: &mut Scene3d, meshes: &mut Assets<Mesh>, level: SoldierMesh, look: Look, mesh: Mesh) {
    let triangles = triangles(&mesh);
    scene.soldiers.insert((level, look), (meshes.add(mesh), triangles));
}

fn ssao(samples: u32) -> ScreenSpaceAmbientOcclusion {
    let quality_level = ScreenSpaceAmbientOcclusionQualityLevel::Custom { slice_count: 1, samples_per_slice_side: samples };
    ScreenSpaceAmbientOcclusion { quality_level, ..default() }
}

/// Each halving of the glow is a separate pass, and passes cost more than the
/// pixels in them, so start small.
fn bloom(size: u32) -> Bloom {
    Bloom { intensity: 0.08, max_mip_dimension: size, ..Bloom::NATURAL }
}

fn shadow_cascades(distance: f32) -> CascadeShadowConfig {
    CascadeShadowConfigBuilder { maximum_distance: distance, first_cascade_far_bound: 60.0, num_cascades: 3, ..default() }.build()
}

/// Applies `RenderTuning` when `--render-bench` changes it. The scene is
/// spawned with the defaults.
fn apply_tuning(
    tuning: Res<RenderTuning>,
    mut commands: Commands,
    cams: Query<Entity, With<MainCam>>,
    mut suns: Query<(&mut DirectionalLight, &mut CascadeShadowConfig)>,
) {
    if !tuning.is_changed() || tuning.is_added() {
        return;
    }
    for cam in &cams {
        let mut cam = commands.entity(cam);
        if tuning.ssao > 0 {
            cam.insert(ssao(tuning.ssao));
        } else {
            // Only SSAO needs the prepasses.
            cam.remove::<(ScreenSpaceAmbientOcclusion, DepthPrepass, NormalPrepass)>();
        }
        if tuning.bloom > 0 {
            cam.insert(bloom(tuning.bloom));
        } else {
            cam.remove::<Bloom>();
        }
    }
    for (mut sun, mut cascades) in &mut suns {
        sun.shadow_maps_enabled = tuning.shadow_distance > 0.0;
        if tuning.shadow_distance > 0.0 {
            *cascades = shadow_cascades(tuning.shadow_distance);
        }
    }
}

/// Stops soldiers beyond `RenderTuning::soldier_shadows` casting shadows.
fn soldier_shadows(
    tuning: Res<RenderTuning>,
    mut commands: Commands,
    cams: Query<&GlobalTransform, With<MainCam>>,
    q: Query<(Entity, &Transform, Has<NotShadowCaster>), With<Soldier3d>>,
) {
    let reach = tuning.soldier_shadows;
    if reach == f32::INFINITY && !tuning.is_changed() {
        return;
    }
    let cam = cams.single().map(|g| g.translation()).unwrap_or(Vec3::ZERO);
    for (e, tf, off) in &q {
        let d = tf.translation.distance(cam);
        if !off && d > reach * 1.05 {
            commands.entity(e).insert(NotShadowCaster);
        } else if off && d <= reach {
            commands.entity(e).remove::<NotShadowCaster>();
        }
    }
}

fn sync_banners(
    session: Res<BattleSession>,
    selection: Res<Selection>,
    time: Res<Time>,
    mut q: Query<(&Banner3d, &mut Transform, &mut Visibility)>,
) {
    let b = &session.battle;
    for (Banner3d(id), mut tf, mut vis) in &mut q {
        let u = &b.units[*id as usize];
        if u.alive == 0 || !session.unit_visible(*id) {
            *vis = Visibility::Hidden;
            continue;
        }
        *vis = Visibility::Inherited;
        let p = u.centroid - u.facing * 2.0;
        tf.translation = w3(&b.terrain, p, if b.defs.defs[u.def].class.is_cavalry() { 1.0 } else { 0.0 });
        let dir = Vec3::new(u.facing.x, 0.0, -u.facing.y);
        let mut rot = Transform::IDENTITY.looking_to(dir, Vec3::Y).rotation;
        if u.is_routing() {
            rot *= Quat::from_rotation_x(0.5 + (time.elapsed_secs() * 3.0).sin() * 0.1);
        }
        tf.rotation = rot;
        let sel = selection.units.contains(id) || selection.hovered == Some(*id);
        tf.scale = Vec3::splat(if sel { 1.35 } else { 1.0 });
    }
}

fn sync_projectiles(
    mut commands: Commands,
    session: Res<BattleSession>,
    mut scene: ResMut<Scene3d>,
    mut q: Query<(&Proj3d, &mut Transform, &mut Visibility, &mut Mesh3d, &mut MeshMaterial3d<StandardMaterial>)>,
) {
    let projs = &session.battle.projectiles;
    while scene.proj_pool < projs.len() {
        commands.spawn((
            Mesh3d(scene.arrow_mesh.clone()),
            MeshMaterial3d(scene.arrow_mat.clone()),
            Transform::default(),
            Visibility::Hidden,
            NotShadowCaster,
            Proj3d(scene.proj_pool),
            View3d,
            DespawnOnExit(AppState::Battle),
        ));
        scene.proj_pool += 1;
    }
    for (Proj3d(i), mut tf, mut vis, mut mesh, mut mat) in &mut q {
        let Some(p) = projs.get(*i) else {
            *vis = Visibility::Hidden;
            continue;
        };
        *vis = Visibility::Inherited;
        let pos = Vec3::new(p.pos.x, p.pos.z, -p.pos.y);
        let v = Vec3::new(p.vel.x, p.vel.z, -p.vel.y);
        *tf = Transform::from_translation(pos).looking_to(v.normalize_or(Vec3::NEG_Z), Vec3::Y);
        let (m, mt) = match p.kind {
            MissileKind::Arrow => (&scene.arrow_mesh, &scene.arrow_mat),
            MissileKind::Bullet => (&scene.bullet_mesh, &scene.bullet_mat),
        };
        if mesh.0 != *m {
            mesh.0 = m.clone();
            mat.0 = mt.clone();
        }
    }
}

fn puffs(
    mut commands: Commands,
    time: Res<Time>,
    session: Res<BattleSession>,
    clock: Res<SimClock>,
    mut scene: ResMut<Scene3d>,
    cam: Single<&Transform, (With<MainCam>, Without<Puff>)>,
    mut q: Query<(Entity, &mut Puff, &mut Transform, &mut MeshTag)>,
) {
    let b = &session.battle;
    let t = &b.terrain;
    let spawn = |commands: &mut Commands, pos: Vec3, dust: bool, scene: &mut Scene3d| {
        scene.puffs = scene.puffs.wrapping_add(1);
        let seed = (hash01(scene.puffs, 5) * 256.0) as u8;
        commands.spawn((
            Mesh3d(scene.puff_mesh.clone()),
            MeshMaterial3d(scene.puff_mat.clone()),
            puff_tag(0.0, seed, dust),
            Transform::from_translation(pos).with_scale(Vec3::splat(0.8)),
            Puff { age: 0.0, life: if dust { 2.5 } else { 7.0 }, grow: if dust { 2.5 } else { 4.0 }, dust, seed },
            NotShadowCaster,
            View3d,
            DespawnOnExit(AppState::Battle),
        ));
    };
    let count = q.iter().count();
    for e in &session.frame_events {
        if let BattleEvent::Fired { kind: MissileKind::Bullet, unit, .. } = e {
            if !session.unit_visible(*unit) || count > 400 {
                continue;
            }
            let u = &b.units[*unit as usize];
            for k in 0..6usize {
                let off = Vec2::new(((k * 37) % 13) as f32 / 13.0 - 0.5, 0.0) * u.files as f32 * 1.2;
                let p = u.anchor + sim_core::math::local_to_world(off, u.facing) + u.facing * 1.5;
                let jitter = |salt| hash01(scene.puffs, salt) - 0.5;
                let (side, rise) = (Vec2::new(jitter(6), jitter(7)) * 2.0, jitter(8) * 0.6);
                spawn(&mut commands, w3(t, p + side, 1.5 + rise), false, &mut scene);
            }
        }
    }
    // Dust behind galloping horses.
    scene.dust_timer -= time.delta_secs();
    if scene.dust_timer <= 0.0 && !clock.paused && count < 400 {
        scene.dust_timer = 0.25;
        for u in b.units.iter().filter(|u| u.alive > 0 && session.unit_visible(u.id)) {
            let def = &b.defs.defs[u.def];
            if !def.class.is_cavalry() {
                continue;
            }
            if let Some(&sid) = u.soldiers.iter().find(|&&s| b.soldiers[s as usize].alive()) {
                let s = &b.soldiers[sid as usize];
                if s.vel.length() > 6.0 && b.terrain.kind_at(s.pos) != TerrainKind::ShallowWater {
                    spawn(&mut commands, w3(t, s.pos - s.facing * 1.5, 0.5), true, &mut scene);
                }
            }
        }
    }
    let dt = time.delta_secs() * if clock.paused { 0.0 } else { clock.speed.min(2.0) };
    for (e, mut p, mut tf, mut tag) in &mut q {
        p.age += dt;
        if p.age >= p.life {
            commands.entity(e).despawn();
            continue;
        }
        let f = p.age / p.life;
        // Puffs billow out fast, then hang.
        tf.scale = Vec3::splat((0.8 + f.sqrt() * p.grow) * (0.8 + p.seed as f32 / 256.0 * 0.5));
        tf.rotation = cam.rotation;
        tf.translation += Vec3::new(0.5, if p.dust { 0.3 } else { 0.25 }, -0.2) * dt;
        tag.set_if_neq(puff_tag(f, p.seed, p.dust));
    }
}

fn rain(time: Res<Time>, session: Res<BattleSession>, rig: Res<CamRig>, mut q: Query<&mut Transform, With<RainDrop>>) {
    let t = &session.battle.terrain;
    let c = w3(t, rig.focus, 0.0);
    let dt = time.delta_secs();
    for mut tf in &mut q {
        tf.translation.y -= 18.0 * dt;
        tf.translation.x += 2.0 * dt;
        let rel = tf.translation - c;
        if tf.translation.y < c.y - 5.0 || rel.x.abs() > 100.0 || rel.z.abs() > 100.0 {
            tf.translation.y = c.y + 50.0 + (rel.x * 7.7).rem_euclid(15.0);
            if rel.x.abs() > 100.0 {
                tf.translation.x = c.x - rel.x.signum() * 95.0;
            }
            if rel.z.abs() > 100.0 {
                tf.translation.z = c.z - rel.z.signum() * 95.0;
            }
        }
    }
}

fn terrain_line(g: &mut Gizmos, t: &Terrain, a: Vec2, b: Vec2, col: Color) {
    let n = ((a.distance(b) / 3.0).ceil() as usize).max(1);
    let pts = (0..=n).map(|i| w3(t, a.lerp(b, i as f32 / n as f32), 0.5));
    g.linestrip(pts, col);
}

fn terrain_rect(g: &mut Gizmos, t: &Terrain, c: Vec2, size: Vec2, fwd: Vec2, col: Color) {
    let r = sim_core::math::right_of(fwd);
    let hx = r * size.x * 0.5;
    let hy = fwd * size.y * 0.5;
    let pts = [c - hx - hy, c + hx - hy, c + hx + hy, c - hx + hy, c - hx - hy];
    for w in pts.windows(2) {
        terrain_line(g, t, w[0], w[1], col);
    }
}

fn terrain_circle(g: &mut Gizmos, t: &Terrain, c: Vec2, r: f32, col: Color) {
    let n = 32;
    let pts = (0..=n).map(|i| {
        let a = i as f32 / n as f32 * std::f32::consts::TAU;
        w3(t, c + Vec2::new(a.cos(), a.sin()) * r, 0.5)
    });
    g.linestrip(pts, col);
}

fn gizmos_3d(mut g: Gizmos, session: Res<BattleSession>, selection: Res<Selection>, drag: Res<DragState>) {
    let b = &session.battle;
    let t = &b.terrain;
    if b.phase == Phase::Deployment {
        let (min, max) = b.map().deploy_zone(session.player);
        terrain_rect(&mut g, t, (min + max) * 0.5, max - min, Vec2::Y, Color::srgb(1.0, 1.0, 0.4));
    }
    for u in b.units.iter().filter(|u| u.side != session.player && u.alive > 0) {
        if !session.unit_visible(u.id) {
            if let Some(p) = b.last_seen[session.player as usize][u.id as usize] {
                terrain_circle(&mut g, t, p, 6.0, Color::srgba(1.0, 0.3, 0.3, 0.5));
            }
        }
    }
    let unit_box = |u: &Unit| {
        let def = &b.defs.defs[u.def];
        let w = u.files.min(u.alive.max(1)) as f32 * def.spacing_x + 1.0;
        let depth = formation_depth(u.files, u.alive, def) + 1.5;
        (u.centroid, Vec2::new(w, depth))
    };
    if let Some(h) = selection.hovered {
        let u = &b.units[h as usize];
        let (c, s) = unit_box(u);
        let col = if u.side == session.player { Color::srgba(1.0, 1.0, 1.0, 0.7) } else { Color::srgb(1.0, 0.3, 0.2) };
        terrain_rect(&mut g, t, c, s, u.facing, col);
    }
    for &id in &selection.units {
        let u = &b.units[id as usize];
        if u.alive == 0 {
            continue;
        }
        let (c, s) = unit_box(u);
        terrain_rect(&mut g, t, c, s, u.facing, Color::srgb(1.0, 0.9, 0.3));
        match &u.order {
            Order::Move { dest, facing, .. } => {
                let def = &b.defs.defs[u.def];
                let depth = formation_depth(u.files, u.alive, def);
                let mut prev = u.centroid;
                for &p in &u.path {
                    terrain_line(&mut g, t, prev, p, Color::srgba(0.4, 1.0, 0.4, 0.7));
                    prev = p;
                }
                terrain_rect(
                    &mut g,
                    t,
                    *dest - *facing * depth * 0.5,
                    Vec2::new(u.files as f32 * def.spacing_x, depth.max(1.0)),
                    *facing,
                    Color::srgb(0.4, 1.0, 0.4),
                );
            }
            Order::Attack { target, .. } => {
                let tu = &b.units[*target as usize];
                terrain_line(&mut g, t, u.centroid, tu.centroid, Color::srgb(1.0, 0.25, 0.2));
                terrain_circle(&mut g, t, tu.centroid, tu.radius + 2.0, Color::srgb(1.0, 0.25, 0.2));
            }
            _ => {}
        }
    }
    for p in &drag.preview {
        let u = &b.units[p.unit as usize];
        let def = &b.defs.defs[u.def];
        let depth = formation_depth(p.files, u.alive, def);
        terrain_rect(
            &mut g,
            t,
            p.dest - p.facing * depth * 0.5,
            Vec2::new(p.files as f32 * def.spacing_x, depth.max(1.0)),
            p.facing,
            Color::WHITE,
        );
        terrain_line(&mut g, t, p.dest, p.dest + p.facing * 6.0, Color::WHITE);
    }
}
