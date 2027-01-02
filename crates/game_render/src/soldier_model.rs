//! Soldiers made in Blender: ashigaru, samurai, cavalry and the general.
//!
//! `tools/blender/build.py` writes the models at five levels of detail and
//! bakes their animation to a texture. The vertex shader reads the pose from
//! it, so thousands of men who all move differently still draw in a few
//! batches. All it needs per man is a texel in the table of `roster.rs`, which
//! his mesh tag points to; [`Motion`] makes the part that says what he does.
//!
//! Without the files the game falls back to the box soldiers in `meshes.rs`.
use crate::meshes::Kind;
use crate::roster::Roster;
use crate::stage::hash01;
use bevy::asset::{embedded_asset, LoadState};
use bevy::camera::primitives::Aabb;
use bevy::gltf::GltfAssetLabel;
use bevy::image::{ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor};
use bevy::pbr::{ExtendedMaterial, MaterialExtension};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::shader::ShaderRef;
use game_core::state::Content;
use serde::Deserialize;
use sim_core::{Battle, Soldier, SoldierId};
use std::collections::HashMap;
use std::path::Path;

pub type ModelMaterial = ExtendedMaterial<StandardMaterial, ModelExt>;

pub struct SoldierModelPlugin;

impl Plugin for SoldierModelPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "soldier_model.wesl");
        app.add_plugins(MaterialPlugin::<ModelMaterial>::default()).init_resource::<SoldierModels>().init_resource::<Roster>();
    }
}

const SHADER: &str = "embedded://game_render/soldier_model.wesl";

/// Bindings start at 100, clear of the standard material's.
#[derive(Asset, AsBindGroup, TypePath, Clone, Debug)]
pub struct ModelExt {
    #[uniform(100)]
    params: ModelParams,
    #[texture(101, sample_type = "float", filterable = false)]
    animation: Handle<Image>,
    #[texture(102)]
    #[sampler(103)]
    color: Handle<Image>,
    #[texture(104)]
    surface: Handle<Image>,
    /// Where men stand, see contact.rs.
    #[texture(105)]
    contact: Handle<Image>,
    /// A texel for every man, see roster.rs.
    #[texture(106, sample_type = "u_int")]
    roster: Handle<Image>,
}

#[derive(ShaderType, Clone, Debug)]
struct ModelParams {
    clans: [Vec4; 2],
    /// x: how wet everybody is. y: 1 if they ride.
    weather: Vec4,
    clips: [Vec4; Clip::COUNT],
}

impl MaterialExtension for ModelExt {
    fn vertex_shader() -> ShaderRef {
        SHADER.into()
    }
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }
    /// Shadows and the depth prepass have to bend the same way.
    fn prepass_vertex_shader() -> ShaderRef {
        SHADER.into()
    }
}

/// What a soldier can be doing. The order is `CLIPS` in `tools/blender/motion.py`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Clip {
    #[default]
    Stand,
    Guard,
    Walk,
    Run,
    Attack,
    AttackB,
    AttackC,
    Parry,
    Hit,
    Shoot,
    Reload,
    Rout,
    Cheer,
    FidgetA,
    FidgetB,
    /// Against a blow from above.
    ParryB,
    Dodge,
    /// Bowled over and up again; a horse rears.
    Knockdown,
    /// Hand over hand up a wall or a ladder.
    Climb,
    /// At a rope or a ram.
    Haul,
    /// Down from a wall, arms and legs flying.
    Fall,
    /// At an oar.
    Row,
    Swim,
    /// Falling overboard.
    Tumble,
    /// Marching when tired, when badly wounded, and right at the enemy.
    Trudge,
    Limp,
    Charge,
    StandB,
    GuardB,
    AttackD,
    /// Turned aside by a blow, and doubled up.
    HitB,
    HitC,
    /// His blow was parried; only the second half shows.
    Rebound,
    /// Everything from here on is a death.
    DeathBack,
    DeathFront,
    DeathSide,
    DeathKnees,
    /// Thrown back through the air.
    DeathFlung,
    DeathSpin,
    DeathSlump,
    /// Out of the saddle, over the croup or to the side, while the horse runs
    /// on. For men on foot the same as falling back and sideways.
    DeathTipped,
    DeathToppled,
}

impl Clip {
    const COUNT: usize = 42;
    const ALL: [Clip; Clip::COUNT] = {
        use Clip::*;
        [
            Stand,
            Guard,
            Walk,
            Run,
            Attack,
            AttackB,
            AttackC,
            Parry,
            Hit,
            Shoot,
            Reload,
            Rout,
            Cheer,
            FidgetA,
            FidgetB,
            ParryB,
            Dodge,
            Knockdown,
            Climb,
            Haul,
            Fall,
            Row,
            Swim,
            Tumble,
            Trudge,
            Limp,
            Charge,
            StandB,
            GuardB,
            AttackD,
            HitB,
            HitC,
            Rebound,
            DeathBack,
            DeathFront,
            DeathSide,
            DeathKnees,
            DeathFlung,
            DeathSpin,
            DeathSlump,
            DeathTipped,
            DeathToppled,
        ]
    };

    /// Riders neither climb nor haul nor swim: in their tables, the other gaits
    /// of the horse take those places, and what it does without a rider.
    const TROT: Clip = Clip::Climb;
    const CANTER: Clip = Clip::Haul;
    const GRAZE: Clip = Clip::Swim;
    /// Nor do they row, go overboard, limp or stand guard in more than one way.
    const LOOK_LEFT: Clip = Clip::Row;
    const LOOK_RIGHT: Clip = Clip::Tumble;
    const SHAKE: Clip = Clip::Limp;
    const DROOP: Clip = Clip::GuardB;
    /// From slow to fast.
    const GAITS: [Clip; 4] = [Clip::Walk, Clip::TROT, Clip::CANTER, Clip::Run];

    fn name(self, mounted: bool) -> &'static str {
        match self {
            Clip::TROT if mounted => return "trot",
            Clip::CANTER if mounted => return "canter",
            Clip::GRAZE if mounted => return "graze",
            Clip::LOOK_LEFT if mounted => return "look_left",
            Clip::LOOK_RIGHT if mounted => return "look_right",
            Clip::SHAKE if mounted => return "shake",
            Clip::DROOP if mounted => return "droop",
            _ => {}
        }
        [
            "stand",
            "guard",
            "walk",
            "run",
            "attack",
            "attack_b",
            "attack_c",
            "parry",
            "hit",
            "shoot",
            "reload",
            "rout",
            "cheer",
            "fidget_a",
            "fidget_b",
            "parry_b",
            "dodge",
            "knockdown",
            "climb",
            "haul",
            "fall",
            "row",
            "swim",
            "tumble",
            "trudge",
            "limp",
            "charge",
            "stand_b",
            "guard_b",
            "attack_d",
            "hit_b",
            "hit_c",
            "rebound",
            "death_back",
            "death_front",
            "death_side",
            "death_knees",
            "death_flung",
            "death_spin",
            "death_slump",
            "death_tipped",
            "death_toppled",
        ][self as usize]
    }

    /// Seconds a turn takes, for clips that the shader runs on its own: men
    /// who only stand there then cost no updates.
    fn own_time(self, mounted: bool) -> f32 {
        match self {
            Clip::GRAZE if mounted => 6.5,
            Clip::LOOK_RIGHT if mounted => 0.0,
            Clip::DROOP if mounted => 2.6,
            Clip::Stand => 4.2,
            Clip::StandB => 5.1,
            Clip::Guard => 2.3,
            Clip::GuardB => 2.7,
            Clip::Cheer => 1.9,
            Clip::Swim => 2.4,
            Clip::Tumble => 0.7,
            _ => 0.0,
        }
    }
}

/// `assets/models/soldiers.ron`.
#[derive(Deserialize, Debug)]
pub struct ClipTable {
    pub bones: u32,
    /// By model, in the order of [`Clip`].
    pub clips: HashMap<String, Vec<ClipEntry>>,
}

#[derive(Deserialize, Debug)]
pub struct ClipEntry {
    pub name: String,
    /// First row in the animation texture.
    pub first: u32,
    pub frames: u32,
    pub loops: bool,
    /// Metres covered by one turn.
    pub stride: f32,
}

impl ClipTable {
    pub fn load(assets: &Path) -> Result<ClipTable, String> {
        let path = assets.join("models/soldiers.ron");
        let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let table: ClipTable = ron::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        for figure in Figure::ALL {
            let names: Vec<_> = table.clips.get(figure.name()).into_iter().flatten().map(|c| c.name.as_str()).collect();
            if names != Clip::ALL.map(|c| c.name(figure.mounted())) {
                return Err(format!("{}: unexpected clips for {}: {names:?}", path.display(), figure.name()));
            }
        }
        Ok(table)
    }
}

