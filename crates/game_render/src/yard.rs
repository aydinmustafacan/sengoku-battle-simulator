//! Barracks, storehouses, stables and halls inside a castle, which shots break
//! and fire takes.
//!
//! Only for the eye, like the houses of `burning.rs`: soldiers walk where they
//! stand, whole or not. What becomes of them goes on while either view is open.
use crate::bailey::{bailey, HOUSES};
use crate::castle::{hot_tint, KEEP_WARM};
use crate::debris::{Debris, Manner, Shard};
use crate::effects::Effects;
use crate::fire::{Hearth, Hearths};
use crate::nature::{NatureModels, Plant, Planted};
use crate::smoke::PuffKind;
use crate::solid::Solids;
use crate::stage::hash01;
use crate::traces::Traces;
use bevy::mesh::MeshTag;
use bevy::prelude::*;
use game_core::args::CliArgs;
use game_core::feedback::BuildingFell;
use game_core::session::{BattleSession, SimClock};
use sim_core::{Battle, BattleEvent, EngineKind, UnitId, Weather};

/// Seconds between two looks at what burns near them.
const STEP: f32 = 0.5;
/// By shape: seconds from the first flames until the roof falls in, how much heat
/// it takes to light them, how high they are.
const FALLS: [f32; 4] = [95.0, 150.0, 75.0, 130.0];
const LIGHTS: [f32; 4] = [1.0, 1.9, 0.7, 1.2];
const HIGH: [f32; 4] = [5.4, 6.5, 4.5, 7.2];
/// Metres across which fire leaps to them, and fighting around them lights them.
const LEAPS: f32 = 15.0;
const NEAR: f32 = 16.0;
/// Seconds of one man's fighting that give them as much heat as a hit of a
/// burning stone.
const FIGHTING: f32 = 2600.0;

#[derive(Clone, Copy, Debug)]
pub struct Building {
    pub at: Vec2,
    /// Half its size along the map's axes.
    half: Vec2,
    shape: usize,
    /// What could light it, and what shot has taken of it.
    heat: f32,
    hurt: f32,
    /// Seconds since it caught fire, and since it fell.
    burning: Option<f32>,
    fell: Option<f32>,
}

impl Building {
    fn distance(&self, p: Vec2) -> f32 {
        ((p - self.at).abs() - self.half).max(Vec2::ZERO).length()
    }

    /// How strongly it burns, 0 to 1.
    fn flames(&self) -> f32 {
        let Some(t) = self.burning else { return 0.0 };
        let grown = (t / (0.45 * FALLS[self.shape])).clamp(0.0, 1.0).powf(0.7);
        grown * self.fell.map_or(1.0, |f| 0.85 * (1.0 - f / 170.0).max(0.0).powf(1.3))
    }

    fn smoke(&self) -> f32 {
        let Some(t) = self.burning else { return 0.0 };
        (t / 15.0).min(1.0) * self.fell.map_or(1.0, |f| (1.0 - f / 480.0).max(0.0).powf(0.7))
    }

    /// How black it is.
    fn charred(&self) -> f32 {
        match (self.burning, self.fell) {
            (None, _) => 0.0,
            (Some(_), Some(_)) => 0.55,
            (Some(t), _) => 0.9 * (t / FALLS[self.shape]).min(1.0),
        }
    }

    /// Whole, open here and there, or down.
    fn stage(&self) -> usize {
        match self.burning {
            _ if self.fell.is_some() => 2,
            Some(t) if t > 0.45 * FALLS[self.shape] => 1,
            _ => usize::from(self.hurt >= 0.35),
        }
    }
}

#[derive(Resource, Default)]
pub struct Yards {
    pub buildings: Vec<Building>,
    tick: u64,
    seed: u64,
    wait: f32,
    begun: bool,
}

impl Yards {
    fn begin(&mut self, b: &Battle, all: Vec<Building>) {
        *self = Yards { buildings: all, tick: b.tick, seed: b.setup.seed, wait: 0.0, begun: true };
    }

    /// Sets this share of them on fire, for pictures.
    fn set_alight(&mut self, much: f32) {
        for (k, b) in self.buildings.iter_mut().enumerate() {
            b.burning = (hash01(k as u32, 490) < much).then(|| FALLS[b.shape] * (0.25 + 0.6 * hash01(k as u32, 491)));
        }
    }

    /// Brings all of them down, for pictures.
    pub fn bring_down(&mut self) {
        self.buildings.iter_mut().filter(|b| b.fell.is_none()).for_each(|b| b.fell = Some(0.0));
    }

