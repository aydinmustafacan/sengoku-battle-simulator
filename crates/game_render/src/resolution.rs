//! Draws the 3D view with fewer pixels than the window has, if the player's
//! choice asks for it, and enlarges the picture.
//!
//! The 3D camera then draws to an image. As far as the rest of the game can
//! tell that is as large as the window, only with coarser pixels, so a place on
//! the screen means the same to both. The camera of the interface, which covers
//! the window anyway, lays the picture under the interface: that way it costs
//! no pass of its own.
use crate::render3d::View3d;
use crate::tuning::RenderTuning;
use bevy::asset::embedded_asset;
use bevy::camera::visibility::{NoFrustumCulling, RenderLayers};
use bevy::camera::{ImageRenderTarget, RenderTarget};
use bevy::mesh::PrimitiveTopology;
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, TextureFormat};
use bevy::shader::ShaderRef;
use bevy::sprite_render::{Material2d, Material2dPlugin};
use bevy_egui::PrimaryEguiContext;
use game_core::camera::{MainCam, PhotoMode};
use game_core::graphics::Resolution;
use game_core::state::{AppState, ViewMode};

pub struct ResolutionPlugin;

impl Plugin for ResolutionPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "enlarge.wesl");
        app.add_plugins(Material2dPlugin::<Enlarge>::default()).add_systems(
            PostUpdate,
            fit.before(bevy::camera::CameraUpdateSystems).run_if(in_state(AppState::Battle).and_then(in_state(ViewMode::ThreeD))),
        );
    }
}

const SHADER: &str = "embedded://game_render/enlarge.wesl";

/// Covers the screen with a smaller picture.
#[derive(Asset, AsBindGroup, TypePath, Clone, Debug)]
pub struct Enlarge {
    #[texture(0)]
    #[sampler(1)]
    picture: Handle<Image>,
}

impl Material2d for Enlarge {
    fn vertex_shader() -> ShaderRef {
        SHADER.into()
    }
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }
}

/// The picture on the screen, and its size.
#[derive(Component)]
struct Canvas(UVec2);

type View = (With<MainCam>, With<Camera3d>, Without<PrimaryEguiContext>);

/// Points the 3D camera at the window, or at an image of the wanted size.
fn fit(
    tuning: Res<RenderTuning>,
    photo: Res<PhotoMode>,
    screen: Single<(&Camera, &RenderTarget, &RenderLayers), With<PrimaryEguiContext>>,
    view: Single<(Entity, &RenderTarget, &mut Projection), View>,
    canvas: Query<(Entity, &Canvas, &MeshMaterial2d<Enlarge>)>,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<Enlarge>>,
    mut commands: Commands,
) {
    let (screen, window, layers) = *screen;
    let (Some(full), Some(density)) = (screen.physical_target_size(), screen.target_scaling_factor()) else { return };
    if full.x == 0 || full.y == 0 {
        return;
    }
    // Nothing moves in a photo, so it may take its time.
    let resolution = if photo.on { Resolution::Full } else { tuning.resolution };
    let size = resolution.size(full);
    let old = canvas.single().ok();
    let target = if size == full {
        if let Some((e, ..)) = old {
            commands.entity(e).despawn();
        }
        window.clone()
    } else {
        let picture = match old {
            Some((_, canvas, material)) if canvas.0 == size => materials.get(&material.0).map(|m| m.picture.clone()),
            _ => None,
        };
        let picture = picture.unwrap_or_else(|| {
            if let Some((e, ..)) = old {
                commands.entity(e).despawn();
            }
            let picture = images.add(Image::new_target_texture(size.x, size.y, TextureFormat::Rgba8UnormSrgb, None));
            commands.spawn((
                Canvas(size),
                Mesh2d(meshes.add(cover())),
                MeshMaterial2d(materials.add(Enlarge { picture: picture.clone() })),
                (NoFrustumCulling, layers.clone()),
                View3d,
                DespawnOnExit(AppState::Battle),
            ));
            picture
        });
        RenderTarget::Image(ImageRenderTarget { handle: picture, scale_factor: density * size.x as f32 / full.x as f32 })
    };
    let (camera, now, mut projection) = view.into_inner();
    if !same(now, &target) {
        commands.entity(camera).insert(target);
        // Bevy measures a camera's target again only if something else changes.
        projection.set_changed();
    }
}

fn same(a: &RenderTarget, b: &RenderTarget) -> bool {
    match (a, b) {
        (RenderTarget::Image(a), RenderTarget::Image(b)) => a == b,
        // There is only one window.
        (RenderTarget::Window(_), RenderTarget::Window(_)) => true,
        _ => false,
    }
}

/// One triangle that covers the screen.
fn cover() -> Mesh {
    Mesh::new(PrimitiveTopology::TriangleList, default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vec![[-1.0, -1.0, 0.0], [3.0, -1.0, 0.0], [-1.0, 3.0, 0.0]])
}
