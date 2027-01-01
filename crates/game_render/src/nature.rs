//! Trees, undergrowth, reeds, rocks and buildings, modelled by `tools/blender`.
//!
//! Every plant is an entity of its own that changes to a simpler mesh with
//! distance; being the same few meshes, they still draw in a few batches. They
//! only stand there, so a frame costs nothing for them unless the camera moves.
//! Where they grow depends on the map alone. Without the files the box trees
//! of `meshes.rs` stand in.
use crate::bailey::{bailey, FLAMES};
use crate::castle_material::{CastleMaterial, CastleMaterialPlugin, CastleTextures};
use crate::effects::Effects;
use crate::ground::matte_light;
use crate::meshes::{lin, tree, MeshB, Tree};
use crate::mist::{blurred, Valley};
use crate::outland::{height_outside, plain_level, Outland};
use crate::palette::Palette;
use crate::render3d::w3;
use crate::scenery::{outside, scenery};
use crate::sky::Sky;
use crate::stage::{hash01, View3d};
use crate::traces::Traces;
use crate::tuning::{LodCounts, LodPlan, RenderTuning};
use bevy::asset::{embedded_asset, LoadState, RenderAssetUsages};
use bevy::gltf::GltfAssetLabel;
use bevy::light::NotShadowCaster;
use bevy::mesh::{MeshTag, MeshVertexBufferLayoutRef};
use bevy::pbr::{ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline};
use bevy::prelude::*;
use bevy::render::mesh::{Indices, PrimitiveTopology};
use bevy::render::render_resource::{AsBindGroup, RenderPipelineDescriptor, SpecializedMeshPipelineError};
use bevy::shader::ShaderRef;
use game_core::camera::MainCam;
use game_core::feedback::FenceBroken;
use game_core::session::BattleSession;
use game_core::state::AppState;
use sim_core::mapgen::{Facing, ValueNoise};
use sim_core::{MapDef, Season, Terrain, TerrainKind, TimeOfDay, Work};

pub type NatureMaterial = ExtendedMaterial<StandardMaterial, NatureExt<false>>;
/// The same for plants near the camera, which first find out which of their
/// leaves is in front, and light only that one.
pub type NearMaterial = ExtendedMaterial<StandardMaterial, NatureExt<true>>;

pub struct NaturePlugin;

impl Plugin for NaturePlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "nature.wesl");
        app.add_plugins((MaterialPlugin::<NatureMaterial>::default(), MaterialPlugin::<NearMaterial>::default(), CastleMaterialPlugin))
            .init_resource::<NatureModels>();
    }
}

const SHADER: &str = "embedded://game_render/nature.wesl";

#[derive(Asset, AsBindGroup, TypePath, Clone, Debug)]
pub struct NatureExt<const NEAR: bool> {
    #[texture(100)]
    #[sampler(101)]
    atlas: Handle<Image>,
    /// x: how much snow lies on what looks up.
    #[uniform(102)]
    season: Vec4,
    #[uniform(103)]
    valley: Valley,
    /// Only near plants show it.
    #[texture(104)]
    slopes: Handle<Image>,
}

impl<const NEAR: bool> MaterialExtension for NatureExt<NEAR> {
    fn vertex_shader() -> ShaderRef {
        SHADER.into()
    }
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }
    fn prepass_vertex_shader() -> ShaderRef {
        SHADER.into()
    }
    /// The pass for depth and normals before the one that lights, which there is
    /// with ambient occlusion. In a wood it saves a millisecond, but further off
    /// few leaves lie behind each other, and drawing plants twice costs more.
    fn enable_prepass() -> bool {
        NEAR
    }
    fn prepass_fragment_shader() -> ShaderRef {
        SHADER.into()
    }
    fn specialize(
        _: &MaterialExtensionPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        _: MaterialExtensionKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        matte_light(descriptor);
        if let (true, Some(fragment)) = (NEAR, &mut descriptor.fragment) {
            fragment.shader_defs.push("NEAR_PLANTS".into());
        }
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
    /// What is left of one after a fire; as many shapes as there are houses.
    Ruin,
    Shrine,
    Torii,
    Fence,
    /// Cloth screens around a general's camp; the shape is the clan's crest.
    Curtain,
    Lantern,
    Campfire,
    Stack,
    /// Four metres of stakes.
    Palisade,
    /// Four metres by two of a deck: its middle, then its right edge.
    Bridge,
    /// What holds a bridge up.
    Pier,
    /// Broken slabs of living rock, about five metres across.
    Crag,
    /// Its leaves are grey, to be dyed.
    Maple,
    /// A broad-leaved tree without leaves.
    Bare,
    /// Four metres of a wall of clay with a roof of tiles.
    Wall,
    /// A white storehouse.
    Storehouse,
    Well,
    Cart,
    /// Five metres by four of vegetables.
    Garden,
    /// Stools, a drum and spears inside a general's curtains.
    Command,
    /// A row of banners; the shape is the clan's crest.
    Nobori,
    /// These two are modelled at a sixth of their size.
    Castle,
    Temple,
    /// From here on the kit of `tools/blender/castle.py` and `castle_yard.py`; see `castle.rs`.
    StoneWall,
    StoneCorner,
    Rubble,
    Ramp,
    Parapet,
    Gatehouse,
    Tower,
    Tenshu,
    TenshuRuin,
    Barricade,
    Ladder,
    Ram,
    Cannon,
    Mangonel,
    /// In the baileys: each kind of `Building` in each state of `House`, see
    /// `castle.rs`.
    House,
    Brazier,
    /// Spears, rice, water, firewood, a drum, arrows.
    Stores,
    /// What a shot leaves in a wall or a roof, see `scars.rs`.
    Scar,
    /// Pieces that fly, see `debris.rs`.
    Shard,
    Bucket,
}

impl Plant {
    pub const ALL: [Plant; 58] = {
        use Plant::*;
        [
            Cedar,
            Pine,
            Broadleaf,
            Bush,
            Reeds,
            Rock,
            Cherry,
            Bamboo,
            Fern,
            Sapling,
            Log,
            Stump,
            Grass,
            Flowers,
            Farmhouse,
            Ruin,
            Shrine,
            Torii,
            Fence,
            Curtain,
            Lantern,
            Campfire,
            Stack,
            Palisade,
            Bridge,
            Pier,
            Crag,
            Maple,
            Bare,
            Wall,
            Storehouse,
            Well,
            Cart,
            Garden,
            Command,
            Nobori,
            Castle,
            Temple,
            StoneWall,
            StoneCorner,
            Rubble,
            Ramp,
            Parapet,
            Gatehouse,
            Tower,
            Tenshu,
            TenshuRuin,
            Barricade,
            Ladder,
            Ram,
            Cannon,
            Mangonel,
            House,
            Brazier,
            Stores,
            Scar,
            Shard,
            Bucket,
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
            "ruin",
            "shrine",
            "torii",
            "fence",
            "curtain",
            "lantern",
            "campfire",
            "stack",
            "palisade",
            "bridge",
            "pier",
            "crag",
            "maple",
            "bare",
            "wall",
            "storehouse",
            "well",
            "cart",
            "garden",
            "command",
            "nobori",
            "castle",
            "temple",
            "stone_wall",
            "stone_corner",
            "rubble",
            "ramp",
            "parapet",
            "gatehouse",
            "tower",
            "tenshu",
            "tenshu_ruin",
            "barricade",
            "ladder",
            "ram",
            "cannon",
            "mangonel",
            "house",
            "brazier",
            "stores",
            "scar",
            "shard",
            "bucket",
        ][self as usize]
    }

