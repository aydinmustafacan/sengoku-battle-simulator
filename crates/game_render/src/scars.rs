//! Craters where the shots of engines struck a castle.
//!
//! The simulation says how badly a piece was hit, not what that looks like. Here
//! every hit is kept, in either view, and shown where its path meets the model.
use crate::castle::{plain_tag, Part};
use crate::debris::{Debris, Shard};
use crate::nature::{NatureModels, Plant, Planted};
use crate::solid::{Solids, ISHIGAKI, TILES};
use crate::stage::{hash01, View3d};
use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use game_core::session::BattleSession;
use game_core::state::AppState;
use sim_core::{BattleEvent, Castle, EngineKind, PieceKind};

/// Most craters; then the oldest go.
const MOST: usize = 420;
/// How far before and behind the place that the battle gives the model is
/// looked for, in metres. Roofs and walls lie within the cells of a piece.
const REACH: f32 = 14.0;
/// On a wall, closer than this it is the same crater.
const APART: f32 = 0.55;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Shown {
    /// It has only just struck: pieces fly.
    New,
    /// To be put up again, since the model behind it has changed.
    Again,
    Done,
}

#[derive(Clone, Copy, Debug)]
struct Hit {
    /// In the scene's axes.
    at: Vec3,
    way: Vec3,
    piece: u16,
    kind: EngineKind,
    seed: u32,
    shown: Shown,
}

#[derive(Resource, Default)]
pub(crate) struct Scars {
    hits: Vec<Hit>,
    tick: u64,
    seed: u64,
    count: u32,
    fresh: bool,
}

/// The crater of a hit on a piece.
#[derive(Component)]
pub(crate) struct Crater(u16);

impl Scars {
    /// How far the nearest hit on a piece is from a point on the map. Nothing if
    /// the piece has lost its strength in another way.
    pub(crate) fn nearest(&self, piece: u16, at: Vec2) -> Option<f32> {
        let on = self.hits.iter().filter(|h| h.piece == piece);
        on.map(|h| Vec2::new(h.at.x, -h.at.z).distance(at)).min_by(f32::total_cmp)
    }

    /// The models of a piece have changed.
    pub(crate) fn again(&mut self, piece: u16) {
        self.hits.iter_mut().filter(|h| h.piece == piece && h.shown == Shown::Done).for_each(|h| h.shown = Shown::Again);
    }

    fn add(&mut self, at: Vec3, way: Vec3, piece: u16, kind: EngineKind) {
        self.count += 1;
        if self.hits.len() >= MOST {
            self.hits.remove(0);
        }
        self.hits.push(Hit { at, way, piece, kind, seed: self.count, shown: Shown::New });
    }

    /// A castle that is damaged already was shot at where nobody saw it.
    fn before_the_battle(&mut self, c: &Castle) {
        for (i, p) in c.pieces.iter().enumerate().filter(|(_, p)| p.stands() && p.max_hp.is_finite()) {
            let high = match p.kind {
                PieceKind::Wall => -0.3 * p.wall,
                PieceKind::Gate | PieceKind::Tower => 5.0,
                PieceKind::Keep => 9.0,
                _ => continue,
            };
            let out = p.facing.dir();
            let (min, max) = p.cells.metres();
            let along = (max - min).dot(out.perp().abs());
            let n = ((1.0 - p.hp / p.max_hp) * along * 0.45) as u32;
            for _ in 0..n {
                let r = |salt| hash01(self.count ^ 0x5000, salt) - 0.5;
                let at = p.centre() + out.perp() * along * 0.9 * r(484);
                let z = c.storeys[p.tier as usize].height + high + r(485) * if p.kind == PieceKind::Wall { p.wall * 0.5 } else { 5.0 };
                let way = Vec3::new(-out.x, -0.15, out.y) + Vec3::new(out.y, 0.0, out.x) * 0.5 * r(486);
                self.add(Vec3::new(at.x, z, -at.y), way.normalize(), i as u16, EngineKind::Cannon);
            }
        }
        self.hits.iter_mut().for_each(|h| h.shown = Shown::Again);
    }

