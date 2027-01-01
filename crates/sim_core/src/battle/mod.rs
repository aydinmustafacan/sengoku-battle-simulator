//! The state of a battle, its tick and questions about it. What happens in a
//! tick is in `systems`; the files here set the battle up and take its orders.
mod commands;
mod deploy;
mod report;
mod spawn;

pub use report::{BattleEvent, BattleResult, UnitResult};

use crate::army::*;
use crate::defs::{DefLibrary, UnitDef};
use crate::math::*;
use crate::orders::*;
use crate::setup::BattleSetup;
use crate::systems::engines::Shot;
use crate::systems::missiles::Projectile;
use crate::world::{MapDef, SpatialGrid, Terrain};
use crate::DT;
use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Deployment,
    Battle,
    Ended,
}

/// A unit as one side last saw it, so that nothing newer leaks through fog of war.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sighting {
    pub alive: u32,
    pub radius: f32,
    pub facing: Vec2,
    pub routing: bool,
}

#[derive(Clone)]
pub struct Battle {
    pub tick: u64,
    pub phase: Phase,
    pub setup: BattleSetup,
    pub terrain: Terrain,
    pub defs: DefLibrary,
    pub units: Vec<Unit>,
    pub soldiers: Vec<Soldier>,
    pub projectiles: Vec<Projectile>,
    /// What siege engines have in the air.
    pub shots: Vec<Shot>,
    /// Seconds for which the attackers have held the castle's highest storey.
    pub top_held: f32,
    /// Where the wind blows to, and how hard: 1 is a strong breeze.
    pub wind: Vec2,
    pub(crate) rng: ChaCha8Rng,
    pub(crate) grid: SpatialGrid,
    /// visible[side][unit]: whether `side` currently sees `unit`.
    pub visible: [Vec<bool>; 2],
    /// Where `side` last saw each unit.
    pub last_seen: [Vec<Option<Vec2>>; 2],
    /// What each unit looked like at that moment. Kept beside `last_seen`
    /// (not in it) because the frozen `ai_baseline` reads that field.
    pub last_sighting: [Vec<Option<Sighting>>; 2],
    pub(crate) general_dead: [bool; 2],
    /// The last tick with any fighting.
    pub(crate) last_fight: u64,
    pub log: Vec<LoggedCommand>,
    /// Unit-stat reloads made during this battle (replays need them).
    pub stat_reloads: Vec<StatReload>,
    pending: Vec<(u8, Command)>,
    pub events: Vec<BattleEvent>,
    pub result: Option<BattleResult>,
}

impl Battle {
    /// From here on, other luck. A copy of a battle would otherwise take the
    /// same course again; for experiments only, as replays don't know of it.
    pub fn reseed(&mut self, seed: u64) {
        self.rng = ChaCha8Rng::seed_from_u64(seed);
    }

    pub fn map(&self) -> &MapDef {
        &self.setup.map
    }
    pub fn def_of(&self, unit: UnitId) -> &UnitDef {
        &self.defs.defs[self.units[unit as usize].def]
    }
    pub fn time_s(&self) -> f32 {
        self.tick as f32 * DT
    }

    pub(crate) fn halt(&mut self, ui: usize) {
        let u = &mut self.units[ui];
        u.order = Order::Idle;
        u.marching = false;
        u.engage = false;
        u.path.clear();
        let def = &self.defs.defs[u.def];
        let depth = formation_depth(u.files, u.alive, def);
        u.anchor = u.centroid + u.facing * depth * 0.5;
        self.reassign_slots_by_position(ui);
    }

