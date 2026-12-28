//! What the battle log says of the last tick.
use crate::NavalSession;
use naval_core::*;

/// Seconds before the same line may stand in the log again.
const STALE_S: f32 = 45.0;

pub fn tell(session: &mut NavalSession) {
    warn_of_time(session);
    for e in session.battle.events.clone() {
        let Some((text, good)) = line(session, &e) else { continue };
        // A fire that flares up again and again is news once.
        let now = session.battle.time_s();
        if !session.log.iter().any(|l| l.text == text && now - l.time < STALE_S) {
            session.push_log(text, good);
        }
    }
}

/// The line, and whether it is good news.
fn line(session: &NavalSession, e: &NavalEvent) -> Option<(String, bool)> {
    let (b, player) = (&session.battle, session.player);
    let ours = |s: ShipId| b.ships[s as usize].side == player;
    // "Our" or "Enemy", type and name; nothing of what nobody sees.
    let name = |s: ShipId| {
        let whose = if ours(s) { "Our" } else { "The enemy" };
        format!("{whose} {} {}", b.def_of(s).name.to_lowercase(), b.ships[s as usize].name)
    };
    let seen = |s: ShipId| session.ship_visible(s);
    Some(match *e {
        NavalEvent::OnFire { ship } if seen(ship) => (format!("{} is on fire!", name(ship)), !ours(ship)),
        NavalEvent::FireOut { ship } if ours(ship) => (format!("{} has put her fire out", name(ship)), true),
        NavalEvent::Boarded { by, ship } if seen(ship) => (format!("{} is boarding {}", name(by), b.ships[ship as usize].name), ours(by)),
        NavalEvent::Taken { ship, by } => (format!("{} is taken!", name(ship)), by == player),
        NavalEvent::Sinking { ship } if seen(ship) => (format!("{} is sinking!", name(ship)), !ours(ship)),
        NavalEvent::Fleeing { ship } if seen(ship) => (format!("{} has lost heart and flees", name(ship)), !ours(ship)),
        NavalEvent::Rallied { ship } if seen(ship) => (format!("{} turns back to the fight", name(ship)), ours(ship)),
        NavalEvent::Escaped { ship } => (format!("{} has left the battle", name(ship)), !ours(ship)),
        NavalEvent::Aground { ship } if ours(ship) => (format!("{} has run aground!", name(ship)), false),
        NavalEvent::Rammed { by, ship, force } if force > 2.2 && !ours(by) == ours(ship) && seen(ship) => {
            (format!("{} rams {}", name(by), b.ships[ship as usize].name), ours(by))
        }
        NavalEvent::FlagshipLost { side } if side == player => ("Our flagship is lost!".into(), false),
        NavalEvent::FlagshipLost { .. } => ("The enemy flagship is lost!".into(), true),
        NavalEvent::Drum { ship } if ours(ship) => ("The admiral's drum heartens the fleet".into(), true),
        NavalEvent::TideTurns => ("The tide turns".into(), true),
        _ => return None,
    })
}

/// Says how much time is left at five minutes and at one.
fn warn_of_time(session: &mut NavalSession) {
    let b = &session.battle;
    let left = match b.ticks_left() {
        Some(l) if l == 300 * TICK_HZ as u64 => "5 minutes",
        Some(l) if l == 60 * TICK_HZ as u64 => "1 minute",
        _ => return,
    };
    let (rest, good) = match b.setup.attacker {
        Some(a) if a == session.player => ("beat them or they hold the water", false),
        Some(_) => ("hold on", true),
        None => ("whoever has more left will win", true),
    };
    session.push_log(format!("{left} left: {rest}!"), good);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::tests::session;

    #[test]
    fn the_log_does_not_repeat_itself() {
        let mut s = session();
        s.battle.events = vec![NavalEvent::OnFire { ship: 0 }, NavalEvent::OnFire { ship: 0 }, NavalEvent::OnFire { ship: 1 }];
        tell(&mut s);
        tell(&mut s);
        assert_eq!(s.log.len(), 2, "{:?}", s.log.iter().map(|l| &l.text).collect::<Vec<_>>());
        assert!(!s.log[0].good && s.log[0].text.starts_with("Our "));
    }

    #[test]
    fn what_nobody_sees_is_not_told() {
        let mut s = session();
        let foe = s.battle.ships.iter().find(|s| s.side == 1).unwrap().id;
        s.battle.visible[0].fill(false);
        s.battle.events = vec![NavalEvent::OnFire { ship: foe }, NavalEvent::Fleeing { ship: foe }];
        tell(&mut s);
        assert!(s.log.is_empty());
    }
}
