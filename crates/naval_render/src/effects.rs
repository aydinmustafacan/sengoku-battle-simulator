//! Smoke, fire, splinters and spray.
use crate::foam::Foam;
use crate::ships::Decks;
use crate::world;
use bevy::prelude::*;
use game_core::session::SimClock;
use game_render::effects::{Effects, Fire, Flame, Puff};
use game_render::smoke::PuffKind;
use game_render::stage::{hash01, View3d};
use naval_core::math::{right_of, safe_norm};
use naval_core::{Fate, NavalBattle, NavalEvent, ShipId, ShotKind, DT, SINKING_S};
use naval_session::NavalSession;

/// Most puffs in the air at once.
const MANY: usize = 1100;

/// One of the flames on a ship, or the light of them all.
#[derive(Component)]
pub struct ShipFire {
    ship: ShipId,
    /// Starboard, ahead and up.
    seat: Vec3,
    size: Vec2,
    /// How far the fire must have grown to get here, 0 to 1.
    late: f32,
}

const FLAMES: u32 = 18;

pub fn spawn_fires(commands: &mut Commands, b: &NavalBattle, fx: &Effects) {
    for s in &b.ships {
        let deck = b.deck_of(s.id);
        let light = ShipFire { ship: s.id, seat: Vec3::new(0.0, 0.0, deck.deck + 2.5), size: Vec2::ZERO, late: 0.0 };
        commands.spawn((Transform::default(), Fire(0.0), light, View3d));
        for k in 0..FLAMES {
            let r = |salt| hash01(s.id * 64 + k, salt);
            let place = Vec2::new((r(240) * 2.0 - 1.0) * deck.half, deck.stern + (deck.bow - deck.stern) * r(241));
            // Cabins and keeps burn from their roofs.
            let up = if deck.block_at(place) { deck.deck + 2.0 + 2.5 * r(242) } else { deck.deck + 0.1 };
            let big = (deck.length / 26.0).clamp(0.6, 1.25);
            let size = Vec2::new(0.8 + 0.7 * r(243), 1.3 + 1.6 * r(244)) * big;
            let fire = ShipFire { ship: s.id, seat: place.extend(up), size, late: k as f32 / FLAMES as f32 * 0.85 };
            let flame = fx.flame((r(245) * 255.0) as u8, PuffKind::Blaze);
            commands.spawn((flame, Transform::from_scale(Vec3::ZERO), Flame, fire));
        }
    }
}

/// Flames, sparks and black smoke of ships that burn.
pub fn burn(
    mut commands: Commands,
    time: Res<Time>,
    clock: Res<SimClock>,
    session: Res<NavalSession>,
    decks: Res<Decks>,
    mut fx: ResMut<Effects>,
    mut wait: Local<f32>,
    puffs: Query<(), With<Puff>>,
    mut parts: Query<(&ShipFire, &mut Transform, Option<&mut Fire>)>,
) {
    let ships = &session.battle.ships;
    for (part, mut tf, light) in &mut parts {
        let s = &ships[part.ship as usize];
        let lit = decks.shown[part.ship as usize] && !matches!(s.fate, Fate::Sunk);
        let fire = if lit { s.fire } else { 0.0 };
        let at = decks.place(part.ship, part.seat.truncate(), part.seat.z);
        if let Some(mut light) = light {
            light.0 = 12.0 * fire;
            tf.translation = at;
            continue;
        }
        // Water puts out what is under it.
        let size = ((fire - part.late) / 0.22).clamp(0.0, 1.0) * if at.y < 0.2 { 0.0 } else { 1.0 };
        tf.scale = Vec3::new(part.size.x, part.size.y, 1.0) * size;
        tf.translation = at + Vec3::Y * part.size.y * size * 0.75;
    }
    if clock.paused {
        return;
    }
    *wait -= time.delta_secs() * clock.speed.min(2.0);
    if *wait > 0.0 {
        return;
    }
    *wait = 0.28;
    let mut count = puffs.iter().len();
    for s in ships.iter().filter(|s| s.fire > 0.03 && s.afloat() && decks.shown[s.id as usize]) {
        let deck = session.battle.deck_of(s.id);
        let r = |k: u32| hash01(fx.count.wrapping_add(s.id * 31), 230 + k);
        let p = Vec2::new((r(0) - 0.5) * deck.half * 1.4, deck.stern + (deck.bow - deck.stern) * r(1));
        let at = decks.place(s.id, p, deck.deck + 1.5);
        let (dark, sparks) = (r(2) < 0.35 + s.fire, r(3) < s.fire * 0.8);
        if dark && count < MANY {
            fx.puff(&mut commands, at, PuffKind::Soot, Vec3::Y * 1.8);
            count += 1;
        }
        if sparks && count < MANY {
            fx.puff(&mut commands, at + Vec3::Y, PuffKind::Ember, Vec3::Y * 2.6);
            count += 1;
        }
    }
}