    /// Re-sorts soldiers into slots for the unit's current anchor/facing so
    /// that each soldier takes the nearest sensible spot (front rank from the
    /// soldiers already furthest forward, ordered left to right).
    pub(crate) fn reassign_slots_by_position(&mut self, ui: usize) {
        let u = &self.units[ui];
        let f = u.facing;
        let a = u.anchor;
        let files = u.files.clamp(1, u.alive.max(1)) as usize;
        let mut ids: Vec<(SoldierId, Vec2)> = u
            .soldiers
            .iter()
            .filter(|&&s| self.soldiers[s as usize].alive())
            .map(|&s| (s, world_to_local(self.soldiers[s as usize].pos - a, f)))
            .collect();
        ids.sort_by(|x, y| y.1.y.partial_cmp(&x.1.y).unwrap_or(std::cmp::Ordering::Equal).then(x.0.cmp(&y.0)));
        let mut slot = 0u32;
        for chunk in ids.chunks_mut(files) {
            chunk.sort_by(|x, y| x.1.x.partial_cmp(&y.1.x).unwrap_or(std::cmp::Ordering::Equal).then(x.0.cmp(&y.0)));
            for (sid, _) in chunk.iter() {
                self.soldiers[*sid as usize].slot = slot;
                slot += 1;
            }
        }
    }

    /// Keeps slots dense after casualties so rear ranks step forward.
    pub(crate) fn compact_slots(&mut self) {
        for u in &self.units {
            let mut alive: Vec<SoldierId> = u.soldiers.iter().copied().filter(|&s| self.soldiers[s as usize].alive()).collect();
            alive.sort_by_key(|&s| (self.soldiers[s as usize].slot, s));
            for (k, s) in alive.into_iter().enumerate() {
                self.soldiers[s as usize].slot = k as u32;
            }
        }
    }

    pub(crate) fn rebuild_grid(&mut self) {
        let soldiers = &self.soldiers;
        self.grid.rebuild(soldiers.iter().enumerate().filter(|(_, s)| s.alive()).map(|(i, s)| (i as u32, s.pos)));
    }

    pub(crate) fn update_unit_caches(&mut self) {
        for u in self.units.iter_mut() {
            let mut n = 0u32;
            let mut esc = 0u32;
            let mut sum = Vec2::ZERO;
            for &s in &u.soldiers {
                let s = &self.soldiers[s as usize];
                match s.state {
                    SoldierState::Alive => {
                        n += 1;
                        sum += s.pos;
                    }
                    SoldierState::Escaped => esc += 1,
                    SoldierState::Dead => {}
                }
            }
            u.alive = n;
            u.escaped = esc;
            if n > 0 {
                u.centroid = sum / n as f32;
                let mut r2: f32 = 0.0;
                for &s in &u.soldiers {
                    let s = &self.soldiers[s as usize];
                    if s.alive() {
                        r2 = r2.max(s.pos.distance_squared(u.centroid));
                    }
                }
                u.radius = r2.sqrt().max(2.0);
            }
            u.files = u.files.clamp(1, n.max(1));
        }
    }

    pub(crate) fn kill(&mut self, victim: SoldierId, killer_unit: Option<UnitId>) {
        let s = &mut self.soldiers[victim as usize];
        if !s.alive() {
            return;
        }
        s.state = SoldierState::Dead;
        s.died_at = self.tick;
        s.target = None;
        // Only a charge stuns.
        let flung = if s.stun > 0.0 { s.vel } else { Vec2::ZERO };
        s.vel = Vec2::ZERO;
        let (pos, side, unit, general) = (s.pos, s.side, s.unit, s.is_general);
        self.throw_body(victim, flung);
        self.units[unit as usize].recent_losses += 1.0;
        if let Some(k) = killer_unit {
            let ku = &mut self.units[k as usize];
            ku.kills += 1;
            ku.recent_kills += 1.0;
        }
        self.events.push(BattleEvent::Killed { pos, side });
        if general && !self.general_dead[side as usize] {
            self.general_dead[side as usize] = true;
            self.events.push(BattleEvent::GeneralKilled { side });
            for u in self.units.iter_mut().filter(|u| u.side == side) {
                u.shock += 10.0;
            }
        }
    }

