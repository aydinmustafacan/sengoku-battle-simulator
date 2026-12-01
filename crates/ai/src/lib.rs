//! Enemy commander. Three layers, all issuing ordinary [`Command`]s:
//!
//! 1. **General** (strategic): picks a battle plan from what it can see.
//! 2. **Groups** (tactical): keeps the line together, positions missiles,
//!    runs cavalry flanking and charge cycles, commits the reserve.
//! 3. **Unit reflexes**: retreat skirmishers, avoid braced spears, rally.
//!
//! The AI reads the battle only through a [`SideView`] filtered by its own
//! line of sight unless `cheat_vision` is enabled.

use rand::{RngExt, SeedableRng};
use rand_chacha::ChaCha8Rng;
use sim_core::math::{right_of, safe_norm};
use sim_core::*;
use std::collections::BTreeMap;

mod army;
pub use army::{army_cost, compose_army, ArmyStyle};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Difficulty {
    Easy,
    Normal,
    Hard,
}

impl Difficulty {
    pub fn label(self) -> &'static str {
        match self {
            Difficulty::Easy => "Easy",
            Difficulty::Normal => "Normal",
            Difficulty::Hard => "Hard",
        }
    }
    /// Ticks between AI decisions (its reaction time).
    fn think_interval(self) -> u64 {
        match self {
            Difficulty::Easy => 80,
            Difficulty::Normal => 40,
            Difficulty::Hard => 20,
        }
    }
}

#[derive(Clone, Debug)]
pub struct AiConfig {
    pub difficulty: Difficulty,
    /// See through fog of war.
    pub cheat_vision: bool,
}

/// Developer switch for measuring what each behaviour is worth: the
/// `AI_ABLATE` environment variable lists behaviours to turn off, e.g.
/// `AI_ABLATE=missile_defence,reserve` (see `headless duel`). Names:
/// rest, no_chase, missile_defence, refuse_flank, reserve, forest, receive.
fn ablated(name: &str) -> bool {
    use std::sync::OnceLock;
    static OFF: OnceLock<Vec<String>> = OnceLock::new();
    OFF.get_or_init(|| std::env::var("AI_ABLATE").map(|v| v.split(',').map(|x| x.trim().to_string()).collect()).unwrap_or_default())
        .iter()
        .any(|x| x == name)
}

