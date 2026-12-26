//! Choosing the battle plan. Every plan that is possible at the moment gets a
//! score from the same few factors, and the best one wins. What a side may do
//! at all is not a matter of scores: an attacker never waits for the enemy, and
//! nobody goes back to waiting once the lines have met.
use super::AiCommander;
use crate::config::{ablated, Difficulty};
use crate::params::ticks;
use crate::plan::Plan;
use crate::view::SideView;
use sim_core::*;

/// How much a defender who can't sit still wants to go, once its patience is gone.
const RESTLESS: f32 = 2.0;

/// What the general weighs, mostly from 0 to 1.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Situation {
    /// ln(our power / the enemy's that we have seen): 0 when even or unknown.
    pub power: f32,
    /// Share of our power that shoots.
    pub shoots: f32,
    /// How much larger that share is than theirs; 0 until we have seen them.
    pub edge: f32,
    pub ammo: f32,
    /// How tired the line is.
    pub fatigue: f32,
    /// How long we have waited for an enemy who doesn't come.
    pub waited: f32,
    /// Share of the battle's time that has passed.
    pub clock: f32,
    /// Shot at for a while without an answer.
    pub suffering: bool,
    /// The lines have met, so we know how strong they are.
    pub fought: bool,
}

impl AiCommander {
    pub(super) fn situation(&mut self, b: &Battle, view: Option<&SideView>) -> Situation {
        let us: f32 = b.units.iter().filter(|u| u.side == self.side && u.is_active()).map(|u| Self::power(b, u)).sum();
        let them: f32 = view.map_or(0.0, |v| v.active().map(|e| e.power).sum());
        let power = if them > 0.0 && us > 0.0 { (us / them).ln().clamp(-1.5, 1.5) } else { 0.0 };
        let shoots = self.missile_share(b);
        let mut s = Situation { power, shoots, ammo: 1.0, fought: self.fought, ..Default::default() };
        let near =
            self.line_anchor.and_then(|a| view.and_then(|v| v.nearest_active(a, |_| true)).map(|e| e.pos.distance(a))).unwrap_or(f32::MAX);
        let easy = self.cfg.difficulty == Difficulty::Easy;
        if view.is_some() && (!easy || self.defends(b)) {
            if self.plan.holds().is_some() && near > 180.0 {
                s.waited = (b.tick.saturating_sub(self.plan_since) as f32 / ticks(self.p.patience_s).max(1) as f32).min(1.0);
            }
            // Whoever has waited in vain goes and looks for them, and doesn't
            // start waiting again half-way there.
            self.lost_patience &= near > 180.0;
        }
        if easy {
            return s; // counts heads and bows, and looks no further
        }
        s.ammo = self.missile_ammo_share(b);
        let line = self.own(b, crate::plan::Role::Line);
        s.fatigue = line.iter().map(|u| u.fatigue).sum::<f32>() / line.len().max(1) as f32;
        if let Some(left) = b.ticks_left() {
            s.clock = b.tick as f32 / (b.tick + left).max(1) as f32;
        }
        let Some(view) = view else { return s };
        if them > 0.0 {
            s.edge = shoots - Self::missile_share_seen(view);
        }
        let shot_at = line.iter().any(|u| u.under_fire > 2.0) && !line.iter().any(|u| u.in_melee);
        // Shooting back is as good an answer as going out there.
        if !shot_at || s.ammo > 0.3 && s.edge >= 0.0 {
            self.shot_at_since = None;
        } else if self.shot_at_since.is_none() {
            self.shot_at_since = Some(b.tick);
        }
        s.suffering = self.shot_at_since.is_some_and(|t| b.tick > t + ticks(self.p.shot_at_s));
        s
    }