    /// How many different ones there are.
    pub fn shapes(self) -> usize {
        match self {
            Plant::Rock | Plant::Cedar | Plant::Pine | Plant::Broadleaf | Plant::Crag | Plant::Bare => 3,
            Plant::Cherry | Plant::Maple | Plant::Sapling | Plant::Farmhouse | Plant::Ruin | Plant::Curtain | Plant::Bridge => 2,
            // The last one is broken.
            Plant::Fence | Plant::Garden | Plant::Nobori => 2,
            Plant::Palisade => 3,
            // For each height: whole, twice shot at, twice about to fall.
            Plant::StoneWall => 15,
            Plant::StoneCorner | Plant::Ramp | Plant::Ladder => 3,
            // For each height: twice in the middle of a breach, then where the wall
            // still stands on the right of it, and on the left.
            Plant::Rubble => 12,
            // See `parts` in `castle.rs` for which is which.
            Plant::Gatehouse => 8,
            Plant::Parapet | Plant::TenshuRuin => 4,
            // Two sizes, each in five states.
            Plant::Tenshu => 10,
            // Five kinds, each in six states.
            Plant::House => 30,
            Plant::Tower | Plant::Stores | Plant::Scar | Plant::Shard => 6,
            Plant::Barricade => 3,
            Plant::Mangonel => 2,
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
            Plant::Well | Plant::Cart | Plant::Garden | Plant::Command => 420.0,
            Plant::Brazier | Plant::Stores | Plant::Scar => 420.0,
            Plant::Shard | Plant::Bucket => 160.0,
            Plant::Wall => 900.0,
            _ => f32::INFINITY,
        }
    }

    /// Whether it is one of the few large buildings of a castle.
    pub fn is_castle_building(self) -> bool {
        matches!(self, Plant::Gatehouse | Plant::Tower | Plant::Tenshu | Plant::TenshuRuin | Plant::House)
    }

    /// Whether it is made of what castles are, see `castle_material.rs`.
    pub fn is_castle_kit(self) -> bool {
        self as usize >= Plant::StoneWall as usize
    }

    /// Whether it has a crown overhead.
    pub fn is_tree(self) -> bool {
        matches!(self, Plant::Cedar | Plant::Pine | Plant::Broadleaf)
    }

