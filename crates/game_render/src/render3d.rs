//! 3D presentation of the same battle: terrain mesh, forests, water,
//! instanced soldiers with LOD and animation, projectiles, weather and
//! time-of-day lighting. Banners, smoke, traces and so on have their own files.
use crate::banner::{self, BannerMaterial, BannerPlugin};
use crate::burning;
use crate::castle;
use crate::contact::{self, ContactMap};
use crate::effects::{self, Effects};
use crate::grass::{self, GrassMaterial, GrassPlugin};
use crate::ground::{ground_material, river_alpha, GroundMaterial, GroundPlugin, GroundTextures};
use crate::meshes::*;
use crate::mist::{self, MistMaterial, MistPlugin};
use crate::nature::{self, NaturePlugin};
use crate::palette::Palette;
use crate::rain::{spawn_falling, RainMaterial, RainPlugin};
use crate::shafts::{spawn_shafts, ShaftMaterial, ShaftPlugin};
use crate::sky::{Sky, SkyMaterial, SkyPlugin};
use crate::smoke::{SmokeMaterial, SmokePlugin};
use crate::soldier_anim::{Fall, Gait, SoldierAnimPlugin, SoldierExt, SoldierMaterial};
use crate::soldier_model::{size_of, Blows, Cause, Doing, Figure, ModelMaterial, Motion, SoldierModelPlugin, SoldierModels, LEVELS};
use crate::terrain_tex::{grass_color, kind_color};
use crate::traces::{self, RelicAssets, Traces};
use crate::tuning::{follow_choice, AntiAlias, LodCounts, RenderTuning, Soldiers};
use crate::water::{spawn_water, WaterMaterial, WaterPlugin};
use bevy::anti_alias::fxaa::Fxaa;
use bevy::anti_alias::smaa::{Smaa, SmaaPreset};
use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::{NoAutoAabb, NoCpuCulling};
use bevy::camera::{Exposure, Hdr};
use bevy::core_pipeline::prepass::{DepthPrepass, NormalPrepass};
use bevy::ecs::system::SystemParam;
use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll};
use bevy::light::atmosphere::{Falloff, PhaseFunction, ScatteringMedium, ScatteringTerm};
use bevy::light::cluster::GlobalClusterSettings;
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
use game_core::plans::{self, Mark};
use game_core::session::*;
use game_core::state::*;
use sim_core::mapgen::ValueNoise;
use sim_core::*;
use std::collections::HashMap;

pub struct Render3dPlugin;

#[derive(Component, Clone)]
pub struct View3d;
#[derive(Component)]
struct Soldier3d {
    idx: usize,
    /// Level of detail, 0 the finest, and the mesh it stands for.
    lod: usize,
    mesh: SoldierMesh,
    triangles: u32,
    look: Look,
    figure: Figure,
    /// Whether he wears his model yet.
    modelled: bool,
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
    Model(Figure, usize),
}

fn mesh_for(model: Option<Figure>, level: usize) -> SoldierMesh {
    match model {
        Some(figure) => SoldierMesh::Model(figure, level),
        None if level <= 2 => SoldierMesh::Near,
        None => SoldierMesh::Far,
    }
}

/// What the land is made of.
#[derive(SystemParam)]
struct LandAssets<'w> {
    grounds: ResMut<'w, Assets<GroundMaterial>>,
    ground_textures: Res<'w, GroundTextures>,
    grasses: ResMut<'w, Assets<GrassMaterial>>,
    waters: ResMut<'w, Assets<WaterMaterial>>,
    skies: ResMut<'w, Assets<SkyMaterial>>,
    mists: ResMut<'w, Assets<MistMaterial>>,
    shafts: ResMut<'w, Assets<ShaftMaterial>>,
    rains: ResMut<'w, Assets<RainMaterial>>,
    banners: ResMut<'w, Assets<BannerMaterial>>,
    smokes: ResMut<'w, Assets<SmokeMaterial>>,
    traces: ResMut<'w, Traces>,
    effects: ResMut<'w, Effects>,
    contact: Res<'w, ContactMap>,
    tuning: Res<'w, RenderTuning>,
}

#[derive(Component)]
struct Proj3d(usize);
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
    trail_mesh: Handle<Mesh>,
    trail_mat: Handle<StandardMaterial>,
    blows: Blows,
    /// Units with something to cheer about, and until which tick.
    cheers: HashMap<UnitId, u64>,
}

impl Plugin for Render3dPlugin {
    fn build(&self, app: &mut App) {
        let in_3d = in_state(AppState::Battle).and_then(in_state(ViewMode::ThreeD));
        app.add_plugins((
            GroundPlugin,
            GrassPlugin,
            NaturePlugin,
            WaterPlugin,
            SoldierAnimPlugin,
            SoldierModelPlugin,
            SmokePlugin,
            (BannerPlugin, SkyPlugin, RainPlugin, MistPlugin, ShaftPlugin),
            crate::sky_light::SkyLightPlugin,
            crate::resolution::ResolutionPlugin,
        ))
        .init_resource::<Scene3d>()
        .init_resource::<RenderTuning>()
        .init_resource::<LodCounts>()
        .init_resource::<Traces>()
        .init_resource::<Effects>()
        .init_resource::<RelicAssets>()
        .init_resource::<burning::Blazes>()
        .init_resource::<ContactMap>()
        .add_systems(Update, (traces::gather, burning::spread).after(game_core::session::SimSet).run_if(in_state(AppState::Battle)))
        .add_systems(Startup, cluster_on_cpu)
        .add_systems(PreUpdate, follow_choice)
        .add_systems(OnExit(ViewMode::ThreeD), despawn_3d)
        .add_systems(OnExit(AppState::Battle), despawn_3d)
        .add_systems(Update, spawn_scene.run_if(in_3d.clone()))
        .add_systems(Update, crate::photo::take_picture.run_if(in_3d.clone()))
        .add_systems(Update, (camera_3d, cursor_3d).chain().in_set(CursorSet).run_if(in_3d.clone()))
        .add_systems(
            Update,
            (
                (
                    apply_tuning,
                    fit_shadows.after(CursorSet),
                    apply_quality,
                    adopt_models,
                    sync_soldiers.run_if(|t: Res<RenderTuning>| t.soldiers != Soldiers::Frozen),
                    soldier_shadows,
                    cull_on_gpu,
                )
                    .chain(),
                grass::follow_camera.after(CursorSet),
                (nature::plant_models, nature::plant_levels.after(CursorSet), nature::break_fences, burning::show).chain(),
                (banner::sync_banners.after(CursorSet), effects::move_lamps).chain(),
                sync_projectiles,
                (castle::build, castle::ladders, castle::engines, castle::shots, castle::blasts, castle::fires)
                    .chain()
                    .after(nature::plant_models)
                    .before(nature::plant_levels),
                (effects::spawn_puffs, effects::burn_houses, effects::move_puffs).chain(),
                contact::draw.after(CursorSet),
                traces::show.after(traces::gather),
                gizmos_3d.run_if(commanding),
            )
                .after(game_core::session::SimSet)
                .run_if(in_3d),
        );
    }
}

