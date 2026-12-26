//! `headless regret`: what would have happened with other orders? Battles are
//! copied at moments when the armies are close; in each copy one side does
//! something else for a while, then its general takes over again. The copies
//! get other luck, so that a value is the mean of several futures.
//!
//!   headless regret [--a v3:hard] [--b v3:hard] [--role attacker|defender] [--battles 14] [--csv FILE]
use crate::duel::{defenders, Game, Spec};
use crate::stats::grouped_ci;
use rayon::prelude::*;
use sim_core::math::safe_norm;
use sim_core::*;
use std::fmt::Write;

/// Something else to do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Other {
    /// Nothing: the general goes on.
    Nothing,
    /// Archers go up to where they can shoot, each at its own enemy...
    ArchersShoot,
    /// ...or all at the nearest one...
    ArchersFocus,
    /// ...or go back out of range.
    ArchersBack,
    /// The foot soldiers charge whoever is nearest...
    LineCharges,
    /// ...or stand where they are...
    LineStands,
    /// ...or go back 80 m.
    LineBack,
    /// Horsemen charge the nearest archers...
    HorseAtArchers,
    /// ...or stay out of it.
    HorseWaits,
    /// Everybody goes for the nearest enemy.
    AllOut,
    /// Archers shoot, the others stay behind them.
    ShootFirst,
}

pub const OTHERS: [Other; 10] = [
    Other::ArchersShoot,
    Other::ArchersFocus,
    Other::ArchersBack,
    Other::LineCharges,
    Other::LineStands,
    Other::LineBack,
    Other::HorseAtArchers,
    Other::HorseWaits,
    Other::AllOut,
    Other::ShootFirst,
];

#[derive(PartialEq)]
enum Arm {
    Archers,
    Line,
    Horse,
    General,
}

fn arm(b: &Battle, u: &Unit) -> Arm {
    let c = b.defs.defs[u.def].class;
    match c {
        UnitClass::General => Arm::General,
        UnitClass::MissileInfantry if b.unit_ammo(u.id as usize) > 0 => Arm::Archers,
        c if c.is_cavalry() => Arm::Horse,
        _ => Arm::Line,
    }
}

impl Other {
    fn takes(self, a: &Arm) -> bool {
        use Other::*;
        match self {
            Nothing => false,
            ArchersShoot | ArchersFocus | ArchersBack => *a == Arm::Archers,
            LineCharges | LineStands | LineBack => *a == Arm::Line,
            HorseAtArchers | HorseWaits => *a == Arm::Horse,
            AllOut | ShootFirst => *a != Arm::General,
        }
    }

    /// Orders for the units it takes over; `first` when it begins.
    fn orders(self, b: &Battle, side: u8, first: bool) -> Vec<Command> {
        let seen = |e: &&Unit| e.side != side && e.is_active() && b.visible[side as usize][e.id as usize];
        let foes: Vec<&Unit> = b.units.iter().filter(seen).collect();
        let mut out = Vec::new();
        let mut shot_at: Vec<UnitId> = Vec::new();
        let archers: Vec<Vec2> =
            b.units.iter().filter(|u| u.side == side && u.is_active() && arm(b, u) == Arm::Archers).map(|u| u.centroid).collect();
        for u in b.units.iter().filter(|u| u.side == side && u.is_active()) {
            let a = arm(b, u);
            if !self.takes(&a) {
                continue;
            }
            let dist = |e: &&&Unit| e.centroid.distance(u.centroid);
            let Some(near) = foes.iter().min_by(|x, y| dist(x).total_cmp(&dist(y))) else { continue };
            let attack = |e: &Unit| Command::Attack { unit: u.id, target: e.id, run: e.centroid.distance(u.centroid) < 60.0 };
            let back = |d: f32| {
                let to = u.centroid + safe_norm(u.centroid - near.centroid, -u.facing) * d;
                Command::Move {
                    unit: u.id,
                    dest: b.terrain.nearest_passable(to),
                    facing: Some(-safe_norm(u.centroid - near.centroid, -u.facing)),
                    files: None,
                    run: false,
                }
            };
            let own = |taken: &mut Vec<UnitId>| {
                let e = foes.iter().min_by(|x, y| {
                    let cost = |e: &Unit| e.centroid.distance(u.centroid) + 60.0 * taken.iter().filter(|t| **t == e.id).count() as f32;
                    cost(x).total_cmp(&cost(y))
                });
                e.inspect(|e| taken.push(e.id)).copied()
            };
            match (self, &a) {
                (Other::ArchersShoot | Other::ShootFirst | Other::AllOut, Arm::Archers) => {
                    if let Some(e) = own(&mut shot_at) {
                        out.push(attack(e));
                    }
                }
                (Other::ArchersFocus, _) => {
                    let middle = archers.iter().sum::<Vec2>() / archers.len().max(1) as f32;
                    if let Some(e) = foes.iter().min_by(|x, y| x.centroid.distance(middle).total_cmp(&y.centroid.distance(middle))) {
                        out.push(attack(e));
                    }
                }
                (Other::ArchersBack, _) if first => out.push(back(100.0)),
                (Other::LineBack, _) if first => out.push(back(80.0)),
                (Other::ShootFirst, _) if first && near.centroid.distance(u.centroid) < 190.0 && !u.in_melee => out.push(back(60.0)),
                (Other::LineStands | Other::HorseWaits, _) if first && !u.in_melee => out.push(Command::Halt { unit: u.id }),
                (Other::LineCharges | Other::AllOut, _) if !u.in_melee => out.push(attack(near)),
                (Other::HorseAtArchers, _) if !u.in_melee => {
                    let bows = foes.iter().filter(|e| b.defs.defs[e.def].class == UnitClass::MissileInfantry);
                    if let Some(e) = bows.min_by(|x, y| dist(x).total_cmp(&dist(y))) {
                        out.push(Command::Attack { unit: u.id, target: e.id, run: true });
                    }
                }
                _ => {}
            }
        }
        out
    }
}

