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
use crate::rain::{spawn_falling, RainMaterial};
use crate::roster::{Bearing, Person, Rank, Roster, Strain, Wear};
use crate::shafts::{spawn_shafts, ShaftMaterial, ShaftPlugin};
use crate::sky::{Sky, SkyMaterial};
use crate::smoke::SmokeMaterial;
use crate::soldier_anim::{Fall, Gait, SoldierAnimPlugin, SoldierExt, SoldierMaterial};
use crate::soldier_model::{
    build_of, Blows, Cause, Doing, Figure, ModelMaterial, Motion, SoldierModelPlugin, SoldierModels, Stance, LEVELS,
};
use crate::stage::{
    apply_quality, apply_tuning, bullet_material, bullet_mesh, dyed, hash01, trail_material, trail_mesh, Lighting, Picking, Shadows,
    Steering, View3d,
};
use crate::strays::{self, Herd, HERD};
use crate::terrain_tex::{grass_color, kind_color};
use crate::traces::{self, RelicAssets, Traces};
use crate::tuning::{LodCounts, RenderTuning, Soldiers};
use crate::water::{spawn_water, WaterMaterial, WaterPlugin};
use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::{NoAutoAabb, NoCpuCulling};
use bevy::ecs::system::SystemParam;
use bevy::light::atmosphere::ScatteringMedium;
use bevy::light::NotShadowCaster;
use bevy::mesh::MeshTag;
use bevy::prelude::*;
use bevy::render::mesh::{Indices, PrimitiveTopology};
use game_core::camera::*;
use game_core::input::{CursorSet, DragState};
use game_core::plans::{self, Mark};
use game_core::session::*;
use game_core::state::*;
use sim_core::mapgen::ValueNoise;
use sim_core::*;
use std::collections::HashMap;

pub struct Render3dPlugin;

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
    stance: Stance,
    who: Person,
    wear: Wear,
    bearing: Bearing,
}

/// A horse whose rider has fallen; see strays.rs.
#[derive(Component)]
struct Stray3d {
    /// Its slot in the herd, and whose it was.
    slot: usize,
    rider: usize,
    lod: usize,
    figure: Figure,
    motion: Motion,
    who: Person,
    wear: Wear,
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
    /// The material of each model.
    dress: HashMap<Figure, Handle<ModelMaterial>>,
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
            (BannerPlugin, MistPlugin, ShaftPlugin),
            crate::stage::StagePlugin,
        ))
        .init_resource::<Scene3d>()
        .init_resource::<LodCounts>()
        .init_resource::<Traces>()
        .init_resource::<Effects>()
        .init_resource::<RelicAssets>()
        .init_resource::<burning::Blazes>()
        .init_resource::<ContactMap>()
        .init_resource::<Herd>()
        .add_systems(Update, strays::roam.after(game_core::session::SimSet).before(sync_strays).run_if(in_state(AppState::Battle)))
        .add_systems(Update, (traces::gather, burning::spread).after(game_core::session::SimSet).run_if(in_state(AppState::Battle)))
        .add_systems(OnExit(ViewMode::ThreeD), forget_scene)
        .add_systems(OnExit(AppState::Battle), forget_scene)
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
                    // Before it, as a horse goes on from where its rider was.
                    sync_strays.run_if(|t: Res<RenderTuning>| t.soldiers != Soldiers::Frozen),
                    sync_soldiers.run_if(|t: Res<RenderTuning>| t.soldiers != Soldiers::Frozen),
                    soldier_shadows,
                    cull_on_gpu,
                )
                    .chain(),
                grass::follow_camera.after(CursorSet),
                (
                    nature::plant_models,
                    (castle::build, castle::ladders, castle::engines, castle::shots, castle::blasts, castle::fires).chain(),
                    nature::plant_levels.after(CursorSet),
                    crate::see_through::thin_crowns,
                    nature::break_fences,
                    burning::show,
                )
                    .chain(),
                (banner::sync_banners.after(CursorSet), effects::move_lamps).chain(),
                sync_projectiles,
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

