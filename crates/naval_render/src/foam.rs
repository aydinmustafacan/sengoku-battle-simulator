//! White water: wakes, the churn of oars and what splashes leave. Everything
//! near the camera is dabbed onto a small map of the sea every frame, which the
//! sea's shader breaks up into foam; like the shade under soldiers on land. The
//! map also holds how the waves of a wake tilt the water, and says where the water must not show, inside open boats.
use crate::scene::Scene;
use crate::ships::{Afloat, Decks};
use crate::whitecaps::Whitecaps;
use crate::world;
use crate::wreckage::level;
use bevy::asset::RenderAssetUsages;
use bevy::image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use game_core::camera::MainCam;
use game_core::session::SimClock;
use naval_core::math::right_of;
use naval_core::{Fate, DT, SINKING_S};
use naval_session::NavalSession;

/// Texels along a side, and metres they span. The map repeats over the sea, so
/// a place always has the same texel. As in sea.wesl.
pub const SIZE: usize = 1024;
pub const TEXEL: f32 = 0.8;
const SPAN: f32 = SIZE as f32 * TEXEL;
/// Metres from the camera to the middle of the map.
const AHEAD: f32 = 200.0;
/// Bytes in a texel: foam, how near a hull is or whether it is dry in there,
/// and the slope of wakes in x and z.
pub const BYTES: usize = 4;
/// Still water without any foam.
const CALM: [u8; BYTES] = [0, 0, LEVEL as u8, LEVEL as u8];
/// The byte for level water, and the steepest slope that fits. As in sea.wesl.
const LEVEL: f32 = 128.0;
const STEEPEST: f32 = 0.8;

/// Seconds a wake lasts.
const LIFE: f32 = 26.0;
/// Metres a ship goes from one piece of her wake to the next.
const PIECE: f32 = 2.0;
/// How far the arms of a wake spread for each metre the ship goes, and which
/// way their waves run, as the cosine and sine of the angle to her course. The
/// same for every ship, large or small, as Lord Kelvin found.
const SPREAD: f32 = 0.354;
const RUNS: Vec2 = Vec2::new(0.816, 0.578);

#[derive(Resource)]
pub struct FoamMap(pub Handle<Image>);

impl FromWorld for FoamMap {
    fn from_world(world: &mut World) -> Self {
        let extent = Extent3d { width: SIZE as u32, height: SIZE as u32, depth_or_array_layers: 1 };
        let mut image =
            Image::new(extent, TextureDimension::D2, CALM.repeat(SIZE * SIZE), TextureFormat::Rgba8Unorm, RenderAssetUsages::default());
        image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
            address_mode_u: ImageAddressMode::Repeat,
            address_mode_v: ImageAddressMode::Repeat,
            ..ImageSamplerDescriptor::linear()
        });
        FoamMap(world.resource_mut::<Assets<Image>>().add(image))
    }
}

/// Water stirred up somewhere, in the rules' axes.
struct Stir {
    at: Vec2,
    radius: f32,
    strength: f32,
    age: f32,
    life: f32,
}

/// A piece of a ship's wake: what her bow and stern did to the water when she
/// was there.
struct Piece {
    ship: usize,
    bow: Vec2,
    stern: Vec2,
    facing: Vec2,
    /// Half her beam.
    half: f32,
    /// From one crest of her waves to the next. The same all along the wake, or
    /// its waves would break up whenever she changes speed.
    length: f32,
    speed: f32,
    strength: f32,
    /// How far she had gone.
    gone: f32,
    age: f32,
}

/// Waves that run outwards from where something struck the water.
struct Ring {
    at: Vec2,
    /// 1 for a cannonball.
    big: f32,
    age: f32,
}

/// Most of them at once.
const RINGS: usize = 40;

impl Ring {
    fn life(&self) -> f32 {
        3.2 + 1.6 * self.big
    }