/// Our share of the army still in the fight minus theirs, from -1 to 1; the
/// winner of a finished battle gets a bonus.
pub fn value(b: &Battle, side: u8) -> f32 {
    let share = |s: u8| {
        let (mut now, mut all) = (0.0, 0.0);
        for u in b.units.iter().filter(|u| u.side == s && !u.is_general) {
            let p = b.defs.defs[u.def].power();
            all += u.initial as f32 * p;
            now += u.alive as f32
                * p
                * if u.is_active() {
                    1.0
                } else if u.morale_state == MoraleState::Routing {
                    0.4
                } else {
                    0.0
                };
        }
        now / f32::max(all, 1.0)
    };
    let v = share(side) - share(1 - side);
    match b.result.as_ref().and_then(|r| r.winner) {
        Some(w) if w == side => (v + 0.4).min(1.0),
        Some(_) => (v - 0.4).max(-1.0),
        None => v,
    }
}

/// Plays `game` on with other orders for `for_s` seconds and returns its value
/// for `side` after `horizon_s`.
pub fn play_on(game: &Game, side: u8, other: Other, seed: u64, for_s: f32, horizon_s: f32) -> f32 {
    let mut g = game.clone();
    g.b.reseed(seed);
    let start = g.b.tick;
    let t = |s: f32| start + (s * TICK_HZ as f32) as u64;
    while g.b.phase == Phase::Battle && g.b.tick < t(horizon_s) {
        let over = g.b.tick >= t(for_s);
        for ai in g.ais.iter_mut() {
            for c in ai.think(&g.b) {
                let taken = ai.side() == side && !over && c.unit().is_some_and(|u| other.takes(&arm(&g.b, &g.b.units[u as usize])));
                if !taken {
                    let _ = g.b.issue(ai.side(), c);
                }
            }
        }
        if !over && g.b.tick.is_multiple_of(40) || g.b.tick == start {
            for c in other.orders(&g.b, side, g.b.tick == start) {
                let _ = g.b.issue(side, c);
            }
        }
        g.b.step();
    }
    value(&g.b, side)
}

/// The moments of a battle worth looking at: from when the armies are close.
pub fn moments(mut g: Game, every_s: f32, at_most: usize) -> Vec<Game> {
    let mut found = Vec::new();
    while g.b.phase == Phase::Battle && found.len() < at_most {
        g.run(every_s);
        let close = |u: &Unit| !u.is_general && u.is_active() && !g.b.defs.defs[u.def].class.is_cavalry();
        let foot = |s: u8| g.b.units.iter().filter(move |u| u.side == s).filter(|u| close(u));
        let gap = foot(0).flat_map(|u| foot(1).map(|e| e.centroid.distance(u.centroid))).fold(f32::MAX, f32::min);
        if g.b.phase == Phase::Battle && gap < 320.0 {
            found.push(g.clone());
        }
    }
    found
}