    /// Every possible plan with its score.
    pub(super) fn score_plans(&mut self, b: &Battle, view: Option<&SideView>, s: &Situation, hill: Option<Vec2>) -> Vec<(Plan, f32)> {
        let w = self.p.clone();
        let easy = self.cfg.difficulty == Difficulty::Easy;
        let hard = self.cfg.difficulty == Difficulty::Hard;
        let (attacks, defends) = (self.attacks(b), self.defends(b));
        let advance = w.advance + w.advance_power * s.power + w.advance_waited * s.waited - w.advance_tired * s.fatigue;
        let mut plans = Vec::new();

        if defends {
            // Only a fight shows how strong they really are; before that we
            // may have seen just their first few units.
            let leave = if s.fought { w.leave_power * s.power.max(0.0) * (1.0 - w.leave_clock * s.clock) } else { 0.0 };
            // It takes a good general to sit still until they come. The others
            // go out in the end, and have to make their stand in the open.
            let restless = if !self.restless || ablated("restless") {
                0.0
            } else if self.lost_patience {
                RESTLESS
            } else {
                RESTLESS * s.waited
            };
            plans.push((Plan::AdvanceInLine, leave + restless + if s.suffering { w.leave_suffering } else { 0.0 }));
            let pos = match self.plan {
                Plan::HoldPosition { pos } => Some(pos),
                _ if !self.engaged || self.plan_since == 0 => Some(self.defensive_position(b)),
                _ => None,
            };
            if let Some(pos) = pos {
                plans.push((Plan::HoldPosition { pos }, w.defend));
            }
            return self.with_bias(plans, b);
        }

        plans.push((Plan::AdvanceInLine, advance));
        if hard && !self.engaged && !ablated("refuse_flank") {
            if let Some((side, lean)) = view.and_then(|v| self.enemy_cavalry_wing(b, v)) {
                plans.push((Plan::RefuseFlank { side }, advance + w.refuse * lean));
            }
        }
        if attacks {
            return self.with_bias(plans, b);
        }
        // Waiting for them. Once the lines have met it is too late to start, and
        // pointless if they aren't coming.
        let holding = self.plan.holds().is_some();
        if self.engaged && !holding || self.lost_patience {
            return self.with_bias(plans, b);
        }
        let wait = -w.wait_power * s.power - w.wait_waited * s.waited + w.wait_tired * s.fatigue;
        if let Some(pos) = hill {
            let gain = b.terrain.height_at(pos) - b.terrain.height_at(self.line_anchor.unwrap_or_else(|| self.own_centre(b)));
            let height = if easy { 0.5 } else { (gain / 25.0).clamp(0.0, 1.0) };
            plans.push((Plan::HoldHighGround { pos }, w.high_ground * height + w.high_shoots * s.shoots + wait));
        }
        let seen = view.is_some_and(|v| v.active().next().is_some());
        if !easy && seen && !ablated("missile_defence") && s.shoots > 0.2 {
            let pos = match self.plan {
                Plan::MissileDefence { pos } => pos,
                _ => self.line_anchor.unwrap_or_else(|| self.own_centre(b)),
            };
            let score = w.shoot + w.shoot_shoots * s.shoots + w.shoot_edge * s.edge - w.shoot_spent * (1.0 - s.ammo) + wait;
            plans.push((Plan::MissileDefence { pos }, score));
        }
        self.with_bias(plans, b)
    }

    /// The current plan gets a bonus, so that a close call doesn't have the
    /// army marching to and fro. Easy also misjudges every plan a little.
    fn with_bias(&self, mut plans: Vec<(Plan, f32)>, b: &Battle) -> Vec<(Plan, f32)> {
        for (plan, score) in &mut plans {
            if self.plan_since > 0 && plan.same_kind(&self.plan) {
                *score += self.p.commitment;
                if b.tick < self.plan_since + ticks(self.p.commit_s) {
                    *score += self.p.commitment;
                }
            }
            *score += self.misjudges[plan.index()];
        }
        plans
    }
}

