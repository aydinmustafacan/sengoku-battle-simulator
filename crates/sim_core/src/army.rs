use crate::defs::UnitDef;
use crate::math::Vec2;
use crate::orders::Command;
use crate::systems::fatigue::can_run;
use crate::world::Flow;
use serde::{Deserialize, Serialize};

pub type UnitId = u32;
pub type SoldierId = u32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SoldierState {
    Alive,
    Dead,
    Escaped,
}

#[derive(Clone, Debug)]
pub struct Soldier {
    pub unit: UnitId,
    pub side: u8,
    pub pos: Vec2,
    pub vel: Vec2,
    pub facing: Vec2,
    pub hp: f32,
    pub slot: u32,
    pub state: SoldierState,
    /// Enemy soldier this soldier is fighting in melee.
    pub target: Option<SoldierId>,
    pub cooldown: f32,
    pub reload: f32,
    pub ammo: u32,
    pub stun: f32,
    pub run_time: f32,
    pub charge_ready: bool,
    /// Seconds left during which the charge bonus applies.
    pub charge_window: f32,
    /// Animation timers for renderers (seconds remaining).
    pub attack_anim: f32,
    pub fire_anim: f32,
    pub died_at: u64,
    /// How far the charge that killed him throws his body from `pos`, in metres.
    pub thrown: Vec2,
    /// His latest fall from a wall, whether he lived or not.
    pub fall: Option<Fall>,
    /// His health when his grip on a wall was last looked at.
    pub(crate) hp_seen: f32,
    pub is_general: bool,
    /// Personal offset used for loose order (rout, skirmish jitter).
    pub loose_offset: Vec2,
}

/// A fall from a wall to where the man then is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fall {
    pub from: Vec2,
    pub height: f32,
    pub tick: u64,
}

impl Fall {
    /// Seconds in the air.
    pub fn time(&self) -> f32 {
        (2.0 * self.height / crate::GRAVITY).sqrt()
    }
}

impl Soldier {
    #[inline]
    pub fn alive(&self) -> bool {
        self.state == SoldierState::Alive
    }

    /// Standing where he is, but for a step to dress the ranks.
    pub(crate) fn is_steady(&self) -> bool {
        self.vel.length_squared() < 0.6 * 0.6
    }

