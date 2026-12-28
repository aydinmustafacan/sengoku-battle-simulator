//! The battle on screen and the player's place in it.
use bevy::prelude::*;
use game_core::feedback::CommandFeedback;
use game_core::session::{LogLine, SimClock};
use naval_core::content::{find_assets_dir, load_naval_scenarios, load_sea_maps, load_ships};
use naval_core::math::{safe_norm, Vec2};
use naval_core::*;

/// Maps, scenarios and ships, loaded once.
#[derive(Resource)]
pub struct NavalContent {
    pub maps: Vec<(String, SeaMap)>,
    pub scenarios: Vec<(String, NavalScenario)>,
    pub ships: ShipLibrary,
    /// The text of `ships.ron` and `decks.ron`, which replays keep.
    pub files: [String; 2],
}

impl NavalContent {
    pub fn load() -> Self {
        let assets = find_assets_dir();
        let (ships, files) = load_ships(&assets);
        NavalContent { maps: load_sea_maps(&assets), scenarios: load_naval_scenarios(&assets), ships, files }
    }
    pub fn map(&self, stem: &str) -> Option<&SeaMap> {
        self.maps.iter().find(|(s, _)| s == stem).map(|m| &m.1)
    }
}

#[derive(Resource)]
pub struct NavalSession {
    pub battle: NavalBattle,
    pub player: u8,
    pub title: String,
    /// Watching a recording: the player can look but not give orders.
    pub replay: bool,
    pub fog_of_war: bool,
    pub files: [String; 2],
    pub log: Vec<LogLine>,
    /// Events from ticks run this frame (effects, sound).
    pub frame_events: Vec<NavalEvent>,
    /// Rejected player commands (shown to input scripts).
    pub cmd_errors: Vec<String>,
    /// How groups of ships go where they are told.
    pub formation: Formation,
    /// Ships and men before the latest tick: a place and heading, and the deck
    /// a man was on with his place there.
    ships_before: Vec<(Vec2, Vec2)>,
    men_before: Vec<(ShipId, Vec2)>,
}

impl NavalSession {
    pub fn new(battle: NavalBattle, files: [String; 2], title: String) -> Self {
        let mut s = NavalSession {
            battle,
            player: 0,
            title,
            replay: false,
            fog_of_war: true,
            files,
            log: vec![],
            frame_events: vec![],
            cmd_errors: vec![],
            formation: Formation::Keep,
            ships_before: vec![],
            men_before: vec![],
        };
        s.remember();
        s
    }

    /// Notes where everybody is; call before each tick.
    pub fn remember(&mut self) {
        self.ships_before.clear();
        self.ships_before.extend(self.battle.ships.iter().map(|s| (s.pos, s.facing)));
        self.men_before.clear();
        self.men_before.extend(self.battle.men.iter().map(|m| (m.on, m.pos)));
    }

    /// Place and heading of a ship between the last two ticks.
    pub fn ship_pose(&self, ship: ShipId, clock: &SimClock) -> (Vec2, Vec2) {
        let s = &self.battle.ships[ship as usize];
        match self.ships_before.get(ship as usize) {
            // Further apart, she was put there.
            Some(&(p, f)) if p.distance_squared(s.pos) < 9.0 => {
                (p.lerp(s.pos, clock.alpha), safe_norm(f.lerp(s.facing, clock.alpha), s.facing))
            }
            _ => (s.pos, s.facing),
        }
    }

    /// The same for a man: on his deck, or in the world once he is overboard.
    pub fn man_place(&self, man: ManId, clock: &SimClock) -> Vec2 {
        let m = &self.battle.men[man as usize];
        match self.men_before.get(man as usize) {
            Some(&(on, p)) if on == m.on && p.distance_squared(m.pos) < 4.0 => p.lerp(m.pos, clock.alpha),
            _ => m.pos,
        }
    }

    pub fn ship_visible(&self, ship: ShipId) -> bool {
        let s = &self.battle.ships[ship as usize];
        s.side == self.player || !self.fog_of_war || self.battle.visible[self.player as usize][ship as usize]
    }
    /// Where the player sees this ship, or last saw her.
    pub fn seen_at(&self, ship: ShipId) -> Option<Vec2> {
        if self.ship_visible(ship) {
            return Some(self.battle.ships[ship as usize].pos);
        }
        self.battle.last_seen[self.player as usize][ship as usize]
    }

    pub fn push_log(&mut self, text: impl Into<String>, good: bool) {
        self.log.push(LogLine { time: self.battle.time_s(), text: text.into(), good });
        if self.log.len() > 60 {
            self.log.remove(0);
        }
    }

