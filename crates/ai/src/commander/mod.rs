//! The AI commander: its state, the per-tick entry point and the helpers
//! shared by the decision layers. Each layer lives in its own submodule:
//!
//! - [`general`]: strategic plan (hold ground, advance, missile defence, refuse a flank)
//! - [`utility`]: how plans are scored against each other
//! - [`manoeuvre`]: several units acting together in stages, such as hammer and anvil
//! - [`line`]: the main battle line and its formation
//! - [`objective`]: what the battle's time limit asks of the attacker and the defender
//! - [`search`]: where to look when the enemy isn't where we expected
//! - [`assault`]: when Hard charges
//! - [`firepower`]: Hard's archers
//! - [`regroup`]: Hard's units that have fled go back together
//! - [`pursuit`]: Hard's horsemen after the fleeing
//! - [`targets`]: whom each of Hard's units charges
//! - [`gait`]: how fast the horses go about it
//! - [`siege`]: castles, in place of all the others
//! - [`stance`]: what a learned judge makes of the situation
//! - [`missile`], [`reserve`], [`cavalry`] (incl. horse archers), [`general_unit`]
mod assault;
mod cavalry;
mod firepower;
mod gait;
mod general;
mod general_unit;
mod line;
mod manoeuvre;
mod missile;
mod objective;
mod pursuit;
mod regroup;
mod reserve;
mod search;
mod siege;
mod stance;
mod targets;
#[cfg(test)]
mod tests;
mod utility;

pub use manoeuvre::Manoeuvre;

use crate::composition::{adapt, ArmyKind};
use crate::config::{ablated, AiConfig, Difficulty};
use crate::evaluator::Stance;
use crate::htn::Goal;
use crate::influence::Influence;
use crate::params::AiParams;
use crate::plan::{Plan, Role};
use crate::view::SideView;
use cavalry::CavState;
use rand::{RngExt, SeedableRng};
use rand_chacha::ChaCha8Rng;
use sim_core::math::safe_norm;
use sim_core::*;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone)]
pub struct AiCommander {
    pub side: u8,
    pub cfg: AiConfig,
    pub plan: Plan,
    roles: BTreeMap<UnitId, Role>,
    cav: BTreeMap<UnitId, CavState>,
    last: BTreeMap<UnitId, Command>,
    next_think: u64,
    next_general: u64,
    plan_since: u64,
    line_anchor: Option<Vec2>,
    line_facing: Vec2,
    engaged: bool,
    first_contact: Option<u64>,
    /// `cfg.params`, adapted to who fights whom.
    p: AiParams,
    /// What kind of army we have, and they as far as we have seen.
    pub kinds: (ArmyKind, ArmyKind),
    pub influence: Influence,
    /// When each enemy was last in sight.
    seen_at: BTreeMap<UnitId, u64>,
    /// The plans that were possible at the last decision, with their scores.
    pub scores: Vec<(Plan, f32)>,
    /// The manoeuvre in progress.
    pub manoeuvre: Option<Manoeuvre>,
    next_manoeuvre: u64,
    /// How earlier manoeuvres ended.
    pub outcomes: Vec<(Goal, &'static str)>,
    /// Waited for an enemy who didn't come.
    lost_patience: bool,
    /// As a defender, goes out to an enemy who takes long to come.
    restless: bool,
    /// How wrong this general is about each plan (Easy).
    misjudges: [f32; Plan::KINDS],
    /// Where high ground was last looked for, and what was found.
    hill: Option<(Vec2, Option<Vec2>)>,
    /// (tick, distance) to the nearest enemy, sampled every 5 s, to see them coming.
    last_enemy_dist: Option<(u64, f32)>,
    enemy_closing: bool,
    receiving: bool,
    /// Our line has been in melee.
    fought: bool,
    /// Since when an attacker's line has been ready for the assault.
    assembled_since: Option<u64>,
    /// When an attacker's line stops waiting for stragglers.
    dressed_by: u64,
    /// Since when a defender has been shot at without an answer.
    shot_at_since: Option<u64>,
    /// Looking for an enemy that wasn't where we expected: how many places
    /// have been tried (see `search.rs`).
    searching: Option<usize>,
    /// How close the enemy's foot soldiers have come, and when.
    closest: Option<(u64, f32)>,
    /// Units that have fled, until they go back in (see `regroup.rs`).
    regroup: BTreeSet<UnitId>,
    /// Horsemen after the fleeing, while the others get their orders.
    hunting: Vec<UnitId>,
    /// What the judge has decided on (see `stance.rs`), and until when.
    pub stance: Option<Stance>,
    stance_until: u64,
    /// The latest forecast for a charge (see `assault.rs`).
    pub odds: Option<f32>,
    /// The last tick with an enemy in sight.
    last_contact: u64,
    /// Before or in a castle.
    siege: siege::Siege,
    rng: ChaCha8Rng,
    /// Human-readable trace of recent decisions (debug overlay).
    pub thoughts: Vec<String>,
}

impl AiCommander {
    pub fn new(side: u8, mut cfg: AiConfig, seed: u64) -> Self {
        cfg.params = cfg.personality.apply(&cfg.params);
        let mut rng = ChaCha8Rng::seed_from_u64(seed ^ 0xA1A1);
        let wrong = if cfg.difficulty == Difficulty::Easy { cfg.params.easy_noise } else { 0.0 };
        let misjudges = std::array::from_fn(|_| if wrong > 0.0 { rng.random_range(-wrong..wrong) } else { 0.0 });
        let restless = match cfg.difficulty {
            Difficulty::Easy => true,
            Difficulty::Normal => rng.random::<f32>() < cfg.params.restless,
            Difficulty::Hard => false,
        };
        AiCommander {
            side,
            p: cfg.params.clone(),
            kinds: Default::default(),
            influence: Influence::default(),
            seen_at: BTreeMap::new(),
            cfg,
            plan: Plan::AdvanceInLine,
            roles: BTreeMap::new(),
            cav: BTreeMap::new(),
            last: BTreeMap::new(),
            next_think: 0,
            next_general: 0,
            plan_since: 0,
            line_anchor: None,
            line_facing: if side == 0 { Vec2::Y } else { -Vec2::Y },
            engaged: false,
            first_contact: None,
            scores: Vec::new(),
            manoeuvre: None,
            next_manoeuvre: 0,
            outcomes: Vec::new(),
            lost_patience: false,
            misjudges,
            restless,
            hill: None,
            last_enemy_dist: None,
            enemy_closing: false,
            receiving: false,
            fought: false,
            assembled_since: None,
            dressed_by: 0,
            shot_at_since: None,
            searching: None,
            stance: None,
            stance_until: 0,
            hunting: Vec::new(),
            regroup: BTreeSet::new(),
            closest: None,
            odds: None,
            last_contact: 0,
            siege: Default::default(),
            rng,
            thoughts: Vec::new(),
        }
    }

