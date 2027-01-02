//! Carrying out manoeuvres that need several units and stages (`htn.rs` plans
//! them). The units that take part get their orders from here alone, and go back
//! to their usual role when the manoeuvre is over or has failed. The line does
//! what it always does: it is the anvil.
use super::cavalry::CavState;
use super::AiCommander;
use crate::config::{ablated, Difficulty};
use crate::htn::{plan, Facts, Goal, Step};
use crate::params::ticks;
use crate::plan::Role;
use crate::view::{Known, SideView};
use sim_core::math::{right_of, safe_norm};
use sim_core::*;

/// Close enough to a place to count as there.
const THERE: f32 = 35.0;
/// How long to leave manoeuvres alone after one has failed.
const PAUSE_S: f32 = 45.0;

#[derive(Clone, Debug)]
pub struct Manoeuvre {
    pub goal: Goal,
    steps: Vec<Step>,
    at: usize,
    since: u64,
    units: Vec<UnitId>,
    target: UnitId,
    /// Where to wait for the moment to strike, and the way there.
    place: Vec2,
    by: Option<Vec2>,
    /// For a hammer: how far to the side of our line the place is. It moves
    /// along with the lines.
    across: Option<f32>,
    /// Seconds the slowest unit needs to walk there.
    travel_s: f32,
    /// Ticks by which they were there sooner: the line walks, so they wait longer.
    early: u64,
}

impl Manoeuvre {
    pub fn step(&self) -> Step {
        self.steps[self.at]
    }
    pub fn label(&self) -> String {
        format!("{} ({}/{}): {}", self.goal.label(), self.at + 1, self.steps.len(), self.step().label())
    }
}

enum Progress {
    Going,
    Done,
    Failed(&'static str),
}

/// How much a manoeuvre is worth and with whom, where and against whom.
struct Opportunity {
    score: f32,
    units: Vec<UnitId>,
    target: UnitId,
    place: Vec2,
    by: Option<Vec2>,
    across: Option<f32>,
}

impl AiCommander {
    /// Beside the enemy who is `distance` away, `across` to the side of our
    /// line; and the corner to go round on the way.
    fn flank_place(&self, b: &Battle, across: f32, distance: f32) -> (Vec2, Vec2) {
        let anchor = self.line_anchor.unwrap_or_else(|| self.own_centre(b));
        let by = anchor + right_of(self.line_facing) * across;
        // Whoever waits for them strikes from beside its own line.
        let ahead = if self.plan.holds().is_some() { 30.0 } else { distance.min(600.0) };
        (Self::inside(b, by, 40.0), Self::inside(b, by + self.line_facing * ahead, 40.0))
    }

    /// Whether a unit takes its orders from a manoeuvre.
    pub(super) fn claimed(&self, id: UnitId) -> bool {
        self.manoeuvre.as_ref().is_some_and(|m| m.units.contains(&id))
    }

    /// The striking force is still on its way, so the line had better wait.
    pub(super) fn hammer_on_its_way(&self) -> bool {
        self.manoeuvre.as_ref().is_some_and(|m| matches!(m.step(), Step::RideRound | Step::MarchRound | Step::Mass))
    }

    /// Start a manoeuvre if a good one is possible. Normal knows only one.
    pub(super) fn consider_manoeuvre(&mut self, b: &Battle, view: &SideView) {
        if self.manoeuvre.is_some() || b.tick < self.next_manoeuvre || ablated("manoeuvres") || self.in_a_hurry(b) {
            return;
        }
        let goals: &[Goal] = match self.cfg.difficulty {
            Difficulty::Easy => &[],
            Difficulty::Normal => &[Goal::HammerAndAnvil],
            Difficulty::Hard => &Goal::ALL,
        };
        let mut best: Option<(Goal, Vec<Step>, Opportunity)> = None;
        for &goal in goals {
            let Some((facts, option)) = self.opportunity(b, view, goal) else { continue };
            let Some(steps) = plan(goal, facts) else { continue };
            if option.score > best.as_ref().map_or(0.5, |b| b.2.score) {
                best = Some((goal, steps, option));
            }
        }
        let Some((goal, steps, o)) = best else { return };
        let travel_s = o.units.iter().map(|&id| {
            let u = &b.units[id as usize];
            let by = o.by.unwrap_or(o.place);
            (u.centroid.distance(by) + by.distance(o.place)) / b.defs.defs[u.def].walk_speed
        });
        let travel_s = travel_s.fold(0.0, f32::max);
        let m = Manoeuvre {
            goal,
            steps,
            at: 0,
            since: b.tick,
            units: o.units,
            target: o.target,
            place: o.place,
            by: o.by,
            across: o.across,
            travel_s,
            early: 0,
        };
        self.note(format!("[{:.0}s] {}", b.time_s(), m.label()));
        self.manoeuvre = Some(m);
    }

