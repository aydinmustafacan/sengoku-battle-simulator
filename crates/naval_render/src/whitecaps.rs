//! Crests that break in the wind. Each runs on with its wave for a moment, and
//! what it leaves lies on the water when the wave has long passed. They are
//! drawn onto the map of foam.rs, near the camera: further off one can't tell, and
//! the sea's shader makes up its own.
use crate::foam::{BYTES, SIZE, TEXEL};
use crate::scene::Scene;
use crate::waves::Waves;
use crate::world;
use bevy::prelude::*;
use game_core::camera::MainCam;
use game_render::effects::{Effects, Puff};
use game_render::smoke::PuffKind;
use game_render::stage::hash01;

/// Seconds until nothing is left of one.
const LIFE: f32 = 6.0;
/// Metres from the camera to where they have given way to the shader's, and to
/// where they begin to. As in sea.wesl.
const SEEN: f32 = 350.0;
const CLEAR: f32 = 230.0;
/// They break on a square of so many metres, with its middle `AHEAD` of the camera.
const AROUND: f32 = 480.0;
const AHEAD: f32 = 130.0;
/// Metres a second at which they run.
const SPEED: f32 = 6.0;
/// Of all the sea's height, how much a crest must have to break.
const BREAKS: f32 = 0.42;
/// Metres of water below which the surf takes over; see surf.rs.
const DEPTH: f32 = 7.0;
/// Metres from the camera to where wind tears spray off them, and most puffs
/// in the air for that.
const SPRAY_SEEN: f32 = 170.0;
const SPRAY_ROOM: usize = 320;

/// Next to one that began less than so many seconds before, no other breaks,
/// within this share of both their widths.
const FRESH: f32 = 3.0;
const APART: f32 = 0.7;

struct Cap {
    /// Where it began to break, and which way it runs, in the rules' axes.
    at: Vec2,
    way: Vec2,
    /// Half its width in metres, and how many seconds it breaks.
    half: f32,
    runs: f32,
    strength: f32,
    /// No two are torn alike: an angle.
    lumps: f32,
    age: f32,
}

#[derive(Resource, Default)]
pub struct Whitecaps {
    caps: Vec<Cap>,
    /// The middle of the map when it was last looked at.
    middle: Option<Vec2>,
    /// How many more should have begun by now, and how many did.
    due: f32,
    count: u32,
    /// Seconds until the wind tears off more spray.
    wait: f32,
}

/// How many there should be on a square metre, for waves so high.
fn density(most: f32) -> f32 {
    ((most - 0.55) / 1.2).clamp(0.0, 1.0).powf(1.3) / 420.0
}

/// The top of the wave at a place, a few metres along its way, and its height.
fn crest(waves: &Waves, p: Vec2, way: Vec2, time: f32) -> (Vec2, f32) {
    const STEP: f32 = 2.5;
    let height = |p: Vec2| waves.height(p, 20.0, time);
    let mut best = (p, height(p));
    let way = if height(p + way * STEP) > best.1 { way } else { -way };
    for _ in 0..8 {
        let next = best.0 + way * STEP;
        let h = height(next);
        if h <= best.1 {
            break;
        }
        best = (next, h);
    }
    best
}

impl Whitecaps {
    /// Lets one break somewhere around `middle` if a crest there is high enough.
    /// It began `age` seconds ago.
    fn try_one(&mut self, waves: &Waves, depth: impl Fn(Vec2) -> f32, middle: Vec2, now: f32, age: f32) {
        self.count = self.count.wrapping_add(1);
        let r = |salt| hash01(self.count, salt);
        let p = middle + (Vec2::new(r(301), r(302)) - 0.5) * AROUND;
        let turned = Vec2::from_angle((r(303) - 0.5) * 0.7).rotate(waves.way());
        let (at, height) = crest(waves, p, turned, now - age);
        let over = height / waves.most() - BREAKS;
        if over < 0.0 || depth(at) < DEPTH {
            return;
        }
        // Many small ones and a few great ones, on the highest crests.
        let big = (0.25 + 0.9 * r(304).powi(2) + 2.0 * over).min(1.5) * (0.5 + 0.3 * waves.most());
        let half = 1.8 + 5.0 * big;
        // Many places lead to the same crest: it breaks once, not into a heap.
        if self.caps.iter().any(|c| c.age < age + FRESH && c.front().distance(at) < APART * (c.half + half)) {
            return;
        }
        self.caps.push(Cap { at, way: turned, half, runs: 0.45 + 0.75 * big, strength: 0.75 + 0.25 * big, lumps: r(311) * 6.3, age });
    }
}

