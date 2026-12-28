//! The battle on a chart: depths, wind and tide, and ships as outlines.
use crate::marks::{outline, CHOSEN, FOE, OWN, ZONE};
use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::mesh::{Indices, PrimitiveTopology};
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use game_core::camera::{Cam2d, MainCam, MapTexture};
use game_core::session::SimClock;
use game_core::state::AppState;
use game_render::stage::Chart;
use naval_core::{Fate, NavalBattle, Phase, ShipId, ShotKind};
use naval_session::plans::{marks, Mark};
use naval_session::{DragState, NavalSession, Selection};

#[derive(Component)]
pub struct Paper;
#[derive(Component)]
pub struct Counter(ShipId);

/// Metres to a pixel of the chart.
const FINE: f32 = 2.0;

pub fn make_chart(mut commands: Commands, session: Res<NavalSession>, mut images: ResMut<Assets<Image>>) {
    commands.insert_resource(MapTexture(images.add(chart_image(&session.battle))));
}

/// Paler over shallows, with a line around every danger; north is up.
fn chart_image(b: &NavalBattle) -> Image {
    let sea = &b.sea;
    let (w, h) = ((sea.size.x / FINE) as u32, (sea.size.y / FINE) as u32);
    let mut data = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let p = Vec2::new(x as f32 + 0.5, (h - y) as f32 - 0.5) * FINE;
            let ground = sea.height_at(p);
            let steps =
                [(-9.0, [38, 74, 92]), (-5.0, [52, 96, 112]), (-3.0, [78, 126, 134]), (-1.5, [116, 160, 156]), (0.0, [150, 184, 170])];
            let mut c = steps.iter().find(|s| ground < s.0).map_or([0, 0, 0], |s| s.1).map(|v| v as f32);
            if ground >= 0.0 {
                // Land, lit from the north-west.
                let slope = sea.height_at(p + Vec2::new(-FINE, FINE)) - sea.height_at(p + Vec2::new(FINE, -FINE));
                let base = Vec3::new(206.0, 190.0, 146.0).lerp(Vec3::new(112.0, 128.0, 84.0), (ground / 14.0).clamp(0.0, 1.0));
                c = (base * (1.0 - slope * 0.05).clamp(0.6, 1.3)).to_array();
            }
            // The shore line.
            let near = [Vec2::X, -Vec2::X, Vec2::Y, -Vec2::Y]
                .iter()
                .any(|d| (sea.height_at(sea.clamp_inside(p + *d * FINE)) >= 0.0) != (ground >= 0.0));
            if near {
                c = [58.0, 50.0, 38.0];
            }
            data.extend(c.map(|v| v.clamp(0.0, 255.0) as u8));
            data.push(255);
        }
    }
    let size = Extent3d { width: w, height: h, depth_or_array_layers: 1 };
    Image::new(size, TextureDimension::D2, data, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::default())
}

pub fn clear(mut commands: Commands, q: Query<Entity, With<Paper>>) {
    for e in &q {
        commands.entity(e).despawn();
    }
}

pub fn spawn_chart(
    mut commands: Commands,
    session: Res<NavalSession>,
    map: Option<Res<MapTexture>>,
    cam: Res<Cam2d>,
    there: Query<(), With<Paper>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
) {
    let Some(map) = map.filter(|_| there.is_empty()) else { return };
    let b = &session.battle;
    let size = b.sea.size;
    commands.spawn((
        Camera2d,
        MainCam,
        Paper,
        DespawnOnExit(AppState::NavalBattle),
        Projection::Orthographic(OrthographicProjection { scale: cam.scale, ..OrthographicProjection::default_2d() }),
        Transform::from_xyz(cam.center.x, cam.center.y, 100.0),
    ));
    commands.spawn((
        Sprite { image: map.0.clone(), custom_size: Some(size), ..default() },
        Transform::from_xyz(size.x * 0.5, size.y * 0.5, 0.0),
        Paper,
        DespawnOnExit(AppState::NavalBattle),
    ));
    for s in &b.ships {
        let hull = outline(b, s.id, Vec2::ZERO, Vec2::Y, 0.0);
        commands.spawn((
            Mesh2d(meshes.add(filled(&hull))),
            MeshMaterial2d(materials.add(ColorMaterial::from(session.side_color(s.side)))),
            Transform::from_xyz(s.pos.x, s.pos.y, 2.0),
            Counter(s.id),
            Paper,
            DespawnOnExit(AppState::NavalBattle),
        ));
    }
}

/// A convex outline, filled in.
fn filled(outline: &[Vec2]) -> Mesh {
    let n = outline.len() as u32;
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, outline.iter().map(|p| [p.x, p.y, 0.0]).collect::<Vec<_>>())
        .with_inserted_indices(Indices::U32((1..n - 1).flat_map(|k| [0, k, k + 1]).collect()))
}

pub fn steer(session: Res<NavalSession>, mut chart: Chart) {
    chart.steer(session.battle.sea.size);
}