    /// A destination at least `margin` metres inside the map, on passable
    /// ground. Formations pressed against the edge never settle, so retreats
    /// aimed off the map would leave units stuck there.
    fn inside(b: &Battle, p: Vec2, margin: f32) -> Vec2 {
        let t = &b.terrain;
        let q = Vec2::new(p.x.clamp(margin, t.width() - margin), p.y.clamp(margin, t.depth() - margin));
        t.nearest_passable(q)
    }

    /// Fatigue above which line units stop to rest when no enemy is close
    /// (Easy never rests).
    fn rest_threshold(&self) -> Option<f32> {
        if ablated("rest") {
            return None;
        }
        match self.cfg.difficulty {
            Difficulty::Easy => None,
            Difficulty::Normal => Some(self.p.rest_normal),
            Difficulty::Hard => Some(self.p.rest_hard),
        }
    }

    pub fn role_of(&self, id: UnitId) -> Option<Role> {
        self.roles.get(&id).copied()
    }

    /// Deployment: choose an opening plan and arrange the army for it.
    pub fn deploy(&mut self, b: &mut Battle) {
        self.assign_roles(b);
        if b.terrain.castle.is_some() {
            // The garrison is on the walls already, and the others are to see where.
            return;
        }
        let (zmin, zmax) = b.map().deploy_zone(self.side);
        let enemy_zone = b.map().deploy_zone(1 - self.side);
        let enemy_c = (enemy_zone.0 + enemy_zone.1) * 0.5;
        if self.attacks(b) {
            return;
        }
        if let Some(hill) = self.find_high_ground(b, (zmin + zmax) * 0.5, 260.0) {
            let plan = if self.defends(b) {
                (self.cfg.difficulty != Difficulty::Easy).then_some(Plan::HoldPosition { pos: hill })
            } else {
                let situation = self.situation(b, None);
                let plans = self.score_plans(b, None, &situation, Some(hill));
                utility::best(&plans).filter(|p| p.holds().is_some())
            };
            if let Some(plan) = plan.filter(|_| b.in_deploy_zone(self.side, hill)) {
                self.plan = plan;
                self.line_anchor = Some(hill);
                self.line_facing = safe_norm(enemy_c - hill, self.line_facing);
                for (id, cmd) in self.formation_orders(b, hill, self.line_facing) {
                    if let Command::Move { dest, facing, files, .. } = cmd {
                        let _ =
                            b.issue(self.side, Command::Deploy { unit: id, pos: dest, facing: facing.unwrap_or(self.line_facing), files });
                    }
                }
                self.note(format!("Deploy on high ground at ({:.0},{:.0})", hill.x, hill.y));
            }
        }
    }

