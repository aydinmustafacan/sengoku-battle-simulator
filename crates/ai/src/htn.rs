//! A small hierarchical task network planner. A goal is broken down by methods
//! into smaller tasks until only steps are left that units can carry out. The
//! planner works on a few facts about the battle and on what each step changes
//! about them; it goes back and tries the next method if one leads nowhere.
//! `commander/manoeuvre.rs` gathers the facts and carries out the steps.

/// A manoeuvre that takes several units and several stages.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Goal {
    /// The line pins them, and a strong force hits them from the side.
    HammerAndAnvil,
    /// A few horsemen provoke them and run, and lead them to our line.
    FeignedRetreat,
    /// Let their horse come at a wing held back, and strike it from behind that.
    RefuseAndCounter,
    /// Mass the best troops against their weakest place.
    Breakthrough,
}

impl Goal {
    pub const ALL: [Goal; 4] = [Goal::HammerAndAnvil, Goal::FeignedRetreat, Goal::RefuseAndCounter, Goal::Breakthrough];

    pub fn label(self) -> &'static str {
        match self {
            Goal::HammerAndAnvil => "Hammer and anvil",
            Goal::FeignedRetreat => "Feigned retreat",
            Goal::RefuseAndCounter => "Refuse and counterattack",
            Goal::Breakthrough => "Breakthrough",
        }
    }
}

/// What units can carry out directly.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// The horse rides round to the enemy's flank.
    RideRound,
    /// The reserve marches there.
    MarchRound,
    /// Wait in place until the line has the enemy locked in melee.
    AwaitPin,
    /// Everyone in the manoeuvre attacks at once.
    Strike,
    /// Ride up close to provoke them.
    Bait,
    /// Run back behind the line.
    Withdraw,
    /// The best troops gather behind the line, opposite the weak place.
    Mass,
    /// The reserve stands behind the wing that is held back.
    GuardWing,
    /// Wait there for their horse.
    AwaitHorse,
}