pub fn sync(
    session: Res<NavalSession>,
    clock: Res<SimClock>,
    mut materials: ResMut<Assets<ColorMaterial>>,
    mut q: Query<(&Counter, &mut Transform, &mut Visibility, &MeshMaterial2d<ColorMaterial>)>,
) {
    let b = &session.battle;
    for (Counter(id), mut tf, mut vis, material) in &mut q {
        let s = &b.ships[*id as usize];
        let shown = session.ship_visible(*id) && s.afloat();
        vis.set_if_neq(if shown { Visibility::Inherited } else { Visibility::Hidden });
        let (at, facing) = session.ship_pose(*id, &clock);
        let turn = Quat::from_rotation_z(facing.y.atan2(facing.x) - std::f32::consts::FRAC_PI_2);
        tf.set_if_neq(Transform::from_translation(at.extend(2.0)).with_rotation(turn));
        let color = match s.fate {
            Fate::Afloat => session.side_color(s.side),
            Fate::Taken(by) => session.side_color(by).mix(&Color::BLACK, 0.25),
            _ => session.side_color(s.side).mix(&Color::srgb(0.2, 0.2, 0.2), 0.7),
        };
        // Writing marks the material as changed.
        if materials.get(&material.0).is_some_and(|m| m.color != color) {
            if let Some(mut m) = materials.get_mut(&material.0) {
                m.color = color;
            }
        }
    }
}

pub fn draw(
    mut g: Gizmos,
    session: Res<NavalSession>,
    (selection, drag): (Res<Selection>, Res<DragState>),
    (clock, keys): (Res<SimClock>, Res<ButtonInput<KeyCode>>),
) {
    let b = &session.battle;
    let hull = |g: &mut Gizmos, ship: ShipId, at: Vec2, facing: Vec2, room: f32, color: Color| {
        g.linestrip_2d(outline(b, ship, at, facing, room), color);
    };
    if b.phase == Phase::Deployment {
        let (lo, hi) = b.map().deploy_zone(session.player);
        g.rect_2d(Isometry2d::from_translation((lo + hi) * 0.5), hi - lo, ZONE);
    }
    // The current, and the wind along the edge of the chart.
    let now = b.time_s();
    let step = 75.0;
    let (nx, ny) = ((b.sea.size.x / step) as i32, (b.sea.size.y / step) as i32);
    for (i, j) in (0..nx).flat_map(|i| (0..ny).map(move |j| (i, j))) {
        let p = (Vec2::new(i as f32, j as f32) + 0.5) * step;
        let c = b.sea.current_at(p, now);
        if c.length() > 0.12 && b.sea.depth_at(p) > 1.0 {
            g.arrow_2d(p, p + c * 24.0, Color::srgba(0.75, 0.92, 1.0, 0.45)).with_tip_length(5.0);
        }
    }
    let wind = b.sea.wind;
    if wind.length() > 0.05 {
        for k in 0..5 {
            let p = Vec2::new(b.sea.size.x * (0.1 + 0.2 * k as f32), b.sea.size.y - 24.0);
            g.arrow_2d(p, p + wind * 55.0, Color::srgba(1.0, 1.0, 1.0, 0.7)).with_tip_length(9.0);
        }
    }
    for s in &b.ships {
        if !session.ship_visible(s.id) {
            if let Some(p) = b.last_seen[session.player as usize][s.id as usize].filter(|_| s.in_the_fight()) {
                g.circle_2d(Isometry2d::from_translation(p), 9.0, Color::srgba(1.0, 0.3, 0.3, 0.4));
            }
            continue;
        }
        if !s.afloat() {
            continue;
        }
        let (at, facing) = session.ship_pose(s.id, &clock);
        hull(&mut g, s.id, at, facing, 0.0, Color::srgba(0.05, 0.05, 0.05, 0.9));
        if s.flagship {
            g.circle_2d(Isometry2d::from_translation(at), b.deck_of(s.id).beam * 0.35, Color::WHITE);
        }
        if s.fire > 0.05 {
            g.circle_2d(Isometry2d::from_translation(at), 3.0 + 8.0 * s.fire, Color::srgb(1.0, 0.5, 0.1));
        }
    }
    for r in &b.grapples {
        g.line_2d(session.ship_pose(r.by, &clock).0, session.ship_pose(r.to, &clock).0, Color::srgb(0.9, 0.8, 0.5));
    }
    for s in &b.shots {
        let back = s.vel.truncate().normalize_or_zero() * if s.kind == ShotKind::Bullet { 5.0 } else { 2.0 };
        let color = match s.kind {
            ShotKind::Arrow => Color::srgba(1.0, 1.0, 1.0, 0.7),
            ShotKind::FireArrow | ShotKind::Bomb => Color::srgb(1.0, 0.6, 0.2),
            _ => Color::srgb(1.0, 0.9, 0.5),
        };
        g.line_2d(s.pos.truncate() - back, s.pos.truncate(), color);
    }
    if let Some(h) = selection.hovered {
        let (at, facing) = session.ship_pose(h, &clock);
        hull(&mut g, h, at, facing, 2.0, if b.ships[h as usize].side == session.player { OWN } else { FOE });
    }
    for &id in &selection.ships {
        let (at, facing) = session.ship_pose(id, &clock);
        hull(&mut g, id, at, facing, 1.5, CHOSEN);
        hull(&mut g, id, at, facing, 2.0, CHOSEN);
    }
    for (mark, color) in marks(&session, &selection, &keys) {
        match mark {
            Mark::Line(a, c) => g.line_2d(a, c, color),
            Mark::Berth(ship, at, facing) => hull(&mut g, ship, at, facing, 0.0, color),
            Mark::Circle(c, r) => drop(g.circle_2d(Isometry2d::from_translation(c), r, color)),
        }
    }
    for p in &drag.preview {
        hull(&mut g, p.ship, p.dest, p.facing, 0.0, Color::WHITE);
        let bow = p.dest + p.facing * b.deck_of(p.ship).length * 0.5;
        g.line_2d(bow, bow + p.facing * 8.0, Color::WHITE);
    }
}