    fn note(&mut self, s: String) {
        self.thoughts.push(s);
        if self.thoughts.len() > 12 {
            self.thoughts.remove(0);
        }
    }

    fn assign_roles(&mut self, b: &Battle) {
        let mine: Vec<&Unit> = b.units.iter().filter(|u| u.side == self.side).collect();
        let mut melee: Vec<&Unit> = vec![];
        for u in &mine {
            let class = b.defs.defs[u.def].class;
            let role = match class {
                UnitClass::General => Role::General,
                UnitClass::Cavalry => Role::Cavalry,
                UnitClass::MissileCavalry => Role::HorseArcher,
                UnitClass::MissileInfantry => Role::Missile,
                _ => {
                    melee.push(u);
                    Role::Line
                }
            };
            self.roles.insert(u.id, role);
        }
        // Keep good melee units in reserve when the army is big enough: one,
        // or on Hard about a quarter of the foot, to counterattack.
        if melee.len() >= 4 {
            let n = if self.cfg.difficulty == Difficulty::Hard && !ablated("reserve") && melee.len() >= 8 { 2 } else { 1 };
            melee.sort_by(|a, b2| b.defs.defs[b2.def].power().partial_cmp(&b.defs.defs[a.def].power()).unwrap());
            for r in melee.iter().take(n) {
                self.roles.insert(r.id, Role::Reserve);
            }
        }
    }