pub struct Options<'a> {
    pub battles: u64,
    pub csv: Option<&'a str>,
    /// Orders are different for this long, and judged after that.
    pub for_s: f32,
    pub horizon_s: f32,
}

pub fn run(
    maps: &[(String, MapDef)],
    defs: &DefLibrary,
    (south, north): (&Spec, &Spec),
    side: u8,
    o: Options,
    make_setup: impl Fn(MapDef, &DefLibrary, u32, u64) -> BattleSetup + Sync,
) {
    const TRIES: u64 = 4;
    let games: Vec<(u64, Game)> = (0..o.battles)
        .into_par_iter()
        .flat_map_iter(|k| {
            let mut setup = make_setup(maps[k as usize % maps.len()].1.clone(), defs, 9000, 8000 + k);
            setup.armies[1].units = defenders(&setup.armies[0].units);
            moments(Game::new(setup, defs.clone(), south, north), 60.0, 5).into_iter().map(move |g| (k, g))
        })
        .collect();
    let all: Vec<Other> = [Other::Nothing].into_iter().chain(OTHERS).collect();
    let jobs: Vec<(usize, usize, u64)> =
        (0..games.len()).flat_map(|g| (0..all.len()).flat_map(move |k| (0..TRIES).map(move |t| (g, k, t)))).collect();
    let play = |&(g, k, t): &(usize, usize, u64)| play_on(&games[g].1, side, all[k], 1000 * g as u64 + t, o.for_s, o.horizon_s);
    let values: Vec<f32> = jobs.par_iter().map(play).collect();
    let mean = |g: usize, k: usize| {
        let i = (g * all.len() + k) * TRIES as usize;
        values[i..i + TRIES as usize].iter().sum::<f32>() / TRIES as f32
    };
    // The best of many noisy values flatters itself: judge it again on new luck.
    let best: Vec<usize> =
        (0..games.len()).map(|g| (0..all.len()).max_by(|&a, &b| mean(g, a).total_cmp(&mean(g, b))).unwrap_or(0)).collect();
    let again: Vec<(usize, usize, u64)> =
        (0..games.len()).flat_map(|g| [0, best[g]].into_iter().flat_map(move |k| (0..TRIES).map(move |t| (g, k, 500 + t)))).collect();
    let fresh: Vec<f32> = again.par_iter().map(play).collect();
    let regret: Vec<f32> = fresh
        .chunks(2 * TRIES as usize)
        .map(|c| (c[TRIES as usize..].iter().sum::<f32>() - c[..TRIES as usize].iter().sum::<f32>()) / TRIES as f32)
        .collect();
    // Moments of the same battle have much in common.
    let by_battle = |v: &[f32]| games.iter().map(|g| g.0).zip(v.iter().copied()).collect::<Vec<_>>();
    let (r, ci) = grouped_ci(&by_battle(&regret));
    println!(
        "{} as the {}: {} moments in {} battles; regret {:+.3} ± {:.3} (value of the best option minus what the general did, on fresh luck)",
        [south, north][side as usize].label(),
        ["attacker", "defender"][side as usize],
        games.len(),
        o.battles,
        r,
        ci
    );
    let mut rows: Vec<(f32, f32, f32, Other)> = (1..all.len())
        .map(|k| {
            let gain: Vec<f32> = (0..games.len()).map(|g| mean(g, k) - mean(g, 0)).collect();
            let (m, ci) = grouped_ci(&by_battle(&gain));
            let share = best.iter().filter(|b| **b == k).count() as f32 / games.len().max(1) as f32;
            (m, ci, share, all[k])
        })
        .collect();
    rows.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (m, ci, share, other) in rows {
        println!("  {:<16} {m:>+7.3} ± {ci:.3} on average, best in {:>3.0}% of moments", format!("{other:?}"), share * 100.0);
    }
    if let Some(path) = o.csv {
        let mut table = String::from("battle,time_s,side,option,value,value_of_going_on\n");
        for (g, (battle, game)) in games.iter().enumerate() {
            for (k, other) in all.iter().enumerate() {
                let _ = writeln!(table, "{battle},{:.0},{side},{other:?},{:.3},{:.3}", game.b.time_s(), mean(g, k), mean(g, 0));
            }
        }
        std::fs::write(path, table).unwrap_or_else(|e| eprintln!("{path}: {e}"));
    }
}
