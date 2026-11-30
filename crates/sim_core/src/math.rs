pub use glam::{Vec2, Vec3};

/// Right-hand perpendicular of a forward vector (forward rotated -90 degrees).
#[inline]
pub fn right_of(forward: Vec2) -> Vec2 {
    Vec2::new(forward.y, -forward.x)
}

/// Converts a local offset (x = right, y = forward) to world space.
#[inline]
pub fn local_to_world(offset: Vec2, forward: Vec2) -> Vec2 {
    right_of(forward) * offset.x + forward * offset.y
}

/// Converts a world-space vector to local (x = right, y = forward).
#[inline]
pub fn world_to_local(v: Vec2, forward: Vec2) -> Vec2 {
    Vec2::new(v.dot(right_of(forward)), v.dot(forward))
}

/// Rotates `from` toward `to` by at most `max_angle` radians. Both unit vectors.
pub fn rotate_toward(from: Vec2, to: Vec2, max_angle: f32) -> Vec2 {
    let a = from.y.atan2(from.x);
    let b = to.y.atan2(to.x);
    let mut d = b - a;
    while d > std::f32::consts::PI {
        d -= std::f32::consts::TAU;
    }
    while d < -std::f32::consts::PI {
        d += std::f32::consts::TAU;
    }
    let d = d.clamp(-max_angle, max_angle);
    let r = a + d;
    Vec2::new(r.cos(), r.sin())
}

#[inline]
pub fn safe_norm(v: Vec2, fallback: Vec2) -> Vec2 {
    let l = v.length();
    if l > 1e-5 {
        v / l
    } else {
        fallback
    }
}

/// Distance from point `p` to segment `a`-`b`.
pub fn dist_to_segment(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let ab = b - a;
    let t = if ab.length_squared() > 0.0 {
        ((p - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (a + ab * t).distance(p)
}

/// Distance from `p` to a polyline.
pub fn dist_to_polyline(p: Vec2, pts: &[Vec2]) -> f32 {
    if pts.len() == 1 {
        return p.distance(pts[0]);
    }
    pts.windows(2)
        .map(|w| dist_to_segment(p, w[0], w[1]))
        .fold(f32::MAX, f32::min)
}

/// FNV-1a hasher, stable across platforms and Rust versions.
pub struct Fnv(pub u64);
impl Default for Fnv {
    fn default() -> Self {
        Fnv(0xcbf29ce484222325)
    }
}
impl Fnv {
    pub fn write_u32(&mut self, v: u32) {
        for b in v.to_le_bytes() {
            self.0 ^= b as u64;
            self.0 = self.0.wrapping_mul(0x100000001b3);
        }
    }
    pub fn write_f32(&mut self, v: f32) {
        self.write_u32(v.to_bits());
    }
}
