//! The shape of the land as the 3D view shows it: the simulation's hills with
//! folds and gullies laid over them.
//!
//! The simulation doesn't know about these. They are low enough not to hide
//! anybody whom it can see, and there are none where they would look wrong:
//! on roads, in water and paddies, around buildings and at the map's edge.
use sim_core::mapgen::{MapDef, ValueNoise};
use sim_core::math::dist_to_polyline;
use sim_core::{Terrain, TerrainKind, Vec2, Work};

/// Metres that a fold rises or sinks at most, and that a gully is deep.
const FOLD: f32 = 0.95;
const GULLY: f32 = 1.0;

pub struct Land {
    /// As the simulation's, but for the heights.
    pub shape: Terrain,
    /// Per corner, 0..1: how much of a watercourse runs there.
    pub gullies: Vec<f32>,
}

impl Land {
    pub fn new(map: &MapDef, t: &Terrain) -> Land {
        let level = level_ground(map, t);
        let gullies = gullies(map, t);
        let noise = ValueNoise::new(map.seed ^ 0x466F_6C64);
        let (cols, cell) = (t.cols + 1, t.cell);
        let mut shape = t.clone();
        for (i, h) in shape.heights.iter_mut().enumerate() {
            if level[i] > 0.0 {
                let p = Vec2::new((i % cols) as f32, (i / cols) as f32) * cell;
                *h += (fold(&noise, p) * FOLD - gullies[i] * GULLY) * level[i];
            }
        }
        let gullies = gullies.iter().zip(&level).map(|(g, l)| g * l).collect();
        Land { shape, gullies }
    }
}

/// -1..1: banks and hollows, long in one direction, with smoother stretches in between.
fn fold(noise: &ValueNoise, p: Vec2) -> f32 {
    let bend = Vec2::new(noise.noise(p / 90.0), noise.noise(p / 90.0 + 31.0)) * 26.0;
    let q = p + bend;
    // Longer along one axis than across it, as old terraces and dunes are.
    let long = Vec2::new(q.x * 0.55 + q.y * 0.25, q.y - q.x * 0.35);
    let crease = 1.0 - 2.2 * noise.noise(long / 27.0).abs();
    let small = noise.noise(q / 12.5 + 7.0);
    let much = (noise.noise(p / 130.0 + 91.0) * 1.3 + 0.75).clamp(0.25, 1.0);
    ((crease * 0.72 + small * 0.30) * much).clamp(-1.0, 1.0)
}

/// Per corner: 0 where the ground has to stay as it is, 1 well away from there.
fn level_ground(map: &MapDef, t: &Terrain) -> Vec<f32> {
    let (cols, rows) = (t.cols as i32, t.rows as i32);
    let wild = |x: i32, y: i32| {
        let (cx, cy) = (x.clamp(0, cols - 1) as usize, y.clamp(0, rows - 1) as usize);
        t.work_cell(cx, cy) == Work::None && matches!(t.kind_cell(cx, cy), TerrainKind::Grass | TerrainKind::Forest | TerrainKind::Rough)
    };
    let roads: Vec<(Vec<Vec2>, f32)> = map.roads.iter().map(|r| (r.points.iter().map(|&p| p.into()).collect(), r.width)).collect();
    let smooth = |v: f32| {
        let v = v.clamp(0.0, 1.0);
        v * v * (3.0 - 2.0 * v)
    };
    let mut out = Vec::with_capacity(((cols + 1) * (rows + 1)) as usize);
    for y in 0..=rows {
        for x in 0..=cols {
            // Cells to the nearest one that is not wild; the edge counts as one.
            let mut near = x.min(y).min(cols - x).min(rows - y) as f32;
            'look: for r in 0..4i32 {
                for dy in -r - 1..=r {
                    for dx in -r - 1..=r {
                        if !wild(x + dx, y + dy) {
                            near = near.min(r as f32);
                            break 'look;
                        }
                    }
                }
            }
            let p = Vec2::new(x as f32, y as f32) * t.cell;
            let road = roads.iter().map(|(line, width)| dist_to_polyline(p, line) - width * 0.5).fold(f32::MAX, f32::min);
            out.push(smooth(near / 4.0) * smooth((road - 2.0) / 9.0));
        }
    }
    out
}

