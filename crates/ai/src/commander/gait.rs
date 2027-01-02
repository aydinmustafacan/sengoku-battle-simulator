//! At which gait the horses carry out their orders. Each gait costs the time it
//! takes, which counts for more the more urgent the order is, and the strength
//! it leaves the horses without on arrival. Only enemies we know of count.
use super::AiCommander;
use crate::config::{ablated, Difficulty};
use crate::view::{Known, SideView};
use sim_core::*;

const ALL: [Gait; 4] = [Gait::Walk, Gait::Trot, Gait::Canter, Gait::Gallop];
/// From here on a charge is at the gallop (the battle sees to it as well).
const LAST_STRETCH: f32 = 60.0;
/// An enemy this close is one to get away from.
const TOO_CLOSE: f32 = 80.0;
/// A `gait_gain` that no gait is worth.
const NEVER: f32 = 1000.0;
/// A formation is about this much slower than a horse alone.
const IN_RANKS: f32 = 0.8;

/// What a second is worth. 1 is that of horsemen on their way round a flank.
mod haste {
    /// Going to wait somewhere, or along with the line.
    pub const RIDE: f32 = 0.3;
    pub const STRIKE: f32 = 1.0;
    /// Added while arrows fall on them.
    pub const UNDER_FIRE: f32 = 1.0;
    pub const PURSUE: f32 = 2.0;
    pub const ESCAPE: f32 = 8.0;
}

/// A way to ride and how much it matters.
struct Ride {
    metres: f32,
    haste: f32,
    /// How fast what we are after gets away from us.
    flees_at: f32,
    fatigue: f32,
}

impl Ride {
    /// What it costs at a gait, in seconds. Strength is worth more to tired horses.
    fn cost(&self, def: &UnitDef, rules: &CombatRules, spent: f32, gait: Gait) -> f32 {
        let gains = (def.speed_at(gait) * IN_RANKS - self.flees_at).max(0.3);
        let time = (self.metres / gains).min(300.0);
        let tired = (self.fatigue + rules.horse_tires(gait) / def.stamina * time).clamp(0.0, 1.0);
        self.haste * time + spent * (tired * tired - self.fatigue * self.fatigue)
    }
}

impl AiCommander {
    /// The gait for an order to horsemen, `None` for as it says.
    pub(super) fn gait_for(&self, b: &Battle, view: &SideView, id: UnitId, cmd: &Command, goes_on: bool) -> Option<Gait> {
        let u = &b.units[id as usize];
        let def = b.def_of(id);
        let rules = &b.defs.rules;
        let knows_how = self.cfg.difficulty != Difficulty::Easy && self.p.gait_gain < NEVER && !ablated("gaits");
        if !knows_how || !def.class.is_cavalry() || rules.horse_gathers <= 0.0 {
            return None;
        }
        let gap = |e: &Known| (e.pos.distance(u.centroid) - e.radius - u.radius).max(0.0);
        let mut ride = Ride { metres: 0.0, haste: haste::RIDE, flees_at: 0.0, fatigue: u.fatigue };
        let as_told = match *cmd {
            Command::Move { dest, run, .. } => {
                ride.metres = dest.distance(u.centroid);
                let chased = view.active().any(|e| e.visible && !e.in_melee && gap(e) < TOO_CLOSE);
                if run && chased {
                    ride.haste = haste::ESCAPE;
                } else if run || self.claimed(id) && self.hammer_on_its_way() {
                    ride.haste = haste::STRIKE;
                }
                run
            }
            Command::Attack { target, run, .. } => {
                let e = view.enemies.iter().find(|e| e.id == target)?;
                let shoots = def.missile.is_some() && b.unit_ammo(id as usize) > 0;
                if !shoots && gap(e) < LAST_STRETCH {
                    return Some(Gait::Gallop);
                }
                ride.metres = gap(e);
                ride.haste = haste::STRIKE;
                if e.routing && e.visible {
                    ride.haste = haste::PURSUE;
                    ride.flees_at = b.def_of(target).run_speed * IN_RANKS;
                }
                run
            }
            _ => return None,
        };
        if u.under_fire > 1.0 || self.influence.missiles(u.centroid) > 0.0 {
            ride.haste += haste::UNDER_FIRE;
        }
        // Whoever isn't pressed for time trots at most.
        let most = if ride.haste > haste::RIDE { Gait::Gallop } else { Gait::Trot };
        let cost = |gait| ride.cost(def, rules, self.p.horse_strength, gait);
        let keep = if goes_on { u.gait } else { Gait::running(as_told) };
        let best = ALL.into_iter().filter(|g| *g <= most).min_by(|a, c| cost(*a).total_cmp(&cost(*c)))?;
        Some(if cost(keep) - cost(best) > self.p.gait_gain { best } else { keep })
    }
}