    /// Lets a man killed by a charge fly on at the speed `vel` it gave him.
    /// Only for the eye: nobody stumbles over a body.
    fn throw_body(&mut self, victim: SoldierId, vel: Vec2) {
        /// Slower than this, in m/s, he just drops.
        const FLIES: f32 = 3.0;
        /// Seconds of that speed a body covers; a horse is heavier.
        const REACH: (f32, f32) = (0.36, 0.22);
        const FARTHEST: f32 = 7.0;
        if vel.length() < FLIES {
            return;
        }
        let s = &self.soldiers[victim as usize];
        let cavalry = self.def_of(s.unit).class.is_cavalry();
        // No two land alike.
        let reach = if cavalry { REACH.1 } else { REACH.0 } * (1.0 + 0.3 * s.loose_offset.x);
        let way = Vec2::from_angle(0.3 * s.loose_offset.y).rotate(vel * reach).clamp_length_max(FARTHEST);
        // Not into deep water, a house or off the map.
        let steps = (way.length() / 0.5).ceil().max(1.0) as u32;
        let part = |k: u32| way * (k as f32 / steps as f32);
        let free = |k: &u32| {
            let p = s.pos + part(*k);
            let level = self.terrain.climbed(p).is_none() && self.terrain.level_at(p) == self.terrain.level_at(s.pos);
            self.terrain.in_bounds(p) && self.terrain.can_enter(p, cavalry) && level
        };
        let thrown = part((1..=steps).take_while(free).last().unwrap_or(0));
        self.soldiers[victim as usize].thrown = thrown;
    }

    /// Advance the simulation by one tick.
    pub fn step(&mut self) {
        self.events.clear();
        if self.phase != Phase::Battle {
            return;
        }
        for (side, cmd) in std::mem::take(&mut self.pending) {
            self.apply_command(side, cmd);
        }
        self.rebuild_grid();
        self.update_unit_caches();
        if self.tick.is_multiple_of(crate::SLOW_TICKS) {
            self.update_visibility();
            self.update_morale();
            self.compact_slots();
            self.update_detours();
        }
        self.update_unit_orders();
        self.update_melee();
        self.update_missiles();
        if self.terrain.castle.is_some() {
            self.update_engines();
            self.update_siege();
        }
        self.update_soldier_motion();
        if self.terrain.castle.is_some() {
            self.update_falls();
        }
        self.update_fatigue();
        self.check_end();
        self.tick += 1;
    }

    /// Run `n` ticks (stops early if the battle ends).
    pub fn run_ticks(&mut self, n: u64) {
        for _ in 0..n {
            if self.phase != Phase::Battle {
                break;
            }
            self.step();
        }
    }

    /// Stable hash of the full dynamic state (determinism checks, replays).
    pub fn state_hash(&self) -> u64 {
        let mut h = Fnv::default();
        h.write_u32(self.tick as u32);
        for s in &self.soldiers {
            h.write_f32(s.pos.x);
            h.write_f32(s.pos.y);
            h.write_f32(s.hp);
            h.write_u32(s.state as u32);
        }
        for u in &self.units {
            h.write_f32(u.morale);
            h.write_f32(u.fatigue);
        }
        h.write_u32(self.projectiles.len() as u32);
        if let Some(c) = &self.terrain.castle {
            c.hash(|v| h.write_f32(v));
            h.write_f32(self.top_held);
            h.write_u32(self.shots.len() as u32);
        }
        h.0
    }

    /// Strength (sum of soldier power) per side of units still fighting.
    pub fn side_strength(&self, side: u8) -> f32 {
        self.units.iter().filter(|u| u.side == side && u.is_active()).map(|u| u.alive as f32 * self.defs.defs[u.def].power()).sum()
    }

    pub fn general_unit(&self, side: u8) -> Option<&Unit> {
        self.units.iter().find(|u| u.side == side && u.is_general)
    }

    /// Nearest alive enemy unit centroid distance (ignores visibility).
    pub fn nearest_enemy_dist(&self, ui: usize) -> f32 {
        let u = &self.units[ui];
        self.units
            .iter()
            .filter(|v| v.side != u.side && v.is_active())
            .map(|v| (v.centroid.distance(u.centroid) - v.radius - u.radius).max(0.0))
            .fold(f32::MAX, f32::min)
    }
}
