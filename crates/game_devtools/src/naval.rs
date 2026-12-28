//! What scripts can say about battles at sea: ships, and checks of them.
//! Clicks, keys and the general checks are the same as on land.
use crate::script::{BattlePhase, Cond, Outcome};
use bevy::prelude::Vec2;
use game_core::session::SimClock;
use naval_core::{Fate, NavalBattle, Order, Phase, Ship, ShipId, Spirit};
use naval_session::{NavalSession, Selection};
use serde::Deserialize;

/// A ship, found by name or by its place in its fleet's list.
#[derive(Deserialize, Clone, Debug)]
pub enum ShipRef {
    /// The player's ship with this name, as on her card.
    OwnShip(String),
    /// n-th ship of the player's fleet; 0 is the flagship.
    Own(u32),
    /// n-th ship of the enemy fleet.
    Enemy(u32),
    /// The visible enemy ship nearest the player's fleet.
    SeenEnemy,
}

/// Something to check of a ship.
#[derive(Deserialize, Clone, Debug)]
pub enum ShipCond {
    /// The reference resolves (e.g. an enemy is in sight).
    Exists,
    Selected,
    Hovered,
    Idle,
    Moving,
    /// After that ship; true: to board her.
    Attacking(ShipRef, bool),
    /// Within that many metres of a place.
    Near(f32, f32, f32),
    /// Told to go within so many metres of a place.
    BoundFor(f32, f32, f32),
    /// Heads within `deg` degrees of the direction (x, y).
    Heading(f32, f32, f32),
    RowingHard(bool),
    Sail(bool),
    FireAtWill(bool),
    FireArrows(bool),
    /// This many orders wait for her to finish her present one.
    Queued(usize),
    /// Tied to another ship.
    Grappled(bool),
    /// Still in her own side's hands.
    InTheFight(bool),
    Fleeing(bool),
    /// Fit fighting men, inclusive.
    CrewBetween(u32, u32),
}

pub fn ship<'a>(session: &'a NavalSession, r: &ShipRef) -> Result<&'a Ship, String> {
    let b = &session.battle;
    let fleet = |side: u8| b.ships.iter().filter(move |s| s.side == side);
    let me = session.player;
    let found = match r {
        ShipRef::OwnShip(name) => {
            let names = || fleet(me).map(|s| s.name.as_str()).collect::<Vec<_>>().join(", ");
            return fleet(me).find(|s| s.name == *name).ok_or_else(|| format!("no ship '{name}' (there are: {})", names()));
        }
        ShipRef::Own(n) => fleet(me).nth(*n as usize),
        ShipRef::Enemy(n) => fleet(1 - me).nth(*n as usize),
        ShipRef::SeenEnemy => {
            let own: Vec<Vec2> = fleet(me).filter(|s| s.in_the_fight()).map(|s| s.pos).collect();
            let middle = own.iter().sum::<Vec2>() / own.len().max(1) as f32;
            let seen = fleet(1 - me).filter(|s| s.in_the_fight() && session.ship_visible(s.id));
            seen.min_by(|a, b| a.pos.distance_squared(middle).total_cmp(&b.pos.distance_squared(middle)))
        }
    };
    found.ok_or_else(|| format!("no ship {r:?}"))
}

fn ok(holds: bool, otherwise: String) -> Result<(), String> {
    if holds {
        Ok(())
    } else {
        Err(otherwise)
    }
}

