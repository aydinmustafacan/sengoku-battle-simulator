//! Smoke, fire, splinters and spray.
use crate::foam::Foam;
use crate::scene::Scene;
use crate::sea::Glow;
use crate::ships::Decks;
use crate::stains::witnessed;
use crate::world;
use crate::wreckage::level;
use bevy::prelude::*;
use game_core::camera::MainCam;
use game_core::session::SimClock;
use game_render::effects::{Effects, Fire, Flame, Puff};
use game_render::smoke::PuffKind;
use game_render::stage::{hash01, View3d};
use naval_core::math::{right_of, safe_norm};
use naval_core::{DeckPlan, Fate, NavalBattle, NavalEvent, ShipId, ShotKind, DT, SINKING_S};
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

/// Places where a ship burns, one after the other as the fire grows, and the
/// flames that crowd together at each.
const HEARTHS: u32 = 5;
const TONGUES: u32 = 7;

/// Where a ship's `n`th hearth is, how high, and how far the fire must have
/// grown to get there.
fn hearth(ship: ShipId, deck: &DeckPlan, n: u32) -> (Vec3, f32) {
    let r = |salt| hash01(ship * 64 + n, salt);
    // Spread along the ship, in no order.
    let slot = (n * 2 + ship) % HEARTHS;
    let along = (slot as f32 + 0.2 + 0.6 * r(241)) / HEARTHS as f32;
    let place = Vec2::new((r(240) * 2.0 - 1.0) * deck.half * 0.7, deck.stern + (deck.bow - deck.stern) * along);
    // Cabins and keeps burn from their roofs.
    let up = if deck.block_at(place) { deck.deck + 2.0 + 2.0 * r(242) } else { deck.deck + 0.1 };
    (place.extend(up), n as f32 / HEARTHS as f32 * 0.75)
}

pub fn spawn_fires(commands: &mut Commands, b: &NavalBattle, fx: &Effects) {
    for s in &b.ships {
        let deck = b.deck_of(s.id);
        let light = ShipFire { ship: s.id, seat: Vec3::new(0.0, 0.0, deck.deck + 2.5), size: Vec2::ZERO, late: 0.0 };
        commands.spawn((Transform::default(), Fire(0.0), Glow(0.0), light, View3d));
        for k in 0..HEARTHS * TONGUES {
            let (seat, late) = hearth(s.id, deck, k / TONGUES);
            let r = |salt| hash01(s.id * 64 + k, salt);
            let big = (deck.length / 26.0).clamp(0.6, 1.25);
            // A tall one in the middle, lower ones around it that catch later.
            let rank = (k % TONGUES) as f32 / TONGUES as f32;
            let off = Vec2::from_angle(r(246) * std::f32::consts::TAU) * Vec2::new(1.0, 1.7) * rank.sqrt() * 1.5 * big;
            let x = (seat.x + off.x).clamp(-deck.half, deck.half);
            let size = Vec2::new(1.0 + 0.7 * r(243), (1.5 + 1.5 * r(244)) * (1.35 - 0.7 * rank)) * big;
            let fire = ShipFire { ship: s.id, seat: Vec3::new(x, seat.y + off.y, seat.z), size, late: late + 0.10 * rank };
            let flame = fx.flame((r(245) * 255.0) as u8, PuffKind::Blaze);
            commands.spawn((flame, Transform::from_scale(Vec3::ZERO), Flame, fire, crate::mirror::mirrored_too()));
        }
    }
}

