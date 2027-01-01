//! How the pieces of a castle burn on after the battle is done with them, what
//! of them burns in the scene, and the men who carry water to them.
use crate::bailey::bailey;
use crate::castle::Part;
use crate::effects::Effects;
use crate::fire::{Fires, Hearth, Hearths};
use crate::nature::{NatureModels, Plant, Planted};
use crate::smoke::PuffKind;
use crate::stage::{hash01, View3d};
use crate::traces::Traces;
use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use game_core::camera::MainCam;
use game_core::session::{BattleSession, SimClock};
use game_core::state::AppState;
use sim_core::mapgen::KEEP_HEIGHTS;
use sim_core::{Castle, Piece, PieceKind, Weather, TICK_HZ};

/// Seconds for which a ruin burns and smokes, and a parapet.
const RUIN: (f32, f32) = (150.0, 420.0);
const PARAPET: (f32, f32) = (28.0, 100.0);
/// Most men with buckets that are shown, for each fire and in all.
const CREW: usize = 5;
const CREWS: usize = 30;
/// Metres from a fire at which men fight it, as in the simulation, and from the
/// camera at which buckets are too small to see.
const REACH: f32 = 14.0;
const SEEN: f32 = 130.0;
/// Seconds between two throws of a man.
const THROW: f32 = 3.4;

/// What the battle last said of a piece.
#[derive(Clone, Copy, Default)]
struct Was {
    fire: f32,
    down: bool,
}

/// Seconds since each piece fell or its parapet was gone, if it was on fire. The
/// battle puts a fire out at that moment: nobody needs to be kept away any more.
#[derive(Resource, Default)]
pub(crate) struct Ashes {
    was: Vec<Was>,
    since: Vec<Option<f32>>,
    tick: u64,
    seed: u64,
    quench: f32,
}

fn is_down(p: &Piece) -> bool {
    (p.burnt >= 1.0 || !p.stands()) && p.lands_at.is_none()
}

impl Ashes {
    /// `dt` seconds of battle have passed. Returns which pieces have come down.
    fn pass(&mut self, c: &Castle, dt: f32) -> Vec<usize> {
        let now: Vec<Was> = c.pieces.iter().map(|p| Was { fire: p.fire, down: is_down(p) }).collect();
        if self.was.len() != now.len() {
            // What was down before the battle began is cold.
            (self.was, self.since) = (now, vec![None; c.pieces.len()]);
            return Vec::new();
        }
        self.since.iter_mut().flatten().for_each(|t| *t += dt);
        let mut fell = Vec::new();
        for (i, (was, now)) in self.was.iter().zip(&now).enumerate() {
            if now.down && !was.down {
                fell.push(i);
            }
            if now.down && now.fire == 0.0 && was.fire > 0.15 {
                self.since[i] = Some(0.0);
            }
        }
        self.was = now;
        fell
    }

    /// How strongly a piece burns and smokes, 0 to 1.
    pub(crate) fn of(&self, c: &Castle, i: usize) -> (f32, f32) {
        let p = &c.pieces[i];
        if p.alight() {
            return (p.fire, (p.fire * 2.0).min(1.0));
        }
        let Some(Some(t)) = self.since.get(i) else { return (0.0, 0.0) };
        let (flames, smoke) = if p.has_parapet() { PARAPET } else { RUIN };
        let left = |long: f32| (1.0 - t * (1.0 + self.quench) / long).max(0.0);
        (0.85 * left(flames).powf(1.3), left(smoke).powf(0.7))
    }
}

/// Runs in both views.
pub(crate) fn smoulder(
    session: Res<BattleSession>,
    clock: Res<SimClock>,
    time: Res<Time>,
    mut ashes: ResMut<Ashes>,
    mut traces: ResMut<Traces>,
) {
    let b = &session.battle;
    if b.tick < ashes.tick || ashes.seed != b.setup.seed {
        *ashes = Ashes { seed: b.setup.seed, quench: f32::from(b.setup.weather == Weather::Rain), ..default() };
        // Bare ground where people stood and walked long before the battle.
        for p in b.terrain.castle.iter().flat_map(|c| &c.pieces).filter(|p| p.building().is_some()) {
            let (min, max) = p.cells.metres();
            let deep = p.facing.dir().abs().dot(max - min) * 0.5;
            traces.scour(p.centre() + p.facing.dir() * (deep + 1.0), 4.5, 110.0);
        }
        for g in bailey(&b.setup.map, &session.land.shape) {
            let ahead = g.turn.map_or(Vec2::ZERO, |t| Vec2::new(-t.sin(), t.cos()));
            match g.plant {
                Plant::Brazier | Plant::Well => traces.scour(g.at, 2.6, 130.0),
                Plant::Stores => traces.scour(g.at + ahead, 2.4, 80.0),
                _ => {}
            }
        }
    }
    let Some(c) = &b.terrain.castle else { return };
    // Nothing falls in between two ticks.
    if b.tick == ashes.tick && !ashes.was.is_empty() && ashes.since.iter().all(|s| s.is_none()) {
        return;
    }
    ashes.tick = b.tick;
    let dt = if clock.paused { 0.0 } else { time.delta_secs() * clock.speed };
    for i in ashes.pass(c, dt) {
        let p = &c.pieces[i];
        let (min, max) = p.cells.metres();
        if !p.has_parapet() || !p.stands() {
            traces.scour(p.centre(), (max - min).max_element() * 0.5 + 5.0, if p.burnt > 0.3 { 210.0 } else { 120.0 });
        }
    }
}

