//! Houses that catch fire where men fight around them, burn, and fall in.
//!
//! Only for the eye: to the simulation a ruin stands in the way as the house
//! did. The fires go on while either view is open, like the traces.
use crate::effects::{Effects, HouseFire};
use crate::nature::{burnt_tint, NatureModels, Plant, Planted};
use crate::render3d::hash01;
use bevy::mesh::MeshTag;
use bevy::prelude::*;
use game_core::args::CliArgs;
use game_core::session::{BattleSession, SimClock};
use sim_core::{Battle, BattleEvent, MissileKind, UnitId, Weather};

/// Seconds between two looks at who fights near a house.
const STEP: f32 = 0.5;
/// How near is near, in metres from the middle of a house.
const NEAR: f32 = 24.0;
/// Fighting that sets a house alight, in seconds of one man: a company for
/// half a minute.
const ENOUGH: f32 = 1500.0;
/// Seconds after which the roof falls in, and after which the flames are out.
pub const FALLS: f32 = 70.0;
const OUT: f32 = 170.0;

#[derive(Clone, Copy, Debug)]
pub struct House {
    pub at: Vec2,
    /// Fighting seen around it so far.
    heat: f32,
    /// Seconds since it caught fire.
    pub burning: Option<f32>,
}

impl House {
    /// How strongly it burns, 0 to 1.
    pub fn flames(&self) -> f32 {
        let Some(t) = self.burning else { return 0.0 };
        let grown = (t / 28.0).clamp(0.0, 1.0);
        // The fall smothers part of it; the rest burns itself out.
        let left = if t < FALLS { 1.0 } else { 0.62 * (1.0 - (t - FALLS) / (OUT - FALLS)).max(0.0) };
        grown.sqrt() * left
    }

    /// How thickly it smokes. A ruin smoulders on to the end.
    pub fn smoke(&self) -> f32 {
        self.burning.map_or(0.0, |t| (t / 12.0).min(1.0) * if t < OUT { 1.0 } else { 0.30 })
    }

    pub fn fallen(&self) -> bool {
        self.burning.is_some_and(|t| t > FALLS)
    }
}

#[derive(Resource, Default)]
pub struct Blazes {
    pub houses: Vec<House>,
    tick: u64,
    seed: u64,
    wait: f32,
}

impl Blazes {
    fn begin(&mut self, b: &Battle, alight: bool) {
        let cell = b.terrain.cell;
        let houses = b.setup.map.houses.iter().enumerate().map(|(k, h)| {
            let (min, max) = h.footprint(cell);
            // One after another.
            House { at: (min + max) * 0.5, heat: 0.0, burning: alight.then_some(34.0 * k as f32) }
        });
        *self = Blazes { houses: houses.collect(), seed: b.setup.seed, ..default() };
    }

    /// Whether these are from another battle.
    fn is_stale(&self, b: &Battle) -> bool {
        b.tick < self.tick || self.seed != b.setup.seed || self.houses.len() != b.setup.map.houses.len()
    }

    /// `dt` seconds of battle. Fights that the player can't see would give
    /// themselves away by the smoke.
    fn spread(&mut self, b: &Battle, dt: f32, seen: impl Fn(UnitId) -> bool) {
        // Wet thatch doesn't catch.
        if b.setup.weather == Weather::Rain {
            return;
        }
        for (k, h) in self.houses.iter_mut().enumerate() {
            if let Some(t) = &mut h.burning {
                *t += dt;
                continue;
            }
            for u in b.units.iter().filter(|u| u.alive > 0 && u.centroid.distance(h.at) < NEAR * 3.0 && seen(u.id)) {
                let near = |s: &&u32| {
                    let s = &b.soldiers[**s as usize];
                    s.alive() && s.target.is_some() && s.pos.distance_squared(h.at) < NEAR * NEAR
                };
                h.heat += dt * u.soldiers.iter().filter(near).count() as f32;
            }
            if h.heat > ENOUGH * (0.6 + 1.0 * hash01(k as u32 ^ self.seed as u32, 210)) {
                h.burning = Some(0.0);
            }
        }
    }
}