/// The best plan; the first one if several are equally good.
pub(super) fn best(plans: &[(Plan, f32)]) -> Option<Plan> {
    let mut best: Option<(Plan, f32)> = None;
    for &(plan, score) in plans {
        if best.is_none_or(|(_, s)| score > s) {
            best = Some((plan, score));
        }
    }
    best.map(|(plan, _)| plan)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::AiConfig;
    use crate::test_util::*;

    const ARCHERS: &[&str] = &["yumi_ashigaru", "yumi_ashigaru", "yumi_samurai", "yari_ashigaru", "yari_ashigaru"];

    fn choose(attacker: Option<u8>, difficulty: Difficulty, plan: Plan, s: Situation) -> Plan {
        let mut b = battle(hill_map(), ARCHERS, &["katana_samurai"; 4], 1);
        b.setup.attacker = attacker;
        let b = started(b);
        let mut a = AiCommander::new(0, AiConfig { cheat_vision: true, ..AiConfig::new(difficulty) }, 7);
        a.assign_roles(&b);
        a.plan = plan;
        a.plan_since = 1;
        let view = SideView::new(&b, 0, true);
        let scores = a.score_plans(&b, Some(&view), &s, None);
        best(&scores).unwrap()
    }

    const HOLD: Plan = Plan::HoldPosition { pos: Vec2::new(600.0, 100.0) };
    const EVEN: Situation =
        Situation { power: 0.0, shoots: 0.5, edge: 0.5, ammo: 1.0, fatigue: 0.0, waited: 0.0, clock: 0.0, suffering: false, fought: false };

    #[test]
    fn an_attacker_never_waits() {
        for power in [-1.5, 0.0, 1.5] {
            let plan = choose(Some(0), Difficulty::Hard, Plan::AdvanceInLine, Situation { power, ..EVEN });
            assert!(plan.holds().is_none(), "{plan:?} at {power}");
        }
    }

    #[test]
    fn a_defender_leaves_only_a_won_fight_or_a_hopeless_one() {
        let plan = |s| choose(Some(1), Difficulty::Hard, HOLD, s);
        assert_eq!(plan(EVEN), HOLD);
        // Strong on paper, but that may be all we have seen of them.
        assert_eq!(plan(Situation { power: 1.2, ..EVEN }), HOLD);
        assert_eq!(plan(Situation { power: 1.2, fought: true, ..EVEN }), Plan::AdvanceInLine);
        assert_eq!(plan(Situation { suffering: true, ..EVEN }), Plan::AdvanceInLine);
    }

    #[test]
    fn weaker_defenders_go_out_in_the_end() {
        let mut b = battle(flat_map(), ARCHERS, &["katana_samurai"; 4], 1);
        b.setup.attacker = Some(1);
        let b = started(b);
        let goes = |difficulty, seed| {
            let mut a = AiCommander::new(0, AiConfig::new(difficulty), seed);
            a.assign_roles(&b);
            a.plan = HOLD;
            a.plan_since = 1;
            let scores = a.score_plans(&b, None, &Situation { waited: 1.0, ..EVEN }, None);
            best(&scores) == Some(Plan::AdvanceInLine)
        };
        let count = |d| (0..40).filter(|&seed| goes(d, seed)).count();
        assert_eq!((count(Difficulty::Easy), count(Difficulty::Hard)), (40, 0));
        assert!((8..=32).contains(&count(Difficulty::Normal)), "{}", count(Difficulty::Normal));
    }

    #[test]
    fn archers_stop_waiting_when_the_arrows_are_spent() {
        let stand = Plan::MissileDefence { pos: Vec2::new(600.0, 100.0) };
        let plan = |s| choose(None, Difficulty::Normal, stand, s);
        assert_eq!(plan(EVEN), stand);
        assert_eq!(plan(Situation { ammo: 0.0, edge: 0.2, ..EVEN }), Plan::AdvanceInLine);
        assert_eq!(plan(Situation { waited: 1.0, edge: 0.2, ..EVEN }), Plan::AdvanceInLine);
    }

    #[test]
    fn whoever_waited_in_vain_goes_and_stays_gone() {
        // An archer army on a hill, and an enemy who never comes.
        let mut b = battle(hill_map(), ARCHERS, &["yari_ashigaru"; 4], 1);
        let mut a = AiCommander::new(0, AiConfig::new(Difficulty::Normal), 7);
        a.deploy(&mut b);
        assert!(a.plan.holds().is_some(), "{:?}", a.plan);
        let mut b = started(b);
        let mut left = false;
        for _ in 0..20 * 420 {
            for c in a.think(&b) {
                let _ = b.issue(0, c);
            }
            b.step();
            let seen = b.visible[0].iter().zip(&b.units).any(|(v, u)| *v && u.side == 1);
            if seen {
                return; // found them
            }
            left |= a.plan.holds().is_none();
            assert!(!left || a.plan.holds().is_none(), "went back to waiting after {} s", b.time_s());
        }
        assert!(left, "still waiting");
    }

    #[test]
    fn a_close_call_keeps_the_current_plan() {
        // Just about even between the two, whichever is in progress.
        let s = Situation { shoots: 0.35, edge: 0.1, ..EVEN };
        assert_eq!(choose(None, Difficulty::Normal, Plan::AdvanceInLine, s), Plan::AdvanceInLine);
        let stand = Plan::MissileDefence { pos: Vec2::ZERO };
        assert_eq!(choose(None, Difficulty::Normal, stand, s), stand);
    }
}