/// `StagePlugin` clears the view; this is so that it can be built again.
fn forget_scene(mut scene: ResMut<Scene3d>, mut traces: ResMut<Traces>) {
    scene.spawned = false;
    scene.modelled = false;
    scene.proj_pool = 0;
    scene.cheers.clear();
    scene.dress.clear();
    scene.blows = default();
    traces.leave_view();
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
    let at = Transform::from_translation(w3(t, rig.focus, 150.0)).looking_at(w3(t, rig.focus, 0.0) + Vec3::Z, Vec3::Y);
    look.spawn(&mut commands, &sky, (b.setup.time_of_day, b.setup.weather), at, &land.tuning, &mut media);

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
        for kind in
            [Kind::Spear, Kind::Sword, Kind::Polearm, Kind::Bow, Kind::Gun, Kind::CavSpear, Kind::CavSword, Kind::CavBow, Kind::General]
        {
            for v in 0..VARIANTS {
                let look = (side, kind, v);
                for (level, mesh) in [(SoldierMesh::Near, soldier_mesh(kind, team, v)), (SoldierMesh::Far, soldier_lod_mesh(kind, team, v))]
                {
                    add_soldier_mesh(&mut scene, &mut meshes, level, look, mesh);
                }
            }
        }
    }
    let mut counted = vec![0; b.units.len()];
    for (i, s) in b.soldiers.iter().enumerate() {
        let u = &b.units[s.unit as usize];
        let def = &b.defs.defs[u.def];
        let nth = counted[s.unit as usize];
        counted[s.unit as usize] += 1;
        let kind = Kind::of(def);
        let kind = if s.is_general {
            Kind::General
        } else if kind == Kind::General {
            Kind::CavSpear
        } else {
            kind
        };
        // The box soldiers know no bodyguards.
        let guard = !s.is_general && Kind::of(def) == Kind::General;
        let rank = if kind.mounted() || guard { Rank::Ordinary } else { Rank::of(i as u32, nth, u.soldiers.len()) };
        let figure = if guard { Figure::Hatamoto } else { Figure::of(&def.id, kind) };
        let figure = if rank == Rank::Officer { figure.officer() } else { figure };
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
                motion: Motion::new(i as u32),
                stance: Stance::default(),
                who: Person::new(i as u32, s.side, look.2, rank, figure, b.setup.weather == Weather::Rain),
                wear: Wear::default(),
                bearing: Bearing::default(),
            },
            View3d,
            ss.clone(),
        ));
    }
    banner::spawn_banners(&mut commands, &session, &mut meshes, &mut land.banners, &mut images);
    // Projectile / effect assets.
    scene.arrow_mesh = meshes.add(traces::arrow_mesh());
    scene.trail_mesh = meshes.add(trail_mesh());
    scene.bullet_mesh = meshes.add(bullet_mesh());
    scene.arrow_mat = mats.add(traces::relic_material());
    scene.trail_mat = mats.add(trail_material(b.setup.time_of_day));
    scene.bullet_mat = mats.add(bullet_material());
    let smoke = land.smokes.add(look.smoke(noise, b.setup.map.season == Season::Winter));
    land.effects.begin(smoke, &mut meshes);
    effects::spawn_lamps(&mut commands, b.setup.time_of_day);
    let (season, weather) = (b.setup.map.season, b.setup.weather);
    spawn_falling(
        &mut commands,
        Vec2::new(t.width(), t.depth()),
        t.cell,
        season,
        weather,
        b.setup.time_of_day,
        &corners,
        &mut meshes,
        &mut land.rains,
    );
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

fn camera_3d(session: Res<BattleSession>, mut steering: Steering) {
    let t = &session.land.shape;
    steering.steer(Vec2::new(t.width(), t.depth()), |p| t.height_at(p), |p| t.height_at(t.clamp_inside(p)));
}

fn cursor_3d(session: Res<BattleSession>, mut picking: Picking) {
    let t = &session.land.shape;
    // The roofs of a castle are in the way as well.
    picking.pick(|p| t.height_at(p) + castle::overhead(&session.battle, p), |p| t.in_bounds(p));
}

fn fit_shadows(session: Res<BattleSession>, mut shadows: Shadows) {
    let t = &session.land.shape;
    shadows.fit(|p| t.height_at(t.clamp_inside(p)));
}

