//! Camera state shared by both views, the UI, audio and dev tools.
//!
//! The renderers own the camera *entities*; the resources here are the view
//! parameters everyone else reads or steers (minimap clicks, `--follow`,
//! input scripts, positional audio), so none of them depend on a renderer.
use crate::session::*;
use crate::state::*;
use bevy::prelude::*;
use sim_core::Vec2;

/// Marker for the camera used for picking (either view).
#[derive(Component)]
pub struct MainCam;

/// 2D view: world-space centre and orthographic scale.
#[derive(Resource)]
pub struct Cam2d {
    pub center: Vec2,
    pub scale: f32,
}

impl Default for Cam2d {
    fn default() -> Self {
        Cam2d { center: Vec2::new(500.0, 200.0), scale: 0.5 }
    }
}

/// 3D view: an orbit rig around a ground focus point.
#[derive(Resource, Default)]
pub struct CamRig {
    pub focus: Vec2,
    pub yaw: f32,
    pub pitch: f32,
    pub dist: f32,
}

/// The battle map as a texture (2D view background, minimap). Created by the
/// 2D renderer when a battle starts.
#[derive(Resource, Clone)]
pub struct MapTexture(pub Handle<Image>);

pub struct CameraPlugin;

impl Plugin for CameraPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Cam2d>().init_resource::<CamRig>().add_systems(OnEnter(AppState::Battle), init_camera_focus);
    }
}

/// Start both views looking at the player's deployment zone.
fn init_camera_focus(session: Res<BattleSession>, mut cam: ResMut<Cam2d>, mut rig: ResMut<CamRig>) {
    let (a, b) = session.battle.map().deploy_zone(session.player);
    let c = (a + b) * 0.5 + if session.player == 0 { Vec2::Y * 80.0 } else { -Vec2::Y * 80.0 };
    cam.center = c;
    cam.scale = 0.45;
    rig.focus = c;
    rig.yaw = if session.player == 0 { 0.0 } else { std::f32::consts::PI };
    rig.pitch = 0.75;
    rig.dist = 220.0;
}
