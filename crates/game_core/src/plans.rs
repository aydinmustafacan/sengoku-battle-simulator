//! Where units are headed, as lines on the ground that both views draw: always
//! for selected units, and for the player's whole army while Space is held.
use crate::session::{BattleSession, Selection};
use bevy::prelude::*;
use sim_core::math::safe_norm;
use sim_core::{formation_depth, Command, Order, UnitId};

/// The key that shows everybody's way while it is held.
pub const SHOW_PLANS: KeyCode = KeyCode::Space;

const MOVE: Color = Color::srgba(0.4, 1.0, 0.4, 0.8);
const ATTACK: Color = Color::srgba(1.0, 0.25, 0.2, 0.8);

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mark {
    Line(Vec2, Vec2),
    /// The ground a unit will stand on: centre, size and facing.
    Place(Vec2, Vec2, Vec2),
    Circle(Vec2, f32),
}

/// The marks to draw this frame.
pub fn marks(session: &BattleSession, selection: &Selection, keys: &ButtonInput<KeyCode>) -> Vec<(Mark, Color)> {
    let units = &session.battle.units;
    let all = keys.pressed(SHOW_PLANS);
    let shown = units.iter().filter(|u| selection.units.contains(&u.id) || all && u.side == session.player);
    shown.filter(|u| u.is_active()).flat_map(|u| way_of(session, u.id)).collect()
}

/// A unit's way through all it has been told to do.
fn way_of(session: &BattleSession, unit: UnitId) -> Vec<(Mark, Color)> {
    let b = &session.battle;
    let u = &b.units[unit as usize];
    let def = &b.defs.defs[u.def];
    let (mut at, mut files) = (u.centroid, u.files);
    let mut out = Vec::new();
    for step in b.plan_of(unit) {
        match step {
            Command::Move { dest, facing, files: wanted, .. } => {
                files = wanted.unwrap_or(files);
                let facing = facing.unwrap_or(safe_norm(dest - at, u.facing));
                // The way round obstacles is known only for the order in progress.
                if matches!(u.order, Order::Move { dest: now, .. } if now == dest) {
                    for &p in &u.path {
                        out.push((Mark::Line(at, p), MOVE));
                        at = p;
                    }
                }
                if at != dest {
                    out.push((Mark::Line(at, dest), MOVE));
                }
                let depth = formation_depth(files, u.alive, def);
                let size = Vec2::new(files as f32 * def.spacing_x, depth.max(1.0));
                out.push((Mark::Place(dest - facing * depth * 0.5, size, facing), MOVE));
                out.push((Mark::Line(dest, dest + facing * 6.0), MOVE));
                at = dest;
            }
            Command::Attack { target, .. } => {
                // Where it is, or was when the player last saw it.
                let Some(foe) = session.seen_at(target) else { continue };
                out.push((Mark::Line(at, foe), ATTACK));
                out.push((Mark::Circle(foe, b.units[target as usize].radius + 2.0), ATTACK));
                at = foe;
            }
            Command::Assault { piece, .. } => {
                let Some(p) = b.terrain.castle.as_ref().and_then(|c| c.pieces.get(piece as usize)) else { continue };
                out.push((Mark::Line(at, p.centre()), ATTACK));
                out.push((Mark::Circle(p.centre(), 5.0), ATTACK));
                at = p.centre();
            }
            _ => {}
        }
    }
    out
}