fn sync_soldiers(
    session: Res<BattleSession>,
    clock: Res<SimClock>,
    mut scene: ResMut<Scene3d>,
    time: Res<Time>,
    cams: Query<&GlobalTransform, With<MainCam>>,
    (tuning, herd): (Res<RenderTuning>, Res<Herd>),
    models: Res<SoldierModels>,
    (mut counts, mut roster, mut images, mut fx): (ResMut<LodCounts>, ResMut<Roster>, ResMut<Assets<Image>>, ResMut<Effects>),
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
    let rains = wetness(b) > 0.0;
    let paces = Figure::ALL.map(|f| models.pace(f));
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
            if s3.modelled {
                let u = &b.units[s.unit as usize];
                let def = b.def_of(u.id);
                let fighting = s.target.is_some() || u.in_melee;
                let health = s.hp / def.hp.max(1.0);
                let foe = s.target.map(|t| b.soldiers[t as usize].pos);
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
                    parried: scene.blows.parried(s3.idx),
                    health,
                    fatigue: u.fatigue,
                    charging: charging(b, u),
                    stun: s.stun - since_tick,
                    routing: u.is_routing(),
                    cheering: scene.cheers.get(&s.unit).is_some_and(|&until| b.tick < until),
                    now: b.time_s() + since_tick,
                    climbed: face.map(|f| f.1),
                    falling: falling.map(|(f, age)| age / f.time()),
                    hauling: hauling(b, u),
                };
                let pace = paces[s3.figure as usize];
                let s3 = &mut *s3;
                s3.stance = s3.motion.advance(doing, pace, battle_dt);
                let strain = Strain {
                    health,
                    wounds_dealt: scene.blows.wounds(s3.idx),
                    moved: if clock.paused { 0.0 } else { moved },
                    floored: s.stun > 0.75,
                    // Only near the camera can one tell.
                    wading: s3.lod < CLOSE && b.terrain.kind_at(p) == TerrainKind::ShallowWater,
                    wet: rains,
                    cavalry: mounted,
                };
                s3.wear.advance(s3.idx as u32, strain, battle_dt);
                let on_the_ground = face.is_none() && falling.is_none();
                s3.bearing = if s3.lod < CLOSE && on_the_ground {
                    // Riders look about too, but sit as their clips say.
                    let slope = if mounted { Vec2::ZERO } else { slope_under(t, p, rot) };
                    let b = bearing(s3.bearing, s3.idx as u32, slope, foe.map(|f| f - p), rot, u.fatigue, b.time_s(), dt);
                    Bearing { lean: if mounted { 0.0 } else { b.lean }, ..b }
                } else {
                    Bearing { close: s3.lod < CLOSE, ..default() }
                };
                roster.set(s3.idx, s3.stance, s3.who, s3.bearing, s3.wear);
            } else {
                s3.gait.advance(moved, speed, mounted, dt);
                tag.set_if_neq(s3.gait.tag(attack, fire, mounted));
            }
        } else if if s3.modelled { s3.stance.is_settled() } else { Fall::is_settled(&tag) } {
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
                let unhorsed = herd.parted(s3.idx);
                s3.who.parted = unhorsed;
                let cause = match () {
                    _ if unhorsed => Cause::Unhorsed,
                    _ if s.thrown != Vec2::ZERO => Cause::Thrown,
                    _ if s.stun > 0.6 => Cause::Charge,
                    _ if struck.is_some() || b.units[s.unit as usize].in_melee => Cause::Blow,
                    _ => Cause::Shot,
                };
                let s3 = &mut *s3;
                s3.stance = s3.motion.die(cause, struck, age, battle_dt);
                s3.wear.fall(s3.idx as u32);
                // The whole body lies along the slope.
                roster.set(s3.idx, s3.stance, s3.who, Bearing { close: s3.lod < CLOSE, ..default() }, s3.wear);
                pos = w3(t, p, height);
                // Turning would bring him back under his horse.
                let turn = if unhorsed { Quat::IDENTITY } else { fall.turn() };
                rot = Quat::IDENTITY.slerp(slope, fall.tilt()) * rot * turn;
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
        if let Some(tread) = s3.motion.take_tread().filter(|_| s3.modelled && d < effects::TREADS && !clock.paused) {
            fx.treads.push((tread, pos, rot));
        }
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
    roster.upload(&mut images);
}