/// A flame, or with the last two the light of them all.
type FirePart =
    (&'static ShipFire, &'static mut Transform, Option<&'static mut Visibility>, Option<(&'static mut Fire, &'static mut Glow)>);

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
    mut parts: Query<FirePart>,
) {
    let ships = &session.battle.ships;
    for (part, mut tf, vis, light) in &mut parts {
        let s = &ships[part.ship as usize];
        let lit = decks.shown[part.ship as usize] && !matches!(s.fate, Fate::Sunk);
        let fire = if lit { s.fire } else { 0.0 };
        let at = decks.place(part.ship, part.seat.truncate(), part.seat.z);
        if let Some((mut light, mut glow)) = light {
            light.0 = 12.0 * fire;
            glow.0 = 2.2 * fire;
            tf.translation = at;
            continue;
        }
        // Water puts out what is under it.
        let size = ((fire - part.late) / 0.22).clamp(0.0, 1.0) * if at.y < 0.2 { 0.0 } else { 1.0 };
        if let Some(mut vis) = vis {
            vis.set_if_neq(if size > 0.0 { Visibility::Inherited } else { Visibility::Hidden });
        }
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
        // It rises from what burns, so that the puffs make columns.
        let lit = (0..HEARTHS).map(|n| hearth(s.id, deck, n)).filter(|(_, late)| s.fire > *late).count().max(1) as f32;
        let (seat, _) = hearth(s.id, deck, (r(0) * lit) as u32);
        let at = decks.place(s.id, seat.truncate() + Vec2::new(r(4) - 0.5, r(5) - 0.5) * 1.6, seat.z + 1.6);
        if at.y < 0.5 {
            continue;
        }
        let (dark, sparks) = (r(2) < 0.35 + s.fire, r(3) < s.fire * 0.8);
        if dark && count < MANY {
            fx.puff(&mut commands, at, PuffKind::Soot, Vec3::Y * 2.4);
            count += 1;
            // A great fire makes more of it, while there is room.
            if s.fire > 0.45 && count < MANY / 2 {
                fx.puff(&mut commands, at + Vec3::Y * 0.8, PuffKind::Soot, Vec3::Y * 3.2);
                count += 1;
            }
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
    (decks, scene, time): (Res<Decks>, Res<Scene>, Res<Time>),
    mut fx: ResMut<Effects>,
    mut foam: ResMut<Foam>,
    puffs: Query<(), With<Puff>>,
) {
    let b = &session.battle;
    let now = time.elapsed_secs_wrapped();
    let mut count = puffs.iter().len();
    let mut sized = |fx: &mut Effects, at: Vec3, kind: PuffKind, drift: Vec3, big: f32, must: bool| {
        if count < if must { MANY * 3 / 2 } else { MANY } {
            fx.sized_puff(&mut commands, at, kind, drift, big);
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
                        sized(&mut fx, muzzle, PuffKind::Flash, ahead * 2.0, 1.0, true);
                        sized(&mut fx, muzzle + ahead * 0.35, PuffKind::Smoke, drift, 1.0, true);
                        if any(&fx, 15) < -0.1 {
                            sized(&mut fx, muzzle + ahead * 2.2, PuffKind::Bank, ahead * 1.2, 1.0, false);
                        }
                    }
                    ShotKind::Ball => {
                        fx.flash(muzzle);
                        for k in 0..4 {
                            let long = k as f32;
                            sized(&mut fx, muzzle + ahead * (0.5 + 0.8 * long), PuffKind::Flash, ahead * 3.0, 1.5 - 0.25 * long, true);
                        }
                        // A jet that gets slower and wider, and what hangs about the muzzle.
                        for k in 0..7 {
                            let off = Vec3::new(any(&fx, 7), 0.6 * any(&fx, 8), any(&fx, 9));
                            let speed = 3.0 + 3.6 * k as f32;
                            let at = muzzle + ahead * (0.4 + 0.25 * k as f32) + off * 0.5;
                            sized(&mut fx, at, PuffKind::Gust, ahead * speed + off * (2.0 + 0.5 * k as f32), 0.6 + 0.07 * k as f32, true);
                        }
                        sized(&mut fx, muzzle + ahead * 1.5, PuffKind::Ember, ahead * 9.0, 1.0, true);
                        sized(&mut fx, muzzle + ahead * 5.0, PuffKind::Bank, ahead * 2.5, 1.0, true);
                    }
                    _ => {}
                }
            }
            NavalEvent::Splash { pos, kind } => {
                let at = world(pos, 0.0);
                let at = at.with_y(level(&scene, at, now));
                match kind {
                    ShotKind::Ball | ShotKind::Bomb => {
                        let big = 3.4 + any(&fx, 3);
                        sized(&mut fx, at, PuffKind::Plume, Vec3::ZERO, big, true);
                        for _ in 0..3 {
                            let off = Vec3::new(any(&fx, 3), 0.0, any(&fx, 4));
                            let big = 1.6 + 0.8 * any(&fx, 6);
                            sized(&mut fx, at + off * 1.6, PuffKind::Plume, Vec3::ZERO, big, true);
                            sized(&mut fx, at + off + Vec3::Y * 0.6, PuffKind::Spray, off * 6.0 + Vec3::Y * 4.5, 1.0, true);
                        }
                        sized(&mut fx, at + Vec3::Y * 0.25, PuffKind::Ring, Vec3::ZERO, 1.0, true);
                        foam.splash(pos, 1.8);
                        foam.ring(pos, if kind == ShotKind::Ball { 1.0 } else { 0.8 });
                    }
                    ShotKind::Bullet => {
                        let big = 0.5 + 0.2 * any(&fx, 3);
                        sized(&mut fx, at, PuffKind::Plume, Vec3::ZERO, big, false);
                    }
                    // Arrows slip in; now and then one shows.
                    _ if any(&fx, 5) < -0.2 => sized(&mut fx, at, PuffKind::Plume, Vec3::ZERO, 0.22, false),
                    _ => fx.count = fx.count.wrapping_add(1),
                }
            }
            NavalEvent::HullHit { ship, pos, kind } if decks.shown[ship as usize] => {
                let at = world(pos.truncate(), pos.z);
                let n = if kind == ShotKind::Ball { 5 } else { 1 };
                for _ in 0..n {
                    let off = Vec3::new(any(&fx, 3), any(&fx, 4) + 0.3, any(&fx, 5));
                    sized(&mut fx, at + off * 0.4, PuffKind::Kick, off * 4.0, 1.0, n > 1);
                }
                if n > 1 {
                    sized(&mut fx, at, PuffKind::Dust, Vec3::Y * 0.5, 1.0, true);
                }
            }
            NavalEvent::Explosion { pos } if witnessed(&session, pos.truncate()) => {
                let at = world(pos.truncate(), pos.z + 0.4);
                fx.flash(at + Vec3::Y);
                // The blast strikes the water around the ship, too.
                foam.ring(pos.truncate(), 1.4);
                for k in 0..4 {
                    let off = Vec3::new(any(&fx, 3), any(&fx, 4) + 0.4, any(&fx, 5));
                    sized(&mut fx, at + off * 0.8, PuffKind::Flash, off * 5.0, 1.0, true);
                    sized(&mut fx, at + off, PuffKind::Smoke, off * 4.0, 1.0, true);
                    if k < 2 {
                        sized(&mut fx, at + off * 0.6, PuffKind::Ember, off * 3.0 + Vec3::Y, 1.0, true);
                    }
                }
                sized(&mut fx, at + Vec3::Y * 0.6, PuffKind::Soot, Vec3::Y * 0.8, 1.0, true);
            }
            NavalEvent::Rammed { by, ship, force } if decks.shown[ship as usize] || decks.shown[by as usize] => {
                let (a, c) = (&b.ships[by as usize], &b.ships[ship as usize]);
                let mid = a.pos + a.facing * b.deck_of(by).length * 0.5;
                let mid = mid.lerp(c.pos, 0.2);
                for _ in 0..(2.0 + force * 2.0).min(9.0) as u32 {
                    let off = Vec3::new(any(&fx, 3), any(&fx, 4) + 0.5, any(&fx, 5));
                    sized(&mut fx, world(mid, 0.8) + off * 1.5, PuffKind::Spray, off * 5.0 + Vec3::Y * 2.0, 1.0, true);
                    let foot = world(mid, 0.0) + (off * 3.0).with_y(0.0);
                    let foot = foot.with_y(level(&scene, foot, now));
                    let big = 1.2 + 0.8 * any(&fx, 6);
                    sized(&mut fx, foot, PuffKind::Plume, Vec3::ZERO, big, true);
                    sized(&mut fx, world(mid, 1.6) + off, PuffKind::Kick, off * 3.0, 1.0, false);
                }
                foam.splash(mid, 3.5);
                foam.ring(mid, (0.4 + force * 0.2).min(1.2));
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
    (decks, scene): (Res<Decks>, Res<Scene>),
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
            let big = 0.35 + 0.6 * t * r(&fx, 6);
            let foot = world(p, 0.0);
            let foot = foot.with_y(level(&scene, foot, time.elapsed_secs_wrapped()));
            fx.sized_puff(&mut commands, foot, PuffKind::Plume, Vec3::ZERO, big);
        }
        foam.churn(at + facing * (r(&fx, 5) - 0.5) * deck.length, 2.0 + 2.0 * t, 0.13);
    }
}