impl Step {
    pub fn label(self) -> &'static str {
        match self {
            Step::RideRound => "ride round their flank",
            Step::MarchRound => "march round their flank",
            Step::AwaitPin => "wait for the line to pin them",
            Step::Strike => "strike",
            Step::Bait => "provoke them",
            Step::Withdraw => "run, and let them follow",
            Step::Mass => "gather opposite the weak place",
            Step::GuardWing => "guard the wing",
            Step::AwaitHorse => "wait for their horse",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Task {
    Achieve(Goal),
    /// Get a striking force to where it can hit them from the side.
    PlaceHammer,
    /// Have them locked in melee with our line.
    Pin,
    Do(Step),
}

/// The facts that planning depends on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Facts {
    /// Fresh cavalry units, and units in reserve.
    pub horse: usize,
    pub reserve: usize,
    /// Units in the line.
    pub line: usize,
    /// A flank of theirs can be reached without a fight.
    pub flank_open: bool,
    /// Our line is in melee with them.
    pub pinned: bool,
    /// Our army waits for theirs, and they are close but not coming.
    pub can_lure: bool,
    /// Much horse on one wing.
    pub horse_wing: bool,
    /// One of their units is badly supported.
    pub weak_place: bool,
    /// Our striking force is in place; they are after our bait. Only true in
    /// the planner's imagination.
    pub(crate) placed: bool,
    pub(crate) provoked: bool,
}

/// The ways to do a task, the preferred one first.
fn methods(task: Task, f: &Facts) -> Vec<Vec<Task>> {
    use Task::*;
    let ways: Vec<(bool, Vec<Task>)> = match task {
        Achieve(Goal::HammerAndAnvil) => vec![(true, vec![PlaceHammer, Pin, Do(Step::Strike)])],
        Achieve(Goal::FeignedRetreat) => vec![(true, vec![Do(Step::Bait), Do(Step::Withdraw), Do(Step::Strike)])],
        Achieve(Goal::RefuseAndCounter) => vec![(true, vec![Do(Step::GuardWing), Do(Step::AwaitHorse), Do(Step::Strike)])],
        Achieve(Goal::Breakthrough) => vec![(true, vec![Do(Step::Mass), Pin, Do(Step::Strike)])],
        PlaceHammer => vec![(f.horse >= 2, vec![Do(Step::RideRound)]), (f.reserve >= 2, vec![Do(Step::MarchRound)])],
        Pin => vec![(f.pinned, vec![]), (f.line >= 2, vec![Do(Step::AwaitPin)])],
        Do(_) => vec![],
    };
    ways.into_iter().filter(|w| w.0).map(|w| w.1).collect()
}

/// What a step changes, or `None` if it can't be done.
fn after(step: Step, mut f: Facts) -> Option<Facts> {
    let possible = match step {
        Step::RideRound | Step::MarchRound => f.flank_open && !f.pinned,
        Step::AwaitPin | Step::AwaitHorse | Step::Strike => f.placed,
        Step::Bait => f.can_lure && f.horse >= 1,
        Step::Withdraw => f.provoked,
        Step::Mass => f.weak_place && f.reserve >= 1 && f.line >= 5 && !f.pinned,
        Step::GuardWing => f.horse_wing && f.reserve >= 1 && !f.pinned,
    };
    match step {
        Step::RideRound | Step::MarchRound | Step::Mass | Step::GuardWing | Step::Withdraw => f.placed = true,
        Step::AwaitPin | Step::AwaitHorse => f.pinned = true,
        Step::Bait => f.provoked = true,
        Step::Strike => {}
    }
    possible.then_some(f)
}

/// The steps that achieve a goal, or `None` if nothing does.
pub fn plan(goal: Goal, facts: Facts) -> Option<Vec<Step>> {
    let mut steps = Vec::new();
    solve(&[Task::Achieve(goal)], facts, &mut steps).then_some(steps)
}

fn solve(tasks: &[Task], facts: Facts, steps: &mut Vec<Step>) -> bool {
    let Some((&first, rest)) = tasks.split_first() else { return true };
    if let Task::Do(step) = first {
        let Some(next) = after(step, facts) else { return false };
        steps.push(step);
        if solve(rest, next, steps) {
            return true;
        }
        steps.pop();
        return false;
    }
    methods(first, &facts).into_iter().any(|mut way| {
        way.extend_from_slice(rest);
        solve(&way, facts, steps)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const ARMY: Facts = Facts {
        horse: 3,
        reserve: 2,
        line: 6,
        flank_open: true,
        pinned: false,
        can_lure: true,
        horse_wing: true,
        weak_place: true,
        placed: false,
        provoked: false,
    };

    #[test]
    fn a_hammer_is_in_place_before_the_anvil_and_strikes_last() {
        assert_eq!(plan(Goal::HammerAndAnvil, ARMY), Some(vec![Step::RideRound, Step::AwaitPin, Step::Strike]));
    }

    #[test]
    fn without_horse_the_reserve_is_the_hammer() {
        let foot = Facts { horse: 0, ..ARMY };
        assert_eq!(plan(Goal::HammerAndAnvil, foot), Some(vec![Step::MarchRound, Step::AwaitPin, Step::Strike]));
        assert_eq!(plan(Goal::HammerAndAnvil, Facts { reserve: 1, ..foot }), None);
    }

    #[test]
    fn what_cannot_work_is_not_tried() {
        assert_eq!(plan(Goal::HammerAndAnvil, Facts { flank_open: false, ..ARMY }), None);
        assert_eq!(plan(Goal::HammerAndAnvil, Facts { line: 1, ..ARMY }), None, "no anvil");
        assert_eq!(plan(Goal::FeignedRetreat, Facts { can_lure: false, ..ARMY }), None);
        assert_eq!(plan(Goal::RefuseAndCounter, Facts { horse_wing: false, ..ARMY }), None);
        assert_eq!(plan(Goal::Breakthrough, Facts { weak_place: false, ..ARMY }), None);
        assert!(Goal::ALL.iter().all(|&g| plan(g, Facts::default()).is_none()));
    }

    #[test]
    fn every_goal_can_be_reached_and_ends_with_a_blow() {
        for goal in Goal::ALL {
            let steps = plan(goal, ARMY).unwrap_or_else(|| panic!("{goal:?}"));
            assert_eq!(steps.last(), Some(&Step::Strike), "{goal:?}");
        }
    }
}
