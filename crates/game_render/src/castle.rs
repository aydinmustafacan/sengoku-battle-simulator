//! Castles and siege engines: walls, gates and towers as the battle leaves
//! them, their fires, what the engines throw and what it does.
//!
//! The parts are plants to `nature.rs`, which gives them their levels of
//! detail, but have a material of their own, see `castle_material.rs`; this file only says which stand where.
use crate::effects::{Effects, Fire, Flame};
use crate::nature::{burnt_tint, Growth, NatureModels, Plant, Planted};
use crate::render3d::w3;
use crate::smoke::{puff_tag, PuffKind, SmokeMaterial};
use crate::stage::{hash01, View3d};
use bevy::light::NotShadowCaster;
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
pub(crate) struct Part(u16);

/// A flame on a piece: its size when the fire is at its height, where it stands
/// and how far the fire must have spread to reach it.
#[derive(Component)]
pub(crate) struct PieceFire {
    piece: u16,
    size: Vec2,
    at: Vec3,
    late: f32,
}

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
    shot: u8,
    burnt: u8,
}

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
    let has_roof = matches!(p.kind, PieceKind::Gate | PieceKind::Tower | PieceKind::Keep);
    let burnt = if has_roof { step(p.burnt, [0.35, 0.7]) } else { 0 };
    let parapet = if p.has_parapet() { parapet } else { 0 };
    Look { stands: p.stands(), open: p.open_until > tick || p.hp <= 0.0, parapet, shot, burnt }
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
            (_, true, true) => 6,
            (_, false, true) => 5,
            (false, _, false) => 4,
            (_, true, _) => 1,
            _ if self.shot > 0 => 3,
            _ => 0,
        }
    }

    fn tower(self) -> usize {
        match (self.burnt, self.shot) {
            _ if !self.stands => 1,
            (0, 0) => 0,
            (0, _) => 2,
            _ => 3,
        }
    }

    /// How much worse it looks than before, if it still stands.
    fn worse_than(self, before: Look) -> bool {
        self.stands && (self.shot > before.shot || self.burnt > before.burnt || self.parapet > before.parapet)
    }
}

/// The models of a piece, and which way each of them looks.
fn parts(c: &Castle, i: u16, tick: u64, cell: f32) -> Vec<Growth> {
    let p = &c.pieces[i as usize];
    let look = look(p, tick);
    let shape = WALL_HEIGHTS.iter().position(|h| *h == p.wall).unwrap_or(0);
    let mut out = Vec::new();
    let mut add = |plant, shape: usize, at: Vec2, front: Vec2| {
        let seed = 0x6000_0000 + i as u32 * 16 + out.len() as u32;
        out.push(Growth { shape: Some(shape), ..Growth::new(plant, at, seed, 1.0).facing(front) });
    };
    let front = p.facing.dir();
    let middle = |(x, y): (usize, usize)| Vec2::new(x as f32 + 0.5, y as f32 + 0.5) * cell;
    let lot = |(x, y): (usize, usize)| hash01((y * 1024 + x) as u32, 260);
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
            for (at, lot) in p.cells.cells().map(|c| (middle(c), lot(c))) {
                if look.stands {
                    add(Plant::StoneWall, look.stones_of(shape, lot), at, front);
                    add(Plant::Parapet, look.parapet_of(lot), at, front);
                } else {
                    add(Plant::Rubble, shape, at, front);
                }
            }
        }
        PieceKind::Flank => p.cells.cells().for_each(|c| add(Plant::Parapet, look.parapet_of(lot(c)), middle(c), front)),
        PieceKind::Corner => add(Plant::StoneCorner, shape, p.centre(), quarter),
        PieceKind::Gate => {
            add(Plant::Ramp, shape, p.centre() + front * cell * 0.5, front);
            add(Plant::Gatehouse, if p.burnt >= 1.0 { 2 } else { look.gatehouse() }, p.centre(), front);
        }
        PieceKind::Tower => add(Plant::Tower, look.tower(), p.centre(), quarter),
        PieceKind::Keep => {
            let great = usize::from(c.keep_is_great());
            let (plant, worn) = if look.stands { (Plant::Tenshu, look.shot.max(look.burnt)) } else { (Plant::TenshuRuin, 0) };
            add(plant, great + 2 * worn as usize, p.centre(), front)
        }
        PieceKind::Barricade => {
            let hacked = if look.stands { 2 * usize::from(look.shot > 0) } else { 1 };
            p.cells.cells().map(middle).for_each(|at| add(Plant::Barricade, hacked, at, front));
        }
    }
    out
}

/// Where a part stands. All are made to stand on the ground of their storey.
fn stand(c: &Castle, piece: u16, g: &Growth) -> Transform {
    let height = c.storeys[c.pieces[piece as usize].tier as usize].height;
    Transform::from_xyz(g.at.x, height, -g.at.y).with_rotation(Quat::from_rotation_y(g.turn.unwrap_or(0.0)))
}