pub(crate) fn w3(t: &Terrain, p: Vec2, lift: f32) -> Vec3 {
    Vec3::new(p.x, t.height_at(p) + lift, -p.y)
}

fn despawn_3d(mut commands: Commands, q: Query<Entity, With<View3d>>, mut scene: ResMut<Scene3d>, mut traces: ResMut<Traces>) {
    for e in &q {
        commands.entity(e).despawn();
    }
    scene.spawned = false;
    scene.modelled = false;
    scene.proj_pool = 0;
    scene.cheers.clear();
    scene.blows = default();
    traces.leave_view();
}

/// Sorting a few lamps into the view is no work for the graphics card. Bevy
/// would also read their number back from it, and now and then reads rubbish,
/// asks for 4 GB to hold that many, and crashes.
fn cluster_on_cpu(clusters: Option<ResMut<GlobalClusterSettings>>) {
    if let Some(mut clusters) = clusters {
        clusters.gpu_clustering = None;
    }
}

/// How large a man is. The shader reads his number from the width, so only his
/// height can vary on its own.
fn build_of(idx: u32, mounted: bool) -> Vec3 {
    let size = size_of(idx);
    let tall = 1.0 + (hash01(idx, 21) - 0.5) * if mounted { 0.03 } else { 0.09 };
    Vec3::new(size, size * tall, size)
}

/// Stable pseudo-random number in 0..1 for cosmetic variation. The renderer
/// must never draw from the simulation's RNG.
pub(crate) fn hash01(i: u32, salt: u32) -> f32 {
    let mut h = i.wrapping_mul(0x9E37_79B1) ^ salt.wrapping_mul(0x85EB_CA77);
    h = (h ^ (h >> 15)).wrapping_mul(0x2C1B_3C6D);
    h = (h ^ (h >> 12)).wrapping_mul(0x297A_2D39);
    ((h ^ (h >> 15)) >> 8) as f32 / (1u32 << 24) as f32
}