/// Lets old ones fade and new ones break, by the clock of the waves: they roll
/// on while the battle is paused.
pub fn roll(
    scene: Res<Scene>,
    time: Res<Time>,
    cam: Single<&GlobalTransform, With<MainCam>>,
    mut caps: ResMut<Whitecaps>,
    (mut commands, mut fx): (Commands, ResMut<Effects>),
    puffs: Query<(), With<Puff>>,
) {
    let Some(waves) = &scene.waves else { return };
    let (now, dt) = (time.elapsed_secs_wrapped(), time.delta_secs());
    let depth = |p: Vec2| scene.relief.as_ref().map_or(20.0, |r| -r.height(p));
    let middle = (cam.translation() + cam.forward() * AHEAD).xz();
    let middle = Vec2::new(middle.x, -middle.y);
    let caps = &mut *caps;
    for c in &mut caps.caps {
        c.age += dt;
    }
    caps.caps.retain(|c| c.age < LIFE && (c.at - middle).abs().max_element() < AROUND * 0.6);
    let wanted = density(waves.most()) * AROUND * AROUND;
    // Another part of the sea: it must look as if they had always been there.
    if caps.middle.is_none_or(|m| m.distance(middle) > 80.0) {
        caps.caps.clear();
        for _ in 0..(wanted * TRIES) as u32 {
            let age = hash01(caps.count, 305) * LIFE;
            caps.try_one(waves, depth, middle, now, age);
        }
    }
    caps.middle = Some(middle);
    caps.due += wanted * TRIES / LIFE * dt.min(0.1);
    while caps.due > 1.0 {
        caps.due -= 1.0;
        caps.try_one(waves, depth, middle, now, 0.0);
    }

    // A gale tears the tops off.
    caps.wait -= dt;
    if caps.wait > 0.0 {
        return;
    }
    caps.wait = 0.07;
    let gale = ((waves.most() - 0.9) / 0.8).clamp(0.0, 1.0);
    let mut room = SPRAY_ROOM.saturating_sub(puffs.iter().len());
    let eye = cam.translation();
    for c in caps.caps.iter().filter(|c| c.age < c.runs) {
        let n = fx.next_number();
        let r = |salt| hash01(n, salt);
        let p = c.at + c.way * SPEED * c.age + c.way.perp() * c.half * (r(306) * 1.6 - 0.8);
        let to = world(p, 0.0) - eye;
        // Not behind the camera, where nobody sees it.
        let seen = to.length() < SPRAY_SEEN && to.dot(*cam.forward()) > 0.0;
        if room == 0 || !seen || r(307) > gale * c.strength {
            continue;
        }
        room -= 1;
        let at = world(p, waves.height(p, depth(p), now) + 0.2);
        let drift = world(c.way, 0.0) * (6.0 + 4.0 * r(308)) + Vec3::Y * (1.6 + 2.2 * r(309));
        fx.sized_puff(&mut commands, at, PuffKind::Spray, drift, 1.4 + (0.6 + 2.2 * r(310)) * gale);
    }
}

/// Places to try for each that should break: most crests are too low, or
/// break already.
const TRIES: f32 = 10.0;

