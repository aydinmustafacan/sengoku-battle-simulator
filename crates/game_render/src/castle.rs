//! Castles and siege engines: walls, gates and towers as the battle leaves
//! them, what the engines throw and what it does. Their fires are in
//! `castle_fire.rs`, craters in `scars.rs`, and how they come down in `debris.rs`.
//!
//! The parts are plants to `nature.rs`, which gives them their levels of
//! detail, but have a material of their own, see `castle_material.rs`; this file only says which stand where.
use crate::castle_fire::Ashes;
use crate::debris::{Debris, Manner, Shard};
use crate::effects::Effects;
use crate::nature::{Growth, NatureModels, Plant, Planted};
use crate::render3d::w3;
use crate::scars::Scars;
use crate::smoke::PuffKind;
use crate::solid::Solids;
use crate::stage::{hash01, View3d};
use bevy::mesh::MeshTag;
use bevy::prelude::*;
use game_core::session::{BattleSession, SimClock};
use game_core::state::AppState;
use sim_core::mapgen::{CASTLE_CELL, GATE_HEIGHT, KEEP_HEIGHTS, WALL_HEIGHTS};
use sim_core::*;

/// Seconds a ladder takes to be put up, at the end of the time men work on it.
const RAISING: f32 = 2.5;
/// Metres above the ground at which a mangonel's arm turns; `PIVOT` in castle.py.
const PIVOT: f32 = 3.1;

/// A part of a piece of the castle.
#[derive(Component)]
pub(crate) struct Part(pub(crate) u16);

#[derive(Component)]
pub(crate) struct LadderPart((usize, usize));

/// The `1`th engine of a unit, or its arm.
#[derive(Component)]
pub(crate) struct EnginePart {
    unit: UnitId,
    k: usize,
    arm: bool,
}

#[derive(Component)]
pub(crate) struct RamPart(UnitId);

#[derive(Component)]
pub(crate) struct ShotPart(usize);

/// What of a piece shows: these change its models.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub(crate) struct Look {
    stands: bool,
    open: bool,
    /// Of its parapet: whole, chipped here and there, chipped, shot through here
    /// and there, shot through, burnt.
    parapet: u8,
    /// How badly it was shot or hacked at, and burnt: hardly, badly, about to go.
    /// 3 has burnt down.
    shot: u8,
    burnt: u8,
    /// Of a breach: whether the wall goes on at its right and left end, seen from
    /// the castle.
    ends: [bool; 2],
}

/// What has become of a building.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum House {
    Whole,
    Shot,
    /// Flames have opened its roof.
    Burning,
    /// Its bare frame, about to fall.
    BurntOut,
    ShotDown,
    BurntDown,
}

/// The shape of `Plant::House` for a building in this state.
fn house_shape(kind: Building, state: House) -> usize {
    kind as usize + Building::ALL.len() * state as usize
}

/// How hot what smoulders is, as far as it can be seen.
pub(crate) const KEEP_WARM: f32 = 0.22;
/// How much of a building has burnt when it begins to lean.
const LEANS: f32 = 0.72;

fn look(p: &Piece, tick: u64) -> Look {
    // The larger of the losses that each step takes.
    let step = |lost: f32, steps: [f32; 2]| steps.iter().filter(|s| lost >= **s).count() as u8;
    let parapet = match p.parapet.min(1.0 - 0.6 * p.burnt) {
        _ if p.burnt >= 1.0 => 5,
        v if v > 0.9 => 0,
        v if v > 0.7 => 1,
        v if v > 0.5 => 2,
        v if v > 0.25 => 3,
        _ => 4,
    };
    // Some stones stand for ever, and their strength is no number to divide by.
    let shot = if p.max_hp.is_finite() { step(1.0 - p.hp / p.max_hp, [0.25, 0.6]) } else { 0 };
    let has_roof = matches!(p.kind, PieceKind::Gate | PieceKind::Tower | PieceKind::Keep | PieceKind::Building(_));
    let burnt = if has_roof { step(p.burnt, [0.35, 0.7]) + u8::from(p.burnt >= 1.0) } else { 0 };
    let parapet = if p.has_parapet() { parapet } else { 0 };
    Look { stands: p.stands(), open: p.open_until > tick || p.hp <= 0.0, parapet, shot, burnt, ends: [false; 2] }
}

/// The same with what is around it.
fn look_at(c: &Castle, i: usize, tick: u64) -> Look {
    let p = &c.pieces[i];
    let mut look = look(p, tick);
    // What gives way stands as it is until it falls.
    look.stands = p.holds(c.height_of(p), tick);
    if look.stands {
        look.burnt = look.burnt.min(2);
    }
    if p.kind == PieceKind::Wall && !look.stands {
        let front = p.facing.dir();
        let (min, max) = p.cells.metres();
        let along = front.perp().abs().dot(max - min) * 0.5 + CASTLE_CELL * 0.5;
        look.ends = [-front.perp(), front.perp()].map(|way| {
            let q = (p.centre() + way * along) / CASTLE_CELL;
            let inside = q.x >= 0.0 && q.y >= 0.0;
            // Gates and towers have foundations of their own, which stay.
            let goes_on = |j: u16| c.pieces[j as usize].stands() || c.pieces[j as usize].kind != PieceKind::Wall;
            inside && c.piece_at(q.x as usize, q.y as usize).is_some_and(goes_on)
        });
    }
    look
}

impl Look {
    /// Of a wall's `n`th cell, whose `lot` is its own: the parapet's shape.
    fn parapet_of(self, lot: f32) -> usize {
        const WHOLE: usize = 0;
        const SHOT_THROUGH: usize = 1;
        const BURNT: usize = 2;
        const CHIPPED: usize = 3;
        match self.parapet {
            0 => WHOLE,
            1 => [WHOLE, CHIPPED][usize::from(lot < 0.5)],
            2 => CHIPPED,
            3 => [CHIPPED, SHOT_THROUGH][usize::from(lot < 0.5)],
            4 => SHOT_THROUGH,
            _ => BURNT,
        }
    }

