//! What a battle leaves on the water for minutes: soot downwind of ships that
//! burn, and a slick where one went down. It drifts with wind and current. The
//! sea's chart holds it, coarsely, and the sea's shader breaks it up.
//! The battle knows nothing of it.
use crate::sea::{half, CELL};
use bevy::prelude::*;
use game_render::stage::hash01;
use naval_core::{NavalBattle, NavalEvent, Ship};
use naval_session::NavalSession;

/// Seconds until nothing is left of a stain.
const LIFE: f32 = 260.0;
/// Most stains at once; the oldest make way.
const MANY: usize = 500;
/// Seconds of a fire from one stain to the next.
const EVERY: f32 = 2.5;
/// Metres a texel of the chart covers.
const TEXEL: f32 = CELL;
/// Seconds until they are drawn anew.
const REDRAW: f32 = 0.4;
/// The share of the wind's speed at which things drift, in metres a second.
pub const LEEWAY: f32 = 0.35;

/// Ash or oil on the water, in the rules' axes.
struct Stain {
    at: Vec2,
    radius: f32,
    strength: f32,
    age: f32,
}

#[derive(Resource, Default)]
pub struct Stains {
    all: Vec<Stain>,
    /// For each ship where she last was, and how long she has burnt since her
    /// last stain.
    ships: Vec<(Vec2, f32)>,
    /// The battle's time when it was last looked at.
    time: f32,
    count: u32,
    chart: Handle<Image>,
    /// South-west corner of the chart, and its texels.
    corner: Vec2,
    texels: UVec2,
    wait: f32,
}

/// How water and wind carry what floats, in metres a second.
pub fn drift(b: &NavalBattle, at: Vec2) -> Vec2 {
    b.sea.wind * LEEWAY + b.sea.current_at(b.sea.clamp_inside(at), b.time_s())
}

/// Whether the player sees a ship near enough to know of what happens here.
pub fn witnessed(session: &NavalSession, at: Vec2) -> bool {
    let near = |s: &Ship| s.afloat() && session.ship_visible(s.id) && s.pos.distance_squared(at) < 900.0;
    !session.fog_of_war || session.battle.ships.iter().any(near)
}

impl Stains {
    /// They are drawn into the last channel of the sea's chart, whose first texel
    /// has its south-west corner at `corner`. Its rows run north to south.
    pub fn draw_on(&mut self, chart: Handle<Image>, corner: Vec2, texels: UVec2) {
        (self.chart, self.corner, self.texels, self.wait) = (chart, corner, texels, 0.0);
    }

    fn roll(&mut self) -> f32 {
        self.count = self.count.wrapping_add(1);
        hash01(self.count, 340)
    }

    fn add(&mut self, at: Vec2, radius: f32, strength: f32) {
        if self.all.len() >= MANY {
            self.all.remove(0);
        }
        self.all.push(Stain { at, radius, strength, age: 0.0 });
    }

    /// How thick they lie in each texel, 0 to 1.
    fn paint(&self) -> Vec<f32> {
        let (w, h) = (self.texels.x as i32, self.texels.y as i32);
        let mut map = vec![0.0; (w * h) as usize];
        for s in &self.all {
            let old = s.age / LIFE;
            // It spreads, and thins as it does. It comes little by little.
            let spread = s.radius * (1.0 + 1.1 * old) / TEXEL;
            // A small one must not slip between the texels.
            let radius = spread.max(1.3);
            let strength = s.strength * (1.0 - old) * (s.age / 4.0).min(1.0) * (spread / radius).powi(2);
            let c = (s.at - self.corner) / TEXEL;
            let c = Vec2::new(c.x, h as f32 - c.y);
            let (low, high) = ((c - radius).floor().as_ivec2(), (c + radius).ceil().as_ivec2());
            for y in low.y.max(0)..high.y.min(h) {
                for x in low.x.max(0)..high.x.min(w) {
                    let off = (Vec2::new(x as f32, y as f32) + 0.5 - c) / radius;
                    let near = (1.0 - off.length_squared()).max(0.0);
                    // More of it on the same water never makes it quite black.
                    let t = &mut map[(y * w + x) as usize];
                    *t += (1.0 - *t) * strength * near;
                }
            }
        }
        map
    }
}

