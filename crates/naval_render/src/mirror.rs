//! What the water mirrors besides the sky: ships, their fires and the land. A second
//! camera, as far below the surface as the first is above it, draws them to a
//! small picture that the sea's shader looks up. It sees only its own layer:
//! the simplest model of each ship, without crews, lamps or shadows, and a coast
//! without single trees.
use crate::sea::{SeaMaterial, Surface};
use bevy::camera::visibility::RenderLayers;
use bevy::camera::Hdr;
use bevy::camera::RenderTarget;
use bevy::core_pipeline::tonemapping::{DebandDither, Tonemapping};
use bevy::light::cluster::ClusterConfig;
use bevy::light::Cascades;
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;
use bevy::render::view::NoIndirectDrawing;
use game_core::camera::MainCam;
use game_render::stage::View3d;
use game_render::tuning::{Reflections, RenderTuning};
use naval_core::{TimeOfDay, Weather};
use naval_session::NavalSession;

/// The layer of what only the mirror sees.
const LAYER: usize = 1;
/// The picture has one pixel for so many of the view's, each way. Waves blur
/// it anyway.
const COARSE: u32 = 3;

/// The sine of the angle at which water shows its own colour rather than ships.
/// As in sea.wesl. Where the whole view is steeper, nothing need be mirrored.
const STEEP: f32 = 0.8;

pub fn only_mirrored() -> RenderLayers {
    RenderLayers::layer(LAYER)
}

pub fn mirrored_too() -> RenderLayers {
    RenderLayers::from_layers(&[0, LAYER])
}

/// The camera under the water.
#[derive(Component)]
pub struct Mirror {
    size: UVec2,
}

/// Adds or removes it, as the player chose, and fits its picture to the view.
pub fn set_up(
    mut commands: Commands,
    (tuning, session): (Res<RenderTuning>, Res<NavalSession>),
    main: Single<&Camera, With<MainCam>>,
    mirror: Query<(Entity, &Mirror)>,
    sea: Single<&MeshMaterial3d<SeaMaterial>, With<Surface>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<SeaMaterial>>,
) {
    let Some(full) = main.physical_target_size() else { return };
    let size = (full / COARSE).max(UVec2::ONE);
    let old = mirror.single().ok();
    let setup = &session.battle.setup;
    let wanted = match tuning.reflections {
        Reflections::Never => false,
        Reflections::Fair => setup.time_of_day != TimeOfDay::Night && setup.weather == Weather::Clear,
        Reflections::Always => true,
    };
    if wanted == old.is_some_and(|(_, m)| m.size == size) || (!wanted && old.is_none()) {
        return;
    }
    if let Some((e, _)) = old {
        commands.entity(e).despawn();
    }
    let picture = wanted.then(|| images.add(Image::new_target_texture(size.x, size.y, TextureFormat::Rgba16Float, None)));
    if let Some(mut m) = materials.get_mut(&sea.0) {
        m.extension.reflect(picture.clone());
    }
    let Some(picture) = picture else { return };
    commands.spawn((
        Camera3d::default(),
        Camera { order: -1, clear_color: ClearColorConfig::Custom(Color::NONE), ..default() },
        RenderTarget::Image(picture.clone().into()),
        // Neither is worth its while for so little: together they cost 0.7 ms.
        (NoIndirectDrawing, ClusterConfig::Single),
        (Hdr, Msaa::Off, Tonemapping::None, DebandDither::Disabled),
        Projection::default(),
        Transform::default(),
        only_mirrored(),
        Mirror { size },
        View3d,
    ));
}

type Main = (With<MainCam>, Without<Mirror>);

/// Keeps it exactly below the camera.
pub fn follow(main: Single<(&Transform, &Projection), Main>, mirror: Single<(&mut Transform, &mut Projection, &mut Camera), With<Mirror>>) {
    let (eye, lens) = *main;
    let (mut at, mut projection, mut camera) = mirror.into_inner();
    let Projection::Perspective(lens) = lens else { return };
    let highest = eye.forward().y.asin() + lens.fov * 0.5;
    camera.is_active = highest.sin() > -STEEP;
    let below = below(eye, lens);
    *at = below.0;
    *projection = Projection::Perspective(below.1);
}

/// The mirror image of a camera in still water, and its lens. Its picture is
/// upside down: a true mirror image would turn all triangles inside out.
fn below(eye: &Transform, lens: &PerspectiveProjection) -> (Transform, PerspectiveProjection) {
    let flip = Vec3::new(1.0, -1.0, 1.0);
    let at = Transform::from_translation(eye.translation * flip).looking_to(*eye.forward() * flip, -*eye.up() * flip);
    // It sees nothing under the water, which would hide what is above.
    let up = at.rotation.inverse() * Vec3::Y;
    (at, PerspectiveProjection { near_clip_plane: up.extend(at.translation.y), ..lens.clone() })
}

/// Bevy would look for everything that casts shadows into the mirror's view.
/// Nothing there has any.
pub fn without_shadows(mirror: Single<Entity, With<Mirror>>, mut suns: Query<&mut Cascades>) {
    for mut sun in &mut suns {
        sun.cascades.remove(&*mirror);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::camera::CameraProjection;

    /// As sea.wesl looks it up.
    #[test]
    fn the_picture_is_that_of_the_view_upside_down() {
        let eye = Transform::from_xyz(30.0, 20.0, -7.0).looking_at(Vec3::new(3.0, 1.0, 50.0), Vec3::Y);
        let lens = PerspectiveProjection { aspect_ratio: 1.8, ..default() };
        let (at, mirror) = below(&eye, &lens);
        let clip =
            |lens: &PerspectiveProjection, at: &Transform, p: Vec3| lens.get_clip_from_view() * at.to_matrix().inverse() * p.extend(1.0);
        for p in [Vec3::new(12.0, 6.0, 30.0), Vec3::new(-20.0, 1.0, 70.0), Vec3::new(9.0, -1.0, 30.0)] {
            let seen = clip(&mirror, &at, p);
            let view = clip(&lens, &eye, p * Vec3::new(1.0, -1.0, 1.0));
            let expected = view.truncate().truncate() / view.w * Vec2::new(1.0, -1.0);
            assert!((seen.truncate().truncate() / seen.w).distance(expected) < 1e-3, "{seen} {expected}");
            // What is under water lies before the near plane.
            assert_eq!(seen.z < seen.w, p.y > 0.0, "{seen}");
        }
    }
}