impl Whitecaps {
    /// Draws those that the camera may see onto the map.
    pub fn draw(&self, map: &mut [u8], cam: &GlobalTransform) {
        // Wide enough for any window; from above it sees water behind itself, too.
        let (eye, ahead) = (cam.translation(), *cam.forward());
        let ahead = (ahead + cam.up() * 0.6).xz().normalize_or_zero();
        let behind = 20.0 + eye.y;
        for c in &self.caps {
            let to = Vec2::new(c.at.x, -c.at.y) - eye.xz();
            let far = to.dot(ahead) + behind;
            let clear = ((SEEN - to.length().hypot(eye.y)) / (SEEN - CLEAR)).min(1.0);
            if clear > 0.0 && far > 0.0 && to.perp_dot(ahead).abs() < 20.0 + 1.6 * far {
                c.draw(map, clear);
            }
        }
    }
}

/// Places across a cap at which its shape is worked out.
const COLUMNS: usize = 24;

/// Where `from + step * x` lies between `low` and `high`.
fn between(from: f32, step: f32, low: f32, high: f32) -> (f32, f32) {
    if step.abs() < 1e-4 {
        return if from > low && from < high { (f32::MIN, f32::MAX) } else { (0.0, -1.0) };
    }
    let (a, b) = ((low - from) / step, (high - from) / step);
    (a.min(b), a.max(b))
}

impl Cap {
    /// Where it has run to.
    fn front(&self) -> Vec2 {
        self.at + self.way * SPEED * self.age.min(self.runs)
    }