/// The models there are, as in `MODELS` in `tools/blender/soldiers.py`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Figure {
    YariAshigaru,
    YumiAshigaru,
    TeppoAshigaru,
    YariSamurai,
    KatanaSamurai,
    NaginataSamurai,
    YumiSamurai,
    YariCavalry,
    BowCavalry,
    General,
    /// Of the general's mounted bodyguard.
    Hatamoto,
    NaginataMonk,
    YumiMonk,
    TeppoSamurai,
    KatanaCavalry,
}

/// What men may have on their heads.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Wardrobe {
    Ashigaru,
    /// The crest on a samurai's helmet.
    Samurai,
    Monk,
    /// Only what the model has anyway.
    Own,
}

impl Figure {
    pub const COUNT: usize = 15;
    pub const ALL: [Figure; Figure::COUNT] = {
        use Figure::*;
        [
            YariAshigaru,
            YumiAshigaru,
            TeppoAshigaru,
            YariSamurai,
            KatanaSamurai,
            NaginataSamurai,
            YumiSamurai,
            YariCavalry,
            BowCavalry,
            General,
            Hatamoto,
            NaginataMonk,
            YumiMonk,
            TeppoSamurai,
            KatanaCavalry,
        ]
    };

    /// The model of a unit's men: that named after the unit, or for a unit
    /// without one the plainest who carry the same weapon.
    pub fn of(unit: &str, kind: Kind) -> Figure {
        match kind {
            // The unit is called after his bodyguard.
            Kind::General => Figure::General,
            _ => Figure::ALL.into_iter().find(|f| f.name() == unit).unwrap_or(match kind {
                Kind::Spear => Figure::YariAshigaru,
                Kind::Bow => Figure::YumiAshigaru,
                Kind::Gun => Figure::TeppoAshigaru,
                Kind::Sword => Figure::KatanaSamurai,
                Kind::Polearm => Figure::NaginataSamurai,
                Kind::CavSpear => Figure::YariCavalry,
                Kind::CavSword => Figure::KatanaCavalry,
                Kind::CavBow => Figure::BowCavalry,
                Kind::General => Figure::General,
            }),
        }
    }

    pub fn name(self) -> &'static str {
        [
            "yari_ashigaru",
            "yumi_ashigaru",
            "teppo_ashigaru",
            "yari_samurai",
            "katana_samurai",
            "naginata_samurai",
            "yumi_samurai",
            "yari_cavalry",
            "bow_cavalry",
            "general",
            "hatamoto",
            "naginata_monk",
            "yumi_monk",
            "teppo_samurai",
            "katana_cavalry",
        ][self as usize]
    }

    /// What the officers of a unit wear: ashigaru are led by samurai, with the
    /// same weapon.
    pub fn officer(self) -> Figure {
        match self {
            Figure::YariAshigaru => Figure::YariSamurai,
            Figure::YumiAshigaru => Figure::YumiSamurai,
            Figure::TeppoAshigaru => Figure::TeppoSamurai,
            other => other,
        }
    }

    pub fn mounted(self) -> bool {
        matches!(self, Figure::YariCavalry | Figure::BowCavalry | Figure::KatanaCavalry | Figure::General | Figure::Hatamoto)
    }

    /// Which headgear men of this model choose from.
    pub fn wardrobe(self) -> Wardrobe {
        match self {
            Figure::YariAshigaru | Figure::YumiAshigaru | Figure::TeppoAshigaru => Wardrobe::Ashigaru,
            Figure::General => Wardrobe::Own,
            Figure::NaginataMonk | Figure::YumiMonk => Wardrobe::Monk,
            _ => Wardrobe::Samurai,
        }
    }

    /// Room for every pose. The mesh's own bounds are those of the resting
    /// pose, with the weapon at the feet; a levelled spear reaches three metres
    /// ahead, and riders fall beside their horse.
    pub fn bounds(self) -> Aabb {
        let (min, max) = if self.mounted() {
            (Vec3::new(-3.0, -0.3, -4.0), Vec3::new(1.8, 5.0, 3.0))
        } else {
            (Vec3::new(-1.5, -0.3, -3.6), Vec3::new(1.5, 4.4, 3.2))
        };
        Aabb::from_min_max(min, max)
    }
}

/// Levels of detail of each model.
pub const LEVELS: usize = 5;

#[derive(Resource)]
pub struct SoldierModels {
    table: Option<ClipTable>,
    meshes: [[Handle<Mesh>; LEVELS]; Figure::COUNT],
    animation: Handle<Image>,
    color: Handle<Image>,
    surface: Handle<Image>,
}

impl FromWorld for SoldierModels {
    /// Starts loading, so that the first battle doesn't wait for it.
    fn from_world(world: &mut World) -> Self {
        let table = ClipTable::load(&world.resource::<Content>().assets).inspect_err(|e| warn!("no soldier models: {e}")).ok();
        let assets = world.resource::<AssetServer>();
        let mesh = |figure: Figure, level: usize| {
            let path = format!("models/{}_{level}.glb", figure.name());
            assets.load(GltfAssetLabel::Primitive { mesh: 0, primitive: 0 }.from_asset(path))
        };
        // Sleeves, skirts and flanks are mostly seen at a slant. The shader reads
        // both textures with the sampler of the first.
        let sharp = |s: &mut ImageLoaderSettings| {
            s.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor { anisotropy_clamp: 4, ..ImageSamplerDescriptor::linear() });
        };
        SoldierModels {
            table,
            meshes: Figure::ALL.map(|f| std::array::from_fn(|level| mesh(f, level))),
            animation: assets.load("textures/soldiers_anim.ktx2"),
            color: assets.load_builder().with_settings(sharp).load("textures/soldiers_color.ktx2"),
            // Slopes and roughness, not colours.
            surface: assets
                .load_builder()
                .with_settings(|s: &mut ImageLoaderSettings| s.is_srgb = false)
                .load("textures/soldiers_surface.ktx2"),
        }
    }
}

impl SoldierModels {
    /// Whether everything has arrived, and none of it is missing.
    pub fn ready(&self, assets: &AssetServer) -> bool {
        let loaded = |id| matches!(assets.load_state(id), LoadState::Loaded);
        self.table.is_some()
            && self.meshes.iter().flatten().all(|m| loaded(m.id().untyped()))
            && [&self.animation, &self.color, &self.surface].iter().all(|t| loaded(t.id().untyped()))
    }

    pub fn mesh(&self, figure: Figure, level: usize) -> &Handle<Mesh> {
        &self.meshes[figure as usize][level]
    }

    /// The material of everyone with this model, for armies in these colours,
    /// `wetness` 1 in the rain.
    pub fn material(
        &self,
        figure: Figure,
        clans: [LinearRgba; 2],
        wetness: f32,
        contact: &Handle<Image>,
        roster: &Handle<Image>,
    ) -> Option<ModelMaterial> {
        let clips = &self.table.as_ref()?.clips[figure.name()];
        let row = |clip: Clip| {
            let c = &clips[clip as usize];
            Vec4::new(c.first as f32, c.frames as f32, c.loops as u32 as f32, clip.own_time(figure.mounted()))
        };
        Some(ModelMaterial {
            base: StandardMaterial::default(),
            extension: ModelExt {
                params: ModelParams {
                    clans: clans.map(|c| c.to_vec4()),
                    weather: Vec4::new(wetness, figure.mounted() as u32 as f32, 0.0, 0.0),
                    clips: Clip::ALL.map(row),
                },
                animation: self.animation.clone(),
                color: self.color.clone(),
                surface: self.surface.clone(),
                contact: contact.clone(),
                roster: roster.clone(),
            },
        })
    }

    pub fn pace(&self, figure: Figure) -> Pace {
        let clips = self.table.as_ref().map(|t| &t.clips[figure.name()]);
        let stride = |c: Clip| clips.map_or(1.0, |t| t[c as usize].stride);
        Pace { others: Pace::OTHERS.map(stride), ..Pace::new(Clip::GAITS.map(stride), figure.mounted()) }
    }
}

/// Seconds the simulation runs `attack_anim` and `fire_anim` for.
const ATTACK_TIME: f32 = 0.45;
const FIRE_TIME: f32 = 0.6;
/// Seconds a man reels from a blow.
const HIT_TIME: f32 = 0.4;