    /// Where his body is `age` seconds after his death, and how high in the air.
    pub fn body(&self, age: f32) -> (Vec2, f32) {
        if self.thrown == Vec2::ZERO {
            return (self.pos, 0.0);
        }
        /// He lands, and slides the rest of the way.
        const LANDS: f32 = 0.52;
        const RESTS: f32 = 0.7;
        const FLOWN: f32 = 0.85;
        let air = (age / LANDS).clamp(0.0, 1.0);
        let slide = ((age - LANDS) / (RESTS - LANDS)).clamp(0.0, 1.0);
        let way = FLOWN * air + (1.0 - FLOWN) * slide * (2.0 - slide);
        let top = (self.thrown.length() * 0.25).min(1.4);
        (self.pos + self.thrown * way, 4.0 * top * air * (1.0 - air))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MoraleState {
    Steady,
    Wavering,
    Routing,
    Shattered,
}

impl MoraleState {
    pub fn label(self) -> &'static str {
        match self {
            MoraleState::Steady => "Steady",
            MoraleState::Wavering => "Wavering",
            MoraleState::Routing => "Routing",
            MoraleState::Shattered => "Shattered",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Order {
    Idle,
    Move {
        dest: Vec2,
        facing: Vec2,
        run: bool,
    },
    Attack {
        target: UnitId,
        run: bool,
    },
    /// Ram, burn or bombard a piece of the castle.
    Assault {
        piece: u16,
        run: bool,
    },
    Flee,
}

/// How a unit is getting along at the moment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pace {
    Standing,
    Walking,
    Running,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Engine {
    pub reload: f32,
    pub ammo: u32,
    /// Seconds since its last shot.
    pub fired: f32,
}

#[derive(Clone, Debug)]
pub struct Unit {
    pub id: UnitId,
    pub side: u8,
    pub def: usize,
    pub name: String,
    pub soldiers: Vec<SoldierId>,
    pub initial: u32,
    pub alive: u32,
    pub escaped: u32,
    /// Soldiers in the front rank.
    pub files: u32,
    /// Centre of the front rank of the formation.
    pub anchor: Vec2,
    pub facing: Vec2,
    pub order: Order,
    /// Moves and attacks to carry out after `order`, the next one first.
    pub queue: Vec<Command>,
    pub path: Vec<Vec2>,
    /// The anchor is travelling along `path`.
    pub marching: bool,
    pub run: bool,
    /// Soldiers seek individual melee opponents in the target unit.
    pub engage: bool,
    pub fire_at_will: bool,
    pub missile_target: Option<UnitId>,
    pub missile_blocked: bool,
    pub morale: f32,
    pub morale_state: MoraleState,
    pub morale_breakdown: Vec<(&'static str, f32)>,
    pub rout_count: u32,
    pub rout_time: f32,
    pub rally_progress: f32,
    pub fatigue: f32,
    pub shock: f32,
    pub recent_losses: f32,
    /// Those of `recent_losses` who fell to missiles.
    pub recent_shot: f32,
    pub recent_kills: f32,
    pub kills: u32,
    pub in_melee: bool,
    /// 0 = none, 1 = flank, 2 = rear.
    pub flanked: u8,
    pub under_fire: f32,
    pub braced: bool,
    pub is_general: bool,
    pub rally_boost: f32,
    pub rally_cooldown: f32,
    pub centroid: Vec2,
    pub radius: f32,
    pub cohesion_err: f32,
    /// The way round for men cut off from their places by deep water.
    pub(crate) detour: Vec<Vec2>,
    /// The way to the anchor from all over the castle.
    pub(crate) flow: Option<Flow>,
    /// The castle's version its path was planned for.
    pub(crate) path_version: u32,
    /// Ladders its men still carry.
    pub ladders: u8,
    /// Its siege engines.
    pub engines: Vec<Engine>,
    pub repath_timer: f32,
    pub path_goal: Vec2,
    /// The heat and the smoke that its men stand in, on average.
    pub scorched: f32,
    pub choked: f32,
    pub hidden: bool,
    pub fired_recently: f32,
}

impl Unit {
    /// Can fight and take orders.
    pub fn is_active(&self) -> bool {
        self.alive > 0 && !matches!(self.morale_state, MoraleState::Routing | MoraleState::Shattered)
    }
    pub fn is_routing(&self) -> bool {
        matches!(self.morale_state, MoraleState::Routing | MoraleState::Shattered)
    }
    pub fn is_moving(&self) -> bool {
        self.marching || matches!(self.order, Order::Move { .. }) || (self.engage && !self.in_melee)
    }
    /// Whether it walks or runs; the exhausted can't run, whatever they were told.
    pub fn pace(&self) -> Pace {
        if self.is_routing() {
            Pace::Running
        } else if !self.is_moving() {
            Pace::Standing
        } else if self.run && can_run(self.fatigue) {
            Pace::Running
        } else {
            Pace::Walking
        }
    }
}

/// Local offset (x = right, y = forward) of a formation slot relative to the
/// anchor (centre of the front rank). Short last rank is centred.
pub fn slot_offset(slot: u32, files: u32, count: u32, def: &UnitDef) -> Vec2 {
    let count = count.max(1);
    let files = files.clamp(1, count);
    let rank = slot / files;
    let file = slot % files;
    let ranks = count.div_ceil(files);
    let in_rank = if rank + 1 >= ranks { count - rank.min(ranks - 1) * files } else { files };
    let x = (file as f32 - (in_rank.max(1) as f32 - 1.0) * 0.5) * def.spacing_x;
    let y = -(rank as f32) * def.spacing_y;
    Vec2::new(x, y)
}

/// Depth of a formation in metres.
pub fn formation_depth(files: u32, count: u32, def: &UnitDef) -> f32 {
    let files = files.clamp(1, count.max(1));
    let ranks = count.max(1).div_ceil(files);
    (ranks.saturating_sub(1)) as f32 * def.spacing_y
}

pub fn default_files(def: &UnitDef) -> u32 {
    let ranks = if def.class.is_cavalry() {
        2
    } else if def.class.is_missile() {
        3
    } else {
        4
    };
    def.soldiers.div_ceil(ranks).max(1)
}
