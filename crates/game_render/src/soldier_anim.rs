//! Soldier animation: what the vertex shader needs to know about each soldier.
//!
//! Every vertex carries its [`Part`] and joint height in its UVs, and every
//! soldier a packed [`MeshTag`]. The GPU does the posing, so soldiers with the
//! same mesh still draw as one batch.
use crate::render3d::hash01;
use bevy::asset::embedded_asset;
use bevy::mesh::MeshTag;
use bevy::pbr::{ExtendedMaterial, MaterialExtension};
use bevy::prelude::*;
use bevy::render::render_resource::AsBindGroup;
use bevy::shader::ShaderRef;
use std::f32::consts::{FRAC_PI_2, PI};

pub type SoldierMaterial = ExtendedMaterial<StandardMaterial, SoldierExt>;

pub struct SoldierAnimPlugin;

impl Plugin for SoldierAnimPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "soldier_pose.wesl");
        app.add_plugins(MaterialPlugin::<SoldierMaterial>::default());
    }
}

#[derive(Asset, AsBindGroup, TypePath, Clone, Debug, Default)]
pub struct SoldierExt {}

const SHADER: &str = "embedded://game_render/soldier_pose.wesl";

impl MaterialExtension for SoldierExt {
    fn vertex_shader() -> ShaderRef {
        SHADER.into()
    }
    /// Shadows and the depth prepass have to bend the same way.
    fn prepass_vertex_shader() -> ShaderRef {
        SHADER.into()
    }
}

/// Body part of a vertex. The numbers are used in `soldier_pose.wesl`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Part {
    #[default]
    Body = 0,
    LeftLeg = 1,
    RightLeg = 2,
    /// Arms with a weapon that stabs.
    Thrust = 3,
    /// Arms with a weapon that cuts.
    Swing = 4,
    /// Arms with a gun.
    Shoot = 5,
    HorseFrontLeft = 6,
    HorseFrontRight = 7,
    HorseBackLeft = 8,
    HorseBackRight = 9,
    /// Arms with a bow.
    Bow = 10,
}

/// Seconds the simulation runs `attack_anim` and `fire_anim` for.
const ATTACK_TIME: f32 = 0.45;
const FIRE_TIME: f32 = 0.6;

/// A soldier's walking state between frames.
#[derive(Clone, Copy, Default)]
pub struct Gait {
    /// Position in the stride, 0..1.
    phase: f32,
    /// Smoothed walking speed in m/s.
    speed: f32,
}

impl Gait {
    /// `phase` in 0..1 keeps the ranks out of step with each other.
    pub fn new(phase: f32) -> Gait {
        Gait { phase, speed: 0.0 }
    }

    /// Advances by the distance actually covered, so feet don't skate at any
    /// game speed and stop dead when the game is paused.
    pub fn advance(&mut self, moved: f32, speed: f32, mounted: bool, dt: f32) {
        if moved > 0.0 {
            self.speed += (speed - self.speed) * (1.0 - (-10.0 * dt).exp());
            self.phase = (self.phase + moved / self.cycle(mounted)).fract();
        } else {
            self.speed *= (-10.0 * dt).exp();
        }
    }

    /// Metres covered by one full stride (both legs).
    fn cycle(&self, mounted: bool) -> f32 {
        if mounted {
            1.8 + 0.45 * self.speed
        } else {
            0.9 + 0.45 * self.speed
        }
    }

    /// Leg swing as a share of the shader's maximum (0.9 rad).
    fn stride(&self, mounted: bool) -> f32 {
        if self.speed < 0.05 {
            return 0.0;
        }
        let leg = if mounted { 1.0 } else { 0.84 };
        let start = (self.speed / 0.6).min(1.0);
        (self.cycle(mounted) * 0.25 / leg).min(0.78).asin() / 0.9 * start
    }

    /// Packs the pose. Bits: 0-7 phase, 8-13 stride, 14-19 attack progress,
    /// 20-25 firing progress, 26 mounted. `attack` and `fire` are the
    /// simulation's timers, in seconds left. Zero means standing still.
    pub fn tag(&self, attack: f32, fire: f32, mounted: bool) -> MeshTag {
        let six = |v: f32| (v.clamp(0.0, 1.0) * 63.0).round() as u32;
        let progress = |left: f32, total: f32| if left > 0.0 { six(1.0 - left / total) } else { 0 };
        let stride = six(self.stride(mounted));
        let (attack, fire) = (progress(attack, ATTACK_TIME), progress(fire, FIRE_TIME));
        if stride | attack | fire == 0 {
            return MeshTag::default();
        }
        // Phase wraps, so it has 256 steps rather than 255.
        let phase = (self.phase * 256.0) as u32 & 255;
        let mut tag = MeshTag::default();
        tag.value = phase | stride << 8 | attack << 14 | fire << 20 | (mounted as u32) << 26;
        tag
    }
}