/// Seconds to go from one clip to the next. Blows come suddenly; getting back
/// on guard, setting off and coming to a halt take a moment.
fn fade_time(from: Clip, to: Clip) -> f32 {
    use Clip::*;
    match (from, to) {
        (_, Rebound) => 0.06,
        (_, Hit | HitB | HitC | Knockdown | DeathFlung) => 0.09,
        (_, Attack | AttackB | AttackC | AttackD | Parry | ParryB | Dodge | Shoot) => 0.13,
        (_, to) if to as u32 >= DeathBack as u32 => 0.16,
        // Clips of blows end before the weapon is back; the rest happens here.
        (Attack | AttackB | AttackC | AttackD | Rebound, Guard | GuardB) => 0.45,
        (Hit | HitB | HitC | Parry | ParryB, Guard | GuardB) => 0.36,
        (Stand | StandB | Guard | GuardB | Cheer | FidgetA | FidgetB | Reload, _)
        | (_, Stand | StandB | Cheer | FidgetA | FidgetB | Reload) => 0.38,
        _ => 0.26,
    }
}

/// Fatigue from which men drag their feet, and health below which they limp.
const WEARY: f32 = 0.55;
const LAME: f32 = 0.45;
/// Seconds a man keeps to one way of standing before he may take up the other.
const SHIFT_EVERY: f32 = 21.0;

/// A man standing about may shift his feet once in this many seconds.
const FIDGET_EVERY: f32 = 13.0;
const FIDGET_TIME: f32 = 3.4;
/// Horses are more restless. Seconds they take to look aside, and to shake
/// head and mane.
const RESTLESS_EVERY: f32 = 9.0;
const LOOK_TIME: f32 = 4.2;
const SHAKE_TIME: f32 = 2.4;
/// Metres of wall that a turn of the climb covers; see `climb` in motion.py.
const CLIMB_STRIDE: f32 = 0.9;
/// Seconds for one heave on a rope, the same as a blow of the ram takes.
const HAUL_TIME: f32 = 2.417;
/// Seconds into an attack at which every blow lands, and every defence meets it.
const LANDS: f32 = 0.225;
/// Stunned for longer than this, a man may have been knocked off his feet.
const FLOORED: f32 = 0.75;

/// Seconds a horse takes from one gait to the next, and keeps to it at least.
/// It never changes again before the last change is done.
const GAIT_FADE: f32 = 0.45;
const GAIT_HOLD: f32 = 0.50;
/// Speeds at which a horse's strides are as long as in its clips. Faster, it
/// reaches out further, and slower, less far: by this power of the speed, and
/// so little that no hoof is seen to slide.
const AT_EASE: [f32; 4] = [2.5, 4.5, 7.2, 11.0];
const REACH: f32 = 0.3;

/// When each hoof of a horse pushes off in a turn of the trot, the canter and
/// the gallop, and where: metres to the right and ahead. As in `gait` in
/// tools/blender/motion.py.
const PUSHES: [(Clip, [(f32, Vec2); 4]); 3] = {
    const fn at(x: f32, y: f32) -> Vec2 {
        Vec2::new(x, y)
    }
    [
        (Clip::TROT, [(0.30, at(-0.13, -0.99)), (0.31, at(0.13, 0.07)), (0.80, at(0.13, -0.99)), (0.81, at(-0.13, 0.07))]),
        (Clip::CANTER, [(0.48, at(-0.12, -1.00)), (0.73, at(0.12, -1.00)), (0.75, at(-0.12, 0.06)), (0.98, at(0.12, 0.06))]),
        (Clip::Run, [(0.44, at(-0.10, -1.00)), (0.55, at(0.10, -1.00)), (0.79, at(-0.10, 0.06)), (0.94, at(0.10, 0.06))]),
    ]
};
/// How far through any of its deaths a horse hits the ground.
const CRASH: f32 = 0.56;

/// What a horse did to the ground since the last frame.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tread {
    /// A hoof pushed off here, to the right and ahead of the horse's middle.
    Hoof(Vec2),
    /// The whole horse came down.
    Crash,
}

/// How a model gets about.
#[derive(Clone, Copy, Debug)]
pub struct Pace {
    /// Metres covered by one turn of each of [`Clip::GAITS`].
    strides: [f32; 4],
    /// From each gait to the next faster one: the speed in m/s below which he
    /// falls back, and that above which he changes up. The gap avoids flicker.
    changes: [(f32, f32); 3],
    /// Metres covered by one turn of each of [`Pace::OTHERS`].
    others: [f32; 4],
    mounted: bool,
}

impl Pace {
    /// Other ways to go at the pace of one of [`Clip::GAITS`].
    const OTHERS: [Clip; 4] = [Clip::Trudge, Clip::Limp, Clip::Charge, Clip::Rout];

    fn stride(&self, clip: Clip) -> f32 {
        let of = |clips: [Clip; 4], strides: [f32; 4]| clips.iter().position(|&c| c == clip).map(|i| strides[i]);
        of(Clip::GAITS, self.strides).or(of(Self::OTHERS, self.others)).unwrap_or(self.strides[0])
    }

    /// Horses march at 2.5 m/s, where a man already runs. In the ranks they
    /// canter at 6.7 m/s and gallop at 8.3, as they wait for each other.
    pub fn new(strides: [f32; 4], mounted: bool) -> Pace {
        // Men go straight from a walk to a run.
        let changes = if mounted { [(3.0, 3.5), (5.5, 6.2), (7.4, 7.9)] } else { [(1.9, 2.4); 3] };
        let [walk, .., run] = strides;
        Pace { strides, changes, others: [walk, walk, run, run], mounted }
    }

    /// The gait for a speed, coming from another.
    fn gait(&self, speed: f32, now: usize) -> usize {
        self.changes.iter().enumerate().filter(|(i, (down, up))| speed > if *i < now { *down } else { *up }).count()
    }

    /// How much longer a horse's strides are at this speed than in the clip.
    fn reach(&self, gait: usize, speed: f32) -> f32 {
        if self.mounted {
            (speed / AT_EASE[gait]).powf(REACH).clamp(0.9, 1.1)
        } else {
            1.0
        }
    }
}

/// What the simulation says about a man this frame.
#[derive(Clone, Copy, Default)]
pub struct Doing {
    /// Metres moved since the last frame, and speed in m/s.
    pub moved: f32,
    pub speed: f32,
    /// Seconds left of the blow or shot in progress, and until the next shot.
    pub attack: f32,
    pub fire: f32,
    pub reload: f32,
    pub hp: f32,
    /// In hand-to-hand fighting, or next to it.
    pub fighting: bool,
    /// How many times he has struck, for `attack_clip`.
    pub swing: u32,
    /// The latest blow aimed at him, while it lasts.
    pub struck: Option<Blow>,
    /// The blow he is striking has been parried.
    pub parried: bool,
    /// Share of his health that is left, and how tired his unit is, 0 to 1.
    pub health: f32,
    pub fatigue: f32,
    /// Running at an enemy who is near.
    pub charging: bool,
    /// Seconds before he recovers from a charge.
    pub stun: f32,
    /// His unit is running away, or has something to cheer about.
    pub routing: bool,
    pub cheering: bool,
    /// Seconds since the battle began.
    pub now: f32,
    /// Metres up a wall's face, and 0..1 of the way down from it.
    pub climbed: Option<f32>,
    pub falling: Option<f32>,
    /// At a ram or the ropes of an engine.
    pub hauling: bool,
    /// For a horse: where the nearest enemy is that it may look at, in radians
    /// to the left of straight ahead.
    pub notices: Option<f32>,
}

/// A blow in progress, as its victim sees it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Blow {
    pub by: u32,
    /// Which of the attacker's blows this is.
    pub swing: u32,
    /// Seconds until the attacker is done.
    pub left: f32,
    /// He sees it coming.
    pub front: bool,
}

/// Which way a man strikes, the same for himself and for whoever wards it off.
fn attack_clip(idx: u32, swing: u32) -> Clip {
    match hash01(idx.wrapping_add(swing.wrapping_mul(7919)), 51) {
        r if r < 0.32 => Clip::Attack,
        r if r < 0.56 => Clip::AttackB,
        r if r < 0.78 => Clip::AttackC,
        _ => Clip::AttackD,
    }
}

/// How the `idx`th man wards off a blow, if he does: by where it comes from.
/// His attacker asks as well, to know what becomes of his blow.
fn answer(idx: u32, by: u32, swing: u32) -> Option<Clip> {
    let roll = hash01(idx.wrapping_mul(31).wrapping_add(swing * 104_729 + by), 52);
    match attack_clip(by, swing) {
        _ if roll > 0.85 => None,
        _ if roll > 0.68 => Some(Clip::Dodge),
        Clip::AttackB | Clip::AttackD => Some(Clip::ParryB),
        Clip::AttackC if roll > 0.40 => Some(Clip::Dodge),
        _ => Some(Clip::Parry),
    }
}

