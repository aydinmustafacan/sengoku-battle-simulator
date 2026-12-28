//! Sea maps: how deep it is, where land is, how the current runs and the wind
//! blows. Described by a few shapes, like the maps on land.
use serde::{Deserialize, Serialize};
use sim_base::conditions::Season;
use sim_base::math::{dist_to_polyline, dist_to_segment, safe_norm, Vec2};
use sim_base::noise::ValueNoise;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Island {
    pub x: f32,
    pub y: f32,
    pub radius: f32,
    pub height: f32,
}

/// Land along a line, for coasts.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shore {
    pub points: Vec<(f32, f32)>,
    pub width: f32,
    pub height: f32,
}

/// Shallows: the big ships run aground where the small ones pass.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shoal {
    pub x: f32,
    pub y: f32,
    pub radius: f32,
    /// Water left over it, in metres.
    pub depth: f32,
}

/// Water that runs along a line, fastest in its middle.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Current {
    pub points: Vec<(f32, f32)>,
    pub width: f32,
    pub speed: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SeaMap {
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub width: f32,
    pub depth: f32,
    pub seed: u64,
    #[serde(default)]
    pub season: Season,
    /// Where the wind blows to, and how hard: 1 is a strong breeze.
    pub wind: (f32, f32),
    /// 0 for a mirror, 1 for as rough as anyone would fight in.
    pub swell: f32,
    #[serde(default)]
    pub islands: Vec<Island>,
    #[serde(default)]
    pub shores: Vec<Shore>,
    #[serde(default)]
    pub shoals: Vec<Shoal>,
    #[serde(default)]
    pub currents: Vec<Current>,
    /// Seconds from one flood tide to the next; the currents turn with it. 0
    /// for a river, which always runs the same way.
    #[serde(default)]
    pub tide: f32,
}

const SEABED: f32 = -16.0;

impl SeaMap {
    pub fn from_ron(s: &str) -> Result<SeaMap, String> {
        let m: SeaMap = ron::from_str(s).map_err(|e| e.to_string())?;
        if !(400.0..=4000.0).contains(&m.width) || !(400.0..=4000.0).contains(&m.depth) {
            return Err("a sea map is 400 to 4000 m wide and deep".into());
        }
        if m.shores.iter().any(|s| s.points.is_empty()) || m.currents.iter().any(|c| c.points.len() < 2) {
            return Err("a shore needs a point and a current two".into());
        }
        Ok(m)
    }

    /// Open water, for tests.
    pub fn open(width: f32, depth: f32) -> SeaMap {
        SeaMap {
            name: "Open water".into(),
            description: String::new(),
            width,
            depth,
            seed: 1,
            season: Season::Summer,
            wind: (0.0, 0.0),
            swell: 0.0,
            islands: vec![],
            shores: vec![],
            shoals: vec![],
            currents: vec![],
            tide: 0.0,
        }
    }

    /// Where a side draws up its fleet: the south for side 0, the north for 1.
    pub fn deploy_zone(&self, side: u8) -> (Vec2, Vec2) {
        let (x0, x1, h) = (self.width * 0.12, self.width * 0.88, self.depth);
        if side == 0 {
            (Vec2::new(x0, h * 0.06), Vec2::new(x1, h * 0.27))
        } else {
            (Vec2::new(x0, h * 0.73), Vec2::new(x1, h * 0.94))
        }
    }

