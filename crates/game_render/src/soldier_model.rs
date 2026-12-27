//! Soldiers made in Blender: ashigaru, samurai, cavalry and the general.
//!
//! `tools/blender/build.py` writes the models at four levels of detail and
//! bakes their animation to a texture. The vertex shader reads the pose from
//! it, so thousands of men who all move differently still draw in a few
//! batches. All it needs per man is a [`MeshTag`]; [`Motion`] makes it.
//!
//! Without the files the game falls back to the box soldiers in `meshes.rs`.
use crate::meshes::Kind;
use crate::render3d::hash01;
use bevy::asset::{embedded_asset, LoadState};
use bevy::camera::primitives::Aabb;
use bevy::gltf::GltfAssetLabel;
use bevy::image::ImageLoaderSettings;
use bevy::mesh::MeshTag;
use bevy::pbr::{ExtendedMaterial, MaterialExtension};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::shader::ShaderRef;
use game_core::state::Content;
use serde::Deserialize;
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
}

#[derive(ShaderType, Clone, Debug)]
struct ModelParams {
    clans: [Vec4; 2],
    /// x: which headgear the model has to choose from, see `Figure::wardrobe`.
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
    /// Everything from here on is a death.
    DeathBack,
    DeathFront,
    DeathSide,
    DeathKnees,
}

impl Clip {
    const COUNT: usize = 19;
    const ALL: [Clip; Clip::COUNT] = {
        use Clip::*;
        [
            Stand, Guard, Walk, Run, Attack, AttackB, AttackC, Parry, Hit, Shoot, Reload, Rout, Cheer, FidgetA, FidgetB, DeathBack,
            DeathFront, DeathSide, DeathKnees,
        ]
    };

    fn name(self) -> &'static str {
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
            "death_back",
            "death_front",
            "death_side",
            "death_knees",
        ][self as usize]
    }

    /// Seconds a turn takes, for clips that the shader runs on its own: men
    /// who only stand there then cost no updates.
    fn own_time(self) -> f32 {
        match self {
            Clip::Stand => 4.2,
            Clip::Guard => 2.3,
            Clip::Cheer => 1.9,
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
            if names != Clip::ALL.map(Clip::name) {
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
}

impl Figure {
    pub const COUNT: usize = 10;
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
        ]
    };

    /// `samurai` tells the two kinds of spearmen and of archers apart.
    pub fn of(kind: Kind, samurai: bool) -> Figure {
        match (kind, samurai) {
            (Kind::Spear, false) => Figure::YariAshigaru,
            (Kind::Spear, true) => Figure::YariSamurai,
            (Kind::Bow, false) => Figure::YumiAshigaru,
            (Kind::Bow, true) => Figure::YumiSamurai,
            (Kind::Gun, _) => Figure::TeppoAshigaru,
            (Kind::Sword, _) => Figure::KatanaSamurai,
            (Kind::Polearm, _) => Figure::NaginataSamurai,
            (Kind::CavSpear, _) => Figure::YariCavalry,
            (Kind::CavBow, _) => Figure::BowCavalry,
            (Kind::General, _) => Figure::General,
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
        ][self as usize]
    }

    pub fn mounted(self) -> bool {
        matches!(self, Figure::YariCavalry | Figure::BowCavalry | Figure::General)
    }

    /// Which headgear men of this model choose from: 0 hat or headband, 1 what
    /// a samurai's helmet carries, 2 none.
    fn wardrobe(self) -> f32 {
        match self {
            Figure::YariAshigaru | Figure::YumiAshigaru | Figure::TeppoAshigaru => 0.0,
            Figure::General => 2.0,
            _ => 1.0,
        }
    }

    /// Room for every pose. The mesh's own bounds are those of the resting
    /// pose, with the weapon at the feet; a levelled spear reaches three metres
    /// ahead, and riders fall beside their horse.
    pub fn bounds(self) -> Aabb {
        let (min, max) = if self.mounted() {
            (Vec3::new(-3.0, -0.3, -4.0), Vec3::new(1.8, 5.0, 2.6))
        } else {
            (Vec3::new(-1.5, -0.3, -3.6), Vec3::new(1.5, 4.4, 1.9))
        };
        Aabb::from_min_max(min, max)
    }
}