    /// A few waves in a band that runs outwards and dies away.
    fn draw(&self, map: &mut [u8]) {
        const RUNS: f32 = 3.4;
        let long = 2.6 + 0.9 * self.big;
        let out = 0.8 + RUNS * self.age;
        let band = long * 1.3;
        let left = 1.0 - self.age / self.life();
        let steep = 0.62 * self.big.min(1.4) * left * left;
        let c = world_xz(self.at) / TEXEL;
        let r = (out + band) / TEXEL;
        let (low, high) = ((c - r).floor().as_ivec2(), (c + r).ceil().as_ivec2());
        for y in low.y..high.y {
            let row = y.rem_euclid(SIZE as i32) as usize * SIZE;
            for x in low.x..high.x {
                let off = (Vec2::new(x as f32, y as f32) + 0.5 - c) * TEXEL;
                let far = off.length();
                let t = (far - out) / band;
                if t.abs() >= 1.0 || far < 0.1 {
                    continue;
                }
                let near = (1.0 - t * t) * (1.0 - t * t);
                let (down, up) = ((far - out) / long * std::f32::consts::TAU).sin_cos();
                let at = BYTES * (row + x.rem_euclid(SIZE as i32) as usize);
                let tilt = off / far * (-down * near * steep * 127.0 / STEEPEST);
                map[at] = map[at].saturating_add((up.max(0.0) * near * left * left * left * 150.0) as u8);
                map[at + 2] = (map[at + 2] as f32 + tilt.x + 0.5) as u8;
                map[at + 3] = (map[at + 3] as f32 + tilt.y + 0.5) as u8;
            }
        }
    }
}

#[derive(Resource, Default)]
pub struct Foam {
    rings: Vec<Ring>,
    stirs: Vec<Stir>,
    wakes: Vec<Piece>,
    /// Where each ship last left a piece of her wake, and how far she has gone.
    last: Vec<(Vec2, f32)>,
    /// The battle's time when it was last looked at, in seconds.
    time: f32,
}

impl Foam {
    /// A splash as wide as `radius`.
    pub fn splash(&mut self, at: Vec2, radius: f32) {
        self.churn(at, radius, 0.6);
    }

    /// Waves that run outwards; `big` is 1 for a cannonball.
    pub fn ring(&mut self, at: Vec2, big: f32) {
        if self.rings.len() < RINGS {
            self.rings.push(Ring { at, big, age: 0.0 });
        }
    }

    /// Water stirred less than by a splash, or more. Where many overlap they add up.
    pub fn churn(&mut self, at: Vec2, radius: f32, strength: f32) {
        self.stirs.push(Stir { at, radius, strength, age: 0.0, life: 3.0 + radius * 1.5 });
    }
}

/// Lays down wakes behind the ships and lets old ones fade.
pub fn stir(clock: Res<SimClock>, session: Res<NavalSession>, mut foam: ResMut<Foam>) {
    // The battle's own time, whatever its speed.
    let now = session.battle.time_s() + clock.alpha * DT;
    let dt = (now - foam.time).max(0.0);
    foam.time = now;
    foam.stirs.retain_mut(|s| {
        s.age += dt;
        s.age < s.life
    });
    foam.rings.retain_mut(|r| {
        r.age += dt;
        r.age < r.life()
    });
    foam.wakes.retain_mut(|w| {
        w.age += dt;
        w.age < LIFE
    });
    let ships = &session.battle.ships;
    if foam.last.len() != ships.len() {
        foam.last = ships.iter().map(|s| (s.pos, 0.0)).collect();
    }
    for (i, s) in ships.iter().enumerate() {
        let at = session.ship_pose(s.id, &clock).0;
        let (from, gone) = foam.last[i];
        let way = at - from;
        let far = way.length();
        // One that comes out of the fog must not show where she was in it.
        if !s.afloat() || !session.ship_visible(s.id) || far > 40.0 {
            foam.last[i].0 = at;
            continue;
        }
        let deck = session.battle.deck_of(s.id);
        let speed = s.velocity().dot(s.facing).max(0.0);
        let strength = (speed / 3.6).min(1.0) * (0.55 + 0.45 * (deck.beam / 10.0).min(1.0));
        // At high speed she goes further than one piece in a frame.
        let pieces = (far / PIECE) as usize;
        for k in 1..=pieces {
            let along = k as f32 * PIECE / far;
            let mid = from + way * along;
            foam.wakes.push(Piece {
                ship: i,
                bow: mid + s.facing * deck.length * 0.47,
                stern: mid - s.facing * deck.length * 0.44,
                facing: s.facing,
                half: deck.beam * 0.5,
                length: (deck.length * 0.2).clamp(4.2, 6.5),
                speed,
                strength,
                gone: gone + k as f32 * PIECE,
                age: dt * (1.0 - along),
            });
            foam.last[i] = (mid, gone + k as f32 * PIECE);
        }
    }
}