/// Lets rain run down the slopes and sees where it gathers.
fn gullies(map: &MapDef, t: &Terrain) -> Vec<f32> {
    let (cols, rows) = (t.cols + 1, t.rows + 1);
    // A little roughness makes it meander.
    let noise = ValueNoise::new(map.seed ^ 0x5261_696E);
    let h: Vec<f32> = (0..cols * rows)
        .map(|i| t.heights[i] + 2.2 * noise.fbm(Vec2::new((i % cols) as f32, (i / cols) as f32) * t.cell / 38.0, 3))
        .collect();
    let mut order: Vec<usize> = (0..h.len()).collect();
    order.sort_by(|&a, &b| h[b].total_cmp(&h[a]));
    let mut water = vec![1.0f32; h.len()];
    let mut out = vec![0.0f32; h.len()];
    for i in order {
        let (x, y) = ((i % cols) as i32, (i / cols) as i32);
        let mut falls = [(0usize, 0.0f32); 8];
        let mut n = 0;
        for (dx, dy) in [(-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)] {
            let (nx, ny) = (x + dx, y + dy);
            if nx < 0 || ny < 0 || nx >= cols as i32 || ny >= rows as i32 {
                continue;
            }
            let j = ny as usize * cols + nx as usize;
            let fall = (h[i] - h[j]) / if dx != 0 && dy != 0 { std::f32::consts::SQRT_2 } else { 1.0 };
            if fall > 0.0 {
                falls[n] = (j, fall);
                n += 1;
            }
        }
        let steepest = falls[..n].iter().map(|f| f.1).fold(0.0, f32::max);
        // Mostly down the steepest way, or it would spread out.
        let total: f32 = falls[..n].iter().map(|f| (f.1 / steepest).powi(12)).sum();
        for &(j, fall) in &falls[..n] {
            water[j] += water[i] * (fall / steepest).powi(12) / total;
        }
        let slope = steepest / t.cell;
        out[i] = ((water[i].ln() - 1.9) / 1.5).clamp(0.0, 1.0) * ((slope - 0.03) / 0.09).clamp(0.0, 1.0);
    }
    // The banks of a gully are a cell wide.
    (0..out.len())
        .map(|i| {
            let (x, y) = (i % cols, i / cols);
            let at = |x: usize, y: usize| out[y.min(rows - 1) * cols + x.min(cols - 1)];
            let sides = at(x.saturating_sub(1), y) + at(x + 1, y) + at(x, y.saturating_sub(1)) + at(x, y + 1);
            (out[i] * 0.55 + sides * 0.18).min(1.0)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim_core::mapgen::{House, Road};

    #[test]
    fn folds_are_low_and_leave_works_alone() {
        let mut map = MapDef::test_field();
        map.roads = vec![Road { points: vec![(400.0, 0.0), (400.0, 800.0)], width: 8.0 }];
        map.houses = vec![House { x: 300.0, y: 300.0, facing: sim_core::mapgen::Facing::East }];
        map.hills[0].height = 40.0;
        let t = map.build();
        let land = Land::new(&map, &t);
        let change = |p: Vec2| (land.shape.height_at(p) - t.height_at(p)).abs();
        for k in 0..80 {
            let y = k as f32 * 10.0;
            assert!(change(Vec2::new(400.0, y)) < 0.01, "the road at {y}");
            assert_eq!(change(Vec2::new(0.0, y)), 0.0, "the map's edge at {y}");
        }
        assert!(change(Vec2::new(300.0, 300.0)) < 0.01, "under the house");
        let all: Vec<f32> = land.shape.heights.iter().zip(&t.heights).map(|(a, b)| (a - b).abs()).collect();
        let most = all.iter().copied().fold(0.0, f32::max);
        assert!((0.4..=FOLD + GULLY).contains(&most), "{most}");
        let deepest = land.gullies.iter().copied().fold(0.0, f32::max);
        assert!((0.5..=1.0).contains(&deepest), "{deepest}");
    }
}
