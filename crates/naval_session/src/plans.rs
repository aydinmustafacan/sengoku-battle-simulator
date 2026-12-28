//! Where ships are headed, as lines on the water that both views draw: always
//! for selected ships, and for the player's whole fleet while Space is held.
use crate::{NavalSession, Selection};
use bevy::prelude::*;
use game_core::plans::SHOW_PLANS;
use naval_core::math::safe_norm;
use naval_core::{NavalCommand, Order, ShipId};

const MOVE: Color = Color::srgba(0.45, 1.0, 0.55, 0.85);
const SHOOT: Color = Color::srgba(1.0, 0.62, 0.2, 0.85);
const BOARD: Color = Color::srgba(1.0, 0.22, 0.18, 0.9);

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mark {
    Line(Vec2, Vec2),
    /// A ship's outline: whose, where, and her heading.
    Berth(ShipId, Vec2, Vec2),
    Circle(Vec2, f32),
}

/// The marks to draw this frame.
pub fn marks(session: &NavalSession, selection: &Selection, keys: &ButtonInput<KeyCode>) -> Vec<(Mark, Color)> {
    let all = keys.pressed(SHOW_PLANS);
    let shown = session.battle.ships.iter().filter(|s| selection.ships.contains(&s.id) || all && s.side == session.player);
    shown.filter(|s| s.active()).flat_map(|s| way_of(session, s.id)).collect()
}

/// A ship's way through all she has been told to do.
fn way_of(session: &NavalSession, ship: ShipId) -> Vec<(Mark, Color)> {
    let s = &session.battle.ships[ship as usize];
    let queue = false;
    let now = match s.order {
        Order::Idle => None,
        Order::Move { dest, facing } => Some(NavalCommand::Move { ship, dest, facing, queue }),
        Order::Attack { target, board } => Some(NavalCommand::Attack { ship, target, board, queue }),
    };
    let mut at = s.pos;
    let mut out = vec![];
    for (k, step) in now.into_iter().chain(s.queue.iter().cloned()).enumerate() {
        match step {
            NavalCommand::Move { dest, facing, .. } => {
                // The way round islands is known only for the order in progress.
                for &p in if k == 0 { s.way_round() } else { &[] } {
                    out.push((Mark::Line(at, p), MOVE));
                    at = p;
                }
                if at != dest {
                    out.push((Mark::Line(at, dest), MOVE));
                }
                out.push((Mark::Berth(ship, dest, facing.unwrap_or(safe_norm(dest - at, s.facing))), MOVE));
                at = dest;
            }
            NavalCommand::Attack { target, board, .. } => {
                let Some(foe) = session.seen_at(target) else { continue };
                let color = if board { BOARD } else { SHOOT };
                out.push((Mark::Line(at, foe), color));
                out.push((Mark::Circle(foe, session.battle.deck_of(target).length * 0.6), color));
                at = foe;
            }
            _ => {}
        }
    }
    out
}