    /// The same for the stones below, by height: whole, shot at, about to fall.
    fn stones_of(self, height: usize, lot: f32) -> usize {
        let worn = match self.shot {
            0 => 0,
            // Not every cell was struck.
            1 if lot > 0.7 => 0,
            1 => 1,
            _ if lot > 0.8 => 1,
            _ => 3,
        };
        let other = usize::from(worn > 0 && (lot * 10.0).fract() > 0.5);
        height + 3 * (worn + other)
    }

    fn gatehouse(self) -> usize {
        match (self.stands, self.open, self.burnt > 0) {
            // Nothing is left of its leaves that could stand open.
            (true, _, _) if self.burnt > 1 => 7,
            (_, true, true) => 6,
            (_, false, true) => 5,
            (false, _, false) => 4,
            (_, true, _) => 1,
            _ if self.shot > 0 => 3,
            _ => 0,
        }
    }

    /// Whether nothing but a ruin is left. A gate that was broken open stands.
    fn is_down(self, kind: PieceKind) -> bool {
        if kind == PieceKind::Gate {
            self.burnt == 3
        } else {
            !self.stands
        }
    }

    fn tower(self) -> usize {
        match (self.burnt, self.shot) {
            (0, _) if !self.stands => 5,
            _ if !self.stands => 1,
            (0, 0) => 0,
            (0, _) => 2,
            (1, _) => 3,
            _ => 4,
        }
    }

    /// Of a building. They are in the order of `STATES` in castle_yard.py.
    fn house(self) -> House {
        match (self.stands, self.burnt, self.shot) {
            (false, 0, _) => House::ShotDown,
            (false, ..) => House::BurntDown,
            (_, 2.., _) => House::BurntOut,
            (_, 1, _) => House::Burning,
            (_, _, 0) => House::Whole,
            _ => House::Shot,
        }
    }

    /// How much worse it looks than before, if it still stands.
    fn worse_than(self, before: Look) -> bool {
        self.stands && (self.shot > before.shot || self.burnt > before.burnt || self.parapet > before.parapet)
    }
}

/// The models of a piece, and which way each of them looks.
fn parts(c: &Castle, i: u16, tick: u64, cell: f32, scars: &Scars) -> Vec<Growth> {
    let p = &c.pieces[i as usize];
    let look = look_at(c, i as usize, tick);
    let shape = WALL_HEIGHTS.iter().position(|h| *h == p.wall).unwrap_or(0);
    let mut out = Vec::new();
    let mut add = |plant, shape: usize, at: Vec2, front: Vec2| {
        let seed = 0x6000_0000 + i as u32 * 16 + out.len() as u32;
        out.push(Growth { shape: Some(shape), ..Growth::new(plant, at, seed, 1.0).facing(front) });
    };
    let front = p.facing.dir();
    let middle = |(x, y): (usize, usize)| Vec2::new(x as f32 + 0.5, y as f32 + 0.5) * cell;
    // Low for what is worst off: where shots struck, if it is known.
    let lot = |(x, y): (usize, usize)| {
        let own = hash01((y * 1024 + x) as u32, 260);
        match scars.nearest(i, middle((x, y))) {
            Some(d) if d < cell => own * 0.45,
            Some(d) if d < 2.0 * cell => own,
            Some(_) => 0.82 + 0.18 * own,
            None => own,
        }
    };
    // The corner of the storey that it is at, and the turn of a model whose
    // outer sides are the north and the east.
    let quarter = {
        let out = p.centre() - c.storeys[p.tier as usize].cells.centre();
        match (out.x > 0.0, out.y > 0.0) {
            (true, true) => Vec2::Y,
            (false, true) => Vec2::NEG_X,
            (false, false) => Vec2::NEG_Y,
            (true, false) => Vec2::X,
        }
    };
    match p.kind {
        PieceKind::Wall => {
            let along = |at: Vec2| (at - p.centre()).dot(-front.perp());
            let end = p.cells.cells().map(|c| along(middle(c))).fold(0.0, f32::max) - 0.1;
            for (at, lot) in p.cells.cells().map(|c| (middle(c), lot(c))) {
                if look.stands {
                    add(Plant::StoneWall, look.stones_of(shape, lot), at, front);
                    add(Plant::Parapet, look.parapet_of(lot), at, front);
                } else {
                    let kind = match along(at) {
                        x if x >= end && look.ends[0] => 2,
                        x if x <= -end && look.ends[1] => 3,
                        _ => usize::from((lot * 10.0).fract() > 0.5),
                    };
                    add(Plant::Rubble, shape + 3 * kind, at, front);
                }
            }
        }
        PieceKind::Flank => p.cells.cells().for_each(|c| add(Plant::Parapet, look.parapet_of(lot(c)), middle(c), front)),
        PieceKind::Corner => add(Plant::StoneCorner, shape, p.centre(), quarter),
        PieceKind::Gate => {
            add(Plant::Ramp, shape, p.centre() + front * cell * 0.5, front);
            add(Plant::Gatehouse, if look.is_down(p.kind) { 2 } else { look.gatehouse() }, p.centre(), front);
        }
        PieceKind::Tower => add(Plant::Tower, look.tower(), p.centre(), quarter),
        PieceKind::Keep => {
            let great = usize::from(c.keep_is_great());
            let (plant, worn) = match (look.stands, look.burnt) {
                (true, 0) => (Plant::Tenshu, look.shot as usize),
                (true, burnt) => (Plant::Tenshu, 2 + burnt as usize),
                (false, burnt) => (Plant::TenshuRuin, usize::from(burnt == 0)),
            };
            add(plant, great + 2 * worn, p.centre(), front)
        }
        PieceKind::Barricade => {
            let hacked = if look.stands { 2 * usize::from(look.shot > 0) } else { 1 };
            p.cells.cells().map(middle).for_each(|at| add(Plant::Barricade, hacked, at, front));
        }
        PieceKind::Building(b) => add(Plant::House, house_shape(b, look.house()), p.centre(), front),
    }
    out
}

/// Where a part stands. All are made to stand on the ground of their storey.
fn stand(c: &Castle, piece: u16, g: &Growth) -> Transform {
    let height = c.storeys[c.pieces[piece as usize].tier as usize].height;
    Transform::from_xyz(g.at.x, height, -g.at.y).with_rotation(Quat::from_rotation_y(g.turn.unwrap_or(0.0)))
}

