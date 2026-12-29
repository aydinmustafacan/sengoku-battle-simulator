//! When a battle ends and who has won. The reasons for these rules are in
//! `docs/adr/0001-time-limit-and-battle-roles.md`.
use crate::army::MoraleState;
use crate::battle::{Battle, BattleEvent};
use crate::systems::siege::HOLD_S;
use crate::TICK_HZ;

/// Ticks without fighting after which a beaten army gives up.
const QUIET_TICKS: u64 = 60 * TICK_HZ as u64;

/// How a battle ended.
#[derive(Clone, Copy, Debug, PartialEq)]
enum End {
    Routed {
        loser: u8,
    },
    BothBroken,
    /// Too few are left to go on, so they leave the field.
    Retreat {
        loser: u8,
        left: u32,
    },
    /// The attacker has the castle's highest storey, and has kept it.
    Taken,
    /// The time is up and the defender is still there.
    Held {
        defender: u8,
    },
    /// The time is up in a battle without an attacker (older replays).
    TimeUp,
}

/// Soldiers per side.
#[derive(Clone, Copy)]
struct Strength {
    initial: [u32; 2],
    fighting: [u32; 2],
    /// Running away, but may still rally.
    fleeing: [u32; 2],
}

/// `quiet` means that there has been no fighting for a while.
fn verdict(attacker: Option<u8>, strength: Strength, time_up: bool, quiet: bool) -> Option<End> {
    let Strength { initial, fighting, fleeing } = strength;
    // An army is routed when what still fights is a remnant, less than a tenth.
    // The general quits the field rather than fight on with a handful.
    let routed = [0, 1].map(|s| fighting[s] == 0 || fighting[s] * 10 < initial[s]);
    match routed {
        [true, true] => return Some(End::BothBroken),
        [false, true] => return Some(End::Routed { loser: 1 }),
        [true, false] => return Some(End::Routed { loser: 0 }),
        [false, false] => {}
    }
    let Some(attacker) = attacker else { return time_up.then_some(End::TimeUp) };
    let defender = 1 - attacker;
    let (a, d) = (attacker as usize, defender as usize);
    // Before the time is up, units that may rally can still turn the battle.
    let left = if time_up { fighting } else { [0, 1].map(|s| fighting[s] + fleeing[s]) };
    // Beaten: at least 80% lost.
    let beaten = [0, 1].map(|s| left[s] * 5 <= initial[s]);
    if !(time_up || quiet && (beaten[0] || beaten[1])) {
        return None;
    }
    Some(if beaten[d] && (!beaten[a] || left[a] > left[d]) {
        End::Retreat { loser: defender, left: left[d] }
    } else if beaten[a] {
        End::Retreat { loser: attacker, left: left[a] }
    } else {
        End::Held { defender }
    })
}

impl Battle {
    /// Ticks until the time is up; None without a time limit.
    pub fn ticks_left(&self) -> Option<u64> {
        let limit = self.setup.time_limit_s;
        (limit > 0.0).then(|| ((limit * TICK_HZ as f32) as u64).saturating_sub(self.tick))
    }