/// Levels of detail of each model.
pub const LEVELS: usize = 4;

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
        SoldierModels {
            table,
            meshes: Figure::ALL.map(|f| std::array::from_fn(|level| mesh(f, level))),
            animation: assets.load("textures/soldiers_anim.ktx2"),
            color: assets.load("textures/soldiers_color.ktx2"),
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

    /// The material of everyone with this model, for armies in these colours.
    pub fn material(&self, figure: Figure, clans: [LinearRgba; 2]) -> Option<ModelMaterial> {
        let clips = &self.table.as_ref()?.clips[figure.name()];
        let row = |clip: Clip| {
            let c = &clips[clip as usize];
            Vec4::new(c.first as f32, c.frames as f32, c.loops as u32 as f32, clip.own_time())
        };
        Some(ModelMaterial {
            base: StandardMaterial::default(),
            extension: ModelExt {
                params: ModelParams { clans: clans.map(|c| c.to_vec4()), look: Vec4::X * figure.wardrobe(), clips: Clip::ALL.map(row) },
                animation: self.animation.clone(),
                color: self.color.clone(),
                surface: self.surface.clone(),
            },
        })
    }

    /// Metres covered by one turn of the walk and of the run.
    pub fn strides(&self, figure: Figure) -> [f32; 2] {
        let clips = self.table.as_ref().map(|t| &t.clips[figure.name()]);
        [Clip::Walk, Clip::Run].map(|c| clips.map_or(1.0, |t| t[c as usize].stride))
    }
}

/// Seconds the simulation runs `attack_anim` and `fire_anim` for.
const ATTACK_TIME: f32 = 0.45;
const FIRE_TIME: f32 = 0.6;
/// Seconds a man reels from a blow, and takes to go from one clip to the next.
const HIT_TIME: f32 = 0.4;
const FADE_TIME: f32 = 0.2;
/// A man standing about may shift his feet once in this many seconds.
const FIDGET_EVERY: f32 = 13.0;
const FIDGET_TIME: f32 = 3.4;
const PARRY_TIME: f32 = 0.4;
/// Speeds in m/s between walking and running; the gap avoids flicker.
const RUN_ABOVE: f32 = 2.4;
const WALK_BELOW: f32 = 1.9;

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
    /// His opponent is striking at him.
    pub threatened: bool,
    /// His unit is running away, or has something to cheer about.
    pub routing: bool,
    pub cheering: bool,
    /// Seconds since the battle began.
    pub now: f32,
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
    /// 1 right after a change of clip, falling to 0.
    fade: f32,
    /// Smoothed speed, and position in the stride.
    speed: f32,
    phase: f32,
    /// Seconds left of reeling from a blow.
    reeling: f32,
    hp: f32,
    /// Seconds the reload in progress takes in all; 0 before the first shot.
    reload: f32,
    last_reload: f32,
    /// Blows struck, and which attack the latest is.
    blows: u32,
    attack: Clip,
    last_attack: f32,
    /// Seconds left of a parry.
    parrying: f32,
    was_threatened: bool,
    idx: u32,
    /// Keeps the ranks out of step with each other.
    offset: f32,
    side: u8,
    variant: u8,
}

impl Motion {
    pub fn new(idx: u32, side: u8, variant: usize) -> Motion {
        let offset = hash01(idx, 4);
        // Battles start with a short reload already running: no shot was fired.
        Motion { idx, offset, phase: offset, side, variant: variant as u8 & 3, last_reload: f32::INFINITY, ..default() }
    }

