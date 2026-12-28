//! The state of a battle at sea, its tick, and taking orders. What happens in a
//! tick is in `systems`.
use crate::defs::{DeckPlan, ShipDef, ShipLibrary};
use crate::fleet::*;
use crate::formation::Formation;
use crate::orders::*;
use crate::sea::{Sea, SeaMap};
use crate::setup::{NavalSetup, MAX_SHIPS};
use crate::systems::gunnery::{Shot, ShotKind};
use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;
use sim_base::math::{safe_norm, Fnv, Vec2, Vec3};
use sim_base::{DT, SLOW_TICKS};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Deployment,
    Battle,
    Ended,
}

/// Two ships tied together by hooks and ropes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grapple {
    /// Who threw the hooks, and at whom.
    pub by: ShipId,
    pub to: ShipId,
    pub since: u64,
}

impl Grapple {
    pub fn other(&self, ship: ShipId) -> Option<ShipId> {
        match ship {
            s if s == self.by => Some(self.to),
            s if s == self.to => Some(self.by),
            _ => None,
        }
    }
}

/// What the player sees and hears of it.
#[derive(Clone, Debug, PartialEq)]
pub enum NavalEvent {
    Fired {
        ship: ShipId,
        kind: ShotKind,
        pos: Vec3,
    },
    /// A missile that hit the water.
    Splash {
        pos: Vec2,
        kind: ShotKind,
    },
    HullHit {
        ship: ShipId,
        pos: Vec3,
        kind: ShotKind,
    },
    Explosion {
        pos: Vec3,
    },
    Killed {
        side: u8,
        pos: Vec2,
        overboard: bool,
    },
    Rammed {
        by: ShipId,
        ship: ShipId,
        force: f32,
    },
    Aground {
        ship: ShipId,
    },
    OnFire {
        ship: ShipId,
    },
    FireOut {
        ship: ShipId,
    },
    Grappled {
        by: ShipId,
        ship: ShipId,
    },
    CutLoose {
        ship: ShipId,
    },
    Boarded {
        by: ShipId,
        ship: ShipId,
    },
    Taken {
        ship: ShipId,
        by: u8,
    },
    Sinking {
        ship: ShipId,
    },
    Fleeing {
        ship: ShipId,
    },
    Rallied {
        ship: ShipId,
    },
    Escaped {
        ship: ShipId,
    },
    FlagshipLost {
        side: u8,
    },
    Drum {
        ship: ShipId,
    },
    TideTurns,
    BattleEnded {
        winner: Option<u8>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct ShipReport {
    pub ship: ShipId,
    pub crew: u32,
    pub crew_max: u32,
    pub kills: u32,
    pub prizes: u32,
    pub fate: Fate,
}

#[derive(Clone, Debug, PartialEq)]
pub struct NavalResult {
    pub winner: Option<u8>,
    pub reason: String,
    pub ships: Vec<ShipReport>,
}

#[derive(Clone)]
pub struct NavalBattle {
    pub tick: u64,
    pub phase: Phase,
    pub setup: NavalSetup,
    pub lib: ShipLibrary,
    pub sea: Sea,
    pub ships: Vec<Ship>,
    pub men: Vec<Man>,
    pub shots: Vec<Shot>,
    pub grapples: Vec<Grapple>,
    /// visible[side][ship]: whether `side` sees it now.
    pub visible: [Vec<bool>; 2],
    pub last_seen: [Vec<Option<Vec2>>; 2],
    /// Men fit to fight on each ship's deck, of both sides, by ship.
    pub(crate) decks: Vec<Vec<ManId>>,
    pub(crate) rng: ChaCha8Rng,
    pub(crate) flagship_lost: [bool; 2],
    pub(crate) strength_max: [f32; 2],
    pub log: Vec<NavalLogged>,
    pending: Vec<(u8, NavalCommand)>,
    pub events: Vec<NavalEvent>,
    pub result: Option<NavalResult>,
}

const NAMES: [&str; 24] = [
    "Asahi",
    "Hayate",
    "Kazahaya",
    "Chidori",
    "Tatsu",
    "Oshidori",
    "Hibari",
    "Fuji",
    "Namikaze",
    "Suzaku",
    "Matsukaze",
    "Kaiten",
    "Tsubame",
    "Raijin",
    "Hatsuyuki",
    "Byakko",
    "Shiosai",
    "Kamome",
    "Akatsuki",
    "Isonami",
    "Seiryu",
    "Umikaze",
    "Hoshi",
    "Kurogane",
];

impl NavalBattle {
    pub fn new(setup: NavalSetup, lib: ShipLibrary) -> NavalBattle {
        let sea = setup.map.build();
        let mut b = NavalBattle {
            tick: 0,
            phase: Phase::Deployment,
            sea,
            ships: vec![],
            men: vec![],
            shots: vec![],
            grapples: vec![],
            visible: default_sides(),
            last_seen: default_sides(),
            decks: vec![],
            rng: ChaCha8Rng::seed_from_u64(setup.seed),
            flagship_lost: [false; 2],
            strength_max: [0.0; 2],
            log: vec![],
            pending: vec![],
            events: vec![],
            result: None,
            setup,
            lib,
        };
        for side in 0..2u8 {
            b.launch(side);
        }
        let n = b.ships.len();
        b.visible = [vec![false; n], vec![false; n]];
        b.last_seen = [vec![None; n], vec![None; n]];
        b.muster();
        b.update_visibility();
        b.strength_max = [0, 1].map(|s| b.strength(s));
        b
    }

    /// Puts a fleet in the water, drawn up in line.
    fn launch(&mut self, side: u8) {
        let fleet = self.setup.fleets[side as usize].clone();
        let first = self.ships.len();
        let rules = self.lib.rules.clone();
        let known = fleet.ships.iter().filter_map(|id| self.lib.index(id)).take(MAX_SHIPS);
        for (k, def) in known.collect::<Vec<_>>().into_iter().enumerate() {
            let (d, deck) = (&self.lib.defs[def], &self.lib.decks[def]);
            let id = self.ships.len() as ShipId;
            let facing = if side == 0 { Vec2::Y } else { -Vec2::Y };
            let start = self.men.len() as ManId;
            let arms = std::iter::repeat_n(Arm::Bow, d.crew.archers as usize)
                .chain(std::iter::repeat_n(Arm::Gun, d.crew.gunners as usize))
                .collect::<Vec<_>>();
            // Those who shoot stand at the rails, bows and guns mixed; the
            // stations are listed from amidships outwards.
            let shooters = arms.len();
            for n in 0..d.crew.total() as usize {
                let arm = if n < shooters { arms[(n * 7 + n / shooters.max(1)) % shooters] } else { Arm::Blade };
                let s = deck.stations[n];
                self.men.push(Man {
                    side,
                    home: id,
                    on: id,
                    arm,
                    station: n as u32,
                    bombs: if n >= shooters && n < shooters + d.crew.bombers as usize { rules.bombs } else { 0 },
                    ammo: match arm {
                        Arm::Bow => rules.bow_ammo,
                        Arm::Gun => rules.gun_ammo,
                        Arm::Blade => 0,
                    },
                    hp: 100.0,
                    state: ManState::Fighting,
                    pos: Vec2::new(s.0, s.1),
                    speed: 0.0,
                    facing,
                    // They don't all shoot at once.
                    reload: (n * 5 % 9) as f32,
                    target: None,
                    attack_anim: 0.0,
                    fire_anim: 0.0,
                    swings: 0,
                    leap: 0.0,
                    from: Vec3::ZERO,
                    died_at: 0,
                });
            }
            let rowers = deck.oars as f32 * 1.5;
            self.ships.push(Ship {
                id,
                side,
                def,
                name: format!("{} Maru", NAMES[(k * 5 + side as usize * 12 + self.setup.seed as usize % 24) % 24]),
                flagship: k == 0,
                pos: Vec2::ZERO,
                facing,
                way: Vec2::ZERO,
                yaw: 0.0,
                order: Order::Idle,
                queue: vec![],
                path: vec![],
                path_goal: Vec2::ZERO,
                path_age: 0,
                post: Vec2::ZERO,
                post_facing: facing,
                hull: d.hull,
                hull_max: d.hull,
                fire: 0.0,
                fate: Fate::Afloat,
                aground: false,
                oars: 1.0,
                rowers,
                rowers_max: rowers,
                stamina: 1.0,
                row_hard: false,
                stroke: 0.0,
                sail: false,
                sail_up: 0.0,
                fire_at_will: true,
                fire_arrows: false,
                shoot_at: None,
                guns: vec![2.0; deck.guns.len()],
                men: start..self.men.len() as ManId,
                crew: d.crew.total(),
                crew_max: d.crew.total(),
                aboard: [0; 2],
                morale: 70.0,
                spirit: Spirit::Steady,
                morale_breakdown: vec![],
                shock: 0.0,
                recent_losses: 0.0,
                drum_cooldown: 0.0,
                heartened: 0.0,
                kills: 0,
                prizes: 0,
            });
        }
        // The same types get different names within a fleet only by luck; number them.
        for i in first..self.ships.len() {
            let same = (first..i).filter(|&j| self.ships[j].name == self.ships[i].name).count();
            if same > 0 {
                self.ships[i].name = format!("{} {}", self.ships[i].name, ["II", "III", "IV"][same.min(3) - 1]);
            }
        }
        // Rows of seven, the flagship in the middle of the second if there is one.
        let ids: Vec<ShipId> = (first..self.ships.len()).map(|i| i as ShipId).collect();
        let (lo, hi) = self.setup.map.deploy_zone(side);
        let facing = if side == 0 { Vec2::Y } else { -Vec2::Y };
        let front = if side == 0 { hi.y - 25.0 } else { lo.y + 25.0 };
        for (row, some) in ids.chunks(7).enumerate() {
            let at = Vec2::new((lo.x + hi.x) * 0.5, front) - facing * row as f32 * 55.0;
            for p in self.place(some, Formation::Abreast, at, facing) {
                self.put(p.ship, p.dest, facing);
            }
        }
    }

    fn put(&mut self, ship: ShipId, pos: Vec2, facing: Vec2) {
        let s = &mut self.ships[ship as usize];
        (s.pos, s.facing, s.post, s.post_facing) = (pos, facing, pos, facing);
        let (men, facing) = (s.men.clone(), facing);
        for m in &mut self.men[men.start as usize..men.end as usize] {
            m.facing = facing;
        }
    }

    pub fn map(&self) -> &SeaMap {
        &self.setup.map
    }
    pub fn time_s(&self) -> f32 {
        self.tick as f32 * DT
    }
    pub fn def_of(&self, ship: ShipId) -> &ShipDef {
        &self.lib.defs[self.ships[ship as usize].def]
    }
    pub fn deck_of(&self, ship: ShipId) -> &DeckPlan {
        &self.lib.decks[self.ships[ship as usize].def]
    }
    /// Where a man is in the world, with his height above the water.
    pub fn man_pos(&self, man: ManId) -> Vec3 {
        let m = &self.men[man as usize];
        match m.state {
            ManState::Overboard(_) | ManState::Drowned | ManState::Safe => m.pos.extend(0.0),
            _ => self.ships[m.on as usize].to_world(m.pos).extend(self.deck_of(m.on).deck),
        }
    }
    pub fn flagship(&self, side: u8) -> Option<&Ship> {
        self.ships.iter().find(|s| s.side == side && s.flagship)
    }
    pub fn grappled(&self, ship: ShipId) -> bool {
        self.grapples.iter().any(|g| g.other(ship).is_some())
    }
    /// Water between the sides of two ships, in metres.
    pub fn gap(&self, a: ShipId, b: ShipId) -> f32 {
        let (p, q) = self.nearest_points(a, b);
        p.distance(q) - self.deck_of(a).capsule().1 - self.deck_of(b).capsule().1
    }

    /// The nearest points of the middle lines of two ships.
    pub(crate) fn nearest_points(&self, a: ShipId, b: ShipId) -> (Vec2, Vec2) {
        let line = |i: ShipId| {
            let (s, l) = (&self.ships[i as usize], self.deck_of(i).capsule().0);
            (s.pos - s.facing * l, s.pos + s.facing * l)
        };
        let ((a0, a1), (b0, b1)) = (line(a), line(b));
        let onto = |p: Vec2, u: Vec2, v: Vec2| u + (v - u) * ((p - u).dot(v - u) / (v - u).length_squared().max(1e-6)).clamp(0.0, 1.0);
        // If they cross there, the ends don't tell; but then they are at each other anyway.
        let d = (a1 - a0).perp_dot(b1 - b0);
        if d.abs() > 1e-6 {
            let (t, u) = ((b0 - a0).perp_dot(b1 - b0) / d, (b0 - a0).perp_dot(a1 - a0) / d);
            if (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u) {
                let x = a0 + (a1 - a0) * t;
                return (x, x);
            }
        }
        let pairs = [(a0, onto(a0, b0, b1)), (a1, onto(a1, b0, b1)), (onto(b0, a0, a1), b0), (onto(b1, a0, a1), b1)];
        pairs.into_iter().min_by(|x, y| x.0.distance_squared(x.1).total_cmp(&y.0.distance_squared(y.1))).unwrap()
    }

    /// What a side still has to fight with, in the cost of its ships.
    pub fn strength(&self, side: u8) -> f32 {
        self.ships.iter().filter(|s| s.side == side && s.active()).map(|s| self.worth(s)).sum()
    }
    /// What a ship still has to fight with, in the same money.
    pub fn worth(&self, s: &Ship) -> f32 {
        let fit = 0.6 * s.crew as f32 / s.crew_max.max(1) as f32 + 0.4 * (s.hull / s.hull_max).max(0.0);
        self.lib.defs[s.def].cost as f32 * fit
    }
    pub fn strength_at_start(&self, side: u8) -> f32 {
        self.strength_max[side as usize]
    }
    pub fn ticks_left(&self) -> Option<u64> {
        let limit = (self.setup.time_limit_s / DT) as u64;
        (limit > 0).then(|| limit.saturating_sub(self.tick))
    }
    /// From here on, other luck; for experiments.
    pub fn reseed(&mut self, seed: u64) {
        self.rng = ChaCha8Rng::seed_from_u64(seed);
    }

    // ------------------------------------------------------------- orders

    /// Takes an order for the next tick, or says why not.
    pub fn issue(&mut self, side: u8, cmd: NavalCommand) -> Result<(), NavalCommandError> {
        use NavalCommandError::*;
        if let Some(id) = cmd.ship() {
            let s = self.ships.get(id as usize).ok_or(NoSuchShip)?;
            if s.side != side {
                return Err(NotYourShip);
            }
            if !s.active() {
                return Err(CannotObey);
            }
            match cmd {
                NavalCommand::Attack { target, .. } => {
                    let t = self.ships.get(target as usize).ok_or(BadTarget)?;
                    if t.side == side || !t.in_the_fight() {
                        return Err(BadTarget);
                    }
                }
                NavalCommand::Move { dest, facing, .. } if !dest.is_finite() || facing.is_some_and(|f| !f.is_finite()) => {
                    return Err(BadTarget)
                }
                NavalCommand::Drum { .. } if !s.flagship || s.drum_cooldown > 0.0 => return Err(NotReady),
                NavalCommand::Deploy { pos, facing, .. } => {
                    if self.phase != Phase::Deployment {
                        return Err(WrongPhase);
                    }
                    let (lo, hi) = self.map().deploy_zone(side);
                    if !pos.is_finite() || !facing.is_finite() || pos.cmplt(lo).any() || pos.cmpgt(hi).any() {
                        return Err(OutsideDeployment);
                    }
                    if self.sea.depth_at(pos) < self.deck_of(id).draught + 0.3 {
                        return Err(TooShallow);
                    }
                }
                _ => {}
            }
        } else if self.phase != Phase::Deployment {
            return Err(WrongPhase);
        }
        if self.phase == Phase::Ended {
            return Err(WrongPhase);
        }
        self.log.push(NavalLogged { tick: self.tick, side, cmd: cmd.clone() });
        match cmd {
            NavalCommand::StartBattle => self.phase = Phase::Battle,
            NavalCommand::Deploy { ship, pos, facing } => self.put(ship, pos, safe_norm(facing, Vec2::Y)),
            // Before the battle there are no ticks to wait for.
            _ if self.phase == Phase::Deployment => self.obey(cmd),
            _ => self.pending.push((side, cmd)),
        }
        Ok(())
    }

    fn obey(&mut self, cmd: NavalCommand) {
        let Some(id) = cmd.ship() else { return };
        if !self.ships[id as usize].active() {
            return;
        }
        let s = &mut self.ships[id as usize];
        match cmd {
            NavalCommand::Move { queue: true, .. } | NavalCommand::Attack { queue: true, .. } if s.order != Order::Idle => {
                if s.queue.len() < 12 {
                    s.queue.push(cmd);
                }
            }
            NavalCommand::Move { dest, facing, queue, .. } => {
                if !queue {
                    s.queue.clear();
                }
                self.begin(id, Order::Move { dest, facing: facing.map(|f| safe_norm(f, Vec2::Y)) });
            }
            NavalCommand::Attack { target, board, queue, .. } => {
                if !queue {
                    s.queue.clear();
                }
                self.begin(id, Order::Attack { target, board });
            }
            NavalCommand::Halt { .. } => {
                s.queue.clear();
                (s.post, s.post_facing) = (s.pos, s.facing);
                self.begin(id, Order::Idle);
            }
            NavalCommand::SetRowHard { on, .. } => s.row_hard = on,
            NavalCommand::SetSail { on, .. } => s.sail = on,
            NavalCommand::FireAtWill { on, .. } => s.fire_at_will = on,
            NavalCommand::FireArrows { on, .. } => s.fire_arrows = on,
            NavalCommand::CutLoose { .. } => self.cut_loose(id),
            NavalCommand::Drum { .. } => self.beat_drum(id),
            NavalCommand::Deploy { .. } | NavalCommand::StartBattle => {}
        }
    }

    pub(crate) fn begin(&mut self, ship: ShipId, order: Order) {
        let s = &mut self.ships[ship as usize];
        s.order = order;
        s.path.clear();
        s.path_age = u32::MAX;
    }

    /// The next order in the queue, or none.
    pub(crate) fn next_order(&mut self, ship: ShipId) {
        let s = &mut self.ships[ship as usize];
        (s.post, s.post_facing) = (s.pos, s.facing);
        while !self.ships[ship as usize].queue.is_empty() {
            let order = match self.ships[ship as usize].queue.remove(0) {
                NavalCommand::Move { dest, facing, .. } => Order::Move { dest, facing },
                NavalCommand::Attack { target, board, .. } if self.ships[target as usize].in_the_fight() => Order::Attack { target, board },
                _ => continue,
            };
            return self.begin(ship, order);
        }
        self.begin(ship, Order::Idle);
    }

    // --------------------------------------------------------------- tick

    pub fn step(&mut self) {
        self.events.clear();
        if self.phase != Phase::Battle {
            return;
        }
        for (_, cmd) in std::mem::take(&mut self.pending) {
            self.obey(cmd);
        }
        self.muster();
        if self.tick.is_multiple_of(SLOW_TICKS) {
            self.update_visibility();
            self.update_morale();
            self.choose_targets();
        }
        self.update_sailing();
        self.update_grapples();
        self.update_men();
        self.update_gunnery();
        self.update_damage();
        self.check_end();
        self.tick += 1;
    }

    pub fn run_ticks(&mut self, n: u64) {
        for _ in 0..n {
            if self.phase != Phase::Battle {
                break;
            }
            self.step();
        }
    }

    /// Who is on which deck, and how many men each ship has left.
    pub(crate) fn muster(&mut self) {
        self.decks.resize(self.ships.len(), vec![]);
        for d in &mut self.decks {
            d.clear();
        }
        for s in &mut self.ships {
            (s.crew, s.aboard) = (0, [0; 2]);
        }
        for (i, m) in self.men.iter().enumerate() {
            if m.fit() {
                self.decks[m.on as usize].push(i as ManId);
                self.ships[m.on as usize].aboard[m.side as usize] += 1;
                self.ships[m.home as usize].crew += 1;
            }
        }
    }

    /// Counts everybody afresh, to check the counters against.
    #[doc(hidden)]
    pub fn muster_for_tests(&mut self) {
        self.muster();
    }

    /// Hash of all that matters, for replays and determinism checks.
    pub fn state_hash(&self) -> u64 {
        let mut h = Fnv::default();
        h.write_u32(self.tick as u32);
        for s in &self.ships {
            for v in [s.pos.x, s.pos.y, s.facing.x, s.way.x, s.hull, s.fire, s.morale, s.stamina, s.rowers] {
                h.write_f32(v);
            }
            h.write_u32(s.crew);
        }
        for m in &self.men {
            h.write_f32(m.pos.x);
            h.write_f32(m.pos.y);
            h.write_f32(m.hp);
            h.write_u32(m.on);
        }
        h.write_u32(self.shots.len() as u32);
        h.0
    }
}

fn default_sides<T>() -> [Vec<T>; 2] {
    [vec![], vec![]]
}
