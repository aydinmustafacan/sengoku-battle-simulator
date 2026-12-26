//! Watches a battle for how its hand-to-hand fights come about: how long they
//! last, whether those who attack arrive together, and whether a reserve would
//! have had the time to help.
use sim_core::*;
use std::collections::BTreeMap;

/// How often it looks, in ticks.
const EVERY: u64 = 5;
/// A unit that hasn't fought for this long has left the fight.
const LET_GO_S: f32 = 3.0;
/// Those who arrive within this time after the first belong to the same assault.
const ASSAULT_S: f32 = 30.0;
/// This close together counts as arriving at once.
const TOGETHER_S: f32 = 5.0;
/// Whom an assault or a fight concerns.
const NEAR_M: f32 = 60.0;

/// One unit fighting hand to hand, from first contact until it let go or broke.
#[derive(Clone, Debug)]
pub struct Spell {
    pub side: u8,
    pub seconds: f32,
    /// How soon the nearest unit that was free could have been there.
    pub help_s: Option<f32>,
    /// Two or more enemies near, and no friend fighting there.
    pub alone: bool,
}

impl Spell {
    /// A reserve sent at first contact would have come in time.
    pub fn helpable(&self) -> bool {
        self.help_s.is_some_and(|h| h < self.seconds)
    }
}

/// Several units ordered to attack around the same place.
#[derive(Clone, Debug)]
pub struct Assault {
    pub side: u8,
    pub units: usize,
    /// How many of them got to fight at all, and how many with the first.
    pub arrived: usize,
    pub together: usize,
    /// From the first who arrived to the last.
    pub gap_s: f32,
    /// Our men against theirs near the first contact.
    pub odds: f32,
    /// Share of the men lost before the last had arrived.
    pub lost_waiting: f32,
}

struct Fighting {
    since: u64,
    last: u64,
    help_s: Option<f32>,
    alone: bool,
}

struct Running {
    since: u64,
    odds: f32,
    /// The men that each unit had at first contact.
    party: BTreeMap<UnitId, u32>,
    arrived: BTreeMap<UnitId, u64>,
    lost_waiting: u32,
}

#[derive(Default)]
pub struct Watch {
    fighting: Vec<Option<Fighting>>,
    running: [Option<Running>; 2],
    pub spells: Vec<Spell>,
    pub assaults: Vec<Assault>,
}

fn seconds(ticks: u64) -> f32 {
    ticks as f32 / TICK_HZ as f32
}

impl Watch {
    /// Call after each step of the battle.
    pub fn look(&mut self, b: &Battle) {
        if b.phase == Phase::Battle && !b.tick.is_multiple_of(EVERY) {
            return;
        }
        self.fighting.resize_with(b.units.len(), || None);
        // Cutting down those who flee is no fight.
        let fights = |u: &Unit| {
            let at = |e: &Unit| e.side != u.side && e.is_active() && e.centroid.distance(u.centroid) < u.radius + e.radius + 5.0;
            u.is_active() && !u.is_general && u.in_melee && b.units.iter().any(at)
        };
        let now: Vec<bool> = b.units.iter().map(fights).collect();
        for u in &b.units {
            let i = u.id as usize;
            if now[i] {
                if self.fighting[i].is_none() {
                    let near = |v: &&Unit| v.id != u.id && v.is_active() && v.centroid.distance(u.centroid) < NEAR_M;
                    let foes = b.units.iter().filter(near).filter(|v| v.side != u.side).count();
                    let friends = b.units.iter().filter(near).filter(|v| v.side == u.side && v.in_melee).count();
                    self.fighting[i] =
                        Some(Fighting { since: b.tick, last: b.tick, help_s: help(b, u, &now), alone: foes >= 2 && friends == 0 });
                    self.arrive(b, u);
                }
                if let Some(f) = &mut self.fighting[i] {
                    f.last = b.tick;
                }
            }
            let over = |f: &Fighting| !u.is_active() || b.phase != Phase::Battle || seconds(b.tick - f.last) > LET_GO_S;
            if let Some(f) = self.fighting[i].take_if(|f| over(f)) {
                self.spells.push(Spell { side: u.side, seconds: seconds(f.last - f.since), help_s: f.help_s, alone: f.alone });
            }
        }
        for side in 0..2u8 {
            let over = |r: &Running| b.phase != Phase::Battle || seconds(b.tick - r.since) > ASSAULT_S;
            if let Some(r) = self.running[side as usize].take_if(|r| over(r)) {
                self.assaults.extend(r.end(side));
            }
        }
    }

