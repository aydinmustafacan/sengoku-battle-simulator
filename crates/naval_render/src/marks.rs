//! What the player drew on the water: selections, orders, and where ships may
//! be drawn up.
use crate::scene::Scene;
use crate::ships::Decks;
use crate::{heading, world};
use bevy::prelude::*;
use game_core::session::SimClock;
use naval_core::math::right_of;
use naval_core::{NavalBattle, Phase, ShipId};
use naval_session::plans::{marks, Mark};
use naval_session::{DragState, NavalSession, Selection};

pub const CHOSEN: Color = Color::srgb(1.0, 0.9, 0.3);
pub const OWN: Color = Color::srgba(1.0, 1.0, 1.0, 0.6);
pub const FOE: Color = Color::srgba(1.0, 0.3, 0.2, 0.85);
pub const ZONE: Color = Color::srgba(1.0, 1.0, 0.4, 0.8);

/// The outline of a ship seen from above, closed. `room` metres around her.
pub fn outline(b: &NavalBattle, ship: ShipId, at: Vec2, facing: Vec2, room: f32) -> Vec<Vec2> {
    let deck = b.deck_of(ship);
    let (l, w, right) = (deck.length * 0.5 + room, deck.beam * 0.5 + room, right_of(facing));
    // Blunt at the stern, pointed at the bow.
    let half = [(-1.0, 0.0), (-1.0, 0.62), (-0.72, 0.95), (-0.2, 1.0), (0.35, 0.94), (0.72, 0.62), (1.0, 0.0)];
    let there = half.iter().map(|&(y, x)| (y, x));
    let back = half.iter().rev().skip(1).map(|&(y, x)| (y, -x));
    there.chain(back).map(|(y, x)| at + facing * y * l + right * x * w).collect()
}

/// Metres above the still water at which marks are drawn, clear of the swell.
fn above(scene: &Scene) -> f32 {
    0.5 + scene.waves.as_ref().map_or(0.0, |w| w.0.iter().map(|p| p.z).sum::<f32>() * 0.6)
}

pub fn draw(
    mut g: Gizmos,
    session: Res<NavalSession>,
    (selection, drag): (Res<Selection>, Res<DragState>),
    (clock, keys): (Res<SimClock>, Res<ButtonInput<KeyCode>>),
    (scene, decks): (Res<Scene>, Res<Decks>),
) {
    let b = &session.battle;
    let y = above(&scene);
    let ground = |p: Vec2| scene.relief.as_ref().map_or(0.0, |r| r.height(p)).max(0.0) + y;
    let hull = |g: &mut Gizmos, ship: ShipId, at: Vec2, facing: Vec2, room: f32, color: Color| {
        g.linestrip(outline(b, ship, at, facing, room).into_iter().map(|p| world(p, y)), color);
    };
    if b.phase == Phase::Deployment {
        let (lo, hi) = b.map().deploy_zone(session.player);
        // In short pieces, to follow the land.
        let corners = [lo, Vec2::new(hi.x, lo.y), hi, Vec2::new(lo.x, hi.y), lo];
        for c in corners.windows(2) {
            let n = (c[0].distance(c[1]) / 12.0).ceil().max(1.0) as u32;
            g.linestrip((0..=n).map(|k| c[0].lerp(c[1], k as f32 / n as f32)).map(|p| world(p, ground(p))), ZONE);
        }
    }
    let shown = |id: ShipId| decks.shown.get(id as usize).copied().unwrap_or(false);
    if let Some(h) = selection.hovered.filter(|h| shown(*h) && !selection.ships.contains(h)) {
        let (at, facing) = session.ship_pose(h, &clock);
        hull(&mut g, h, at, facing, 1.6, if b.ships[h as usize].side == session.player { OWN } else { FOE });
    }
    for &id in &selection.ships {
        let (at, facing) = session.ship_pose(id, &clock);
        // Two lines, to stand out against foam.
        hull(&mut g, id, at, facing, 1.5, CHOSEN);
        hull(&mut g, id, at, facing, 1.75, CHOSEN);
        if let Some(foe) = b.ships[id as usize].shoot_at.filter(|f| shown(*f)) {
            g.line(world(at, y + 0.5), world(session.ship_pose(foe, &clock).0, y + 0.5), Color::srgba(1.0, 0.8, 0.2, 0.25));
        }
    }
    for (mark, color) in marks(&session, &selection, &keys) {
        match mark {
            Mark::Line(a, c) => {
                let n = (a.distance(c) / 12.0).ceil().max(1.0) as u32;
                g.linestrip((0..=n).map(|k| a.lerp(c, k as f32 / n as f32)).map(|p| world(p, ground(p))), color);
            }
            Mark::Berth(ship, at, facing) => hull(&mut g, ship, at, facing, 0.0, color),
            Mark::Circle(c, r) => {
                let flat = Isometry3d::new(world(c, y), Quat::from_rotation_x(std::f32::consts::FRAC_PI_2));
                g.circle(flat, r, color);
            }
        }
    }
    for p in &drag.preview {
        hull(&mut g, p.ship, p.dest, p.facing, 0.0, Color::srgba(1.0, 1.0, 1.0, 0.9));
        let bow = world(p.dest, y) + heading(p.facing) * Vec3::NEG_Z * b.deck_of(p.ship).length * 0.5;
        g.line(bow, bow + heading(p.facing) * Vec3::NEG_Z * 8.0, Color::WHITE);
    }
}