/// How a man reels from a blow: thrown back, turned aside or doubled up. Shots
/// do any of these.
fn reeling_from(idx: u32, blow: Option<Blow>) -> Clip {
    match blow.map(|b| attack_clip(b.by, b.swing)) {
        Some(Clip::AttackB) => Clip::HitB,
        Some(Clip::AttackC) => Clip::HitC,
        Some(_) => Clip::Hit,
        None => [Clip::Hit, Clip::HitB, Clip::HitC][(hash01(idx, 55) * 3.0) as usize % 3],
    }
}

/// Who strikes at whom. The simulation settles a blow at the moment it starts,
/// and may forget its target right after.
#[derive(Default)]
pub struct Blows {
    /// By attacker: `attack_anim` in the last frame, and blows struck so far.
    swings: Vec<(f32, u32)>,
    /// By victim: the attacker and his blow.
    struck: Vec<Option<(SoldierId, u32)>>,
    /// By attacker: whether his latest blow is parried, and how many have drawn blood.
    parried: Vec<bool>,
    wounds: Vec<u32>,
    /// Everybody's health in the last frame.
    hp: Vec<f32>,
}

impl Blows {
    /// To be called once a frame, before asking for anything.
    pub fn follow(&mut self, b: &Battle) {
        if self.swings.len() != b.soldiers.len() {
            *self = Blows {
                swings: b.soldiers.iter().map(|s| (s.attack_anim, 0)).collect(),
                struck: vec![None; b.soldiers.len()],
                parried: vec![false; b.soldiers.len()],
                wounds: vec![0; b.soldiers.len()],
                hp: b.soldiers.iter().map(|s| s.hp).collect(),
            };
        }
        for (i, s) in b.soldiers.iter().enumerate() {
            let (before, count) = &mut self.swings[i];
            if s.attack_anim > *before {
                *count += 1;
                if let Some(t) = s.target {
                    let foe = &b.soldiers[t as usize];
                    self.struck[t as usize] = Some((i as SoldierId, *count));
                    let harmed = foe.hp < self.hp[t as usize] - 0.5;
                    self.wounds[i] += harmed as u32;
                    // As in `Motion::advance` of the man he strikes at.
                    let sees = foe.alive() && foe.stun <= 0.0 && faces(foe, s) && !b.units[foe.unit as usize].is_routing();
                    self.parried[i] = !harmed && sees && matches!(answer(t, i as u32, *count), Some(Clip::Parry | Clip::ParryB));
                }
            }
            *before = s.attack_anim;
        }
        for (hp, s) in self.hp.iter_mut().zip(&b.soldiers) {
            *hp = s.hp;
        }
    }

    /// Whether the blow that the `i`th man strikes is parried.
    pub fn parried(&self, i: usize) -> bool {
        self.parried[i]
    }

    /// How many of his blows have drawn blood.
    pub fn wounds(&self, i: usize) -> u32 {
        self.wounds[i]
    }

    pub fn swing(&self, i: usize) -> u32 {
        self.swings[i].1
    }

    /// The blow aimed at the `i`th man, `since_tick` seconds after the last tick.
    pub fn at(&self, b: &Battle, i: usize, since_tick: f32) -> Option<Blow> {
        let (by, swing) = self.struck[i]?;
        let (foe, s) = (&b.soldiers[by as usize], &b.soldiers[i]);
        let left = foe.attack_anim - since_tick;
        (left > 0.0 && self.swing(by as usize) == swing).then(|| Blow { by, swing, left, front: faces(s, foe) })
    }
}

/// What a horse does to the ground between two moments of a clip.
fn trodden(clip: Clip, from: f32, to: f32) -> Option<Tread> {
    if matches!(clip, Clip::DeathTipped | Clip::DeathToppled) {
        return None;
    }
    if clip as u32 >= Clip::DeathBack as u32 {
        return (from < CRASH && to >= CRASH).then_some(Tread::Crash);
    }
    // The flight has the hooves of the gallop.
    let clip = if clip == Clip::Rout { Clip::Run } else { clip };
    let (_, pushes) = PUSHES.iter().find(|p| p.0 == clip)?;
    // The stride starts over in between, or he stood still.
    let passed = |at: f32| if to >= from { from < at && at <= to } else { from < at || at <= to };
    pushes.iter().find(|p| passed(p.0)).map(|p| Tread::Hoof(p.1))
}

/// Whether a man sees what another does.
fn faces(s: &Soldier, foe: &Soldier) -> bool {
    s.facing.dot((foe.pos - s.pos).normalize_or_zero()) > 0.3
}

/// What killed a man, which decides how he falls.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cause {
    Blow,
    /// A horse at the gallop, or a man at a run.
    Charge,
    /// The same, so hard that his body flies.
    Thrown,
    Shot,
    /// Any of these, but his horse lives and runs on.
    Unhorsed,
}

/// How large the `idx`th man is: broad, tall and deep. Some are stout and some
/// are lean, whatever their height.
pub fn build_of(idx: u32, mounted: bool) -> Vec3 {
    let r = |salt| hash01(idx, salt) - 0.5;
    // Two rolls, so that most are of middling height.
    let size = 1.0 + 0.09 * (r(2) + r(20));
    if mounted {
        // Horses are not stretched.
        return Vec3::new(size, size * (1.0 + 0.03 * r(21)), size);
    }
    let stout = 1.0 + 0.15 * r(21);
    Vec3::new(size * stout, size * (1.0 + 0.05 * r(31)), size * (0.4 + 0.6 * stout))
}

/// What a man is doing, for the shader. Bits: 0-5 clip, 6-15 its time, 16-21
/// the clip before, 22-27 its time, 28-31 how much of it still shows.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Stance(pub u32);

impl Stance {
    /// Whether this is a body that has come to rest.
    pub fn is_settled(self) -> bool {
        self.0 & 63 >= Clip::DeathBack as u32 && self.0 >> 6 & 1023 == 1023 && self.0 >> 28 == 0
    }
}

/// A man's animation between frames: the clip he is in and the one he comes from.
#[derive(Clone, Copy, Default)]
pub struct Motion {
    clip: Clip,
    /// 0..1 through the clip.
    time: f32,
    from: (Clip, f32),
    /// 1 right after a change of clip, falling to 0 in `fade_time`.
    fade: f32,
    fade_time: f32,
    /// Smoothed speed, and position in the stride.
    speed: f32,
    phase: f32,
    /// Seconds until he feels a blow, and left of reeling from it.
    pain_in: f32,
    reeling: f32,
    /// How he reels.
    pain: Clip,
    hp: f32,
    /// Seconds the reload in progress takes in all; 0 before the first shot.
    reload: f32,
    last_reload: f32,
    /// The latest blow aimed at him, and how he answers it.
    met: Option<(u32, u32)>,
    defence: Option<Clip>,
    /// Seconds he lies on the ground in all; 0 while he keeps his feet.
    floored: f32,
    stun: f32,
    /// How he died, and seconds before the deadly blow lands.
    felled: Option<(Clip, f32)>,
    idx: u32,
    /// Keeps the ranks out of step with each other.
    offset: f32,
    mounted: bool,
    /// Seconds in the clip so far.
    held: f32,
    tread: Option<Tread>,
}

impl Motion {
    pub fn new(idx: u32) -> Motion {
        let offset = hash01(idx, 4);
        // Battles start with a short reload already running: no shot was fired.
        Motion { idx, offset, phase: offset, last_reload: f32::INFINITY, ..default() }
    }

