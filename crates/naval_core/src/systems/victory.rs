//! When a battle is over, and who has won it.
use crate::battle::*;

impl NavalBattle {
    pub(crate) fn check_end(&mut self) {
        let fights = [0u8, 1].map(|side| self.ships.iter().any(|s| s.side == side && s.active()));
        let name = |s: usize| self.setup.fleets[s].name.clone();
        let (winner, reason) = match fights {
            [true, true] => {
                if self.ticks_left() != Some(0) {
                    return;
                }
                self.on_time()
            }
            [true, false] => (Some(0), format!("{} has no ship left that fights", name(1))),
            [false, true] => (Some(1), format!("{} has no ship left that fights", name(0))),
            [false, false] => (None, "Neither fleet has a ship left that fights".into()),
        };
        self.finish(winner, reason);
    }

    /// Ends the battle; also for a player who gives up.
    pub fn finish(&mut self, winner: Option<u8>, reason: String) {
        self.phase = Phase::Ended;
        self.events.push(NavalEvent::BattleEnded { winner });
        let ships = self
            .ships
            .iter()
            .map(|s| ShipReport { ship: s.id, crew: s.crew, crew_max: s.crew_max, kills: s.kills, prizes: s.prizes, fate: s.fate })
            .collect();
        self.result = Some(NavalResult { winner, reason, ships });
    }

    fn on_time(&self) -> (Option<u8>, String) {
        let name = |s: u8| &self.setup.fleets[s as usize].name;
        if let Some(a) = self.setup.attacker {
            return (Some(1 - a), format!("{} held until time ran out", name(1 - a)));
        }
        let left = [0, 1].map(|s| self.strength(s) / self.strength_at_start(s).max(1.0));
        if (left[0] - left[1]).abs() < 0.08 {
            return (None, "Time ran out with neither fleet ahead".into());
        }
        let w = u8::from(left[1] > left[0]);
        (Some(w), format!("Time ran out with more of {} afloat", name(w)))
    }
}