pub fn check_ship(session: &NavalSession, selection: &Selection, r: &ShipRef, c: &ShipCond) -> Result<(), String> {
    let s = ship(session, r)?;
    let name = &s.name;
    let order = || format!("{name}'s order is {:?}", s.order);
    match c {
        ShipCond::Exists => Ok(()),
        ShipCond::Selected => ok(selection.ships.contains(&s.id), format!("{name} is not among {:?}", selection.ships)),
        ShipCond::Hovered => ok(selection.hovered == Some(s.id), format!("hovered is {:?}", selection.hovered)),
        ShipCond::Idle => ok(s.order == Order::Idle, order()),
        ShipCond::Moving => ok(matches!(s.order, Order::Move { .. }), order()),
        ShipCond::Attacking(target, board) => {
            let want = Order::Attack { target: ship(session, target)?.id, board: *board };
            ok(s.order == want, format!("{}, wanted {want:?}", order()))
        }
        ShipCond::Near(x, y, r) => {
            let d = s.pos.distance(Vec2::new(*x, *y));
            ok(d <= *r, format!("{name} is {d:.0} m away at ({:.0}, {:.0})", s.pos.x, s.pos.y))
        }
        ShipCond::BoundFor(x, y, r) => {
            let there = matches!(s.order, Order::Move { dest, .. } if dest.distance(Vec2::new(*x, *y)) <= *r);
            ok(there, order())
        }
        ShipCond::Heading(x, y, deg) => {
            let off = s.facing.angle_to(Vec2::new(*x, *y)).abs().to_degrees();
            ok(off <= *deg, format!("{name} heads ({:.2}, {:.2}), {off:.0}° off", s.facing.x, s.facing.y))
        }
        ShipCond::RowingHard(v) => ok(s.row_hard == *v, format!("{name} rows hard = {}", s.row_hard)),
        ShipCond::Sail(v) => ok(s.sail == *v, format!("{name} sail = {}", s.sail)),
        ShipCond::FireAtWill(v) => ok(s.fire_at_will == *v, format!("{name} fire at will = {}", s.fire_at_will)),
        ShipCond::FireArrows(v) => ok(s.fire_arrows == *v, format!("{name} fire arrows = {}", s.fire_arrows)),
        ShipCond::Queued(n) => ok(s.queue.len() == *n, format!("{name} has {} orders queued", s.queue.len())),
        ShipCond::Grappled(v) => {
            let tied = session.battle.grappled(s.id);
            ok(tied == *v, format!("{name} grappled = {tied}"))
        }
        ShipCond::InTheFight(v) => ok((s.fate == Fate::Afloat) == *v, format!("{name} is {:?}", s.fate)),
        ShipCond::Fleeing(v) => ok((s.spirit == Spirit::Fleeing) == *v, format!("{name} is {:?}", s.spirit)),
        ShipCond::CrewBetween(lo, hi) => ok((*lo..=*hi).contains(&s.crew), format!("{name} has {} of {} men", s.crew, s.crew_max)),
    }
}

/// The checks that mean the same on land and at sea.
pub fn check(session: &NavalSession, selection: &Selection, c: &Cond) -> Result<(), String> {
    let b = &session.battle;
    match c {
        Cond::Ship(r, c) => check_ship(session, selection, r, c),
        Cond::SelectionCount(n) => ok(selection.ships.len() == *n, format!("selection has {} ships", selection.ships.len())),
        Cond::GroupSize(g, n) => {
            let len = selection.groups.get(*g).map_or(0, |v| v.len());
            ok(len == *n, format!("group {g} has {len} ships"))
        }
        Cond::Phase(p) => {
            let want = match p {
                BattlePhase::Deployment => Phase::Deployment,
                BattlePhase::Battle => Phase::Battle,
                BattlePhase::Ended => Phase::Ended,
            };
            ok(b.phase == want, format!("phase is {:?}", b.phase))
        }
        Cond::Winner(want) => {
            let r = b.result.as_ref().ok_or("the battle is not over")?;
            let won = match r.winner {
                None => Outcome::Draw,
                Some(side) if side == session.player => Outcome::Player,
                Some(_) => Outcome::Enemy,
            };
            ok(won == *want, format!("winner is {won:?}: {}", r.reason))
        }
        Cond::NoCommandErrors => ok(session.cmd_errors.is_empty(), format!("rejected: {}", session.cmd_errors.join("; "))),
        Cond::BattleTick(t) => ok(b.tick == *t, format!("tick is {}", b.tick)),
        Cond::BattleHash(h) => {
            let now = format!("{:016x}", b.state_hash());
            ok(now == h.to_lowercase(), format!("hash is {now} (tick {})", b.tick))
        }
        _ => Err("this can only be checked of a battle on land".into()),
    }
}

/// The middle of a ship as she is drawn.
pub fn place(session: &NavalSession, clock: &SimClock, r: &ShipRef) -> Result<Vec2, String> {
    let id: ShipId = ship(session, r)?.id;
    Ok(session.ship_pose(id, clock).0)
}

/// One line for every ship.
pub fn dump(b: &NavalBattle, player: u8) -> Vec<String> {
    let mut out = Vec::new();
    for side in [player, 1 - player] {
        for (n, s) in b.ships.iter().filter(|s| s.side == side).enumerate() {
            let whose = if side == player { "Own" } else { "Enemy" };
            out.push(format!(
                "{whose}({n}) id {:>2} {:<11} {:<14} crew {:>2}/{:<2} hull {:>3.0}% fire {:.2} at ({:.0}, {:.0}) heading ({:.2}, {:.2}) {:?} {:?} order {:?}",
                s.id,
                b.def_of(s.id).id,
                s.name,
                s.crew,
                s.crew_max,
                s.hull / s.hull_max * 100.0,
                s.fire,
                s.pos.x,
                s.pos.y,
                s.facing.x,
                s.facing.y,
                s.spirit,
                s.fate,
                s.order
            ));
        }
    }
    out
}
