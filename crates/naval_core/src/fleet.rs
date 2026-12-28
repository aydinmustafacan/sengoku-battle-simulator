//! Ships and the men on them.
use crate::orders::NavalCommand;
use sim_base::math::{local_to_world, world_to_local, Vec2, Vec3};
use std::ops::Range;

pub type ShipId = u32;
pub type ManId = u32;

/// What a crew thinks of it all.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spirit {
    Steady,
    Wavering,
    Fleeing,
}

impl Spirit {
    pub fn label(self) -> &'static str {
        match self {
            Spirit::Steady => "Steady",
            Spirit::Wavering => "Wavering",
            Spirit::Fleeing => "Fleeing",
        }
    }
}

/// What has become of a ship.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fate {
    Afloat,
    /// Going down since this tick.
    Sinking(u64),
    Sunk,
    /// Taken by that side.
    Taken(u8),
    /// Nobody left aboard to fight or sail her.
    Adrift,
    Escaped,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Order {
    Idle,
    Move { dest: Vec2, facing: Option<Vec2> },
    Attack { target: ShipId, board: bool },
}

#[derive(Clone, Debug)]
pub struct Ship {
    pub id: ShipId,
    pub side: u8,
    pub def: usize,
    pub name: String,
    pub flagship: bool,
    pub pos: Vec2,
    /// Where her bow points.
    pub facing: Vec2,
    /// Speed through the water, ahead and to starboard.
    pub way: Vec2,
    /// Radians a second, to the left.
    pub yaw: f32,
    pub order: Order,
    /// Moves and attacks to carry out after `order`, the next one first.
    pub queue: Vec<NavalCommand>,
    pub(crate) path: Vec<Vec2>,
    pub(crate) path_goal: Vec2,
    pub(crate) path_age: u32,
    /// Where she keeps herself while she has no orders.
    pub post: Vec2,
    pub post_facing: Vec2,
    pub hull: f32,
    pub hull_max: f32,
    /// Fire, from 0 to 1.
    pub fire: f32,
    pub fate: Fate,
    pub aground: bool,
    /// Share of the oars still whole.
    pub oars: f32,
    pub rowers: f32,
    pub rowers_max: f32,
    /// 1 fresh, 0 spent.
    pub stamina: f32,
    pub row_hard: bool,
    /// How hard they row now, for the eye: 0 to 1.
    pub stroke: f32,
    pub sail: bool,
    /// How far the sail is up.
    pub sail_up: f32,
    pub fire_at_will: bool,
    pub fire_arrows: bool,
    /// What her men shoot at.
    pub shoot_at: Option<ShipId>,
    /// Seconds until each heavy gun can fire again.
    pub guns: Vec<f32>,
    pub men: Range<ManId>,
    /// Her own men fit to fight, wherever they are.
    pub crew: u32,
    pub crew_max: u32,
    /// Fighting men on her deck, of either side.
    pub aboard: [u32; 2],
    pub morale: f32,
    pub spirit: Spirit,
    pub morale_breakdown: Vec<(&'static str, f32)>,
    /// Sudden frights, which wear off.
    pub shock: f32,
    pub recent_losses: f32,
    pub drum_cooldown: f32,
    pub heartened: f32,
    pub kills: u32,
    /// Ships sunk or taken by her.
    pub prizes: u32,
}

impl Ship {
    /// Fights and takes orders.
    pub fn active(&self) -> bool {
        self.fate == Fate::Afloat && self.spirit != Spirit::Fleeing
    }
    pub fn afloat(&self) -> bool {
        !matches!(self.fate, Fate::Sunk | Fate::Escaped)
    }
    /// What is left of her way round islands to where she is told to go.
    pub fn way_round(&self) -> &[Vec2] {
        &self.path
    }
    /// Still in her own side's hands.
    pub fn in_the_fight(&self) -> bool {
        self.fate == Fate::Afloat
    }
    pub fn boarded(&self) -> bool {
        self.aboard[1 - self.side as usize] > 0
    }
    /// A place on the ship in the world.
    pub fn to_world(&self, p: Vec2) -> Vec2 {
        self.pos + local_to_world(p, self.facing)
    }
    pub fn to_local(&self, p: Vec2) -> Vec2 {
        world_to_local(p - self.pos, self.facing)
    }
    /// Velocity through the water, in the world.
    pub fn velocity(&self) -> Vec2 {
        // `way` is (ahead, starboard).
        local_to_world(Vec2::new(self.way.y, self.way.x), self.facing)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arm {
    Bow,
    Gun,
    Blade,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ManState {
    Fighting,
    Dead,
    /// In the water since that tick.
    Overboard(u64),
    Drowned,
    /// Pulled out of the water, or gone home with his ship.
    Safe,
}

#[derive(Clone, Debug)]
pub struct Man {
    pub side: u8,
    /// The ship he belongs to, and the one he is on.
    pub home: ShipId,
    pub on: ShipId,
    pub arm: Arm,
    pub station: u32,
    pub bombs: u32,
    pub ammo: u32,
    pub hp: f32,
    pub state: ManState,
    /// On the deck he is on; in the world once he is overboard.
    pub pos: Vec2,
    /// Metres a second over the deck, for the eye.
    pub speed: f32,
    /// In the world.
    pub facing: Vec2,
    pub reload: f32,
    pub target: Option<ManId>,
    /// Seconds left of the blow or shot in progress.
    pub attack_anim: f32,
    pub fire_anim: f32,
    /// Blows struck so far.
    pub swings: u32,
    /// Seconds left of the leap from one ship to the other, and whence.
    pub leap: f32,
    pub from: Vec3,
    pub died_at: u64,
}

impl Man {
    pub fn fit(&self) -> bool {
        self.state == ManState::Fighting
    }
}
