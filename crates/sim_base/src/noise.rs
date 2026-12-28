//! Noise that is the same on every machine, for making maps.
use crate::math::Vec2;

/// Deterministic 2D value noise.
pub struct ValueNoise {
    seed: u64,
}

impl ValueNoise {
    pub fn new(seed: u64) -> Self {
        ValueNoise { seed }
    }
    fn hash(&self, x: i32, y: i32) -> f32 {
        let mut h = self.seed ^ 0x9E3779B97F4A7C15;
        h ^= (x as u64).wrapping_mul(0xBF58476D1CE4E5B9);
        h = h.rotate_left(31).wrapping_mul(0x94D049BB133111EB);
        h ^= (y as u64).wrapping_mul(0xD6E8FEB86659FD93);
        h ^= h >> 29;
        h = h.wrapping_mul(0xBF58476D1CE4E5B9);
        h ^= h >> 32;
        (h & 0xFFFFFF) as f32 / 0xFFFFFF as f32 * 2.0 - 1.0
    }
    pub fn noise(&self, p: Vec2) -> f32 {
        let x0 = p.x.floor();
        let y0 = p.y.floor();
        let tx = p.x - x0;
        let ty = p.y - y0;
        let sx = tx * tx * (3.0 - 2.0 * tx);
        let sy = ty * ty * (3.0 - 2.0 * ty);
        let (ix, iy) = (x0 as i32, y0 as i32);
        let a = self.hash(ix, iy);
        let b = self.hash(ix + 1, iy);
        let c = self.hash(ix, iy + 1);
        let d = self.hash(ix + 1, iy + 1);
        let ab = a + (b - a) * sx;
        let cd = c + (d - c) * sx;
        ab + (cd - ab) * sy
    }
    pub fn fbm(&self, p: Vec2, octaves: u32) -> f32 {
        let mut sum = 0.0;
        let mut amp = 0.5;
        let mut freq = 1.0;
        for _ in 0..octaves {
            sum += self.noise(p * freq) * amp;
            amp *= 0.5;
            freq *= 2.03;
        }
        sum
    }
}