#[cfg(test)]
mod tests {
    use super::super::*;
    use crate::test_util::*;

    /// The gait that Hard gives the horsemen of side 0 for `cmd`, with an enemy `away` metres ahead.
    fn gait(fatigue: f32, away: f32, change: impl Fn(&mut Battle), cmd: impl Fn(Vec2) -> Command) -> Gait {
        let mut b = started(battle(flat_map(), &["yari_cavalry"], &["yari_ashigaru"], 1));
        b.units[0].fatigue = fatigue;
        let enemy = b.units.iter().position(|u| u.side == 1).unwrap();
        b.units[enemy].centroid = b.units[0].centroid + Vec2::Y * (away + b.units[0].radius + b.units[enemy].radius);
        change(&mut b);
        let a = AiCommander::new(0, AiConfig { cheat_vision: true, ..AiConfig::new(Difficulty::Hard) }, 7);
        let view = SideView::new(&b, 0, true);
        a.gait_for(&b, &view, 0, &cmd(b.units[0].centroid), false).unwrap()
    }
    fn ride(metres: f32, run: bool) -> impl Fn(Vec2) -> Command {
        move |from| Command::Move { unit: 0, dest: from - Vec2::Y * metres, facing: None, files: None, run }
    }
    fn attack(_: Vec2) -> Command {
        Command::Attack { unit: 0, target: 1, run: true }
    }
    fn nothing(_: &mut Battle) {}

    #[test]
    fn the_gait_fits_the_errand() {
        assert_eq!(gait(0.1, 500.0, nothing, ride(20.0, false)), Gait::Walk, "a few steps");
        assert_eq!(gait(0.0, 500.0, nothing, ride(250.0, false)), Gait::Trot, "to a place to wait");
        assert_eq!(gait(0.3, 500.0, nothing, ride(300.0, true)), Gait::Canter, "round the flank");
        assert_eq!(gait(0.3, 40.0, nothing, attack), Gait::Gallop, "the charge itself");
        assert_eq!(gait(0.3, 300.0, nothing, attack), Gait::Canter, "up to the charge");
        assert_eq!(gait(0.3, 40.0, nothing, ride(70.0, true)), Gait::Gallop, "away from them");
    }

    #[test]
    fn tired_horses_go_slower_and_arrows_hurry_them() {
        assert_eq!(gait(0.6, 500.0, nothing, ride(250.0, false)), Gait::Walk);
        let under_fire = |b: &mut Battle| b.units[0].under_fire = 5.0;
        assert!(gait(0.6, 500.0, under_fire, ride(250.0, false)) > Gait::Walk);
    }

    #[test]
    fn the_fleeing_are_followed_at_the_gallop() {
        let flees = |b: &mut Battle| b.units[1].morale_state = MoraleState::Routing;
        assert_eq!(gait(0.3, 150.0, nothing, attack), Gait::Canter);
        assert_eq!(gait(0.3, 150.0, flees, attack), Gait::Gallop);
    }

    /// A new gait for the same order must arrive, and without a new march.
    #[test]
    fn only_the_gait_of_an_order_changes() {
        let mut b = started(battle(flat_map(), &["yari_cavalry"], &["yari_ashigaru"], 1));
        let mut a = AiCommander::new(0, AiConfig { cheat_vision: true, ..AiConfig::new(Difficulty::Hard) }, 7);
        let order = ride(250.0, false)(b.units[0].centroid + Vec2::Y * 250.0 + Vec2::X * 200.0);
        let view = SideView::new(&b, 0, true);
        let first = a.new_orders(&b, &view, vec![(0, order.clone())]);
        assert_eq!(first, [order.clone().at(Gait::Trot)]);
        for c in first {
            b.issue(0, c).unwrap();
        }
        b.step();
        let view = SideView::new(&b, 0, true);
        assert!(a.new_orders(&b, &view, vec![(0, order.clone())]).is_empty());
        b.units[0].fatigue = 0.7;
        assert_eq!(a.new_orders(&b, &view, vec![(0, order)]), [Command::SetGait { unit: 0, gait: Gait::Walk }]);
    }
}
