//! The running battle as Bevy resources: the battle itself, what the player
//! has selected, and the clock that maps frames to simulation ticks.
//!
//! Who gives the orders (AI or a recording) and how a battle starts is
//! `game_session`'s business, so that the renderers don't depend on the AI.
use bevy::prelude::*;
use sim_core::Command;
use sim_core::*;

/// The simulation step. Order within a frame: cursor -> player input -> sim
/// -> rendering / audio. Without this the scheduler could run the sim before
/// or after this frame's clicks, so orders landed a tick early or late at random.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct SimSet;

/// A logged message shown in the battle log.
pub struct LogLine {
    pub time: f32,
    pub text: String,
    pub good: bool,
}

/// The battle on screen and the player's place in it.
#[derive(Resource)]
pub struct BattleSession {
    pub battle: Battle,
    pub player: u8,
    pub title: String,
    pub tutorial: bool,
    /// Watching a recording: the player can look but not give orders.
    pub replay: bool,
    pub fog_of_war: bool,
    /// The unit file the battle started with (saved in replays).
    pub units_ron: String,
    pub log: Vec<LogLine>,
    /// Events from ticks run this frame (effects, audio).
    pub frame_events: Vec<BattleEvent>,
    /// Rejected player commands (shown to input scripts).
    pub cmd_errors: Vec<String>,
}

impl BattleSession {
    pub fn new(battle: Battle, units_ron: String, title: String) -> Self {
        BattleSession {
            battle,
            player: 0,
            title,
            tutorial: false,
            replay: false,
            fog_of_war: true,
            units_ron,
            log: Vec::new(),
            frame_events: Vec::new(),
            cmd_errors: Vec::new(),
        }
    }
    /// Can the player see this unit?
    pub fn unit_visible(&self, unit: UnitId) -> bool {
        let u = &self.battle.units[unit as usize];
        u.side == self.player || !self.fog_of_war || self.battle.visible[self.player as usize][unit as usize]
    }
    pub fn push_log(&mut self, text: String, good: bool) {
        let time = self.battle.time_s();
        self.log.push(LogLine { time, text, good });
        if self.log.len() > 60 {
            self.log.remove(0);
        }
    }
    /// Give an order as the player.
    pub fn issue(&mut self, cmd: Command) {
        if self.replay {
            return;
        }
        if let Err(e) = self.battle.issue(self.player, cmd.clone()) {
            self.cmd_errors.push(format!("{cmd:?}: {e:?}"));
        }
    }
    pub fn side_color(&self, side: u8) -> Color {
        let c = self.battle.setup.armies[side as usize].color;
        Color::srgb(c[0], c[1], c[2])
    }
}

/// The player's selected units, control groups and the unit under the cursor.
#[derive(Resource, Default)]
pub struct Selection {
    pub units: Vec<UnitId>,
    pub groups: [Vec<UnitId>; 10],
    pub hovered: Option<UnitId>,
}

impl Selection {
    pub fn toggle(&mut self, unit: UnitId) {
        match self.units.iter().position(|&u| u == unit) {
            Some(i) => {
                self.units.remove(i);
            }
            None => self.units.push(unit),
        }
    }
}

/// Most ticks simulated in one frame; beyond that the game slows down.
pub const MAX_TICKS_PER_FRAME: u32 = 16;

/// Playback clock: turns frame time into ticks and interpolates between them.
#[derive(Resource)]
pub struct SimClock {
    pub speed: f32,
    pub paused: bool,
    /// Seconds of game time not yet simulated.
    pub acc: f32,
    /// How far this frame is between the last two ticks (0..1).
    pub alpha: f32,
    /// Soldier positions before the latest tick.
    prev: Vec<Vec2>,
}

impl SimClock {
    pub fn new(battle: &Battle) -> Self {
        let mut clock = SimClock { speed: 1.0, paused: false, acc: 0.0, alpha: 1.0, prev: Vec::new() };
        clock.remember(battle);
        clock
    }
    /// Note where the soldiers are; call before each tick.
    pub fn remember(&mut self, battle: &Battle) {
        self.prev.clear();
        self.prev.extend(battle.soldiers.iter().map(|s| s.pos));
    }
    /// Interpolated soldier position.
    pub fn soldier_pos(&self, battle: &Battle, i: usize) -> Vec2 {
        let cur = battle.soldiers[i].pos;
        match self.prev.get(i) {
            Some(p) if p.distance_squared(cur) < 100.0 => p.lerp(cur, self.alpha),
            _ => cur,
        }
    }
}