/// Metres from the camera to where bows still throw up spray.
const SPRAY_SEEN: f32 = 260.0;

/// Spray at the bows, most when a fast ship drives into a wave.
pub fn spray(
    mut commands: Commands,
    (time, clock, session): (Res<Time>, Res<SimClock>, Res<NavalSession>),
    (decks, scene): (Res<Decks>, Res<Scene>),
    mut fx: ResMut<Effects>,
    cam: Single<&GlobalTransform, With<MainCam>>,
    // How deep each bow was in the water, and when to look again.
    (mut deep, mut wait): (Local<Vec<f32>>, Local<f32>),
    puffs: Query<(), With<Puff>>,
) {
    const EVERY: f32 = 0.09;
    let step = time.delta_secs() * clock.speed.min(2.0);
    *wait -= step;
    if clock.paused || *wait > 0.0 {
        return;
    }
    *wait = EVERY;
    let b = &session.battle;
    deep.resize(b.ships.len(), 0.0);
    let mut room = (MANY / 2).saturating_sub(puffs.iter().len());
    for s in b.ships.iter().filter(|s| s.afloat() && decks.shown[s.id as usize]) {
        let deck = b.deck_of(s.id);
        // Where the bow meets the water. Blunt bows push more of it.
        let blunt = deck.beam > 9.0;
        let stem = decks.place(s.id, Vec2::new(0.0, deck.length * 0.5 - if blunt { 0.6 } else { 1.0 }), 0.0);
        let sea = level(&scene, stem, time.elapsed_secs_wrapped());
        let sinks = (sea - stem.y - std::mem::replace(&mut deep[s.id as usize], sea - stem.y)) / EVERY;
        let speed = s.velocity().dot(s.facing).max(0.0);
        let hard = (speed / 2.8).min(1.3) * (0.40 + 1.6 * sinks.clamp(0.0, 0.8));
        let r = |salt| hash01(fx.count.wrapping_add(s.id * 131), salt);
        if room < 2 || speed < 0.9 || r(260) > hard * 1.6 || cam.translation().distance(stem) > SPRAY_SEEN {
            continue;
        }
        room -= 2;
        let (ahead, right) = (world(s.facing, 0.0), world(right_of(s.facing), 0.0));
        let wide = if blunt { deck.beam * 0.30 } else { 0.5 };
        let big = (deck.length / 26.0).clamp(0.6, 1.3) * (1.0 + 0.9 * hard);
        for side in [-1.0, 1.0] {
            let r = |salt| hash01(fx.count.wrapping_add(s.id * 131), salt);
            let out = right * side;
            // Clear of the hull, which widens behind the stem: open boats stay dry.
            let back = r(262) * 0.8;
            let at = stem.with_y(sea + 0.15) + out * (wide * (1.0 + 0.4 * r(261)) + 0.4 * back) - ahead * back;
            let fling = out * (1.8 + 1.6 * r(263)) + ahead * speed * 0.7 + Vec3::Y * (1.6 + 2.8 * hard * r(264));
            fx.sized_puff(&mut commands, at, PuffKind::Spray, fling, big);
        }
    }
}