    /// Gives an order as the player. False if it was refused.
    pub fn issue(&mut self, cmd: NavalCommand) -> bool {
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

    /// Several orders that are one action of the player: `done` confirms them
    /// once, if any ship obeys. None if there was nobody to order.
    pub fn issue_all(&mut self, cmds: impl IntoIterator<Item = NavalCommand>, done: CommandFeedback) -> Option<CommandFeedback> {
        if self.replay {
            return None;
        }
        let obeyed = cmds.into_iter().map(|c| self.issue(c)).reduce(|a, b| a | b)?;
        Some(if obeyed { done } else { CommandFeedback::InvalidOrder })
    }

    /// Switches something on for all of these ships, or off if it is on for
    /// every one of them already.
    pub fn toggle(
        &mut self,
        ships: &[ShipId],
        on: impl Fn(&Ship) -> bool,
        order: impl Fn(ShipId, bool) -> NavalCommand,
    ) -> Option<CommandFeedback> {
        let ships: Vec<ShipId> = ships.iter().copied().filter(|&s| self.battle.ships[s as usize].active()).collect();
        let all = ships.iter().all(|&s| on(&self.battle.ships[s as usize]));
        self.issue_all(ships.into_iter().map(|s| order(s, !all)), CommandFeedback::StanceChanged)
    }

    pub fn side_color(&self, side: u8) -> Color {
        let c = self.battle.setup.fleets[side as usize].color;
        Color::srgb(c[0], c[1], c[2])
    }

    /// The ship nearest to a place, if it is no further than `reach` from her side.
    pub fn ship_at(&self, clock: &SimClock, p: Vec2, reach: f32) -> Option<ShipId> {
        let shown = self.battle.ships.iter().filter(|s| s.in_the_fight() && self.ship_visible(s.id));
        let near = shown.filter_map(|s| {
            let ((at, facing), (half, radius)) = (self.ship_pose(s.id, clock), self.battle.deck_of(s.id).capsule());
            let along = (p - at).dot(facing).clamp(-half, half);
            let away = p.distance(at + facing * along) - radius;
            (away <= reach).then_some((away, s.id))
        });
        near.min_by(|a, b| a.0.total_cmp(&b.0)).map(|n| n.1)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Two ships a side in open water, drawn up.
    pub(crate) fn session() -> NavalSession {
        let content = NavalContent::load();
        let fleet = |name: &str| FleetSetup { name: name.into(), color: [1.0; 3], ships: vec!["sekibune".into(), "kobaya".into()] };
        let setup = NavalSetup {
            map: SeaMap::open(1000.0, 1000.0),
            fleets: [fleet("Own"), fleet("Foe")],
            seed: 1,
            weather: Weather::Clear,
            time_of_day: TimeOfDay::Day,
            time_limit_s: 0.0,
            attacker: None,
        };
        NavalSession::new(NavalBattle::new(setup, content.ships), content.files, "Test".into())
    }

    #[test]
    fn a_switch_goes_on_for_all_before_it_goes_off() {
        let mut s = session();
        s.issue(NavalCommand::StartBattle);
        // Orders are carried out with the next tick.
        let arrows = |s: &mut NavalSession| {
            s.battle.step();
            [0, 1].map(|i| s.battle.ships[i].fire_arrows)
        };
        s.issue(NavalCommand::FireArrows { ship: 0, on: true });
        assert_eq!(arrows(&mut s), [true, false]);
        s.toggle(&[0, 1], |s| s.fire_arrows, |ship, on| NavalCommand::FireArrows { ship, on });
        assert_eq!(arrows(&mut s), [true, true]);
        s.toggle(&[0, 1], |s| s.fire_arrows, |ship, on| NavalCommand::FireArrows { ship, on });
        assert_eq!(arrows(&mut s), [false, false]);
    }

    #[test]
    fn only_ones_own_ships_obey_and_replays_never() {
        let mut s = session();
        s.issue(NavalCommand::StartBattle);
        let foe = s.battle.ships.iter().find(|s| s.side == 1).unwrap().id;
        assert_eq!(s.issue_all([NavalCommand::Halt { ship: foe }], CommandFeedback::Halt), Some(CommandFeedback::InvalidOrder));
        assert_eq!(s.issue_all([NavalCommand::Halt { ship: 0 }], CommandFeedback::Halt), Some(CommandFeedback::Halt));
        assert_eq!(s.issue_all([], CommandFeedback::Halt), None);
        s.replay = true;
        assert!(!s.issue(NavalCommand::Halt { ship: 0 }));
    }

    #[test]
    fn ships_are_picked_by_their_sides_and_not_through_the_fog() {
        let mut s = session();
        let clock = SimClock::at_sea();
        let own = &s.battle.ships[0];
        let bow = own.pos + own.facing * s.battle.deck_of(0).length * 0.45;
        assert_eq!(s.ship_at(&clock, bow, 1.0), Some(0));
        assert_eq!(s.ship_at(&clock, bow + own.facing * 30.0, 1.0), None);
        let foe = s.battle.ships.iter().find(|s| s.side == 1).unwrap();
        let (id, at) = (foe.id, foe.pos);
        s.battle.visible[0].fill(false);
        assert_eq!(s.ship_at(&clock, at, 1.0), None);
        s.fog_of_war = false;
        assert_eq!(s.ship_at(&clock, at, 1.0), Some(id));
    }
}
