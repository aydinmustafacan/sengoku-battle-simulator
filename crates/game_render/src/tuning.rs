//! Knobs of the 3D view for `--render-bench`. The defaults are what the game
//! ships with; nothing else changes them.
use bevy::prelude::*;

#[derive(Resource, Clone, PartialEq, Debug)]
pub struct RenderTuning {
    pub lods: LodPlan,
    pub soldiers: Soldiers,
    /// Metres from the camera at which all shadows end; 0 for none.
    pub shadow_distance: f32,
    /// Soldiers further than this many metres cast no shadow.
    pub soldier_shadows: f32,
    /// Ambient occlusion samples on each side of a pixel; 0 for none.
    pub ssao: u32,
    /// Size of the largest glow image in pixels; 0 for no glow.
    pub bloom: u32,
    pub grass: bool,
}

impl Default for RenderTuning {
    fn default() -> Self {
        RenderTuning {
            lods: LodPlan::Game,
            soldiers: Soldiers::Normal,
            shadow_distance: 450.0,
            soldier_shadows: f32::INFINITY,
            ssao: 1,
            bloom: 32,
            grass: true,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Soldiers {
    Normal,
    /// Drawn, but standing still: no per-soldier CPU work or uploads.
    Frozen,
    Hidden,
}

/// Which meshes soldiers use. All but `Game` are stand-ins for detailed
/// models: today's soldiers cut into more triangles, so they look the same.
#[derive(Clone, PartialEq, Debug)]
pub enum LodPlan {
    /// The two meshes the game ships with.
    Game,
    /// One mesh of about this many triangles at every distance.
    Flat(u32),
    /// Three meshes and then a flat card.
    Tiers {
        tris: [u32; 3],
        /// Metres at which each mesh gives way to the next.
        bounds: [f32; 3],
        /// At most about this many soldiers get the first mesh: the nearest.
        cap: usize,
    },
}

impl LodPlan {
    /// The level for a soldier `d` metres away who now has level `now`.
    /// `limit` is the distance at which the first level is full.
    pub(crate) fn level(&self, d: f32, now: usize, limit: f32) -> usize {
        // Leaving a level takes a little further than entering it did.
        let within = |i: usize, bound: f32, slack: f32| if now > i { d < bound - slack } else { d <= bound + slack };
        match self {
            LodPlan::Game => !within(0, LOD_DIST, 10.0) as usize,
            LodPlan::Flat(_) => 0,
            LodPlan::Tiers { bounds, .. } => {
                if d <= limit && within(0, bounds[0], bounds[0] * 0.08) {
                    0
                } else {
                    (1..3).find(|&i| within(i, bounds[i], bounds[i] * 0.08)).unwrap_or(3)
                }
            }
        }
    }
}

/// Beyond this many metres soldiers use the simpler mesh.
pub(crate) const LOD_DIST: f32 = 80.0;

/// What the latest frame's soldiers add up to, seen or not.
#[derive(Resource, Clone, Default, Debug)]
pub struct LodCounts {
    /// Soldiers at each level, nearest first.
    pub soldiers: [u32; 4],
    /// Triangles if every one of them is drawn once.
    pub triangles: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_follow_distance_and_do_not_flicker() {
        let tiers = LodPlan::Tiers { tris: [4000, 800, 150], bounds: [25.0, 80.0, 200.0], cap: 150 };
        for (d, level) in [(5.0, 0), (50.0, 1), (150.0, 2), (400.0, 3)] {
            for now in 0..4 {
                assert_eq!(tiers.level(d, now, f32::INFINITY), level, "{d} m from level {now}");
            }
        }
        // At a boundary everyone keeps what they have.
        assert_eq!([1, 2].map(|now| tiers.level(80.0, now, f32::INFINITY)), [1, 2]);
        assert_eq!([0, 1].map(|now| LodPlan::Game.level(80.0, now, f32::INFINITY)), [0, 1]);
        // A full first level sends the rest to the second.
        assert_eq!(tiers.level(20.0, 0, 15.0), 1);
    }
}
