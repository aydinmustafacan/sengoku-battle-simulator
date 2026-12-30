//! Soldiers made in Blender: ashigaru, samurai, cavalry and the general.
//!
//! `tools/blender/build.py` writes the models at five levels of detail and
//! bakes their animation to a texture. The vertex shader reads the pose from
//! it, so thousands of men who all move differently still draw in a few
//! batches. All it needs per man is a [`MeshTag`]; [`Motion`] makes it.
//!
//! Without the files the game falls back to the box soldiers in `meshes.rs`.
use crate::meshes::Kind;
use crate::stage::hash01;
use bevy::asset::{embedded_asset, LoadState};
use bevy::camera::primitives::Aabb;
use bevy::gltf::GltfAssetLabel;
use bevy::image::{ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor};
use bevy::mesh::MeshTag;
use bevy::pbr::{ExtendedMaterial, MaterialExtension};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::shader::ShaderRef;
use game_core::state::Content;
use serde::Deserialize;
use sim_core::{Battle, SoldierId};
use std::collections::HashMap;
use std::path::Path;

pub type ModelMaterial = ExtendedMaterial<StandardMaterial, ModelExt>;

pub struct SoldierModelPlugin;

impl Plugin for SoldierModelPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "soldier_model.wesl");
        app.add_plugins(MaterialPlugin::<ModelMaterial>::default()).init_resource::<SoldierModels>();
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
}

#[derive(ShaderType, Clone, Debug)]
struct ModelParams {
    clans: [Vec4; 2],
    /// x: which headgear the model has to choose from, see `Figure::wardrobe`;
    /// y: how wet everybody is; z: whether straw capes are out.
    look: Vec4,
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
    /// Everything from here on is a death.
    DeathBack,
    DeathFront,
    DeathSide,
    DeathKnees,
    /// Thrown back through the air.
    DeathFlung,
    DeathSpin,
    DeathSlump,
}

impl Clip {
    const COUNT: usize = 31;
    const ALL: [Clip; Clip::COUNT] = {
        use Clip::*;
        [
            Stand, Guard, Walk, Run, Attack, AttackB, AttackC, Parry, Hit, Shoot, Reload, Rout, Cheer, FidgetA, FidgetB, ParryB, Dodge,
            Knockdown, Climb, Haul, Fall, Row, Swim, Tumble, DeathBack, DeathFront, DeathSide, DeathKnees, DeathFlung, DeathSpin,
            DeathSlump,
        ]
    };

    /// Riders neither climb nor haul: in their tables, the other gaits of the
    /// horse take those places. A tag has no room for more clips.
    const TROT: Clip = Clip::Climb;
    const CANTER: Clip = Clip::Haul;
    /// From slow to fast.
    const GAITS: [Clip; 4] = [Clip::Walk, Clip::TROT, Clip::CANTER, Clip::Run];