    /// What has fallen has no scars any more.
    fn forget_fallen(&mut self, c: &Castle) {
        self.hits.retain(|h| c.pieces[h.piece as usize].stands());
    }
}

/// Runs in both views.
pub(crate) fn gather(session: Res<BattleSession>, mut scars: ResMut<Scars>) {
    let b = &session.battle;
    if b.tick < scars.tick || scars.seed != b.setup.seed {
        *scars = Scars { seed: b.setup.seed, ..default() };
        scars.fresh = true;
    }
    if let (Some(c), true) = (&b.terrain.castle, scars.fresh) {
        scars.fresh = false;
        scars.before_the_battle(c);
    }
    scars.tick = b.tick;
    let Some(c) = &b.terrain.castle else { return };
    for e in &session.frame_events {
        let BattleEvent::EngineHit { pos, piece: Some(piece), kind, z, vel } = *e else { continue };
        scars.add(Vec3::new(pos.x, z, -pos.y), Vec3::new(vel.x, vel.z, -vel.y).normalize_or(Vec3::NEG_Y), piece, kind);
    }
    if !scars.hits.is_empty() {
        scars.forget_fallen(c);
    }
}

pub(crate) fn show(
    session: Res<BattleSession>,
    models: Res<NatureModels>,
    meshes: Res<Assets<Mesh>>,
    mut solids: ResMut<Solids>,
    mut scars: ResMut<Scars>,
    mut debris: ResMut<Debris>,
    mut commands: Commands,
    parts: Query<(&Part, &Planted, &Transform)>,
    craters: Query<(Entity, &Crater, &Transform)>,
    mut built: Local<bool>,
) {
    let (Some(c), Some(material)) = (&session.battle.terrain.castle, &models.castle) else { return };
    if !std::mem::replace(&mut *built, !parts.is_empty()) && !parts.is_empty() {
        // The view is new.
        scars.hits.iter_mut().filter(|h| h.shown == Shown::Done).for_each(|h| h.shown = Shown::Again);
    }
    for (e, crater, _) in &craters {
        let changed = scars.hits.iter().any(|h| h.piece == crater.0 && h.shown == Shown::Again);
        if changed || !c.pieces[crater.0 as usize].stands() {
            commands.entity(e).despawn();
        }
    }
    let mut made: Vec<(u16, Vec3)> = craters
        .iter()
        .filter(|(_, k, _)| !scars.hits.iter().any(|h| h.piece == k.0 && h.shown == Shown::Again))
        .map(|(_, k, tf)| (k.0, tf.translation))
        .collect();
    for h in scars.hits.iter_mut().filter(|h| h.shown != Shown::Done) {
        let on = parts.iter().filter(|(p, ..)| p.0 == h.piece).collect::<Vec<_>>();
        if on.is_empty() {
            // Not built yet.
            continue;
        }
        let fresh = h.shown == Shown::New;
        h.shown = Shown::Done;
        let struck = on.iter().filter_map(|(_, planted, tf)| {
            let solid = solids.get(&models, &meshes, planted.plant, planted.shape)?;
            let inverse = tf.compute_affine().inverse();
            let hit = solid.ray(inverse.transform_point3(h.at - h.way * REACH), inverse.transform_vector3(h.way * REACH * 2.0))?;
            Some((tf.transform_point(hit.at), tf.rotation * hit.normal, hit.layer, planted.plant))
        });
        let Some((at, normal, layer, plant)) =
            struck.min_by(|a, b| a.0.distance_squared(h.at - h.way * REACH).total_cmp(&b.0.distance_squared(h.at - h.way * REACH)))
        else {
            continue;
        };
        let r = |salt| hash01(h.seed, salt);
        let stones = layer == ISHIGAKI || plant == Plant::StoneWall || plant == Plant::StoneCorner;
        let roof = layer == TILES || normal.y > 0.75 && !stones;
        let strong = if h.kind == EngineKind::Mangonel { 1.45 } else { 1.0 };
        if fresh {
            let kinds: &[Shard] = match (stones, roof) {
                (true, _) => &[Shard::Stone, Shard::Stone, Shard::Boulder],
                (_, true) => &[Shard::Tiles, Shard::Tiles, Shard::Tiles, Shard::Boards],
                _ => &[Shard::Plaster, Shard::Boards, Shard::Plaster, Shard::Beam],
            };
            let bounce = h.way - 2.0 * h.way.dot(normal) * normal;
            let way = (normal * 1.6 + bounce * 0.8 + Vec3::Y * 0.9) * 3.4 * strong;
            debris.throw(
                &mut commands,
                &models,
                (at + normal * 0.25, Vec3::splat(0.35)),
                way,
                (9.0 * strong + 7.0 * r(480)) as u32,
                kinds,
                0.0,
            );
        }
        // A parapet is too thin for a crater: it breaks, see `castle.rs`.
        if matches!(plant, Plant::Parapet | Plant::Barricade | Plant::Ramp)
            || made.iter().any(|(p, q)| *p == h.piece && q.distance(at) < APART)
        {
            continue;
        }
        made.push((h.piece, at));
        let shape = match (stones, roof) {
            (true, _) => (r(481) * 2.999) as usize,
            (_, true) => 5,
            _ => 3 + usize::from(r(481) < 0.5),
        };
        // Its back is to the wall and its top up the wall, more or less.
        let back = -normal;
        let across = Vec3::Y.cross(-back).normalize_or(Vec3::X);
        let turn = Quat::from_mat3(&Mat3::from_cols(across, (-back).cross(across), -back));
        let spin = if stones { Quat::from_rotation_z(r(482) * std::f32::consts::TAU) } else { Quat::from_rotation_z((r(482) - 0.5) * 0.3) };
        let scale = (0.72 + 0.50 * r(483)) * strong;
        commands.spawn((
            Mesh3d(models.mesh(&Planted::new(Plant::Scar, shape))),
            MeshMaterial3d(material.clone()),
            plain_tag(h.seed),
            // The models look along -z.
            Transform::from_translation(at)
                .with_rotation(turn * spin * Quat::from_rotation_y(std::f32::consts::PI))
                .with_scale(Vec3::splat(scale)),
            Planted::new(Plant::Scar, shape),
            Crater(h.piece),
            NotShadowCaster,
            View3d,
            DespawnOnExit(AppState::Battle),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn damage_is_where_shots_struck() {
        let mut s = Scars::default();
        assert_eq!(s.nearest(3, Vec2::ZERO), None);
        s.add(Vec3::new(10.0, 2.0, -20.0), Vec3::X, 3, EngineKind::Cannon);
        s.add(Vec3::new(14.0, 2.0, -20.0), Vec3::X, 4, EngineKind::Cannon);
        assert_eq!(s.nearest(3, Vec2::new(13.0, 20.0)), Some(3.0));
        assert_eq!(s.nearest(5, Vec2::ZERO), None, "another piece");
    }

    #[test]
    fn a_long_siege_keeps_only_the_latest() {
        let mut s = Scars::default();
        (0..2 * MOST).for_each(|k| s.add(Vec3::X * k as f32, Vec3::X, 0, EngineKind::Cannon));
        assert_eq!(s.hits.len(), MOST);
        assert_eq!(s.hits[0].at.x, MOST as f32);
    }

    #[test]
    fn a_new_model_gets_its_scars_back_without_new_debris() {
        let mut s = Scars::default();
        s.add(Vec3::ZERO, Vec3::X, 0, EngineKind::Cannon);
        s.again(0);
        assert_eq!(s.hits[0].shown, Shown::New, "not shown yet");
        s.hits[0].shown = Shown::Done;
        s.again(1);
        assert_eq!(s.hits[0].shown, Shown::Done);
        s.again(0);
        assert_eq!(s.hits[0].shown, Shown::Again);
    }
}
