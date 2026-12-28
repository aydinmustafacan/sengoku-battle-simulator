//! The colours of a map's land. Every map has its own soil and grass, so that
//! no two battlefields look alike.
use crate::render3d::hash01;
use bevy::prelude::*;
use sim_core::MapDef;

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
}

impl Palette {
    pub fn of(map: &MapDef) -> Palette {
        let r = |salt| hash01(map.seed as u32, salt);
        // From red clay over brown loam to dark volcanic soil.
        let soils = [Vec3::new(1.22, 0.94, 0.74), Vec3::new(1.0, 1.0, 1.0), Vec3::new(1.12, 1.04, 0.86), Vec3::new(0.72, 0.70, 0.72)];
        let warm = r(201) - 0.5;
        Palette {
            grass: Vec3::new(1.0 + 0.34 * warm, 1.0 + 0.06 * warm, 1.0 - 0.20 * warm) * (0.92 + 0.14 * r(202)),
            straw: Vec3::new(1.0, 0.97, 0.90),
            dryness: (r(203) - 0.58) * 0.9,
            earth: soils[(r(204) * 4.0) as usize % 4],
            rock: Vec3::ONE.lerp(Vec3::new(1.10, 1.0, 0.86), r(205)) * (0.85 + 0.25 * r(206)),
            canopy: Vec3::new(0.030, 0.052, 0.020),
        }
    }
}