    /// Height of the ground above the water at any point, also off the map.
    pub fn relief(&self) -> impl Fn(Vec2) -> f32 + '_ {
        let noise = ValueNoise::new(self.seed);
        let shores: Vec<_> = self.shores.iter().map(|s| (line(&s.points), s.width, s.height)).collect();
        let smooth = |t: f32| {
            let t = t.clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        };
        move |p| {
            let ragged = noise.fbm(p / 55.0, 4);
            let mut h = SEABED + 3.0 * noise.fbm(p / 210.0, 3);
            // Land rises steeply from the sea and then levels off, with a
            // skirt of shallows of about a third of its size.
            let mut land = |d: f32, size: f32, height: f32| {
                let t = 1.0 - d / (size * (1.0 + 0.30 * ragged));
                let up = if t > 0.0 {
                    1.2 + (height * (1.0 + 0.8 * ragged) - 1.2).max(0.8) * smooth(t * 1.5)
                } else {
                    1.2 + (SEABED - 1.2) * smooth(-t * size / (size * 0.32 + 18.0))
                };
                h = h.max(up);
            };
            for i in &self.islands {
                land(p.distance(Vec2::new(i.x, i.y)), i.radius, i.height);
            }
            for (points, width, height) in &shores {
                land(dist_to_polyline(p, points), width * 0.5, *height);
            }
            for s in &self.shoals {
                let t = smooth(1.6 * (1.0 - p.distance(Vec2::new(s.x, s.y)) / (s.radius * (1.0 + 0.3 * ragged))));
                h = h.max(SEABED + (-s.depth + 0.5 * ragged - SEABED) * t);
            }
            h
        }
    }

    pub fn build(&self) -> Sea {
        const CELL: f32 = 6.0;
        let (cols, rows) = ((self.width / CELL).ceil() as usize, (self.depth / CELL).ceil() as usize);
        let relief = self.relief();
        let mut heights = Vec::with_capacity((cols + 1) * (rows + 1));
        for j in 0..=rows {
            for i in 0..=cols {
                heights.push(relief(Vec2::new(i as f32, j as f32) * CELL));
            }
        }
        Sea {
            cell: CELL,
            cols,
            rows,
            size: Vec2::new(self.width, self.depth),
            heights,
            wind: Vec2::new(self.wind.0, self.wind.1),
            swell: self.swell,
            currents: self.currents.iter().map(|c| (line(&c.points), c.width, c.speed)).collect(),
            tide: self.tide,
        }
    }
}

fn line(v: &[(f32, f32)]) -> Vec<Vec2> {
    v.iter().map(|&(x, y)| Vec2::new(x, y)).collect()
}

/// The sea of a battle.
#[derive(Clone, Debug)]
pub struct Sea {
    pub cell: f32,
    pub cols: usize,
    pub rows: usize,
    pub size: Vec2,
    /// Ground at the corners of the cells, in metres above the water.
    pub heights: Vec<f32>,
    pub wind: Vec2,
    pub swell: f32,
    currents: Vec<(Vec<Vec2>, f32, f32)>,
    tide: f32,
}

impl Sea {
    pub fn height_at(&self, p: Vec2) -> f32 {
        let q = (p / self.cell).clamp(Vec2::ZERO, Vec2::new(self.cols as f32 - 0.001, self.rows as f32 - 0.001));
        let (x, y) = (q.x as usize, q.y as usize);
        let (fx, fy) = (q.x - x as f32, q.y - y as f32);
        let at = |i: usize, j: usize| self.heights[(y + j) * (self.cols + 1) + x + i];
        (at(0, 0) * (1.0 - fx) + at(1, 0) * fx) * (1.0 - fy) + (at(0, 1) * (1.0 - fx) + at(1, 1) * fx) * fy
    }

    /// Metres of water; negative on land.
    pub fn depth_at(&self, p: Vec2) -> f32 {
        -self.height_at(p)
    }

    pub fn inside(&self, p: Vec2) -> bool {
        p.x >= 0.0 && p.y >= 0.0 && p.x <= self.size.x && p.y <= self.size.y
    }

    pub fn clamp_inside(&self, p: Vec2) -> Vec2 {
        p.clamp(Vec2::splat(5.0), self.size - 5.0)
    }

    /// How the tide runs: 1 at full flood, -1 at full ebb.
    pub fn tide_at(&self, time: f32) -> f32 {
        if self.tide > 0.0 {
            (time / self.tide * std::f32::consts::TAU).cos()
        } else {
            1.0
        }
    }