/// How a soldier topples, from the moment of death. It depends only on the
/// soldier and the time since, so it survives pausing and switching views.
#[derive(Clone, Copy)]
pub struct Fall {
    /// 0 at death, 1 when lying still.
    progress: f32,
    /// 0 upright, 1 flat.
    tilt: f32,
    mounted: bool,
    backwards: bool,
    /// Turn while falling, in radians.
    twist: f32,
}

impl Fall {
    pub fn new(idx: u32, age: f32, mounted: bool) -> Fall {
        let time = if mounted { 0.95 } else { 0.7 } + 0.3 * hash01(idx, 9);
        let progress = (age / time).clamp(0.0, 1.0);
        // Speeds up like anything falling, lands at three quarters, bounces once.
        let tilt = if progress < 0.75 { (progress / 0.75).powi(2) } else { 1.0 - 0.05 * ((progress - 0.75) * 4.0 * PI).sin() };
        Fall { progress, tilt, mounted, backwards: hash01(idx, 10) < 0.6, twist: (hash01(idx, 11) - 0.5) * 2.4 }
    }

    /// Rotation relative to the way the soldier faced. Men fall on their face
    /// or back, horses on their side.
    pub fn rotation(&self) -> Quat {
        let side = if self.backwards { 1.0 } else { -1.0 };
        let angle = side * self.tilt * FRAC_PI_2;
        if self.mounted {
            Quat::from_rotation_y(self.twist * 0.3 * self.tilt) * Quat::from_rotation_z(angle)
        } else {
            Quat::from_rotation_y(self.twist * self.tilt) * Quat::from_rotation_x(angle)
        }
    }

    /// The turn alone, for models whose own animation does the falling.
    pub fn turn(&self) -> Quat {
        Quat::from_rotation_y(self.twist * self.tilt)
    }

    /// Lifts the model, whose origin is at the feet, to lie on the ground
    /// rather than halfway in it.
    pub fn lift(&self) -> f32 {
        self.tilt
            * if self.mounted {
                0.3
            } else if self.backwards {
                0.19
            } else {
                0.15
            }
    }

    pub fn tilt(&self) -> f32 {
        self.tilt
    }

    /// Bits: 0-7 progress, 26 mounted, 27 fallen.
    pub fn tag(&self) -> MeshTag {
        MeshTag::new((self.progress * 255.0) as u32 | (self.mounted as u32) << 26 | 1 << 27)
    }

    /// The tag of a body that has come to rest and needs no more updates.
    pub fn is_settled(tag: &MeshTag) -> bool {
        tag.value & (1 << 27) != 0 && tag.value & 0xff == 255
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standing_still_needs_no_update() {
        let mut g = Gait::default();
        for _ in 0..60 {
            g.advance(1.4 / 60.0, 1.4, false, 1.0 / 60.0);
        }
        assert_ne!(g.tag(0.0, 0.0, false).value, 0, "walking");
        for _ in 0..60 {
            g.advance(0.0, 0.0, false, 1.0 / 60.0);
        }
        assert_eq!(g.tag(0.0, 0.0, false).value, 0, "stopped");
    }

    #[test]
    fn everyone_ends_up_lying_flat() {
        for idx in 0..200 {
            for mounted in [false, true] {
                let start = Fall::new(idx, 0.0, mounted);
                assert!((start.rotation() * Vec3::Y).y > 0.999);
                assert!(!Fall::is_settled(&start.tag()));
                let end = Fall::new(idx, 5.0, mounted);
                assert!((end.rotation() * Vec3::Y).y.abs() < 0.01);
                // A horse on its side still has its nose level.
                assert!(!mounted || (end.rotation() * Vec3::Z).y.abs() < 0.01);
                assert!(Fall::is_settled(&end.tag()));
            }
        }
    }

    #[test]
    fn tag_fields_do_not_overlap() {
        let g = Gait { phase: 0.999, speed: 50.0 };
        let v = g.tag(0.01, 0.01, true).value;
        assert_eq!(v & 0xff, 255);
        assert!((v >> 8 & 63) > 55);
        assert!((v >> 14 & 63) > 55);
        assert!((v >> 20 & 63) > 55);
        assert_eq!(v >> 26, 1);
    }
}