/// Everything of the castle that burns in this frame.
pub(crate) fn hearths(
    session: Res<BattleSession>,
    ashes: Res<Ashes>,
    mut hearths: ResMut<Hearths>,
    parts: Query<(&Part, &Planted, &Transform)>,
) {
    hearths.0.clear();
    let Some(c) = &session.battle.terrain.castle else { return };
    for (i, p) in c.pieces.iter().enumerate() {
        let (flames, smoke) = ashes.of(c, i);
        if smoke <= 0.0 {
            continue;
        }
        let burns = |plant: Plant| !matches!(plant, Plant::StoneWall | Plant::StoneCorner | Plant::Ramp | Plant::Rubble);
        let models: Vec<_> =
            parts.iter().filter(|(part, q, _)| part.0 as usize == i && burns(q.plant)).map(|(_, q, tf)| (q.plant, q.shape, *tf)).collect();
        let (min, max) = p.cells.metres();
        let fallen = is_down(p) && !p.has_parapet();
        let cells = p.cells.cells().count();
        let (high, seats, size) = match (p.kind, fallen) {
            (PieceKind::Keep, false) => (KEEP_HEIGHTS[usize::from(c.keep_is_great())] * 0.85, 130, 1.9),
            (PieceKind::Keep, true) => (5.0, 54, 1.5),
            (PieceKind::Gate, false) => (7.5, 44, 1.25),
            (PieceKind::Tower, false) => (8.5, 44, 1.25),
            (PieceKind::Building(b), false) => (b.make().high, 8 + 3 * cells, 1.0),
            (PieceKind::Building(_), true) => (1.4, 8 + 3 * cells, 0.85),
            (_, true) => (1.8, 18, 1.0),
            (PieceKind::Barricade, _) => (1.2, 3 * cells, 0.8),
            _ => (1.4, 4 * cells, 0.72),
        };
        let at = p.centre();
        let level = c.storeys[p.tier as usize].height;
        hearths.0.push(Hearth {
            key: i as u32 * 2 + u32::from(fallen),
            at: Vec3::new(at.x, level, -at.y),
            high,
            half: (max - min) * 0.5,
            flames,
            smoke,
            seats,
            size,
            models,
            fallen,
        });
    }
}

/// A bucket in the hands of a man, and when he last threw.
#[derive(Component)]
pub(crate) struct Pail {
    man: u32,
    throws: u32,
}