    /// Advances by `dt` seconds of battle and packs the pose.
    pub fn advance(&mut self, d: Doing, pace: Pace, dt: f32) -> Stance {
        if d.moved > 0.0 {
            self.speed += (d.speed - self.speed) * (1.0 - (-10.0 * dt).exp());
        } else {
            self.speed *= (-10.0 * dt).exp();
        }
        // The simulation doesn't report blows received or how long a reload
        // takes; both show in what changes. A blow counts as soon as it starts,
        // but hurts when it lands.
        let hurt = d.hp < self.hp - 0.5;
        if hurt {
            self.reeling = HIT_TIME;
            self.pain = reeling_from(self.idx, d.struck);
            self.pain_in = d.struck.map_or(0.0, |b| (b.left - (ATTACK_TIME - LANDS)).max(0.0));
        } else if self.pain_in > 0.0 {
            self.pain_in -= dt;
        } else {
            self.reeling = (self.reeling - dt).max(0.0);
        }
        self.hp = d.hp;
        if d.reload > self.last_reload + 0.5 {
            self.reload = d.reload;
        }
        self.last_reload = d.reload;

        // A blow that did no harm was turned aside or dodged, if he saw it.
        let blow = d.struck.map(|b| (b.by, b.swing));
        if blow != self.met {
            self.met = blow;
            let sees = d.struck.filter(|b| b.front && !hurt && !d.routing && d.stun <= 0.0);
            self.defence = sees.and_then(|b| answer(self.idx, b.by, b.swing));
        }
        // A charge throws many off their feet, the harder the more.
        if d.stun > self.stun + 0.1 {
            let thrown = d.stun > FLOORED && hash01(self.idx.wrapping_add((d.now * 10.0) as u32), 54) < (d.stun - 0.5) * 0.9;
            self.floored = if thrown { d.stun } else { 0.0 };
            self.reeling = HIT_TIME;
            self.pain = Clip::Hit;
            self.pain_in = 0.0;
        }
        self.stun = d.stun;
        self.mounted = pace.mounted;

        let (clip, time) = if let Some(way) = d.falling {
            (Clip::Fall, (way * 0.9 + self.offset).fract())
        } else if let Some(up) = d.climbed.filter(|_| d.attack <= 0.0) {
            // By the height gained, so that hands and feet hold on.
            (Clip::Climb, (up / CLIMB_STRIDE + self.offset).fract())
        } else if d.hauling && self.speed < 0.6 {
            // In time with each other.
            (Clip::Haul, (d.now / HAUL_TIME + 0.06 * self.offset).fract())
        } else if d.stun > 0.0 && self.floored > 0.0 {
            (Clip::Knockdown, 1.0 - d.stun / self.floored)
        } else if d.attack > 0.0 {
            let way = 1.0 - d.attack / ATTACK_TIME;
            (if d.parried && way >= LANDS / ATTACK_TIME { Clip::Rebound } else { attack_clip(self.idx, d.swing) }, way)
        } else if d.fire > 0.0 {
            (Clip::Shoot, 1.0 - d.fire / FIRE_TIME)
        } else if self.reeling > 0.0 && self.pain_in <= 0.0 {
            (self.pain, 1.0 - self.reeling / HIT_TIME)
        } else if let (Some(defence), Some(blow)) = (self.defence, d.struck) {
            // On the attacker's clock, so that the weapons meet.
            (defence, 1.0 - blow.left / ATTACK_TIME)
        } else if self.speed > if d.fighting { 0.9 } else { 0.25 } {
            let now = self.gait_now();
            let gait = match now {
                _ if d.routing && !pace.mounted => 3,
                // A horse goes through every gait on its way, up and down.
                Some(now) if pace.mounted && self.held < GAIT_HOLD => now,
                Some(now) if pace.mounted => pace.gait(self.speed, now).clamp(now.saturating_sub(1), now + 1),
                _ => pace.gait(self.speed, now.unwrap_or(0)),
            };
            // By the distance actually covered, so that feet don't slide.
            let clip = match gait {
                3 if d.routing => Clip::Rout,
                0 if pace.mounted && self.weary(d.fatigue) => Clip::Trudge,
                _ if pace.mounted => Clip::GAITS[gait],
                0 if d.health > 0.0 && d.health < LAME => Clip::Limp,
                0 if self.weary(d.fatigue) => Clip::Trudge,
                3 if d.charging => Clip::Charge,
                _ => Clip::GAITS[gait],
            };
            self.phase = (self.phase + d.moved / (pace.stride(clip) * pace.reach(gait, self.speed))).fract();
            (clip, self.phase)
        } else if d.cheering {
            (Clip::Cheer, self.offset)
        } else if d.fighting {
            (if self.other_way(d.now, 56) { Clip::GuardB } else { Clip::Guard }, self.offset)
        } else if d.reload > 0.0 && self.reload > 0.0 {
            (Clip::Reload, 1.0 - d.reload / self.reload)
        } else if pace.mounted {
            self.at_rest(&d)
        } else {
            self.idle(d.now).unwrap_or((if self.other_way(d.now, 57) { Clip::StandB } else { Clip::Stand }, self.offset))
        };
        self.enter(clip, time, dt);
        self.stance()
    }

    /// What his horse did to the ground in this frame. Says so only once, as a
    /// body that has come to rest is no longer advanced.
    pub fn take_tread(&mut self) -> Option<Tread> {
        self.tread.take()
    }

    /// A rower at his oar, 0..1 through the stroke.
    pub fn row(&mut self, stroke: f32, dt: f32) -> Stance {
        self.enter(Clip::Row, stroke, dt);
        self.stance()
    }

    /// The pose he is in, without advancing it.
    pub fn now(&self) -> Stance {
        self.stance()
    }

    /// A horse without a rider, with its head in the grass.
    pub fn graze(&mut self, dt: f32) -> Stance {
        self.enter(Clip::GRAZE, self.offset, dt);
        self.stance()
    }

    /// Someone who went overboard: on his way down, or in the water.
    pub fn overboard(&mut self, falling: bool, dt: f32) -> Stance {
        self.enter(if falling { Clip::Tumble } else { Clip::Swim }, self.offset, dt);
        self.stance()
    }

    /// Which of [`Clip::GAITS`] he is in, or in a variant of.
    fn gait_now(&self) -> Option<usize> {
        let plain = match self.clip {
            Clip::SHAKE if self.mounted => return None,
            Clip::Rout if self.mounted => Clip::Run,
            Clip::Trudge | Clip::Limp => Clip::Walk,
            Clip::Charge => Clip::Run,
            c => c,
        };
        Clip::GAITS.iter().position(|&c| c == plain)
    }

    /// Whether he stands in the less usual of two ways for now. Men change over
    /// one by one.
    fn other_way(&self, now: f32, salt: u32) -> bool {
        let turn = (now / SHIFT_EVERY + self.offset) as u32;
        !self.mounted && hash01(self.idx.wrapping_add(turn * 7919), salt) < 0.42
    }

    /// Not everyone tires at once.
    fn weary(&self, fatigue: f32) -> bool {
        fatigue > WEARY + 0.3 * self.offset
    }

    /// What a horse does that stands still. A tired one hangs its head, and one
    /// that has seen an enemy looks at him and keeps all its feet on the ground.
    fn at_rest(&self, d: &Doing) -> (Clip, f32) {
        let weary = self.weary(d.fatigue);
        let turns = d.now / RESTLESS_EVERY + self.offset;
        let roll = |salt| hash01(self.idx.wrapping_add((turns as u32).wrapping_mul(104_729)), salt);
        let looks = [Clip::LOOK_LEFT, Clip::LOOK_RIGHT];
        let fidget = match roll(53) {
            r if r < 0.10 => Some((Clip::SHAKE, SHAKE_TIME)),
            _ if weary => None,
            r if r < 0.22 => Some((Clip::FidgetA, FIDGET_TIME)),
            r if r < 0.30 => Some((Clip::FidgetB, FIDGET_TIME)),
            // Once it has begun to look one way it goes on.
            r if r < 0.62 && looks.contains(&self.clip) => Some((self.clip, LOOK_TIME)),
            r if r < 0.62 => {
                let aside = d.notices.filter(|to| to.abs() > 0.3 && roll(61) < 0.85);
                let left = aside.map_or(roll(62) < 0.5, |to| to > 0.0);
                Some((looks[!left as usize], LOOK_TIME))
            }
            _ => None,
        };
        let since = turns.fract() * RESTLESS_EVERY;
        // One that has only just come to a halt doesn't begin in the middle.
        if let Some((clip, takes)) = fidget.filter(|f| since < f.1 && (self.clip == f.0 || since < 0.5)) {
            return (clip, since / takes);
        }
        let shift = (d.now / SHIFT_EVERY + self.offset) as u32;
        let rests = d.notices.is_none() && hash01(self.idx.wrapping_add(shift.wrapping_mul(7919)), 57) < 0.45;
        (
            if weary {
                Clip::DROOP
            } else if rests {
                Clip::StandB
            } else {
                Clip::Stand
            },
            self.offset,
        )
    }

    /// Which stretch of `FIDGET_EVERY` seconds this is for him.
    fn phase_of(&self, now: f32) -> u32 {
        (now / FIDGET_EVERY + self.offset) as u32
    }

    /// Now and then somebody who only stands there looks about or wipes his brow.
    fn idle(&self, now: f32) -> Option<(Clip, f32)> {
        let roll = hash01(self.idx.wrapping_add(self.phase_of(now) * 104_729), 53);
        let since = (now / FIDGET_EVERY + self.offset).fract() * FIDGET_EVERY;
        let clip = if roll < 0.13 { Clip::FidgetA } else { Clip::FidgetB };
        (roll < 0.24 && since < FIDGET_TIME).then_some((clip, since / FIDGET_TIME))
    }