    pub fn has_tide(&self) -> bool {
        self.tide > 0.0 && !self.currents.is_empty()
    }

    /// Velocity of the water.
    pub fn current_at(&self, p: Vec2, time: f32) -> Vec2 {
        let mut sum = Vec2::ZERO;
        for (points, width, speed) in &self.currents {
            let Some(w) = points.windows(2).min_by(|a, b| dist_to_segment(p, a[0], a[1]).total_cmp(&dist_to_segment(p, b[0], b[1]))) else {
                continue;
            };
            let t = (1.0 - dist_to_segment(p, w[0], w[1]) / (width * 0.5)).max(0.0);
            sum += safe_norm(w[1] - w[0], Vec2::ZERO) * *speed * t.min(0.5) * 2.0;
        }
        if sum == Vec2::ZERO {
            return sum;
        }
        // It slackens where it is shallow, and stops at the shore.
        sum * self.tide_at(time) * (self.depth_at(p) / 4.0).clamp(0.0, 1.0)
    }

    /// Whether land hides one point from another, seen from `height` above the water.
    pub fn hidden(&self, a: Vec2, b: Vec2, height: f32) -> bool {
        let n = (a.distance(b) / 12.0).ceil() as u32;
        (1..n).any(|k| self.height_at(a.lerp(b, k as f32 / n as f32)) > height)
    }

    /// Whether a ship that needs `need` metres of water can go straight from a to b.
    pub fn clear(&self, a: Vec2, b: Vec2, need: f32, width: f32) -> bool {
        let side = safe_norm(b - a, Vec2::X).perp() * width;
        let n = (a.distance(b) / 8.0).ceil().max(1.0) as u32;
        (0..=n).all(|k| {
            let p = a.lerp(b, k as f32 / n as f32);
            [p, p + side, p - side].into_iter().all(|q| self.depth_at(q) >= need)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn islands_rise_from_the_sea_with_shallows_around() {
        let mut m = SeaMap::open(1000.0, 1000.0);
        m.islands = vec![Island { x: 500.0, y: 500.0, radius: 120.0, height: 40.0 }];
        m.shoals = vec![Shoal { x: 150.0, y: 150.0, radius: 90.0, depth: 1.2 }];
        let s = m.build();
        assert!(s.height_at(Vec2::new(500.0, 500.0)) > 15.0);
        assert!(s.depth_at(Vec2::new(900.0, 100.0)) > 10.0);
        let over = s.depth_at(Vec2::new(150.0, 150.0));
        assert!(over > 0.5 && over < 2.0, "{over}");
        assert!(!s.clear(Vec2::new(500.0, 50.0), Vec2::new(500.0, 950.0), 2.0, 5.0));
        assert!(s.hidden(Vec2::new(500.0, 50.0), Vec2::new(500.0, 950.0), 8.0));
        assert!(!s.hidden(Vec2::new(900.0, 50.0), Vec2::new(900.0, 950.0), 8.0));
    }

    #[test]
    fn the_tide_turns_and_rivers_do_not() {
        let mut m = SeaMap::open(1000.0, 1000.0);
        m.currents = vec![Current { points: vec![(0.0, 500.0), (1000.0, 500.0)], width: 300.0, speed: 1.5 }];
        let p = Vec2::new(500.0, 500.0);
        let river = m.build();
        assert!((river.current_at(p, 0.0).x - 1.5).abs() < 1e-4 && river.current_at(p, 400.0) == river.current_at(p, 0.0));
        assert_eq!(river.current_at(Vec2::new(500.0, 900.0), 0.0), Vec2::ZERO);
        m.tide = 600.0;
        let strait = m.build();
        assert!(strait.current_at(p, 0.0).x > 1.4 && strait.current_at(p, 300.0).x < -1.4);
    }
}