    /// Whether it blends from one model to the next. Only for what has no last
    /// byte in its tag, see `tint`.
    fn blends(self) -> bool {
        use Plant::*;
        matches!(self, Cedar | Pine | Broadleaf | Cherry | Maple | Bare | Bamboo | Bush | Sapling)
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
const TREE_LODS: LodPlan<{ LEVELS - 1 }> = LodPlan([22.0, 60.0, 150.0]);
const LOW_LODS: LodPlan<{ LEVELS - 1 }> = LodPlan([12.0, 32.0, 80.0]);
/// Metres up to which plants are drawn with `NearMaterial`.
const NEAR_PLANTS: LodPlan<1> = LodPlan([60.0]);
/// Of a castle's great buildings: few, large and looked at from afar.
const BUILDING_LODS: LodPlan<{ LEVELS - 1 }> = LodPlan([45.0, 130.0, 320.0]);

#[derive(Resource)]
pub struct NatureModels {
    meshes: Vec<Vec<[Handle<Mesh>; LEVELS]>>,
    atlas: Handle<Image>,
    slopes: Handle<Image>,
    /// Of this battle, once anything stands.
    pub(crate) material: Option<Handle<NatureMaterial>>,
    near: Option<Handle<NearMaterial>>,
    castle_textures: CastleTextures,
    /// Of the castle in this battle and what besieges it.
    pub(crate) castle: Option<Handle<CastleMaterial>>,
}

impl FromWorld for NatureModels {
    fn from_world(world: &mut World) -> Self {
        let assets = world.resource::<AssetServer>();
        let mesh = |plant: Plant, shape: usize, level: usize| {
            let path = format!("models/{}_{shape}_{level}.glb", plant.name());
            assets.load(GltfAssetLabel::Primitive { mesh: 0, primitive: 0 }.from_asset(path))
        };
        let meshes = Plant::ALL.map(|p| (0..p.shapes()).map(|s| std::array::from_fn(|level| mesh(p, s, level))).collect());
        NatureModels {
            meshes: meshes.into(),
            atlas: assets.load("textures/foliage.ktx2"),
            slopes: assets.load("textures/foliage_normal.ktx2"),
            material: None,
            near: None,
            castle_textures: CastleTextures::load(assets),
            castle: None,
        }
    }
}

impl NatureModels {
    pub(crate) fn mesh(&self, p: &Planted) -> Handle<Mesh> {
        self.meshes[p.plant as usize][p.shape][p.level].clone()
    }

    pub fn ready(&self, assets: &AssetServer) -> bool {
        let loaded = |id| matches!(assets.load_state(id), LoadState::Loaded);
        loaded(self.atlas.id().untyped())
            && self.castle_textures.ready(assets)
            && self.meshes.iter().flatten().flatten().all(|m| loaded(m.id().untyped()))
    }

    /// What everything that grows is made of. `snow`: how much of it lies on top.
    pub fn material(&self, snow: f32, valley: Valley) -> NatureMaterial {
        self.any_material(snow, valley)
    }

    fn any_material<const NEAR: bool>(&self, snow: f32, valley: Valley) -> ExtendedMaterial<StandardMaterial, NatureExt<NEAR>> {
        ExtendedMaterial {
            base: StandardMaterial { perceptual_roughness: 0.92, reflectance: 0.18, cull_mode: None, ..default() },
            extension: NatureExt { atlas: self.atlas.clone(), season: Vec4::X * snow, valley, slopes: self.slopes.clone() },
        }
    }

    /// A plant at a place in the scene, as it is at this time of year.
    /// `plant_levels` gives it the detail for its distance.
    pub fn grow(&self, g: &Growth, at: Vec3, season: Season, material: &Handle<NatureMaterial>) -> Option<impl Bundle> {
        let g = in_season(season, *g)?;
        let shape = g.shape.unwrap_or((hash01(g.seed, 17) * g.plant.shapes() as f32) as usize);
        let turn = Quat::from_rotation_y(g.turn.unwrap_or(hash01(g.seed, 18) * std::f32::consts::TAU));
        let level = LEVELS - 1;
        Some((
            Mesh3d(self.meshes[g.plant as usize][shape][level].clone()),
            MeshMaterial3d(material.clone()),
            MeshTag::new(tint(&g, season)),
            Transform::from_translation(at).with_rotation(turn).with_scale(Vec3::splat(g.scale)),
            Planted { plant: g.plant, shape, level, outside: false },
            View3d,
        ))
    }
}

/// Where a plant stands and what it looks like.
#[derive(Clone, Copy, Debug)]
pub struct Growth {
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
    /// Which of its shapes, if that matters, and metres above the ground.
    pub shape: Option<usize>,
    pub lift: f32,
}

impl Growth {
    pub fn new(plant: Plant, at: sim_core::Vec2, seed: u32, scale: f32) -> Growth {
        Growth { plant, at, seed, hue: hash01(seed, 13), scale, turn: None, side: None, shape: None, lift: 0.0 }
    }

    /// Models face north, which is -z.
    pub fn facing(self, front: sim_core::Vec2) -> Growth {
        Growth { turn: Some((-front.x).atan2(front.y)), ..self }
    }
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
pub(crate) fn growths(t: &Terrain) -> Vec<Growth> {
    let noise = ValueNoise::new(4242);
    let mut out = copses(t);
    // Share of woods among the cells around each: half-way is their edge.
    let kinds = |k: TerrainKind| (0..t.cols * t.rows).map(|i| (t.kind_cell(i % t.cols, i / t.cols) == k) as u32 as f32).collect::<Vec<_>>();
    let wooded = blurred(&kinds(TerrainKind::Forest), t.cols, 3);
    let deep = blurred(&kinds(TerrainKind::DeepWater), t.cols, 2);
    for cy in 0..t.rows {
        for cx in 0..t.cols {
            let id = (cy * t.cols + cx) as u32;
            let jitter = Vec2::new(hash01(id, 11) - 0.5, hash01(id, 12) - 0.5) * t.cell * 0.9;
            let at = t.cell_center(cx, cy) + jitter;
            let (roll, size) = (hash01(id, 10), hash01(id, 14));
            let planks = |dx: i32, dy: i32| {
                let p = t.cell_center(cx, cy) + Vec2::new(dx as f32, dy as f32) * t.cell;
                matches!(t.work_at(p), Work::Bridge { .. })
            };
            if t.work_cell(cx, cy) != Work::None || (-1..=1).any(|dy| (-1..=1).any(|dx| planks(dx, dy))) {
                continue;
            }
            // Where a slope is too steep for soil the rock comes through.
            let kind = t.kind_cell(cx, cy);
            if matches!(kind, TerrainKind::Grass | TerrainKind::Rough | TerrainKind::Forest) {
                let rise = |d: Vec2| t.height_at(t.clamp_inside(at + d)) - t.height_at(t.clamp_inside(at - d));
                let steep = Vec2::new(rise(Vec2::X * 9.0), rise(Vec2::Y * 9.0)) / 18.0;
                let broken = noise.noise(at / 30.0 + Vec2::new(17.0, 90.0));
                let share =
                    ((steep.length() - 0.24) * 1.3 + broken * 0.10).clamp(0.0, 0.16) + if kind == TerrainKind::Rough { 0.03 } else { 0.0 };
                if hash01(id, 22) < share {
                    // Low enough that nobody disappears behind one.
                    out.push(Growth::new(Plant::Crag, at, id, 0.28 + 0.24 * size).facing(steep.normalize_or(Vec2::Y)));
                    continue;
                }
            }
            let mut grow = |plant, scale| out.push(Growth::new(plant, at, id, scale));
            match kind {
                TerrainKind::Forest => {
                    // Groves: each stretch of forest favours cedar or mixed wood.
                    let grove = noise.noise(at / 45.0) * 0.5 + 0.5;
                    // Trees stand in clumps, with glades between them. The edge
                    // is brush and young trees, the middle tall timber.
                    let clump = noise.noise(at / 15.0) * 0.65 + noise.noise(at / 6.5 + 31.0) * 0.35;
                    let inner = ((wooded[cy * t.cols + cx] - 0.45) / 0.5).clamp(0.0, 1.0);
                    let trees = (0.36 + 0.58 * clump + 0.04 * inner).clamp(0.07, 0.70);
                    // What isn't a tree is spread over the same numbers as before.
                    let roll = if roll < trees { roll / trees * 0.42 } else { 0.42 + (roll - trees) / (1.0 - trees) * 0.58 };
                    let plant = match () {
                        _ if roll > 0.88 => continue,
                        _ if roll > 0.874 => Plant::Log,
                        _ if roll > 0.866 => Plant::Stump,
                        _ if roll > 0.82 => Plant::Sapling,
                        // Under tall timber ferns do better than bushes.
                        _ if roll > 0.66 - 0.16 * inner => Plant::Fern,
                        _ if roll > 0.64 - 0.16 * inner => Plant::Rock,
                        _ if roll > 0.42 => Plant::Bush,
                        // Broad-leaved trees reach for the light at the edge.
                        _ if hash01(id, 25) > inner * 1.3 => Plant::Broadleaf,
                        _ if hash01(id, 15) < 0.2 + grove * 0.6 => Plant::Cedar,
                        _ if hash01(id, 16) < 0.4 => Plant::Pine,
                        _ => Plant::Broadleaf,
                    };
                    let scale = match plant {
                        Plant::Rock => 0.3 + 0.5 * size,
                        Plant::Fern => 1.0 + 0.7 * size,
                        Plant::Cedar | Plant::Pine | Plant::Broadleaf => (0.70 + 0.44 * size) * (0.88 + 0.24 * inner),
                        _ => 0.75 + 0.5 * size,
                    };
                    // Among others a tree grows up to the light and loses its
                    // lower boughs; at the edge it keeps them.
                    let shape = match plant {
                        Plant::Cedar if inner < 0.35 => Some(0),
                        Plant::Cedar => Some(1 + (hash01(id, 17) < 0.6) as usize),
                        Plant::Broadleaf if inner < 0.35 => Some(2 * (hash01(id, 17) < 0.4) as usize),
                        Plant::Broadleaf => Some(1),
                        _ => None,
                    };
                    out.push(Growth { shape, ..Growth::new(plant, at, id, scale) });
                }
                TerrainKind::Rough if roll < 0.20 => grow(Plant::Rock, 0.25 + 0.75 * size * size),
                TerrainKind::Rough if roll < 0.30 => grow(Plant::Bush, 0.5 + size * 0.4),
                TerrainKind::Grass | TerrainKind::Rough => {
                    let near = |dx: i32, dy: i32| {
                        let (x, y) = (cx as i32 + dx, cy as i32 + dy);
                        t.ground_kind(x.clamp(0, t.cols as i32 - 1) as usize, y.clamp(0, t.rows as i32 - 1) as usize)
                    };
                    let around = [near(-1, 0), near(1, 0), near(0, -1), near(0, 1)];
                    // Fords are left open, so that they show.
                    // Reeds stand in beds, with shingle between them.
                    let bank = around.contains(&TerrainKind::DeepWater);
                    let bed = noise.noise(at / 19.0 + Vec2::new(3.0, 211.0));
                    let fringe = wooded[cy * t.cols + cx];
                    if bank || (deep[cy * t.cols + cx] > 0.0 && bed > 0.15) {
                        if roll < 0.35 + 0.9 * bed {
                            grow(Plant::Reeds, 0.8 + size * 0.6);
                            // Close together where the bed is thickest.
                            if bank && bed > 0.0 {
                                let beside = at + Vec2::from_angle(roll * 40.0) * (1.1 + 0.9 * size);
                                if t.kind_at(t.clamp_inside(beside)) == kind {
                                    out.push(Growth::new(Plant::Reeds, beside, id ^ 0x0800_0000, 0.7 + 0.5 * roll));
                                }
                            }
                        } else if bank && roll > 0.78 {
                            grow(Plant::Rock, 0.2 + size * 0.45);
                        }
                    } else if fringe > 0.0 && roll < 0.34 * fringe && !around.contains(&TerrainKind::Road) {
                        // Woods end in brush and a few trees that got ahead.
                        let plant = match size {
                            s if s < 0.45 => Plant::Bush,
                            s if s < 0.72 => Plant::Sapling,
                            _ => Plant::Broadleaf,
                        };
                        grow(plant, 0.55 + 0.45 * hash01(id, 26));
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

/// Clumps of a few trees out in the open: around a grave or a field shrine, or
/// where the ground is no good for grass. Far smaller than any woods on the map,
/// so that nobody takes them for cover.
fn copses(t: &Terrain) -> Vec<Growth> {
    /// Metres between places where there may be one.
    const APART: f32 = 85.0;
    let mut out = Vec::new();
    let (nx, ny) = ((t.width() / APART) as u32, (t.depth() / APART) as u32);
    let open =
        |p: Vec2| t.clamp_inside(p) == p && matches!(t.kind_at(p), TerrainKind::Grass | TerrainKind::Rough) && t.work_at(p) == Work::None;
    for id in 0..nx * ny {
        // Far from the numbers of the cells.
        let seed = 0x3000_0000 + id * 32;
        let r = |k: u32, salt| hash01(seed + k, salt);
        if r(0, 170) > 0.26 {
            continue;
        }
        let mid = (Vec2::new((id % nx) as f32, (id / nx) as f32) + 0.15 + 0.7 * Vec2::new(r(0, 171), r(0, 172))) * APART;
        // Clear of roads, water, fields and houses, which the armies need.
        let free = (0..16).all(|k| open(mid + Vec2::from_angle(k as f32 * std::f32::consts::FRAC_PI_4) * if k < 8 { 11.0 } else { 20.0 }));
        if !free {
            continue;
        }
        let tree = [Plant::Pine, Plant::Broadleaf, Plant::Cedar, Plant::Cedar][(r(0, 173) * 3.999) as usize];
        let trees = 4 + (r(0, 174) * 5.0) as u32;
        for k in 0..trees + 9 {
            let turn = Vec2::from_angle(r(k, 175) * std::f32::consts::TAU);
            let (plant, off, scale) = match k {
                0 => (tree, 0.6, 1.05 + 0.25 * r(k, 176)),
                _ if k < trees => (tree, 2.4 + 4.4 * r(k, 177), 0.75 + 0.45 * r(k, 176)),
                _ if k < trees + 4 => (Plant::Bush, 2.0 + 4.5 * r(k, 177), 0.55 + 0.5 * r(k, 176)),
                _ => (Plant::Grass, 2.0 + 5.5 * r(k, 177), 0.7 + 0.5 * r(k, 176)),
            };
            // In the open they keep their lower boughs.
            let shape = (plant == Plant::Cedar || plant == Plant::Broadleaf).then_some(0);
            out.push(Growth { shape, ..Growth::new(plant, mid + turn * off, seed + k, scale) });
        }
    }
    out
}

/// Where the stakes of the palisade in this cell lean: towards the nearer
/// army's enemy.
pub(crate) fn palisade_front(t: &Terrain, cx: usize, cy: usize) -> Vec2 {
    let fenced = |dx: i32| t.work_cell((cx as i32 + dx).clamp(0, t.cols as i32 - 1) as usize, cy) == Work::Palisade;
    match () {
        _ if !fenced(-1) && !fenced(1) => Vec2::X,
        _ if t.cell_center(cx, cy).y < t.depth() * 0.5 => Vec2::Y,
        _ => Vec2::NEG_Y,
    }
}

/// What people built on the field, and what makes a farm of a house.
fn works(map: &MapDef, t: &Terrain) -> Vec<Growth> {
    let mut out: Vec<Growth> = Vec::new();
    // Far from the numbers of plants and scenery.
    let mut add = |plant, at: Vec2, scale, front| {
        let g = Growth::new(plant, at, 0x5000_0000 + out.len() as u32, scale).facing(front);
        out.push(g);
        out.len() - 1
    };
    let mut trimmed = Vec::new();
    for (work, cy, cx) in (0..t.rows).flat_map(|y| (0..t.cols).map(move |x| (t.work_cell(x, y), y, x))) {
        if work == Work::Palisade {
            let g = add(Plant::Palisade, t.cell_center(cx, cy), 1.0, palisade_front(t, cx, cy));
            trimmed.push((g, (hash01((cy * t.cols + cx) as u32, 133) < 0.5) as usize, 0.0));
        }
    }
    for (k, b) in map.bridges.iter().enumerate() {
        let (from, to) = (Vec2::from(b.from), Vec2::from(b.to));
        let ahead = (to - from).normalize();
        let right = Vec2::new(ahead.y, -ahead.x);
        let lanes = (b.width / 4.0).round().max(1.0) as i32;
        let n = (from.distance(to) / 2.0).round() as i32;
        for i in 0..n {
            let along = from + ahead * (2.0 * i as f32 + 1.0);
            // On land the road goes on without planks.
            let near_water = |d: f32| matches!(t.work_at(along + ahead * d), Work::Bridge { .. });
            if ![-2.5, 0.0, 2.5].into_iter().any(near_water) {
                continue;
            }
            for lane in 0..lanes {
                let at = along + right * (4.0 * lane as f32 - 2.0 * (lanes - 1) as f32);
                let deck = t.decks[k].height_at(at) - t.height_at(at) + 0.02;
                // The left rail is the right one, turned round.
                let edge = lane == 0 || lane == lanes - 1;
                let g = add(Plant::Bridge, at, 1.0, if lane == 0 { -ahead } else { ahead });
                trimmed.push((g, edge as usize, deck));
                if i % 3 == 1 {
                    trimmed.push((add(Plant::Pier, at, 1.0, ahead), 0, deck));
                }
            }
        }
    }
    for h in &map.houses {
        let (min, max) = h.footprint(t.cell);
        let at = (min + max) * 0.5;
        let front = match h.facing {
            Facing::North => Vec2::Y,
            Facing::East => Vec2::X,
            Facing::South => Vec2::NEG_Y,
            Facing::West => Vec2::NEG_X,
        };
        let id = (h.x * 7.0 + h.y) as u32;
        trimmed.push((add(Plant::Farmhouse, at, 1.0, front), (hash01(id, 130) < 0.6) as usize, 0.0));
        let right = Vec2::new(front.y, -front.x);
        // Things men can walk past, clear of the road.
        let free = |p: Vec2| t.passable(p) && !matches!(t.kind_at(p), TerrainKind::Road | TerrainKind::Paddy);
        // Fences that do not outlast the battle; see `break_fences`.
        for (x, y) in [(-3.1, 7.6), (3.1, 7.6), (-3.1, -10.0), (3.1, -10.0)] {
            let p = at + right * x + front * y;
            if (-1..=1).all(|k| free(p + right * 3.0 * k as f32)) {
                add(Plant::Fence, p, 1.0, front);
            }
        }
        for (plant, x, y, share) in [
            (Plant::Stack, 8.0, 2.0, 0.8),
            (Plant::Cherry, -9.0, -2.0, 0.6),
            (Plant::Bush, 5.0, -6.5, 0.7),
            (Plant::Bamboo, -3.0, -7.5, 0.6),
            (Plant::Garden, 9.5, -4.0, 0.75),
            (Plant::Cart, -6.5, 10.0, 0.45),
            (Plant::Well, 8.5, 6.5, 0.45),
        ] {
            let p = at + right * x + front * y;
            if hash01(id, 131 + plant as u32) < share && free(p) {
                let size = if matches!(plant, Plant::Cart | Plant::Well) { 0.5 } else { hash01(id, 160 + plant as u32) };
                add(plant, p, 0.85 + 0.3 * size, front);
            }
        }
    }
    for (g, shape, lift) in trimmed {
        out[g].shape = Some(shape);
        out[g].lift = lift;
    }
    out.extend(bailey(map, t));
    out
}

/// A plant in the scene.
#[derive(Component)]
pub struct Planted {
    pub plant: Plant,
    pub shape: usize,
    level: usize,
    /// Around the map, where the camera may back into it.
    pub outside: bool,
}

impl Planted {
    pub fn new(plant: Plant, shape: usize) -> Planted {
        Planted { plant, shape, level: 0, outside: false }
    }

    /// One whose level of detail nobody looks after: fine enough from nearby.
    pub(crate) fn near(plant: Plant, shape: usize) -> Planted {
        Planted { level: 1, ..Planted::new(plant, shape) }
    }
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
    for g in growths(t).into_iter().chain(works(map, t)).chain(scenery(map, t)) {
        if let Some(kind) = g.plant.box_tree() {
            let m = chunks.entry(((g.at.x / CHUNK) as i32, (g.at.y / CHUNK) as i32)).or_default();
            tree(m, kind, stand(t, level, g.at, -0.2), g.scale * if kind == Tree::Bush { 1.0 } else { 1.5 }, g.hue);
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
    mut models: ResMut<NatureModels>,
    assets: Res<AssetServer>,
    session: Res<BattleSession>,
    (mut materials, mut nears): (ResMut<Assets<NatureMaterial>>, ResMut<Assets<NearMaterial>>),
    mut castles: ResMut<Assets<CastleMaterial>>,
    mut meshes: ResMut<Assets<Mesh>>,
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
    let t = &session.land.shape;
    let level = plain_level(t);
    let clans = [0, 1].map(|side| lin(session.battle.setup.armies[side].color));
    let setup = &session.battle.setup;
    let valley = Valley::of(setup, t, &Sky::of(setup.time_of_day, setup.weather));
    let snow = Palette::of(&setup.map).snow;
    let material = materials.add(models.material(snow, valley.clone()));
    models.material = Some(material.clone());
    models.near = Some(nears.add(models.any_material(snow, valley.clone())));
    let lit = match setup.time_of_day {
        TimeOfDay::Day => 0.0,
        TimeOfDay::Dusk => 0.55,
        TimeOfDay::Night => 1.0,
    };
    let castle = castles.add(models.castle_textures.material(&models.atlas, snow, lit, valley));
    models.castle = Some(castle.clone());
    let season = session.battle.setup.map.season;
    for (plant, seed, mesh) in far_woods(t, false) {
        commands.spawn(wood(plant, seed, meshes.add(mesh), &material, season));
    }
    let around = scenery(&session.battle.setup.map, t);
    let inside = growths(t).into_iter().chain(works(&session.battle.setup.map, t));
    for (g, outside) in inside.map(|g| (g, false)).chain(around.into_iter().map(|g| (g, true))) {
        let Some(g) = in_season(season, g) else { continue };
        let shape = match (g.plant, g.side) {
            // By crest: stars, then coins, as on the soldiers' flags.
            (Plant::Curtain | Plant::Nobori, Some(side)) => side as usize,
            _ if g.shape.is_some() => g.shape.unwrap(),
            (Plant::Fence, _) => 0,
            _ => (hash01(g.seed, 17) * g.plant.shapes() as f32) as usize,
        };
        let turn = Quat::from_rotation_y(g.turn.unwrap_or(hash01(g.seed, 18) * std::f32::consts::TAU));
        let at = stand(t, level, g.at, g.lift);
        if g.plant == Plant::Campfire {
            effects.spawn_fire(&mut commands, at, g.seed);
        }
        // By day the baskets stand cold.
        if g.plant == Plant::Brazier && setup.time_of_day != TimeOfDay::Day {
            effects.spawn_fire(&mut commands, at + Vec3::Y * FLAMES, g.seed);
        }
        // Rocks lie as they fell, and reach into the slope.
        let tilt = if g.plant == Plant::Rock { Quat::from_rotation_x((g.hue - 0.5) * 0.5) } else { Quat::IDENTITY };
        let detail = LEVELS - 1;
        let mut e = commands.spawn((
            Mesh3d(models.meshes[g.plant as usize][shape][detail].clone()),
            MeshTag::new(g.side.map_or(tint(&g, season), |side| clan_tint(clans[side as usize]))),
            Transform::from_translation(at).with_rotation(turn * tilt).with_scale(Vec3::splat(g.scale)),
            Planted { plant: g.plant, shape, level: detail, outside },
            View3d,
            DespawnOnExit(AppState::Battle),
        ));
        if g.plant.is_castle_kit() {
            e.insert(MeshMaterial3d(castle.clone()));
        } else {
            e.insert(MeshMaterial3d(material.clone()));
        }
        if matches!(g.plant, Plant::Reeds | Plant::Fern | Plant::Grass | Plant::Flowers) {
            e.insert(NotShadowCaster);
        }
    }
}

/// A few hundred far trees in one mesh.
fn wood(plant: Plant, seed: u32, mesh: Handle<Mesh>, material: &Handle<NatureMaterial>, season: Season) -> impl Bundle {
    (
        Mesh3d(mesh),
        MeshMaterial3d(material.clone()),
        MeshTag::new(tint(&Growth::new(plant, sim_core::Vec2::ZERO, seed, 1.0), season)),
        NotShadowCaster,
        View3d,
        DespawnOnExit(AppState::Battle),
    )
}

/// Far trees that there are only at the finest detail.
#[derive(Component)]
pub(crate) struct DenseWoods;

/// Grows them the first time they are wanted, as that takes a moment.
pub(crate) fn dense_woods(
    models: Res<NatureModels>,
    tuning: Res<RenderTuning>,
    session: Res<BattleSession>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut commands: Commands,
    planted: Query<(), With<Planted>>,
    mut grown: Query<&mut Visibility, With<DenseWoods>>,
) {
    if tuning.dense_woods && grown.is_empty() && !planted.is_empty() {
        let Some(material) = &models.material else { return };
        for (plant, seed, mesh) in far_woods(&session.land.shape, true) {
            commands.spawn((wood(plant, seed, meshes.add(mesh), material, session.battle.setup.map.season), DenseWoods));
        }
    }
    let want = if tuning.dense_woods { Visibility::Inherited } else { Visibility::Hidden };
    for mut vis in &mut grown {
        vis.set_if_neq(want);
    }
}

/// Where the far trees are painted in the atlas, as left, top, width and height
/// in texels, and how high and wide they are in metres. See foliage.py.
const FAR_TREES: [(Plant, [f32; 4], Vec2); 3] = [
    (Plant::Cedar, [768.0, 2816.0, 128.0, 256.0], Vec2::new(7.2, 15.2)),
    (Plant::Pine, [896.0, 2816.0, 128.0, 128.0], Vec2::new(8.4, 9.6)),
    (Plant::Broadleaf, [896.0, 2944.0, 128.0, 128.0], Vec2::new(8.6, 9.2)),
];

/// Woods on the hills around, too far off for single trees to matter: pictures
/// of trees on crossed cards, merged into a few dozen meshes. `more`: those that
/// stand between them at the finest detail, also on the slopes furthest off.
fn far_woods(t: &Terrain, more: bool) -> Vec<(Plant, u32, Mesh)> {
    const TRIES: u32 = 90_000;
    /// Those that only stand on ridges, where they break up the skyline.
    const ON_RIDGES: u32 = 160_000;
    const SECTORS: usize = 10;
    const HUES: usize = 3;
    /// Where single plants end, and where trees are smaller than a pixel or two.
    const FROM: f32 = 120.0;
    const TO: f32 = 2600.0;
    const LAST_RIDGE: f32 = 4700.0;
    #[derive(Default)]
    struct Cards {
        pos: Vec<[f32; 3]>,
        nor: Vec<[f32; 3]>,
        uv: Vec<[f32; 2]>,
        sway: Vec<[f32; 2]>,
        col: Vec<[f32; 4]>,
        idx: Vec<u32>,
    }
    let land = Outland::new(t);
    let stands = ValueNoise::new(4244);
    let mut all: Vec<Cards> = (0..FAR_TREES.len() * SECTORS * HUES).map(|_| Cards::default()).collect();
    let first = if more { TRIES + ON_RIDGES } else { 0 };
    for id in first..first + TRIES + ON_RIDGES {
        let on_ridge = id >= first + TRIES;
        let r = |salt| hash01(0x2000_0000 + id, salt);
        let dist = if on_ridge { TO + (LAST_RIDGE - TO) * r(201) } else { FROM + (TO - FROM) * r(201).powf(1.7) };
        let around = r(200);
        if on_ridge && !more && !land.on_ridge(around, dist) {
            continue;
        }
        let (at, woods) = land.at(around, dist);
        // In the open they stand in clumps, and a few alone.
        let clump = stands.noise(Vec2::new(at.x, at.z) / 75.0) * 0.7 + stands.noise(Vec2::new(at.x, at.z) / 31.0) * 0.3;
        let alone = 0.003 + 0.20 * (clump - 0.38).max(0.0);
        if r(202) > (woods * 1.5 - 0.25 + 0.5 * clump * woods).max(alone) {
            continue;
        }
        // Cedars were planted on the slopes; broad-leaved trees grow in clumps.
        let kind = match r(203) + 0.25 * (at.x / 90.0).sin() * (at.z / 70.0).cos() {
            k if k < 0.42 => 0,
            k if k < 0.66 => 1,
            _ => 2,
        };
        let (_, [left, top, w, h], size) = FAR_TREES[kind];
        // Fewer stand for more, further out.
        let size = size * (0.75 + 0.55 * r(204)) * if on_ridge { 1.35 } else { 1.0 + dist / 2200.0 };
        let sector = (around * SECTORS as f32) as usize % SECTORS;
        let m = &mut all[(kind * SECTORS + sector) * HUES + (r(205) * HUES as f32) as usize % HUES];
        // Those furthest off are seen from the field, which is one side only.
        for k in 0..if on_ridge { 1 } else { 3 } {
            let turn = if on_ridge { at.x.atan2(-at.z) } else { r(206) * 3.0 };
            let side = Vec2::from_angle(turn + k as f32 * std::f32::consts::PI / 3.0) * size.x * 0.5;
            let base = m.pos.len() as u32;
            for (s, y) in [(-1.0, 0.0), (1.0, 0.0), (1.0, 1.0), (-1.0, 1.0)] {
                m.pos.push([at.x + side.x * s, at.y - 0.4 + size.y * y, at.z + side.y * s]);
                // Lit as a round crown, not as a card.
                m.nor.push(Vec3::new(side.x * s, size.x * (0.20 + 0.45 * y), side.y * s).normalize().to_array());
                m.uv.push([(left + 5.0 + (w - 10.0) * (0.5 + 0.5 * s)) / 1024.0, (top + 5.0 + (h - 8.0) * (1.0 - y)) / 3072.0]);
                // Drawn for the camera only, and too far to see the wind in.
                m.sway.push([1.0, 0.0]);
                m.col.push([0.45 + 0.55 * y, 1.0, 0.0, 1.0]);
            }
            m.idx.extend([0, 1, 2, 0, 2, 3].map(|i| base + i));
        }
    }
    let made = all.into_iter().enumerate().filter(|(_, m)| !m.idx.is_empty());
    made.map(|(i, m)| {
        let mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, m.pos)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, m.nor)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, m.uv)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_1, m.sway)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, m.col)
            .with_inserted_indices(Indices::U32(m.idx));
        (FAR_TREES[i / (SECTORS * HUES)].0, i as u32, mesh)
    })
    .collect()
}

/// What has become of a plant at this time of year; nothing, for some.
fn in_season(season: Season, g: Growth) -> Option<Growth> {
    let roll = hash01(g.seed, 21);
    let (plant, scale) = match (season, g.plant) {
        // Mountain cherries stand out from the woods only in bloom.
        (Season::Spring, Plant::Broadleaf) if roll < 0.38 => (Plant::Cherry, 1.0),
        (Season::Summer | Season::Autumn, Plant::Cherry) => (Plant::Maple, 1.0),
        (Season::Autumn, Plant::Broadleaf) if roll < 0.60 => (Plant::Maple, 1.15),
        (Season::Autumn, Plant::Flowers) if roll < 0.75 => return None,
        (Season::Winter, Plant::Flowers | Plant::Fern) => return None,
        (Season::Winter, Plant::Broadleaf | Plant::Cherry | Plant::Maple) => (Plant::Bare, 1.0),
        (Season::Winter, Plant::Bush | Plant::Sapling) if roll < 0.7 => (Plant::Bare, 0.20),
        (_, plant) => (plant, 1.0),
    };
    // One that grew up in a dense wood stays the taller one.
    Some(Growth { plant, scale: g.scale * scale, shape: g.shape.map(|s| s % plant.shapes()), ..g })
}

/// Cloth in a clan's colour, in the same format as `tint`.
/// Scorched, from 0 to 1. No colour at all is what tells the shader.
pub(crate) fn burnt_tint(how: f32) -> MeshTag {
    MeshTag::new(((how.clamp(0.0, 1.0) * 255.0) as u32) << 24)
}

fn clan_tint(c: [f32; 4]) -> u32 {
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0) as u32;
    // The cloth itself is not quite white.
    (byte(c[0] * 0.8) | byte(c[1] * 0.8) << 8 | byte(c[2] * 0.8) << 16) & !BLENDING
}

/// Tint of the leaves, halved so that it can brighten; then moss on rocks, or
/// how well trodden other things are, so that no snow stays on them.
fn tint(g: &Growth, season: Season) -> u32 {
    // From bluish to yellowish green, and from dark to light.
    let warm = if g.plant == Plant::Cherry { 0.0 } else { g.hue - 0.5 };
    let light = 1.35 + 0.45 * hash01(g.seed, 19);
    // Neighbours grew on the same soil: whole stands are fresher or duller.
    let stand = ValueNoise::new(77).noise(g.at / 38.0);
    let c = Vec3::new(1.0 + 0.5 * warm + 0.14 * stand, 1.0 + 0.10 * warm + 0.05 * stand, 1.0 - 0.5 * warm - 0.10 * stand) * light;
    let last = match g.plant {
        Plant::Rock | Plant::Crag => hash01(g.seed, 20),
        Plant::Bridge => 0.85,
        Plant::Campfire => 1.0,
        Plant::Reeds | Plant::Grass => 0.9,
        _ => 0.0,
    };
    let pick = hash01(g.seed, 23);
    let own = |colors: [Vec3; 3]| colors[(pick * 2.999) as usize].lerp(colors[1], 0.35 * g.hue) * (0.8 + 0.4 * hash01(g.seed, 24));
    let c = match (season, g.plant) {
        (Season::Autumn, Plant::Maple) => own([Vec3::new(1.25, 0.24, 0.13), Vec3::new(1.38, 0.50, 0.16), Vec3::new(1.38, 0.88, 0.24)]),
        (Season::Spring, Plant::Maple) => own([Vec3::new(0.55, 0.85, 0.22), Vec3::new(0.62, 0.90, 0.25), Vec3::new(0.95, 0.50, 0.25)]),
        (_, Plant::Maple) => own([Vec3::new(0.32, 0.55, 0.16), Vec3::new(0.38, 0.60, 0.18), Vec3::new(0.45, 0.62, 0.18)]),
        (_, Plant::Bare) => Vec3::ONE,
        (Season::Autumn, Plant::Broadleaf | Plant::Bush | Plant::Sapling) => {
            own([Vec3::new(2.0, 1.25, 0.55), Vec3::new(1.8, 1.30, 0.70), Vec3::new(2.0, 0.90, 0.45)])
        }
        (Season::Autumn, Plant::Grass | Plant::Reeds | Plant::Fern) => Vec3::new(1.9, 1.35, 0.75) * (0.85 + 0.3 * pick),
        (Season::Winter, Plant::Grass | Plant::Reeds | Plant::Bush | Plant::Sapling) => Vec3::new(1.9, 1.40, 1.0) * (0.75 + 0.3 * pick),
        // Under a blue sky needles look bluer than they are.
        (_, Plant::Cedar | Plant::Pine) => c * Vec3::new(1.14, 1.02, 0.66),
        // Pink turns lilac in the blue light of the shade.
        (_, Plant::Cherry) => light * Vec3::new(1.08, 1.0, 0.80),
        // Oak, chestnut, camphor and others, which only their greens tell apart.
        (Season::Spring | Season::Summer, Plant::Broadleaf) => {
            let kind = [Vec3::new(1.12, 1.08, 0.70), Vec3::new(0.84, 0.92, 0.80), Vec3::new(1.02, 0.98, 0.94)][(pick * 2.999) as usize];
            c * kind * if season == Season::Spring { Vec3::new(1.10, 1.14, 0.85) } else { Vec3::ONE }
        }
        (Season::Spring, Plant::Bush | Plant::Grass | Plant::Sapling) => c * Vec3::new(1.10, 1.14, 0.85),
        _ => c,
    };
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0) as u32;
    (byte(c.x / 2.0) | byte(c.y / 2.0) << 8 | byte(c.z / 2.0) << 16 | byte(last) << 24) & !BLENDING
}

/// The lowest bit of blue, which nobody misses, says that a plant is changing to
/// another model; the last byte is then how far it has got, and the next bit is
/// set on the old model.
const BLENDING: u32 = 1 << 16;
const LEAVING: u32 = 1 << 17;
/// Together with the first: leaves and branches are left out, and the last byte
/// says how many of them stay. See `see_through.rs`.
const THINNED: u32 = 1 << 18;

/// Whether a plant changes to another model or has lost leaves.
pub(crate) fn is_blending(tag: u32) -> bool {
    tag & BLENDING != 0
}

/// The tag of a tree of whose leaves a share is left.
pub(crate) fn thinned_tag(tag: u32, left: f32) -> u32 {
    blend_tags(tag, left)[0] | THINNED
}

/// The tags of the new and the old model once the new one has a share of the
/// pixels.
fn blend_tags(tag: u32, share: f32) -> [u32; 2] {
    let new = tag & 0xffff & !LEAVING | tag & 0xf8_0000 | BLENDING | ((share.clamp(0.0, 1.0) * 255.0) as u32) << 24;
    [new, new | LEAVING]
}

/// A plant that is changing to another model. Its old one is a child of it.
pub struct Blend {
    plant: Entity,
    old: Entity,
    tag: u32,
    age: f32,
}

impl Blend {
    /// Seconds that it takes.
    const TIME: f32 = 0.35;
    /// So many at once at most; the others change in one step.
    const MOST: usize = 400;
}

/// The shape of a fence when it is broken, and how trodden the ground has to be
/// for that. Men only climb a palisade: it stays, but suffers.
fn breaks(plant: Plant) -> Option<(usize, u8)> {
    match plant {
        Plant::Fence => Some((1, 10)),
        Plant::Palisade => Some((2, 110)),
        _ => None,
    }
}

/// Fences go down where men and horses went through them.
pub(crate) fn break_fences(
    time: Res<Time>,
    traces: Res<Traces>,
    models: Res<NatureModels>,
    mut wait: Local<f32>,
    mut broke: MessageWriter<FenceBroken>,
    mut q: Query<(&mut Planted, &Transform, &mut Mesh3d)>,
) {
    *wait -= time.delta_secs();
    if *wait > 0.0 {
        return;
    }
    *wait = 0.5;
    for (mut p, tf, mut mesh) in &mut q {
        let Some((broken, limit)) = breaks(p.plant).filter(|(broken, _)| !p.outside && p.shape != *broken) else { continue };
        let (at, along) = (tf.translation, tf.rotation * Vec3::X * 2.4);
        let flat = |v: Vec3| Vec2::new(v.x, -v.z);
        if traces.worn(flat(at - along), flat(at + along)) >= limit {
            p.shape = broken;
            broke.write(FenceBroken { pos: flat(at) });
            mesh.0 = models.meshes[p.plant as usize][broken][p.level].clone();
        }
    }
}

/// The material of a plant far off, or near.
type PlantMaterial = (Option<&'static MeshMaterial3d<NatureMaterial>>, Option<&'static MeshMaterial3d<NearMaterial>>);

/// Gives every plant the level of detail for its distance, and blends from one
/// to the next.
pub fn plant_levels(
    models: Res<NatureModels>,
    tuning: Res<RenderTuning>,
    mut counts: ResMut<LodCounts>,
    cam: Single<&GlobalTransform, With<MainCam>>,
    time: Res<Time<Real>>,
    mut commands: Commands,
    (mut last, mut blends): (Local<(Vec3, usize)>, Local<Vec<Blend>>),
    mut tags: Query<&mut MeshTag>,
    mut q: Query<(Entity, &mut Planted, &Transform, &mut Mesh3d, PlantMaterial, &mut Visibility)>,
) {
    blends.retain_mut(|b| {
        b.age += time.delta_secs();
        let Ok([mut new, mut old]) = tags.get_many_mut([b.plant, b.old]) else { return false };
        if b.age >= Blend::TIME {
            new.value = b.tag;
            commands.entity(b.old).despawn();
            return false;
        }
        [new.value, old.value] = blend_tags(b.tag, b.age / Blend::TIME);
        true
    });
    let (eye, count) = (cam.translation(), q.iter().len());
    // When the camera jumps, or the plants are new, there is nothing to blend from.
    let steady = eye.distance(last.0) < 12.0 && count == last.1;
    if eye.distance(last.0) < 1.0 && count == last.1 && !tuning.is_changed() {
        return;
    }
    *last = (eye, count);
    counts.plants = [0; LEVELS];
    for (e, mut p, tf, mut mesh, (far, near), mut vis) in &mut q {
        let d = tf.translation.distance(eye);
        // Backing out of the map, the camera would end up inside a tree or house.
        let clear = !p.outside || d > 17.0;
        let seen = tuning.plants && clear && d < p.plant.reach() * tf.scale.x.max(0.5);
        vis.set_if_neq(if seen { Visibility::Inherited } else { Visibility::Hidden });
        // At sea plants have another material, and all are far off.
        let ours = near.is_some() || far.is_some_and(|m| Some(&m.0) == models.material.as_ref());
        if let (Some(far_one), Some(near_one), true) = (&models.material, &models.near, ours) {
            let close = NEAR_PLANTS.level(d, near.is_none() as usize) == 0;
            if close && near.is_none() {
                commands.entity(e).remove::<MeshMaterial3d<NatureMaterial>>().insert(MeshMaterial3d(near_one.clone()));
            } else if !close && far.is_none() {
                commands.entity(e).remove::<MeshMaterial3d<NearMaterial>>().insert(MeshMaterial3d(far_one.clone()));
            }
        }
        let plan = match p.plant {
            p if p.is_castle_building() => BUILDING_LODS,
            p if p.reach().is_infinite() => TREE_LODS,
            _ => LOW_LODS,
        };
        let level = plan.level(d / (tf.scale.x * tuning.plant_lods), p.level);
        if level != p.level {
            p.level = level;
            let free = blends.len() < Blend::MOST && tags.get(e).is_ok_and(|t| !is_blending(t.value));
            let blend = steady && seen && free && p.plant.blends();
            if let (true, Ok(mut tag)) = (blend, tags.get_mut(e)) {
                let [new, old] = blend_tags(tag.value, 0.0);
                let model = (mesh.clone(), MeshTag::new(old), NotShadowCaster, Transform::default());
                let mut old = commands.spawn((model, ChildOf(e)));
                match (far, near) {
                    (Some(m), _) => old.insert(m.clone()),
                    (_, Some(m)) => old.insert(m.clone()),
                    _ => &mut old,
                };
                let old = old.id();
                blends.push(Blend { plant: e, old, tag: tag.value, age: 0.0 });
                tag.value = new;
            }
            mesh.0 = models.meshes[p.plant as usize][p.shape][level].clone();
        }
        counts.plants[level] += seen as u32;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seasons_dress_the_trees() {
        let all = |season, plant| -> Vec<Plant> {
            (0..200).filter_map(|k| in_season(season, Growth::new(plant, Vec2::ZERO, k, 1.0))).map(|g| g.plant).collect()
        };
        assert!(
            Season::ALL.into_iter().all(|s| all(s, Plant::Cherry).contains(&Plant::Cherry) == (s == Season::Spring)),
            "only spring blooms"
        );
        assert!(all(Season::Autumn, Plant::Broadleaf).contains(&Plant::Maple));
        assert!(all(Season::Winter, Plant::Broadleaf).iter().all(|p| *p == Plant::Bare));
        assert!(all(Season::Winter, Plant::Flowers).is_empty());
        assert!(Season::ALL.into_iter().all(|s| all(s, Plant::Cedar) == [Plant::Cedar; 200]), "evergreen");
    }

    #[test]
    fn plants_blend_without_losing_their_colour() {
        for (plant, id) in Plant::ALL.into_iter().flat_map(|p| (0..50).map(move |k| (p, k))) {
            for season in Season::ALL {
                let tag = tint(&Growth::new(plant, Vec2::new(id as f32 * 9.0, 3.0), id, 1.0), season);
                assert_eq!(tag & BLENDING, 0, "{plant:?} would have holes");
                assert!(!plant.blends() || tag >> 24 == 0, "{plant:?} needs its last byte");
            }
        }
        let [new, old] = blend_tags(0x00ff_80c0, 0.5);
        assert_eq!((new & 0xf8_ffff, new >> 24), (0xf8_80c0, 127));
        assert_eq!((new & BLENDING, new & LEAVING), (BLENDING, 0));
        assert_eq!(old, new | LEAVING, "what one leaves out the other draws");
        assert_eq!(new & THINNED, 0, "wood blends too");
        assert_eq!(thinned_tag(0x00ff_80c0, 0.5), new | THINNED);
    }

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
        let copses = copses(&t);
        assert!(copses.iter().any(|g| g.plant.is_tree()), "trees in the open");
        for g in &copses {
            assert!(matches!(t.kind_at(g.at), TerrainKind::Grass | TerrainKind::Rough), "{g:?}");
        }
    }
}
