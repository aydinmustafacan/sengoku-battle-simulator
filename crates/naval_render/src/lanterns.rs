//! Paper lanterns on poles, which ships carry when it gets dark. What they
//! throw on the ship herself is in `ship_model.wesl`; men near the camera get
//! real lights, and the water mirrors them.
use crate::sea::Glow;
use crate::ship_model::{lantern_seats, LANTERN_UP};
use crate::ships::{Afloat, Decks};
use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use game_render::effects::Fire;
use game_render::stage::View3d;
use naval_core::{Fate, NavalBattle, ShipId, TimeOfDay};
use naval_session::NavalSession;

/// How bright lanterns look; by day nobody lights them.
pub fn brightness(time: TimeOfDay) -> f32 {
    match time {
        TimeOfDay::Night => 1.0,
        TimeOfDay::Dusk => 0.35,
        _ => 0.0,
    }
}

/// A lantern on her pole.
#[derive(Component)]
pub struct Lantern(ShipId);

/// The light of the lanterns at one end of a ship, in her model's axes.
#[derive(Component)]
pub struct Shine {
    ship: ShipId,
    seat: Vec3,
}

pub fn hang(
    mut commands: Commands,
    session: Res<NavalSession>,
    ships: Query<(Entity, &Afloat), Added<Afloat>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let b: &NavalBattle = &session.battle;
    let lit = brightness(b.setup.time_of_day);
    if lit == 0.0 || ships.is_empty() {
        return;
    }
    let paper = StandardMaterial {
        base_color: Color::srgb(0.95, 0.80, 0.55),
        emissive: LinearRgba::rgb(9.0, 4.2, 1.3) * (0.3 + 0.7 * lit),
        perceptual_roughness: 0.9,
        ..default()
    };
    let wood = StandardMaterial { base_color: Color::srgb(0.10, 0.07, 0.05), perceptual_roughness: 0.9, ..default() };
    let (paper, wood) = (materials.add(paper), materials.add(wood));
    let body = meshes.add(Capsule3d::new(0.21, 0.26).mesh().longitudes(10).latitudes(6));
    let pole = meshes.add(Cylinder::new(0.045, LANTERN_UP + 0.5).mesh().resolution(6));
    let cap = meshes.add(Cylinder::new(0.15, 0.09).mesh().resolution(10));
    for (entity, afloat) in &ships {
        let seats = lantern_seats(b.deck_of(afloat.ship));
        for &seat in &seats {
            let hung = (Mesh3d(body.clone()), MeshMaterial3d(paper.clone()), Transform::from_translation(seat), NotShadowCaster);
            let lantern = commands.spawn((hung, Lantern(afloat.ship))).id();
            commands.entity(entity).add_child(lantern);
            // It hangs beside its pole.
            for (mesh, at) in [(&pole, Vec3::new(0.0, 0.25 - LANTERN_UP * 0.5, 0.28)), (&cap, Vec3::Y * 0.33), (&cap, Vec3::Y * -0.33)] {
                let part = (Mesh3d(mesh.clone()), MeshMaterial3d(wood.clone()), Transform::from_translation(at), NotShadowCaster);
                commands.entity(lantern).with_child(part);
            }
        }
        // One light for each end of the ship, between her lanterns there.
        for astern in [true, false] {
            let there: Vec<Vec3> = seats.iter().copied().filter(|s| (s.z > 0.0) == astern).collect();
            if !there.is_empty() {
                let seat = there.iter().sum::<Vec3>() / there.len() as f32;
                commands.spawn((Transform::default(), Fire(0.0), Glow(0.0), Shine { ship: afloat.ship, seat }, View3d));
            }
        }
    }
}

/// Lanterns go out with the ship, or when the sea reaches them.
pub fn sync(
    session: Res<NavalSession>,
    decks: Res<Decks>,
    mut shines: Query<(&Shine, &mut Transform, &mut Fire, &mut Glow)>,
    mut lanterns: Query<(&Lantern, &GlobalTransform, &mut Visibility)>,
) {
    let b = &session.battle;
    let lit = brightness(b.setup.time_of_day);
    let gone = |ship: ShipId| matches!(b.ships[ship as usize].fate, Fate::Sunk | Fate::Escaped);
    for (shine, mut tf, mut fire, mut glow) in &mut shines {
        let i = shine.ship as usize;
        tf.translation = decks.at[i].transform_point(shine.seat);
        let on = decks.shown[i] && !gone(shine.ship) && tf.translation.y > 0.3;
        fire.0 = if on { 0.35 * lit } else { 0.0 };
        glow.0 = if on { 0.40 * lit } else { 0.0 };
    }
    for (Lantern(ship), at, mut vis) in &mut lanterns {
        let sunk = gone(*ship) || matches!(b.ships[*ship as usize].fate, Fate::Sinking(_)) && at.translation().y < 0.3;
        vis.set_if_neq(if sunk { Visibility::Hidden } else { Visibility::Inherited });
    }
}
