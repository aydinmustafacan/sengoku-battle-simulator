//! Small fights on an open field between units that are placed by hand and
//! follow a fixed script, so whatever differs between two fights comes from what
//! was changed. In the exam an AI commands one of the sides. Used by `lab`,
//! `exam` and `fights`.
use crate::duel::{Commander, Spec};
use rayon::prelude::*;
use sim_core::*;

/// What a unit does. Units are numbered as they are listed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Task {
    /// Stand (and shoot, if it can).
    Hold,
    /// Go for a unit after so many seconds, then for whoever is near.
    Attack { target: usize, after_s: f32, run: bool },
    /// Go for a unit at a run from the start.
    Charge { target: usize, after_s: f32 },
    /// Shoot, but run from anybody who comes within so many metres.
    GiveGround { at: f32 },
    /// Attack, and leave the fight for good after so many seconds.
    HitAndRun { target: usize, leave_s: f32 },
}

#[derive(Clone, Debug)]
pub struct Man {
    pub def: &'static str,
    pub side: u8,
    pub pos: Vec2,
    pub facing: Vec2,
    pub fatigue: f32,
    /// Share of the unit that is still alive.
    pub left: f32,
    /// Soldiers in the front rank, as a multiple of the usual.
    pub wide: f32,
    pub task: Task,
}

impl Man {
    /// A fresh unit; side 0 faces up the field (+y), side 1 down.
    pub fn new(def: &'static str, side: u8, x: f32, y: f32, task: Task) -> Man {
        let facing = if side == 0 { Vec2::Y } else { -Vec2::Y };
        Man { def, side, pos: Vec2::new(x, y), facing, fatigue: 0.0, left: 1.0, wide: 1.0, task }
    }
}

/// What happened. Units are numbered as they were listed.
#[derive(Clone, Debug, Default)]
pub struct Report {
    pub winner: Option<u8>,
    pub seconds: f32,
    /// Share of the side's men lost.
    pub losses: [f32; 2],
    /// The first unit to break, and when.
    pub first_rout: Option<(usize, f32)>,
    pub units: Vec<UnitReport>,
}

#[derive(Clone, Debug, Default)]
pub struct UnitReport {
    pub left: f32,
    pub routed_at: Option<f32>,
    /// Seconds in melee, and how many of them attacked in the flank or rear.
    pub melee_s: f32,
    pub flank_s: f32,
    pub rear_s: f32,
    /// While in melee: lowest morale, and how far men stood from their places.
    pub min_morale: f32,
    pub disorder: f32,
    /// Men killed by this unit per second in melee.
    pub kills: u32,
}

/// An open field without hills, or sloping up along +y by `slope`.
pub fn field(slope: f32) -> MapDef {
    let mut m = MapDef::test_field();
    m.hills.clear();
    m.forests.clear();
    m.noise_amp = 0.0;
    if slope != 0.0 {
        // The middle of a very wide hill's flank is close to a plane.
        m.hills.push(mapgen::Hill { x: 400.0, y: if slope > 0.0 { 700.0 } else { 100.0 }, radius: 600.0, height: slope.abs() * 520.0 });
    }
    m
}

pub fn battle(map: MapDef, men: &[Man], defs: &DefLibrary, seed: u64) -> (Battle, Vec<UnitId>) {
    let army = |side: u8| ArmySetup {
        name: format!("side {side}"),
        color: [1.0; 3],
        units: men.iter().filter(|m| m.side == side).map(|m| m.def.to_string()).collect(),
        no_general: true,
    };
    let setup = BattleSetup {
        map,
        armies: [army(0), army(1)],
        seed,
        weather: Weather::Clear,
        time_of_day: TimeOfDay::Day,
        time_limit_s: 0.0,
        attacker: None,
    };
    let mut b = Battle::new(setup, defs.clone());
    b.issue(0, Command::StartBattle).expect("a battle in deployment can start");
    // Units are created side by side, each side in the listed order.
    let mut next = [0, men.iter().filter(|m| m.side == 0).count()];
    let mut ids = Vec::new();
    for m in men {
        let id = next[m.side as usize];
        next[m.side as usize] += 1;
        ids.push(id as UnitId);
        let fallen = (b.units[id].initial as f32 * (1.0 - m.left)) as usize;
        for &s in b.units[id].soldiers.clone().iter().rev().take(fallen) {
            b.soldiers[s as usize].state = SoldierState::Dead;
        }
        let u = &mut b.units[id];
        u.alive = u.initial - fallen as u32;
        u.fatigue = m.fatigue;
        u.files = ((u.files as f32 * m.wide).round() as u32).clamp(4, u.alive.max(4));
        b.teleport_unit(id as UnitId, m.pos, m.facing);
    }
    (b, ids)
}

/// Fights it out: until one side has nobody left who fights, or the time is up.
pub fn fight(map: MapDef, men: &[Man], defs: &DefLibrary, seed: u64, limit_s: f32) -> Report {
    fight_with(map, men, defs, seed, limit_s, None, None)
}

