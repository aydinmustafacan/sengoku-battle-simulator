//! The commander's numbers in one place, each with the range that
//! `headless tune` may search. Distances are metres, times seconds.
//!
//! A parameter file has one `name value` pair per line; `#` starts a comment.

/// One tunable number.
#[derive(Clone, Copy, Debug)]
pub struct ParamSpec {
    pub name: &'static str,
    pub default: f32,
    pub min: f32,
    pub max: f32,
}

macro_rules! params {
    ($($(#[$doc:meta])* $name:ident = $default:expr, $min:expr, $max:expr;)*) => {
        #[derive(Clone, Debug, PartialEq)]
        pub struct AiParams {
            $($(#[$doc])* pub $name: f32,)*
        }

        impl AiParams {
            pub const SPECS: &'static [ParamSpec] =
                &[$(ParamSpec { name: stringify!($name), default: $default, min: $min, max: $max },)*];

            fn slot(&mut self, name: &str) -> Option<&mut f32> {
                match name {
                    $(stringify!($name) => Some(&mut self.$name),)*
                    _ => None,
                }
            }

            pub fn get(&self, name: &str) -> Option<f32> {
                match name {
                    $(stringify!($name) => Some(self.$name),)*
                    _ => None,
                }
            }
        }

        impl Default for AiParams {
            fn default() -> Self {
                AiParams { $($name: $default,)* }
            }
        }
    };
}

params! {
    /// How much the numbers below change with the kinds of the two armies.
    adapt = 1.0, 0.0, 2.0;
    /// How far cavalry goes out of its way to avoid enemy support: metres for
    /// a target as strongly supported as we are.
    cav_wary = 80.0, 0.0, 300.0;
    /// The same for archers choosing a place in the line.
    missile_wary = 0.5, 0.0, 1.0;

    // --- manoeuvres (manoeuvre.rs): one is tried if it scores above 0.5
    hammer = 0.5, -0.5, 1.0;
    lure = 0.45, -0.5, 1.0;
    counter = 0.3, -0.5, 1.0;
    breakthrough = 0.45, -0.5, 1.0;
    /// How much longer than the walk units may take to get into place, and how
    /// long they wait there.
    place_s = 45.0, 10.0, 150.0;
    await_s = 300.0, 60.0, 500.0;
    /// How close the bait rides up to them.
    bait_at = 90.0, 40.0, 140.0;
    /// How close their horse must come before we strike it.
    counter_at = 90.0, 50.0, 160.0;

    // --- weights of the general's plans (utility.rs)
    /// Extra score of the plan in progress, doubled for the first `commit_s`.
    commitment = 0.15, 0.0, 0.5;
    commit_s = 30.0, 5.0, 90.0;
    /// Easy misjudges each plan by up to this much.
    easy_noise = 0.25, 0.0, 0.6;
    /// How long a waiting army takes to lose all patience.
    patience_s = 240.0, 60.0, 600.0;
    /// Advance: always, for each unit of ln(us / them), for having waited, and
    /// against it for being tired.
    advance = 0.7, 0.2, 1.5;
    advance_power = 0.5, 0.0, 2.0;
    advance_waited = 0.4, 0.0, 1.5;
    advance_tired = 0.0, 0.0, 1.0;
    /// Added to an advance if their horse is all on one wing.
    refuse = 0.35, -0.3, 1.0;
    /// Wait, on high ground or behind our arrows.
    wait_power = 1.0, 0.0, 2.0;
    wait_waited = 0.8, 0.0, 2.0;
    wait_tired = 0.0, 0.0, 1.0;
    high_ground = 0.3, 0.0, 1.0;
    high_shoots = 1.8, 0.0, 3.0;
    shoot = 0.2, -0.5, 1.0;
    shoot_shoots = 1.0, 0.0, 3.0;
    shoot_edge = 1.5, 0.0, 3.0;
    shoot_spent = 0.9, 0.0, 2.0;
    /// A defender stays put, unless the fight is won or the arrows are too many.
    defend = 1.0, 0.5, 1.5;
    leave_power = 2.0, 0.0, 3.0;
    leave_clock = 0.0, 0.0, 1.0;
    leave_suffering = 1.4, 0.0, 2.0;
    /// How often a defender on Normal can't sit still until they come (Easy
    /// never can, Hard always).
    restless = 0.5, 0.0, 1.0;

    // --- the time limit (objective.rs)
    /// With less time than this left, an attacker stops waiting for anything.
    hurry_s = 480.0, 240.0, 720.0;
    /// Where an attacker gathers for the assault: this far from the nearest
    /// enemy, out of reach of their arrows.
    assemble = 220.0, 170.0, 300.0;
    /// How close the line walks up together before it charges.
    charge = 80.0, 40.0, 140.0;
    /// How rested the line should be for the assault.
    rested = 0.25, 0.05, 0.6;
    /// How long to wait for that.
    rest_at_most_s = 90.0, 20.0, 240.0;
    /// An attacker doesn't wait longer than this for stragglers to fall in,
    /// after the time it takes to walk there.
    dress_at_most_s = 45.0, 10.0, 120.0;
    /// How long a defender lets itself be shot at before it goes for the shooters.
    shot_at_s = 100.0, 20.0, 300.0;
    /// A defender fights enemies who come this close to its position, and lets
    /// others go: whoever is lured away from good ground loses it.
    defended = 170.0, 90.0, 260.0;

    // --- the line (line.rs)
    /// How far the line advances before it dresses its ranks again.
    step = 35.0, 15.0, 70.0;
    /// The same for an attacker who sees no enemy to be ready for.
    march = 70.0, 40.0, 120.0;
    /// How far from the enemy the advancing line stops, for the missiles to work.
    stand_off = 140.0, 100.0, 200.0;
    /// An enemy this close is engaged whatever the plan.
    engage_near = 70.0, 40.0, 120.0;
    /// An advancing line without a role engages within this distance...
    engage_far = 220.0, 150.0, 300.0;
    /// ...once its missiles have had this long to work.
    contact_s = 75.0, 10.0, 180.0;
    /// Line units attack enemies within this distance.
    reach = 260.0, 140.0, 400.0;
    /// Line units run for the last stretch of a charge...
    run_from = 45.0, 20.0, 90.0;
    /// ...unless they are more tired than this.
    run_fatigue = 0.5, 0.2, 0.9;
    /// Fatigue at which line units rest: Normal and Hard.
    rest_normal = 0.75, 0.4, 0.95;
    rest_hard = 0.6, 0.3, 0.95;
    /// Metres of detour a good match-up is worth to Hard.
    matchup = 40.0, 0.0, 120.0;
    /// The same per friend already going for that enemy (attackers).
    crowding = 40.0, 0.0, 100.0;
    /// Hard lets an approaching enemy come from this distance on.
    receive = 450.0, 200.0, 600.0;
    /// How far back the refused wing stands.
    echelon = 45.0, 20.0, 100.0;

    // --- cavalry (cavalry.rs)
    /// Too tired to start another charge.
    cav_fatigue = 0.6, 0.3, 0.9;
    /// How long a charge fights on before it withdraws to charge again...
    cav_fight_s = 14.0, 6.0, 40.0;
    /// ...and for how long it does.
    cav_withdraw_s = 6.0, 3.0, 25.0;
    /// How far behind its target cavalry gathers for the charge.
    cav_rear = 45.0, 20.0, 90.0;
    /// Metres of detour that foot archers and gunners are worth as a target.
    cav_missile = 120.0, 0.0, 250.0;
    /// The same for enemies locked in melee.
    cav_locked = 80.0, 0.0, 250.0;

    // --- the horses' gaits (gait.rs)
    /// How many seconds all the strength of a horse is worth.
    horse_strength = 200.0, 0.0, 600.0;
    /// Another gait must be worth this many seconds; at 1000 there is only the
    /// walk and the gallop.
    gait_gain = 2.0, 0.0, 1000.0;

    // --- Hard's charges (assault.rs)
    /// How good the forecast must be for an attacker who is still shooting it
    /// out: ln of our strength on arrival against theirs.
    charge_odds = 0.8, -1.0, 3.0;
    /// How much more an enemy is worth for each other one that its rout would shake.
    spread = 0.15, 0.0, 1.0;
    /// What a metre of the way costs, in armies' worth of a thousand.
    far = 0.05, 0.0, 0.5;
    /// Under their arrows the line runs from this distance on.
    dash = 120.0, 45.0, 200.0;

    // --- Hard keeps its army together (regroup.rs)
    /// Units that have rallied go back in once they are this share of the army...
    regroup_share = 0.15, 0.0, 0.6;
    /// ...or, for an attacker, when only this much time is left.
    regroup_last_s = 200.0, 0.0, 480.0;
    /// How far out of their range the line waits.
    dodge = 10.0, 0.0, 60.0;

    // --- Hard's horsemen after the fleeing (pursuit.rs)
    /// How far they go for it, in metres, detours for danger included...
    hunt_reach = 350.0, 0.0, 800.0;
    /// ...metres that it counts when the enemy on the way is as strong as they are...
    hunt_wary = 100.0, 0.0, 400.0;
    /// ...and how tired they may be.
    hunt_fatigue = 0.75, 0.3, 1.0;

    // --- the learned judge (stance.rs)
    /// How much of an army a stance must promise to gain before it is taken.
    judge_sure = 0.06, 0.0, 0.5;

    // --- Hard's archers (firepower.rs)
    /// They stop shooting it out with this share of their arrows left...
    fire_until = 0.1, 0.0, 0.6;
    /// ...or once what we see of the enemy is this much weaker than all of us.
    fire_beaten = 0.2, 0.0, 1.0;
    /// How much more an archer is worth as a target than others of its power...
    fire_at_archers = 2.0, 0.5, 6.0;
    /// ...and somebody who is about to charge.
    fire_at_charge = 2.0, 0.5, 6.0;
    /// They give way to foot soldiers this close whom they can't stop in time.
    fire_give_way = 40.0, 0.0, 80.0;
    /// How far before the line they wait.
    fire_front = 30.0, -30.0, 60.0;
    /// A defender's archers go out to enemies this close...
    sally = 200.0, 0.0, 400.0;
    /// ...once they have come no closer for so many seconds.
    sally_after_s = 15.0, 0.0, 120.0;

    // --- missiles and reserve (missile.rs, reserve.rs)
    /// Archers fall back from an enemy this close.
    missile_fall_back = 55.0, 30.0, 100.0;
    /// The reserve counterattacks unless more tired than this...
    reserve_fatigue = 0.5, 0.2, 0.9;
    /// ...against locked enemies within this distance.
    reserve_reach = 250.0, 100.0, 400.0;
}

impl AiParams {
    /// Sets a number, kept within its range. False if there is no such one.
    pub fn set(&mut self, name: &str, value: f32) -> bool {
        let Some(spec) = Self::SPECS.iter().find(|s| s.name == name) else { return false };
        let Some(slot) = self.slot(name) else { return false };
        *slot = if value.is_finite() { value.clamp(spec.min, spec.max) } else { spec.default };
        true
    }

    pub fn from_text(text: &str) -> Result<Self, String> {
        let mut p = AiParams::default();
        for (i, line) in text.lines().enumerate() {
            let line = line.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            let bad = |what: &str| format!("line {}: {what}: {line}", i + 1);
            let (name, value) = line.split_once(char::is_whitespace).ok_or_else(|| bad("expected `name value`"))?;
            let value: f32 = value.trim().parse().map_err(|_| bad("not a number"))?;
            if !p.set(name, value) {
                return Err(bad("unknown parameter"));
            }
        }
        Ok(p)
    }

    pub fn to_text(&self) -> String {
        Self::SPECS.iter().map(|s| format!("{} {}\n", s.name, self.get(s.name).unwrap_or(s.default))).collect()
    }
}

/// Seconds as simulation ticks.
pub(crate) fn ticks(seconds: f32) -> u64 {
    (seconds * sim_core::TICK_HZ as f32) as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_within_their_ranges() {
        for s in AiParams::SPECS {
            assert!(s.min < s.max && (s.min..=s.max).contains(&s.default), "{s:?}");
        }
    }

    #[test]
    fn text_round_trip_keeps_every_number() {
        let mut p = AiParams::default();
        for s in AiParams::SPECS {
            assert!(p.set(s.name, s.min + (s.max - s.min) * 0.3));
        }
        assert_eq!(AiParams::from_text(&p.to_text()), Ok(p));
    }

    #[test]
    fn values_are_kept_in_range_and_mistakes_reported() {
        let mut p = AiParams::default();
        p.set("rested", 7.0);
        assert_eq!(p.rested, 0.6);
        assert!(AiParams::from_text("restd 0.3").unwrap_err().contains("line 1"));
        assert!(AiParams::from_text("# all defaults\n\nrested x").unwrap_err().contains("line 3"));
    }
}