fn blackened(p: &Piece, plant: Plant) -> MeshTag {
    // On a wall only the parapet burns.
    let much = if plant == Plant::StoneWall { 0.35 } else { 1.0 };
    // The burnt models are painted black already.
    burnt_tint(much * if p.burnt >= 1.0 { 0.35 } else { (p.burnt * 0.9 * 32.0).round() / 32.0 })
}

/// Puts up the castle, and changes what has been changed.
pub(crate) fn build(
    session: Res<BattleSession>,
    models: Res<NatureModels>,
    mut commands: Commands,
    mut fx: ResMut<Effects>,
    mut shown: Local<Vec<Look>>,
    mut standing: Query<(Entity, &Part, &Planted, &mut MeshTag)>,
) {
    let b = &session.battle;
    let (Some(c), Some(material)) = (&b.terrain.castle, &models.castle) else { return };
    if standing.is_empty() || shown.len() != c.pieces.len() {
        shown.clear();
    }
    let all: Vec<Look> = c.pieces.iter().map(|p| look(p, b.tick)).collect();
    for (e, part, planted, mut tag) in &mut standing {
        let i = part.0 as usize;
        if shown.get(i) != Some(&all[i]) {
            commands.entity(e).despawn();
        } else if c.pieces[i].burnt > 0.0 {
            tag.set_if_neq(blackened(&c.pieces[i], planted.plant));
        }
    }
    for (i, p) in c.pieces.iter().enumerate() {
        if shown.get(i) == Some(&all[i]) {
            continue;
        }
        if shown.get(i).is_some_and(|before| all[i].worse_than(*before)) {
            crumble(&mut commands, &mut fx, c, i as u32, all[i].burnt > shown[i].burnt);
        }
        for g in parts(c, i as u16, b.tick, b.terrain.cell) {
            let planted = Planted::new(g.plant, g.shape.unwrap_or(0));
            commands.spawn((
                Mesh3d(models.mesh(&planted)),
                MeshMaterial3d(material.clone()),
                if p.burnt > 0.0 { blackened(p, g.plant) } else { plain(&g) },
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

/// Dust where something came off a piece, which hides that its model changes;
/// embers if its roof fell in.
fn crumble(commands: &mut Commands, fx: &mut Effects, c: &Castle, piece: u32, burnt: bool) {
    let p = &c.pieces[piece as usize];
    let (min, max) = p.cells.metres();
    let (low, high, n) = match p.kind {
        PieceKind::Wall => (-0.7 * p.wall, 1.0, 6),
        PieceKind::Gate => (0.5, 7.5, 8),
        PieceKind::Tower => (2.5, 9.0, 8),
        PieceKind::Keep => (5.0, KEEP_HEIGHTS[usize::from(c.keep_is_great())] - 3.0, 20),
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
    }
}

/// Neither dyed nor burnt.
fn plain(g: &Growth) -> MeshTag {
    let light = (118.0 + 20.0 * hash01(g.seed, 19)) as u32;
    MeshTag::new(light | light << 8 | light << 16)
}

fn thing(models: &NatureModels, plant: Plant, shape: usize, at: Transform) -> Option<impl Bundle> {
    let planted = Planted::new(plant, shape);
    let tag = plain(&Growth::new(plant, Vec2::ZERO, shape as u32, 1.0));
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
pub(crate) fn blasts(session: Res<BattleSession>, mut commands: Commands, mut fx: ResMut<Effects>) {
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
            BattleEvent::EngineHit { pos, piece } => {
                let at = w3(t, pos, 0.6);
                for k in 0..5 {
                    let r = |salt| hash01(k * 5 + b.tick as u32, salt) - 0.5;
                    let away = Vec3::new(r(11), 0.5, r(12)) * 5.0;
                    fx.puff(&mut commands, at + away * 0.15, PuffKind::Kick, away);
                    if k < 2 || piece.is_some() {
                        fx.puff(&mut commands, at + away * 0.3, PuffKind::Cloud, away * 0.5);
                    }
                }
            }
            BattleEvent::PieceFell { piece, burnt } => {
                let Some(c) = &b.terrain.castle else { continue };
                let p = &c.pieces[piece as usize];
                let high = p.wall.max(4.0);
                let n = if p.kind == PieceKind::Keep { 48 } else { 18 };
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

/// Where flames may stand on a piece, from the middle of it, with the storey's
/// ground as 0: along its front, above the ground, and towards its front.
fn flames(p: &Piece, great: bool, k: u32, seed: u32) -> (Vec3, Vec2) {
    let r = |salt| hash01(seed + k, salt);
    let long = (p.cells.x1 - p.cells.x0).max(p.cells.y1 - p.cells.y0) as f32 * CASTLE_CELL;
    let along = (r(240) - 0.5) * long;
    let size = Vec2::new(1.0 + 0.8 * r(241), 1.4 + 1.5 * r(242));
    match p.kind {
        PieceKind::Gate => (Vec3::new(along * 1.05, 0.5 + 7.6 * r(243), (r(244) - 0.3) * 4.0), size * 1.15),
        PieceKind::Tower => (Vec3::new(along, 0.5 + 8.6 * r(243), (r(244) - 0.5) * 7.5), size * 1.15),
        PieceKind::Keep => {
            let high = KEEP_HEIGHTS[usize::from(great)] - 3.0;
            let up = r(243);
            let wide = 1.0 - 0.7 * up;
            // On its four sides by turns.
            let (a, side) = ((r(240) - 0.5) * long * wide, long * 0.5 * wide);
            let (x, z) = [(a, side), (side, a), (a, -side), (-side, a)][k as usize % 4];
            (Vec3::new(x, 4.0 + (high - 4.0) * up, z), size * 1.9)
        }
        PieceKind::Barricade => (Vec3::new(along, 0.4, 0.0), size * 0.7),
        _ => (Vec3::new(along, 0.7 + 0.8 * r(243), 1.4), size * 0.75),
    }
}

/// Flames, sparks and smoke of whatever burns.
pub(crate) fn fires(
    session: Res<BattleSession>,
    clock: Res<SimClock>,
    time: Res<Time>,
    mut fx: ResMut<Effects>,
    mut commands: Commands,
    mut wait: Local<f32>,
    mut lit: Query<(Entity, &PieceFire, &mut Transform, Option<&mut Fire>)>,
) {
    let b = &session.battle;
    let Some(c) = &b.terrain.castle else { return };
    let mut have = vec![false; c.pieces.len()];
    for (e, f, mut tf, light) in &mut lit {
        let p = &c.pieces[f.piece as usize];
        if !p.alight() {
            commands.entity(e).despawn();
            continue;
        }
        have[f.piece as usize] = true;
        if let Some(mut light) = light {
            light.0 = 10.0 * p.fire;
            continue;
        }
        let size = ((p.fire - f.late) / 0.25).clamp(0.0, 1.0);
        tf.scale = Vec3::new(f.size.x, f.size.y, 1.0) * size;
        tf.translation = f.at + Vec3::Y * f.size.y * size * 0.75;
    }
    let (mesh, material): (Handle<Mesh>, Handle<SmokeMaterial>) = fx.puffs();
    let middle = |p: &Piece| {
        let c2 = p.centre();
        Vec3::new(c2.x, c.storeys[p.tier as usize].height, -c2.y)
    };
    let spot = |i: usize, p: &Piece, k: u32| {
        let (off, size) = flames(p, c.keep_is_great(), k, i as u32 * 64);
        let front = p.facing.dir();
        let turn = Quat::from_rotation_y((-front.x).atan2(front.y));
        (middle(p) + turn * Vec3::new(off.x, off.y, -off.z), size)
    };
    let scene = || (View3d, DespawnOnExit(AppState::Battle));
    for (i, p) in c.pieces.iter().enumerate().filter(|(i, p)| p.alight() && !have[*i]) {
        let n = match p.kind {
            PieceKind::Keep => 48,
            PieceKind::Gate | PieceKind::Tower => 18,
            _ => 3 * p.cells.cells().count() as u32,
        };
        let dark = PieceFire { piece: i as u16, size: Vec2::ZERO, at: Vec3::ZERO, late: 0.0 };
        commands.spawn((Transform::from_translation(middle(p) + Vec3::Y * 4.0), Fire(0.0), dark, scene()));
        for k in 0..n {
            let (at, size) = spot(i, p, k);
            commands.spawn((
                Mesh3d(mesh.clone()),
                MeshMaterial3d(material.clone()),
                puff_tag(0.5, (hash01(i as u32 * 64 + k, 225) * 255.0) as u8, PuffKind::Blaze),
                Transform::from_translation(at).with_scale(Vec3::ZERO),
                Flame,
                PieceFire { piece: i as u16, size, at, late: 0.7 * k as f32 / n as f32 },
                NotShadowCaster,
                scene(),
            ));
        }
    }
    if clock.paused {
        return;
    }
    *wait -= time.delta_secs() * clock.speed.min(2.0);
    if *wait > 0.0 {
        return;
    }
    *wait = 0.35;
    for (i, p) in c.pieces.iter().enumerate().filter(|(_, p)| p.alight()) {
        let k = (hash01(fx.next_number(), 246) * 48.0) as u32;
        let roll = hash01(fx.next_number(), 247);
        let (at, _) = spot(i, p, k);
        let weight = if p.has_parapet() { 0.35 } else { 1.0 };
        if roll < p.fire * weight {
            fx.puff(&mut commands, at + Vec3::Y * 1.5, PuffKind::Soot, Vec3::Y * 2.2);
        }
        if roll > 1.0 - 0.5 * p.fire * weight {
            fx.puff(&mut commands, at + Vec3::Y, PuffKind::Ember, Vec3::Y * 3.0);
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
                    let all = parts(c, i as u16, 0, CASTLE_CELL);
                    assert!(!all.is_empty(), "{:?}", c.pieces[i]);
                    assert!(all.iter().all(|g| g.shape.unwrap() < g.plant.shapes()), "{all:?}");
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
