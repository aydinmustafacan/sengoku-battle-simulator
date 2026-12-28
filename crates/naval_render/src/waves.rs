//! The swell: a few sine waves that the sea's shader draws and the ships ride.
//! The battle knows nothing of them.
use bevy::prelude::*;
use naval_core::{SeaMap, Weather};

pub const COUNT: usize = 4;

/// For `waves.wesl`: wave vector in x and z, height in metres, radians a second.
#[derive(Clone, Copy, Debug)]
pub struct Waves(pub [Vec4; COUNT]);

impl Waves {
    pub fn of(map: &SeaMap, weather: Weather) -> Waves {
        let wind = Vec2::new(map.wind.0, -map.wind.1).normalize_or(Vec2::new(0.8, 0.6));
        let rough = map.swell * if weather == Weather::Rain { 1.35 } else { 1.0 };
        let height = 0.10 + 1.0 * rough;
        // Length in metres, share of the height, and how far off the wind.
        let parts = [(52.0, 0.42, 0.10), (31.0, 0.28, -0.45), (19.0, 0.19, 0.62), (11.0, 0.11, -0.95)];
        Waves(parts.map(|(length, share, off): (f32, f32, f32)| {
            let k = std::f32::consts::TAU / length;
            let way = Vec2::from_angle(off).rotate(wind) * k;
            // Deep water: long waves run faster than short ones.
            Vec4::new(way.x, way.y, height * share, (9.81 * k).sqrt() * 0.8)
        }))
    }

    /// Height of the surface at a place in the rules' axes. `depth` of the water.
    pub fn height(&self, p: Vec2, depth: f32, time: f32) -> f32 {
        let calm = (depth / 6.0).clamp(0.0, 1.0);
        let calm = calm * calm * (3.0 - 2.0 * calm);
        calm * self.0.iter().map(|w| w.z * (w.x * p.x - w.y * p.y - w.w * time).sin()).sum::<f32>()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waves_stay_small_and_flatten_at_the_shore() {
        let mut map = SeaMap::open(800.0, 800.0);
        map.swell = 1.0;
        let w = Waves::of(&map, Weather::Rain);
        let heights: Vec<f32> = (0..500).map(|k| w.height(Vec2::new(k as f32 * 1.7, k as f32), 20.0, k as f32 * 0.3)).collect();
        let most = heights.iter().fold(0.0f32, |a, h| a.max(h.abs()));
        assert!(most > 0.5 && most < 1.6, "{most}");
        assert_eq!(w.height(Vec2::new(33.0, 7.0), 0.0, 4.0), 0.0);
    }
}