    fn strike(&mut self, at: Vec2, kind: EngineKind, dry: f32) {
        for h in self.buildings.iter_mut().filter(|h| h.fell.is_none() && h.distance(at) < 2.5) {
            let (hurt, heat) = if kind == EngineKind::Mangonel { (0.30, 0.55) } else { (0.20, 0.0) };
            h.hurt += hurt;
            h.heat += heat * dry;
            if h.hurt >= 1.0 {
                h.fell = Some(0.0);
            }
        }
    }

    /// `dt` seconds of battle. Fights that the player can't see would give
    /// themselves away by the smoke.
    fn spread(&mut self, b: &Battle, dt: f32, seen: impl Fn(UnitId) -> bool) {
        let dry = dryness(b.setup.weather);
        let fires: Vec<(usize, Building, f32)> =
            self.buildings.iter().enumerate().map(|(i, h)| (i, *h, h.flames())).filter(|f| f.2 > 0.4).collect();
        for (i, h) in self.buildings.iter_mut().enumerate() {
            if let Some(f) = &mut h.fell {
                *f += dt;
            }
            if let Some(t) = &mut h.burning {
                *t += dt;
                if *t > FALLS[h.shape] && h.fell.is_none() {
                    h.fell = Some(0.0);
                }
                continue;
            }
            if h.fell.is_some() {
                continue;
            }
            let mut heat = 0.0;
            for p in b.terrain.castle.iter().flat_map(|c| &c.pieces).filter(|p| p.fire > 0.3) {
                let (min, max) = p.cells.metres();
                let gap = ((p.centre() - h.at).abs() - h.half - (max - min) * 0.5).max(Vec2::ZERO).length();
                // A parapet throws fewer sparks than a tower.
                heat += p.fire * (1.0 - gap / LEAPS).max(0.0) * if p.has_parapet() { 0.006 } else { 0.022 };
            }
            for (_, o, much) in fires.iter().filter(|f| f.0 != i) {
                let gap = ((o.at - h.at).abs() - h.half - o.half).max(Vec2::ZERO).length();
                heat += much * (1.0 - gap / LEAPS).max(0.0) * 0.018;
            }
            for u in b.units.iter().filter(|u| u.alive > 0 && u.centroid.distance(h.at) < NEAR * 4.0 && seen(u.id)) {
                let near = |s: &&u32| {
                    let s = &b.soldiers[**s as usize];
                    s.alive() && s.target.is_some() && h.distance(s.pos) < NEAR
                };
                heat += u.soldiers.iter().filter(near).count() as f32 / FIGHTING;
            }
            // Wet roofs don't catch.
            h.heat += heat * dt * if b.setup.weather == Weather::Rain { 0.0 } else { dry };
            if h.heat >= LIGHTS[h.shape] * (0.7 + 0.6 * hash01(i as u32 ^ b.setup.seed as u32, 492)) {
                h.burning = Some(0.0);
            }
        }
    }
}

/// How well anything burns, as in the simulation.
fn dryness(weather: Weather) -> f32 {
    match weather {
        Weather::Clear => 1.0,
        Weather::Fog => 0.8,
        Weather::Rain => 0.3,
    }
}

/// Runs in both views.
pub(crate) fn spread(
    session: Res<BattleSession>,
    clock: Res<SimClock>,
    time: Res<Time>,
    cli: Option<Res<CliArgs>>,
    mut yards: ResMut<Yards>,
    mut traces: ResMut<Traces>,
    mut fell: MessageWriter<BuildingFell>,
) {
    let b = &session.battle;
    if !yards.begun || b.tick < yards.tick || yards.seed != b.setup.seed {
        let yard = bailey(&b.setup.map, &session.land.shape);
        for g in &yard {
            // Bare ground where people stood and walked long before the battle.
            let ahead = g.turn.map_or(Vec2::ZERO, |t| Vec2::new(-t.sin(), t.cos()));
            match g.plant {
                Plant::House => traces.scour(g.at + ahead * (HOUSES[g.shape.unwrap_or(0)].1.y + 1.5), 4.5, 110.0),
                Plant::Brazier | Plant::Well => traces.scour(g.at, 2.6, 130.0),
                Plant::Stores => traces.scour(g.at + ahead, 2.4, 80.0),
                _ => {}
            }
        }
        let all = yard.into_iter().filter(|g| g.plant == Plant::House);
        let all = all.map(|g| {
            let (shape, half) = HOUSES[g.shape.unwrap_or(0)];
            let sideways = g.turn.is_some_and(|t| t.sin().abs() > 0.5);
            Building { at: g.at, half: if sideways { half.yx() } else { half }, shape, heat: 0.0, hurt: 0.0, burning: None, fell: None }
        });
        yards.begin(b, all.collect());
        if let Some(much) = cli.and_then(|c| c.get("--ablaze").and_then(|s| s.parse().ok())) {
            yards.set_alight(much);
        }
    }
    yards.tick = b.tick;
    if yards.buildings.is_empty() {
        return;
    }
    let was: Vec<bool> = yards.buildings.iter().map(|h| h.fell.is_some()).collect();
    for e in &session.frame_events {
        if let BattleEvent::EngineHit { pos, kind, piece: None, .. } = *e {
            yards.strike(pos, kind, dryness(b.setup.weather));
        }
    }
    if !clock.paused {
        yards.wait += time.delta_secs() * clock.speed;
    }
    if yards.wait > STEP {
        let dt = std::mem::take(&mut yards.wait);
        yards.spread(b, dt, |u| session.unit_visible(u));
    }
    for (h, was) in yards.buildings.iter().zip(was) {
        if h.fell.is_some() && !was {
            fell.write(BuildingFell { pos: h.at });
            traces.scour(h.at, h.half.max_element() + 4.0, if h.burning.is_some() { 200.0 } else { 90.0 });
        }
    }
}

