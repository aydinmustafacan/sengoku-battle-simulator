//! The running battle as Bevy resources: the battle itself, what the player
//! has selected, and the clock that maps frames to simulation ticks.
//!
//! Who gives the orders (AI or a recording) and how a battle starts is
//! `game_session`'s business, so that the renderers don't depend on the AI.
use crate::feedback::CommandFeedback;
use crate::relief::Land;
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
    /// The ground as the 3D view shows it.
    pub land: Land,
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
            land: Land::new(battle.map(), &battle.terrain),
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
    /// Where the player sees this unit, or last saw it.
    pub fn seen_at(&self, unit: UnitId) -> Option<Vec2> {
        if self.unit_visible(unit) {
            return Some(self.battle.units[unit as usize].centroid);
        }
        self.battle.last_seen[self.player as usize][unit as usize]
    }
    pub fn push_log(&mut self, text: String, good: bool) {
        let time = self.battle.time_s();
        self.log.push(LogLine { time, text, good });
        if self.log.len() > 60 {
            self.log.remove(0);
        }
    }
    /// Give an order as the player. False if it was refused.
    pub fn issue(&mut self, cmd: Command) -> bool {
        if self.replay {
            return false;
        }
        match self.battle.issue(self.player, cmd.clone()) {
            Ok(()) => true,
            Err(e) => {
                self.cmd_errors.push(format!("{cmd:?}: {e:?}"));
                false
            }
        }
    }
    /// Gives several orders that are one action of the player: `done` confirms
    /// them once, if any unit obeys. None if there was nobody to order.
    pub fn issue_all(&mut self, cmds: impl IntoIterator<Item = Command>, done: CommandFeedback) -> Option<CommandFeedback> {
        if self.replay {
            return None;
        }
        // Every order has to be given, even after one was obeyed.
        let obeyed = cmds.into_iter().map(|c| self.issue(c)).reduce(|a, b| a | b)?;
        Some(if obeyed { done } else { CommandFeedback::InvalidOrder })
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
    /// What of a castle is under the cursor.
    pub piece: Option<u16>,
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
    /// What to confirm after the player selected something; None if nothing is.
    pub fn feedback(&self) -> Option<CommandFeedback> {
        match self.units[..] {
            [] => None,
            [unit] => Some(CommandFeedback::UnitSelected(unit)),
            _ => Some(CommandFeedback::GroupSelected),
        }
    }
}

/// Most ticks simulated in one frame; beyond that the game slows down.
pub const MAX_TICKS_PER_FRAME: u32 = 16;

/// Playback clock: turns frame time into ticks and interpolates between them.
#[derive(Resource)]
#[cfg_attr(test, derive(Default))]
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
        let mut clock = SimClock::at_sea();
        clock.remember(battle);
        clock
    }
    /// One that remembers no soldiers: `naval_session` looks after its own.
    pub fn at_sea() -> Self {
        SimClock { speed: 1.0, paused: false, acc: 0.0, alpha: 1.0, prev: Vec::new() }
    }
    /// The keys that pause the battle and change its speed.
    pub fn keys(&mut self, keys: &ButtonInput<KeyCode>) {
        if keys.just_pressed(KeyCode::KeyB) {
            self.paused = !self.paused;
        }
        if keys.just_pressed(KeyCode::Equal) || keys.just_pressed(KeyCode::NumpadAdd) {
            self.speed = (self.speed * 2.0).min(8.0);
        }
        if keys.just_pressed(KeyCode::Minus) || keys.just_pressed(KeyCode::NumpadSubtract) {
            self.speed = (self.speed * 0.5).max(0.25);
        }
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

#[cfg(test)]
mod tests {
    use super::*;
    use sim_core::content::{find_assets_dir, load_maps};

    fn session() -> BattleSession {
        let map = load_maps(&find_assets_dir()).remove(0).1;
        let army = |units: &[&str]| ArmySetup {
            name: "Army".into(),
            color: [1.0; 3],
            units: units.iter().map(|u| u.to_string()).collect(),
            no_general: true,
        };
        let armies = [army(&["yari_ashigaru"; 5]), army(&["yari_ashigaru"])];
        let setup =
            BattleSetup { map, armies, seed: 1, weather: Weather::Clear, time_of_day: TimeOfDay::Day, time_limit_s: 0.0, attacker: None };
        let mut s = BattleSession::new(Battle::new(setup, DefLibrary::builtin()), String::new(), "test".into());
        s.issue(Command::StartBattle);
        s
    }

    #[test]
    fn many_units_told_to_attack_are_one_confirmation() {
        let mut s = session();
        let orders = |units: std::ops::Range<u32>| units.map(|unit| Command::Attack { unit, target: 5, run: false });
        assert_eq!(s.issue_all(orders(0..5), CommandFeedback::Attack), Some(CommandFeedback::Attack));
        assert_eq!(s.battle.log.len(), 6, "all five were told, after the start");
        // One of them obeying is enough; none is an invalid order.
        assert_eq!(s.issue_all(orders(4..7), CommandFeedback::Attack), Some(CommandFeedback::Attack));
        assert_eq!(s.issue_all(orders(5..7), CommandFeedback::Attack), Some(CommandFeedback::InvalidOrder));
        assert_eq!(s.issue_all([], CommandFeedback::Attack), None);
        s.replay = true;
        assert_eq!(s.issue_all(orders(0..5), CommandFeedback::Attack), None);
    }

    #[test]
    fn space_shows_the_way_of_the_whole_army() {
        use crate::plans::{marks, Mark, SHOW_PLANS};
        let mut s = session();
        let (a, b) = (s.battle.units[0].centroid + Vec2::Y * 60.0, s.battle.units[0].centroid + Vec2::Y * 90.0);
        let go = |unit, dest| Command::Move { unit, dest, facing: None, files: None, run: false };
        s.issue_all([go(0, a), Command::Queue(Box::new(go(0, b))), go(1, a)], CommandFeedback::Move);
        // The enemy's plans stay secret.
        s.battle.issue(1, go(5, a)).unwrap();
        s.battle.step();
        let places = |s: &BattleSession, selected: &[UnitId], keys: &ButtonInput<KeyCode>| {
            let selection = Selection { units: selected.to_vec(), ..default() };
            marks(s, &selection, keys).iter().filter(|m| matches!(m.0, Mark::Place(..))).count()
        };
        let mut keys = ButtonInput::default();
        assert_eq!([places(&s, &[], &keys), places(&s, &[0], &keys)], [0, 2]);
        keys.press(SHOW_PLANS);
        assert_eq!([places(&s, &[], &keys), places(&s, &[0], &keys)], [3, 3]);
    }

    #[test]
    fn selecting_is_confirmed_once_and_deselecting_is_not() {
        let mut sel = Selection::default();
        assert_eq!(sel.feedback(), None);
        sel.toggle(3);
        assert_eq!(sel.feedback(), Some(CommandFeedback::UnitSelected(3)));
        sel.toggle(4);
        assert_eq!(sel.feedback(), Some(CommandFeedback::GroupSelected));
    }
}
