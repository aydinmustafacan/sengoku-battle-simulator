//! Knobs of the 3D view for `--render-bench`. The defaults are what the game
//! ships with; nothing else changes them.
use bevy::prelude::*;
use game_core::graphics::Graphics;

#[derive(Resource, Clone, PartialEq, Debug)]
pub struct RenderTuning {
    pub lods: LodPlan,
    pub soldiers: Soldiers,
    /// Metres from the camera at which all shadows end; 0 for none.
    pub shadow_distance: f32,
    /// Soldiers further than this many metres cast no shadow.
    pub soldier_shadows: f32,
    pub grass: bool,
    /// Trees, bushes, reeds and rocks.
    pub plants: bool,
    pub anti_alias: AntiAlias,
    /// Shadow maps, each for a further stretch of the view.
    pub cascades: usize,
    /// Soldiers at the last level of detail move every other frame.
    pub half_rate: bool,
    /// Leaves finding out what is in view to the graphics card alone.
    pub gpu_culling: bool,
    /// Bloom and ambient occlusion; None for the player's own choice.
    pub effects: Option<Graphics>,
}

impl Default for RenderTuning {
    fn default() -> Self {
        RenderTuning {
            lods: LodPlan::GAME,
            soldiers: Soldiers::Normal,
            shadow_distance: 450.0,
            soldier_shadows: f32::INFINITY,
            grass: true,
            plants: true,
            anti_alias: AntiAlias::Smaa,
            cascades: 3,
            half_rate: true,
            gpu_culling: true,
            effects: None,
        }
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

/// Distances in metres at which soldiers change to the next simpler mesh.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct LodPlan(pub [f32; 3]);

impl LodPlan {
    pub const GAME: LodPlan = LodPlan([22.0, 70.0, 150.0]);

    /// Everyone at the same level, whatever the distance.
    pub fn only(level: usize) -> LodPlan {
        LodPlan(std::array::from_fn(|i| if i < level { 0.0 } else { f32::INFINITY }))
    }

    /// The level for a soldier `d` metres away who now has level `now`.
    /// Leaving a level takes a little further than entering it did.
    pub(crate) fn level(&self, d: f32, now: usize) -> usize {
        let within = |i: usize| if now > i { d < self.0[i] * 0.92 } else { d <= self.0[i] * 1.08 };
        (0..3).find(|&i| within(i)).unwrap_or(3)
    }
}

/// What the latest frame's soldiers add up to, seen or not.
#[derive(Resource, Clone, Default, Debug)]
pub struct LodCounts {
    /// Soldiers at each level, nearest first.
    pub soldiers: [u32; 4],
    /// Triangles if every one of them is drawn once.
    pub triangles: u64,
    /// Trees, rocks and so on at each level.
    pub plants: [u32; 4],
}

#[cfg(test)]
mod tests {
    use super::*;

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
            assert_eq!([1.0, 900.0].map(|d| LodPlan::only(level).level(d, 1)), [level; 2]);
        }
    }
}
