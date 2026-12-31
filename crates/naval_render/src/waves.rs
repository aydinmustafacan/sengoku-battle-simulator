//! The swell: a few waves with sharp crests that the sea's shader draws and the ships ride.
//! The battle knows nothing of them.
use bevy::prelude::*;
use naval_core::{SeaMap, Weather};

pub const COUNT: usize = 7;
/// How sharp crests are. As in waves.wesl, which says how it works.
const SHARP: f32 = 0.55;

/// For `waves.wesl`: wave vector in x and z, height in metres, radians a second.
#[derive(Clone, Copy, Debug)]
pub struct Waves(pub [Vec4; COUNT]);

impl Waves {
    pub fn of(map: &SeaMap, weather: Weather) -> Waves {
        let wind = Vec2::new(map.wind.0, -map.wind.1).normalize_or(Vec2::new(0.8, 0.6));
        // For the eye alone: how rough the sea is in the rules is up to the map.
        let rough = match weather {
            Weather::Clear => 1.0,
            Weather::Rain => 1.6,
            Weather::Fog => 0.55,
        };
        let height = (0.30 + 3.2 * map.swell) * rough;
        // Length in metres, share of the height, and how far off the wind. Pairs
        // of nearly the same length swell and die down together, in groups.
        let parts = [
            (58.0, 0.24, 0.16),
            (46.0, 0.20, -0.34),
            (33.0, 0.17, 0.58),
            (26.0, 0.14, -0.78),
            (18.5, 0.11, 0.27),
            (14.0, 0.08, -1.15),
            (10.0, 0.06, 1.0),
        ];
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
        let part = |w: &Vec4| {
            let at = w.x * p.x - w.y * p.y - w.w * time;
            w.z * ((at - SHARP * at.cos()).sin() + SHARP * 0.48)
        };
        calm * self.0.iter().map(part).sum::<f32>()
    }

    /// Which way they run, in the rules' axes: with the wind.
    pub fn way(&self) -> Vec2 {
        let sum: Vec2 = self.0.iter().map(|w| w.truncate().truncate().normalize_or_zero() * w.z).sum();
        Vec2::new(sum.x, -sum.y).normalize_or(Vec2::X)
    }

    /// How high the waves are, in metres: sharp crests get a quarter above it at
    /// the very most.
    pub fn most(&self) -> f32 {
        self.0.iter().map(|w| w.z).sum()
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
        // A swell of 1 is three times that of any map.
        assert!(most > 1.5 && most < 5.6, "{most}");
        assert_eq!(w.height(Vec2::new(33.0, 7.0), 0.0, 4.0), 0.0);
    }

    #[test]
    fn crests_are_sharp_and_the_sea_keeps_its_level() {
        let mut map = SeaMap::open(800.0, 800.0);
        map.swell = 0.3;
        let w = Waves::of(&map, Weather::Clear);
        let heights: Vec<f32> = (0..40_000).map(|k| w.height(Vec2::new(k as f32 * 3.7, k as f32 * 1.9), 20.0, 0.0)).collect();
        let mean = heights.iter().sum::<f32>() / heights.len() as f32;
        assert!(mean.abs() < 0.03, "{mean}");
        // Narrow crests stand higher than wide troughs are deep; those of plain
        // sines would be alike.
        let (low, high) = heights.iter().fold((0.0f32, 0.0f32), |(l, h), v| (l.min(*v), h.max(*v)));
        assert!(high > -low * 1.25, "{low} {high}");
    }

    #[test]
    fn weather_makes_the_sea_rougher_or_calmer() {
        let map = SeaMap::open(800.0, 800.0);
        let [fog, clear, rain] = [Weather::Fog, Weather::Clear, Weather::Rain].map(|w| Waves::of(&map, w).most());
        assert!(fog < clear && clear < rain);
    }

    /// Ships would float above the water or in it.
    #[test]
    fn the_shader_draws_the_same_waves() {
        let shader = include_str!("waves.wesl");
        assert!(shader.contains(&format!("const COUNT = {COUNT};")));
        assert!(shader.contains(&format!("const SHARP = {SHARP};")));
    }
}