/// Something charred, 0 to 1, in which embers glow. The shader knows it by its
/// colour: it has no green and no blue.
pub(crate) fn hot_tint(burnt: f32, heat: f32) -> MeshTag {
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0) as u32;
    MeshTag::new(byte(heat) | byte(burnt) << 24)
}

fn blackened(p: &Piece, look: Look, plant: Plant, (flames, smoke): (f32, f32)) -> MeshTag {
    // On a wall only the parapet burns.
    let stones = matches!(plant, Plant::StoneWall | Plant::Rubble);
    let much = if stones { 0.35 } else { 1.0 };
    let heat = if stones { 0.0 } else { flames.max(KEEP_WARM * smoke) };
    // Those of bare frames and burnt ruins are painted black already.
    let painted = look.burnt > 1 || p.burnt >= 1.0;
    hot_tint(much * if painted { 0.30 } else { (p.burnt * 0.95 * 64.0).round() / 64.0 }, (heat * 32.0).round() / 32.0)
}

/// A building that is about to go leans and sinks a little, and shudders once it
/// gives way. `now` in ticks.
fn leaning(p: &Piece, i: usize, tf: Transform, now: f32) -> Transform {
    let late = if p.lands_at.is_some() { 1.15 + 0.12 * (now * 0.9).sin() * (now * 0.37).cos() } else { (p.burnt - LEANS) / (1.0 - LEANS) };
    if late <= 0.0 || p.burnt >= 1.0 && p.lands_at.is_none() {
        return tf;
    }
    let (much, sinks) = match p.kind {
        PieceKind::Tower => (0.065, 0.22),
        PieceKind::Gate => (0.035, 0.15),
        // It is large, and its stones don't move.
        PieceKind::Keep => (0.012, 0.0),
        PieceKind::Building(_) => (0.05, 0.25),
        _ => return tf,
    };
    let way = Vec2::from_angle(hash01(i as u32, 270) * std::f32::consts::TAU);
    let lean = Quat::from_axis_angle(Vec3::new(way.x, 0.0, way.y), much * late * late);
    Transform { translation: tf.translation - Vec3::Y * sinks * late * late, rotation: lean * tf.rotation, ..tf }
}

/// How a part of a piece comes down. Nothing for what is thrown about instead.
fn manner(c: &Castle, i: usize, plant: Plant, heat: f32) -> Option<Manner> {
    let p = &c.pieces[i];
    let r = |salt| hash01(i as u32, salt) * 2.0 - 1.0;
    let front = p.facing.dir();
    let out = Vec3::new(front.x, 0.0, -front.y);
    // What was shot from outside falls that way; fire doesn't care.
    let aside = Vec3::new(r(271), 0.0, r(272));
    let lean = |shot: f32, burnt: f32| if heat > 0.0 { aside * burnt } else { out * shot + aside * 0.15 };
    let plain = Manner { size: 1.7, floor: -99.0, foot: 0.0, lean: Vec3::ZERO, half: 4.0, high: 9.0, heat };
    Some(match plant {
        Plant::Tower => Manner { lean: lean(0.75, 0.45), half: 5.0, high: 10.0, ..plain },
        Plant::Gatehouse => Manner { lean: lean(0.3, 0.3), half: 6.0, ..plain },
        Plant::Tenshu => {
            let high = KEEP_HEIGHTS[usize::from(c.keep_is_great())];
            // It goes down on the stones that it stands on, which its ruin shows.
            Manner { size: 2.6, floor: KEEP_BASE, foot: KEEP_BASE, lean: lean(0.12, 0.16), half: high * 0.5, high, ..plain }
        }
        Plant::House => {
            let (min, max) = p.cells.metres();
            let high = p.building().map_or(5.0, |b| b.make().high);
            let half = (max - min).max_element() * 0.5;
            Manner { size: 1.5, floor: 0.5, lean: lean(0.3, 0.3), half, high, ..plain }
        }
        Plant::StoneWall => Manner { size: 1.3, foot: -p.wall, lean: out * 0.5, half: 2.5, high: p.wall, ..plain },
        _ => return None,
    })
}

/// Metres of stones under a keep, `BASE` in castle.py.
const KEEP_BASE: f32 = 3.0;