/// Lets ships leave stains, in 2D as well, and old ones drift and fade.
pub fn spread(session: Res<NavalSession>, mut stains: ResMut<Stains>) {
    let b = &session.battle;
    let st = &mut *stains;
    let dt = (b.time_s() - st.time).max(0.0);
    st.time = b.time_s();
    for s in &mut st.all {
        s.age += dt;
        s.at += drift(b, s.at) * dt;
    }
    st.all.retain(|s| s.age < LIFE);
    let wind = b.sea.wind.normalize_or(Vec2::X);
    st.ships.resize(b.ships.len(), (Vec2::ZERO, 0.0));
    for s in &b.ships {
        let (before, mut burnt) = std::mem::replace(&mut st.ships[s.id as usize], (s.pos, 0.0));
        // None of this may show where a ship is that the player can't see.
        if !session.ship_visible(s.id) || !s.afloat() {
            continue;
        }
        burnt += if s.fire > 0.08 { dt } else { 0.0 };
        let deck = b.deck_of(s.id);
        while burnt > EVERY {
            burnt -= EVERY;
            if burnt > 60.0 {
                continue;
            }
            // Ash falls downwind, the heaviest first.
            let (along, far, aside) = (st.roll(), st.roll(), st.roll() - 0.5);
            let from = before.lerp(s.pos, along);
            let at = from + wind * (far * far * 42.0) + wind.perp() * aside * (5.0 + 16.0 * far);
            st.add(at, 5.0 + 9.0 * far, (0.13 + 0.25 * s.fire) * (1.0 - 0.5 * far) * (deck.length / 30.0).min(1.0));
        }
        st.ships[s.id as usize].1 = burnt;
    }
    for e in &session.frame_events {
        match *e {
            NavalEvent::Explosion { pos } if witnessed(&session, pos.truncate()) => st.add(pos.truncate(), 4.5, 0.14),
            NavalEvent::Sinking { ship } if session.ship_visible(ship) => {
                let (s, deck) = (&b.ships[ship as usize], b.deck_of(ship));
                for k in 0..6 {
                    let along = deck.length * (k as f32 / 5.0 - 0.5);
                    let aside = s.facing.perp() * (st.roll() - 0.5) * deck.beam * 1.6;
                    let radius = deck.beam * (0.9 + 0.6 * st.roll());
                    st.add(s.pos + s.facing * along + aside, radius, 0.36);
                }
            }
            _ => {}
        }
    }
}

/// Draws them, now and then: they change slowly.
pub fn draw(time: Res<Time>, mut stains: ResMut<Stains>, mut images: ResMut<Assets<Image>>, mut blank: Local<bool>) {
    stains.wait -= time.delta_secs();
    if stains.wait > 0.0 || (stains.all.is_empty() && *blank) {
        return;
    }
    stains.wait = REDRAW;
    *blank = stains.all.is_empty();
    let map = stains.paint();
    if let Some(data) = images.get_mut(&stains.chart).as_mut().and_then(|i| i.data.as_mut()) {
        for (texel, thick) in data.as_chunks_mut::<8>().0.iter_mut().zip(map) {
            texel[6..].copy_from_slice(&half(thick).to_le_bytes());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stains_lie_where_they_fell_and_thin_out() {
        let mut stains = Stains { corner: Vec2::splat(-100.0), texels: UVec2::splat(50), ..default() };
        stains.add(Vec2::new(0.0, 60.0), 16.0, 0.5);
        stains.all[0].age = 5.0;
        // Rows run from north to south.
        let at = |map: &[f32], p: Vec2| map[((300.0 - p.y) / TEXEL) as usize * 50 + ((p.x + 100.0) / TEXEL) as usize];
        let map = stains.paint();
        let fresh = at(&map, Vec2::new(0.0, 60.0));
        assert!(fresh > 0.35, "{fresh}");
        assert_eq!([at(&map, Vec2::new(0.0, 20.0)), at(&map, Vec2::new(40.0, 60.0))], [0.0, 0.0]);
        stains.all[0].age = LIFE * 0.8;
        let old = at(&stains.paint(), Vec2::new(0.0, 60.0));
        assert!(old > 0.0 && old < fresh / 2.0, "{old}");
        // At the edge of the sea it is cut off, and a small one still shows.
        stains.all.clear();
        stains.add(Vec2::new(-100.0, 300.0), 30.0, 0.5);
        stains.add(Vec2::new(100.0, 100.0), 3.0, 0.5);
        stains.all[1].age = 5.0;
        assert!(stains.paint().iter().sum::<f32>() > 0.02);
    }

    #[test]
    fn there_are_never_too_many() {
        let mut stains = Stains::default();
        for k in 0..MANY + 20 {
            stains.add(Vec2::splat(k as f32), 5.0, 0.2);
        }
        assert_eq!((stains.all.len(), stains.all[0].at.x), (MANY, 20.0));
    }
}