/// Draws all of it onto the map.
pub fn draw(
    map: Res<FoamMap>,
    (foam, caps): (Res<Foam>, Res<Whitecaps>),
    session: Res<NavalSession>,
    clock: Res<SimClock>,
    (decks, scene, time): (Res<Decks>, Res<Scene>, Res<Time>),
    ships: Query<&Afloat>,
    cam: Single<&GlobalTransform, With<MainCam>>,
    mut images: ResMut<Assets<Image>>,
) {
    let Some(mut image) = images.get_mut(&map.0) else { return };
    let Some(texels) = image.data.as_mut() else { return };
    texels.as_chunks_mut::<BYTES>().0.fill(CALM);
    let middle = (cam.translation() + cam.back() * -AHEAD).xz();
    let near = |p: Vec2| (Vec2::new(p.x, -p.y) - middle).abs().max_element() < SPAN * 0.5 - 16.0;
    let dab = |texels: &mut [u8], p: Vec2, radius: f32, strength: f32| {
        if near(p) {
            whiten(texels, Vec2::new(p.x, -p.y), radius, strength);
        }
    };
    caps.draw(texels, &cam);
    for s in &foam.stirs {
        let left = 1.0 - s.age / s.life;
        dab(texels, s.at, s.radius * (0.6 + 0.8 * (1.0 - left)), s.strength * left * left);
    }
    for r in foam.rings.iter().filter(|r| near(r.at)) {
        r.draw(texels);
    }
    for w in &foam.wakes {
        let left = 1.0 - w.age / LIFE;
        if w.strength < 0.05 || !near(w.stern) {
            continue;
        }
        // Old pieces are so wide that every other one will do.
        let old = w.age > 11.0;
        if old && (w.gone / PIECE).round() as u32 % 2 == 1 {
            continue;
        }
        let apart = if old { 2.0 * PIECE } else { PIECE };
        // Her stern leaves churned water: white at first, then only pale.
        let wide = w.half * 0.75 + 1.4 + w.age * 0.09;
        let churned = 0.55 * (-w.age / 5.0).exp() + 0.24 * left;
        // Pieces overlap, the more the wider they are.
        dab(texels, w.stern, wide, w.strength * churned * 1.5 * apart / (wide + 0.5));
        // Her bow sends out waves to both sides. They lie in step behind each
        // other and follow her: the pattern stays with the ship.
        let since = foam.last[w.ship].1 - w.gone;
        let out = w.half * 0.45 + w.speed * w.age * SPREAD;
        let wide = 2.9 + w.age * 0.10;
        let share = 1.9 * apart / wide * w.strength;
        for side in [-1.0, 1.0] {
            let right = right_of(w.facing) * side;
            let run = w.facing * RUNS.x + right * RUNS.y;
            let turn = std::f32::consts::TAU / w.length;
            let ripple = Ripple {
                at: world_xz(w.bow + right * out),
                radius: wide,
                way: world_xz(run) * turn,
                phase: turn * (out * RUNS.y + since * RUNS.x),
                slope: 0.58 * share * left,
                foam: 1.0 * share * (-w.age / 5.0).exp(),
            };
            ripple.draw(texels);
        }
    }
    for a in &ships {
        let s = &session.battle.ships[a.ship as usize];
        if !s.afloat() || !session.ship_visible(s.id) {
            continue;
        }
        let (at, facing) = session.ship_pose(s.id, &clock);
        let (deck, right) = (session.battle.deck_of(s.id), right_of(facing));
        let speed = (s.velocity().length() / 3.6).min(1.0);
        // How far under she is, from 0 to 1.
        let under = match s.fate {
            Fate::Sinking(since) => ((session.battle.tick.saturating_sub(since)) as f32 * DT / SINKING_S).min(1.0),
            _ => 0.0,
        };
        let going_down = under > 0.0;
        if deck.deck < 1.0 && !going_down && (Vec2::new(at.x, -at.y) - middle).length() < SPAN * 0.4 {
            // Just under her floor, as she lies on the waves.
            let lies = decks.at[a.ship as usize];
            let (seat, up) = (lies.transform_point(Vec3::Y * (deck.deck - 0.2)), lies.up());
            let floods = |off: Vec2| {
                let floor = seat.y - (up.x * off.x - up.z * off.y) / up.y;
                level(&scene, world(at + off, 0.0), time.elapsed_secs_wrapped()) > floor
            };
            keep_dry(texels, at, facing, Vec2::new(deck.beam * 0.5 - 0.22, deck.length * 0.5 - 0.7), floods);
        }
        // How near the water is to her side.
        if (Vec2::new(at.x, -at.y) - middle).abs().max_element() < SPAN * 0.5 - 40.0 {
            hug(texels, at, facing, Vec2::new(deck.beam * 0.445, deck.length * 0.5), 1.0 - under);
        }
        // Along the hull, most at the bow.
        let n = (deck.length / 1.6) as i32;
        for k in 0..=n {
            let t = k as f32 / n as f32 * 2.0 - 1.0;
            let wide = deck.beam * 0.5 * (1.0 - t.abs().powi(4) * 0.8);
            // The sea closes over a sinking hull from her sides.
            let wide = wide * (1.0 - under);
            let strength = if going_down { 0.45 * (1.0 - under) } else { 0.16 + speed * (0.22 + 0.5 * t.max(0.0).powi(2)) };
            for side in [-1.0, 1.0] {
                dab(texels, at + facing * t * deck.length * 0.5 + right * side * (wide + 0.3), 1.1, strength);
            }
        }
        // Oars leave a row of rings each time they come out.
        if s.stroke > 0.1 {
            let pull = (a.phase * std::f32::consts::TAU).cos().max(0.0) * s.stroke;
            let reach = deck.beam * 0.5 + if deck.beam < 4.0 { 1.5 } else { 2.6 };
            let oars = (deck.oars / 2).min(12);
            for k in 0..oars {
                let along = (k as f32 + 0.5) / oars as f32 * 0.72 - 0.42;
                for side in [-1.0, 1.0] {
                    dab(texels, at + facing * along * deck.length + right * side * reach, 1.0, 0.42 * pull);
                }
            }
        }
    }
}

