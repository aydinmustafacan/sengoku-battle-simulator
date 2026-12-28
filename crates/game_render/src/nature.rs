//! Trees, undergrowth, reeds, rocks and buildings, modelled by `tools/blender`.
//!
//! Every plant is an entity of its own that changes to a simpler mesh with
//! distance; being the same few meshes, they still draw in a few batches. They
//! only stand there, so a frame costs nothing for them unless the camera moves.
//! Where they grow depends on the map alone. Without the files the box trees
//! of `meshes.rs` stand in.
use crate::effects::Effects;
use crate::ground::matte_light;
use crate::meshes::{lin, tree, MeshB, Tree};
use crate::render3d::{hash01, height_outside, plain_level, w3, View3d};
use crate::scenery::{outside, scenery};
use crate::tuning::{LodCounts, LodPlan, RenderTuning};
use bevy::asset::{embedded_asset, LoadState};
use bevy::gltf::GltfAssetLabel;
use bevy::light::NotShadowCaster;
use bevy::mesh::{MeshTag, MeshVertexBufferLayoutRef};
use bevy::pbr::{ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, RenderPipelineDescriptor, SpecializedMeshPipelineError};
use bevy::shader::ShaderRef;
use game_core::camera::MainCam;
use game_core::session::BattleSession;
use game_core::state::AppState;
use sim_core::mapgen::ValueNoise;
use sim_core::{MapDef, Terrain, TerrainKind};

pub type NatureMaterial = ExtendedMaterial<StandardMaterial, NatureExt>;

pub struct NaturePlugin;

impl Plugin for NaturePlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "nature.wesl");
        app.add_plugins(MaterialPlugin::<NatureMaterial>::default()).init_resource::<NatureModels>();
    }
}

const SHADER: &str = "embedded://game_render/nature.wesl";

#[derive(Asset, AsBindGroup, TypePath, Clone, Debug)]
pub struct NatureExt {
    #[texture(100)]
    #[sampler(101)]
    atlas: Handle<Image>,
}

impl MaterialExtension for NatureExt {
    fn vertex_shader() -> ShaderRef {
        SHADER.into()
    }
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }
    fn prepass_vertex_shader() -> ShaderRef {
        SHADER.into()
    }
    /// The shapes that cast shadows are not the ones that are seen, so depth
    /// from them would be wrong.
    fn enable_prepass() -> bool {
        false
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

/// The models, in the order of `PLANTS` in `tools/blender/nature.py` and
/// `BUILDINGS` in `buildings.py`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Plant {
    Cedar,
    Pine,
    Broadleaf,
    Bush,
    Reeds,
    Rock,
    Cherry,
    Bamboo,
    /// A few together.
    Fern,
    Sapling,
    /// A fallen trunk.
    Log,
    Stump,
    /// Tall grass, about four metres of it.
    Grass,
    Flowers,
    Farmhouse,
    Shrine,
    Torii,
    Fence,
    /// Cloth screens around a general's camp; the shape is the clan's crest.
    Curtain,
    Lantern,
    Campfire,
    Stack,
}

impl Plant {
    pub const ALL: [Plant; 22] = {
        use Plant::*;
        [
            Cedar, Pine, Broadleaf, Bush, Reeds, Rock, Cherry, Bamboo, Fern, Sapling, Log, Stump, Grass, Flowers, Farmhouse, Shrine, Torii,
            Fence, Curtain, Lantern, Campfire, Stack,
        ]
    };

    pub fn name(self) -> &'static str {
        [
            "cedar",
            "pine",
            "broadleaf",
            "bush",
            "reeds",
            "rock",
            "cherry",
            "bamboo",
            "fern",
            "sapling",
            "log",
            "stump",
            "grass",
            "flowers",
            "farmhouse",
            "shrine",
            "torii",
            "fence",
            "curtain",
            "lantern",
            "campfire",
            "stack",
        ][self as usize]
    }

    /// How many different ones there are.
    pub fn shapes(self) -> usize {
        match self {
            Plant::Rock | Plant::Cedar | Plant::Pine | Plant::Broadleaf => 3,
            Plant::Cherry | Plant::Sapling | Plant::Farmhouse | Plant::Curtain => 2,
            _ => 1,
        }
    }

    /// Metres at which it is too small to see; low plants also simplify sooner.
    fn reach(self) -> f32 {
        match self {
            Plant::Fern | Plant::Flowers => 90.0,
            Plant::Grass | Plant::Log | Plant::Stump => 160.0,
            Plant::Reeds | Plant::Sapling | Plant::Lantern | Plant::Campfire => 220.0,
            Plant::Bush | Plant::Rock | Plant::Fence | Plant::Stack => 420.0,
            _ => f32::INFINITY,
        }
    }

    fn box_tree(self) -> Option<Tree> {
        match self {
            Plant::Cedar => Some(Tree::Cedar),
            Plant::Pine => Some(Tree::Pine),
            Plant::Broadleaf | Plant::Cherry => Some(Tree::Broadleaf),
            Plant::Bush => Some(Tree::Bush),
            _ => None,
        }
    }
}