/// Those whom the simulation has fight the fires, or a few of them, with the
/// water that they carry.
pub(crate) fn crews(
    session: Res<BattleSession>,
    clock: Res<SimClock>,
    models: Res<NatureModels>,
    hearths: Res<Hearths>,
    cam: Single<&GlobalTransform, With<MainCam>>,
    (mut fx, mut fires): (ResMut<Effects>, ResMut<Fires>),
    mut commands: Commands,
    mut pails: Query<(Entity, &mut Pail, &mut Transform)>,
) {
    let b = &session.battle;
    let (Some(c), Some(material)) = (&b.terrain.castle, &models.castle) else { return };
    let t = &session.land.shape;
    let eye = cam.translation();
    // Who carries water, and to where.
    let mut men: Vec<(u32, Vec3)> = Vec::new();
    let mut near: Vec<&Hearth> = hearths.0.iter().filter(|h| !h.fallen && h.flames > 0.05 && h.at.distance(eye) < SEEN).collect();
    near.sort_by(|a, b| a.at.distance(eye).total_cmp(&b.at.distance(eye)));
    for h in near {
        if men.len() >= CREWS {
            break;
        }
        let middle = Vec2::new(h.at.x, -h.at.z);
        let gap = |p: Vec2| ((p - middle).abs() - h.half).max(Vec2::ZERO).length();
        let crew = b.units.iter().filter(|u| u.side == c.side && u.is_active() && session.unit_visible(u.id));
        let crew = crew.filter(|u| u.centroid.distance(middle) < 90.0).flat_map(|u| &u.soldiers).filter(|s| {
            let s = &b.soldiers[**s as usize];
            s.alive() && s.target.is_none() && s.vel.length() < 1.2 && gap(s.pos) < REACH && (t.height_at(s.pos) - h.at.y).abs() < 5.0
        });
        // The nearest, and the same ones as long as they can.
        let mut crew: Vec<u32> = crew.copied().filter(|s| !men.iter().any(|m| m.0 == *s)).collect();
        let order = |s: u32| (gap(b.soldiers[s as usize].pos) / 3.0).round() + hash01(s, 530);
        crew.sort_by(|a, b| order(*a).total_cmp(&order(*b)));
        men.extend(crew.into_iter().take(CREW).map(|s| {
            // He throws at what is nearest to him.
            let p = b.soldiers[s as usize].pos;
            let at = middle + (p - middle).clamp(-h.half, h.half);
            (s, Vec3::new(at.x, h.at.y + 1.2, -at.y))
        }));
    }
    men.truncate(CREWS);
    let now = (b.tick as f32 + clock.alpha) / TICK_HZ as f32;
    let place = |man: u32, fire: Vec3| {
        let p = clock.soldier_pos(b, man as usize);
        let foot = Vec3::new(p.x, t.height_at(p), -p.y);
        let gap = (fire - foot).with_y(0.0);
        // Close to a wall that burns he looks at it already.
        let ahead = b.soldiers[man as usize].facing;
        let way = if gap.length() > 1.5 { gap.normalize() } else { Vec3::new(ahead.x, 0.0, -ahead.y).normalize_or(Vec3::X) };
        let beat = now / THROW + hash01(man, 531);
        // He draws it back, swings it up and forwards, and lets it hang again.
        let f = beat.fract();
        let swing = if f < 0.12 {
            (f / 0.12 * std::f32::consts::PI).sin()
        } else {
            -0.25 * ((f - 0.12) / 0.88 * std::f32::consts::PI).sin().powi(6)
        };
        // At his side, for he stands right at the wall, and over it when he throws.
        let side = Vec3::Y.cross(way) * if hash01(man, 532) < 0.7 { -0.42 } else { 0.42 };
        let at =
            foot + side * (1.0 - 0.5 * swing.max(0.0)) + way * (0.05 + 0.45 * swing.max(0.0)) + Vec3::Y * (0.95 + 1.05 * swing.max(0.0));
        let tilt = Quat::from_axis_angle(Vec3::Y.cross(way).normalize_or(Vec3::X), 1.1 * swing);
        (Transform::from_translation(at).with_rotation(tilt), way, beat as u32)
    };
    for (e, mut pail, mut tf) in &mut pails {
        let Some(k) = men.iter().position(|m| m.0 == pail.man) else {
            commands.entity(e).despawn();
            continue;
        };
        let (man, fire) = men.swap_remove(k);
        let (at, way, throws) = place(man, fire);
        *tf = at;
        if throws != pail.throws {
            pail.throws = throws;
            let gap = (fire - at.translation).with_y(0.0).length();
            let fast = (gap * 1.6).clamp(0.6, 5.5);
            fx.sized_puff(&mut commands, at.translation + way * 0.3 + Vec3::Y * 0.3, PuffKind::Spray, way * fast + Vec3::Y * 2.2, 0.7);
            // It reaches whatever of the fire is nearest.
            fires.steam(&mut commands, at.translation + way * (gap * 0.8).min(4.5));
        }
    }
    for (man, fire) in men {
        let (at, _, throws) = place(man, fire);
        commands.spawn((
            Mesh3d(models.mesh(&Planted::near(Plant::Bucket, 0))),
            MeshMaterial3d(material.clone()),
            crate::castle::plain_tag(man),
            at,
            Pail { man, throws },
            NotShadowCaster,
            View3d,
            DespawnOnExit(AppState::Battle),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn castle() -> Castle {
        let maps = sim_core::content::load_maps(&sim_core::content::find_assets_dir());
        maps.into_iter().find(|(s, _)| s == "castle_fushimi").unwrap().1.build().castle.unwrap()
    }

    #[test]
    fn what_burns_down_goes_on_burning_then_smokes_then_goes_cold() {
        let mut c = castle();
        let gate = c.pieces.iter().position(|p| p.kind == PieceKind::Gate).unwrap();
        let mut a = Ashes::default();
        a.pass(&c, 0.0);
        c.pieces[gate].fire = 0.9;
        assert!(a.pass(&c, 1.0).is_empty());
        assert_eq!(a.of(&c, gate).0, 0.9);
        // As `burn_down` in siege.rs does it.
        (c.pieces[gate].fire, c.pieces[gate].burnt) = (0.0, 1.0);
        assert_eq!(a.pass(&c, 1.0), [gate]);
        let (flames, smoke) = a.of(&c, gate);
        assert!(flames > 0.7 && smoke > 0.9, "{flames} {smoke}");
        a.pass(&c, RUIN.0);
        let (flames, smoke) = a.of(&c, gate);
        assert!(flames == 0.0 && smoke > 0.4, "{flames} {smoke}");
        a.pass(&c, RUIN.1);
        assert_eq!(a.of(&c, gate), (0.0, 0.0));
    }

    #[test]
    fn only_what_was_on_fire_smokes() {
        let mut c = castle();
        let tower = c.pieces.iter().position(|p| p.kind == PieceKind::Tower).unwrap();
        // One fell before the battle.
        let keep = c.pieces.iter().position(|p| p.kind == PieceKind::Keep).unwrap();
        c.pieces[keep].burnt = 1.0;
        let mut a = Ashes::default();
        a.pass(&c, 1.0);
        c.pieces[tower].hp = 0.0;
        assert_eq!(a.pass(&c, 1.0), [tower]);
        assert_eq!((a.of(&c, tower), a.of(&c, keep)), ((0.0, 0.0), (0.0, 0.0)));
    }
}