/// The rules' axes on the map: its rows run south.
fn world_xz(p: Vec2) -> Vec2 {
    Vec2::new(p.x, -p.y)
}

/// A round patch of waves, highest in its middle. Many together make a train.
struct Ripple {
    at: Vec2,
    radius: f32,
    /// Which way they run, as long as the phase turns in a metre.
    way: Vec2,
    /// In its middle; 0 is a crest.
    phase: f32,
    slope: f32,
    /// How white the crests are.
    foam: f32,
}

impl Ripple {
    fn draw(&self, map: &mut [u8]) {
        let (c, r) = (self.at / TEXEL, self.radius / TEXEL);
        let (low, high) = ((c.y - r).floor() as i32, (c.y + r).ceil() as i32);
        // From one texel to the next the phase turns by the same angle: that
        // needs no sine for each.
        let step = Vec2::from_angle(self.way.x * TEXEL);
        let tilt = self.way.normalize_or_zero() * self.slope * 127.0 / STEEPEST;
        for y in low..high {
            // Only as far to both sides as the patch is wide here.
            let up = (y as f32 + 0.5 - c.y) / r;
            let reach = r * (1.0 - up * up).max(0.0).sqrt();
            let (left, right) = ((c.x - reach - 0.5).ceil() as i32, (c.x + reach - 0.5).floor() as i32);
            let first = (Vec2::new(left as f32, y as f32) + 0.5 - c) * TEXEL;
            let mut wave = Vec2::from_angle(self.phase + first.dot(self.way));
            let row = y.rem_euclid(SIZE as i32) as usize * SIZE;
            for x in left..=right {
                let off = (x as f32 + 0.5 - c.x) / r;
                let near = (1.0 - up * up - off * off).max(0.0);
                let near = near * near;
                let at = BYTES * (row + x.rem_euclid(SIZE as i32) as usize);
                let t = &mut map[at..at + BYTES];
                let white = self.foam * near * (0.25 + 0.75 * wave.x.max(0.0));
                t[0] = t[0].saturating_add((white * 255.0) as u8);
                // Downhill in front of a crest.
                let down = -wave.y * near * tilt;
                t[2] = (t[2] as f32 + down.x + 0.5) as u8;
                t[3] = (t[3] as f32 + down.y + 0.5) as u8;
                wave = wave.rotate(step);
            }
        }
    }
}