/// What the battle's events look like.
pub fn show_events(
    mut commands: Commands,
    session: Res<NavalSession>,
    decks: Res<Decks>,
    mut fx: ResMut<Effects>,
    mut foam: ResMut<Foam>,
    puffs: Query<(), With<Puff>>,
) {
    let b = &session.battle;
    let mut count = puffs.iter().len();
    let mut puff = |fx: &mut Effects, at: Vec3, kind: PuffKind, drift: Vec3, must: bool| {
        if count < if must { MANY * 3 / 2 } else { MANY } {
            fx.puff(&mut commands, at, kind, drift);
            count += 1;
        }
    };
    let any = |fx: &Effects, salt: u32| hash01(fx.count, salt) - 0.5;
    for e in &session.frame_events {
        match *e {
            NavalEvent::Fired { ship, kind, pos } if decks.shown[ship as usize] => {
                let s = &b.ships[ship as usize];
                let foe = s.shoot_at.map_or(s.pos + s.facing * 50.0, |t| b.ships[t as usize].pos);
                let ahead = world(safe_norm(foe - pos.truncate(), s.facing), 0.0);
                let muzzle = world(pos.truncate(), pos.z) + ahead * 1.2;
                match kind {
                    ShotKind::Bullet => {
                        fx.flash(muzzle);
                        let drift = ahead * (1.5 + any(&fx, 6)) + Vec3::new(any(&fx, 7), 0.4 * any(&fx, 8), any(&fx, 9)) * 0.7;
                        puff(&mut fx, muzzle, PuffKind::Flash, ahead * 2.0, true);
                        puff(&mut fx, muzzle + ahead * 0.35, PuffKind::Smoke, drift, true);
                        if any(&fx, 15) < -0.1 {
                            puff(&mut fx, muzzle + ahead * 2.2, PuffKind::Bank, ahead * 1.2, false);
                        }
                    }
                    ShotKind::Ball => {
                        fx.flash(muzzle);
                        for k in 0..3 {
                            puff(&mut fx, muzzle + ahead * (0.6 + 0.5 * k as f32), PuffKind::Flash, ahead * 3.0, true);
                        }
                        for k in 0..6 {
                            let off = Vec3::new(any(&fx, 7), 0.5 * any(&fx, 8), any(&fx, 9));
                            puff(
                                &mut fx,
                                muzzle + ahead * (0.8 + 0.6 * k as f32) + off,
                                PuffKind::Smoke,
                                ahead * (3.5 + k as f32) + off,
                                true,
                            );
                        }
                        puff(&mut fx, muzzle + ahead * 3.0, PuffKind::Bank, ahead * 2.0, true);
                        puff(&mut fx, muzzle + ahead * 5.0, PuffKind::Bank, ahead * 2.5, true);
                    }
                    _ => {}
                }
            }
            NavalEvent::Splash { pos, kind } => {
                let at = world(pos, 0.25);
                match kind {
                    ShotKind::Ball | ShotKind::Bomb => {
                        for k in 0..5 {
                            let off = Vec3::new(any(&fx, 3), 0.0, any(&fx, 4));
                            puff(
                                &mut fx,
                                at + off + Vec3::Y * 0.4 * k as f32,
                                PuffKind::Splash,
                                Vec3::Y * (3.0 + k as f32) + off * 2.0,
                                true,
                            );
                        }
                        puff(&mut fx, at, PuffKind::Ring, Vec3::ZERO, true);
                        foam.splash(pos, 1.8);
                    }
                    ShotKind::Bullet => puff(&mut fx, at, PuffKind::Splash, Vec3::Y * 1.8, false),
                    // Arrows slip in; now and then one shows.
                    _ if any(&fx, 5) < -0.2 => puff(&mut fx, at, PuffKind::Splash, Vec3::Y * 0.8, false),
                    _ => fx.count = fx.count.wrapping_add(1),
                }
            }
            NavalEvent::HullHit { ship, pos, kind } if decks.shown[ship as usize] => {
                let at = world(pos.truncate(), pos.z);
                let n = if kind == ShotKind::Ball { 5 } else { 1 };
                for _ in 0..n {
                    let off = Vec3::new(any(&fx, 3), any(&fx, 4) + 0.3, any(&fx, 5));
                    puff(&mut fx, at + off * 0.4, PuffKind::Kick, off * 4.0, n > 1);
                }
                if n > 1 {
                    puff(&mut fx, at, PuffKind::Dust, Vec3::Y * 0.5, true);
                }
            }
            NavalEvent::Explosion { pos } => {
                let at = world(pos.truncate(), pos.z + 0.4);
                fx.flash(at + Vec3::Y);
                for k in 0..4 {
                    let off = Vec3::new(any(&fx, 3), any(&fx, 4) + 0.4, any(&fx, 5));
                    puff(&mut fx, at + off * 0.8, PuffKind::Flash, off * 5.0, true);
                    puff(&mut fx, at + off, PuffKind::Smoke, off * 4.0, true);
                    if k < 2 {
                        puff(&mut fx, at + off * 0.6, PuffKind::Ember, off * 3.0 + Vec3::Y, true);
                    }
                }
                puff(&mut fx, at + Vec3::Y * 0.6, PuffKind::Soot, Vec3::Y * 0.8, true);
            }
            NavalEvent::Rammed { by, ship, force } if decks.shown[ship as usize] || decks.shown[by as usize] => {
                let (a, c) = (&b.ships[by as usize], &b.ships[ship as usize]);
                let mid = a.pos + a.facing * b.deck_of(by).length * 0.5;
                let mid = mid.lerp(c.pos, 0.2);
                for _ in 0..(2.0 + force * 2.0).min(9.0) as u32 {
                    let off = Vec3::new(any(&fx, 3), any(&fx, 4) + 0.5, any(&fx, 5));
                    puff(&mut fx, world(mid, 0.8) + off * 1.5, PuffKind::Splash, off * 4.0 + Vec3::Y, true);
                    puff(&mut fx, world(mid, 1.6) + off, PuffKind::Kick, off * 3.0, false);
                }
                foam.splash(mid, 3.5);
            }
            _ => {}
        }
    }
}