    /// What a goal would need, and how promising it looks from 0 to about 1.
    fn opportunity(&self, b: &Battle, view: &SideView, goal: Goal) -> Option<(Facts, Opportunity)> {
        let anchor = self.line_anchor?;
        let facing = self.line_facing;
        let right = right_of(facing);
        let foot = |e: &&Known| !e.class.is_cavalry() && e.class != UnitClass::General;
        let nearest = view.active().filter(foot).min_by(|a, c| a.pos.distance(anchor).total_cmp(&c.pos.distance(anchor)))?;
        let distance = nearest.pos.distance(anchor);
        let line = self.own(b, Role::Line);
        let fresh = |role| self.own(b, role).into_iter().filter(|u| u.fatigue < 0.5 && !u.in_melee).collect::<Vec<_>>();
        let (horse, reserve) = (fresh(Role::Cavalry), fresh(Role::Reserve));
        let ids = |v: &[&Unit]| v.iter().map(|u| u.id).collect::<Vec<_>>();
        let power = |v: &[&Unit]| v.iter().map(|u| Self::power(b, u)).sum::<f32>();
        let mut facts = Facts {
            horse: horse.len(),
            reserve: reserve.len(),
            line: line.len(),
            pinned: line.iter().any(|u| u.in_melee),
            ..Facts::default()
        };
        let us = power(&line).max(1.0);
        let option = match goal {
            Goal::HammerAndAnvil => {
                if !(100.0..550.0).contains(&distance) {
                    return None;
                }
                // Their extent across the field, as seen from our line.
                let across: Vec<f32> = view.active().filter(foot).map(|e| (e.pos - anchor).dot(right)).collect();
                let (lo, hi) = across.iter().fold((f32::MAX, f32::MIN), |(lo, hi), &x| (lo.min(x), hi.max(x)));
                let half = self.line_half_width(b);
                let sides = [lo.min(-half) - 120.0, hi.max(half) + 120.0].map(|x| {
                    let (by, place) = self.flank_place(b, x, distance);
                    (self.influence.danger_along(&[anchor, by, place]), place, by, x)
                });
                let (_, place, by, x) = if sides[0].0 <= sides[1].0 { sides[0] } else { sides[1] };
                let hammer = if horse.len() >= 2 { &horse } else { &reserve };
                let strength = power(hammer);
                facts.flank_open = self.influence.theirs(place) < strength * 0.5 && place.distance(anchor) > 60.0;
                let score = self.p.hammer + 0.8 * (strength / us).min(1.0) - 0.3 * self.influence.missiles(place) / strength.max(1.0);
                Opportunity { score, units: ids(hammer), target: nearest.id, place, by: Some(by), across: Some(x) }
            }
            Goal::FeignedRetreat => {
                // Whoever didn't fall for it once won't the next time.
                if self.outcomes.iter().any(|(g, how)| *g == goal && *how != "done") {
                    return None;
                }
                let bait =
                    self.own(b, Role::HorseArcher).into_iter().chain(horse.iter().copied()).find(|u| u.fatigue < 0.3 && !u.in_melee)?;
                facts.horse = 1;
                facts.can_lure =
                    self.plan.holds().is_some() && (160.0..380.0).contains(&distance) && !self.enemy_closing && nearest.visible;
                // Pointless against archers, who shoot instead of running after us.
                let score = self.p.lure - 0.5 * Self::missile_share_seen(view);
                let place = Self::inside(b, anchor - facing * 40.0, 40.0);
                Opportunity { score, units: vec![bait.id], target: nearest.id, place, by: None, across: None }
            }
            Goal::RefuseAndCounter => {
                let (side, lean) = self.enemy_cavalry_wing(b, view)?;
                facts.horse_wing = true;
                let place = Self::inside(b, anchor + right * side * self.line_half_width(b) - facing * 50.0, 40.0);
                let target = view
                    .active()
                    .filter(|e| e.class.is_cavalry())
                    .min_by(|a, c| a.pos.distance(place).total_cmp(&c.pos.distance(place)))?;
                // Swords and archers are no use against horse.
                let spears: Vec<&Unit> = reserve.iter().copied().filter(|u| b.defs.defs[u.def].class != UnitClass::SwordInfantry).collect();
                facts.reserve = spears.len();
                Opportunity { score: self.p.counter + 0.4 * lean, units: ids(&spears), target: target.id, place, by: None, across: None }
            }
            Goal::Breakthrough => {
                if self.plan.holds().is_some() || !(100.0..320.0).contains(&distance) {
                    return None;
                }
                let support = |e: &Known| self.influence.theirs(e.pos);
                let seen: Vec<&Known> = view.active().filter(foot).filter(|e| e.visible).collect();
                let mean = seen.iter().map(|e| support(e)).sum::<f32>() / seen.len().max(1) as f32;
                let weak = seen.iter().min_by(|a, c| support(a).total_cmp(&support(c)))?;
                facts.weak_place = seen.len() >= 3 && support(weak) < mean * 0.85;
                let across = (weak.pos - anchor).dot(right);
                let place = Self::inside(b, anchor + right * across - facing * 45.0, 40.0);
                let mut near = line.clone();
                near.sort_by(|a, c| a.centroid.distance(place).total_cmp(&c.centroid.distance(place)));
                let mut units = ids(&reserve);
                units.extend(near.iter().take(line.len() / 5).map(|u| u.id));
                Opportunity {
                    score: self.p.breakthrough + 0.4 * (1.0 - support(weak) / mean.max(1.0)),
                    units,
                    target: weak.id,
                    place,
                    by: None,
                    across: None,
                }
            }
        };
        (!option.units.is_empty()).then_some((facts, option))
    }