/// Puts up the castle, and changes what has been changed.
pub(crate) fn build(
    session: Res<BattleSession>,
    models: Res<NatureModels>,
    (ashes, clock): (Res<Ashes>, Res<SimClock>),
    mut commands: Commands,
    (mut fx, mut debris, mut scars): (ResMut<Effects>, ResMut<Debris>, ResMut<Scars>),
    (mut meshes, mut solids): (ResMut<Assets<Mesh>>, ResMut<Solids>),
    mut shown: Local<Vec<Look>>,
    mut standing: Query<(Entity, &Part, &Planted, &mut MeshTag, &mut Transform)>,
) {
    let b = &session.battle;
    let (Some(c), Some(material)) = (&b.terrain.castle, &models.castle) else { return };
    if standing.is_empty() || shown.len() != c.pieces.len() {
        shown.clear();
    }
    let all: Vec<Look> = (0..c.pieces.len()).map(|i| look_at(c, i, b.tick)).collect();
    // One model in a frame, before any of them falls.
    for (_, part, planted, ..) in &standing {
        let Some(how) = manner(c, part.0 as usize, planted.plant, 0.0) else { continue };
        if debris.prepare((&models, &mut solids, &mut meshes), (planted.plant, planted.shape), how) {
            break;
        }
    }
    for (e, part, planted, mut tag, mut tf) in &mut standing {
        let i = part.0 as usize;
        let p = &c.pieces[i];
        let fell = all[i].is_down(p.kind) && shown.get(i).is_some_and(|l| !l.is_down(p.kind));
        if fell {
            let heat = if p.burnt > 0.4 { 0.9 } else { 0.0 };
            if let Some(how) = manner(c, i, planted.plant, heat) {
                debris.bring_down(&mut commands, (&models, &mut solids, &mut meshes), (planted.plant, planted.shape), &tf, how);
            } else {
                let (min, max) = p.cells.metres();
                let wide = ((max - min) * 0.5).extend(0.4).xzy();
                let parapet = planted.plant == Plant::Parapet;
                let kinds: &[Shard] = if parapet { &[Shard::Plaster, Shard::Tiles, Shard::Boards] } else { &[Shard::Beam, Shard::Boards] };
                let at = tf.translation + Vec3::Y * 0.9;
                debris.throw(&mut commands, &models, (at, if parapet { Vec3::splat(1.2) } else { wide }), Vec3::Y * 1.5, 5, kinds, heat);
            }
        }
        if shown.get(i) != Some(&all[i]) {
            commands.entity(e).despawn();
        } else if (p.burnt > 0.0 || p.lands_at.is_some()) && planted.plant != Plant::Ramp {
            tag.set_if_neq(blackened(p, all[i], planted.plant, ashes.of(c, i)));
            if (p.burnt > LEANS || p.lands_at.is_some())
                && matches!(planted.plant, Plant::Tower | Plant::Gatehouse | Plant::Tenshu | Plant::House)
            {
                let (straight, _, _) = tf.rotation.to_euler(EulerRot::YXZ);
                let level = c.storeys[p.tier as usize].height;
                let upright = Transform::from_xyz(tf.translation.x, level, tf.translation.z).with_rotation(Quat::from_rotation_y(straight));
                tf.set_if_neq(leaning(p, i, upright, clock.alpha + b.tick as f32));
            }
        }
    }
    for (i, p) in c.pieces.iter().enumerate() {
        if shown.get(i) == Some(&all[i]) {
            continue;
        }
        if let Some(before) = shown.get(i).filter(|before| all[i].worse_than(**before)) {
            crumble(&mut commands, (&mut fx, &mut debris, &models), c, i as u32, all[i].burnt > before.burnt || p.fire > 0.3);
        }
        scars.again(i as u16);
        for g in parts(c, i as u16, b.tick, b.terrain.cell, &scars) {
            let planted = Planted::new(g.plant, g.shape.unwrap_or(0));
            commands.spawn((
                Mesh3d(models.mesh(&planted)),
                MeshMaterial3d(material.clone()),
                if p.burnt > 0.0 && g.plant != Plant::Ramp { blackened(p, all[i], g.plant, ashes.of(c, i)) } else { plain_tag(g.seed) },
                stand(c, i as u16, &g),
                planted,
                Part(i as u16),
                View3d,
                DespawnOnExit(AppState::Battle),
            ));
        }
    }
    *shown = all;
}

/// Dust where something came off a piece, which hides that its model changes,
/// and some of it on its way down; embers if its roof fell in.
fn crumble(commands: &mut Commands, (fx, debris, models): (&mut Effects, &mut Debris, &NatureModels), c: &Castle, piece: u32, burnt: bool) {
    let p = &c.pieces[piece as usize];
    let (min, max) = p.cells.metres();
    let (low, high, n) = match p.kind {
        PieceKind::Wall => (-0.7 * p.wall, 1.0, 6),
        PieceKind::Gate => (0.5, 7.5, 8),
        PieceKind::Tower => (2.5, 9.0, 8),
        PieceKind::Keep => (5.0, KEEP_HEIGHTS[usize::from(c.keep_is_great())] - 3.0, 20),
        PieceKind::Building(b) => (1.5, b.make().high, 8),
        _ => (0.2, 1.2, 3),
    };
    let top = c.storeys[p.tier as usize].height;
    let out = p.facing.dir();
    for k in 0..n {
        let r = |salt| hash01(k * 13 + piece * 89, salt);
        let up = r(261);
        // Down a wall's face, which leans back a cell.
        let ahead = if p.kind == PieceKind::Wall { 2.0 - CASTLE_CELL * up } else { 0.0 };
        let at = min + (max - min) * Vec2::new(r(262), r(263)) * if p.kind == PieceKind::Wall { out.perp().abs() } else { Vec2::ONE };
        let at = if p.kind == PieceKind::Wall { at + (max - min) * 0.5 * out.abs() + out * ahead } else { at };
        let at = Vec3::new(at.x, top + low + (high - low) * up, -at.y);
        let away = Vec3::new(r(264) - 0.5 + out.x * 0.4, 0.15, r(265) - 0.5 - out.y * 0.4) * 3.0;
        fx.puff(commands, at, PuffKind::Cloud, away);
        if burnt {
            fx.puff(commands, at, PuffKind::Ember, Vec3::Y * 3.5 + away);
        }
        let kinds: &[Shard] = match p.kind {
            PieceKind::Wall if up < 0.8 => &[Shard::Stone, Shard::Stone, Shard::Boulder],
            PieceKind::Wall | PieceKind::Flank => &[Shard::Plaster, Shard::Tiles],
            PieceKind::Barricade => &[Shard::Boards, Shard::Beam],
            _ => &[Shard::Tiles, Shard::Tiles, Shard::Plaster, Shard::Boards, Shard::Beam],
        };
        debris.throw(commands, models, (at, Vec3::splat(0.5)), away * 0.6 + Vec3::Y * 0.5, 3, kinds, if burnt { 0.8 } else { 0.0 });
    }
}

/// Neither dyed nor burnt.
pub(crate) fn plain_tag(seed: u32) -> MeshTag {
    let light = (118.0 + 20.0 * hash01(seed, 19)) as u32;
    MeshTag::new(light | light << 8 | light << 16)
}

fn thing(models: &NatureModels, plant: Plant, shape: usize, at: Transform) -> Option<impl Bundle> {
    let planted = Planted::new(plant, shape);
    let tag = plain_tag(shape as u32);
    let scene = (View3d, DespawnOnExit(AppState::Battle));
    Some((Mesh3d(models.mesh(&planted)), MeshMaterial3d(models.castle.clone()?), tag, at, planted, scene))
}