    /// The same for a man who died `age` seconds ago. The first call settles
    /// how; `struck` is the blow that did it, if it is still on its way.
    pub fn die(&mut self, cause: Cause, struck: Option<Blow>, age: f32, dt: f32) -> Stance {
        let (clip, wait) = *self.felled.get_or_insert_with(|| {
            use Clip::*;
            let ways: &[(f32, Clip)] = match cause {
                Cause::Blow => &[(0.20, DeathBack), (0.40, DeathFront), (0.60, DeathSide), (0.82, DeathKnees), (1.0, DeathSlump)],
                Cause::Charge => &[(0.65, DeathFlung), (0.85, DeathBack), (1.0, DeathSide)],
                Cause::Thrown => &[(1.0, DeathFlung)],
                Cause::Shot => &[(0.26, DeathSpin), (0.50, DeathSlump), (0.72, DeathBack), (0.86, DeathFront), (1.0, DeathSide)],
                Cause::Unhorsed => &[(0.5, DeathTipped), (1.0, DeathToppled)],
            };
            let roll = hash01(self.idx, 10);
            let way = ways.iter().find(|w| roll <= w.0).unwrap_or(&ways[0]).1;
            // The horse is what killed him, whoever else strikes at him. And his
            // own doesn't wait for the blow to land.
            let struck = struck.filter(|_| !matches!(cause, Cause::Thrown | Cause::Unhorsed));
            (way, struck.map_or(0.0, |b| (age + b.left - (ATTACK_TIME - LANDS)).max(0.0)))
        });
        let pace = if cause == Cause::Unhorsed {
            1.25 + 0.3 * hash01(self.idx, 9)
        } else if self.mounted {
            // A horse takes longer to come to rest.
            1.5 + 0.5 * hash01(self.idx, 9)
        } else if clip == Clip::DeathFlung {
            1.0
        } else {
            1.1 + 0.4 * hash01(self.idx, 9)
        };
        self.enter(clip, ((age - wait) / pace).clamp(0.0, 1.0), dt);
        self.stance()
    }

    /// Whether he goes from one gait to another.
    fn strides(&self, from: Clip, to: Clip) -> bool {
        let gait = |c| {
            matches!(c, Clip::Walk | Clip::Run | Clip::Rout | Clip::Trudge | Clip::Charge)
                || if self.mounted { matches!(c, Clip::TROT | Clip::CANTER) } else { c == Clip::Limp }
        };
        gait(from) && gait(to)
    }

    /// Seconds he takes from one clip to another.
    fn change(&self, from: Clip, to: Clip) -> f32 {
        let still = |c| matches!(c, Clip::Stand | Clip::StandB | Clip::DROOP | Clip::SHAKE | Clip::LOOK_LEFT | Clip::LOOK_RIGHT);
        match self.strides(from, to) {
            true if self.mounted => GAIT_FADE,
            true => 0.30,
            // A horse takes its time to shift its weight.
            false if self.mounted && still(from) && still(to) => 0.70,
            false => fade_time(from, to),
        }
    }

    fn enter(&mut self, clip: Clip, time: f32, dt: f32) {
        self.held += dt;
        self.tread = if self.mounted && clip == self.clip { trodden(clip, self.time, time) } else { None };
        if clip != self.clip {
            // Changing again before the last change has shown must not make him
            // jump: he still stands as he did before it.
            if self.fade < 0.6 {
                self.from = (self.clip, self.time);
            }
            self.fade = 1.0;
            self.held = 0.0;
            self.fade_time = self.change(self.clip, clip);
            self.clip = clip;
        } else if self.strides(self.from.0, clip) {
            // Both strides go on together, or a foot would drag.
            self.from.1 = time;
        }
        self.time = time.clamp(0.0, 1.0);
        self.fade = (self.fade - dt / self.fade_time.max(0.01)).max(0.0);
    }

