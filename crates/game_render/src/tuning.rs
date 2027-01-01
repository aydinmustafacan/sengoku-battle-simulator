//! Knobs of the 3D view: those that the player's choice under Graphics turns,
//! and more for `--render-bench`.
use crate::soldier_model::LEVELS;
use bevy::prelude::*;
use game_core::graphics::{Detail, Graphics, Resolution};

#[derive(Resource, Clone, PartialEq, Debug)]
pub struct RenderTuning {
    pub lods: LodPlan<{ LEVELS - 1 }>,
    /// The distances at which plants change theirs, relative to the usual ones.
    pub plant_lods: f32,
    pub soldiers: Soldiers,
    /// Metres from the camera at which all shadows end, seen from high up; 0
    /// for none. See `shadow_cascades`.
    pub shadow_distance: f32,
    /// Soldiers further than this many metres cast no shadow.
    pub soldier_shadows: f32,
    pub grass: bool,
    /// Share of the blades there could be.
    pub grass_density: f32,
    /// Share of the tufts there could be beyond the blades, and the metres at
    /// which the last one ends.
    pub tufts: f32,
    pub tuft_reach: f32,
    /// Twice the trees on the hills and mountains around.
    pub dense_woods: bool,
    /// Trees, bushes, reeds and rocks.
    pub plants: bool,
    pub anti_alias: AntiAlias,
    /// Shadow maps, each for a further stretch of the view.
    pub cascades: usize,
    /// The same with the camera down among the men, see `shadow_cascades`.
    pub low_cascades: usize,
    /// Soldiers at the last level of detail move every other frame.
    pub half_rate: bool,
    /// Leaves finding out what is in view to the graphics card alone.
    pub gpu_culling: bool,
    pub resolution: Resolution,
    pub bloom: bool,
    pub occlusion: bool,
    /// When the sea mirrors ships and land, not only the sky.
    pub reflections: Reflections,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Debug)]
pub enum Reflections {
    Never,
    /// Only in clear weather and not at night. Else frames take longer anyway.
    Fair,
    Always,
}

impl Default for RenderTuning {
    fn default() -> Self {
        RenderTuning::of(Graphics::default())
    }
}

impl RenderTuning {
    pub fn of(chosen: Graphics) -> Self {
        // With more pixels the simpler models give themselves away further off,
        // and more blades can be told apart.
        let full = chosen.resolution == Resolution::Full;
        let sharper = if full { 1.35 } else { 1.0 };
        let (detail, shadow_distance, cascades, grass_density) = match chosen.detail {
            Detail::Low => (0.6, 220.0, 2, if full { 0.45 } else { 0.3 }),
            Detail::Medium => (1.0, 450.0, 3, if full { 0.8 } else { 0.45 }),
            Detail::High => (1.8, 700.0, 4, 1.0),
        };
        let finest = chosen.detail == Detail::High;
        // Beyond this a man's shadow is hardly a texel of the shadow map wide.
        let soldier_shadows = if finest { f32::INFINITY } else { 145.0 };
        RenderTuning {
            lods: LodPlan(SOLDIER_LODS.0.map(|d| d * detail * sharper)),
            plant_lods: detail,
            soldiers: Soldiers::Normal,
            shadow_distance,
            soldier_shadows,
            grass: true,
            grass_density,
            tufts: if finest { 1.0 } else { 0.5 * grass_density },
            tuft_reach: if finest { 260.0 } else { 150.0 },
            dense_woods: finest,
            plants: true,
            anti_alias: AntiAlias::Smaa,
            cascades,
            low_cascades: if finest { cascades } else { 2 },
            half_rate: true,
            gpu_culling: true,
            resolution: chosen.resolution,
            bloom: chosen.bloom,
            occlusion: chosen.occlusion,
            // They take up to 2 ms a frame, which the default preset can't
            // always spare.
            reflections: match chosen.detail {
                Detail::Low => Reflections::Never,
                _ if full => Reflections::Always,
                _ => Reflections::Fair,
            },
        }
    }
}

/// Follows the player's choice. `--render-bench` sets its own after that.
pub(crate) fn follow_choice(chosen: Res<Graphics>, mut tuning: ResMut<RenderTuning>) {
    if chosen.is_changed() {
        *tuning = RenderTuning::of(*chosen);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AntiAlias {
    None,
    Fxaa,
    Smaa,
    /// Four samples a pixel.
    Msaa,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Soldiers {
    Normal,
    /// Drawn, but standing still: no per-soldier CPU work or uploads.
    Frozen,
    Hidden,
}

/// Distances in metres at which something changes to the next simpler mesh,
/// one fewer than it has meshes.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct LodPlan<const N: usize>(pub [f32; N]);

/// The distances for soldiers. The first level has every finger and lace, so
/// it is only for the few who stand in front of the camera. The third has seven
/// times the triangles of the fourth, most of them smaller than a pixel by the
/// time the fourth looks the same, and those cost the most to shade.
pub const SOLDIER_LODS: LodPlan<{ LEVELS - 1 }> = LodPlan([9.0, 20.0, 36.0, 135.0]);

impl<const N: usize> LodPlan<N> {
    /// Everyone at the same level, whatever the distance.
    pub fn only(level: usize) -> Self {
        LodPlan(std::array::from_fn(|i| if i < level { 0.0 } else { f32::INFINITY }))
    }

    /// The level for a soldier `d` metres away who now has level `now`.
    /// Leaving a level takes a little further than entering it did.
    pub fn level(&self, d: f32, now: usize) -> usize {
        let within = |i: usize| if now > i { d < self.0[i] * 0.92 } else { d <= self.0[i] * 1.08 };
        (0..N).find(|&i| within(i)).unwrap_or(N)
    }
}

/// What the latest frame's soldiers add up to, seen or not.
#[derive(Resource, Clone, Default, Debug)]
pub struct LodCounts {
    /// Soldiers at each level, nearest first.
    pub soldiers: [u32; LEVELS],
    /// Triangles if every one of them is drawn once.
    pub triangles: u64,
    /// Trees, rocks and so on at each level.
    pub plants: [u32; crate::nature::LEVELS],
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_higher_preset_never_shows_less() {
        for pair in Graphics::PRESETS.map(|(_, g)| RenderTuning::of(g)).windows(2) {
            let (a, b) = (&pair[0], &pair[1]);
            assert!(a.grass_density <= b.grass_density && a.tufts <= b.tufts && a.tuft_reach <= b.tuft_reach);
            assert!(a.shadow_distance <= b.shadow_distance && a.plant_lods <= b.plant_lods && a.dense_woods <= b.dense_woods);
            assert!(a.reflections <= b.reflections);
        }
    }

    #[test]
    fn levels_follow_distance_and_do_not_flicker() {
        let plan = LodPlan([25.0, 80.0, 200.0]);
        for (d, level) in [(5.0, 0), (50.0, 1), (150.0, 2), (400.0, 3)] {
            for now in 0..4 {
                assert_eq!(plan.level(d, now), level, "{d} m from level {now}");
            }
        }
        // At a boundary everyone keeps what they have.
        assert_eq!([1, 2].map(|now| plan.level(80.0, now)), [1, 2]);
        for level in 0..4 {
            assert_eq!([1.0, 900.0].map(|d| LodPlan::<3>::only(level).level(d, 1)), [level; 2]);
        }
    }
}