/// Whitens a round spot, most in its middle. Spots add up.
fn whiten(map: &mut [u8], at: Vec2, radius: f32, strength: f32) {
    let (c, r) = (at / TEXEL, (radius / TEXEL).max(1.0));
    let (low, high) = ((c - r).floor().as_ivec2(), (c + r).ceil().as_ivec2());
    for y in low.y..high.y {
        for x in low.x..high.x {
            let off = (Vec2::new(x as f32, y as f32) + 0.5 - c) / r;
            let near = 1.0 - off.length_squared();
            if near > 0.0 {
                let wrap = |v: i32| v.rem_euclid(SIZE as i32) as usize;
                let v = &mut map[BYTES * (wrap(y) * SIZE + wrap(x))];
                *v = v.saturating_add((strength * near * 255.0) as u8);
            }
        }
    }
}

/// Metres from a ship's side to where the water no longer shows that she is there.
const HUG: f32 = 2.8;

/// Marks the water around a hull, most at her side. Shares its channel with
/// `keep_dry`, and stays below what means dry there.
fn hug(map: &mut [u8], at: Vec2, facing: Vec2, half: Vec2, strength: f32) {
    let c = Vec2::new(at.x, -at.y) / TEXEL;
    let (right, ahead) = (right_of(facing), facing);
    let box_ = (right.abs() * (half.x + HUG) + ahead.abs() * (half.y + HUG)) / TEXEL;
    let (low, high) = ((c - box_).floor().as_ivec2(), (c + box_).ceil().as_ivec2());
    for y in low.y..high.y {
        for x in low.x..high.x {
            let off = (Vec2::new(x as f32, y as f32) + 0.5) * TEXEL - Vec2::new(at.x, -at.y);
            let off = Vec2::new(off.x, -off.y);
            let along = off.dot(ahead) / half.y;
            // A sharp bow and a blunt stern.
            let t = along.clamp(-1.0, 1.0);
            let wide = half.x * (1.0 - if t > 0.0 { 0.95 * t.powi(5) } else { 0.22 * t.powi(4) });
            let away = (off.dot(right).abs() - wide).max((along.abs() - 1.0) * half.y).max(0.0);
            let near = (1.0 - away / HUG) * strength;
            if near > 0.0 {
                let wrap = |v: i32| v.rem_euclid(SIZE as i32) as usize;
                let v = &mut map[BYTES * (wrap(y) * SIZE + wrap(x)) + 1];
                *v = (*v).max((near * 63.0) as u8);
            }
        }
    }
}