    pub(crate) fn check_end(&mut self) {
        let fought = |e: &BattleEvent| matches!(e, BattleEvent::Killed { .. } | BattleEvent::MeleeHit { .. } | BattleEvent::Fired { .. });
        if self.events.iter().any(fought) {
            self.last_fight = self.tick;
        }
        // Generals don't count: a lone fast unit could drag the battle out.
        let mut strength = Strength { initial: [0; 2], fighting: [0; 2], fleeing: [0; 2] };
        for u in self.units.iter().filter(|u| !u.is_general) {
            let side = u.side as usize;
            strength.initial[side] += u.initial;
            if u.is_active() {
                strength.fighting[side] += u.alive;
            } else if u.morale_state == MoraleState::Routing {
                strength.fleeing[side] += u.alive;
            }
        }
        let time_up = self.ticks_left() == Some(0);
        let quiet = self.tick >= self.last_fight + QUIET_TICKS;
        let taken = self.top_held >= HOLD_S;
        let end = verdict(self.setup.attacker, strength, time_up, quiet).filter(|e| !taken || matches!(e, End::Routed { .. }));
        let Some(end) = end.or(taken.then_some(End::Taken)) else { return };
        let name = |side: u8| &self.setup.armies[side as usize].name;
        let clock = if time_up { "Time is up: " } else { "" };
        let (winner, reason) = match end {
            End::Routed { loser } => (Some(1 - loser), format!("{} has been routed", name(loser))),
            End::BothBroken => (None, "Both armies have broken".to_string()),
            End::Retreat { loser, left } => {
                let all = strength.initial[loser as usize];
                let lost = (all - left) * 100 / all;
                (Some(1 - loser), format!("{clock}{} has lost {lost}% of its force and retreats", name(loser)))
            }
            End::Taken => {
                let castle = self.terrain.castle.as_ref().map_or(1, |c| c.side);
                (Some(1 - castle), format!("{} has taken the castle", name(1 - castle)))
            }
            End::Held { defender } => (Some(defender), format!("{clock}{} holds the field", name(defender))),
            End::TimeUp => (None, "Time limit reached".to_string()),
        };
        self.finish(winner, reason);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Armies of 1000 with this many still fighting and nobody fleeing.
    fn left(fighting: [u32; 2]) -> Strength {
        Strength { initial: [1000; 2], fighting, fleeing: [0; 2] }
    }

    #[test]
    fn at_the_time_limit_the_attacker_needs_the_defender_beaten() {
        for attacker in [0u8, 1] {
            let defender = 1 - attacker;
            let end = |attackers: u32, defenders: u32| {
                let mut fighting = [0; 2];
                fighting[attacker as usize] = attackers;
                fighting[defender as usize] = defenders;
                verdict(Some(attacker), left(fighting), true, false)
            };
            assert_eq!(end(900, 200), Some(End::Retreat { loser: defender, left: 200 }));
            assert_eq!(end(900, 201), Some(End::Held { defender }));
            // Both beaten: whoever has more left; a tie goes to the defender.
            assert_eq!(end(190, 150), Some(End::Retreat { loser: defender, left: 150 }));
            assert_eq!(end(150, 150), Some(End::Retreat { loser: attacker, left: 150 }));
            assert_eq!(end(150, 190), Some(End::Retreat { loser: attacker, left: 150 }));
        }
    }

    #[test]
    fn a_beaten_army_retreats_early_only_once_the_fighting_stops() {
        assert_eq!(verdict(Some(0), left([900, 200]), false, false), None);
        assert_eq!(verdict(Some(0), left([900, 200]), false, true), Some(End::Retreat { loser: 1, left: 200 }));
        assert_eq!(verdict(Some(0), left([200, 900]), false, true), Some(End::Retreat { loser: 0, left: 200 }));
        assert_eq!(verdict(Some(0), left([900, 201]), false, true), None);
    }

    #[test]
    fn fleeing_units_are_lost_at_the_time_limit_but_not_before() {
        let strength = Strength { fleeing: [0, 100], ..left([900, 150]) };
        assert_eq!(verdict(Some(0), strength, false, true), None);
        assert_eq!(verdict(Some(0), strength, true, true), Some(End::Retreat { loser: 1, left: 150 }));
    }

    #[test]
    fn a_rout_ends_the_battle_whatever_the_roles() {
        for attacker in [None, Some(0), Some(1)] {
            assert_eq!(verdict(attacker, left([900, 99]), false, false), Some(End::Routed { loser: 1 }));
            assert_eq!(verdict(attacker, left([50, 50]), true, true), Some(End::BothBroken));
        }
    }

    #[test]
    fn battles_without_an_attacker_keep_the_old_rules() {
        assert_eq!(verdict(None, left([900, 150]), false, true), None);
        assert_eq!(verdict(None, left([900, 150]), true, true), Some(End::TimeUp));
    }
}