    /// Orders for the units in the current manoeuvre.
    pub(super) fn manoeuvre_layer(&mut self, b: &Battle, view: &SideView, out: &mut Vec<(UnitId, Command)>) {
        let Some(mut m) = self.manoeuvre.take() else { return };
        let had = m.units.len();
        m.units.retain(|&id| b.units[id as usize].is_active());
        if m.units.is_empty() || m.units.len() * 2 < had {
            return self.end_manoeuvre(b, m, "too few left");
        }
        if let (Some(across), Some(anchor), true) = (m.across, self.line_anchor, m.step() != Step::Strike) {
            if let Some(e) = view.nearest_active(anchor, |e| !e.class.is_cavalry()) {
                let (by, place) = self.flank_place(b, across, e.pos.distance(anchor));
                m.by = m.by.map(|_| by);
                m.place = place;
            }
        }
        match self.advance_step(b, view, &mut m, out) {
            Progress::Going => self.manoeuvre = Some(m),
            Progress::Failed(why) => self.end_manoeuvre(b, m, why),
            Progress::Done if m.at + 1 < m.steps.len() => {
                if matches!(m.step(), Step::RideRound | Step::MarchRound) {
                    m.early = ticks(m.travel_s).saturating_sub(b.tick - m.since);
                }
                m.at += 1;
                m.since = b.tick;
                self.note(format!("[{:.0}s] {}", b.time_s(), m.label()));
                self.manoeuvre = Some(m);
            }
            Progress::Done => self.end_manoeuvre(b, m, "done"),
        }
    }

    fn end_manoeuvre(&mut self, b: &Battle, m: Manoeuvre, why: &'static str) {
        self.note(format!("[{:.0}s] {} over: {why}", b.time_s(), m.goal.label()));
        self.outcomes.push((m.goal, why));
        let pause = if why == "done" { PAUSE_S * 0.5 } else { PAUSE_S };
        self.next_manoeuvre = b.tick + ticks(pause);
        for id in m.units {
            // Horsemen in the middle of a charge carry it through.
            let state = if m.steps[m.at] == Step::Strike { CavState::Charge { target: m.target, since: b.tick } } else { CavState::Wait };
            if self.roles.get(&id) == Some(&Role::Cavalry) {
                self.cav.insert(id, state);
            }
        }
    }

