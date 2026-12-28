//! Where the player listens from, and how a sound at some place on the field
//! is heard there: softer and duller with distance, and from its side of the
//! screen. The listener stands at the camera's focus and rises with the zoom.
//!
//! What is loud enough to carry (volleys, charges) is heard from much further
//! off, late, and through recordings made at a distance.
use crate::mixer::Tone;
use bevy::prelude::*;
use game_core::camera::{Cam2d, CamRig};
use game_core::state::ViewMode;

/// Metres a second.
const SPEED_OF_SOUND: f32 = 340.0;

#[derive(Resource, Clone, Copy, Debug)]
pub struct Listener {
    pub focus: Vec2,
    /// Which way is right on the screen.
    pub right: Vec2,
    /// Distance from the camera to the focus, in metres.
    pub zoom: f32,
}

impl Default for Listener {
    fn default() -> Self {
        Listener { focus: Vec2::ZERO, right: Vec2::X, zoom: 100.0 }
    }
}

/// 0 below `a`, 1 above `b`, smooth in between.
pub fn ramp(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl Listener {
    pub fn orbit(focus: Vec2, yaw: f32, zoom: f32) -> Self {
        Listener { focus, right: Vec2::new(yaw.cos(), -yaw.sin()), zoom }
    }

    /// Beyond this many metres from the focus nothing is heard.
    pub fn hearing(&self) -> f32 {
        120.0 + self.zoom * 1.2
    }

    /// How something at `pos` sounds from here.
    pub fn hear(&self, pos: Vec2) -> Tone {
        let to = pos - self.focus;
        let away = to.length();
        let air = (away + self.zoom * 0.6) / 120.0;
        Tone {
            gain: (1.0 - away / self.hearing()).max(0.0).powf(1.5) * self.height(),
            pan: (to.dot(self.right) / (away + 8.0 + self.zoom * 0.25)).clamp(-0.9, 0.9),
            width: 0.4 * (1.0 - ramp(10.0, 80.0, away)),
            cutoff: (18_000.0 / (1.0 + air.powf(1.3))).max(700.0),
            speed: 1.0,
            // Close by, the sound itself drowns its echo.
            echo: 0.35 + 0.65 * ramp(20.0, 200.0, self.range(pos)),
        }
    }

    /// What is lost by looking on from above.
    fn height(&self) -> f32 {
        1.0 / (1.0 + self.zoom / 300.0)
    }

    /// From the camera itself to `pos`, in metres.
    pub fn range(&self, pos: Vec2) -> f32 {
        pos.distance(self.focus).hypot(self.zoom)
    }

    /// Seconds that sound takes from `pos` to the camera: smoke first, then the shot.
    pub fn delay(&self, pos: Vec2) -> f32 {
        self.range(pos) / SPEED_OF_SOUND
    }

    /// A volley or a charge at `pos`: how the recording from close by sounds,
    /// and the one from afar. The one gives way to the other with distance.
    pub fn hear_loud(&self, pos: Vec2) -> (Tone, Tone) {
        let tone = self.hear(pos);
        let far = ramp(110.0, 330.0, self.range(pos));
        let reach = self.hearing() + 600.0;
        let carried = (1.0 - pos.distance(self.focus) / reach).max(0.0).powi(2) * self.height();
        (
            Tone { gain: tone.gain * (1.0 - far).sqrt(), ..tone },
            // It was recorded without its high notes; the air takes only a few more.
            Tone { gain: carried * far.sqrt(), cutoff: (tone.cutoff * 3.0).min(20_000.0), ..tone },
        )
    }

    // What the ear picks out at this zoom, each from 0 to 1.

    /// Single men: footsteps, a blade drawn through the air (to about 20 m).
    pub fn men(&self) -> f32 {
        1.0 - ramp(20.0, 110.0, self.zoom)
    }
    /// Whole units: marching, blows (to about 200 m).
    pub fn units(&self) -> f32 {
        1.0 - 0.9 * ramp(120.0, 420.0, self.zoom)
    }
    /// Volleys and cavalry carry further.
    pub fn volleys(&self) -> f32 {
        1.0 - 0.8 * ramp(220.0, 700.0, self.zoom)
    }
    /// The battle as one distant rumble (from about 200 m).
    pub fn rumble(&self) -> f32 {
        ramp(90.0, 320.0, self.zoom)
    }
    /// The whole field from above: wind and music (from about 500 m).
    pub fn strategic(&self) -> f32 {
        ramp(350.0, 650.0, self.zoom)
    }
}

pub(crate) fn follow_camera(mode: Res<State<ViewMode>>, cam: Res<Cam2d>, rig: Res<CamRig>, mut listener: ResMut<Listener>) {
    *listener = match mode.get() {
        // The scale at which both views show about as much of the field.
        ViewMode::TwoD => Listener { focus: cam.center, right: Vec2::X, zoom: cam.scale * 900.0 },
        ViewMode::ThreeD => Listener::orbit(rig.focus, rig.yaw, rig.dist),
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::{FRAC_PI_2, PI};

    #[test]
    fn sides_follow_the_camera() {
        let east = Vec2::new(80.0, 0.0);
        let pan = |yaw| Listener::orbit(Vec2::ZERO, yaw, 60.0).hear(east).pan;
        assert!(pan(0.0) > 0.6, "facing north, east is right");
        assert!(pan(PI) < -0.6, "facing south, east is left");
        assert!(pan(FRAC_PI_2).abs() < 0.01, "facing east, it is ahead");
    }

    #[test]
    fn distance_softens_and_dulls() {
        let l = Listener { zoom: 60.0, ..default() };
        let (near, far) = (l.hear(Vec2::new(5.0, 0.0)), l.hear(Vec2::new(150.0, 0.0)));
        assert!(near.gain > far.gain * 3.0 && near.cutoff > far.cutoff * 1.5);
        assert_eq!(l.hear(Vec2::new(l.hearing() + 1.0, 0.0)).gain, 0.0);
    }

    #[test]
    fn zooming_out_trades_men_for_rumble() {
        let at = |zoom| Listener { zoom, ..default() };
        assert!(at(15.0).men() == 1.0 && at(15.0).rumble() == 0.0 && at(15.0).strategic() == 0.0);
        assert!(at(150.0).units() > 0.9 && at(150.0).men() == 0.0);
        assert!(at(350.0).rumble() == 1.0 && at(350.0).units() < 0.4);
        assert!(at(700.0).strategic() == 1.0 && at(700.0).volleys() < 0.25);
        assert!(at(500.0).hear(Vec2::ZERO).gain < at(50.0).hear(Vec2::ZERO).gain);
    }
}