impl Default for AiConfig {
    fn default() -> Self {
        AiConfig { difficulty: Difficulty::Normal, cheat_vision: false }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Plan {
    /// Hold a strong position and let the enemy come.
    HoldHighGround { pos: Vec2 },
    /// Advance as a line, missiles ahead, cavalry on the wings.
    AdvanceInLine,
    /// Archer-heavy army on open ground: stand, shoot, and make the enemy
    /// come through the arrows. (Normal and Hard.)
    MissileDefence { pos: Vec2 },
    /// The enemy has more horse on one wing: advance in echelon with that
    /// wing held back and spears on it. `side` is -1 (left) or 1 (right) of
    /// the line's facing. (Hard.)
    RefuseFlank { side: f32 },
}

impl Plan {
    pub fn label(&self) -> &'static str {
        match self {
            Plan::HoldHighGround { .. } => "Hold the high ground",
            Plan::AdvanceInLine => "Advance in line",
            Plan::MissileDefence { .. } => "Missile defence",
            Plan::RefuseFlank { side } if *side < 0.0 => "Refuse the left flank",
            Plan::RefuseFlank { .. } => "Refuse the right flank",
        }
    }
    /// Plans that wait for the enemy at a fixed position.
    fn holds(&self) -> Option<Vec2> {
        match self {
            Plan::HoldHighGround { pos } | Plan::MissileDefence { pos } => Some(*pos),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Line,
    Missile,
    Cavalry,
    HorseArcher,
    Reserve,
    General,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum CavState {
    Wait,
    Flank { target: UnitId, waypoint: Vec2 },
    Charge { target: UnitId, since: u64 },
    Withdraw { until: u64 },
}

/// What one side knows about an enemy unit.
#[derive(Clone, Debug)]
pub struct Known {
    pub id: UnitId,
    pub pos: Vec2,
    pub radius: f32,
    pub facing: Vec2,
    pub class: UnitClass,
    pub alive: u32,
    pub power: f32,
    pub routing: bool,
    pub in_melee: bool,
    pub braced: bool,
    pub can_brace: bool,
    pub visible: bool,
}

/// The battle as seen from one side.
pub struct SideView {
    pub side: u8,
    pub enemies: Vec<Known>,
}

impl SideView {
    pub fn new(b: &Battle, side: u8, cheat: bool) -> Self {
        let mut enemies = Vec::new();
        for u in b.units.iter().filter(|u| u.side != side && u.alive > 0) {
            let vis = cheat || b.visible[side as usize][u.id as usize];
            let pos = if vis { Some(u.centroid) } else { b.last_seen[side as usize][u.id as usize] };
            let Some(pos) = pos else { continue };
            let def = &b.defs.defs[u.def];
            enemies.push(Known {
                id: u.id,
                pos,
                radius: u.radius,
                facing: u.facing,
                class: def.class,
                alive: u.alive,
                power: u.alive as f32 * def.power(),
                routing: u.is_routing(),
                in_melee: vis && u.in_melee,
                braced: vis && u.braced,
                can_brace: def.can_brace,
                visible: vis,
            });
        }
        SideView { side, enemies }
    }
    pub fn active(&self) -> impl Iterator<Item = &Known> {
        self.enemies.iter().filter(|e| !e.routing)
    }
    pub fn nearest_active(&self, p: Vec2, filter: impl Fn(&Known) -> bool) -> Option<&Known> {
        self.active()
            .filter(|e| filter(e))
            .min_by(|a, b| a.pos.distance(p).partial_cmp(&b.pos.distance(p)).unwrap())
    }
    pub fn centre(&self) -> Option<Vec2> {
        let (sum, w) = self
            .active()
            .fold((Vec2::ZERO, 0.0), |(s, w), e| (s + e.pos * e.alive as f32, w + e.alive as f32));
        (w > 0.0).then(|| sum / w)
    }
}

/// How favourable it is for `ours` to fight `theirs` in melee (-1..1).
fn matchup(ours: UnitClass, theirs: UnitClass) -> f32 {
    use UnitClass::*;
    match (ours, theirs) {
        (SpearInfantry, Cavalry | General | MissileCavalry) => 1.0,
        (SwordInfantry, SpearInfantry) => 0.8,
        (SwordInfantry | PolearmInfantry | SpearInfantry, MissileInfantry) => 0.9,
        (SwordInfantry, Cavalry | General) => -0.8,
        (PolearmInfantry, Cavalry | General) => 0.6,
        (PolearmInfantry, SwordInfantry) => 0.3,
        (SpearInfantry, SwordInfantry) => -0.5,
        _ => 0.0,
    }
}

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
    /// The first-sight re-plan has been made.
    sighted: bool,
    /// (tick, distance) to the nearest enemy, sampled every 5 s, to see them coming.
    last_enemy_dist: Option<(u64, f32)>,
    enemy_closing: bool,
    receiving: bool,
    rng: ChaCha8Rng,
    /// Human-readable trace of recent decisions (debug overlay).
    pub thoughts: Vec<String>,
}

impl AiCommander {
    pub fn new(side: u8, cfg: AiConfig, seed: u64) -> Self {
        AiCommander {
            side,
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
            sighted: false,
            last_enemy_dist: None,
            enemy_closing: false,
            receiving: false,
            rng: ChaCha8Rng::seed_from_u64(seed ^ 0xA1A1),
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
            Difficulty::Normal => Some(0.75),
            Difficulty::Hard => Some(0.6),
        }
    }

    pub fn role_of(&self, id: UnitId) -> Option<Role> {
        self.roles.get(&id).copied()
    }

    /// Deployment: choose an opening plan and arrange the army for it.
    pub fn deploy(&mut self, b: &mut Battle) {
        self.assign_roles(b);
        let (zmin, zmax) = b.map().deploy_zone(self.side);
        let enemy_zone = b.map().deploy_zone(1 - self.side);
        let enemy_c = (enemy_zone.0 + enemy_zone.1) * 0.5;
        if let Some(hill) = self.find_high_ground(b, (zmin + zmax) * 0.5, 260.0) {
            if b.in_deploy_zone(self.side, hill) && self.prefers_defence(b, None) {
                self.plan = Plan::HoldHighGround { pos: hill };
                self.line_anchor = Some(hill);
                self.line_facing = safe_norm(enemy_c - hill, self.line_facing);
                for (id, cmd) in self.formation_orders(b, hill, self.line_facing) {
                    if let Command::Move { dest, facing, files, .. } = cmd {
                        let _ = b.issue(self.side, Command::Deploy { unit: id, pos: dest, facing: facing.unwrap_or(self.line_facing), files });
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

    fn own<'a>(&self, b: &'a Battle, role: Role) -> Vec<&'a Unit> {
        b.units
            .iter()
            .filter(|u| u.side == self.side && u.is_active() && self.roles.get(&u.id) == Some(&role))
            .collect()
    }

    fn power(b: &Battle, u: &Unit) -> f32 {
        u.alive as f32 * b.defs.defs[u.def].power()
    }

    fn prefers_defence(&self, b: &Battle, view: Option<&SideView>) -> bool {
        let mine: Vec<&Unit> = b.units.iter().filter(|u| u.side == self.side && u.is_active()).collect();
        let my_power: f32 = mine.iter().map(|u| Self::power(b, u)).sum();
        let missile_power: f32 = mine
            .iter()
            .filter(|u| b.defs.defs[u.def].class.is_missile())
            .map(|u| Self::power(b, u))
            .sum();
        let enemy_power = view.map(|v| v.active().map(|e| e.power).sum::<f32>()).unwrap_or(0.0);
        missile_power > my_power * 0.35 || enemy_power > my_power * 1.25
    }

    /// Highest point within `radius` of `around` (coarse search).
    fn find_high_ground(&self, b: &Battle, around: Vec2, radius: f32) -> Option<Vec2> {
        let t = &b.terrain;
        let base = t.height_at(around);
        let mut best = (base + 6.0, None);
        let step = 20.0;
        let n = (radius / step) as i32;
        for iy in -n..=n {
            for ix in -n..=n {
                let p = around + Vec2::new(ix as f32 * step, iy as f32 * step);
                if !t.in_bounds(p) || p.distance(around) > radius || !t.passable(p) {
                    continue;
                }
                if t.kind_at(p) == TerrainKind::Forest {
                    continue;
                }
                let h = t.height_at(p);
                if h > best.0 {
                    best = (h, Some(p));
                }
            }
        }
        best.1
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

        if b.tick >= self.next_general {
            self.next_general = b.tick + self.cfg.difficulty.think_interval() * 3;
            self.general_layer(b, &view);
        }
        self.line_layer(b, &view, &mut out);
        self.missile_layer(b, &view, &mut out);
        self.reserve_layer(b, &view, &mut out);
        self.cavalry_layer(b, &view, &mut out);
        self.horse_archer_layer(b, &view, &mut out);
        self.general_unit_layer(b, &view, &mut out);

        // Drop orders identical (or nearly) to what each unit is already doing.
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
            if !dup {
                self.last.insert(id, cmd.clone());
                cmds.push(cmd);
            }
        }
        cmds
    }

    fn general_layer(&mut self, b: &Battle, view: &SideView) {
        let my_power: f32 = b.units.iter().filter(|u| u.side == self.side && u.is_active()).map(|u| Self::power(b, u)).sum();
        let enemy_power: f32 = view.active().map(|e| e.power).sum::<f32>() + 0.0; // (an empty sum is -0.0)
        if !view.enemies.is_empty() && self.first_contact.is_none() {
            self.first_contact = Some(b.tick);
        }
        let held_long = b.tick.saturating_sub(self.plan_since) > 20 * 240;
        let enemy_close = self
            .line_anchor
            .and_then(|a| view.nearest_active(a, |_| true).map(|e| e.pos.distance(a)))
            .unwrap_or(f32::MAX);
        let new_plan = match self.plan {
            Plan::HoldHighGround { pos } => {
                // Give up holding if the enemy won't come or we clearly outnumber them.
                if (held_long && enemy_close > 200.0) || (enemy_power > 0.0 && my_power > enemy_power * 1.8) {
                    Plan::AdvanceInLine
                } else {
                    Plan::HoldHighGround { pos }
                }
            }
            Plan::MissileDefence { pos } => {
                // Stop waiting once the arrows are spent, the enemy refuses to
                // come, or we have clearly won the exchange.
                let ammo = self.missile_ammo_share(b);
                if ammo < 0.3 || (held_long && enemy_close > 180.0) || (enemy_power > 0.0 && my_power > enemy_power * 1.6) {
                    Plan::AdvanceInLine
                } else {
                    Plan::MissileDefence { pos }
                }
            }
            Plan::RefuseFlank { side } => {
                // Once the fight is on, or their horse is spent, straighten the line.
                if self.engaged || self.enemy_cavalry_wing(b, view).is_none() {
                    Plan::AdvanceInLine
                } else {
                    Plan::RefuseFlank { side }
                }
            }
            Plan::AdvanceInLine => {
                if !self.engaged && self.plan_since == 0 {
                    self.opening_plan(b, view)
                } else if !self.engaged && !self.sighted && !view.enemies.is_empty() {
                    // On first sight of the enemy: stand and shoot if we have
                    // clearly more archers and guns (Normal, Hard); refuse a
                    // wing if their horse outweighs ours (Hard).
                    self.sighted = true;
                    let theirs = Self::missile_share_seen(view);
                    let centre = self.line_anchor.unwrap_or_else(|| self.own_centre(b));
                    if self.cfg.difficulty != Difficulty::Easy && !ablated("missile_defence") && self.missile_share(b) > 0.35 && theirs < self.missile_share(b) - 0.15 {
                        Plan::MissileDefence { pos: centre }
                    } else if self.cfg.difficulty == Difficulty::Hard && !ablated("refuse_flank") {
                        match self.enemy_cavalry_wing(b, view) {
                            Some(side) => Plan::RefuseFlank { side },
                            None => Plan::AdvanceInLine,
                        }
                    } else {
                        Plan::AdvanceInLine
                    }
                } else {
                    Plan::AdvanceInLine
                }
            }
        };
        if new_plan != self.plan || self.plan_since == 0 {
            self.plan = new_plan;
            self.plan_since = b.tick.max(1);
            let label = self.plan.label().to_string();
            self.note(format!("[{:.0}s] Plan: {label} (us {:.0} vs them {:.0})", b.time_s(), my_power, enemy_power));
        }
    }

    fn own_centre(&self, b: &Battle) -> Vec2 {
        let units: Vec<&Unit> = b.units.iter().filter(|u| u.side == self.side && u.is_active()).collect();
        if units.is_empty() {
            return Vec2::ZERO;
        }
        units.iter().map(|u| u.centroid).sum::<Vec2>() / units.len() as f32
    }

    /// The opening plan, from the army's make-up and the ground.
    fn opening_plan(&self, b: &Battle, view: &SideView) -> Plan {
        let centre = self.line_anchor.unwrap_or_else(|| self.own_centre(b));
        if self.prefers_defence(b, Some(view)) {
            if let Some(h) = self.find_high_ground(b, centre, 200.0) {
                return Plan::HoldHighGround { pos: h };
            }
        }
        if self.cfg.difficulty == Difficulty::Hard && !ablated("refuse_flank") {
            if let Some(side) = self.enemy_cavalry_wing(b, view) {
                return Plan::RefuseFlank { side };
            }
        }
        Plan::AdvanceInLine
    }

    /// Share of our power that shoots.
    fn missile_share(&self, b: &Battle) -> f32 {
        let mine: Vec<&Unit> = b.units.iter().filter(|u| u.side == self.side && u.is_active()).collect();
        let total: f32 = mine.iter().map(|u| Self::power(b, u)).sum();
        let missile: f32 = mine.iter().filter(|u| b.defs.defs[u.def].class.is_missile()).map(|u| Self::power(b, u)).sum();
        missile / total.max(1.0)
    }

    /// Share of the seen enemy's power that shoots.
    fn missile_share_seen(view: &SideView) -> f32 {
        let total: f32 = view.active().map(|e| e.power).sum();
        let missile: f32 = view.active().filter(|e| e.class.is_missile()).map(|e| e.power).sum();
        missile / total.max(1.0)
    }

    /// Ammunition left across our missile units (1 = full).
    fn missile_ammo_share(&self, b: &Battle) -> f32 {
        let (mut left, mut full) = (0u32, 0u32);
        for u in b.units.iter().filter(|u| u.side == self.side && u.is_active()) {
            if let Some(m) = b.defs.defs[u.def].missile.as_ref() {
                left += b.unit_ammo(u.id as usize);
                full += m.ammo * u.alive;
            }
        }
        if full == 0 { 0.0 } else { left as f32 / full as f32 }
    }

    /// If the enemy's cavalry clearly outweighs ours and sits on one wing,
    /// that wing (-1 left, 1 right of our facing).
    fn enemy_cavalry_wing(&self, b: &Battle, view: &SideView) -> Option<f32> {
        let mine: f32 = b
            .units
            .iter()
            .filter(|u| u.side == self.side && u.is_active() && b.defs.defs[u.def].class.is_cavalry() && !u.is_general)
            .map(|u| Self::power(b, u))
            .sum();
        let theirs: Vec<&Known> = view.active().filter(|e| e.class.is_cavalry() && e.class != UnitClass::General).collect();
        let their_power: f32 = theirs.iter().map(|e| e.power).sum();
        if their_power < mine * 1.5 || their_power <= 0.0 {
            return None;
        }
        let anchor = self.line_anchor.unwrap_or_else(|| self.own_centre(b));
        let right = right_of(self.line_facing);
        let lean: f32 = theirs.iter().map(|e| (e.pos - anchor).dot(right).signum() * e.power).sum::<f32>() / their_power;
        (lean.abs() > 0.5).then_some(lean.signum())
    }

    fn enemy_target_point(&self, b: &Battle, view: &SideView) -> Vec2 {
        view.centre().unwrap_or_else(|| {
            let z = b.map().deploy_zone(1 - self.side);
            (z.0 + z.1) * 0.5
        })
    }

    /// Slot positions along the main line for line units.
    fn formation_orders(&self, b: &Battle, anchor: Vec2, facing: Vec2) -> Vec<(UnitId, Command)> {
        let mut line = self.own(b, Role::Line);
        // Spears on the outside protect the flanks against cavalry; swords centre.
        line.sort_by_key(|u| {
            let c = b.defs.defs[u.def].class;
            match c {
                UnitClass::SpearInfantry => 0,
                UnitClass::PolearmInfantry => 1,
                _ => 2,
            }
        });
        let mut ordered: Vec<&Unit> = Vec::new();
        for (i, u) in line.into_iter().enumerate() {
            if i % 2 == 0 {
                ordered.push(u);
            } else {
                ordered.insert(0, u);
            }
        }
        // Put strongest in the middle: reorder so non-spears sit centrally.
        let gap = 4.0;
        let widths: Vec<f32> = ordered.iter().map(|u| u.files as f32 * b.defs.defs[u.def].spacing_x).collect();
        let total: f32 = widths.iter().sum::<f32>() + gap * ordered.len().saturating_sub(1) as f32;
        let right = right_of(facing);
        let mut x = -total * 0.5;
        let mut out = Vec::new();
        let refused = match self.plan {
            Plan::RefuseFlank { side } => side,
            _ => 0.0,
        };
        for (u, w) in ordered.iter().zip(widths) {
            let along = x + w * 0.5;
            let mut p = anchor + right * along;
            // Echelon: the refused wing stands progressively further back.
            if refused != 0.0 && along * refused > 0.0 {
                p -= facing * (along.abs() / (total * 0.5).max(1.0)) * 45.0;
            }
            let dest = self.clear_ground(b, p, facing);
            out.push((u.id, Command::Move { unit: u.id, dest, facing: Some(facing), files: None, run: false }));
            x += w + gap;
        }
        out
    }

    /// Formations fight badly in woods: move a slot that falls in forest to
    /// the nearest open ground just behind or beside it (Normal and Hard).
    fn clear_ground(&self, b: &Battle, p: Vec2, facing: Vec2) -> Vec2 {
        let t = &b.terrain;
        let p = t.nearest_passable(p);
        if self.cfg.difficulty == Difficulty::Easy || ablated("forest") || t.kind_at(p) != TerrainKind::Forest {
            return p;
        }
        let right = right_of(facing);
        for r in [10.0, 20.0, 30.0, 45.0] {
            for dir in [-facing, right, -right, -facing + right, -facing - right, facing] {
                let q = p + dir.normalize() * r;
                if t.in_bounds(q) && t.passable(q) && t.kind_at(q) != TerrainKind::Forest {
                    return q;
                }
            }
        }
        p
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

    fn line_layer(&mut self, b: &Battle, view: &SideView, out: &mut Vec<(UnitId, Command)>) {
        self.update_roles(b);
        let line = self.own(b, Role::Line);
        if line.is_empty() {
            return;
        }
        let line_centre = line.iter().map(|u| u.centroid).sum::<Vec2>() / line.len() as f32;
        let anchor = *self.line_anchor.get_or_insert(line_centre + self.line_facing * 2.0);
        let target = self.enemy_target_point(b, view);
        let facing = safe_norm(target - anchor, self.line_facing);
        let nearest_enemy = view.nearest_active(anchor, |e| !e.class.is_cavalry() || e.in_melee).map(|e| e.pos.distance(anchor));
        let any_melee = line.iter().any(|u| u.in_melee);
        let settled = line.iter().all(|u| !u.marching && u.cohesion_err < 3.0);

        // Engagement decision: close in once the enemy is near, or after the
        // missiles have had time to work.
        let have_missiles = !self.own(b, Role::Missile).is_empty();
        let contact_time = self.first_contact.map(|t| b.tick.saturating_sub(t)).unwrap_or(0);
        let enemy_dist = nearest_enemy.unwrap_or(f32::MAX);
        let should_engage = any_melee
            || enemy_dist < 70.0
            || (self.cfg.difficulty == Difficulty::Easy && view.active().any(|e| e.visible))
            || (matches!(self.plan, Plan::AdvanceInLine | Plan::RefuseFlank { .. }) && enemy_dist < 220.0 && (!have_missiles || contact_time > 20 * 75));
        if should_engage && !self.engaged {
            self.engaged = true;
            self.note(format!("[{:.0}s] Line engages", b.time_s()));
        }

        if self.engaged {
            let disciplined = self.cfg.difficulty != Difficulty::Easy && !ablated("no_chase");
            for u in &line {
                if u.in_melee {
                    continue;
                }
                let my_class = b.defs.defs[u.def].class;
                let foot = !my_class.is_cavalry();
                let closest = view
                    .nearest_active(u.centroid, |e| e.visible)
                    .map(|e| (e.pos.distance(u.centroid) - e.radius - u.radius, e.class));
                // Exhausted infantry that chases routers into arrow fire loses
                // battles it had won: rest instead, unless the enemy is upon us.
                if let Some(rest_at) = self.rest_threshold() {
                    let threatened = closest.is_some_and(|(d, _)| d < 45.0);
                    if u.fatigue > rest_at && !threatened {
                        let shot_at = u.under_fire > 2.0;
                        if shot_at && u.fatigue > 0.85 {
                            // Too tired to charge the shooters: step back out of range.
                            let back = Self::inside(b, u.centroid - facing * 45.0, 40.0);
                            out.push((u.id, Command::Move { unit: u.id, dest: back, facing: Some(facing), files: None, run: false }));
                        } else if !shot_at && !matches!(u.order, Order::Idle) {
                            out.push((u.id, Command::Halt { unit: u.id }));
                        }
                        if !shot_at {
                            continue;
                        }
                    }
                }
                // Attack the enemy unit nearest this unit, preferring what's in front.
                let best = view
                    .active()
                    .filter(|e| e.visible)
                    // Foot soldiers can't catch horsemen: don't chase cavalry
                    // (or the general) that isn't already fighting.
                    .filter(|e| !(disciplined && foot && (e.class.is_cavalry() || e.class == UnitClass::General) && !e.in_melee && e.pos.distance(u.centroid) > e.radius + 25.0))
                    .map(|e| {
                        let d = e.pos.distance(u.centroid);
                        let ahead = safe_norm(e.pos - u.centroid, u.facing).dot(facing);
                        let mut score = d - ahead * 30.0;
                        if e.class.is_cavalry() && !e.in_melee {
                            score += 80.0; // don't chase horses
                        }
                        if self.cfg.difficulty != Difficulty::Easy {
                            score -= matchup(b.defs.defs[u.def].class, e.class) * if self.cfg.difficulty == Difficulty::Hard { 40.0 } else { 15.0 };
                        }
                        if self.cfg.difficulty == Difficulty::Easy {
                            score = d; // just the nearest
                        }
                        (score, e)
                    })
                    .min_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
                match best {
                    Some((_, e)) if e.pos.distance(u.centroid) < 260.0 => {
                        // Charge only the last stretch, and only with breath left.
                        let run = e.pos.distance(u.centroid) < 45.0 && (!disciplined || u.fatigue < 0.5);
                        out.push((u.id, Command::Attack { unit: u.id, target: e.id, run }));
                    }
                    _ => {
                        // Nothing in reach: press on toward the enemy's foot
                        // soldiers (marching after horsemen only exhausts us).
                        let foot_targets = view.active().any(|e| !e.class.is_cavalry() && e.class != UnitClass::General);
                        if disciplined && foot && !foot_targets {
                            if !matches!(u.order, Order::Idle) && !u.marching {
                                out.push((u.id, Command::Halt { unit: u.id }));
                            }
                            continue;
                        }
                        if !u.marching {
                            let dir = safe_norm(target - u.centroid, facing);
                            let dest = b.terrain.nearest_passable(u.centroid + dir * 60.0);
                            out.push((u.id, Command::Move { unit: u.id, dest, facing: Some(dir), files: None, run: false }));
                        }
                    }
                }
            }
            return;
        }

        // Timing (Hard): if the enemy is marching at us, let them come. They
        // arrive tired and strung out; we meet them fresh with a counter-charge.
        // Compare with the distance 5 s ago: walking infantry closes ~7 m.
        if enemy_dist < f32::MAX {
            match self.last_enemy_dist {
                Some((t, d)) if b.tick >= t + 100 => {
                    self.enemy_closing = d - enemy_dist > 3.0;
                    self.last_enemy_dist = Some((b.tick, enemy_dist));
                }
                None => self.last_enemy_dist = Some((b.tick, enemy_dist)),
                _ => {}
            }
        }
        let receive = self.cfg.difficulty == Difficulty::Hard && !ablated("receive") && self.enemy_closing && enemy_dist < 450.0;
        if receive && !self.receiving {
            self.note(format!("[{:.0}s] Enemy advancing: wait for them", b.time_s()));
        }
        self.receiving = receive;
        let new_anchor = match self.plan {
            Plan::HoldHighGround { pos } | Plan::MissileDefence { pos } => pos,
            Plan::AdvanceInLine | Plan::RefuseFlank { .. } => {
                if settled && enemy_dist > 150.0 && !receive {
                    let step = 35.0_f32.min((target - anchor).length() - 140.0).max(0.0);
                    anchor + facing * step
                } else {
                    anchor
                }
            }
        };
        let new_anchor = b.terrain.nearest_passable(new_anchor);
        self.line_anchor = Some(new_anchor);
        self.line_facing = facing;
        out.extend(self.formation_orders(b, new_anchor, facing));
    }

    fn missile_layer(&mut self, b: &Battle, view: &SideView, out: &mut Vec<(UnitId, Command)>) {
        let missiles = self.own(b, Role::Missile);
        if missiles.is_empty() {
            return;
        }
        let anchor = self.line_anchor.unwrap_or_else(|| self.own_centre(b));
        let facing = self.line_facing;
        let right = right_of(facing);
        let hw = self.line_half_width(b);
        let n = missiles.len();
        for (i, u) in missiles.iter().enumerate() {
            let def = &b.defs.defs[u.def];
            let ammo = b.unit_ammo(u.id as usize);
            let threat = view
                .nearest_active(u.centroid, |e| !e.class.is_missile() || e.class == UnitClass::MissileCavalry)
                .map(|e| (e.pos.distance(u.centroid) - e.radius, e.id));
            let slot_x = if n == 1 { 0.0 } else { -hw * 0.8 + 1.6 * hw * i as f32 / (n - 1) as f32 };
            let ahead = anchor + right * slot_x + facing * 30.0;
            let behind = anchor + right * slot_x - facing * 30.0;
            if u.in_melee {
                continue;
            }
            if ammo == 0 {
                // Out of ammunition: join the line from behind as a weak reserve.
                out.push((u.id, Command::Move { unit: u.id, dest: b.terrain.nearest_passable(behind), facing: Some(facing), files: None, run: false }));
                continue;
            }
            match threat {
                Some((d, _)) if d < 55.0 && self.cfg.difficulty != Difficulty::Easy => {
                    // Fall back behind the line.
                    out.push((u.id, Command::Move { unit: u.id, dest: Self::inside(b, behind, 40.0), facing: Some(facing), files: None, run: true }));
                }
                _ => {
                    let in_front = u.centroid.distance(behind) > u.centroid.distance(ahead);
                    let bullets = def.missile.as_ref().is_some_and(|m| m.kind == MissileKind::Bullet);
                    // In a missile defence, arrows shoot over the line from
                    // behind it from the start; guns need a clear line of fire.
                    let arrows_behind = matches!(self.plan, Plan::MissileDefence { .. }) && !bullets;
                    // Stay ahead until the fight starts, then keep shooting from wherever we are.
                    if !self.engaged || in_front || arrows_behind {
                        let dest = if arrows_behind { behind } else if self.engaged && bullets { ahead } else if self.engaged { behind } else { ahead };
                        out.push((u.id, Command::Move { unit: u.id, dest: b.terrain.nearest_passable(dest), facing: Some(facing), files: None, run: false }));
                    }
                    if !u.fire_at_will {
                        out.push((u.id, Command::FireAtWill { unit: u.id, on: true }));
                    }
                    // Hard: concentrate missiles on the most threatening enemy in range.
                    if self.cfg.difficulty == Difficulty::Hard {
                        if let Some(m) = def.missile.as_ref() {
                            let focus = view
                                .active()
                                .filter(|e| e.visible && e.pos.distance(u.centroid) < m.range * 0.95)
                                .filter(|e| m.kind == MissileKind::Arrow || !e.in_melee)
                                .min_by(|a, c| {
                                    let sa = a.pos.distance(anchor) - if a.class.is_missile() { 40.0 } else { 0.0 };
                                    let sc = c.pos.distance(anchor) - if c.class.is_missile() { 40.0 } else { 0.0 };
                                    sa.partial_cmp(&sc).unwrap()
                                });
                            if let Some(f) = focus {
                                out.push((u.id, Command::Attack { unit: u.id, target: f.id, run: false }));
                            }
                        }
                    }
                }
            }
        }
    }

    fn reserve_layer(&mut self, b: &Battle, view: &SideView, out: &mut Vec<(UnitId, Command)>) {
        let reserves = self.own(b, Role::Reserve);
        let anchor = self.line_anchor.unwrap_or_else(|| self.own_centre(b));
        let facing = self.line_facing;
        for u in reserves {
            if u.in_melee {
                continue;
            }
            // Threats: enemies attacking our missiles or the line's flanks.
            let threat = b
                .units
                .iter()
                .filter(|o| o.side == self.side && o.alive > 0 && (o.in_melee || o.flanked > 0))
                .filter_map(|o| {
                    view.nearest_active(o.centroid, |e| e.visible).filter(|e| e.pos.distance(o.centroid) < o.radius + e.radius + 25.0).map(|e| {
                        let priority = if b.defs.defs[o.def].class.is_missile() { 0.0 } else if o.flanked > 0 { 20.0 } else { 60.0 };
                        (priority + e.pos.distance(u.centroid) * 0.3, e.id)
                    })
                })
                .min_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
            if let Some((_, target)) = threat {
                if self.engaged || self.plan.holds().is_some() {
                    out.push((u.id, Command::Attack { unit: u.id, target, run: true }));
                    continue;
                }
            }
            // Hard: counterattack. Swing round and hit the flank of an enemy
            // unit that is locked in melee with our line.
            if self.cfg.difficulty == Difficulty::Hard && !ablated("reserve") && self.engaged && u.fatigue < 0.5 {
                let locked = view
                    .active()
                    .filter(|e| e.visible && e.in_melee && !e.class.is_cavalry())
                    .min_by(|a, c| a.pos.distance(u.centroid).partial_cmp(&c.pos.distance(u.centroid)).unwrap());
                if let Some(e) = locked.filter(|e| e.pos.distance(u.centroid) < 250.0) {
                    let side = if (u.centroid - e.pos).dot(right_of(e.facing)) >= 0.0 { 1.0 } else { -1.0 };
                    let flank = Self::inside(b, e.pos + right_of(e.facing) * side * (e.radius + 25.0), 30.0);
                    if u.centroid.distance(flank) > 30.0 && u.centroid.distance(e.pos) > e.radius + 30.0 {
                        out.push((u.id, Command::Move { unit: u.id, dest: flank, facing: None, files: None, run: u.centroid.distance(flank) < 90.0 }));
                    } else {
                        out.push((u.id, Command::Attack { unit: u.id, target: e.id, run: true }));
                    }
                    continue;
                }
            }
            if !matches!(u.order, Order::Attack { .. }) {
                let dest = b.terrain.nearest_passable(anchor - facing * 45.0);
                out.push((u.id, Command::Move { unit: u.id, dest, facing: Some(facing), files: None, run: false }));
            }
        }
    }

    fn cavalry_layer(&mut self, b: &Battle, view: &SideView, out: &mut Vec<(UnitId, Command)>) {
        let cav = self.own(b, Role::Cavalry);
        let anchor = self.line_anchor.unwrap_or_else(|| self.own_centre(b));
        let facing = self.line_facing;
        let right = right_of(facing);
        let hw = self.line_half_width(b);
        let line_engaged = b.units.iter().any(|u| u.side == self.side && u.in_melee && self.roles.get(&u.id) == Some(&Role::Line));
        for (i, u) in cav.iter().enumerate() {
            let flank_side = if i % 2 == 0 { -1.0 } else { 1.0 };
            let wait_pos = b.terrain.nearest_passable(anchor + right * flank_side * (hw + 40.0 + 30.0 * (i / 2) as f32) - facing * 10.0);
            let state = *self.cav.get(&u.id).unwrap_or(&CavState::Wait);
            let simple = self.cfg.difficulty == Difficulty::Easy;
            let next = match state {
                CavState::Wait => {
                    let ready = line_engaged || self.engaged || simple;
                    if ready && u.fatigue < 0.6 {
                        match self.pick_cav_target(view, u) {
                            Some(t) => {
                                let te = view.enemies.iter().find(|e| e.id == t).unwrap();
                                // Ride around to the target's rear.
                                let rear = te.pos - te.facing * (te.radius + 45.0);
                                let wp = b.terrain.nearest_passable(rear + right * flank_side * 30.0);
                                if simple || u.centroid.distance(rear) < 50.0 {
                                    CavState::Charge { target: t, since: b.tick }
                                } else {
                                    CavState::Flank { target: t, waypoint: wp }
                                }
                            }
                            None => CavState::Wait,
                        }
                    } else {
                        CavState::Wait
                    }
                }
                CavState::Flank { target, waypoint } => {
                    let te = view.enemies.iter().find(|e| e.id == target && !e.routing);
                    match te {
                        None => CavState::Wait,
                        Some(te) => {
                            let rear = te.pos - te.facing * (te.radius + 45.0);
                            if u.centroid.distance(waypoint) < 25.0 || u.centroid.distance(rear) < 40.0 {
                                CavState::Charge { target, since: b.tick }
                            } else if u.in_melee {
                                CavState::Charge { target, since: b.tick }
                            } else {
                                CavState::Flank { target, waypoint: b.terrain.nearest_passable(rear + right * flank_side * 20.0) }
                            }
                        }
                    }
                }
                CavState::Charge { target, since } => {
                    let te = view.enemies.iter().find(|e| e.id == target);
                    let fighting_long = b.tick.saturating_sub(since) > 20 * 14 && u.in_melee;
                    match te {
                        None => CavState::Wait,
                        Some(te) if te.routing => {
                            // Chase the routers for a short while, then come back.
                            if b.tick.saturating_sub(since) > 20 * 30 { CavState::Withdraw { until: b.tick + 20 * 10 } } else { CavState::Charge { target, since } }
                        }
                        Some(te) if !simple && te.braced && !te.in_melee && te.pos.distance(u.centroid) < 60.0 && safe_norm(u.centroid - te.pos, te.facing).dot(te.facing) > 0.3 => {
                            // Never charge a braced spear wall head-on.
                            CavState::Withdraw { until: b.tick + 20 * 8 }
                        }
                        _ if fighting_long && (u.fatigue > 0.5 || u.morale_state == MoraleState::Wavering) => CavState::Withdraw { until: b.tick + 20 * 15 },
                        _ if fighting_long && !simple => CavState::Withdraw { until: b.tick + 20 * 6 }, // cycle charge
                        _ => CavState::Charge { target, since },
                    }
                }
                CavState::Withdraw { until } => {
                    if b.tick >= until && !u.in_melee {
                        CavState::Wait
                    } else {
                        CavState::Withdraw { until }
                    }
                }
            };
            if next != state {
                self.cav.insert(u.id, next);
            }
            match next {
                CavState::Wait => out.push((u.id, Command::Move { unit: u.id, dest: wait_pos, facing: Some(facing), files: None, run: false })),
                CavState::Flank { waypoint, .. } => out.push((u.id, Command::Move { unit: u.id, dest: waypoint, facing: None, files: None, run: true })),
                CavState::Charge { target, .. } => out.push((u.id, Command::Attack { unit: u.id, target, run: true })),
                CavState::Withdraw { .. } => {
                    let away = view
                        .nearest_active(u.centroid, |_| true)
                        .map(|e| safe_norm(u.centroid - e.pos, -facing))
                        .unwrap_or(-facing);
                    let dest = Self::inside(b, u.centroid + away * 70.0, 40.0);
                    if !matches!(u.order, Order::Move { .. }) || u.centroid.distance(dest) > 60.0 {
                        out.push((u.id, Command::Move { unit: u.id, dest, facing: Some(facing), files: None, run: true }));
                    }
                }
            }
        }
    }

    fn pick_cav_target(&self, view: &SideView, u: &Unit) -> Option<UnitId> {
        let careful = self.cfg.difficulty != Difficulty::Easy;
        view.active()
            .filter(|e| e.visible)
            .filter(|e| !careful || !(e.can_brace && !e.in_melee))
            .map(|e| {
                let d = e.pos.distance(u.centroid);
                let mut score = d;
                if e.class.is_missile() && !e.class.is_cavalry() {
                    score -= 120.0;
                }
                if e.in_melee {
                    score -= 80.0;
                }
                if e.class == UnitClass::General {
                    score -= 40.0;
                }
                if e.class.is_cavalry() && !e.in_melee {
                    score += 60.0;
                }
                (score, e.id)
            })
            .min_by(|a, b| a.0.partial_cmp(&b.0).unwrap())
            .map(|x| x.1)
    }

    fn horse_archer_layer(&mut self, b: &Battle, view: &SideView, out: &mut Vec<(UnitId, Command)>) {
        let anchor = self.line_anchor.unwrap_or_else(|| self.own_centre(b));
        let facing = self.line_facing;
        for (i, u) in self.own(b, Role::HorseArcher).into_iter().enumerate() {
            let ammo = b.unit_ammo(u.id as usize);
            let threat = view.nearest_active(u.centroid, |e| !e.class.is_missile() || e.class.is_cavalry());
            if let Some(t) = threat {
                let d = t.pos.distance(u.centroid) - t.radius;
                if d < 70.0 && !u.in_melee {
                    let away = safe_norm(u.centroid - t.pos, -facing);
                    let dest = Self::inside(b, u.centroid + away * 80.0, 40.0);
                    out.push((u.id, Command::Move { unit: u.id, dest, facing: Some(-away), files: None, run: true }));
                    continue;
                }
            }
            if ammo == 0 {
                // Becomes light cavalry: chase routers or wait on the flank.
                if let Some(r) = view.enemies.iter().filter(|e| e.routing && e.visible).min_by(|a, c| a.pos.distance(u.centroid).partial_cmp(&c.pos.distance(u.centroid)).unwrap()) {
                    out.push((u.id, Command::Attack { unit: u.id, target: r.id, run: true }));
                }
                continue;
            }
            let target = view.nearest_active(u.centroid, |e| e.visible && !e.class.is_cavalry());
            match target {
                Some(t) if self.engaged || t.pos.distance(anchor) < 300.0 => {
                    out.push((u.id, Command::Attack { unit: u.id, target: t.id, run: true }));
                }
                _ => {
                    let side = if i % 2 == 0 { 1.0 } else { -1.0 };
                    let dest = b.terrain.nearest_passable(anchor + right_of(facing) * side * (self.line_half_width(b) + 90.0));
                    out.push((u.id, Command::Move { unit: u.id, dest, facing: Some(facing), files: None, run: false }));
                }
            }
        }
    }

    fn general_unit_layer(&mut self, b: &Battle, view: &SideView, out: &mut Vec<(UnitId, Command)>) {
        let Some(g) = self.own(b, Role::General).into_iter().next() else { return };
        let anchor = self.line_anchor.unwrap_or_else(|| self.own_centre(b));
        let facing = self.line_facing;
        // Rally wavering or routing units nearby.
        if g.rally_cooldown <= 0.0 && self.cfg.difficulty != Difficulty::Easy {
            let shaky = b
                .units
                .iter()
                .filter(|u| u.side == self.side && u.id != g.id && u.alive > 0)
                .filter(|u| matches!(u.morale_state, MoraleState::Wavering | MoraleState::Routing))
                .filter(|u| u.centroid.distance(g.centroid) < 85.0)
                .count();
            if shaky >= 1 {
                out.push((g.id, Command::Rally { unit: g.id }));
                self.last.remove(&g.id);
            }
        }
        let danger = view.nearest_active(g.centroid, |e| e.visible).map(|e| (e.pos.distance(g.centroid) - e.radius, e));
        if let Some((d, e)) = danger {
            let my_power: f32 = b.units.iter().filter(|u| u.side == self.side && u.is_active()).map(|u| Self::power(b, u)).sum();
            let enemy_power: f32 = view.active().map(|e| e.power).sum();
            if my_power > enemy_power * 2.5 && e.in_melee && self.cfg.difficulty == Difficulty::Hard {
                out.push((g.id, Command::Attack { unit: g.id, target: e.id, run: true }));
                return;
            }
            if d < 45.0 && !g.in_melee {
                let away = safe_norm(g.centroid - e.pos, -facing);
                let dest = Self::inside(b, g.centroid + away * 60.0, 40.0);
                out.push((g.id, Command::Move { unit: g.id, dest, facing: Some(facing), files: None, run: true }));
                return;
            }
        }
        // Stay behind the centre, where the aura covers the most units.
        let jitter = Vec2::new(self.rng.random_range(-3.0..3.0), 0.0);
        let dest = b.terrain.nearest_passable(anchor - facing * 55.0 + jitter);
        if g.centroid.distance(dest) > 15.0 {
            out.push((g.id, Command::Move { unit: g.id, dest, facing: Some(facing), files: None, run: false }));
        }
    }
}