    fn advance_step(&self, b: &Battle, view: &SideView, m: &mut Manoeuvre, out: &mut Vec<(UnitId, Command)>) -> Progress {
        let units: Vec<&Unit> = m.units.iter().map(|&id| &b.units[id as usize]).collect();
        let waited = b.tick - m.since;
        let line_fights = self.own(b, Role::Line).iter().any(|u| u.in_melee);
        let step = m.step();
        let go = |out: &mut Vec<(UnitId, Command)>, u: &Unit, dest: Vec2, run: bool| {
            out.push((u.id, Command::Move { unit: u.id, dest, facing: None, files: None, run }));
        };
        // Units side by side, so that they don't crowd one place.
        let spot = |i: usize| {
            let x = (i as f32 - (units.len() - 1) as f32 * 0.5) * 40.0;
            Self::inside(b, m.place + right_of(self.line_facing) * x, 40.0)
        };
        match step {
            Step::RideRound | Step::MarchRound | Step::Mass | Step::GuardWing => {
                if units.iter().any(|u| u.in_melee) {
                    return Progress::Failed("caught on the way");
                }
                if m.by.is_some_and(|by| units.iter().all(|u| u.centroid.distance(by) < 90.0)) {
                    m.by = None;
                }
                let there = units.iter().enumerate().filter(|(i, u)| u.centroid.distance(spot(*i)) < THERE).count();
                if there == units.len() || there > 0 && line_fights {
                    return Progress::Done;
                }
                if waited > ticks(self.p.place_s + m.travel_s * 1.2) {
                    return Progress::Failed("took too long");
                }
                for (i, u) in units.iter().enumerate() {
                    let offset = spot(i) - m.place;
                    let dest = m.by.map_or(spot(i), |by| Self::inside(b, by + offset, 40.0));
                    go(out, u, dest, false);
                }
                Progress::Going
            }
            Step::AwaitPin | Step::AwaitHorse => {
                if units.iter().any(|u| u.in_melee) {
                    return Progress::Done; // the fight has come to us
                }
                let come = step == Step::AwaitHorse
                    && view.active().any(|e| e.visible && e.class.is_cavalry() && e.pos.distance(m.place) < self.p.counter_at);
                if line_fights && step == Step::AwaitPin || come {
                    return Progress::Done;
                }
                if waited > ticks(self.p.await_s) + m.early {
                    return Progress::Failed("waited in vain");
                }
                for (i, u) in units.iter().enumerate() {
                    if u.centroid.distance(spot(i)) > THERE {
                        go(out, u, spot(i), false);
                    }
                }
                Progress::Going
            }
            Step::Bait => {
                let Some(t) = view.enemies.iter().find(|e| e.id == m.target && !e.routing) else {
                    return Progress::Failed("they are gone");
                };
                if units[0].centroid.distance(t.pos) - t.radius < self.p.bait_at || units[0].under_fire > 4.0 {
                    return Progress::Done;
                }
                if waited > ticks(60.0) || units[0].in_melee {
                    return Progress::Failed("could not provoke them");
                }
                go(out, units[0], b.terrain.nearest_passable(t.pos), true);
                Progress::Going
            }
            Step::Withdraw => {
                let followed = view.active().any(|e| e.visible && e.pos.distance(m.place) < self.p.defended * 0.8);
                if followed && units[0].centroid.distance(m.place) < 60.0 {
                    return Progress::Done;
                }
                if waited > ticks(75.0) {
                    return Progress::Failed("they did not follow");
                }
                go(out, units[0], m.place, true);
                Progress::Going
            }
            Step::Strike => {
                let fighting = units.iter().filter(|u| u.in_melee).count();
                if fighting == units.len() && waited > ticks(self.p.cav_fight_s) {
                    return Progress::Done;
                }
                if waited > ticks(90.0) {
                    return Progress::Done;
                }
                let Some(target) = self.strike_target(view, m, &units) else {
                    return if waited > ticks(10.0) { Progress::Done } else { Progress::Failed("nobody to strike") };
                };
                m.target = target;
                for u in units.iter().filter(|u| !u.in_melee) {
                    let e = view.enemies.iter().find(|e| e.id == target).map_or(u.centroid, |e| e.pos);
                    let run = b.defs.defs[u.def].class.is_cavalry() || e.distance(u.centroid) < 90.0;
                    out.push((u.id, Command::Attack { unit: u.id, target, run }));
                }
                Progress::Going
            }
        }
    }

    /// Whom to strike: enemies locked with our line and seen from behind,
    /// never spears who are ready for us.
    fn strike_target(&self, view: &SideView, m: &Manoeuvre, units: &[&Unit]) -> Option<UnitId> {
        let centre = units.iter().map(|u| u.centroid).sum::<Vec2>() / units.len().max(1) as f32;
        let horse = units.iter().any(|u| self.roles.get(&u.id) == Some(&Role::Cavalry));
        let after_horse = m.goal == Goal::RefuseAndCounter;
        view.active()
            .filter(|e| e.visible && e.pos.distance(centre) < 320.0)
            // Not head-on into spears who are ready for it.
            .filter(|e| !(horse && e.can_brace && !e.in_melee && safe_norm(centre - e.pos, e.facing).dot(e.facing) > 0.4))
            .filter(|e| after_horse || !e.class.is_cavalry() || e.in_melee)
            .map(|e| {
                let behind = safe_norm(e.pos - centre, e.facing).dot(e.facing);
                let mut score = e.pos.distance(centre) - behind * 40.0;
                if e.in_melee {
                    score -= self.p.cav_locked;
                }
                if e.class.is_missile() {
                    score -= 60.0;
                }
                if e.id == m.target {
                    score -= 50.0; // don't change horses in midstream
                }
                if after_horse && !e.class.is_cavalry() {
                    score += 200.0;
                }
                (score, e.id)
            })
            .min_by(|a, c| a.0.total_cmp(&c.0))
            .map(|t| t.1)
    }
}