/// Ladders go up from the foot of the wall, and come down with it.
pub(crate) fn ladders(
    session: Res<BattleSession>,
    clock: Res<SimClock>,
    models: Res<NatureModels>,
    mut commands: Commands,
    mut q: Query<(Entity, &LadderPart, &mut Transform)>,
) {
    let b = &session.battle;
    let Some(c) = &b.terrain.castle else { return };
    let place = |l: &Ladder| {
        let p = &c.pieces[c.piece_at(l.cell.0, l.cell.1)? as usize];
        let left = l.ready.saturating_sub(b.tick) as f32 * DT - clock.alpha * DT;
        let up = 1.0 - (left / RAISING).clamp(0.0, 1.0);
        let out = p.facing.dir();
        let at = b.terrain.cell_center(l.cell.0, l.cell.1);
        let turn = Quat::from_rotation_y((-out.x).atan2(out.y));
        let top = Vec3::new(at.x, c.storeys[p.tier as usize].height, -at.y);
        // It turns about its foot, which the men hold.
        let foot = Vec3::new(0.0, -p.wall, -2.35);
        let lean = Quat::from_rotation_x(-(1.0 - up * up) * 1.35);
        let shape = WALL_HEIGHTS.iter().position(|h| *h == p.wall)?;
        Some((shape, Transform { translation: top + turn * (foot - lean * foot), rotation: turn * lean, scale: Vec3::ONE }))
    };
    let mut have = Vec::new();
    for (e, part, mut tf) in &mut q {
        match c.ladders.iter().find(|l| l.cell == part.0).and_then(place) {
            Some((_, at)) => {
                tf.set_if_neq(at);
                have.push(part.0);
            }
            None => commands.entity(e).despawn(),
        }
    }
    for l in c.ladders.iter().filter(|l| !have.contains(&l.cell)) {
        let bundle = place(l).and_then(|(shape, at)| thing(&models, Plant::Ladder, shape, at));
        if let Some(bundle) = bundle {
            commands.spawn((bundle, LadderPart(l.cell)));
        }
    }
}

/// How far a mangonel's arm has turned from level, `t` seconds after its shot.
fn arm_at(t: f32, reload: f32) -> f32 {
    const DOWN: f32 = 0.42;
    const UP: f32 = -1.15;
    if t < 0.22 {
        DOWN + (UP - DOWN) * (t / 0.22).powi(2)
    } else {
        // It swings out, and is hauled down again.
        let swing = UP + 0.35 * (-(t - 0.22) * 1.6).exp() * ((t - 0.22) * 5.0).sin();
        let hauled = ((t - 3.0) / (reload * 0.5).max(1.0)).clamp(0.0, 1.0);
        swing + (DOWN - swing) * hauled * hauled * (3.0 - 2.0 * hauled)
    }
}

/// The engines go where their crews go, and stay where those left them.
pub(crate) fn engines(
    session: Res<BattleSession>,
    clock: Res<SimClock>,
    time: Res<Time>,
    models: Res<NatureModels>,
    mut commands: Commands,
    mut q: Query<(Entity, &EnginePart, &mut Transform, &mut Visibility), Without<RamPart>>,
    mut rams: Query<(Entity, &RamPart, &mut Transform), Without<EnginePart>>,
) {
    let b = &session.battle;
    let t = &session.land.shape;
    let place = |u: &Unit, k: usize, arm: bool| {
        let e = b.def_of(u.id).engine.as_ref()?;
        let g = &u.engines[k];
        let at = engine_place(u, k);
        let ahead = Vec3::new(u.facing.x, 0.0, -u.facing.y);
        let since = g.fired + clock.alpha * DT;
        let recoil = if e.kind == EngineKind::Cannon { 0.9 * (-since * 1.4).exp() * (since / 0.08).min(1.0) } else { 0.0 };
        let turn = Transform::IDENTITY.looking_to(ahead, Vec3::Y).rotation;
        // On a slope it stands as the ground does.
        let at3 = |d: Vec2| w3(t, t.clamp_inside(at + d), 0.0);
        let along = at3(u.facing * 1.6) - at3(-u.facing * 1.6);
        let pitch = Quat::from_rotation_x((along.y / 3.2).atan());
        let tf = Transform::from_translation(at3(Vec2::ZERO) - ahead * recoil).with_rotation(turn * pitch);
        Some(if arm { tf * Transform::from_xyz(0.0, PIVOT, 0.0).with_rotation(Quat::from_rotation_x(arm_at(since, e.reload))) } else { tf })
    };
    let mut any = false;
    for (_, part, mut tf, mut vis) in &mut q {
        any = true;
        let u = &b.units[part.unit as usize];
        let Some(want) = place(u, part.k, part.arm) else { continue };
        // The crew's middle jumps about; what it pushes doesn't.
        let near = tf.translation.distance(want.translation) < 12.0;
        let ease = if near { 1.0 - (-6.0 * time.delta_secs() * clock.speed.max(1.0)).exp() } else { 1.0 };
        if u.marching || !near || tf.translation.distance(want.translation) > 0.02 || tf.rotation.angle_between(want.rotation) > 0.003 {
            let quick = part.arm || b.def_of(u.id).engine.as_ref().is_some_and(|e| e.kind == EngineKind::Cannon) && !u.marching;
            let ease = if quick && near { ease.max(0.6) } else { ease };
            tf.translation = tf.translation.lerp(want.translation, ease);
            tf.rotation = tf.rotation.slerp(want.rotation, ease);
        }
        if !(session.unit_visible(u.id) || u.alive == 0) {
            vis.set_if_neq(Visibility::Hidden);
        } else if *vis == Visibility::Hidden {
            *vis = Visibility::Inherited;
        }
    }
    if !any {
        for u in &b.units {
            let Some(kind) = b.def_of(u.id).engine.as_ref().map(|e| e.kind) else { continue };
            for k in 0..u.engines.len() {
                let parts: &[(Plant, usize, bool)] = match kind {
                    EngineKind::Cannon => &[(Plant::Cannon, 0, false)],
                    EngineKind::Mangonel => &[(Plant::Mangonel, 0, false), (Plant::Mangonel, 1, true)],
                };
                for &(plant, shape, arm) in parts {
                    if let Some(bundle) = place(u, k, arm).and_then(|at| thing(&models, plant, shape, at)) {
                        commands.spawn((bundle, EnginePart { unit: u.id, k, arm }));
                    }
                }
            }
        }
    }

    // A company at a gate has a ram with it.
    let ramming = |u: &Unit| {
        let Order::Assault { piece, .. } = u.order else { return None };
        let p = &b.terrain.castle.as_ref()?.pieces[piece as usize];
        let close = p.kind == PieceKind::Gate && p.stands() && u.alive > 0 && b.def_of(u.id).engine.is_none();
        let front = p.facing.dir();
        let place = p.centre() + front * 4.6;
        let there = close && !u.marching && u.anchor.distance(place) < 4.0 && b.terrain.level_at(u.centroid) <= p.tier;
        there.then(|| {
            let swing = 0.55 * (1.0 - ((b.time_s() + clock.alpha * DT) * 2.6).sin().max(-0.6));
            let slope = Quat::from_rotation_x((RAMP_SLOPE).atan());
            let at = w3(t, place, 0.0) + Vec3::new(front.x, 0.0, -front.y) * swing;
            let turn = Transform::IDENTITY.looking_to(Vec3::new(-front.x, 0.0, front.y), Vec3::Y).rotation;
            Transform::from_translation(at).with_rotation(turn * slope)
        })
    };
    let mut have = Vec::new();
    for (e, part, mut tf) in &mut rams {
        match ramming(&b.units[part.0 as usize]) {
            Some(at) => {
                *tf = at;
                have.push(part.0);
            }
            None => commands.entity(e).despawn(),
        }
    }
    for u in b.units.iter().filter(|u| !have.contains(&u.id)) {
        if let Some(bundle) = ramming(u).and_then(|at| thing(&models, Plant::Ram, 0, at)) {
            commands.spawn((bundle, RamPart(u.id)));
        }
    }
}