    /// Our units in a role, but for those in a manoeuvre.
    fn own<'a>(&self, b: &'a Battle, role: Role) -> Vec<&'a Unit> {
        b.units
            .iter()
            .filter(|u| u.side == self.side && u.is_active() && self.roles.get(&u.id) == Some(&role))
            .filter(|u| !self.claimed(u.id) && !self.regrouping(u.id) && !self.hunting.contains(&u.id))
            .collect()
    }

    fn power(b: &Battle, u: &Unit) -> f32 {
        u.alive as f32 * b.defs.defs[u.def].power()
    }

    /// Main entry: call every tick; returns commands to issue now.
    pub fn think(&mut self, b: &Battle) -> Vec<Command> {
        if b.phase != Phase::Battle || b.tick < self.next_think {
            return Vec::new();
        }
        self.next_think = b.tick + self.cfg.difficulty.think_interval();
        if self.roles.is_empty() {
            self.assign_roles(b);
        }
        let view = SideView::new(b, self.side, self.cfg.cheat_vision);
        let mut out: Vec<(UnitId, Command)> = Vec::new();

        if b.terrain.castle.is_some() {
            self.siege_layer(b, &view, &mut out);
            return self.new_orders(b, &view, out);
        }
        if b.tick >= self.next_general {
            self.next_general = b.tick + self.cfg.difficulty.think_interval() * 3;
            self.look(b, &view);
            self.general_layer(b, &view);
            self.consider_manoeuvre(b, &view);
        }
        self.consider_stance(b, &view);
        self.regroup_layer(b, &view, &mut out);
        self.manoeuvre_layer(b, &view, &mut out);
        self.line_layer(b, &view, &mut out);
        if self.skilled("fire") {
            self.fire_layer(b, &view, &mut out);
        } else {
            self.missile_layer(b, &view, &mut out);
        }
        self.reserve_layer(b, &view, &mut out);
        self.hunting = self.pursuit_layer(b, &view, &mut out);
        self.cavalry_layer(b, &view, &mut out);
        self.horse_archer_layer(b, &view, &mut out);
        self.hunting.clear();
        self.dodge(b, &view, &mut out);
        self.pull_back(b, &view, &mut out);
        self.general_unit_layer(b, &view, &mut out);

        self.new_orders(b, &view, out)
    }

    /// Drops orders identical (or nearly) to what each unit is already doing,
    /// and gives horsemen their gait.
    fn new_orders(&mut self, b: &Battle, view: &SideView, out: Vec<(UnitId, Command)>) -> Vec<Command> {
        let mut cmds = Vec::new();
        for (id, cmd) in out {
            let dup = match (self.last.get(&id), &cmd) {
                (Some(Command::Move { dest: a, facing: fa, .. }), Command::Move { dest: c, facing: fc, .. }) => {
                    a.distance(*c) < 6.0
                        && fa.unwrap_or(Vec2::Y).dot(fc.unwrap_or(Vec2::Y)) > 0.97
                        && !matches!(b.units[id as usize].order, Order::Idle | Order::Flee)
                        || a.distance(*c) < 3.0
                }
                (Some(Command::Attack { target: a, run: ra, .. }), Command::Attack { target: c, run: rc, .. }) => {
                    a == c && ra == rc && matches!(b.units[id as usize].order, Order::Attack { .. })
                }
                (Some(x), y) => x == y && !matches!(y, Command::Rally { .. }),
                _ => false,
            };
            let gait = self.gait_for(b, view, id, &cmd, dup);
            if !dup {
                self.last.insert(id, cmd.clone());
                cmds.push(if let Some(gait) = gait { cmd.at(gait) } else { cmd });
            } else if let Some(gait) = gait {
                let u = &b.units[id as usize];
                if gait != u.gait && matches!(u.order, Order::Move { .. } | Order::Attack { .. }) {
                    cmds.push(Command::SetGait { unit: id, gait });
                }
            }
        }
        cmds
    }

    /// Take stock of the field before deciding anything.
    fn look(&mut self, b: &Battle, view: &SideView) {
        for e in view.enemies.iter().filter(|e| e.visible) {
            self.seen_at.insert(e.id, b.tick);
        }
        if self.cfg.difficulty == Difficulty::Easy {
            return;
        }
        if !ablated("influence") {
            let age = |id| b.tick.saturating_sub(self.seen_at.get(&id).copied().unwrap_or(0)) as f32 / TICK_HZ as f32;
            self.influence = Influence::new(b, view, age);
        }
        if !ablated("composition") {
            let kinds = (ArmyKind::ours(b, self.side), ArmyKind::theirs(view));
            if kinds != self.kinds {
                self.kinds = kinds;
                self.p = adapt(&self.cfg.params, kinds.0, kinds.1);
                self.note(format!("[{:.0}s] We are a {} army, they {}", b.time_s(), kinds.0.label(), kinds.1.label()));
            }
        }
    }

    fn own_centre(&self, b: &Battle) -> Vec2 {
        let units: Vec<&Unit> = b.units.iter().filter(|u| u.side == self.side && u.is_active()).collect();
        if units.is_empty() {
            return Vec2::ZERO;
        }
        units.iter().map(|u| u.centroid).sum::<Vec2>() / units.len() as f32
    }

    fn line_half_width(&self, b: &Battle) -> f32 {
        let line = self.own(b, Role::Line);
        let total: f32 = line.iter().map(|u| u.files as f32 * b.defs.defs[u.def].spacing_x + 4.0).sum();
        (total * 0.5).max(20.0)
    }

    /// Re-roles units as the battle evolves: empty quivers join the line, and
    /// if the line is gone the reserve and missiles become the new line.
    fn update_roles(&mut self, b: &Battle) {
        for u in b.units.iter().filter(|u| u.side == self.side && u.is_active()) {
            if self.roles.get(&u.id) == Some(&Role::Missile) && b.unit_ammo(u.id as usize) == 0 {
                self.roles.insert(u.id, Role::Line);
            }
        }
        if self.own(b, Role::Line).is_empty() {
            for role in [Role::Reserve, Role::Missile] {
                if role == Role::Missile && self.skilled("fire") {
                    break; // they are worth more as what they are
                }
                for u in self.own(b, role) {
                    self.roles.insert(u.id, Role::Line);
                }
                if !self.own(b, Role::Line).is_empty() {
                    break;
                }
            }
            if !self.own(b, Role::Line).is_empty() {
                self.engaged = true;
                self.note(format!("[{:.0}s] Line broken: new line formed", b.time_s()));
            }
        }
    }
}