/// Moves the horses that have no rider. Each has a texel in the roster after
/// all the soldiers, and the model of its rider, of whom the shader shows nothing.
fn sync_strays(
    mut commands: Commands,
    (session, clock, herd, time): (Res<BattleSession>, Res<SimClock>, Res<Herd>, Res<Time>),
    (scene, models, tuning): (Res<Scene3d>, Res<SoldierModels>, Res<RenderTuning>),
    (mut roster, mut fx): (ResMut<Roster>, ResMut<Effects>),
    cams: Query<&GlobalTransform, With<MainCam>>,
    riders: Query<&Soldier3d>,
    mut q: Query<(Entity, &mut Stray3d, &mut Transform, &mut Mesh3d)>,
) {
    if !scene.modelled {
        return;
    }
    let (b, t) = (&session.battle, &session.land.shape);
    let place = |s: &strays::Stray| {
        let (p, way) = (s.at(clock.alpha), s.facing());
        (w3(t, p, 0.0), Transform::IDENTITY.looking_to(Vec3::new(way.x, 0.0, -way.y), Vec3::Y).rotation)
    };
    let mut slots = [None; HERD];
    if tuning.soldiers != Soldiers::Hidden {
        herd.strays().for_each(|(k, s)| slots[k] = Some(s));
    }
    let cam = cams.single().map(|g| g.translation()).unwrap_or(Vec3::ZERO);
    let battle_dt = if clock.paused { 0.0 } else { time.delta_secs() * clock.speed };
    let wet = wetness(b) > 0.0;
    let men = b.soldiers.len();
    for (e, mut s3, mut tf, mut mesh) in &mut q {
        // Its slot may have gone to another since.
        let Some(s) = slots[s3.slot].take_if(|s| s.rider == s3.rider) else {
            commands.entity(e).despawn();
            continue;
        };
        let (pos, rot) = place(s);
        let moved = Vec2::new(tf.translation.x, tf.translation.z).distance(Vec2::new(pos.x, pos.z));
        let moved = if moved < 3.0 { moved } else { 0.0 };
        let scale = tf.scale;
        tf.set_if_neq(Transform { translation: pos, rotation: rot, scale });
        let s3 = &mut *s3;
        let stance = if s.grazes(b) {
            s3.motion.graze(battle_dt)
        } else {
            let doing = Doing { moved, speed: s.speed, hp: 1.0, health: 1.0, now: b.time_s() + clock.alpha * DT, ..default() };
            s3.motion.advance(doing, models.pace(s3.figure), battle_dt)
        };
        s3.wear.run_on(moved, wet, battle_dt);
        let d = cam.distance(pos);
        if let Some(tread) = s3.motion.take_tread().filter(|_| d < effects::TREADS && !clock.paused) {
            fx.treads.push((tread, pos, rot));
        }
        let lod = tuning.lods.level(d, s3.lod);
        if lod != s3.lod {
            s3.lod = lod;
            mesh.0 = models.mesh(s3.figure, lod).clone();
        }
        roster.set(men + s3.slot, stance, s3.who, Bearing { close: lod < CLOSE, ..default() }, s3.wear);
    }
    // Those that have only just lost their riders.
    if slots.iter().all(Option::is_none) {
        return;
    }
    let mut fresh: HashMap<usize, (usize, &strays::Stray)> =
        slots.into_iter().enumerate().filter_map(|(k, s)| s.map(|s| (s.rider, (k, s)))).collect();
    for r in &riders {
        let Some((slot, s)) = fresh.remove(&r.idx) else { continue };
        let Some(material) = scene.dress.get(&r.figure) else { continue };
        let (pos, rot) = place(s);
        let mut who = r.who;
        who.parted = true;
        roster.set(men + slot, r.motion.now(), who, Bearing::default(), r.wear);
        commands.spawn((
            Stray3d { slot, rider: r.idx, lod: r.lod, figure: r.figure, motion: r.motion, who, wear: r.wear },
            Mesh3d(models.mesh(r.figure, r.lod).clone()),
            MeshMaterial3d(material.clone()),
            NoAutoAabb,
            r.figure.bounds(),
            MeshTag::new((men + slot) as u32),
            Transform { translation: pos, rotation: rot, scale: build_of(r.idx as u32, true) },
            View3d,
            DespawnOnExit(AppState::Battle),
        ));
    }
}

/// Levels of detail at which scratches, swaying cloth and the like show.
pub const CLOSE: usize = 2;

/// Metres from an enemy at which men who run at him start to shout.
const CHARGE_FROM: f32 = 45.0;

fn charging(b: &Battle, u: &Unit) -> bool {
    let Order::Attack { target, run: true } = u.order else { return false };
    b.def_of(u.id).missile.is_none() && u.centroid.distance(b.units[target as usize].centroid) < CHARGE_FROM + u.radius
}

/// How the ground rises to a man's right and ahead of him. Where it is steeper
/// than anybody could stand, there is a wall or a cliff, not a slope.
fn slope_under(t: &Terrain, p: Vec2, rot: Quat) -> Vec2 {
    let g = t.gradient_at(p);
    if g.length() > 1.2 {
        return Vec2::ZERO;
    }
    let up = Vec2::new(g.x, -g.y);
    let along = |v: Vec3| up.dot(Vec2::new(v.x, v.z));
    Vec2::new(along(rot * Vec3::X), along(rot * Vec3::NEG_Z))
}

