//! Waves near land and over shoals. They run the slower the shallower the water
//! is, so they bend round islands, turn towards beaches and break. All that
//! follows from one question, answered here for every place before the battle:
//! when does a wave from the open sea get there? The battle knows nothing of it.
use crate::sea::Relief;
use bevy::prelude::*;

/// Waves that reach land, for the shader.
#[derive(Clone, Copy, Debug)]
pub struct Swell {
    /// Which way they come from the open sea, in the rules' axes.
    pub way: Vec2,
    /// Seconds from one to the next.
    pub period: f32,
    /// Metres from trough to crest before they break.
    pub height: f32,
}

/// Metres a second over deep water. No wave is asked for where it is deeper
/// than `DEEP`, so all the sea beyond can count as equally deep.
const FASTEST: f32 = 8.9;
const DEEP: f32 = 8.1;
/// At the edge of the water. Over land it goes on as slowly, up the beach.
const SLOWEST: f32 = 2.2;

impl Swell {
    /// `most`: how high the waves of the open sea are.
    pub fn new(wind: Vec2, most: f32) -> Swell {
        Swell { way: wind.normalize_or(Vec2::new(0.8, -0.6)), period: 5.5, height: 0.25 + 0.42 * most.min(2.5) }
    }

    /// When a wave would reach a place if all the sea were deep.
    pub fn undisturbed(&self, p: Vec2) -> f32 {
        p.dot(self.way) / FASTEST
    }
}

fn speed(depth: f32) -> f32 {
    (9.81 * depth.max(0.0)).sqrt().clamp(SLOWEST, FASTEST)
}

/// When a wave gets to each corner of the relief, in seconds. Solves
/// |grad t| = 1 / speed by sweeping over the grid in all four directions until
/// nothing changes.
pub fn arrivals(r: &Relief, swell: &Swell) -> Vec<f32> {
    let (w, h) = (r.cols + 1, r.rows + 1);
    let mut t = vec![f32::INFINITY; w * h];
    // It comes in over the edges that the wind blows from.
    for j in 0..h {
        for i in 0..w {
            let upwind = (i == 0 && swell.way.x > 0.0)
                || (i + 1 == w && swell.way.x < 0.0)
                || (j == 0 && swell.way.y > 0.0)
                || (j + 1 == h && swell.way.y < 0.0);
            if upwind && r.at(i, j) < -DEEP {
                t[j * w + i] = swell.undisturbed(r.place(i, j));
            }
        }
    }
    let slow: Vec<f32> = r.heights.iter().map(|&h| r.cell / speed(-h)).collect();
    for _ in 0..12 {
        let mut changed = false;
        for sweep in 0..4 {
            for b in 0..h {
                let j = if sweep & 1 == 0 { b } else { h - 1 - b };
                for a in 0..w {
                    let i = if sweep & 2 == 0 { a } else { w - 1 - a };
                    let k = j * w + i;
                    let x = (if i > 0 { t[k - 1] } else { f32::INFINITY }).min(if i + 1 < w { t[k + 1] } else { f32::INFINITY });
                    let y = (if j > 0 { t[k - w] } else { f32::INFINITY }).min(if j + 1 < h { t[k + w] } else { f32::INFINITY });
                    let (near, far, f) = (x.min(y), x.max(y), slow[k]);
                    let new = if far - near >= f { near + f } else { (near + far + (2.0 * f * f - (far - near).powi(2)).sqrt()) * 0.5 };
                    if new < t[k] - 1e-3 {
                        t[k] = new;
                        changed = true;
                    }
                }
            }
        }
        if !changed {
            break;
        }
    }
    t
}

/// How open a place lies to waves from the sea, 0 to 1: land upwind keeps them off.
fn open(r: &Relief, swell: &Swell, p: Vec2) -> f32 {
    const RAYS: i32 = 3;
    let mut sum = 0.0;
    for k in -RAYS..=RAYS {
        let back = -Vec2::from_angle(k as f32 * 0.22).rotate(swell.way);
        // Land close by lies ahead of a beach, too: look past the beach itself.
        let hit = (2..36).map(|n| n as f32 * 14.0).find(|d| r.height(p + back * *d) > 0.3);
        sum += hit.map_or(1.0, |d| 0.5 * d / 500.0);
    }
    sum / (2 * RAYS + 1) as f32
}

/// What is left of a wave when it gets to each corner, 0 to 1: breaking uses it
/// up. `t`: when it gets there.
fn left(r: &Relief, t: &[f32]) -> Vec<f32> {
    /// Metres of water in which waves break, about; and how far they get then.
    const BREAKING: f32 = 1.8;
    const LASTS: f32 = 30.0;
    let w = r.cols + 1;
    let mut order: Vec<usize> = (0..t.len()).filter(|&k| t[k].is_finite()).collect();
    order.sort_by(|&a, &b| t[a].total_cmp(&t[b]));
    let mut left = vec![1.0f32; t.len()];
    for k in order {
        let (i, j) = (k % w, k / w);
        // It comes from the neighbours that it reached before, the more the earlier.
        let (mut sum, mut all) = (0.0, 0.0);
        let mut from = |there: bool, n: usize| {
            if there && t[n] < t[k] {
                sum += (t[k] - t[n]) * left[n];
                all += t[k] - t[n];
            }
        };
        from(i > 0, k.wrapping_sub(1));
        from(i < r.cols, k + 1);
        from(j > 0, k.wrapping_sub(w));
        from(j < r.rows, k + w);
        if all > 0.0 {
            let breaks = ((BREAKING + r.heights[k]) / 0.6).clamp(0.0, 1.0);
            left[k] = sum / all * (-breaks * r.cell / LASTS).exp();
        }
    }
    left
}