pub const LEVELS: usize = 4;

/// Distances at which trees get simpler. Low plants use a share of them.
const TREE_LODS: LodPlan = LodPlan([22.0, 60.0, 150.0]);
const LOW_LODS: LodPlan = LodPlan([12.0, 32.0, 80.0]);

#[derive(Resource)]
pub struct NatureModels {
    meshes: Vec<Vec<[Handle<Mesh>; LEVELS]>>,
    atlas: Handle<Image>,
}

impl FromWorld for NatureModels {
    fn from_world(world: &mut World) -> Self {
        let assets = world.resource::<AssetServer>();
        let mesh = |plant: Plant, shape: usize, level: usize| {
            let path = format!("models/{}_{shape}_{level}.glb", plant.name());
            assets.load(GltfAssetLabel::Primitive { mesh: 0, primitive: 0 }.from_asset(path))
        };
        let meshes = Plant::ALL.map(|p| (0..p.shapes()).map(|s| std::array::from_fn(|level| mesh(p, s, level))).collect());
        NatureModels { meshes: meshes.into(), atlas: assets.load("textures/foliage.ktx2") }
    }
}

impl NatureModels {
    fn ready(&self, assets: &AssetServer) -> bool {
        let loaded = |id| matches!(assets.load_state(id), LoadState::Loaded);
        loaded(self.atlas.id().untyped()) && self.meshes.iter().flatten().flatten().all(|m| loaded(m.id().untyped()))
    }
}

/// Where a plant stands and what it looks like.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Growth {
    pub plant: Plant,
    pub at: sim_core::Vec2,
    /// Differs from plant to plant; everything random about it follows from it.
    pub seed: u32,
    /// 0..1, varying its colour.
    pub hue: f32,
    pub scale: f32,
    /// Its direction, if that matters, and whose colours it has.
    pub turn: Option<f32>,
    pub side: Option<u8>,
}

/// Where it stands in the scene; `level` is that of the plain around the map.
fn stand(t: &Terrain, level: f32, at: Vec2, lift: f32) -> Vec3 {
    if outside(Vec2::new(t.width(), t.depth()), at) < 0.0 {
        w3(t, at, lift)
    } else {
        Vec3::new(at.x, height_outside(t, level, at) + lift, -at.y)
    }
}

/// Everything that grows or lies on a map.
fn growths(t: &Terrain) -> Vec<Growth> {
    let noise = ValueNoise::new(4242);
    let mut out = Vec::new();
    for cy in 0..t.rows {
        for cx in 0..t.cols {
            let id = (cy * t.cols + cx) as u32;
            let jitter = Vec2::new(hash01(id, 11) - 0.5, hash01(id, 12) - 0.5) * t.cell * 0.9;
            let at = t.cell_center(cx, cy) + jitter;
            let (roll, hue, size) = (hash01(id, 10), hash01(id, 13), hash01(id, 14));
            let mut grow = |plant, scale| out.push(Growth { plant, at, seed: id, hue, scale, turn: None, side: None });
            match t.kind_cell(cx, cy) {
                TerrainKind::Forest => {
                    // Groves: each stretch of forest favours cedar or mixed wood.
                    let grove = noise.noise(at / 45.0) * 0.5 + 0.5;
                    let plant = match () {
                        _ if roll > 0.88 => continue,
                        _ if roll > 0.874 => Plant::Log,
                        _ if roll > 0.866 => Plant::Stump,
                        _ if roll > 0.82 => Plant::Sapling,
                        _ if roll > 0.64 => Plant::Fern,
                        _ if roll > 0.62 => Plant::Rock,
                        _ if roll > 0.42 => Plant::Bush,
                        _ if hash01(id, 15) < 0.2 + grove * 0.6 => Plant::Cedar,
                        _ if hash01(id, 16) < 0.4 => Plant::Pine,
                        _ => Plant::Broadleaf,
                    };
                    grow(
                        plant,
                        match plant {
                            Plant::Rock => 0.3 + 0.5 * size,
                            Plant::Fern => 1.0 + 0.7 * size,
                            _ => 0.75 + 0.5 * size,
                        },
                    );
                }
                TerrainKind::Rough if roll < 0.20 => grow(Plant::Rock, 0.25 + 0.75 * size * size),
                TerrainKind::Rough if roll < 0.30 => grow(Plant::Bush, 0.5 + size * 0.4),
                TerrainKind::Grass | TerrainKind::Rough => {
                    let near = |dx: i32, dy: i32| {
                        let (x, y) = (cx as i32 + dx, cy as i32 + dy);
                        t.kind_cell(x.clamp(0, t.cols as i32 - 1) as usize, y.clamp(0, t.rows as i32 - 1) as usize)
                    };
                    let around = [near(-1, 0), near(1, 0), near(0, -1), near(0, 1)];
                    // Fords are left open, so that they show.
                    if around.contains(&TerrainKind::DeepWater) {
                        if roll < 0.75 {
                            grow(Plant::Reeds, 0.8 + size * 0.5);
                        } else if roll < 0.9 {
                            grow(Plant::Rock, 0.2 + size * 0.45);
                        }
                    } else if roll < 0.0015 {
                        grow(Plant::Rock, 0.25 + size * 0.35);
                    } else {
                        // Tall grass where nobody mows or treads it: in stretches
                        // of the meadow, and along woods, fields and banks.
                        let edge = around.iter().any(|k| matches!(k, TerrainKind::Forest | TerrainKind::Paddy | TerrainKind::ShallowWater));
                        let beside = around.contains(&TerrainKind::Road);
                        let wild = noise.noise(at / 34.0 + Vec2::new(71.0, 13.0)) + 0.4 * noise.noise(at / 9.0);
                        let bloom = noise.noise(at / 26.0 + Vec2::new(5.0, 157.0));
                        let share = match () {
                            _ if edge => 0.55,
                            _ if beside => 0.0,
                            _ => ((wild - 0.30) * 2.2).clamp(0.0, 0.65),
                        };
                        if roll < share {
                            grow(Plant::Grass, 0.65 + size * 0.5);
                        } else if roll > 1.0 - ((bloom - 0.32) * 1.6).clamp(0.0, 0.45) && !beside {
                            grow(Plant::Flowers, 0.7 + size * 0.5);
                        }
                    }
                }
                _ => {}
            }
        }
    }
    out
}

