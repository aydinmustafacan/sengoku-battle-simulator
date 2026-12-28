//! How missiles are aimed and how they fly.
use crate::math::Vec3;
use crate::GRAVITY;
use rand::RngExt;

/// Launch velocity to hit `to` from `from` at `speed`; `high` picks the lofted arc.
pub fn launch_velocity(from: Vec3, to: Vec3, speed: f32, high: bool) -> Option<Vec3> {
    let d = to.truncate() - from.truncate();
    let x = d.length();
    if x < 0.5 {
        return None;
    }
    let y = to.z - from.z;
    let v2 = speed * speed;
    let disc = v2 * v2 - GRAVITY * (GRAVITY * x * x + 2.0 * y * v2);
    if disc < 0.0 {
        return None;
    }
    let root = disc.sqrt();
    let tan = if high { (v2 + root) / (GRAVITY * x) } else { (v2 - root) / (GRAVITY * x) };
    let ang = tan.atan();
    let dir = d / x;
    Some((dir * ang.cos() * speed).extend(ang.sin() * speed))
}

/// A bell curve of the sum of four dice: mean 0, spread about 0.7, never beyond 2.44.
pub fn gauss(rng: &mut impl RngExt) -> f32 {
    (rng.random::<f32>() + rng.random::<f32>() + rng.random::<f32>() + rng.random::<f32>() - 2.0) * 1.22
}