    /// `clear`: how much of it shows, 0 to 1.
    fn draw(&self, map: &mut [u8], clear: f32) {
        let way = Vec2::new(self.way.x, -self.way.y);
        let across = way.perp() / self.half;
        let long = SPEED * self.age.min(self.runs);
        let from = Vec2::new(self.at.x, -self.at.y);
        // Its ends hang back, and there are lumps along it, some ahead of the
        // others and some whiter: how far back, how white when it falls over,
        // and how white what it leaves.
        let bend = 0.45 * self.half;
        let shape: [(f32, f32, f32); COLUMNS] = std::array::from_fn(|k| {
            let v = (k as f32 + 0.5) / COLUMNS as f32 * 2.0 - 1.0;
            let lump = (v * 4.1 + self.lumps).sin() * 0.6 + (v * 9.7 - self.lumps * 3.0).sin() * 0.4;
            let white = clear * self.strength * ((1.0 - v * v) * 1.3).min(1.0) * 255.0;
            let notch = (v * 23.0 + self.lumps * 5.0).sin() * 0.35;
            (bend * v * v - 0.9 * lump - notch, 0.68 * white, (0.44 + 0.20 * lump) * white)
        });
        let (ahead, astern) = (long + TEXEL + 1.25, -bend - 1.25);
        let ends = [ahead, astern].map(|s| from.y + way.y * s);
        let side = across.y.abs() * self.half * self.half;
        let low = ((ends[0].min(ends[1]) - side) / TEXEL).floor() as i32;
        let high = ((ends[0].max(ends[1]) + side) / TEXEL).ceil() as i32;
        for y in low..high {
            // Along a row both places change evenly: only what it covers is
            // looked at.
            let first = Vec2::new(0.5 * TEXEL - from.x, (y as f32 + 0.5) * TEXEL - from.y);
            let (v0, s0) = (first.dot(across), first.dot(way));
            let (v1, s1) = (across.x * TEXEL, way.x * TEXEL);
            let (a, b) = (between(v0, v1, -1.0, 1.0), between(s0, s1, astern, ahead));
            let (left, right) = (a.0.max(b.0).ceil(), a.1.min(b.1).floor());
            let row = y.rem_euclid(SIZE as i32) as usize * SIZE;
            for x in left as i32..=right as i32 {
                let v = v0 + v1 * x as f32;
                let (back, falling, lasting) = shape[(((v + 1.0) * 0.5 * COLUMNS as f32) as usize).min(COLUMNS - 1)];
                let s = s0 + s1 * x as f32 + back;
                if s < 0.0 || s > long + TEXEL {
                    continue;
                }
                let front = ((long + TEXEL - s) / TEXEL).min(1.0);
                // Seconds since it broke here. White where it falls over; behind
                // it soon torn to threads, and those last.
                let since = (self.age - s / SPEED).max(0.0);
                let falls = (1.0 - since / 0.40).max(0.0);
                let left = 1.0 - since / LIFE;
                let white = (falling * falls + lasting * left * left) * front * (0.25 + s / 3.0).min(1.0);
                let t = &mut map[BYTES * (row + x.rem_euclid(SIZE as i32) as usize)];
                // Where two meet, foam gets no thicker than that of the whiter one.
                *t = (*t).max(white as u8);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use naval_core::{SeaMap, Weather};

    fn sea(swell: f32, weather: Weather) -> Waves {
        let mut map = SeaMap::open(800.0, 800.0);
        (map.swell, map.wind) = (swell, (0.5, 0.2));
        Waves::of(&map, weather)
    }

    #[test]
    fn they_break_on_crests_and_not_in_shallows() {
        let waves = sea(0.25, Weather::Rain);
        let mut caps = Whitecaps::default();
        for _ in 0..2000 {
            caps.try_one(&waves, |_| 20.0, Vec2::ZERO, 50.0, 0.0);
        }
        let n = caps.caps.len() as f32;
        // As many as `TRIES` counts on, about.
        assert!((0.5..2.0).contains(&(n * TRIES / 2000.0)), "{n}");
        for c in &caps.caps {
            assert!(waves.height(c.at, 20.0, 50.0) > BREAKS * waves.most() * 0.99);
        }
        caps.caps.clear();
        caps.try_one(&waves, |_| 3.0, Vec2::ZERO, 50.0, 0.0);
        assert!(caps.caps.is_empty());
    }

    #[test]
    fn a_crest_breaks_once_and_not_into_a_heap() {
        let waves = sea(0.25, Weather::Rain);
        let mut caps = Whitecaps::default();
        for _ in 0..2000 {
            caps.try_one(&waves, |_| 20.0, Vec2::ZERO, 50.0, 0.0);
        }
        for (i, a) in caps.caps.iter().enumerate() {
            for b in &caps.caps[..i] {
                assert!(a.at.distance(b.at) >= APART * (a.half + b.half), "{} {}", a.at, b.at);
            }
        }
    }

    #[test]
    fn storms_have_more_and_fog_next_to_none() {
        let [fog, clear, rain] = [Weather::Fog, Weather::Clear, Weather::Rain].map(|w| density(sea(0.25, w).most()));
        assert!(fog < clear * 0.2 && clear < rain * 0.6, "{fog} {clear} {rain}");
    }

    #[test]
    fn white_at_the_front_and_fading_behind() {
        let mut map = [0u8, 0, 128, 128].repeat(SIZE * SIZE);
        let cap = Cap { at: Vec2::new(100.0, -100.0), way: Vec2::X, half: 5.0, runs: 2.0, strength: 1.0, lumps: 0.0, age: 2.0 };
        cap.draw(&mut map, 1.0);
        let at = |x: f32, y: f32| map[BYTES * ((y / TEXEL) as usize * SIZE + (x / TEXEL) as usize)];
        assert!(at(111.0, 100.0) > at(101.0, 100.0) && at(101.0, 100.0) > 20, "{} {}", at(111.0, 100.0), at(101.0, 100.0));
        assert_eq!([at(114.0, 100.0), at(97.0, 100.0), at(106.0, 108.0)], [0; 3]);
    }

    #[test]
    fn the_shader_takes_over_where_they_end() {
        let shader = include_str!("sea.wesl");
        assert!(shader.contains(&format!("const CAPS_SEEN = {SEEN:.1};")) && shader.contains(&format!("const CAPS_CLEAR = {CLEAR:.1};")));
    }
}
