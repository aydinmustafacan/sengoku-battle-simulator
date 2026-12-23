use crate::army::*;
use crate::defs::{DefLibrary, MissileKind, UnitDef};
use crate::mapgen::MapDef;
use crate::math::*;
use crate::missiles::Projectile;
use crate::orders::*;
use crate::setup::*;
use crate::spatial::SpatialGrid;
use crate::terrain::Terrain;
use crate::{DT, TICK_HZ};
use rand::{RngExt, SeedableRng};
use rand_chacha::ChaCha8Rng;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Deployment,
    Battle,
    Ended,
}

/// Things that happened during the last tick, for effects, audio and logs.
#[derive(Clone, Debug, PartialEq)]
pub enum BattleEvent {
    Killed { pos: Vec2, side: u8 },
    MeleeHit { pos: Vec2 },
    Fired { pos: Vec2, kind: MissileKind, unit: UnitId },
    Impact { pos: Vec2, kind: MissileKind },
    Charge { pos: Vec2, braced: bool },
    Routed { unit: UnitId },
    Rallied { unit: UnitId },
    Shattered { unit: UnitId },
    GeneralKilled { side: u8 },
    RallyCry { unit: UnitId },
    BattleEnded { winner: Option<u8> },
}

#[derive(Clone, Debug)]
pub struct UnitResult {
    pub name: String,
    pub side: u8,
    pub initial: u32,
    pub alive: u32,
    pub kills: u32,
    pub state: MoraleState,
}

#[derive(Clone, Debug)]
pub struct BattleResult {
    pub winner: Option<u8>,
    pub reason: String,
    pub duration_s: f32,
    pub initial: [u32; 2],
    pub dead: [u32; 2],
    pub escaped: [u32; 2],
    pub units: Vec<UnitResult>,
}

/// A unit as one side last saw it, so that nothing newer leaks through fog of war.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sighting {
    pub alive: u32,
    pub radius: f32,
    pub facing: Vec2,
    pub routing: bool,
}

pub struct Battle {
    pub tick: u64,
    pub phase: Phase,
    pub setup: BattleSetup,
    pub terrain: Terrain,
    pub defs: DefLibrary,
    pub units: Vec<Unit>,
    pub soldiers: Vec<Soldier>,
    pub projectiles: Vec<Projectile>,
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
    pub log: Vec<LoggedCommand>,
    /// Unit-stat reloads made during this battle (replays need them).
    pub stat_reloads: Vec<StatReload>,
    pending: Vec<(u8, Command)>,
    pub events: Vec<BattleEvent>,
    pub result: Option<BattleResult>,
}