/// What a ramp rises for each metre.
const RAMP_SLOPE: f32 = 0.5;

/// Balls and stones in flight. The stones burn.
pub(crate) fn shots(
    session: Res<BattleSession>,
    clock: Res<SimClock>,
    mut commands: Commands,
    mut fx: ResMut<Effects>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut assets: Local<Option<(Handle<Mesh>, Handle<StandardMaterial>)>>,
    mut wait: Local<f32>,
    time: Res<Time>,
    mut q: Query<(&ShotPart, &mut Transform, &mut Visibility)>,
) {
    let b = &session.battle;
    let have = q.iter().len();
    if have < b.shots.len() {
        let (mesh, material) = assets.get_or_insert_with(|| {
            let ball = Sphere::new(1.0).mesh().ico(2).expect("few enough triangles");
            let black = StandardMaterial { base_color: Color::srgb(0.10, 0.10, 0.11), perceptual_roughness: 0.6, ..default() };
            (meshes.add(ball), materials.add(black))
        });
        for i in have..b.shots.len() {
            let scene = (View3d, DespawnOnExit(AppState::Battle));
            commands.spawn((
                Mesh3d(mesh.clone()),
                MeshMaterial3d(material.clone()),
                Transform::default(),
                Visibility::Hidden,
                ShotPart(i),
                scene,
            ));
        }
    }
    *wait -= if clock.paused { 0.0 } else { time.delta_secs() * clock.speed };
    let trail = *wait <= 0.0;
    if trail {
        *wait = 0.05;
    }
    for (part, mut tf, mut vis) in &mut q {
        let Some(s) = b.shots.get(part.0) else {
            vis.set_if_neq(Visibility::Hidden);
            continue;
        };
        vis.set_if_neq(Visibility::Inherited);
        let p = s.pos + s.vel * (clock.alpha - 1.0) * DT;
        let at = Vec3::new(p.x, p.z, -p.y);
        *tf = Transform::from_translation(at).with_scale(Vec3::splat(if s.kind == EngineKind::Cannon { 0.13 } else { 0.30 }));
        if trail && s.kind == EngineKind::Mangonel {
            fx.puff(&mut commands, at, PuffKind::Flash, Vec3::ZERO);
            fx.puff(&mut commands, at, PuffKind::Smoke, Vec3::ZERO);
        }
    }
}