    /// Advances by `dt` seconds of battle and packs the pose.
    pub fn advance(&mut self, d: Doing, strides: [f32; 2], dt: f32) -> MeshTag {
        if d.moved > 0.0 {
            self.speed += (d.speed - self.speed) * (1.0 - (-10.0 * dt).exp());
        } else {
            self.speed *= (-10.0 * dt).exp();
        }
        // The simulation doesn't report blows received or how long a reload
        // takes; both show in what changes.
        self.reeling = if d.hp < self.hp - 0.5 { HIT_TIME } else { (self.reeling - dt).max(0.0) };
        self.hp = d.hp;
        if d.reload > self.last_reload + 0.5 {
            self.reload = d.reload;
        }
        self.last_reload = d.reload;

        if d.attack > self.last_attack + 0.02 {
            self.blows += 1;
            self.attack = match hash01(self.idx.wrapping_add(self.blows * 7919), 51) {
                r if r < 0.40 => Clip::Attack,
                r if r < 0.72 => Clip::AttackB,
                _ => Clip::AttackC,
            };
        }
        self.last_attack = d.attack;
        // A blow that did no harm was often turned aside.
        self.parrying = (self.parrying - dt).max(0.0);
        if d.threatened && !self.was_threatened && self.reeling == 0.0 && hash01(self.idx.wrapping_add(self.phase_of(d.now)), 52) < 0.6 {
            self.parrying = PARRY_TIME;
        }
        self.was_threatened = d.threatened;

        let (clip, time) = if d.attack > 0.0 {
            (self.attack, 1.0 - d.attack / ATTACK_TIME)
        } else if d.fire > 0.0 {
            (Clip::Shoot, 1.0 - d.fire / FIRE_TIME)
        } else if self.reeling > 0.0 {
            (Clip::Hit, 1.0 - self.reeling / HIT_TIME)
        } else if self.parrying > 0.0 && !d.routing {
            (Clip::Parry, 1.0 - self.parrying / PARRY_TIME)
        } else if self.speed > if d.fighting { 0.9 } else { 0.25 } {
            let fast = d.routing || self.speed > if self.clip == Clip::Run { WALK_BELOW } else { RUN_ABOVE };
            // By the distance actually covered, so that feet don't slide.
            self.phase = (self.phase + d.moved / strides[fast as usize]).fract();
            (
                if d.routing {
                    Clip::Rout
                } else if fast {
                    Clip::Run
                } else {
                    Clip::Walk
                },
                self.phase,
            )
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

    /// The same for a man who died `age` seconds ago.
    pub fn die(&mut self, idx: u32, age: f32, dt: f32) -> MeshTag {
        let clip = match hash01(idx, 10) {
            r if r < 0.30 => Clip::DeathBack,
            r if r < 0.54 => Clip::DeathFront,
            r if r < 0.78 => Clip::DeathSide,
            _ => Clip::DeathKnees,
        };
        self.enter(clip, (age / (1.1 + 0.4 * hash01(idx, 9))).min(1.0), dt);
        self.tag()
    }

    fn enter(&mut self, clip: Clip, time: f32, dt: f32) {
        if clip != self.clip {
            self.from = (self.clip, self.time);
            self.fade = 1.0;
            self.clip = clip;
        }
        self.time = time.clamp(0.0, 1.0);
        self.fade = (self.fade - dt / FADE_TIME).max(0.0);
    }

    /// Bits: 0-4 clip, 5-14 its time, 15-19 the clip before, 20-24 its time,
    /// 25-28 how much of it still shows, 29 side, 30-31 variant.
    fn tag(&self) -> MeshTag {
        let steps = |v: f32, n: u32| (v.clamp(0.0, 1.0) * n as f32).round() as u32;
        let mut tag = self.clip as u32 | steps(self.time, 1023) << 5 | (self.side as u32) << 29 | (self.variant as u32) << 30;
        let fade = steps(self.fade, 15);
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

    const STRIDES: [f32; 2] = [1.15, 2.3];
    const DT: f32 = 1.0 / 60.0;

    fn clip(tag: &MeshTag) -> Clip {
        Clip::ALL[(tag.value & 31) as usize]
    }

    /// Does the same for `seconds` and returns the last tag.
    fn keep(m: &mut Motion, d: Doing, seconds: f32) -> MeshTag {
        (0..(seconds / DT) as u32).map(|_| m.advance(d, STRIDES, DT)).last().unwrap()
    }

    #[test]
    fn clips_follow_what_happens() {
        let mut m = Motion::new(7, 1, 2);
        let calm = Doing { hp: 100.0, ..default() };
        m.advance(calm, STRIDES, DT);
        let standing = keep(&mut m, calm, 1.0);
        assert_eq!(clip(&standing), Clip::Stand);
        assert_eq!(m.advance(calm, STRIDES, DT), standing, "standing still needs no update");
        let going = |speed: f32| Doing { moved: speed * DT, speed, ..calm };
        assert_eq!(clip(&keep(&mut m, going(1.4), 1.0)), Clip::Walk);
        assert_eq!(clip(&keep(&mut m, going(4.0), 1.0)), Clip::Run);
        assert_eq!(clip(&keep(&mut m, Doing { fighting: true, ..calm }, 1.0)), Clip::Guard);
        assert_eq!(clip(&keep(&mut m, Doing { routing: true, ..going(4.0) }, 1.0)), Clip::Rout);
        assert_eq!(clip(&keep(&mut m, Doing { cheering: true, ..calm }, 1.0)), Clip::Cheer);
        let blow = clip(&m.advance(Doing { attack: 0.4, ..calm }, STRIDES, DT));
        assert!(matches!(blow, Clip::Attack | Clip::AttackB | Clip::AttackC), "{blow:?}");
        assert_eq!(clip(&m.advance(Doing { attack: 0.3, ..calm }, STRIDES, DT)), blow, "one blow is one clip");
        assert_eq!(clip(&m.advance(Doing { hp: 60.0, ..calm }, STRIDES, DT)), Clip::Hit);
        let hurt = Doing { hp: 60.0, ..calm };
        assert_eq!(clip(&m.advance(Doing { fire: 0.5, reload: 10.0, ..hurt }, STRIDES, DT)), Clip::Shoot);
        keep(&mut m, Doing { reload: 9.0, ..hurt }, 1.0);
        let half = m.advance(Doing { reload: 5.0, ..hurt }, STRIDES, DT);
        assert_eq!((clip(&half), half.value >> 5 & 1023), (Clip::Reload, 512));
        assert_eq!(half.value >> 29, 1 | 2 << 1, "side and variant");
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
        assert_eq!(all(&|m, _| m.advance(strike, STRIDES, DT)), [Clip::Attack, Clip::AttackB, Clip::AttackC]);
        let struck_at = Doing { threatened: true, fighting: true, ..default() };
        assert_eq!(all(&|m, _| m.advance(struck_at, STRIDES, DT)), [Clip::Guard, Clip::Parry]);
        assert_eq!(all(&|m, _| m.advance(Doing { now: 40.0, ..default() }, STRIDES, DT)), [Clip::Stand, Clip::FidgetA, Clip::FidgetB]);
        assert_eq!(all(&|m, idx| m.die(idx, 0.5, DT)).len(), 4, "ways to die");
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
        assert_eq!(clip(&m.advance(Doing { reload: 2.9, ..default() }, STRIDES, DT)), Clip::Stand);
    }

    #[test]
    fn the_dead_come_to_rest() {
        for idx in 0..50 {
            let mut m = Motion::new(idx, 0, 0);
            assert!(!Motion::is_settled(&m.die(idx, 0.0, DT)));
            for k in 0..200 {
                m.die(idx, k as f32 * DT, DT);
            }
            assert!(Motion::is_settled(&m.die(idx, 4.0, DT)));
        }
    }
}