/// What the scene last showed of each of them.
pub(crate) type Last = Vec<usize>;

/// How one of them falls in.
fn manner(k: usize, h: &Building, heat: f32) -> Manner {
    let r = |salt| hash01(k as u32, salt) - 0.5;
    let lean = Vec3::new(r(493), 0.0, r(494));
    Manner { size: 1.5, floor: 0.5, foot: 0.0, lean, half: h.half.max_element(), high: HIGH[h.shape], heat }
}

/// Gives them the models of their state, and a fire if they burn.
pub(crate) fn show(
    yards: Res<Yards>,
    models: Res<NatureModels>,
    (mut meshes, mut solids): (ResMut<Assets<Mesh>>, ResMut<Solids>),
    (mut debris, mut fx, mut hearths): (ResMut<Debris>, ResMut<Effects>, ResMut<Hearths>),
    mut commands: Commands,
    mut last: Local<Last>,
    mut q: Query<(&mut Planted, &Transform, &mut Mesh3d, &mut MeshTag)>,
) {
    if yards.buildings.iter().all(|h| h.stage() == 0 && h.burning.is_none()) {
        last.clear();
        return;
    }
    last.resize(yards.buildings.len(), 0);
    for (mut planted, tf, mut mesh, mut tag) in &mut q {
        if planted.outside || planted.plant != Plant::House {
            continue;
        }
        let at = Vec2::new(tf.translation.x, -tf.translation.z);
        let Some(k) = yards.buildings.iter().position(|h| h.at.distance(at) < 1.0) else { continue };
        let (h, new) = (&yards.buildings[k], planted.is_added());
        let (stage, shape) = (h.stage(), h.shape);
        let flames = h.flames();
        if stage < 2 && (h.hurt > 0.0 || h.burning.is_some()) {
            debris.prepare((&models, &mut solids, &mut meshes), (Plant::House, planted.shape), manner(k, h, 0.0));
        }
        if planted.shape != shape + 4 * stage {
            // Not if it happened before this view was opened.
            let live = !new && last[k] < stage;
            if live && stage == 2 {
                let heat = if h.burning.is_some() { 1.0 } else { 0.0 };
                let how = manner(k, h, heat);
                let old = (Plant::House, planted.shape);
                debris.bring_down(&mut commands, (&models, &mut solids, &mut meshes), old, tf, how);
            } else if live {
                let (at, wide) = (tf.translation + Vec3::Y * HIGH[shape] * 0.75, Vec3::new(h.half.x, 0.6, h.half.y) * 0.8);
                debris.throw(&mut commands, &models, (at, wide), Vec3::Y * 2.0, 16, &[Shard::Tiles, Shard::Tiles, Shard::Boards], flames);
                for _ in 0..6 {
                    let n = fx.next_number();
                    let off = wide * (Vec3::new(hash01(n, 495), hash01(n, 496), hash01(n, 497)) * 2.0 - 1.0);
                    fx.puff(&mut commands, at + off, PuffKind::Cloud, off * 0.3);
                }
            }
            planted.shape = shape + 4 * stage;
            mesh.0 = models.mesh(&planted);
        }
        last[k] = stage;
        if h.burning.is_some() {
            tag.set_if_neq(hot_tint((h.charred() * 64.0).round() / 64.0, (flames.max(KEEP_WARM * h.smoke()) * 32.0).round() / 32.0));
        }
        if h.smoke() > 0.0 {
            hearths.0.push(Hearth {
                key: 0x1000 + k as u32 * 2 + u32::from(stage == 2),
                at: tf.translation,
                high: if stage == 2 { 1.4 } else { HIGH[shape] },
                half: h.half,
                flames,
                smoke: h.smoke(),
                seats: if shape == 3 { 52 } else { 32 },
                size: if stage == 2 { 0.85 } else { 1.0 },
                models: vec![(Plant::House, planted.shape, *tf)],
                fallen: stage == 2,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim_core::{ArmySetup, BattleSetup, DefLibrary, TimeOfDay};

    fn battle(weather: Weather) -> (Battle, Yards) {
        let army = || ArmySetup { name: "Test".into(), color: [1.0; 3], units: vec!["yari_ashigaru".into()], no_general: true };
        let maps = sim_core::content::load_maps(&sim_core::content::find_assets_dir());
        let map = maps.into_iter().find(|(s, _)| s == "castle_fushimi").unwrap().1;
        let setup =
            BattleSetup { map, armies: [army(), army()], seed: 1, weather, time_of_day: TimeOfDay::Day, time_limit_s: 0.0, attacker: None };
        let b = Battle::new(setup, DefLibrary::builtin());
        let house = |x: f32, shape| Building {
            at: Vec2::new(x, 50.0),
            half: Vec2::new(7.0, 3.0),
            shape,
            heat: 0.0,
            hurt: 0.0,
            burning: None,
            fell: None,
        };
        let mut y = Yards::default();
        y.begin(&b, vec![house(50.0, 0), house(70.0, 0), house(300.0, 0)]);
        (b, y)
    }

    fn pass(b: &Battle, y: &mut Yards, seconds: u32) {
        (0..seconds * 2).for_each(|_| y.spread(b, 0.5, |_| true));
    }

    #[test]
    fn fire_leaps_to_the_next_roof_and_both_fall_in() {
        let (b, mut y) = battle(Weather::Clear);
        pass(&b, &mut y, 300);
        assert!(y.buildings.iter().all(|h| h.burning.is_none()), "nothing burns by itself");
        y.buildings[0].burning = Some(0.0);
        pass(&b, &mut y, 30);
        assert!(y.buildings[0].flames() > 0.5 && y.buildings[0].stage() == 0);
        pass(&b, &mut y, 35);
        assert_eq!(y.buildings[0].stage(), 1, "its roof opens");
        pass(&b, &mut y, 400);
        assert_eq!(y.buildings[0].stage(), 2);
        assert!(y.buildings[1].burning.is_some(), "the next one caught fire");
        assert!(y.buildings[2].burning.is_none(), "but not one far away");
    }

    #[test]
    fn a_ruin_burns_on_then_smoulders_then_goes_cold() {
        let (b, mut y) = battle(Weather::Clear);
        y.buildings[2].burning = Some(FALLS[0]);
        pass(&b, &mut y, 5);
        let h = |y: &Yards| y.buildings[2];
        assert!(h(&y).fell.is_some() && h(&y).flames() > 0.6, "the fall doesn't put it out");
        pass(&b, &mut y, 200);
        assert!(h(&y).flames() == 0.0 && h(&y).smoke() > 0.3);
        pass(&b, &mut y, 400);
        assert_eq!(h(&y).smoke(), 0.0);
    }

    #[test]
    fn shots_break_them() {
        let (_, mut y) = battle(Weather::Clear);
        y.strike(Vec2::new(150.0, 50.0), EngineKind::Cannon, 1.0);
        assert!(y.buildings.iter().all(|h| h.hurt == 0.0), "a miss");
        (0..2).for_each(|_| y.strike(Vec2::new(55.0, 52.0), EngineKind::Cannon, 1.0));
        assert_eq!(y.buildings[0].stage(), 1);
        (0..3).for_each(|_| y.strike(Vec2::new(55.0, 52.0), EngineKind::Cannon, 1.0));
        assert_eq!(y.buildings[0].stage(), 2);
        assert!(y.buildings[0].smoke() == 0.0, "shot to pieces, not burnt");
    }

    #[test]
    fn rain_keeps_fire_from_spreading() {
        let (b, mut y) = battle(Weather::Rain);
        y.buildings[0].burning = Some(20.0);
        pass(&b, &mut y, 300);
        assert!(y.buildings[1].burning.is_none());
    }
}