/// Earth's atmosphere with a layer of haze near the ground. On its own the air
/// only starts to show over tens of kilometres, and the view ends after five.
fn hazy_air(time: TimeOfDay) -> ScatteringMedium {
    // Evening air is heavy, and glows around a low sun.
    let thick = if time == TimeOfDay::Dusk { 1.5 } else { 0.8 };
    let mut air = ScatteringMedium::earth(1024, 256);
    air.terms.push(ScatteringTerm {
        absorption: Vec3::ZERO,
        scattering: Vec3::new(6.0e-5, 6.6e-5, 7.6e-5) * thick,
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
    sun_dir: Vec3,
    sun_color: Color,
    illuminance: f32,
    /// Gun smoke on the sunlit and shaded side. Final colours: smoke isn't lit
    /// by the scene, so it has to be told how dark it is.
    smoke: (Color, Color),
    /// Light in the shade, from the sky and off the ground.
    ambient_color: Color,
    ambient: f32,
    /// Share of the sky's own light, where there is an atmosphere.
    sky_light: f32,
    ev100: f32,
    temperature: f32,
    saturation: f32,
    /// In the midtones, and in shadows and highlights. Those two must be alike:
    /// between shadows and midtones Bevy mixes in the highlights by mistake,
    /// which would draw a line around everything dark.
    contrast: [f32; 2],
}

impl Lighting {
    fn of(time: TimeOfDay, weather: Weather) -> Lighting {
        use bevy::light::light_consts::lux;
        let clear = weather == Weather::Clear;
        let atmosphere = clear && time != TimeOfDay::Night;
        let shade = if time == TimeOfDay::Dusk { 1150.0 } else { 4800.0 };
        let (sun_color, illuminance, ambient) = match time {
            // The atmosphere tints and dims raw sunlight itself. Its own light in
            // the shade is weakened, see `sky_light`; this lifts what would be black.
            TimeOfDay::Day if atmosphere => (Color::srgb(1.0, 0.975, 0.92), lux::RAW_SUNLIGHT, shade),
            _ if atmosphere => (Color::WHITE, lux::RAW_SUNLIGHT, shade),
            // Under rain clouds it is dim, and what light there is comes from one side.
            TimeOfDay::Day if weather == Weather::Rain => (Color::srgb(0.90, 0.96, 1.0), 6200.0, 350.0),
            TimeOfDay::Day => (Color::srgb(1.0, 0.97, 0.9), 11500.0, 560.0),
            TimeOfDay::Dusk => (Color::srgb(1.0, 0.65, 0.4), 3500.0, 420.0),
            TimeOfDay::Night => (Color::srgb(0.6, 0.7, 1.0), 1500.0, 260.0),
        };
        Lighting {
            atmosphere,
            sun_dir: match time {
                TimeOfDay::Dusk => Vec3::new(-1.0, -0.2, -0.3),
                // Low enough for shadows longer than men are tall.
                TimeOfDay::Day if clear => Vec3::new(-0.65, -0.50, -0.45),
                // The moon, or where clouds are brightest.
                _ => Vec3::new(-0.6, -0.75, -0.4),
            },
            smoke: match (time, clear) {
                (TimeOfDay::Day, true) => (Color::srgb(0.95, 0.94, 0.91), Color::srgb(0.6, 0.64, 0.7)),
                (TimeOfDay::Day, false) if weather == Weather::Rain => (Color::srgb(0.60, 0.62, 0.64), Color::srgb(0.44, 0.47, 0.50)),
                (TimeOfDay::Day, false) => (Color::srgb(0.76, 0.77, 0.78), Color::srgb(0.6, 0.62, 0.65)),
                (TimeOfDay::Dusk, _) => (Color::srgb(0.86, 0.72, 0.56), Color::srgb(0.4, 0.38, 0.4)),
                (TimeOfDay::Night, _) => (Color::srgb(0.27, 0.31, 0.39), Color::srgb(0.13, 0.16, 0.22)),
            },
            sun_color,
            ambient_color: match time {
                // Blue against the warm sun, or nothing tells shade from dark paint.
                TimeOfDay::Day if clear => Color::srgb(0.78, 0.90, 1.05),
                TimeOfDay::Day => Color::srgb(0.92, 0.95, 0.93),
                TimeOfDay::Dusk => Color::srgb(0.82, 0.80, 1.0),
                TimeOfDay::Night => Color::srgb(0.70, 0.80, 1.0),
            },
            illuminance: if clear { illuminance } else { illuminance * 0.45 },
            ambient,
            sky_light: if time == TimeOfDay::Dusk { 0.8 } else { 0.55 },
            ev100: match time {
                _ if !atmosphere => Exposure::EV100_BLENDER,
                TimeOfDay::Dusk => 12.0,
                _ => 12.95,
            },
            temperature: match time {
                TimeOfDay::Dusk if clear => 0.015,
                _ => 0.0,
            },
            saturation: match (clear, time) {
                // Contrast adds enough of its own.
                (true, TimeOfDay::Day) => 1.0,
                (true, _) => 1.05,
                _ => 0.80,
            },
            // It pivots on mid-grey, so in the shadows it would crush woods and dim
            // scenes to black.
            contrast: match time {
                TimeOfDay::Day if clear => [1.15, 1.03],
                TimeOfDay::Day => [1.10, 1.01],
                TimeOfDay::Dusk if clear => [1.14, 1.01],
                _ => [1.08, 1.0],
            },
        }
    }

    fn grading(&self) -> ColorGrading {
        let [midtones, ends] = self.contrast.map(|contrast| ColorGradingSection { contrast, ..default() });
        ColorGrading {
            global: ColorGradingGlobal { temperature: self.temperature, post_saturation: self.saturation, ..default() },
            shadows: ends,
            midtones,
            highlights: ends,
        }
    }
}

/// `t` is the land with its folds, `bare` the same without them. The vertex colour is the grass tint, with the river distance in its alpha;
/// the ground shader paints everything else.
fn terrain_mesh(map: &MapDef, t: &Terrain, bare: &Terrain) -> Mesh {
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
            // Folds are low; light them as if they were twice as steep.
            let g = t.gradient_at(p);
            let g = g + (g - bare.gradient_at(p));
            nor.push(Vec3::new(-g.x, 1.0, g.y).normalize().to_array());
            let q = Vec2::new(p.x.min(t.width() - 0.1), p.y.min(t.depth() - 0.1));
            // Hollows see less of the sky, and are damp.
            let hollow = 1.0 + (0.30 * (h - bare.vertex_h(ix, iy))).clamp(-0.34, 0.16);
            let [r, g, b, _] = lin(grass_color(t, &noise, q)).map(|c| c * hollow);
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

/// Mean height of the map's edge: that of the plain around it.
pub(crate) fn plain_level(t: &Terrain) -> f32 {
    let (cols, rows) = (t.cols, t.rows);
    let sides = (0..rows).map(|y| t.vertex_h(0, y + 1) + t.vertex_h(cols, y));
    let ends = (0..cols).map(|x| t.vertex_h(x, 0) + t.vertex_h(x + 1, rows));
    (sides.sum::<f32>() + ends.sum::<f32>()) / (2 * (cols + rows)) as f32
}

/// Height of the land at a point outside the map, up to where the hills start.
/// `level` is `plain_level`. As in `Outland`.
pub(crate) fn height_outside(t: &Terrain, level: f32, p: Vec2) -> f32 {
    let half = Vec2::new(t.width(), t.depth()) * 0.5;
    let from_mid = p - half;
    let edge = half + from_mid / (from_mid.abs() / half).max_element().max(1.0);
    t.height_at(t.clamp_inside(edge)).lerp(level, (p.distance(edge) / 250.0).min(1.0))
}

/// Land around the battlefield, so the view ends in hazy hills instead of at
/// the map edge: rings of vertices around the map, ever further apart.
pub(crate) struct Outland<'a> {
    t: &'a Terrain,
    edge: Vec<(usize, usize)>,
    level: f32,
    noise: ValueNoise,
}

impl<'a> Outland<'a> {
    const RINGS: usize = 60;

    pub fn new(t: &'a Terrain) -> Self {
        let (cols, rows) = (t.cols, t.rows);
        let edge = (0..cols)
            .map(|x| (x, 0))
            .chain((0..rows).map(|y| (cols, y)))
            .chain((1..=cols).rev().map(|x| (x, rows)))
            .chain((1..=rows).rev().map(|y| (0, y)))
            .collect();
        Outland { t, edge, level: plain_level(t), noise: ValueNoise::new(1603) }
    }

    /// Metres from the map's edge of the ring `k`.
    fn distance(k: f32) -> f32 {
        SURROUNDINGS * (k / (Self::RINGS - 1) as f32).powf(2.2)
    }

    /// A vertex in world space, and how densely wooded it is there, 0 to 1.
    fn vertex(&self, i: usize, k: usize) -> (Vec3, f32) {
        let (x, y) = self.edge[i % self.edge.len()];
        let p = Vec2::new(x as f32 * self.t.cell, y as f32 * self.t.cell);
        let mid = Vec2::new(self.t.width(), self.t.depth()) * 0.5;
        let dist = Self::distance(k as f32);
        let q = p + (p - mid).normalize() * dist;
        // A gentle slope from the map's edge to the average level.
        let plain = self.t.vertex_h(x, y).lerp(self.level, (dist / 250.0).min(1.0));
        let hill = hill_height(&self.noise, q, dist);
        // Woods cover the hills, and stand here and there in the plain.
        let wild = self.noise.fbm(q / 420.0 + 70.0, 3) * 0.34 + self.noise.noise(q / 110.0) * 0.10;
        let woods = ((hill * 0.0021 + wild - 0.055) / 0.13).clamp(0.0, 1.0) * ((dist - 60.0) / 90.0).clamp(0.0, 1.0);
        (Vec3::new(q.x, plain + hill, -q.y), woods)
    }

    /// The surface at a share `around` of the way round the map and `dist`
    /// metres out, as `vertex` gives it.
    pub fn at(&self, around: f32, dist: f32) -> (Vec3, f32) {
        let i = around.fract() * self.edge.len() as f32;
        let ring = (dist / SURROUNDINGS).powf(1.0 / 2.2) * (Self::RINGS - 1) as f32;
        let k = ring.min((Self::RINGS - 2) as f32).floor();
        let (u, v) = (i.fract(), ((dist - Self::distance(k)) / (Self::distance(k + 1.0) - Self::distance(k))).clamp(0.0, 1.0));
        let [a, b, c, d] = [(0, 0), (0, 1), (1, 1), (1, 0)].map(|(di, dk)| self.vertex(i as usize + di, k as usize + dk));
        // On the same two triangles as the mesh.
        let [wa, wb, wc, wd] = if v > u { [1.0 - v, v - u, u, 0.0] } else { [1.0 - u, 0.0, v, u - v] };
        (a.0 * wa + b.0 * wb + c.0 * wc + d.0 * wd, a.1 * wa + b.1 * wb + c.1 * wc + d.1 * wd)
    }

    /// Slightly darker than the map, to keep its border readable.
    fn mesh(&self) -> Mesh {
        let g = kind_color(TerrainKind::Grass);
        let [r, g, b, _] = lin([g[0] * 0.92, g[1] * 0.92, g[2] * 0.92]);
        let (mut pos, mut col, mut idx) = (vec![], vec![], vec![]);
        for i in 0..self.edge.len() {
            for k in 0..Self::RINGS {
                let (p, woods) = self.vertex(i, k);
                pos.push(p.to_array());
                // On the map alpha is the river distance. Out here there is none, and
                // low values, which mean "far from it", tell the shader about woods.
                col.push([r, g, b, woods * 0.3]);
            }
        }
        let (n, rings) = (self.edge.len() as u32, Self::RINGS as u32);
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
}

fn team_rgb(session: &BattleSession, side: u8) -> [f32; 3] {
    dyed(session.battle.setup.armies[side as usize].color)
}

/// A clan's colour as dyed cloth has it: less pure than on the map and in the
/// interface, where it only has to stand out.
pub(crate) fn dyed(color: [f32; 3]) -> [f32; 3] {
    let grey = color[0] * 0.2126 + color[1] * 0.7152 + color[2] * 0.0722;
    color.map(|c| (c + (grey - c) * 0.16) * 0.95)
}

fn spawn_scene(
    mut commands: Commands,
    mut scene: ResMut<Scene3d>,
    session: Res<BattleSession>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut land: LandAssets,
    mut soldiers: ResMut<Assets<SoldierMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut media: ResMut<Assets<ScatteringMedium>>,
    rig: Res<CamRig>,
) {
    if scene.spawned {
        return;
    }
    scene.spawned = true;
    let b = &session.battle;
    let t = &session.land.shape;
    let sky = Sky::of(b.setup.time_of_day, b.setup.weather);
    let ss = DespawnOnExit(AppState::Battle);
    let look = Lighting::of(b.setup.time_of_day, b.setup.weather);
    let mut cam = commands.spawn((
        Camera3d::default(),
        Camera { clear_color: ClearColorConfig::Custom(sky.horizon), ..default() },
        Projection::Perspective(PerspectiveProjection { far: 6000.0, ..default() }),
        Transform::from_translation(w3(t, rig.focus, 150.0)).looking_at(w3(t, rig.focus, 0.0) + Vec3::Z, Vec3::Y),
        // `apply_quality` may add ambient occlusion and bloom.
        (Hdr, Msaa::Off, SMAA),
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
            // At its full strength it fills the shade until nothing stands out.
            AtmosphereEnvironmentMapLight { intensity: look.sky_light, size: UVec2::splat(64), ..default() },
        ));
        commands.spawn((Atmosphere::earth(media.add(hazy_air(b.setup.time_of_day))), View3d, ss.clone()));
    } else {
        cam.insert(sky.fog(b.setup.weather));
    }
    commands.insert_resource(GlobalAmbientLight { color: look.ambient_color, brightness: look.ambient, ..default() });
    commands.spawn((
        DirectionalLight { illuminance: look.illuminance, color: look.sun_color, shadow_maps_enabled: true, ..default() },
        shadow_cascades(&land.tuning, HIGH_UP),
        Transform::default().looking_to(look.sun_dir, Vec3::Y),
        View3d,
        ss.clone(),
    ));

    let wetness = wetness(b);
    let palette = Palette::of(&b.setup.map);
    let ground = ground_material(
        &b.setup.map,
        &session.land,
        &palette,
        &sky,
        mist::Valley::of(&b.setup, t, &sky),
        wetness,
        &land.ground_textures,
        land.traces.image(b, &mut images),
        land.contact.0.clone(),
        &mut images,
    );
    let noise = ground.extension.noise.clone();
    let corners = images.add(grass::corner_image(t));
    grass::spawn_grass(&mut commands, t, &ground.extension, &palette, &mut meshes, &mut land.grasses, &corners);
    sky.spawn(&mut commands, look.atmosphere, look.sun_dir, &noise, &mut meshes, &mut land.skies);
    let ground_mat = land.grounds.add(ground);
    commands.spawn((Mesh3d(meshes.add(terrain_mesh(&b.setup.map, t, &b.terrain))), MeshMaterial3d(ground_mat.clone()), View3d, ss.clone()));
    commands.spawn((Mesh3d(meshes.add(Outland::new(t).mesh())), MeshMaterial3d(ground_mat), NotShadowCaster, View3d, ss.clone()));
    spawn_water(&mut commands, &b.setup.map, t, &sky, wetness, &noise, &mut meshes, &mut land.waters);
    mist::spawn_mist(&mut commands, &b.setup, t, &sky, &noise, &mut meshes, &mut land.mists);
    spawn_shafts(&mut commands, &b.setup, t, look.sun_dir, &mut meshes, &mut land.shafts);
    nature::spawn_box_trees(&mut commands, &b.setup.map, t, &mut meshes, &mut mats);

    // Soldiers.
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
        // The box soldiers know no bodyguards.
        let guard = !s.is_general && Kind::of(def.class, None) == Kind::General;
        let figure = if guard { Figure::Hatamoto } else { Figure::of(kind, def.id.ends_with("_samurai")) };
        let look = (s.side, kind, (hash01(i as u32, 1) * VARIANTS as f32) as usize);
        let (mesh, triangles) = scene.soldiers[&(SoldierMesh::Far, look)].clone();
        commands.spawn((
            Mesh3d(mesh),
            MeshMaterial3d(soldier_mat.clone()),
            MeshTag::default(),
            // sync_soldiers only writes position and rotation, so the height stays.
            Transform::from_translation(w3(t, s.pos, 0.0)).with_scale(build_of(i as u32, kind.mounted())),
            Soldier3d {
                idx: i,
                lod: LEVELS - 1,
                mesh: SoldierMesh::Far,
                triangles,
                look,
                figure,
                modelled: false,
                gait: Gait::new(hash01(i as u32, 4)),
                motion: Motion::new(i as u32, s.side, look.2),
            },
            View3d,
            ss.clone(),
        ));
    }
    banner::spawn_banners(&mut commands, &session, &mut meshes, &mut land.banners, &mut images);
    // Projectile / effect assets.
    scene.arrow_mesh = meshes.add(traces::arrow_mesh());
    scene.trail_mesh = meshes.add(trail_mesh());
    scene.bullet_mesh = meshes.add(Cuboid::new(0.08, 0.08, 1.6));
    scene.arrow_mat = mats.add(traces::relic_material());
    // Air shimmering behind a missile; without it arrows are lost in the distance.
    let air = if b.setup.time_of_day == TimeOfDay::Night { 0.35 } else { 0.95 };
    scene.trail_mat = mats.add(StandardMaterial {
        base_color: Color::linear_rgba(air, air, air, 0.34),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        cull_mode: None,
        ..default()
    });
    scene.bullet_mat = mats.add(StandardMaterial {
        // Unlit materials ignore `emissive`; this is brighter than any sunlit thing.
        base_color: Color::linear_rgb(6.0, 3.8, 1.2),
        unlit: true,
        ..default()
    });
    let smoke = land.smokes.add(SmokeMaterial {
        lit: look.smoke.0.into(),
        shade: look.smoke.1.into(),
        sun: (-look.sun_dir.normalize()).extend(0.0),
        noise,
    });
    land.effects.begin(smoke, &mut meshes);
    effects::spawn_lamps(&mut commands, b.setup.time_of_day);
    let (season, weather) = (b.setup.map.season, b.setup.weather);
    spawn_falling(&mut commands, t, season, weather, b.setup.time_of_day, &corners, &mut meshes, &mut land.rains);
}

/// 1 in the rain. Snow stays dry.
fn wetness(b: &Battle) -> f32 {
    let setup = &b.setup;
    if setup.weather == Weather::Rain && !setup.map.season.snows(setup.weather) {
        1.0
    } else {
        0.0
    }
}

/// Five metres of thin air behind a missile that flies along -z, fading out.
fn trail_mesh() -> Mesh {
    let (mut pos, mut col, mut idx) = (vec![], vec![], vec![]);
    for side in [Vec3::X, Vec3::Y] {
        let base = pos.len() as u32;
        for (z, half, alpha) in [(0.4, 0.016, 1.0), (5.0, 0.004, 0.0)] {
            for s in [-half, half] {
                pos.push((side * s + Vec3::Z * z).to_array());
                col.push([1.0, 1.0, 1.0, alpha]);
            }
        }
        idx.extend([0, 1, 3, 0, 3, 2].map(|k| base + k));
    }
    let n = pos.len();
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; n])
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, col)
        .with_inserted_indices(Indices::U32(idx))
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
    photo: Res<PhotoMode>,
    intro: Res<Intro>,
    mut q: Query<&mut Transform, With<MainCam>>,
) {
    let dt = time.delta_secs();
    let t = &session.land.shape;
    // A photographer may lie on the ground, and go right up to a face.
    let ((low, high), (near, far), above) = if photo.on { ((-0.35, 1.5), (1.5, 900.0), 0.35) } else { (CamRig::PITCH, CamRig::DIST, 3.0) };
    if !egui.wants_any_keyboard_input() && !intro.running() {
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
        let speed = (rig.dist * 1.2).max(if photo.on { 3.0 } else { 25.0 });
        rig.focus += (fwd * f + right * r) * speed * dt;
        if keys.pressed(KeyCode::KeyQ) {
            rig.yaw -= 1.5 * dt;
        }
        if keys.pressed(KeyCode::KeyE) {
            rig.yaw += 1.5 * dt;
        }
        if keys.pressed(KeyCode::KeyZ) {
            rig.pitch = (rig.pitch + 0.8 * dt).min(high);
        }
        if keys.pressed(KeyCode::KeyX) {
            rig.pitch = (rig.pitch - 0.8 * dt).max(low);
        }
        if photo.on {
            let rise = keys.pressed(KeyCode::KeyR) as i32 - keys.pressed(KeyCode::KeyF) as i32;
            rig.lift = (rig.lift + rise as f32 * (rig.dist * 0.4).max(1.0) * dt).clamp(-1.3, 60.0);
        }
    }
    if mouse.pressed(MouseButton::Middle) {
        rig.yaw += motion.delta.x * 0.005;
        rig.pitch = (rig.pitch + motion.delta.y * 0.004).clamp(low, high);
    }
    if !egui.wants_any_pointer_input() && scroll.delta.y != 0.0 {
        rig.dist = (rig.dist * (1.0 - scroll.delta.y.clamp(-5.0, 5.0) * 0.1)).clamp(near, far);
    }
    rig.focus = rig.focus.clamp(Vec2::ZERO, Vec2::new(t.width(), t.depth()));
    let focus3 = w3(t, rig.focus, 1.5 + rig.lift);
    let back = -Vec2::new(rig.yaw.sin(), rig.yaw.cos());
    let horiz = back * rig.dist * rig.pitch.cos();
    let cam_xy = rig.focus + horiz;
    let mut y = focus3.y + rig.dist * rig.pitch.sin();
    y = y.max(t.height_at(t.clamp_inside(cam_xy)) + above);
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
    let t = &session.land.shape;
    let below = |p: Vec3| {
        let at = Vec2::new(p.x, -p.z);
        p.y <= t.height_at(at) + castle::overhead(&session.battle, at)
    };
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
    mut scene: ResMut<Scene3d>,
    time: Res<Time>,
    cams: Query<&GlobalTransform, With<MainCam>>,
    tuning: Res<RenderTuning>,
    models: Res<SoldierModels>,
    mut counts: ResMut<LodCounts>,
    mut odd: Local<bool>,
    mut last_dt: Local<f32>,
    mut q: Query<(&mut Soldier3d, &mut Transform, &mut Visibility, &mut Mesh3d, &mut MeshTag)>,
) {
    let b = &session.battle;
    let t = &session.land.shape;
    let cam = cams.single().map(|g| g.translation()).unwrap_or(Vec3::ZERO);
    let dt = time.delta_secs();
    // The simulation's timers step at its tick rate; carry them between ticks.
    let since_tick = clock.alpha * DT;
    (counts.soldiers, counts.triangles) = Default::default();
    // Models move at the battle's pace, whatever its speed.
    let battle_dt = if clock.paused { 0.0 } else { dt * clock.speed };
    // What has passed since those with every other frame off last moved.
    let both_dt = (dt + *last_dt, battle_dt + if clock.paused { 0.0 } else { *last_dt * clock.speed });
    *last_dt = dt;
    let strides = Figure::ALL.map(|f| models.strides(f));
    scene.blows.follow(b);
    *odd = !*odd;
    note_cheers(&session, &mut scene.cheers);
    for (mut s3, mut tf, mut vis, mut mesh, mut tag) in &mut q {
        let s = &b.soldiers[s3.idx];
        if tuning.soldiers == Soldiers::Hidden || s.state == SoldierState::Escaped || (s.alive() && !session.unit_visible(s.unit)) {
            vis.set_if_neq(Visibility::Hidden);
            continue;
        }
        // Bevy sends whatever changes to the graphics card, one by one. Far away
        // a man moves by less than a pixel a frame, so half of them take turns.
        let dressed = matches!(s3.mesh, SoldierMesh::Model(..)) == s3.modelled;
        let spare = tuning.half_rate && s3.lod == LEVELS - 1 && dressed && *vis == Visibility::Inherited;
        if spare && s3.idx.is_multiple_of(2) == *odd {
            counts.soldiers[LEVELS - 1] += 1;
            counts.triangles += s3.triangles as u64;
            continue;
        }
        let (dt, battle_dt) = if spare { both_dt } else { (dt, battle_dt) };
        vis.set_if_neq(Visibility::Inherited);
        let p = clock.soldier_pos(&session.battle, s3.idx);
        let dir = Vec3::new(s.facing.x, 0.0, -s.facing.y);
        let mut rot = Transform::IDENTITY.looking_to(dir, Vec3::Y).rotation;
        let mounted = s3.look.1.mounted();
        let pos;
        // Off a wall: how long he has been falling, or since he hit the ground.
        let drop = s.fall.map(|f| (f, (b.tick.saturating_sub(f.tick)) as f32 * DT + since_tick));
        let falling = drop.filter(|(f, age)| *age < f.time());
        if s.alive() || falling.is_some() {
            let face = castle::at_the_face(&b.terrain, p);
            pos = match (falling, face) {
                (Some((f, age)), _) => {
                    let at = f.from.lerp(s.pos, age / f.time());
                    let low = t.height_at(s.pos);
                    Vec3::new(at.x, low + f.height - 0.5 * GRAVITY * age * age, -at.y)
                }
                // Clear of the stones.
                (_, Some((ahead, _))) => w3(t, p, 0.0) + Vec3::new(-ahead.x, 0.15, ahead.y) * 0.35,
                _ => w3(t, p, 0.0),
            };
            if let Some((ahead, _)) = face.filter(|_| falling.is_none()) {
                rot = tf
                    .rotation
                    .slerp(Transform::IDENTITY.looking_to(Vec3::new(ahead.x, 0.0, -ahead.y), Vec3::Y).rotation, (dt * 8.0).min(1.0));
            }
            // Nobody stands perfectly square in the ranks.
            rot *= if face.is_none() { Quat::from_rotation_y((hash01(s3.idx as u32, 3) - 0.5) * 0.24) } else { Quat::IDENTITY };
            // Jumps (spawning, coming back into view) are not steps.
            let moved = Vec2::new(tf.translation.x, tf.translation.z).distance(Vec2::new(pos.x, pos.z));
            let (moved, speed) = (if moved < 3.0 { moved } else { 0.0 }, s.vel.length());
            let (attack, fire) = (s.attack_anim - since_tick, s.fire_anim - since_tick);
            tag.set_if_neq(if s3.modelled {
                let u = &b.units[s.unit as usize];
                let fighting = s.target.is_some() || u.in_melee;
                let doing = Doing {
                    moved,
                    speed,
                    attack,
                    fire,
                    reload: s.reload - since_tick,
                    hp: s.hp,
                    fighting,
                    swing: scene.blows.swing(s3.idx),
                    struck: scene.blows.at(b, s3.idx, since_tick),
                    stun: s.stun - since_tick,
                    routing: u.is_routing(),
                    cheering: scene.cheers.get(&s.unit).is_some_and(|&until| b.tick < until),
                    now: b.time_s() + since_tick,
                    climbed: face.map(|f| f.1),
                    falling: falling.map(|(f, age)| age / f.time()),
                    hauling: hauling(b, u),
                };
                let strides = strides[s3.figure as usize];
                s3.motion.advance(doing, strides, battle_dt)
            } else {
                s3.gait.advance(moved, speed, mounted, dt);
                s3.gait.tag(attack, fire, mounted)
            });
        } else if if s3.modelled { Motion::is_settled(&tag) } else { Fall::is_settled(&tag) } {
            pos = tf.translation;
            rot = tf.rotation;
        } else {
            let age = b.tick.saturating_sub(s.died_at) as f32 * DT + since_tick;
            // Whom the fall killed lies down when he lands.
            let age = (age - s.fall.filter(|f| f.tick == s.died_at).map_or(0.0, |f| f.time())).max(0.0);
            let (p, height) = s.body(age);
            if let Some(away) = s.thrown.try_normalize() {
                // He flies on his back, so a man hit from behind is spun round.
                let back = Transform::IDENTITY.looking_to(Vec3::new(-away.x, 0.0, away.y), Vec3::Y).rotation;
                rot = rot.slerp(back, (age / 0.15).min(1.0));
            }
            // Lie along the slope, not level with the horizon.
            let slope =
                Vec3::new(t.height_at(p - Vec2::X) - t.height_at(p + Vec2::X), 2.0, t.height_at(p + Vec2::Y) - t.height_at(p - Vec2::Y));
            let slope = Quat::from_rotation_arc(Vec3::Y, slope.normalize());
            let fall = Fall::new(s3.idx as u32, age, mounted);
            if s3.modelled {
                // The clip does the falling.
                let struck = scene.blows.at(b, s3.idx, since_tick);
                let cause = match () {
                    _ if s.thrown != Vec2::ZERO => Cause::Thrown,
                    _ if s.stun > 0.6 => Cause::Charge,
                    _ if struck.is_some() || b.units[s.unit as usize].in_melee => Cause::Blow,
                    _ => Cause::Shot,
                };
                tag.set_if_neq(s3.motion.die(cause, struck, age, battle_dt));
                pos = w3(t, p, height);
                rot = Quat::IDENTITY.slerp(slope, fall.tilt()) * rot * fall.turn();
            } else {
                tag.set_if_neq(fall.tag());
                pos = w3(t, p, fall.lift() + height);
                rot = Quat::IDENTITY.slerp(slope, fall.tilt()) * rot * fall.rotation();
            }
        }
        // Leave the standing and the fallen untouched: Bevy re-uploads whatever changes.
        let scale = tf.scale;
        tf.set_if_neq(Transform { translation: pos, rotation: rot, scale });
        // LOD swap with hysteresis.
        let d = cam.distance(pos);
        s3.lod = tuning.lods.level(d, s3.lod);
        let want = mesh_for(s3.modelled.then_some(s3.figure), s3.lod);
        if want != s3.mesh {
            s3.mesh = want;
            // The model is the same for everyone of his kind.
            let look = if s3.modelled { ANY_LOOK } else { s3.look };
            (mesh.0, s3.triangles) = scene.soldiers[&(want, look)].clone();
        }
        counts.soldiers[s3.lod] += 1;
        counts.triangles += s3.triangles as u64;
    }
}