/// Smoke and flashes of the guns, and dust of what they hit and what falls.
pub(crate) fn blasts(
    session: Res<BattleSession>,
    models: Res<NatureModels>,
    mut commands: Commands,
    (mut fx, mut debris): (ResMut<Effects>, ResMut<Debris>),
) {
    let b = &session.battle;
    let t = &session.land.shape;
    for e in &session.frame_events {
        match *e {
            BattleEvent::EngineFired { pos, unit } => {
                let u = &b.units[unit as usize];
                let cannon = b.def_of(unit).engine.as_ref().is_some_and(|e| e.kind == EngineKind::Cannon);
                if !cannon || !session.unit_visible(unit) {
                    continue;
                }
                let ahead = Vec3::new(u.facing.x, 0.05, -u.facing.y);
                let muzzle = w3(t, pos, 1.25) + ahead * 2.0;
                fx.flash(muzzle);
                for k in 0..4 {
                    let r = |salt| hash01(k * 7 + b.tick as u32, salt) - 0.5;
                    let spread = Vec3::new(r(6), r(7), r(8));
                    fx.puff(&mut commands, muzzle + ahead * k as f32 * 0.6, PuffKind::Flash, ahead * 3.0);
                    fx.puff(
                        &mut commands,
                        muzzle + ahead * (0.5 + k as f32),
                        PuffKind::Smoke,
                        ahead * (3.0 + 2.0 * k as f32) + spread * 2.0,
                    );
                    fx.puff(&mut commands, muzzle + ahead * (1.0 + 1.4 * k as f32) + spread, PuffKind::Bank, ahead * 2.5);
                }
            }
            BattleEvent::EngineHit { pos, piece, z, .. } => {
                // On a wall it is wherever it struck, not on the ground below.
                let low = w3(t, pos, 0.6);
                let at = if piece.is_some() { low.with_y(z.max(low.y)) } else { low };
                for k in 0..5 {
                    let r = |salt| hash01(k * 5 + b.tick as u32, salt) - 0.5;
                    let away = Vec3::new(r(11), 0.5, r(12)) * 5.0;
                    fx.puff(&mut commands, at + away * 0.15, PuffKind::Kick, away);
                    if k < 2 || piece.is_some() {
                        fx.puff(&mut commands, at + away * 0.3, PuffKind::Cloud, away * 0.5);
                    }
                }
            }
            BattleEvent::Explosion { pos } => {
                let at = w3(t, pos, 1.5);
                fx.flash(at + Vec3::Y * 2.0);
                for k in 0..46 {
                    let r = |salt| hash01(k * 13 + b.tick as u32, salt);
                    let out = Quat::from_rotation_y(r(21) * std::f32::consts::TAU) * Vec3::X;
                    let away = out * (4.0 + 15.0 * r(22)) + Vec3::Y * (3.0 + 13.0 * r(23));
                    let (kind, big) = match k % 5 {
                        0 | 1 => (PuffKind::Flash, 7.0),
                        2 => (PuffKind::Bank, 3.5),
                        3 => (PuffKind::Soot, 2.5),
                        _ => (PuffKind::Kick, 3.0),
                    };
                    fx.sized_puff(&mut commands, at + away * 0.25, kind, away, big * (0.6 + 0.6 * r(24)));
                    fx.puff(&mut commands, at + away * 0.3, PuffKind::Ember, away * 1.5);
                }
                let kinds = [Shard::Beam, Shard::Boards, Shard::Tiles, Shard::Plaster];
                debris.throw(&mut commands, &models, (at, Vec3::new(3.0, 1.5, 3.0)), Vec3::Y * 11.0, 60, &kinds, 0.9);
            }
            BattleEvent::PieceGivesWay { piece, burnt } => {
                let Some(c) = &b.terrain.castle else { continue };
                // Dust and plaster come out of its joints first.
                crumble(&mut commands, (&mut fx, &mut debris, &models), c, piece as u32, burnt);
            }
            BattleEvent::PieceFell { piece, burnt } => {
                let Some(c) = &b.terrain.castle else { continue };
                let p = &c.pieces[piece as usize];
                let high = p.wall.max(4.0);
                let n = if p.kind == PieceKind::Keep { 48 } else { 18 };
                if matches!(p.kind, PieceKind::Tower | PieceKind::Keep | PieceKind::Building(_)) {
                    // A wall of dust rolls away from it along the ground.
                    let (half, wide) = (p.cells.metres().1 - p.centre(), c.height_of(p).min(14.0));
                    for k in 0..n {
                        let turn = (k as f32 + hash01(k, 281)) / n as f32 * std::f32::consts::TAU;
                        let way = Vec2::from_angle(turn);
                        let at = w3(t, t.clamp_inside(p.centre() + way * half * 1.1), 0.8);
                        let away = Vec3::new(way.x, 0.10, -way.y) * (0.5 + 0.35 * hash01(k, 282)) * wide;
                        fx.sized_puff(&mut commands, at, if k % 3 == 0 { PuffKind::Bank } else { PuffKind::Cloud }, away, 1.9);
                    }
                }
                let (min, max) = p.cells.metres();
                for k in 0..n {
                    let r = |salt| hash01(k * 11 + piece as u32 * 97, salt);
                    let at = Vec2::new(min.x + (max.x - min.x) * r(1), min.y + (max.y - min.y) * r(2)) + p.facing.dir() * 3.0 * r(3);
                    let at = w3(t, t.clamp_inside(at), high * 0.6 * r(4));
                    let away = Vec3::new(r(5) - 0.5, 0.25 + 0.4 * r(6), r(7) - 0.5) * 6.0;
                    fx.puff(&mut commands, at, if k % 4 == 0 { PuffKind::Bank } else { PuffKind::Cloud }, away);
                    if burnt && k % 2 == 0 {
                        fx.puff(&mut commands, at + Vec3::Y * 2.0, PuffKind::Ember, Vec3::Y * 4.0 + away);
                    }
                }
            }
            _ => {}
        }
    }
}

/// A piece on the map.
#[derive(Component)]
pub(crate) struct Sign(u16);

/// What the map shows of a piece: its colour says what has become of it.
fn sign(p: &Piece, tick: u64) -> Color {
    let c = match p.kind {
        PieceKind::Wall if !p.stands() => Color::srgb(0.52, 0.47, 0.40),
        PieceKind::Wall | PieceKind::Flank if p.parapet <= 0.0 => Color::srgb(0.42, 0.40, 0.37),
        PieceKind::Wall => Color::srgb(0.50, 0.47, 0.42).mix(&Color::srgb(0.88, 0.87, 0.82), p.hp / p.max_hp),
        PieceKind::Flank => Color::srgb(0.88, 0.87, 0.82),
        PieceKind::Corner => Color::srgb(0.40, 0.39, 0.38),
        PieceKind::Gate if !p.stands() => Color::srgb(0.62, 0.55, 0.42),
        PieceKind::Gate if p.open_until > tick => Color::srgb(0.72, 0.55, 0.30),
        PieceKind::Gate => Color::srgb(0.38, 0.22, 0.12),
        PieceKind::Tower if p.stands() => Color::srgb(0.25, 0.28, 0.33),
        PieceKind::Keep if p.stands() => Color::srgb(0.20, 0.23, 0.29),
        PieceKind::Barricade if p.stands() => Color::srgb(0.45, 0.33, 0.17),
        PieceKind::Building(b) if p.stands() => match b {
            Building::Storehouse => Color::srgb(0.80, 0.79, 0.74),
            Building::Powder => Color::srgb(0.62, 0.20, 0.14),
            _ => Color::srgb(0.36, 0.33, 0.30),
        },
        _ => Color::srgb(0.16, 0.13, 0.11),
    };
    c.mix(&Color::srgb(1.0, 0.42, 0.06), p.fire * 0.85)
}

