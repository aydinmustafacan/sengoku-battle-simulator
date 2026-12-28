//! Camera state shared by both views, the UI, audio and dev tools.
//!
//! The renderers own the camera *entities*; the resources here are the view
//! parameters everyone else reads or steers (minimap clicks, `--follow`,
//! input scripts, positional audio), so none of them depend on a renderer.
use crate::args::CliArgs;
use crate::input::CursorSet;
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
    /// Metres the camera looks above the ground; only photo mode raises it.
    pub lift: f32,
}

impl CamRig {
    /// Limits of the pitch and distance while playing.
    pub const PITCH: (f32, f32) = (0.12, 1.45);
    pub const DIST: (f32, f32) = (8.0, 900.0);
}

/// The flight over the field before a battle.
#[derive(Resource, Default)]
pub struct Intro {
    /// Seconds since it began, while it lasts.
    pub time: Option<f32>,
    /// Of the field.
    middle: Vec2,
    /// Focus, yaw, pitch and distance at which it ends.
    end: (Vec2, f32, f32, f32),
}

impl Intro {
    pub const SECONDS: f32 = 8.0;

    pub fn running(&self) -> bool {
        self.time.is_some()
    }

    /// A flight that ends where the camera is now. Not for replays, nor when a
    /// developer is in a hurry or a script plays.
    pub fn over(size: Vec2, rig: &CamRig, replay: bool, cli: &CliArgs) -> Intro {
        let wanted = !replay && !cli.has("--quick") && !cli.has("--input-script") || cli.has("--intro");
        Intro { time: wanted.then_some(0.0), middle: size * 0.5, end: (rig.focus, rig.yaw, rig.pitch, rig.dist) }
    }

    /// The camera `time` seconds in: low over the middle of the field, then up
    /// and back behind the player's army.
    fn view(&self, time: f32) -> (Vec2, f32, f32, f32) {
        let k = (time / Self::SECONDS).clamp(0.0, 1.0);
        let k = k * k * (3.0 - 2.0 * k);
        let (focus, yaw, pitch, dist) = self.end;
        (self.middle.lerp(focus, k), yaw + 1.3 * (1.0 - k), pitch.lerp(0.16, (1.0 - k) * (1.0 - k)), dist.lerp(150.0, 1.0 - k))
    }
}

/// Photo mode: no HUD, a freer camera, and the battle stands still.
#[derive(Resource, Default)]
pub struct PhotoMode {
    pub on: bool,
    /// Counts frames while a picture is taken, during which nothing is drawn
    /// over the scene.
    pub shutter: Option<u8>,
    /// The last picture, once it is on the disk, and how many there are.
    pub saved: Option<std::path::PathBuf>,
    pub count: usize,
    /// Whether the battle was paused before.
    was_paused: bool,
}

impl PhotoMode {
    pub fn enter(&mut self, clock: &mut SimClock) {
        *self = PhotoMode { on: true, was_paused: clock.paused, count: self.count, ..default() };
        clock.paused = true;
    }

    pub fn leave(&mut self, clock: &mut SimClock, rig: &mut CamRig) {
        self.on = false;
        clock.paused = self.was_paused;
        rig.lift = 0.0;
        rig.pitch = rig.pitch.clamp(CamRig::PITCH.0, CamRig::PITCH.1);
        rig.dist = rig.dist.clamp(CamRig::DIST.0, CamRig::DIST.1);
    }
}

/// Run condition: the player commands an army, rather than watching the intro
/// or taking pictures.
pub fn commanding(photo: Res<PhotoMode>, intro: Res<Intro>) -> bool {
    !photo.on && !intro.running()
}

/// The battle map as a texture (2D view background, minimap). Created by the
/// 2D renderer when a battle starts.
#[derive(Resource, Clone)]
pub struct MapTexture(pub Handle<Image>);

pub struct CameraPlugin;

impl Plugin for CameraPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Cam2d>()
            .init_resource::<CamRig>()
            .init_resource::<Intro>()
            .init_resource::<PhotoMode>()
            .add_systems(OnEnter(AppState::Battle), init_camera_focus)
            .add_systems(Update, fly_in.before(CursorSet).run_if(in_battle.and_then(|i: Res<Intro>| i.running())));
    }
}

/// Start both views looking at the player's deployment zone.
fn init_camera_focus(
    session: Res<BattleSession>,
    cli: Res<CliArgs>,
    mut cam: ResMut<Cam2d>,
    mut rig: ResMut<CamRig>,
    mut intro: ResMut<Intro>,
    mut photo: ResMut<PhotoMode>,
) {
    let (a, b) = session.battle.map().deploy_zone(session.player);
    let c = (a + b) * 0.5 + if session.player == 0 { Vec2::Y * 80.0 } else { -Vec2::Y * 80.0 };
    cam.center = c;
    cam.scale = 0.45;
    rig.focus = c;
    rig.yaw = if session.player == 0 { 0.0 } else { std::f32::consts::PI };
    rig.pitch = 0.75;
    rig.dist = 220.0;
    rig.lift = 0.0;
    *photo = PhotoMode::default();
    let t = &session.battle.terrain;
    *intro = Intro::over(Vec2::new(t.width(), t.depth()), &rig, session.replay, &cli);
}

fn fly_in(
    time: Res<Time>,
    mode: Res<State<ViewMode>>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut intro: ResMut<Intro>,
    mut rig: ResMut<CamRig>,
) {
    let Some(before) = intro.time else { return };
    // Only the frame after the last one belongs to the player, or the key that
    // skips the flight would also give an order.
    if before >= Intro::SECONDS {
        intro.time = None;
        return;
    }
    let skipped = keys.get_just_pressed().len() + mouse.get_just_pressed().len() > 0 || *mode.get() != ViewMode::ThreeD;
    // A long frame, such as the first ones, must not skip half of it.
    let now = if skipped { Intro::SECONDS } else { (before + time.delta_secs().min(0.05)).min(Intro::SECONDS) };
    intro.time = Some(now);
    (rig.focus, rig.yaw, rig.pitch, rig.dist) = intro.view(now);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_intro_ends_where_the_player_takes_over() {
        let end = (Vec2::new(500.0, 180.0), 0.0, 0.75, 220.0);
        let middle = Vec2::splat(500.0);
        let intro = Intro { time: Some(0.0), middle, end };
        assert_eq!(intro.view(Intro::SECONDS), end);
        let mut last = intro.view(0.0);
        assert_eq!(last.0, middle);
        for k in 1..=160 {
            let v = intro.view(k as f32 * 0.05);
            assert!(v.0.distance(last.0) < 4.0 && (v.1 - last.1).abs() < 0.02, "a jump at {k}");
            last = v;
        }
    }

    #[test]
    fn photo_mode_leaves_the_battle_as_it_was() {
        for paused in [false, true] {
            let mut clock = SimClock::default();
            clock.paused = paused;
            let mut rig = CamRig { pitch: 0.4, dist: 100.0, ..default() };
            let mut photo = PhotoMode::default();
            photo.enter(&mut clock);
            assert!(photo.on && clock.paused);
            (rig.lift, rig.pitch, rig.dist) = (5.0, -0.1, 2.0);
            photo.leave(&mut clock, &mut rig);
            assert_eq!((photo.on, clock.paused, rig.lift, rig.pitch, rig.dist), (false, paused, 0.0, CamRig::PITCH.0, CamRig::DIST.0));
        }
    }
}