/// For each corner of the relief: how much later than undisturbed a wave gets
/// there, how much of it is
/// left by then, and the gradient of its arrival in seconds a metre.
pub fn chart(r: &Relief, swell: &Swell) -> Vec<[f32; 4]> {
    let t = arrivals(r, swell);
    let left = left(r, &t);
    let w = r.cols + 1;
    let at = |i: usize, j: usize| t[j.min(r.rows) * w + i.min(r.cols)];
    let mut out = Vec::with_capacity(t.len());
    for j in 0..=r.rows {
        for i in 0..=r.cols {
            let (h, p) = (r.at(i, j), r.place(i, j));
            let here = at(i, j);
            // Nowhere for waves to come from.
            if !here.is_finite() {
                out.push([0.0; 4]);
                continue;
            }
            let (l, d) = (i.saturating_sub(1), j.saturating_sub(1));
            let slope = Vec2::new(at(i + 1, j) - at(l, j), at(i, j + 1) - at(i, d))
                / (Vec2::new(((i + 1).min(r.cols) - l) as f32, ((j + 1).min(r.rows) - d) as f32) * r.cell);
            // Only asked for where they show.
            let open = if (-12.0..6.0).contains(&h) { open(r, swell, p) } else { 1.0 };
            // Something always gets round, and up the beach.
            let left = left[j * w + i].max(0.25);
            out.push([here - swell.undisturbed(p), open * left, slope.x, slope.y]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use naval_core::{Island, SeaMap};

    fn relief(height: impl Fn(Vec2) -> f32) -> Relief {
        let (cell, cols, rows) = (8.0, 100, 100);
        let heights = (0..101 * 101).map(|k| height(Vec2::new((k % 101) as f32, (k / 101) as f32) * cell)).collect();
        Relief { corner: Vec2::ZERO, cell, cols, rows, heights, fine: vec![] }
    }

    #[test]
    fn over_deep_water_waves_run_straight() {
        let swell = Swell::new(Vec2::Y, 1.0);
        for [late, open, x, y] in chart(&relief(|_| -16.0), &swell) {
            assert!(late.abs() < 0.05 && open == 1.0 && x.abs() < 0.01 && (y - 1.0 / FASTEST).abs() < 0.01, "{late} {open} {x} {y}");
        }
    }

    #[test]
    fn waves_turn_towards_a_beach() {
        // They come from the south-west, and the beach lies in the north.
        let swell = Swell::new(Vec2::new(1.0, 1.0), 1.0);
        let r = relief(|p| (p.y - 700.0) * 0.08);
        let c = chart(&r, &swell);
        let way = |j: usize| Vec2::new(c[j * 101 + 60][2], c[j * 101 + 60][3]).normalize();
        assert!((way(30).x - 0.707).abs() < 0.05, "{}", way(30));
        assert!(way(86).y > 0.93, "{}", way(86));
    }

    #[test]
    fn behind_an_island_it_is_calmer() {
        let swell = Swell::new(Vec2::Y, 1.0);
        let r = relief(|p| 20.0 - p.distance(Vec2::splat(400.0)) * 0.25);
        let c = chart(&r, &swell);
        let at = |x: usize, y: usize| c[y * 101 + x];
        assert!(at(50, 38)[1] > 0.95 && at(50, 62)[1] < 0.5, "{:?} {:?}", at(50, 38), at(50, 62));
        assert!(at(50, 70)[0] > 1.0, "waves go round it");
    }

    #[test]
    fn a_shoal_uses_waves_up() {
        let swell = Swell::new(Vec2::Y, 1.0);
        let r = relief(|p| -1.0 - (p.distance(Vec2::splat(400.0)) - 80.0).max(0.0) * 0.2);
        let c = chart(&r, &swell);
        let at = |x: usize, y: usize| c[y * 101 + x][1];
        assert!(at(50, 35) > 0.95 && at(50, 50) < 0.5 && at(20, 60) > 0.95, "{} {} {}", at(50, 35), at(50, 50), at(20, 60));
    }

    #[test]
    fn every_map_is_reached() {
        let mut map = SeaMap::open(900.0, 900.0);
        map.islands = vec![Island { x: 450.0, y: 450.0, radius: 100.0, height: 30.0 }];
        let at = map.relief();
        let r = relief(at);
        let t = arrivals(&r, &Swell::new(Vec2::new(-0.3, 0.2), 1.0));
        assert!(t.iter().all(|t| t.is_finite()));
    }
}