/// The castle, the ladders and the engines on the map.
pub(crate) fn map_2d(
    session: Res<BattleSession>,
    clock: Res<SimClock>,
    mut commands: Commands,
    mut g: Gizmos,
    mut q: Query<(&Sign, &mut Sprite)>,
) {
    let b = &session.battle;
    for (at, mut sprite) in &mut q {
        if let Some(p) = b.terrain.castle.as_ref().and_then(|c| c.pieces.get(at.0 as usize)) {
            let color = sign(p, b.tick);
            if sprite.color != color {
                sprite.color = color;
            }
        }
    }
    if let Some(c) = b.terrain.castle.as_ref().filter(|_| q.is_empty()) {
        for (i, p) in c.pieces.iter().enumerate() {
            let (min, max) = p.cells.metres();
            // Of a wall only the parapet: on the stones below it men climb.
            let out = p.facing.dir();
            let (mid, size) = match p.kind {
                PieceKind::Wall | PieceKind::Flank => {
                    let along = Vec2::new(out.y.abs(), out.x.abs());
                    ((min + max) * 0.5 - out * 1.3, (max - min) * along + out.abs() * 1.4)
                }
                PieceKind::Keep => ((min + max) * 0.5, (max - min) * 0.86),
                PieceKind::Building(_) => ((min + max) * 0.5, max - min - 1.0),
                _ => ((min + max) * 0.5, max - min),
            };
            commands.spawn((
                Sprite { color: sign(p, b.tick), custom_size: Some(size), ..default() },
                Transform::from_translation(mid.extend(0.5)),
                Sign(i as u16),
                crate::render2d::View2d,
                DespawnOnExit(AppState::Battle),
            ));
        }
    }
    if let Some(c) = &b.terrain.castle {
        for l in c.ladders.iter().filter(|l| l.ready <= b.tick) {
            let at = b.terrain.cell_center(l.cell.0, l.cell.1);
            let Some(out) = c.piece_at(l.cell.0, l.cell.1).map(|p| c.pieces[p as usize].facing.dir()) else { continue };
            for side in [-0.6, 0.6] {
                let a = at + out.perp() * side;
                g.line_2d(a + out * 2.3, a - out * 2.0, Color::srgb(0.95, 0.82, 0.45));
            }
        }
    }
    for u in b.units.iter().filter(|u| !u.engines.is_empty() && (u.alive == 0 || session.unit_visible(u.id))) {
        for k in 0..u.engines.len() {
            let at = engine_place(u, k);
            let turn = Rot2::radians(u.facing.y.atan2(u.facing.x) - std::f32::consts::FRAC_PI_2);
            g.rect_2d(Isometry2d::new(at, turn), Vec2::new(1.8, 3.6), Color::srgb(0.12, 0.10, 0.08));
            g.line_2d(at, at + u.facing * 3.0, Color::srgb(0.12, 0.10, 0.08));
        }
    }
    for s in &b.shots {
        let p = s.pos + s.vel * (clock.alpha - 1.0) * DT;
        g.circle_2d(Isometry2d::from_translation(p.truncate()), 0.8, Color::srgb(1.0, 0.5, 0.1));
    }
}

/// How high what stands at a point reaches above the ground, for the cursor.
pub(crate) fn overhead(b: &Battle, p: Vec2) -> f32 {
    let Some(c) = &b.terrain.castle else { return 0.0 };
    let Some(piece) = b.terrain.piece_at(p).map(|i| &c.pieces[i as usize]) else { return 0.0 };
    match piece.kind {
        _ if !piece.stands() || !piece.cells.has((p.x / CASTLE_CELL) as usize, (p.y / CASTLE_CELL) as usize) => 0.0,
        PieceKind::Gate => GATE_HEIGHT,
        PieceKind::Tower => 7.0,
        PieceKind::Keep => 14.0,
        PieceKind::Building(b) => 0.7 * b.make().high,
        _ => 0.0,
    }
}

/// Which way a man on a wall's face looks, and how far he keeps from it.
pub(crate) fn at_the_face(t: &Terrain, p: Vec2) -> Option<(Vec2, f32)> {
    let up = t.climbed(p)?;
    Some((t.slope_of_cell(p).try_normalize()?, up))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn castle(stem: &str) -> Terrain {
        let maps = content::load_maps(&content::find_assets_dir());
        maps.into_iter().find(|(s, _)| s == stem).expect(stem).1.build()
    }

    #[test]
    fn every_piece_has_models_that_exist() {
        for stem in ["castle_hill_fort", "castle_fushimi", "castle_great"] {
            let mut t = castle(stem);
            let c = t.castle.as_mut().unwrap();
            for worn in 0..=20 {
                let left = 1.0 - worn as f32 / 20.0;
                for i in 0..c.pieces.len() {
                    // Every other one burns, too.
                    let p = &mut c.pieces[i];
                    p.hp = if left > 0.0 { p.max_hp * left } else { 0.0 };
                    p.parapet = left;
                    p.burnt = if i % 2 == 0 || left == 0.0 { 1.0 - left } else { 0.0 };
                    // At once, and while it gives way.
                    for lands_at in [None, Some(200)] {
                        c.pieces[i].lands_at = lands_at;
                        let all = parts(c, i as u16, 0, CASTLE_CELL, &Scars::default());
                        assert!(!all.is_empty(), "{:?}", c.pieces[i]);
                        assert!(all.iter().all(|g| g.shape.unwrap() < g.plant.shapes()), "{all:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn pieces_only_ever_look_worse() {
        let mut t = castle("castle_fushimi");
        let c = t.castle.as_mut().unwrap();
        for i in 0..c.pieces.len() {
            let whole = c.pieces[i].clone();
            assert_eq!(look(&whole, 0), Look { stands: true, ..default() }, "{whole:?}");
            for fire in [false, true] {
                let mut before = look(&whole, 0);
                let mut seen = 1;
                for k in 1..100 {
                    let lost = k as f32 / 100.0;
                    let p = &mut c.pieces[i];
                    if fire {
                        p.burnt = lost;
                    } else {
                        (p.hp, p.parapet) = (p.max_hp * (1.0 - lost), 1.0 - lost);
                    }
                    let now = look(p, 0);
                    assert!(now.stands && now.shot >= before.shot && now.burnt >= before.burnt && now.parapet >= before.parapet);
                    seen += usize::from(now != before);
                    before = now;
                }
                c.pieces[i] = whole.clone();
                let shows = match whole.kind {
                    PieceKind::Corner => false,
                    PieceKind::Barricade => !fire,
                    _ => true,
                };
                assert_eq!(seen > 1, shows, "{:?}, fire: {fire}", whole.kind);
            }
        }
    }

    #[test]
    fn a_mangonel_throws_at_once_and_is_hauled_down_in_time() {
        assert!(arm_at(0.0, 20.0) > 0.4 && arm_at(0.22, 20.0) < -1.1);
        assert!((arm_at(20.0, 20.0) - arm_at(0.0, 20.0)).abs() < 0.01);
        assert!(arm_at(0.3, 20.0).abs() < 1.6 && arm_at(1.0, 20.0).abs() < 1.6);
    }
}
