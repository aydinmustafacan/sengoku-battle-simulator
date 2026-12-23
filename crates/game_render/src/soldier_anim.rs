//! Soldier animation: what the vertex shader needs to know about each soldier.
//!
//! Every vertex carries its [`Part`] and joint height in its UVs, and every
//! soldier a packed [`MeshTag`]. The GPU does the posing, so soldiers with the
//! same mesh still draw as one batch.
use bevy::asset::embedded_asset;
use bevy::mesh::MeshTag;
use bevy::pbr::{ExtendedMaterial, MaterialExtension};
use bevy::prelude::*;
use bevy::render::render_resource::AsBindGroup;
use bevy::shader::ShaderRef;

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
    /// Arms with a bow or gun.
    Shoot = 5,
    HorseFrontLeft = 6,
    HorseFrontRight = 7,
    HorseBackLeft = 8,
    HorseBackRight = 9,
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
        if mounted { 1.8 + 0.45 * self.speed } else { 0.9 + 0.45 * self.speed }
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
