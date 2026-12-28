//! The colours of a map's land. Every map has its own soil and grass, so that
//! no two battlefields look alike.
use crate::stage::hash01;
use bevy::prelude::*;
use sim_core::{MapDef, Season};

/// All of these multiply the colours of the ground's scanned materials.
#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub grass: Vec3,
    /// Hay and other dead grass, and how much more of it than usual, -1..1.
    pub straw: Vec3,
    pub dryness: f32,
    pub earth: Vec3,
    pub rock: Vec3,
    /// Woods on the hills around, as a colour of their own.
    pub canopy: Vec3,
    /// How much of the open ground lies under snow, and under fallen leaves.
    pub snow: f32,
    pub leaves: f32,
    /// Rice from green (0) over ripe (1) to stubble (2).
    pub rice: f32,
}

impl Palette {
    pub fn of(map: &MapDef) -> Palette {
        Palette::new(map.seed, map.season)
    }

    pub fn new(seed: u64, season: Season) -> Palette {
        let r = |salt| hash01(seed as u32, salt);
        // From red clay over brown loam to dark volcanic soil.
        let soils = [Vec3::new(1.22, 0.94, 0.74), Vec3::new(1.0, 1.0, 1.0), Vec3::new(1.12, 1.04, 0.86), Vec3::new(0.72, 0.70, 0.72)];
        let warm = r(201) - 0.5;
        let (tint, dryness, canopy, snow, leaves, rice) = match season {
            Season::Spring => (Vec3::new(0.98, 1.08, 0.94), -0.30, Vec3::new(0.040, 0.066, 0.024), 0.0, 0.0, 0.0),
            Season::Summer => (Vec3::ONE, 0.0, Vec3::new(0.030, 0.052, 0.020), 0.0, 0.0, 0.0),
            Season::Autumn => (Vec3::new(1.20, 0.93, 0.70), 0.22, Vec3::new(0.082, 0.052, 0.018), 0.0, 1.0, 1.0),
            Season::Winter => (Vec3::new(1.25, 1.0, 0.85), 0.55, Vec3::new(0.060, 0.062, 0.060), 1.0, 0.15, 2.0),
        };
        Palette {
            grass: Vec3::new(1.0 + 0.34 * warm, 1.0 + 0.06 * warm, 1.0 - 0.20 * warm) * (0.92 + 0.14 * r(202)) * tint,
            straw: Vec3::new(1.0, 0.97, 0.90),
            dryness: (r(203) - 0.58) * 0.9 + dryness,
            earth: soils[(r(204) * 4.0) as usize % 4],
            rock: Vec3::ONE.lerp(Vec3::new(1.10, 1.0, 0.86), r(205)) * (0.85 + 0.25 * r(206)),
            canopy,
            snow,
            leaves,
            rice,
        }
    }
}