/// Runs in both views.
pub fn spread(session: Res<BattleSession>, clock: Res<SimClock>, time: Res<Time>, cli: Option<Res<CliArgs>>, mut blazes: ResMut<Blazes>) {
    let b = &session.battle;
    if blazes.is_stale(b) {
        blazes.begin(b, cli.is_some_and(|c| c.has("--burn")));
    }
    blazes.tick = b.tick;
    for e in &session.frame_events {
        // Burning wads and stray shots.
        let BattleEvent::Impact { pos, kind: MissileKind::Bullet } = e else { continue };
        for h in blazes.houses.iter_mut().filter(|h| h.at.distance(*pos) < 12.0) {
            h.heat += 12.0;
        }
    }
    if !clock.paused {
        blazes.wait += time.delta_secs() * clock.speed;
    }
    if blazes.wait > STEP {
        let dt = std::mem::take(&mut blazes.wait);
        blazes.spread(b, dt, |u| session.unit_visible(u));
    }
}

/// Lights the houses in the scene, blackens them and lets them fall in.
pub(crate) fn show(
    blazes: Res<Blazes>,
    models: Res<NatureModels>,
    effects: Res<Effects>,
    mut commands: Commands,
    lit: Query<&HouseFire>,
    mut q: Query<(&mut Planted, &Transform, &mut Mesh3d, &mut MeshTag)>,
) {
    if blazes.houses.iter().all(|h| h.burning.is_none()) {
        return;
    }
    let mut burning: Vec<bool> = vec![false; blazes.houses.len()];
    lit.iter().for_each(|f| burning[f.house] = true);
    for (mut p, tf, mut mesh, mut tag) in &mut q {
        if p.outside || !matches!(p.plant, Plant::Farmhouse | Plant::Ruin) {
            continue;
        }
        let at = Vec2::new(tf.translation.x, -tf.translation.z);
        let Some(k) = blazes.houses.iter().position(|h| h.at.distance(at) < 1.0) else { continue };
        let h = blazes.houses[k];
        let Some(age) = h.burning else { continue };
        if h.flames() > 0.0 && !burning[k] {
            effects.spawn_house_fire(&mut commands, tf, p.shape == 1, k);
        }
        if h.fallen() && p.plant == Plant::Farmhouse {
            p.plant = Plant::Ruin;
            mesh.0 = models.mesh(&p);
        }
        // The ruin itself is painted black already.
        let black = if h.fallen() { 0.42 } else { 0.9 * (age / FALLS).min(1.0) };
        tag.set_if_neq(burnt_tint(black));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim_core::{ArmySetup, BattleSetup, DefLibrary, MapDef, TimeOfDay};

    fn battle(weather: Weather) -> Battle {
        let army = || ArmySetup { name: "Test".into(), color: [1.0; 3], units: vec!["yari_ashigaru".into()], no_general: true };
        let mut map = MapDef::test_field();
        map.houses = vec![sim_core::mapgen::House { x: 400.0, y: 400.0, facing: sim_core::mapgen::Facing::North }];
        let setup =
            BattleSetup { map, armies: [army(), army()], seed: 1, weather, time_of_day: TimeOfDay::Day, time_limit_s: 0.0, attacker: None };
        let mut b = Battle::new(setup, DefLibrary::builtin());
        // Everybody fights next to the house.
        b.units.iter_mut().for_each(|u| u.centroid = Vec2::new(410.0, 400.0));
        b.soldiers.iter_mut().for_each(|s| (s.pos, s.target) = (Vec2::new(410.0, 400.0), Some(0)));
        b
    }

    fn after(b: &Battle, seconds: usize, seen: bool) -> House {
        let mut blazes = Blazes::default();
        blazes.begin(b, false);
        (0..seconds).for_each(|_| blazes.spread(b, 1.0, |_| seen));
        blazes.houses[0]
    }

    #[test]
    fn fighting_sets_a_house_alight_and_it_falls_in() {
        let b = battle(Weather::Clear);
        assert!(after(&b, 1, true).burning.is_none(), "not at once");
        let h = after(&b, 60, true);
        assert!(h.flames() > 0.0 && h.smoke() > 0.0);
        assert!(after(&b, 200, true).fallen());
        let h = after(&b, 400, true);
        assert!(h.flames() == 0.0 && h.smoke() > 0.0, "it smoulders on");
    }

    #[test]
    fn rain_and_unseen_fights_light_nothing() {
        assert!(after(&battle(Weather::Rain), 400, true).burning.is_none());
        assert!(after(&battle(Weather::Clear), 400, false).burning.is_none());
    }
}