impl Battle {
    pub fn new(setup: BattleSetup, defs: DefLibrary) -> Self {
        let terrain = setup.map.build();
        let grid = SpatialGrid::new(terrain.width(), terrain.depth(), 2.0);
        let mut b = Battle {
            tick: 0,
            phase: Phase::Deployment,
            rng: ChaCha8Rng::seed_from_u64(setup.seed),
            terrain,
            defs,
            units: Vec::new(),
            soldiers: Vec::new(),
            projectiles: Vec::new(),
            grid,
            visible: [Vec::new(), Vec::new()],
            last_seen: [Vec::new(), Vec::new()],
            last_sighting: [Vec::new(), Vec::new()],
            general_dead: [false; 2],
            log: Vec::new(),
            stat_reloads: Vec::new(),
            pending: Vec::new(),
            events: Vec::new(),
            result: None,
            setup,
        };
        for side in 0..2u8 {
            let mut ids: Vec<String> = b.setup.armies[side as usize].units.clone();
            if !b.setup.armies[side as usize].no_general
                && !ids.iter().any(|i| i == "hatamoto")
                && b.defs.get("hatamoto").is_some()
            {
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

    pub fn map(&self) -> &MapDef {
        &self.setup.map
    }
    pub fn def_of(&self, unit: UnitId) -> &UnitDef {
        &self.defs.defs[self.units[unit as usize].def]
    }
    pub fn time_s(&self) -> f32 {
        self.tick as f32 * DT
    }

    fn spawn_unit(&mut self, side: u8, def_idx: usize) {
        let def = self.defs.defs[def_idx].clone();
        let id = self.units.len() as UnitId;
        let same = self
            .units
            .iter()
            .filter(|u| u.side == side && u.def == def_idx)
            .count();
        let numeral = ["I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX", "X"];
        let name = if def.class == crate::defs::UnitClass::General {
            def.name.clone()
        } else {
            format!("{} {}", def.name, numeral.get(same).unwrap_or(&"+"))
        };
        let mut soldiers = Vec::new();
        let ammo = def.missile.as_ref().map(|m| m.ammo).unwrap_or(0);
        for k in 0..def.soldiers {
            let sid = self.soldiers.len() as SoldierId;
            let is_general = def.class == crate::defs::UnitClass::General && k == 0;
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
            path: Vec::new(),
            marching: false,
            run: false,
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
            recent_kills: 0.0,
            kills: 0,
            in_melee: false,
            flanked: 0,
            under_fire: 0.0,
            braced: false,
            is_general: def.class == crate::defs::UnitClass::General,
            rally_boost: 0.0,
            rally_cooldown: 0.0,
            centroid: Vec2::ZERO,
            radius: 10.0,
            cohesion_err: 0.0,
            repath_timer: 0.0,
            path_goal: Vec2::ZERO,
            hidden: false,
            fired_recently: 0.0,
        });
    }

    /// Places a side's units in a sensible battle line inside its zone:
    /// missiles in front, melee infantry in the centre line, cavalry on the
    /// wings, the general behind.
    pub fn default_deployment(&mut self, side: u8) {
        let (zmin, zmax) = self.setup.map.deploy_zone(side);
        let forward = if side == 0 { Vec2::Y } else { -Vec2::Y };
        let center_x = (zmin.x + zmax.x) * 0.5;
        let front_y = if side == 0 { zmax.y - 30.0 } else { zmin.y + 30.0 };
        let mut missiles = vec![];
        let mut melee = vec![];
        let mut cav = vec![];
        let mut general = vec![];
        for u in self.units.iter().filter(|u| u.side == side) {
            let c = self.defs.defs[u.def].class;
            if c == crate::defs::UnitClass::General {
                general.push(u.id);
            } else if c.is_cavalry() {
                cav.push(u.id);
            } else if c.is_missile() {
                missiles.push(u.id);
            } else {
                melee.push(u.id);
            }
        }
        let gap = 6.0;
        let width_of = |b: &Battle, id: UnitId| {
            let u = &b.units[id as usize];
            u.files as f32 * b.defs.defs[u.def].spacing_x
        };
        let place_row = |b: &mut Battle, ids: &[UnitId], y: f32, cx: f32| -> (f32, f32) {
            let total: f32 = ids.iter().map(|&i| width_of(b, i)).sum::<f32>()
                + gap * ids.len().saturating_sub(1) as f32;
            let mut x = cx - total * 0.5;
            for &id in ids {
                let w = width_of(b, id);
                let pos = Vec2::new(x + w * 0.5, y);
                b.place_unit(id, pos, forward);
                x += w + gap;
            }
            (cx - total * 0.5, cx + total * 0.5)
        };
        let main_y = front_y - forward.y * 25.0;
        let (l, r) = place_row(self, &melee, main_y, center_x);
        place_row(self, &missiles, front_y, center_x);
        let half = cav.len().div_ceil(2);
        let (left, right) = cav.split_at(half);
        let mut x = l - gap;
        for &id in left {
            let w = width_of(self, id);
            self.place_unit(id, Vec2::new(x - w * 0.5, main_y), forward);
            x -= w + gap;
        }
        let mut x = r + gap;
        for &id in right {
            let w = width_of(self, id);
            self.place_unit(id, Vec2::new(x + w * 0.5, main_y), forward);
            x += w + gap;
        }
        place_row(self, &general, main_y - forward.y * 40.0, center_x);
    }

    /// Instantly positions a unit (deployment only).
    pub fn place_unit(&mut self, id: UnitId, pos: Vec2, facing: Vec2) {
        let (zmin, zmax) = self.setup.map.deploy_zone(self.units[id as usize].side);
        let pos = Vec2::new(pos.x.clamp(zmin.x, zmax.x), pos.y.clamp(zmin.y, zmax.y));
        self.teleport_unit(id, pos, facing);
    }

    /// Instantly positions a unit anywhere (scenario scripting and tests).
    pub fn teleport_unit(&mut self, id: UnitId, pos: Vec2, facing: Vec2) {
        let pos = self.terrain.nearest_passable(pos);
        let u = &mut self.units[id as usize];
        u.anchor = pos;
        u.facing = safe_norm(facing, u.facing);
        u.order = Order::Idle;
        u.marching = false;
        u.path.clear();
        let def = &self.defs.defs[u.def];
        let count = u.alive.max(1);
        let mut k = 0;
        for &sid in &u.soldiers {
            let s = &mut self.soldiers[sid as usize];
            if !s.alive() {
                continue;
            }
            s.slot = k;
            let off = slot_offset(k, u.files, count, def);
            s.pos = self.terrain.nearest_passable(u.anchor + local_to_world(off, u.facing));
            s.vel = Vec2::ZERO;
            s.facing = u.facing;
            k += 1;
        }
    }

    pub fn in_deploy_zone(&self, side: u8, p: Vec2) -> bool {
        let (a, b) = self.setup.map.deploy_zone(side);
        p.x >= a.x && p.y >= a.y && p.x <= b.x && p.y <= b.y
    }

    /// Submit a command from `side`. During deployment it applies immediately;
    /// during battle it applies at the start of the next tick.
    pub fn issue(&mut self, side: u8, cmd: Command) -> Result<(), CommandError> {
        if self.phase == Phase::Ended {
            return Err(CommandError::WrongPhase);
        }
        if let Some(uid) = cmd.unit() {
            let u = self.units.get(uid as usize).ok_or(CommandError::NoSuchUnit)?;
            if u.side != side {
                return Err(CommandError::NotYourUnit);
            }
            if !u.is_active() {
                return Err(CommandError::UnitCannotObey);
            }
        }
        if let Command::Attack { target, .. } = cmd {
            let t = self.units.get(target as usize).ok_or(CommandError::BadTarget)?;
            if t.side == side || t.alive == 0 {
                return Err(CommandError::BadTarget);
            }
        }
        if self.phase == Phase::Deployment {
            match cmd.clone() {
                Command::Deploy { unit, pos, facing, files } | Command::Move { unit, dest: pos, facing: Some(facing), files, .. } => {
                    if !self.in_deploy_zone(side, pos) {
                        return Err(CommandError::OutsideDeployment);
                    }
                    if let Some(f) = files {
                        let u = &mut self.units[unit as usize];
                        u.files = f.clamp(1, u.alive.max(1));
                    }
                    self.place_unit(unit, pos, facing);
                }
                Command::Move { unit, dest, facing: None, files, run } => {
                    let f = self.units[unit as usize].facing;
                    return self.issue(side, Command::Move { unit, dest, facing: Some(f), files, run });
                }
                Command::StartBattle => {
                    self.phase = Phase::Battle;
                }
                Command::FireAtWill { unit, on } => self.units[unit as usize].fire_at_will = on,
                Command::SetRun { unit, run } => self.units[unit as usize].run = run,
                _ => return Err(CommandError::WrongPhase),
            }
            self.log.push(LoggedCommand { tick: self.tick, side, cmd });
            self.update_unit_caches();
            return Ok(());
        }
        if matches!(cmd, Command::Deploy { .. } | Command::StartBattle) {
            return Err(CommandError::WrongPhase);
        }
        self.log.push(LoggedCommand { tick: self.tick, side, cmd: cmd.clone() });
        self.pending.push((side, cmd));
        Ok(())
    }

    /// Replace unit stats mid-battle (hot reload) and log it, so that a replay
    /// makes the same change at the same point. Returns the types updated.
    pub fn reload_stats(&mut self, units_ron: &str) -> Result<usize, String> {
        let lib = DefLibrary::from_ron(units_ron)?;
        let n = self.defs.hot_reload_from(&lib);
        self.stat_reloads.push(StatReload { tick: self.tick, after_commands: self.log.len(), units_ron: units_ron.to_string() });
        Ok(n)
    }

    fn apply_command(&mut self, side: u8, cmd: Command) {
        let Some(uid) = cmd.unit() else { return };
        let ui = uid as usize;
        if self.units[ui].side != side || !self.units[ui].is_active() {
            return;
        }
        match cmd {
            Command::Move { dest, facing, files, run, .. } => {
                let dest = self.terrain.nearest_passable(dest);
                let u = &mut self.units[ui];
                if let Some(f) = files {
                    u.files = f.clamp(1, u.alive.max(1));
                }
                let facing = facing
                    .map(|f| safe_norm(f, u.facing))
                    .unwrap_or_else(|| safe_norm(dest - u.centroid, u.facing));
                u.order = Order::Move { dest, facing, run };
                u.run = run;
                u.engage = false;
                if !self.defs.defs[u.def].class.is_missile() {
                    u.missile_target = None;
                }
                self.plan_move(ui);
            }
            Command::Attack { target, run, .. } => {
                let t = &self.units[target as usize];
                if t.side == side || t.alive == 0 {
                    return;
                }
                let u = &mut self.units[ui];
                u.order = Order::Attack { target, run };
                u.run = run;
                u.repath_timer = 0.0;
                if self.defs.defs[u.def].missile.is_some() {
                    u.missile_target = Some(target);
                }
            }
            Command::Halt { .. } => self.halt(ui),
            Command::SetRun { run, .. } => {
                let u = &mut self.units[ui];
                u.run = run;
                match &mut u.order {
                    Order::Move { run: r, .. } | Order::Attack { run: r, .. } => *r = run,
                    _ => {}
                }
            }
            Command::FireAtWill { on, .. } => {
                let u = &mut self.units[ui];
                u.fire_at_will = on;
                if !on && !matches!(u.order, Order::Attack { .. }) {
                    u.missile_target = None;
                }
            }
            Command::Rally { .. } => {
                let u = &self.units[ui];
                if !u.is_general || u.rally_cooldown > 0.0 {
                    return;
                }
                let c = u.centroid;
                for v in self.units.iter_mut() {
                    if v.side == side && v.centroid.distance(c) < 90.0 && v.morale_state != MoraleState::Shattered {
                        v.rally_boost = 25.0;
                        v.shock *= 0.3;
                    }
                }
                self.units[ui].rally_cooldown = 90.0;
                self.events.push(BattleEvent::RallyCry { unit: uid });
            }
            Command::Deploy { .. } | Command::StartBattle => {}
        }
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
            let mut alive: Vec<SoldierId> = u
                .soldiers
                .iter()
                .copied()
                .filter(|&s| self.soldiers[s as usize].alive())
                .collect();
            alive.sort_by_key(|&s| (self.soldiers[s as usize].slot, s));
            for (k, s) in alive.into_iter().enumerate() {
                self.soldiers[s as usize].slot = k as u32;
            }
        }
    }

    pub(crate) fn rebuild_grid(&mut self) {
        let soldiers = &self.soldiers;
        self.grid.rebuild(
            soldiers
                .iter()
                .enumerate()
                .filter(|(_, s)| s.alive())
                .map(|(i, s)| (i as u32, s.pos)),
        );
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
        s.vel = Vec2::ZERO;
        let (pos, side, unit, general) = (s.pos, s.side, s.unit, s.is_general);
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
        }
        self.update_unit_orders();
        self.update_melee();
        self.update_missiles();
        self.update_soldier_motion();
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

    fn check_end(&mut self) {
        // An army has lost when what still fights is a remnant: less than a
        // tenth of its (non-general) soldiers in units that haven't broken.
        // The general quits the field rather than fight on with a handful;
        // without this, a lone fast unit could drag a battle to the time limit.
        let mut fighting = [0u32; 2];
        let mut initial = [0u32; 2];
        for u in self.units.iter().filter(|u| !u.is_general) {
            initial[u.side as usize] += u.initial;
            if u.is_active() {
                fighting[u.side as usize] += u.alive;
            }
        }
        let active = [0, 1].map(|s| fighting[s] > 0 && fighting[s] * 10 >= initial[s]);
        let limit = (self.setup.time_limit_s * TICK_HZ as f32) as u64;
        let (winner, reason) = match (active[0], active[1]) {
            (true, false) => (Some(0), format!("{} has been routed", self.setup.armies[1].name)),
            (false, true) => (Some(1), format!("{} has been routed", self.setup.armies[0].name)),
            (false, false) => (None, "Both armies have broken".to_string()),
            (true, true) if self.tick >= limit => (None, "Time limit reached".to_string()),
            _ => return,
        };
        self.finish(winner, reason);
    }

    /// End the battle now (also used for "retreat" / surrender).
    pub fn finish(&mut self, winner: Option<u8>, reason: String) {
        let mut initial = [0; 2];
        let mut dead = [0; 2];
        let mut escaped = [0; 2];
        for s in &self.soldiers {
            initial[s.side as usize] += 1;
            match s.state {
                SoldierState::Dead => dead[s.side as usize] += 1,
                SoldierState::Escaped => escaped[s.side as usize] += 1,
                _ => {}
            }
        }
        let units = self
            .units
            .iter()
            .map(|u| UnitResult {
                name: u.name.clone(),
                side: u.side,
                initial: u.initial,
                alive: u.alive,
                kills: u.kills,
                state: u.morale_state,
            })
            .collect();
        self.result = Some(BattleResult {
            winner,
            reason,
            duration_s: self.time_s(),
            initial,
            dead,
            escaped,
            units,
        });
        self.phase = Phase::Ended;
        self.events.push(BattleEvent::BattleEnded { winner });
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
        h.0
    }

    /// Strength (sum of soldier power) per side of units still fighting.
    pub fn side_strength(&self, side: u8) -> f32 {
        self.units
            .iter()
            .filter(|u| u.side == side && u.is_active())
            .map(|u| u.alive as f32 * self.defs.defs[u.def].power())
            .sum()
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