    fn stance(&self) -> Stance {
        let steps = |v: f32, n: u32| (v.clamp(0.0, 1.0) * n as f32).round() as u32;
        let mut stance = self.clip as u32 | steps(self.time, 1023) << 6;
        // Slow at both ends.
        let fade = steps(self.fade * self.fade * (3.0 - 2.0 * self.fade), 15);
        if fade > 0 {
            stance |= (self.from.0 as u32) << 16 | steps(self.from.1, 63) << 22 | fade << 28;
        }
        Stance(stance)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ON_FOOT: Pace =
        Pace { strides: [1.15, 2.3, 2.3, 2.3], changes: [(1.9, 2.4); 3], others: [0.98, 0.88, 2.45, 2.3], mounted: false };
    const DT: f32 = 1.0 / 60.0;

    fn clip(stance: &Stance) -> Clip {
        Clip::ALL[(stance.0 & 63) as usize]
    }

    fn time(stance: &Stance) -> u32 {
        stance.0 >> 6 & 1023
    }

    /// Does the same for `seconds` and returns the last tag.
    fn keep(m: &mut Motion, d: Doing, seconds: f32) -> Stance {
        (0..(seconds / DT) as u32).map(|_| m.advance(d, ON_FOOT, DT)).last().unwrap()
    }

    #[test]
    fn clips_follow_what_happens() {
        let mut m = Motion::new(7);
        let calm = Doing { hp: 100.0, ..default() };
        m.advance(calm, ON_FOOT, DT);
        let standing = keep(&mut m, calm, 1.0);
        assert!(matches!(clip(&standing), Clip::Stand | Clip::StandB));
        assert_eq!(m.advance(calm, ON_FOOT, DT), standing, "standing still needs no update");
        let going = |speed: f32| Doing { moved: speed * DT, speed, ..calm };
        assert_eq!(clip(&keep(&mut m, going(1.4), 1.0)), Clip::Walk);
        assert_eq!(clip(&keep(&mut m, going(4.0), 1.0)), Clip::Run);
        assert_eq!(
            clip(&keep(&mut m, Doing { fighting: true, ..calm }, 1.0)),
            if m.other_way(0.0, 56) { Clip::GuardB } else { Clip::Guard }
        );
        assert_eq!(clip(&keep(&mut m, Doing { routing: true, ..going(4.0) }, 1.0)), Clip::Rout);
        assert_eq!(clip(&keep(&mut m, Doing { cheering: true, ..calm }, 1.0)), Clip::Cheer);
        let blow = clip(&m.advance(Doing { attack: 0.4, ..calm }, ON_FOOT, DT));
        assert!(matches!(blow, Clip::Attack | Clip::AttackB | Clip::AttackC | Clip::AttackD), "{blow:?}");
        assert_eq!(clip(&m.advance(Doing { attack: 0.3, ..calm }, ON_FOOT, DT)), blow, "one blow is one clip");
        assert_eq!(clip(&m.advance(Doing { hp: 60.0, ..calm }, ON_FOOT, DT)), reeling_from(7, None));
        let hurt = Doing { hp: 60.0, ..calm };
        assert_eq!(clip(&m.advance(Doing { fire: 0.5, reload: 10.0, ..hurt }, ON_FOOT, DT)), Clip::Shoot);
        keep(&mut m, Doing { reload: 9.0, ..hurt }, 1.0);
        let half = m.advance(Doing { reload: 5.0, ..hurt }, ON_FOOT, DT);
        assert_eq!((clip(&half), time(&half)), (Clip::Reload, 512));
    }

    #[test]
    fn horses_have_a_gait_for_every_speed() {
        let horse = Pace::new([1.7, 2.5, 3.5, 4.5], true);
        let going = |speed: f32| Doing { hp: 100.0, moved: speed * DT, speed, ..default() };
        for (speed, gait) in [(2.5, Clip::Walk), (4.5, Clip::TROT), (7.0, Clip::CANTER), (11.0, Clip::Run)] {
            for before in [0.0, 2.5, 4.5, 7.0, 11.0] {
                let mut m = Motion::new(7);
                let mut last = Clip::Stand;
                let mut since = f32::INFINITY;
                for i in 0..360 {
                    m.advance(going(if i < 180 { before } else { speed }), horse, DT);
                    since += DT;
                    if m.clip != last {
                        assert!(last == Clip::Stand || since > GAIT_HOLD - DT, "{last:?} for only {since} s");
                        let step = |c| Clip::GAITS.iter().position(|&g| g == c).map_or(-1, |i| i as i32);
                        assert!((step(last) - step(m.clip)).abs() == 1, "{last:?} to {:?}", m.clip);
                        (last, since) = (m.clip, 0.0);
                    }
                }
                assert_eq!(m.clip, gait, "at {speed} m/s, before that at {before}");
            }
        }
        // Men have none of these.
        for speed in 1..12 {
            let mut m = Motion::new(7);
            assert!(matches!(clip(&keep(&mut m, going(speed as f32), 1.0)), Clip::Walk | Clip::Run));
        }
    }

    /// In the ranks they wait for each other, so that none is at full speed.
    #[test]
    fn a_unit_shows_the_gait_it_was_told() {
        let horse = Pace::new([1.7, 2.75, 3.9, 4.95], true);
        for (speed, gait) in [(4.5, Clip::TROT), (6.7, Clip::CANTER), (7.2, Clip::CANTER), (8.3, Clip::Run)] {
            for before in [2.5, 11.0] {
                let mut m = Motion::new(7);
                for speed in [before, speed] {
                    for _ in 0..180 {
                        m.advance(Doing { hp: 100.0, moved: speed * DT, speed, ..default() }, horse, DT);
                    }
                }
                assert_eq!(m.clip, gait, "at {speed} m/s, before that at {before}");
            }
        }
    }

    #[test]
    fn horses_flee_through_the_gaits() {
        let horse = Pace::new([1.7, 2.75, 3.9, 4.95], true);
        let mut m = Motion::new(7);
        let mut seen = vec![];
        for i in 0..300 {
            let speed = (i as f32 * DT * 3.0).min(11.0);
            m.advance(Doing { hp: 100.0, moved: speed * DT, speed, routing: true, ..default() }, horse, DT);
            if seen.last() != Some(&m.clip) {
                seen.push(m.clip);
            }
        }
        assert_eq!(seen[seen.len() - 4..], [Clip::Walk, Clip::TROT, Clip::CANTER, Clip::Rout]);
    }

    /// Shares of 300 horses that stand for two minutes, and how many start
    /// something in the same frame at most.
    fn at_rest(d: Doing) -> (HashMap<u32, f32>, usize) {
        let horse = Pace::new([1.7, 2.75, 3.9, 4.95], true);
        let mut herd: Vec<_> = (0..300).map(Motion::new).collect();
        let (mut share, mut most) = (HashMap::new(), 0);
        for i in 0..7200 {
            let before: Vec<_> = herd.iter().map(|m| m.clip).collect();
            for m in &mut herd {
                m.advance(Doing { hp: 100.0, health: 1.0, now: i as f32 * DT, ..d }, horse, DT);
                *share.entry(m.clip as u32).or_default() += 1.0 / (7200.0 * 300.0);
            }
            if i > 0 {
                most = most.max(herd.iter().zip(before).filter(|(m, b)| m.clip != *b).count());
            }
        }
        (share, most)
    }

    #[test]
    fn horses_at_rest_are_not_statues() {
        let of = |share: &HashMap<u32, f32>, c: Clip| share.get(&(c as u32)).copied().unwrap_or(0.0);
        let (calm, most) = at_rest(default());
        for c in [Clip::Stand, Clip::StandB, Clip::FidgetA, Clip::FidgetB, Clip::SHAKE, Clip::LOOK_LEFT, Clip::LOOK_RIGHT] {
            assert!(of(&calm, c) > 0.01, "{c:?}: {calm:?}");
        }
        assert!(of(&calm, Clip::Stand) + of(&calm, Clip::StandB) > 0.6, "but they mostly stand: {calm:?}");
        assert!(most < 12, "{most} of 300 at once");
        // With an enemy to the left.
        let (alert, _) = at_rest(Doing { notices: Some(1.0), ..default() });
        assert!(of(&alert, Clip::LOOK_LEFT) > 5.0 * of(&alert, Clip::LOOK_RIGHT), "{alert:?}");
        assert_eq!(of(&alert, Clip::StandB), 0.0);
        let (spent, _) = at_rest(Doing { fatigue: 1.0, ..default() });
        assert!(of(&spent, Clip::DROOP) > 0.9, "{spent:?}");
    }

    #[test]
    fn horses_walk_on_the_march() {
        let units = sim_core::DefLibrary::from_ron(include_str!("../../../assets/data/units.ron")).unwrap();
        let horse = Pace::new([1.7, 2.5, 3.5, 4.5], true);
        let at = |speed: f32, before: f32| {
            let mut m = Motion::new(7);
            let going = |speed: f32| Doing { hp: 100.0, moved: speed * DT, speed, ..default() };
            for speed in [before, speed] {
                for _ in 0..180 {
                    m.advance(going(speed), horse, DT);
                }
            }
            m.clip
        };
        for u in units.defs.iter().filter(|u| u.class.is_cavalry()) {
            // Also when they slow down to it.
            assert_eq!(at(u.walk_speed, 0.0), Clip::Walk, "{}", u.id);
            assert_eq!(at(u.walk_speed, u.run_speed), Clip::Walk, "{}", u.id);
            assert_eq!(at(u.run_speed, u.walk_speed), Clip::Run, "{}", u.id);
        }
    }

    /// The shader once showed the last deaths as another, because it still had
    /// an older number of clips.
    #[test]
    fn the_shader_knows_every_clip() {
        let shader = include_str!("soldier_model.wesl");
        let known = [
            ("CLIPS", Clip::COUNT),
            ("WALK", Clip::Walk as usize),
            ("RUN", Clip::Run as usize),
            ("ROUT", Clip::Rout as usize),
            ("TROT", Clip::TROT as usize),
            ("CANTER", Clip::CANTER as usize),
            ("TRUDGE", Clip::Trudge as usize),
            ("LIMP", Clip::Limp as usize),
            ("CHARGE", Clip::Charge as usize),
            ("FIRST_DEATH", Clip::DeathBack as usize),
        ];
        for (name, value) in known {
            assert!(shader.contains(&format!("const {name} = {value}u;")), "{name} in soldier_model.wesl should be {value}");
        }
    }

    #[test]
    fn every_hoof_beats_once_in_a_stride() {
        for (clip, pushes) in PUSHES {
            let mut felt = vec![];
            for k in 0..60 {
                let (from, to) = (k as f32 / 60.0, (k + 1) as f32 / 60.0 % 1.0);
                felt.extend(trodden(clip, from, to));
            }
            // The two hooves of a trot's pair may share a frame.
            let least = if clip == Clip::TROT { 2 } else { 4 };
            assert!((least..=4).contains(&felt.len()), "{clip:?}: {felt:?}");
            assert!(felt.iter().all(|t| pushes.iter().any(|p| *t == Tread::Hoof(p.1))));
            assert_eq!(trodden(clip, 0.3, 0.3), None, "standing still");
        }
        assert_eq!(trodden(Clip::Walk, 0.0, 0.9), None);
    }

    #[test]
    fn a_horse_crashes_once() {
        let mut m = Motion::new(5);
        m.advance(Doing { hp: 100.0, ..default() }, Pace { mounted: true, ..ON_FOOT }, DT);
        let crashes = (0..300)
            .filter(|k| {
                m.die(Cause::Blow, None, *k as f32 * DT, DT);
                m.take_tread() == Some(Tread::Crash)
            })
            .count();
        assert_eq!(crashes, 1);
        // Also if a hitch takes him from the saddle straight to his rest.
        let mut m = Motion::new(5);
        m.advance(Doing { hp: 100.0, ..default() }, Pace { mounted: true, ..ON_FOOT }, DT);
        m.die(Cause::Blow, None, 0.0, DT);
        assert!(m.die(Cause::Blow, None, 3.0, 3.0).is_settled());
        assert_eq!((m.take_tread(), m.take_tread()), (Some(Tread::Crash), None));
    }

    #[test]
    fn a_change_cut_short_goes_on_from_the_old_pose() {
        let mut m = Motion::new(7);
        let calm = Doing { hp: 100.0, ..default() };
        let guard = clip(&keep(&mut m, Doing { fighting: true, ..calm }, 2.0));
        assert!(matches!(guard, Clip::Guard | Clip::GuardB));
        let from = |t: Stance| Clip::ALL[(t.0 >> 16 & 63) as usize];
        assert_eq!(from(m.advance(Doing { attack: 0.44, ..calm }, ON_FOOT, DT)), guard);
        assert_eq!(from(m.advance(Doing { fire: 0.5, ..calm }, ON_FOOT, DT)), guard, "the blow had hardly begun");
        keep(&mut m, Doing { fire: 0.3, ..calm }, 1.0);
        assert_eq!(from(m.advance(calm, ON_FOOT, DT)), Clip::Shoot);
    }

    #[test]
    fn men_differ_in_what_they_do() {
        let all = |f: &dyn Fn(&mut Motion, u32) -> Stance| {
            let mut seen: Vec<u32> = (0..400).map(|idx| f(&mut Motion::new(idx), idx).0 & 63).collect();
            seen.sort();
            seen.dedup();
            seen.iter().map(|&c| Clip::ALL[c as usize]).collect::<Vec<_>>()
        };
        let strike = Doing { attack: 0.4, ..default() };
        assert_eq!(
            all(&|m, idx| m.advance(Doing { swing: idx, ..strike }, ON_FOOT, DT)),
            [Clip::Attack, Clip::AttackB, Clip::AttackC, Clip::AttackD]
        );
        let struck_at = |by| Doing { struck: Some(Blow { by, swing: 1, left: 0.4, front: true }), fighting: true, ..default() };
        assert_eq!(
            all(&|m, idx| m.advance(struck_at(idx + 1), ON_FOOT, DT)),
            [Clip::Guard, Clip::Parry, Clip::ParryB, Clip::Dodge, Clip::GuardB]
        );
        assert_eq!(
            all(&|m, _| m.advance(Doing { now: 40.0, ..default() }, ON_FOOT, DT)),
            [Clip::Stand, Clip::FidgetA, Clip::FidgetB, Clip::StandB]
        );
        for (cause, ways) in [(Cause::Blow, 5), (Cause::Charge, 3), (Cause::Shot, 5)] {
            assert_eq!(all(&|m, _| m.die(cause, None, 0.5, DT)).len(), ways, "ways to die of a {cause:?}");
        }
    }

    /// Runs a whole blow of the `by`th man against the `idx`th one, and returns
    /// what the victim does as it lands and right after.
    fn receive(by: u32, idx: u32, harm: f32) -> [(Clip, u32); 2] {
        let mut m = Motion::new(idx);
        let calm = Doing { hp: 100.0, fighting: true, ..default() };
        m.advance(calm, ON_FOOT, DT);
        let mut at = |left: f32| {
            let tag = m.advance(Doing { hp: 100.0 - harm, struck: Some(Blow { by, swing: 1, left, front: true }), ..calm }, ON_FOOT, DT);
            (clip(&tag), time(&tag))
        };
        let mut left = ATTACK_TIME;
        while left - DT > ATTACK_TIME - LANDS {
            at(left);
            left -= DT;
        }
        [at(left), at(left - 2.0 * DT)]
    }

    #[test]
    fn defences_meet_the_blow_and_wounds_wait_for_it() {
        let mut met = 0;
        for idx in 0..60 {
            let [landing, _] = receive(1000 + idx, idx, 0.0);
            if matches!(landing.0, Clip::Parry | Clip::ParryB | Clip::Dodge) {
                met += 1;
                assert!((470..=530).contains(&landing.1), "half way through as the blow lands: {landing:?}");
            }
            let [before, after] = receive(1000 + idx, idx, 30.0);
            let reels = |c| matches!(c, Clip::Hit | Clip::HitB | Clip::HitC);
            assert!(!reels(before.0), "it has not landed yet");
            assert!(reels(after.0));
        }
        assert!(met > 40, "{met} of 60 defend themselves");
    }

    #[test]
    fn a_charge_bowls_men_over_until_their_stun_ends() {
        let stunned = |stun| Doing { hp: 100.0, stun, now: 5.0, ..default() };
        let mut down = 0;
        for idx in 0..100 {
            let mut m = Motion::new(idx);
            m.advance(stunned(0.0), ON_FOOT, DT);
            if clip(&m.advance(stunned(1.4), ON_FOOT, DT)) == Clip::Knockdown {
                down += 1;
                assert_eq!(m.advance(stunned(0.7), ON_FOOT, DT).0 >> 6 & 1023, 512);
            }
            assert_ne!(clip(&m.advance(stunned(0.0), ON_FOOT, DT)), Clip::Knockdown);
        }
        assert!((60..=95).contains(&down), "{down} of 100 go down");
    }

    #[test]
    fn men_are_of_many_builds_but_none_is_a_giant() {
        let men: Vec<_> = (0..2000).map(|idx| build_of(idx, false)).collect();
        let spread = |f: &dyn Fn(&Vec3) -> f32| {
            let (low, high) = men.iter().map(f).fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(v), b.max(v)));
            assert!(low > 0.85 && high < 1.18, "{low} to {high}");
            high - low
        };
        assert!(spread(&|v| v.y) > 0.12, "tall and short");
        assert!(spread(&|v| v.x / v.y) > 0.12, "stout and lean");
        // A horse keeps its shape.
        assert!((0..500).map(|idx| build_of(idx, true)).all(|v| (v.y / v.x - 1.0).abs() < 0.02 && v.x == v.z));
    }

    #[test]
    fn wounds_and_weariness_show_on_the_march() {
        let going = |speed: f32| Doing { hp: 100.0, health: 1.0, moved: speed * DT, speed, ..default() };
        let gait = |d: Doing| clip(&keep(&mut Motion::new(7), d, 1.0));
        assert_eq!(gait(going(1.4)), Clip::Walk);
        assert_eq!(gait(Doing { fatigue: 1.0, ..going(1.4) }), Clip::Trudge);
        assert_eq!(gait(Doing { health: 0.3, fatigue: 1.0, ..going(1.4) }), Clip::Limp);
        assert_eq!(gait(Doing { charging: true, ..going(4.0) }), Clip::Charge);
        // From a variant of the walk to the run, and not back and forth.
        let mut m = Motion::new(7);
        keep(&mut m, Doing { fatigue: 1.0, ..going(1.4) }, 1.0);
        assert_eq!(clip(&keep(&mut m, Doing { fatigue: 1.0, ..going(2.2) }, 1.0)), Clip::Trudge, "within the gap");
        // Horses neither limp nor shout.
        let horse = Pace::new([1.7, 2.5, 3.5, 4.5], true);
        let mut m = Motion::new(7);
        for _ in 0..180 {
            m.advance(Doing { health: 0.2, fatigue: 1.0, charging: true, ..going(11.0) }, horse, DT);
        }
        assert_eq!(m.clip, Clip::Run);
        // But they hang their heads at a walk.
        for _ in 0..180 {
            m.advance(Doing { health: 0.2, fatigue: 1.0, ..going(2.5) }, horse, DT);
        }
        assert_eq!(m.clip, Clip::Trudge);
    }

    #[test]
    fn a_parried_blow_rebounds_as_it_lands() {
        let mut m = Motion::new(7);
        let strike = |attack: f32| Doing { hp: 100.0, attack, parried: true, fighting: true, ..default() };
        assert_ne!(clip(&m.advance(strike(0.40), ON_FOOT, DT)), Clip::Rebound, "it has not met anything yet");
        let met = m.advance(strike(ATTACK_TIME - LANDS), ON_FOOT, DT);
        assert_eq!(clip(&met), Clip::Rebound);
        assert!((505..=520).contains(&time(&met)));
    }

    #[test]
    fn men_reel_by_the_blow_that_hit_them() {
        for by in 0..200 {
            let reel = reeling_from(3, Some(Blow { by, swing: 1, left: 0.0, front: true }));
            let fits = match attack_clip(by, 1) {
                Clip::AttackB => Clip::HitB,
                Clip::AttackC => Clip::HitC,
                _ => Clip::Hit,
            };
            assert_eq!(reel, fits);
        }
    }

    #[test]
    fn nobody_reloads_before_the_first_shot() {
        let mut m = Motion::new(0);
        let does = clip(&m.advance(Doing { reload: 2.9, ..default() }, ON_FOOT, DT));
        assert!(matches!(does, Clip::Stand | Clip::StandB));
    }

    #[test]
    fn the_unhorsed_fall_alone() {
        let mut ways = std::collections::HashSet::new();
        for idx in 0..50 {
            let mut m = Motion::new(idx);
            m.advance(Doing { hp: 100.0, ..default() }, Pace { mounted: true, ..ON_FOOT }, DT);
            // His horse has gone: he can't wait for the blow in the saddle.
            let blow = Blow { by: 3, swing: 1, left: ATTACK_TIME, front: true };
            m.die(Cause::Unhorsed, Some(blow), 0.0, DT);
            assert!(time(&m.die(Cause::Unhorsed, Some(blow), 0.1, DT)) > 0);
            for k in 6..130 {
                ways.insert(clip(&m.die(Cause::Unhorsed, None, k as f32 * DT, DT)) as u32);
                assert_eq!(m.take_tread(), None, "no horse comes down");
            }
            assert!(m.now().is_settled());
        }
        assert_eq!(ways.len(), 2);
    }

    #[test]
    fn the_dead_come_to_rest() {
        for idx in 0..50 {
            let mut m = Motion::new(idx);
            let mut die = |age| m.die(Cause::Blow, None, age, DT);
            assert!(!die(0.0).is_settled());
            for k in 0..200 {
                die(k as f32 * DT);
            }
            assert!(die(4.0).is_settled());
        }
    }
}