    /// A unit makes contact: the first of an assault, or one more.
    fn arrive(&mut self, b: &Battle, u: &Unit) {
        let slot = &mut self.running[u.side as usize];
        let r = slot.get_or_insert_with(|| {
            let ordered = |v: &&Unit| {
                let foot_or_horse = !v.is_general && !b.defs.defs[v.def].class.is_missile();
                let attacks = matches!(v.order, Order::Attack { .. });
                v.side == u.side && v.is_active() && foot_or_horse && attacks && v.centroid.distance(u.centroid) < 2.0 * NEAR_M
            };
            let men = |side: u8| {
                let here = b.units.iter().filter(|v| v.side == side && v.is_active() && v.centroid.distance(u.centroid) < NEAR_M);
                here.map(|v| v.alive as f32).sum::<f32>()
            };
            Running {
                since: b.tick,
                odds: men(u.side) / men(1 - u.side).max(1.0),
                party: b.units.iter().filter(ordered).map(|v| (v.id, v.alive)).collect(),
                arrived: BTreeMap::new(),
                lost_waiting: 0,
            }
        });
        if r.party.contains_key(&u.id) && !r.arrived.contains_key(&u.id) {
            r.arrived.insert(u.id, b.tick);
            r.lost_waiting = r.party.iter().map(|(&id, &men)| men.saturating_sub(b.units[id as usize].alive)).sum();
        }
    }
}

impl Running {
    /// One unit alone isn't an assault.
    fn end(self, side: u8) -> Option<Assault> {
        let (first, last) = (*self.arrived.values().min()?, *self.arrived.values().max()?);
        (self.party.len() > 1).then(|| Assault {
            side,
            units: self.party.len(),
            arrived: self.arrived.len(),
            together: self.arrived.values().filter(|&&t| seconds(t - first) <= TOGETHER_S).count(),
            gap_s: seconds(last - first),
            odds: self.odds,
            lost_waiting: self.lost_waiting as f32 / self.party.values().sum::<u32>().max(1) as f32,
        })
    }
}

/// Seconds until the nearest free unit could be there, with a moment to decide.
fn help(b: &Battle, at: &Unit, fighting: &[bool]) -> Option<f32> {
    let free = |v: &&Unit| {
        v.side == at.side && v.id != at.id && v.is_active() && !v.is_general && !fighting[v.id as usize] && {
            !b.defs.defs[v.def].class.is_missile()
        }
    };
    let eta = |v: &Unit| {
        let way = (v.centroid.distance(at.centroid) - v.radius - at.radius).max(0.0);
        2.0 + way / (b.defs.defs[v.def].run_speed * 0.9)
    };
    b.units.iter().filter(free).map(eta).reduce(f32::min)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arena::{battle, field, Man, Task};

    /// Three units go for three; the third starts `late` metres further back.
    fn assault(late: f32) -> Watch {
        let man = |side: u8, x: f32, y: f32| Man::new("katana_samurai", side, 400.0 + x, 400.0 + y, Task::Hold);
        let xs = [-40.0, 0.0, 40.0];
        let mut men: Vec<Man> = xs.iter().map(|&x| man(0, x, if x > 0.0 { -30.0 - late } else { -30.0 })).collect();
        men.extend(xs.map(|x| man(1, x, 30.0)));
        let (mut b, ids) = battle(field(0.0), &men, &DefLibrary::builtin(), 5);
        for k in 0..3 {
            b.issue(0, Command::Attack { unit: ids[k], target: ids[k + 3], run: true }).unwrap();
        }
        let mut w = Watch::default();
        while b.phase == Phase::Battle && b.time_s() < 90.0 {
            b.step();
            w.look(&b);
        }
        w
    }

    #[test]
    fn it_tells_whether_an_assault_arrives_together() {
        let (level, ragged) = (assault(0.0), assault(60.0));
        let first = |w: &Watch| w.assaults.iter().find(|a| a.side == 0).cloned().expect("an assault");
        let (level, ragged) = (first(&level), first(&ragged));
        assert_eq!((level.units, level.together), (3, 3), "{level:?}");
        assert_eq!((ragged.units, ragged.together), (3, 2), "{ragged:?}");
        assert!(ragged.arrived < 3 || ragged.gap_s > 5.0, "{ragged:?}");
    }

    #[test]
    fn every_fight_is_recorded_with_its_length() {
        let w = assault(0.0);
        assert!(w.spells.iter().filter(|s| s.side == 1).count() >= 3);
        assert!(w.spells.iter().any(|s| s.seconds > 2.0), "{:?}", w.spells);
    }
}