/// A plant in the scene.
#[derive(Component)]
pub(crate) struct Planted {
    plant: Plant,
    shape: usize,
    level: usize,
    /// Around the map, where the camera may back into it.
    outside: bool,
}

/// Trees of boxes, until the models have loaded.
#[derive(Component)]
pub(crate) struct BoxTrees;

/// Box trees, merged per 128 m.
pub fn spawn_box_trees(
    commands: &mut Commands,
    map: &MapDef,
    t: &Terrain,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) {
    let level = plain_level(t);
    const CHUNK: f32 = 128.0;
    let mut chunks = std::collections::BTreeMap::<(i32, i32), MeshB>::new();
    for g in growths(t).into_iter().chain(scenery(map, t)) {
        if let Some(kind) = g.plant.box_tree() {
            let m = chunks.entry(((g.at.x / CHUNK) as i32, (g.at.y / CHUNK) as i32)).or_default();
            tree(m, kind, stand(t, level, g.at, -0.2), g.scale, g.hue);
        }
    }
    let material = materials.add(StandardMaterial { base_color: Color::WHITE, perceptual_roughness: 0.95, reflectance: 0.15, ..default() });
    for m in chunks.into_values() {
        let scene = (BoxTrees, View3d, DespawnOnExit(AppState::Battle));
        commands.spawn((Mesh3d(meshes.add(m.build())), MeshMaterial3d(material.clone()), scene));
    }
}

/// Replaces the box trees with the models once those have loaded.
pub(crate) fn plant_models(
    models: Res<NatureModels>,
    assets: Res<AssetServer>,
    session: Res<BattleSession>,
    mut materials: ResMut<Assets<NatureMaterial>>,
    effects: Res<Effects>,
    mut commands: Commands,
    boxes: Query<Entity, With<BoxTrees>>,
    planted: Query<(), With<Planted>>,
    cam: Query<(), With<MainCam>>,
) {
    if cam.is_empty() || !planted.is_empty() || !models.ready(&assets) {
        return;
    }
    for e in &boxes {
        commands.entity(e).despawn();
    }
    let t = &session.battle.terrain;
    let level = plain_level(t);
    let clans = [0, 1].map(|side| lin(session.battle.setup.armies[side].color));
    let material = materials.add(NatureMaterial {
        base: StandardMaterial { perceptual_roughness: 0.92, reflectance: 0.18, cull_mode: None, ..default() },
        extension: NatureExt { atlas: models.atlas.clone() },
    });
    let around = scenery(&session.battle.setup.map, t);
    for (g, outside) in growths(t).into_iter().map(|g| (g, false)).chain(around.into_iter().map(|g| (g, true))) {
        let shape = match (g.plant, g.side) {
            // By crest: coins, then stars.
            (Plant::Curtain, Some(side)) => 1 - side as usize,
            _ => (hash01(g.seed, 17) * g.plant.shapes() as f32) as usize,
        };
        let turn = Quat::from_rotation_y(g.turn.unwrap_or(hash01(g.seed, 18) * std::f32::consts::TAU));
        let at = stand(t, level, g.at, 0.0);
        if g.plant == Plant::Campfire {
            effects.spawn_fire(&mut commands, at, g.seed);
        }
        // Rocks lie as they fell.
        let tilt = if g.plant == Plant::Rock { Quat::from_rotation_x((g.hue - 0.5) * 0.5) } else { Quat::IDENTITY };
        let detail = LEVELS - 1;
        let mut e = commands.spawn((
            Mesh3d(models.meshes[g.plant as usize][shape][detail].clone()),
            MeshMaterial3d(material.clone()),
            MeshTag::new(g.side.map_or(tint(&g), |side| clan_tint(clans[side as usize]))),
            Transform::from_translation(at).with_rotation(turn * tilt).with_scale(Vec3::splat(g.scale)),
            Planted { plant: g.plant, shape, level: detail, outside },
            View3d,
            DespawnOnExit(AppState::Battle),
        ));
        if matches!(g.plant, Plant::Reeds | Plant::Fern | Plant::Grass | Plant::Flowers) {
            e.insert(NotShadowCaster);
        }
    }
}