/// The water that boils over ships that go down.
pub fn boil(
    mut commands: Commands,
    time: Res<Time>,
    clock: Res<SimClock>,
    session: Res<NavalSession>,
    decks: Res<Decks>,
    mut fx: ResMut<Effects>,
    mut foam: ResMut<Foam>,
    mut wait: Local<f32>,
    puffs: Query<(), With<Puff>>,
) {
    if clock.paused {
        return;
    }
    *wait -= time.delta_secs() * clock.speed.min(2.0);
    if *wait > 0.0 || puffs.iter().len() > MANY {
        return;
    }
    *wait = 0.16;
    let b = &session.battle;
    for s in b.ships.iter().filter(|s| decks.shown[s.id as usize]) {
        let Fate::Sinking(since) = s.fate else { continue };
        let deck = b.deck_of(s.id);
        let r = |fx: &Effects, k: u32| hash01(fx.count.wrapping_add(s.id * 17), k);
        let (at, facing) = session.ship_pose(s.id, &clock);
        let right = right_of(facing);
        let t = (b.tick - since) as f32 * DT / SINKING_S;
        for _ in 0..3 {
            let p = at + facing * (r(&fx, 3) - 0.5) * deck.length * 0.9 + right * (r(&fx, 4) - 0.5) * deck.beam * 1.3;
            fx.puff(&mut commands, world(p, 0.2), PuffKind::Splash, Vec3::Y * (0.8 + 1.6 * t));
        }
        foam.splash(at + facing * (r(&fx, 5) - 0.5) * deck.length, 2.0 + 2.0 * t);
    }
}