/// Whether a unit is busy with a ram or with the ropes of its mangonels.
fn hauling(b: &Battle, u: &Unit) -> bool {
    let Order::Assault { piece, .. } = u.order else { return false };
    let gate = || b.terrain.castle.as_ref().is_some_and(|c| c.pieces[piece as usize].kind == PieceKind::Gate);
    !u.marching
        && !u.in_melee
        && match &b.def_of(u.id).engine {
            Some(e) => e.kind == EngineKind::Mangonel && u.engines.iter().any(|g| g.reload > 0.0 && g.fired > 3.0),
            None => b.def_of(u.id).missile.is_none() && gate(),
        }
}

/// Men cheer when their own rally or win, and when enemies nearby run.
fn note_cheers(session: &BattleSession, cheers: &mut HashMap<UnitId, u64>) {
    const NEAR: f32 = 90.0;
    let b = &session.battle;
    let until = b.tick + (4.0 / DT) as u64;
    for e in &session.frame_events {
        match *e {
            BattleEvent::Routed { unit } | BattleEvent::Shattered { unit } => {
                let beaten = &b.units[unit as usize];
                let near = |u: &&Unit| u.side != beaten.side && !u.is_routing() && u.centroid.distance(beaten.centroid) < NEAR;
                cheers.extend(b.units.iter().filter(near).map(|u| (u.id, until)));
            }
            BattleEvent::Rallied { unit } | BattleEvent::RallyCry { unit } => {
                cheers.insert(unit, until);
            }
            BattleEvent::BattleEnded { winner: Some(side) } => {
                cheers.extend(b.units.iter().filter(|u| u.side == side && !u.is_routing()).map(|u| (u.id, u64::MAX)));
            }
            _ => {}
        }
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
    contact: Res<ContactMap>,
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
    let wetness = wetness(&session.battle);
    let capes = session.battle.setup.weather == Weather::Rain;
    let mut dress = HashMap::new();
    for figure in Figure::ALL {
        for level in 0..LEVELS {
            let handle = models.mesh(figure, level).clone();
            let triangles = meshes.get(&handle).map_or(0, triangles);
            scene.soldiers.insert((SoldierMesh::Model(figure, level), ANY_LOOK), (handle, triangles));
        }
        dress.extend(models.material(figure, clans, wetness, capes, &contact.0).map(|m| (figure, materials.add(m))));
    }
    for (e, mut s) in &mut q {
        let Some(material) = dress.get(&s.figure) else { continue };
        s.modelled = true;
        commands.entity(e).remove::<MeshMaterial3d<SoldierMaterial>>().insert((
            MeshMaterial3d(material.clone()),
            NoAutoAabb,
            s.figure.bounds(),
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

/// Metres above the ground from which shadows reach all the way.
const HIGH_UP: f32 = 60.0;

/// Down among the men the nearest shadow map covers only them, and so is
/// sharp, and what is far away is too low on the horizon for its shadow to
/// show. From high up everything is far. `height`: of the camera, in metres.
fn shadow_cascades(tuning: &RenderTuning, height: f32) -> CascadeShadowConfig {
    let high = (height / HIGH_UP).clamp(0.0, 1.0);
    CascadeShadowConfigBuilder {
        maximum_distance: tuning.shadow_distance * (0.58 + 0.42 * high),
        first_cascade_far_bound: 24.0 + 36.0 * high,
        num_cascades: tuning.cascades,
        ..default()
    }
    .build()
}

/// The lesser presets overlook most edges: they compare linear light, in which
/// dark colours hardly differ. This one costs no more that could be measured.
const SMAA: Smaa = Smaa { preset: SmaaPreset::Ultra };

/// Applies `RenderTuning` when the player or `--render-bench` changes it.
fn apply_tuning(
    tuning: Res<RenderTuning>,
    mut commands: Commands,
    cams: Query<Entity, With<MainCam>>,
    mut suns: Query<&mut DirectionalLight>,
) {
    if !tuning.is_changed() {
        return;
    }
    for cam in &cams {
        let mut cam = commands.entity(cam);
        cam.remove::<(Smaa, Fxaa)>().insert(if tuning.anti_alias == AntiAlias::Msaa { Msaa::Sample4 } else { Msaa::Off });
        match tuning.anti_alias {
            AntiAlias::Smaa => drop(cam.insert(SMAA)),
            AntiAlias::Fxaa => drop(cam.insert(Fxaa::default())),
            AntiAlias::None | AntiAlias::Msaa => {}
        }
    }
    for mut sun in &mut suns {
        sun.shadow_maps_enabled = tuning.shadow_distance > 0.0;
    }
}

/// Fits the shadow maps to the height of the camera. In steps, because the
/// edges of all shadows crawl whenever the maps change.
fn fit_shadows(
    tuning: Res<RenderTuning>,
    session: Res<BattleSession>,
    cam: Single<&GlobalTransform, With<MainCam>>,
    mut suns: Query<(Ref<DirectionalLight>, &mut CascadeShadowConfig)>,
    mut fitted: Local<f32>,
) {
    let t = &session.land.shape;
    let eye = cam.translation();
    let height = (eye.y - t.height_at(t.clamp_inside(Vec2::new(eye.x, -eye.z)))).clamp(4.0, HIGH_UP);
    let far_off = height > *fitted * 1.3 || height < *fitted / 1.3;
    for (sun, mut cascades) in &mut suns {
        if tuning.shadow_distance > 0.0 && (far_off || tuning.is_changed() || sun.is_added()) {
            *fitted = height;
            *cascades = shadow_cascades(&tuning, height);
        }
    }
}

/// Adds and removes what the player chose under Graphics. Everything carries
/// its own shading without them.
fn apply_quality(
    want: Res<RenderTuning>,
    mut commands: Commands,
    cams: Query<(Entity, Has<Bloom>, Has<ScreenSpaceAmbientOcclusion>), With<MainCam>>,
) {
    for (cam, bloom, occlusion) in &cams {
        let mut cam = commands.entity(cam);
        if want.bloom && !bloom {
            // Half the usual size: the glow is a blur anyway, and this is cheaper.
            cam.insert(Bloom { intensity: 0.12, max_mip_dimension: 256, ..Bloom::NATURAL });
        } else if !want.bloom && bloom {
            cam.remove::<Bloom>();
        }
        if want.occlusion && !occlusion {
            let quality_level = ScreenSpaceAmbientOcclusionQualityLevel::Low;
            cam.insert(ScreenSpaceAmbientOcclusion { quality_level, radius: 0.9, ..default() });
        } else if !want.occlusion && occlusion {
            cam.remove::<(ScreenSpaceAmbientOcclusion, DepthPrepass, NormalPrepass)>();
        }
    }
}

/// What there are thousands of.
type Numerous = Or<(With<Soldier3d>, With<nature::Planted>)>;

/// Bevy looks for what is in view twice: here for every object, camera and
/// shadow map, and then once more on the graphics card. With this many objects
/// the first costs more than it saves.
fn cull_on_gpu(
    tuning: Res<RenderTuning>,
    mut commands: Commands,
    cpu: Query<Entity, (Numerous, Without<NoCpuCulling>)>,
    gpu: Query<Entity, With<NoCpuCulling>>,
) {
    if tuning.gpu_culling {
        for e in &cpu {
            commands.entity(e).insert(NoCpuCulling);
        }
    } else {
        for e in &gpu {
            commands.entity(e).remove::<NoCpuCulling>();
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

fn sync_projectiles(
    mut commands: Commands,
    session: Res<BattleSession>,
    mut scene: ResMut<Scene3d>,
    mut q: Query<(&Proj3d, &mut Transform, &mut Visibility, &mut Mesh3d, &mut MeshMaterial3d<StandardMaterial>)>,
) {
    let projs = &session.battle.projectiles;
    while scene.proj_pool < projs.len() {
        let trail = (Mesh3d(scene.trail_mesh.clone()), MeshMaterial3d(scene.trail_mat.clone()), NotShadowCaster);
        commands.spawn((
            Mesh3d(scene.arrow_mesh.clone()),
            MeshMaterial3d(scene.arrow_mat.clone()),
            Transform::default(),
            Visibility::Hidden,
            NotShadowCaster,
            Proj3d(scene.proj_pool),
            children![trail],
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
            MissileKind::Arrow if p.lit => (&scene.arrow_mesh, &scene.bullet_mat),
            MissileKind::Arrow => (&scene.arrow_mesh, &scene.arrow_mat),
            MissileKind::Bullet => (&scene.bullet_mesh, &scene.bullet_mat),
        };
        if mesh.0 != *m || mat.0 != *mt {
            mesh.0 = m.clone();
            mat.0 = mt.clone();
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

fn gizmos_3d(mut g: Gizmos, session: Res<BattleSession>, selection: Res<Selection>, drag: Res<DragState>, keys: Res<ButtonInput<KeyCode>>) {
    let b = &session.battle;
    let t = &session.land.shape;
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
    }
    for (mark, col) in plans::marks(&session, &selection, &keys) {
        match mark {
            Mark::Line(a, b) => terrain_line(&mut g, t, a, b, col),
            Mark::Place(c, size, facing) => terrain_rect(&mut g, t, c, size, facing, col),
            Mark::Circle(c, r) => terrain_circle(&mut g, t, c, r, col),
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