/// Where a man looks and how he leans: at his enemy, or now and then along the
/// line; into the hill he climbs, and the more so the wearier he is.
#[allow(clippy::too_many_arguments)]
fn bearing(before: Bearing, idx: u32, slope: Vec2, foe: Option<Vec2>, rot: Quat, fatigue: f32, now: f32, dt: f32) -> Bearing {
    let look = match foe.and_then(|to| to.try_normalize()) {
        Some(to) => {
            let to = rot.inverse() * Vec3::new(to.x, 0.0, -to.y);
            // Not at someone behind him.
            if to.z < 0.3 {
                (-to.x).atan2(-to.z).clamp(-1.0, 1.0)
            } else {
                0.0
            }
        }
        None => {
            let turn = (now / 5.0 + hash01(idx, 58) * 7.0) as u32;
            let roll = hash01(idx.wrapping_add(turn.wrapping_mul(7919)), 59);
            if roll < 0.35 {
                (roll / 0.35 - 0.5) * 1.3
            } else {
                0.0
            }
        }
    };
    let own = (hash01(idx, 60) - 0.5) * 0.11;
    let lean = own + slope.y.clamp(-0.4, 0.5) * 0.30 + 0.09 * fatigue;
    let ease = 1.0 - (-5.0 * dt).exp();
    // In steps too small to see, so that men who stand still come to rest.
    let go = |from: f32, to: f32| if (to - from).abs() < 0.004 { to } else { from + (to - from) * ease };
    Bearing { close: true, slope: before.slope + (slope - before.slope) * ease, look: go(before.look, look), lean: go(before.lean, lean) }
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
    (contact, mut roster, mut images): (Res<ContactMap>, ResMut<Roster>, ResMut<Assets<Image>>),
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
    let table = roster.begin(session.battle.soldiers.len() + HERD, &mut images);
    let mut dress = HashMap::new();
    for figure in Figure::ALL {
        for level in 0..LEVELS {
            let handle = models.mesh(figure, level).clone();
            let triangles = meshes.get(&handle).map_or(0, triangles);
            scene.soldiers.insert((SoldierMesh::Model(figure, level), ANY_LOOK), (handle, triangles));
        }
        dress.extend(models.material(figure, clans, wetness, &contact.0, &table).map(|m| (figure, materials.add(m))));
    }
    scene.dress = dress;
    for (e, mut s) in &mut q {
        let Some(material) = scene.dress.get(&s.figure) else { continue };
        s.modelled = true;
        s.wear = Wear::begin(s.idx as u32, roster.worn);
        commands.entity(e).remove::<MeshMaterial3d<SoldierMaterial>>().insert((
            MeshMaterial3d(material.clone()),
            NoAutoAabb,
            s.figure.bounds(),
            // From now on it only says who he is.
            MeshTag::new(s.idx as u32),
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

/// What there are thousands of.
type Numerous = Or<(With<Soldier3d>, With<Stray3d>, With<nature::Planted>)>;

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

/// Everyone with a soldier's model.
type Figures = Or<(With<Soldier3d>, With<Stray3d>)>;

/// Stops soldiers beyond `RenderTuning::soldier_shadows` casting shadows.
fn soldier_shadows(
    tuning: Res<RenderTuning>,
    mut commands: Commands,
    cams: Query<&GlobalTransform, With<MainCam>>,
    q: Query<(Entity, &Transform, Has<NotShadowCaster>), Figures>,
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

#[cfg(test)]
mod tests {
    use super::*;

    /// What the vertex shader does with the slope must put feet on the ground,
    /// whichever way he faces.
    #[test]
    fn feet_find_the_ground_on_a_slope() {
        let mut t = sim_core::MapDef::test_field().build();
        for y in 0..=t.rows {
            for x in 0..=t.cols {
                t.heights[y * (t.cols + 1) + x] = (x as f32 * 0.2 - y as f32 * 0.1) * t.cell;
            }
        }
        let p = Vec2::new(200.0, 200.0);
        for facing in [Vec2::X, Vec2::Y, Vec2::new(-0.6, 0.8), Vec2::new(0.3, -0.95)] {
            let rot = Transform::default().looking_to(Vec3::new(facing.x, 0.0, -facing.y).normalize(), Vec3::Y).rotation;
            let slope = slope_under(&t, p, rot);
            for foot in [Vec3::new(0.1, 0.0, -0.4), Vec3::new(-0.1, 0.0, 0.3)] {
                let on = rot * foot;
                let ground = t.height_at(p + Vec2::new(on.x, -on.z)) - t.height_at(p);
                assert!((slope.dot(Vec2::new(foot.x, -foot.z)) - ground).abs() < 0.01, "facing {facing}");
            }
        }
    }
}
