//! Sets up a battle: its ground, both armies and their men.
use super::{Battle, Phase};
use crate::army::*;
use crate::defs::{DefLibrary, UnitClass};
use crate::math::*;
use crate::orders::Gait;
use crate::setup::BattleSetup;
use crate::systems::fire::wind_of;
use crate::world::SpatialGrid;
use rand::{RngExt, SeedableRng};
use rand_chacha::ChaCha8Rng;

/// Ladders that a company of infantry brings to a siege.
const LADDERS: u8 = 4;

impl Battle {
    pub fn new(setup: BattleSetup, defs: DefLibrary) -> Self {
        let terrain = setup.map.build();
        let grid = SpatialGrid::new(terrain.width(), terrain.depth(), 2.0);
        let wind = wind_of(setup.seed, setup.weather, setup.map.wind, defs.rules.fire_wind);
        let mut b = Battle {
            tick: 0,
            phase: Phase::Deployment,
            rng: ChaCha8Rng::seed_from_u64(setup.seed),
            terrain,
            defs,
            units: Vec::new(),
            soldiers: Vec::new(),
            projectiles: Vec::new(),
            shots: Vec::new(),
            top_held: 0.0,
            wind,
            grid,
            visible: [Vec::new(), Vec::new()],
            last_seen: [Vec::new(), Vec::new()],
            last_sighting: [Vec::new(), Vec::new()],
            general_dead: [false; 2],
            last_fight: 0,
            log: Vec::new(),
            stat_reloads: Vec::new(),
            pending: Vec::new(),
            events: Vec::new(),
            result: None,
            setup,
        };
        for side in 0..2u8 {
            let mut ids: Vec<String> = b.setup.armies[side as usize].units.clone();
            if !b.setup.armies[side as usize].no_general && !ids.iter().any(|i| i == "hatamoto") && b.defs.get("hatamoto").is_some() {
                ids.push("hatamoto".into());
            }
            for id in ids {
                if let Some(di) = b.defs.index_of(&id) {
                    b.spawn_unit(side, di);
                }
            }
        }
        let n = b.units.len();
        b.visible = [vec![false; n], vec![false; n]];
        b.last_seen = [vec![None; n], vec![None; n]];
        b.last_sighting = [vec![None; n], vec![None; n]];
        for side in 0..2u8 {
            b.default_deployment(side);
        }
        b.update_unit_caches();
        b.rebuild_grid();
        b.update_visibility();
        b
    }

    fn spawn_unit(&mut self, side: u8, def_idx: usize) {
        let def = self.defs.defs[def_idx].clone();
        let id = self.units.len() as UnitId;
        let same = self.units.iter().filter(|u| u.side == side && u.def == def_idx).count();
        let numeral = ["I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX", "X"];
        let name =
            if def.class == UnitClass::General { def.name.clone() } else { format!("{} {}", def.name, numeral.get(same).unwrap_or(&"+")) };
        let mut soldiers = Vec::new();
        let ammo = def.missile.as_ref().map(|m| m.ammo).unwrap_or(0);
        for k in 0..def.soldiers {
            let sid = self.soldiers.len() as SoldierId;
            let is_general = def.class == UnitClass::General && k == 0;
            let jitter = Vec2::new(self.rng.random_range(-1.0..1.0), self.rng.random_range(-1.0..1.0));
            let reload = def.missile.as_ref().map(|m| m.reload).unwrap_or(1.0);
            self.soldiers.push(Soldier {
                unit: id,
                side,
                pos: Vec2::ZERO,
                vel: Vec2::ZERO,
                facing: Vec2::Y,
                hp: def.hp * if is_general { 3.0 } else { 1.0 },
                slot: k,
                state: SoldierState::Alive,
                target: None,
                cooldown: self.rng.random_range(0.0..def.attack_interval),
                reload: self.rng.random_range(0.0..reload * 0.3),
                ammo,
                stun: 0.0,
                run_time: 0.0,
                charge_ready: false,
                charge_window: 0.0,
                attack_anim: 0.0,
                fire_anim: 0.0,
                died_at: 0,
                thrown: Vec2::ZERO,
                fall: None,
                hp_seen: 0.0,
                is_general,
                loose_offset: jitter,
            });
            soldiers.push(sid);
        }
        let facing = if side == 0 { Vec2::Y } else { -Vec2::Y };
        self.units.push(Unit {
            id,
            side,
            def: def_idx,
            name,
            soldiers,
            initial: def.soldiers,
            alive: def.soldiers,
            escaped: 0,
            files: default_files(&def),
            anchor: Vec2::ZERO,
            facing,
            order: Order::Idle,
            queue: Vec::new(),
            path: Vec::new(),
            marching: false,
            gait: Gait::Walk,
            gathered: def.walk_speed,
            engage: false,
            fire_at_will: true,
            missile_target: None,
            missile_blocked: false,
            morale: def.morale,
            morale_state: MoraleState::Steady,
            morale_breakdown: Vec::new(),
            rout_count: 0,
            rout_time: 0.0,
            rally_progress: 0.0,
            fatigue: 0.0,
            shock: 0.0,
            recent_losses: 0.0,
            recent_shot: 0.0,
            recent_kills: 0.0,
            kills: 0,
            in_melee: false,
            flanked: 0,
            under_fire: 0.0,
            braced: false,
            is_general: def.class == UnitClass::General,
            rally_boost: 0.0,
            rally_cooldown: 0.0,
            centroid: Vec2::ZERO,
            radius: 10.0,
            cohesion_err: 0.0,
            detour: Vec::new(),
            flow: None,
            path_version: 0,
            scorched: 0.0,
            choked: 0.0,
            ladders: if self.terrain.castle.is_some() && def.class.is_melee_infantry() && def.on_foot() { LADDERS } else { 0 },
            engines: match &def.engine {
                // They come loaded.
                Some(e) => (0..def.engines()).map(|k| Engine { reload: 0.6 * k as f32, ammo: e.ammo, fired: 1e3 }).collect(),
                None => Vec::new(),
            },
            repath_timer: 0.0,
            path_goal: Vec2::ZERO,
            hidden: false,
            fired_recently: 0.0,
        });
    }
}