    fn name(self, mounted: bool) -> &'static str {
        match self {
            Clip::TROT if mounted => return "trot",
            Clip::CANTER if mounted => return "canter",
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
            "death_back",
            "death_front",
            "death_side",
            "death_knees",
            "death_flung",
            "death_spin",
            "death_slump",
        ][self as usize]
    }

    /// Seconds a turn takes, for clips that the shader runs on its own: men
    /// who only stand there then cost no updates.
    fn own_time(self) -> f32 {
        match self {
            Clip::Stand => 4.2,
            Clip::Guard => 2.3,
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

    pub fn mounted(self) -> bool {
        matches!(self, Figure::YariCavalry | Figure::BowCavalry | Figure::KatanaCavalry | Figure::General | Figure::Hatamoto)
    }

    /// Which headgear men of this model choose from: 0 what ashigaru wear, 1
    /// what a samurai's helmet carries, 2 none, 3 what monks wear.
    fn wardrobe(self) -> f32 {
        match self {
            Figure::YariAshigaru | Figure::YumiAshigaru | Figure::TeppoAshigaru => 0.0,
            Figure::General => 2.0,
            Figure::NaginataMonk | Figure::YumiMonk => 3.0,
            _ => 1.0,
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
    /// `wetness` 1 in the rain. `capes`: it rains or snows.
    pub fn material(
        &self,
        figure: Figure,
        clans: [LinearRgba; 2],
        wetness: f32,
        capes: bool,
        contact: &Handle<Image>,
    ) -> Option<ModelMaterial> {
        let clips = &self.table.as_ref()?.clips[figure.name()];
        let row = |clip: Clip| {
            let c = &clips[clip as usize];
            Vec4::new(c.first as f32, c.frames as f32, c.loops as u32 as f32, clip.own_time())
        };
        Some(ModelMaterial {
            base: StandardMaterial::default(),
            extension: ModelExt {
                params: ModelParams {
                    clans: clans.map(|c| c.to_vec4()),
                    look: Vec4::new(figure.wardrobe(), wetness, capes as u32 as f32, 0.0),
                    clips: Clip::ALL.map(row),
                },
                animation: self.animation.clone(),
                color: self.color.clone(),
                surface: self.surface.clone(),
                contact: contact.clone(),
            },
        })
    }

    pub fn pace(&self, figure: Figure) -> Pace {
        let clips = self.table.as_ref().map(|t| &t.clips[figure.name()]);
        Pace::new(Clip::GAITS.map(|c| clips.map_or(1.0, |t| t[c as usize].stride)), figure.mounted())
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
        (_, Hit | Knockdown | DeathFlung) => 0.09,
        (_, Attack | AttackB | AttackC | Parry | ParryB | Dodge | Shoot) => 0.13,
        (_, to) if to as u32 >= DeathBack as u32 => 0.16,
        (Stand | Guard | Cheer | FidgetA | FidgetB | Reload, _) | (_, Stand | Cheer | FidgetA | FidgetB | Reload) => 0.38,
        _ => 0.26,
    }
}

/// A man standing about may shift his feet once in this many seconds.
const FIDGET_EVERY: f32 = 13.0;
const FIDGET_TIME: f32 = 3.4;
/// Metres of wall that a turn of the climb covers; see `climb` in motion.py.
const CLIMB_STRIDE: f32 = 0.9;
/// Seconds for one heave on a rope, the same as a blow of the ram takes.
const HAUL_TIME: f32 = 2.417;
/// Seconds into an attack at which every blow lands, and every defence meets it.
const LANDS: f32 = 0.225;
/// Stunned for longer than this, a man may have been knocked off his feet.
const FLOORED: f32 = 0.75;

/// Seconds a horse keeps to a gait before it changes to another. It gathers
/// speed so fast that the gaits between would only flash by.
const GAIT_HOLD: f32 = 0.45;

/// How a model gets about.
#[derive(Clone, Copy, Debug)]
pub struct Pace {
    /// Metres covered by one turn of each of [`Clip::GAITS`].
    strides: [f32; 4],
    /// From each gait to the next faster one: the speed in m/s below which he
    /// falls back, and that above which he changes up. The gap avoids flicker.
    changes: [(f32, f32); 3],
    mounted: bool,
}

impl Pace {
    /// Horses march at 2.5 m/s, where a man already runs. Tired ones trot or
    /// canter when they are told to run.
    pub fn new(strides: [f32; 4], mounted: bool) -> Pace {
        // Men go straight from a walk to a run.
        let changes = if mounted { [(3.0, 3.5), (5.5, 6.2), (8.0, 8.8)] } else { [(1.9, 2.4); 3] };
        Pace { strides, changes, mounted }
    }

    /// The gait for a speed, coming from another.
    fn gait(&self, speed: f32, now: usize) -> usize {
        self.changes.iter().enumerate().filter(|(i, (down, up))| speed > if *i < now { *down } else { *up }).count()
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
        r if r < 0.40 => Clip::Attack,
        r if r < 0.72 => Clip::AttackB,
        _ => Clip::AttackC,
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
}

impl Blows {
    /// To be called once a frame, before asking for anything.
    pub fn follow(&mut self, b: &Battle) {
        if self.swings.len() != b.soldiers.len() {
            *self = Blows { swings: b.soldiers.iter().map(|s| (s.attack_anim, 0)).collect(), struck: vec![None; b.soldiers.len()] };
        }
        for (i, s) in b.soldiers.iter().enumerate() {
            let (before, count) = &mut self.swings[i];
            if s.attack_anim > *before {
                *count += 1;
                if let Some(t) = s.target {
                    self.struck[t as usize] = Some((i as SoldierId, *count));
                }
            }
            *before = s.attack_anim;
        }
    }

    pub fn swing(&self, i: usize) -> u32 {
        self.swings[i].1
    }

    /// The blow aimed at the `i`th man, `since_tick` seconds after the last tick.
    pub fn at(&self, b: &Battle, i: usize, since_tick: f32) -> Option<Blow> {
        let (by, swing) = self.struck[i]?;
        let (foe, s) = (&b.soldiers[by as usize], &b.soldiers[i]);
        let left = foe.attack_anim - since_tick;
        (left > 0.0 && self.swing(by as usize) == swing).then(|| {
            let front = s.facing.dot((foe.pos - s.pos).normalize_or_zero()) > 0.3;
            Blow { by, swing, left, front }
        })
    }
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
}

/// Steps of a man's size. The shader reads it back as his number, by which he
/// gets his face, armour and headgear.
const SIZES: f32 = 63.0;

/// Scale of the `idx`th man.
pub fn size_of(idx: u32) -> f32 {
    0.94 + 0.12 * (hash01(idx, 2) * SIZES).round() / SIZES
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
    side: u8,
    variant: u8,
    mounted: bool,
    /// Seconds in the clip so far.
    held: f32,
}

impl Motion {
    pub fn new(idx: u32, side: u8, variant: usize) -> Motion {
        let offset = hash01(idx, 4);
        // Battles start with a short reload already running: no shot was fired.
        Motion { idx, offset, phase: offset, side, variant: variant as u8 & 3, last_reload: f32::INFINITY, ..default() }
    }

    /// Advances by `dt` seconds of battle and packs the pose.
    pub fn advance(&mut self, d: Doing, pace: Pace, dt: f32) -> MeshTag {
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
            self.defence = sees.and_then(|b| self.answer(b));
        }
        // A charge throws many off their feet, the harder the more.
        if d.stun > self.stun + 0.1 {
            let thrown = d.stun > FLOORED && hash01(self.idx.wrapping_add((d.now * 10.0) as u32), 54) < (d.stun - 0.5) * 0.9;
            self.floored = if thrown { d.stun } else { 0.0 };
            self.reeling = HIT_TIME;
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
            (attack_clip(self.idx, d.swing), 1.0 - d.attack / ATTACK_TIME)
        } else if d.fire > 0.0 {
            (Clip::Shoot, 1.0 - d.fire / FIRE_TIME)
        } else if self.reeling > 0.0 && self.pain_in <= 0.0 {
            (Clip::Hit, 1.0 - self.reeling / HIT_TIME)
        } else if let (Some(defence), Some(blow)) = (self.defence, d.struck) {
            // On the attacker's clock, so that the weapons meet.
            (defence, 1.0 - blow.left / ATTACK_TIME)
        } else if self.speed > if d.fighting { 0.9 } else { 0.25 } {
            let now = Clip::GAITS.iter().position(|&c| c == self.clip);
            let gait = match now {
                _ if d.routing => 3,
                Some(now) if pace.mounted && self.held < GAIT_HOLD => now,
                _ => pace.gait(self.speed, now.unwrap_or(0)),
            };
            // By the distance actually covered, so that feet don't slide.
            self.phase = (self.phase + d.moved / pace.strides[gait]).fract();
            (if d.routing { Clip::Rout } else { Clip::GAITS[gait] }, self.phase)
        } else if d.cheering {
            (Clip::Cheer, self.offset)
        } else if d.fighting {
            (Clip::Guard, self.offset)
        } else if d.reload > 0.0 && self.reload > 0.0 {
            (Clip::Reload, 1.0 - d.reload / self.reload)
        } else {
            self.idle(d.now).unwrap_or((Clip::Stand, self.offset))
        };
        self.enter(clip, time, dt);
        self.tag()
    }

    /// A rower at his oar, 0..1 through the stroke.
    pub fn row(&mut self, stroke: f32, dt: f32) -> MeshTag {
        self.enter(Clip::Row, stroke, dt);
        self.tag()
    }

    /// Someone who went overboard: on his way down, or in the water.
    pub fn overboard(&mut self, falling: bool, dt: f32) -> MeshTag {
        self.enter(if falling { Clip::Tumble } else { Clip::Swim }, self.offset, dt);
        self.tag()
    }

    /// How he wards off a blow, if he does: by where it comes from.
    fn answer(&self, blow: Blow) -> Option<Clip> {
        let roll = hash01(self.idx.wrapping_mul(31).wrapping_add(blow.swing * 104_729 + blow.by), 52);
        match attack_clip(blow.by, blow.swing) {
            _ if roll > 0.85 => None,
            _ if roll > 0.68 => Some(Clip::Dodge),
            Clip::AttackB => Some(Clip::ParryB),
            Clip::AttackC if roll > 0.40 => Some(Clip::Dodge),
            _ => Some(Clip::Parry),
        }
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
    pub fn die(&mut self, cause: Cause, struck: Option<Blow>, age: f32, dt: f32) -> MeshTag {
        let (clip, wait) = *self.felled.get_or_insert_with(|| {
            use Clip::*;
            let ways: &[(f32, Clip)] = match cause {
                Cause::Blow => &[(0.20, DeathBack), (0.40, DeathFront), (0.60, DeathSide), (0.82, DeathKnees), (1.0, DeathSlump)],
                Cause::Charge => &[(0.65, DeathFlung), (0.85, DeathBack), (1.0, DeathSide)],
                Cause::Thrown => &[(1.0, DeathFlung)],
                Cause::Shot => &[(0.26, DeathSpin), (0.50, DeathSlump), (0.72, DeathBack), (0.86, DeathFront), (1.0, DeathSide)],
            };
            let roll = hash01(self.idx, 10);
            let way = ways.iter().find(|w| roll <= w.0).unwrap_or(&ways[0]).1;
            // The horse is what killed him, whoever else strikes at him.
            let struck = struck.filter(|_| cause != Cause::Thrown);
            (way, struck.map_or(0.0, |b| (age + b.left - (ATTACK_TIME - LANDS)).max(0.0)))
        });
        let pace = if clip == Clip::DeathFlung { 1.0 } else { 1.1 + 0.4 * hash01(self.idx, 9) };
        self.enter(clip, ((age - wait) / pace).clamp(0.0, 1.0), dt);
        self.tag()
    }

    /// Whether he goes from one gait to another.
    fn strides(&self, from: Clip, to: Clip) -> bool {
        let gait = |c| matches!(c, Clip::Walk | Clip::Run | Clip::Rout) || self.mounted && matches!(c, Clip::TROT | Clip::CANTER);
        gait(from) && gait(to)
    }

    fn enter(&mut self, clip: Clip, time: f32, dt: f32) {
        self.held += dt;
        if clip != self.clip {
            // Changing again before the last change has shown must not make him
            // jump: he still stands as he did before it.
            if self.fade < 0.6 {
                self.from = (self.clip, self.time);
            }
            self.fade = 1.0;
            self.held = 0.0;
            self.fade_time = if self.strides(self.clip, clip) { 0.30 } else { fade_time(self.clip, clip) };
            self.clip = clip;
        } else if self.strides(self.from.0, clip) {
            // Both strides go on together, or a foot would drag.
            self.from.1 = time;
        }
        self.time = time.clamp(0.0, 1.0);
        self.fade = (self.fade - dt / self.fade_time.max(0.01)).max(0.0);
    }

    /// Bits: 0-4 clip, 5-14 its time, 15-19 the clip before, 20-24 its time,
    /// 25-28 how much of it still shows, 29 side, 30-31 variant.
    fn tag(&self) -> MeshTag {
        let steps = |v: f32, n: u32| (v.clamp(0.0, 1.0) * n as f32).round() as u32;
        let mut tag = self.clip as u32 | steps(self.time, 1023) << 5 | (self.side as u32) << 29 | (self.variant as u32) << 30;
        // Slow at both ends.
        let fade = steps(self.fade * self.fade * (3.0 - 2.0 * self.fade), 15);
        if fade > 0 {
            tag |= (self.from.0 as u32) << 15 | steps(self.from.1, 31) << 20 | fade << 25;
        }
        MeshTag::new(tag)
    }

    /// Whether this is the tag of a body that has come to rest.
    pub fn is_settled(tag: &MeshTag) -> bool {
        tag.value & 31 >= Clip::DeathBack as u32 && tag.value >> 5 & 1023 == 1023 && tag.value >> 25 & 15 == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ON_FOOT: Pace = Pace { strides: [1.15, 2.3, 2.3, 2.3], changes: [(1.9, 2.4); 3], mounted: false };
    const DT: f32 = 1.0 / 60.0;

    fn clip(tag: &MeshTag) -> Clip {
        Clip::ALL[(tag.value & 31) as usize]
    }

    /// Does the same for `seconds` and returns the last tag.
    fn keep(m: &mut Motion, d: Doing, seconds: f32) -> MeshTag {
        (0..(seconds / DT) as u32).map(|_| m.advance(d, ON_FOOT, DT)).last().unwrap()
    }

    #[test]
    fn clips_follow_what_happens() {
        let mut m = Motion::new(7, 1, 2);
        let calm = Doing { hp: 100.0, ..default() };
        m.advance(calm, ON_FOOT, DT);
        let standing = keep(&mut m, calm, 1.0);
        assert_eq!(clip(&standing), Clip::Stand);
        assert_eq!(m.advance(calm, ON_FOOT, DT), standing, "standing still needs no update");
        let going = |speed: f32| Doing { moved: speed * DT, speed, ..calm };
        assert_eq!(clip(&keep(&mut m, going(1.4), 1.0)), Clip::Walk);
        assert_eq!(clip(&keep(&mut m, going(4.0), 1.0)), Clip::Run);
        assert_eq!(clip(&keep(&mut m, Doing { fighting: true, ..calm }, 1.0)), Clip::Guard);
        assert_eq!(clip(&keep(&mut m, Doing { routing: true, ..going(4.0) }, 1.0)), Clip::Rout);
        assert_eq!(clip(&keep(&mut m, Doing { cheering: true, ..calm }, 1.0)), Clip::Cheer);
        let blow = clip(&m.advance(Doing { attack: 0.4, ..calm }, ON_FOOT, DT));
        assert!(matches!(blow, Clip::Attack | Clip::AttackB | Clip::AttackC), "{blow:?}");
        assert_eq!(clip(&m.advance(Doing { attack: 0.3, ..calm }, ON_FOOT, DT)), blow, "one blow is one clip");
        assert_eq!(clip(&m.advance(Doing { hp: 60.0, ..calm }, ON_FOOT, DT)), Clip::Hit);
        let hurt = Doing { hp: 60.0, ..calm };
        assert_eq!(clip(&m.advance(Doing { fire: 0.5, reload: 10.0, ..hurt }, ON_FOOT, DT)), Clip::Shoot);
        keep(&mut m, Doing { reload: 9.0, ..hurt }, 1.0);
        let half = m.advance(Doing { reload: 5.0, ..hurt }, ON_FOOT, DT);
        assert_eq!((clip(&half), half.value >> 5 & 1023), (Clip::Reload, 512));
        assert_eq!(half.value >> 29, 1 | 2 << 1, "side and variant");
    }

    #[test]
    fn horses_have_a_gait_for_every_speed() {
        let horse = Pace::new([1.7, 2.5, 3.5, 4.5], true);
        let going = |speed: f32| Doing { hp: 100.0, moved: speed * DT, speed, ..default() };
        for (speed, gait) in [(2.5, Clip::Walk), (4.5, Clip::TROT), (7.0, Clip::CANTER), (11.0, Clip::Run)] {
            for before in [0.0, 2.5, 4.5, 7.0, 11.0] {
                let mut m = Motion::new(7, 0, 0);
                let mut last = Clip::Stand;
                let mut since = f32::INFINITY;
                for i in 0..240 {
                    m.advance(going(if i < 120 { before } else { speed }), horse, DT);
                    since += DT;
                    if m.clip != last {
                        assert!(last == Clip::Stand || since > GAIT_HOLD - DT, "{last:?} for only {since} s");
                        (last, since) = (m.clip, 0.0);
                    }
                }
                assert_eq!(m.clip, gait, "at {speed} m/s, before that at {before}");
            }
        }
        // Men have none of these.
        for speed in 1..12 {
            let mut m = Motion::new(7, 0, 0);
            assert!(matches!(clip(&keep(&mut m, going(speed as f32), 1.0)), Clip::Walk | Clip::Run));
        }
    }

    #[test]
    fn horses_walk_on_the_march() {
        let units = sim_core::DefLibrary::from_ron(include_str!("../../../assets/data/units.ron")).unwrap();
        let horse = Pace::new([1.7, 2.5, 3.5, 4.5], true);
        let at = |speed: f32, before: f32| {
            let mut m = Motion::new(7, 0, 0);
            let going = |speed: f32| Doing { hp: 100.0, moved: speed * DT, speed, ..default() };
            for speed in [before, speed] {
                for _ in 0..60 {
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
            ("FIRST_DEATH", Clip::DeathBack as usize),
        ];
        for (name, value) in known {
            assert!(shader.contains(&format!("const {name} = {value}u;")), "{name} in soldier_model.wesl should be {value}");
        }
    }

    #[test]
    fn a_change_cut_short_goes_on_from_the_old_pose() {
        let mut m = Motion::new(7, 0, 0);
        let calm = Doing { hp: 100.0, ..default() };
        keep(&mut m, Doing { fighting: true, ..calm }, 2.0);
        let from = |t: MeshTag| Clip::ALL[(t.value >> 15 & 31) as usize];
        assert_eq!(from(m.advance(Doing { attack: 0.44, ..calm }, ON_FOOT, DT)), Clip::Guard);
        assert_eq!(from(m.advance(Doing { fire: 0.5, ..calm }, ON_FOOT, DT)), Clip::Guard, "the blow had hardly begun");
        keep(&mut m, Doing { fire: 0.3, ..calm }, 1.0);
        assert_eq!(from(m.advance(calm, ON_FOOT, DT)), Clip::Shoot);
    }

    #[test]
    fn men_differ_in_what_they_do() {
        let all = |f: &dyn Fn(&mut Motion, u32) -> MeshTag| {
            let mut seen: Vec<u32> = (0..400).map(|idx| f(&mut Motion::new(idx, 0, 0), idx).value & 31).collect();
            seen.sort();
            seen.dedup();
            seen.iter().map(|&c| Clip::ALL[c as usize]).collect::<Vec<_>>()
        };
        let strike = Doing { attack: 0.4, ..default() };
        assert_eq!(all(&|m, idx| m.advance(Doing { swing: idx, ..strike }, ON_FOOT, DT)), [Clip::Attack, Clip::AttackB, Clip::AttackC]);
        let struck_at = |by| Doing { struck: Some(Blow { by, swing: 1, left: 0.4, front: true }), fighting: true, ..default() };
        assert_eq!(all(&|m, idx| m.advance(struck_at(idx + 1), ON_FOOT, DT)), [Clip::Guard, Clip::Parry, Clip::ParryB, Clip::Dodge]);
        assert_eq!(all(&|m, _| m.advance(Doing { now: 40.0, ..default() }, ON_FOOT, DT)), [Clip::Stand, Clip::FidgetA, Clip::FidgetB]);
        for (cause, ways) in [(Cause::Blow, 5), (Cause::Charge, 3), (Cause::Shot, 5)] {
            assert_eq!(all(&|m, _| m.die(cause, None, 0.5, DT)).len(), ways, "ways to die of a {cause:?}");
        }
    }

    /// Runs a whole blow of the `by`th man against the `idx`th one, and returns
    /// what the victim does as it lands and right after.
    fn receive(by: u32, idx: u32, harm: f32) -> [(Clip, u32); 2] {
        let mut m = Motion::new(idx, 0, 0);
        let calm = Doing { hp: 100.0, fighting: true, ..default() };
        m.advance(calm, ON_FOOT, DT);
        let mut at = |left: f32| {
            let tag = m.advance(Doing { hp: 100.0 - harm, struck: Some(Blow { by, swing: 1, left, front: true }), ..calm }, ON_FOOT, DT);
            (clip(&tag), tag.value >> 5 & 1023)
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
            assert_ne!(before.0, Clip::Hit, "it has not landed yet");
            assert_eq!(after.0, Clip::Hit);
        }
        assert!(met > 40, "{met} of 60 defend themselves");
    }

    #[test]
    fn a_charge_bowls_men_over_until_their_stun_ends() {
        let stunned = |stun| Doing { hp: 100.0, stun, now: 5.0, ..default() };
        let mut down = 0;
        for idx in 0..100 {
            let mut m = Motion::new(idx, 0, 0);
            m.advance(stunned(0.0), ON_FOOT, DT);
            if clip(&m.advance(stunned(1.4), ON_FOOT, DT)) == Clip::Knockdown {
                down += 1;
                assert_eq!(m.advance(stunned(0.7), ON_FOOT, DT).value >> 5 & 1023, 512);
            }
            assert_ne!(clip(&m.advance(stunned(0.0), ON_FOOT, DT)), Clip::Knockdown);
        }
        assert!((60..=95).contains(&down), "{down} of 100 go down");
    }

    #[test]
    fn sizes_can_be_read_back() {
        for idx in 0..500 {
            let step = (size_of(idx) - 0.94) / 0.12 * SIZES;
            assert!((step - step.round()).abs() < 0.01 && (0.0..=SIZES + 0.01).contains(&step));
        }
    }

    #[test]
    fn nobody_reloads_before_the_first_shot() {
        let mut m = Motion::new(0, 0, 0);
        assert_eq!(clip(&m.advance(Doing { reload: 2.9, ..default() }, ON_FOOT, DT)), Clip::Stand);
    }

    #[test]
    fn the_dead_come_to_rest() {
        for idx in 0..50 {
            let mut m = Motion::new(idx, 0, 0);
            let mut die = |age| m.die(Cause::Blow, None, age, DT);
            assert!(!Motion::is_settled(&die(0.0)));
            for k in 0..200 {
                die(k as f32 * DT);
            }
            assert!(Motion::is_settled(&die(4.0)));
        }
    }
}