/// The same, but one side may be led by an AI instead of its script, and one
/// may be the attacker who has to win before the time is up.
pub fn fight_with(
    map: MapDef,
    men: &[Man],
    defs: &DefLibrary,
    seed: u64,
    limit_s: f32,
    ai: Option<(u8, &Spec)>,
    attacker: Option<u8>,
) -> Report {
    let (mut b, ids) = battle(map, men, defs, seed);
    if attacker.is_some() {
        b.setup.attacker = attacker;
        b.setup.time_limit_s = limit_s;
    }
    let mut commander = ai.map(|(side, spec)| Commander::new(spec, side, seed));
    let mut r = Report { units: vec![UnitReport { min_morale: f32::MAX, ..Default::default() }; men.len()], ..Default::default() };
    let second = TICK_HZ as u64;
    let mut left_fight = vec![false; men.len()];
    let mut entered: Vec<Option<f32>> = vec![None; men.len()];
    while b.phase == Phase::Battle && b.time_s() < limit_s {
        if b.tick.is_multiple_of(second / 2) {
            for (k, m) in men.iter().enumerate() {
                let u = &b.units[ids[k] as usize];
                if !u.is_active() || left_fight[k] || ai.is_some_and(|(side, _)| side == m.side) {
                    continue;
                }
                if u.in_melee && entered[k].is_none() {
                    entered[k] = Some(b.time_s());
                }
                let (target, after, run) = match m.task {
                    Task::Hold => continue,
                    Task::GiveGround { at } => {
                        let foes = b.units.iter().filter(|e| e.side != m.side && e.is_active());
                        let near = foes.map(|e| e.centroid.distance(u.centroid) - e.radius).fold(f32::MAX, f32::min);
                        if near < at && !matches!(u.order, Order::Move { .. }) {
                            let dest = u.centroid - m.facing * 60.0;
                            let _ = b.issue(m.side, Command::Move { unit: u.id, dest, facing: Some(m.facing), files: None, run: true });
                        }
                        continue;
                    }
                    Task::Attack { target, after_s, run } => (target, after_s, run),
                    Task::Charge { target, after_s } => (target, after_s, true),
                    Task::HitAndRun { target, leave_s } => {
                        if entered[k].is_some_and(|t| b.time_s() >= t + leave_s) {
                            left_fight[k] = true;
                            let dest = u.centroid - m.facing * 90.0;
                            let _ = b.issue(m.side, Command::Move { unit: u.id, dest, facing: Some(m.facing), files: None, run: true });
                            continue;
                        }
                        (target, 0.0, true)
                    }
                };
                if b.time_s() < after {
                    continue;
                }
                // The target first, then whoever is nearest.
                let first = &b.units[ids[target] as usize];
                let next = if first.is_active() {
                    Some(first)
                } else {
                    let foes = b.units.iter().filter(|e| e.side != m.side && e.is_active());
                    foes.min_by(|a, c| a.centroid.distance(u.centroid).total_cmp(&c.centroid.distance(u.centroid)))
                };
                let Some(e) = next else { continue };
                let near = matches!(m.task, Task::Charge { .. }) || e.centroid.distance(u.centroid) < 60.0;
                let order = Order::Attack { target: e.id, run: run && near };
                if u.order != order {
                    let _ = b.issue(m.side, Command::Attack { unit: u.id, target: e.id, run: run && near });
                }
            }
        }
        if let Some(c) = &mut commander {
            for order in c.think(&b) {
                let _ = b.issue(c.side(), order);
            }
        }
        b.step();
        for (k, &id) in ids.iter().enumerate() {
            if b.units[id as usize].is_routing() && r.units[k].routed_at.is_none() {
                r.units[k].routed_at = Some(b.time_s());
            }
        }
        // The battle itself may end on this very tick.
        let stands = [0, 1].map(|side| b.units.iter().any(|u| u.side == side && u.is_active()));
        if stands != [true, true] {
            r.winner = stands.iter().position(|s| *s).map(|s| s as u8);
            break;
        }
        if b.tick.is_multiple_of(second) {
            for (k, &id) in ids.iter().enumerate() {
                let (u, r) = (&b.units[id as usize], &mut r.units[k]);
                if u.in_melee && u.is_active() {
                    r.melee_s += 1.0;
                    r.flank_s += (u.flanked == 1) as u32 as f32;
                    r.rear_s += (u.flanked == 2) as u32 as f32;
                    r.min_morale = r.min_morale.min(u.morale);
                    r.disorder += u.cohesion_err;
                }
            }
        }
    }
    if r.winner.is_none() {
        r.winner = b.result.as_ref().and_then(|e| e.winner);
    }
    r.seconds = b.time_s();
    let mut men_lost = [[0.0f32; 2]; 2];
    for (k, &id) in ids.iter().enumerate() {
        let u = &b.units[id as usize];
        let began = (u.initial as f32 * men[k].left).max(1.0);
        r.units[k].left = u.alive as f32 / began;
        r.units[k].kills = u.kills;
        r.units[k].disorder /= r.units[k].melee_s.max(1.0);
        men_lost[u.side as usize][0] += began - u.alive as f32;
        men_lost[u.side as usize][1] += began;
        // Units are compared by when they broke; the winner by who still stands.
        if let Some(t) = r.units[k].routed_at {
            if r.first_rout.is_none_or(|(_, first)| t < first) {
                r.first_rout = Some((k, t));
            }
        }
    }
    r.losses = men_lost.map(|[lost, all]| lost / all.max(1.0));
    r
}

/// Many fights at once.
pub fn fights<T: Sync>(jobs: &[T], play: impl Fn(&T) -> Report + Sync) -> Vec<Report> {
    jobs.par_iter().map(&play).collect()
}