/// Marks the inside of a hull, `half` as wide and long: above one half is dry.
/// Only where water stands above her floor, which `floods` tells: elsewhere she
/// hides it herself, and in a trough one could look through the hole under her.
fn keep_dry(map: &mut [u8], at: Vec2, facing: Vec2, half: Vec2, floods: impl Fn(Vec2) -> bool) {
    let (c, reach) = (Vec2::new(at.x, -at.y) / TEXEL, half.y / TEXEL + 2.0);
    let (low, high) = ((c - reach).floor().as_ivec2(), (c + reach).ceil().as_ivec2());
    let right = right_of(facing);
    for y in low.y..high.y {
        for x in low.x..high.x {
            let off = (Vec2::new(x as f32, y as f32) + 0.5) * TEXEL - Vec2::new(at.x, -at.y);
            let off = Vec2::new(off.x, -off.y);
            let along = off.dot(facing) / half.y;
            // Hulls taper towards both ends.
            let wide = half.x * (1.0 - along.abs().min(1.0).powi(4));
            let inside = (wide - off.dot(right).abs()).min((1.0 - along.abs()) * half.y);
            let dry = 0.5 + 0.5 * inside / TEXEL;
            if dry > 0.0 && floods(off) {
                let wrap = |v: i32| v.rem_euclid(SIZE as i32) as usize;
                let v = &mut map[BYTES * (wrap(y) * SIZE + wrap(x)) + 1];
                *v = (*v).max((dry.min(1.0) * 255.0) as u8);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boats_stay_dry_inside_and_foam_adds_up() {
        let mut map = CALM.repeat(SIZE * SIZE);
        let texel = |p: Vec2| {
            let at = (Vec2::new(p.x, -p.y) / TEXEL).floor().as_ivec2();
            BYTES * (at.y.rem_euclid(SIZE as i32) as usize * SIZE + at.x.rem_euclid(SIZE as i32) as usize)
        };
        let at = Vec2::new(100.0, 60.0);
        keep_dry(&mut map, at, Vec2::X, Vec2::new(1.2, 6.0), |_| true);
        assert!(map[texel(at) + 1] > 128 && map[texel(at + Vec2::X * 4.0) + 1] > 128);
        assert_eq!(map[texel(at + Vec2::Y * 4.0) + 1], 0);
        hug(&mut map, at, Vec2::X, Vec2::new(1.3, 7.0), 1.0);
        let side = map[texel(at + Vec2::Y * 2.0) + 1];
        assert!(side > 30 && side < 128, "wet, but near her: {side}");
        assert!(map[texel(at) + 1] > 128, "still dry inside");
        assert_eq!(map[texel(at + Vec2::Y * 6.0) + 1], 0);
        whiten(&mut map, Vec2::new(at.x, -at.y), 3.0, 0.4);
        let once = map[texel(at)];
        whiten(&mut map, Vec2::new(at.x, -at.y), 3.0, 0.4);
        assert!(once > 60 && map[texel(at)] > once);
    }

    #[test]
    fn rings_run_outwards_and_die_away() {
        let slope = |age: f32, far: f32| {
            let mut map = CALM.repeat(SIZE * SIZE);
            Ring { at: Vec2::new(100.0, -100.0), big: 1.0, age }.draw(&mut map);
            let row = (100.0 / TEXEL) as usize * SIZE;
            let most = |from: f32, to: f32| {
                ((from / TEXEL) as usize..(to / TEXEL) as usize).map(|x| map[BYTES * (row + x) + 2].abs_diff(LEVEL as u8)).max().unwrap()
            };
            most(100.0 + far - 3.0, 100.0 + far + 3.0)
        };
        assert!(slope(0.5, 2.5) > 25 && slope(0.5, 11.0) == 0, "near at first");
        assert!(slope(3.0, 11.0) > 3 && slope(3.0, 1.0) == 0, "then further out");
        assert!(slope(3.0, 11.0) < slope(0.5, 2.5));
    }

    #[test]
    fn waves_of_a_wake_slope_both_ways_and_foam_on_their_crests() {
        let mut map = CALM.repeat(SIZE * SIZE);
        let texel = |p: Vec2| {
            let at = (p / TEXEL).floor().as_ivec2();
            BYTES * (at.y as usize * SIZE + at.x as usize)
        };
        let at = Vec2::splat(100.4);
        // Waves of 8 m that run along x, with a crest in the middle.
        let ripple = Ripple { at, radius: 9.0, way: Vec2::X * std::f32::consts::TAU / 8.0, phase: 0.0, slope: 0.3, foam: 0.5 };
        ripple.draw(&mut map);
        let (front, back) = (map[texel(at + Vec2::X * 1.6) + 2], map[texel(at - Vec2::X * 1.6) + 2]);
        assert!(front < 118 && back > 138, "falls in front and rises behind: {front} {back}");
        assert!(map[texel(at)].saturating_sub(40) > map[texel(at + Vec2::X * 4.0)], "white on the crest");
        assert_eq!(map[texel(at) + 3], LEVEL as u8, "level along the crest");
        assert_eq!(map[texel(at + Vec2::Y * 12.0)..][..BYTES], CALM);
    }
}