/// Cloth in a clan's colour, in the same format as `tint`.
fn clan_tint(c: [f32; 4]) -> u32 {
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0) as u32;
    // The cloth itself is not quite white.
    byte(c[0] * 0.8) | byte(c[1] * 0.8) << 8 | byte(c[2] * 0.8) << 16
}

/// Tint of the leaves, halved so that it can brighten, and moss on rocks.
fn tint(g: &Growth) -> u32 {
    // From bluish to yellowish green, and from dark to light.
    let warm = if g.plant == Plant::Cherry { 0.0 } else { g.hue - 0.5 };
    let (warm, light) = (warm, 1.35 + 0.45 * hash01(g.seed, 19));
    let c = Vec3::new(1.0 + 0.5 * warm, 1.0 + 0.10 * warm, 1.0 - 0.5 * warm) * light;
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0) as u32;
    byte(c.x / 2.0) | byte(c.y / 2.0) << 8 | byte(c.z / 2.0) << 16 | byte(hash01(g.seed, 20)) << 24
}

/// Gives every plant the level of detail for its distance.
pub(crate) fn plant_levels(
    models: Res<NatureModels>,
    tuning: Res<RenderTuning>,
    mut counts: ResMut<LodCounts>,
    cam: Single<&GlobalTransform, With<MainCam>>,
    mut last: Local<(Vec3, usize)>,
    mut q: Query<(&mut Planted, &Transform, &mut Mesh3d, &mut Visibility)>,
) {
    let (eye, count) = (cam.translation(), q.iter().len());
    if eye.distance(last.0) < 1.0 && count == last.1 && !tuning.is_changed() {
        return;
    }
    *last = (eye, count);
    counts.plants = [0; LEVELS];
    for (mut p, tf, mut mesh, mut vis) in &mut q {
        let d = tf.translation.distance(eye);
        // Backing out of the map, the camera would end up inside a tree or house.
        let clear = !p.outside || d > 17.0;
        let seen = tuning.plants && clear && d < p.plant.reach() * tf.scale.x.max(0.5);
        vis.set_if_neq(if seen { Visibility::Inherited } else { Visibility::Hidden });
        let plan = if p.plant.reach().is_infinite() { TREE_LODS } else { LOW_LODS };
        let level = plan.level(d / tf.scale.x, p.level);
        if level != p.level {
            p.level = level;
            mesh.0 = models.meshes[p.plant as usize][p.shape][level].clone();
        }
        counts.plants[level] += seen as u32;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plants_keep_off_roads_water_and_fords() {
        let mut map = MapDef::test_field();
        map.rivers = vec![sim_core::mapgen::River { points: vec![(0.0, 200.0), (800.0, 200.0)], width: 24.0, deep: true, fords: vec![] }];
        map.roads = vec![sim_core::mapgen::Road { points: vec![(600.0, 0.0), (600.0, 800.0)], width: 8.0 }];
        let t = map.build();
        let all = growths(&t);
        let count = |p| all.iter().filter(|g| g.plant == p).count();
        assert!(count(Plant::Cedar) > 20 && count(Plant::Broadleaf) > 5, "a forest");
        assert!(count(Plant::Reeds) > 20, "reeds along the river");
        for g in &all {
            assert!(!matches!(t.kind_at(g.at), TerrainKind::Road | TerrainKind::DeepWater | TerrainKind::Paddy), "{g:?}");
        }
    }
}
