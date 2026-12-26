//! What a fight will come to, before it is fought. Two small models, one for
//! arrows and bullets and one for melee, of how fast a unit loses men and when
//! its morale breaks. Morale follows the rules of `sim_core::morale`; the
//! numbers marked "fitted" come from thousands of simulated fights
//! (`headless fights`, see docs/AI_RESULTS.md).
use sim_core::*;

/// Nothing is forecast further ahead than this.
pub const HORIZON_S: f32 = 90.0;

/// A unit as far as a forecast needs to know it.
#[derive(Clone, Copy, Debug)]
pub struct Troop<'a> {
    pub def: &'a UnitDef,
    pub rules: &'a CombatRules,
    pub alive: f32,
    pub fatigue: f32,
    /// Added to morale: a general nearby (+12), friends fleeing (-6 each)...
    pub spirit: f32,
}

impl<'a> Troop<'a> {
    pub fn new(def: &'a UnitDef, alive: u32, rules: &'a CombatRules) -> Self {
        Troop { def, rules, alive: alive as f32, fatigue: 0.0, spirit: 0.0 }
    }
}

/// Fitted: share of shots that hit a formation this far away, given the
/// weapon's accuracy and how wide and deep the target stands.
fn hit_share(m: &MissileDef, distance: f32, target: &Troop) -> f32 {
    let x = distance / 100.0;
    let miss = 1.0 - m.accuracy;
    let spread = match m.kind {
        MissileKind::Arrow => ARROW,
        MissileKind::Bullet => BULLET,
    };
    let dense = (target.def.radius / 0.35) * (target.alive / target.def.soldiers as f32).sqrt();
    (spread[0] - spread[1] * x * miss * 2.0 + spread[2] * (dense - 1.0)).clamp(0.05, 0.95)
}
/// Fitted: hits at no distance, lost per 100 m, gained by a dense target.
const ARROW: [f32; 3] = [0.75, 0.25, 0.1];
const BULLET: [f32; 3] = [0.9, 0.2, 0.1];

/// Hits that wound, per second, on a target from one unit that stands and shoots.
pub fn hits_per_s(shooter: &UnitDef, men: f32, distance: f32, target: &Troop) -> f32 {
    let Some(m) = &shooter.missile else { return 0.0 };
    if distance > m.range {
        return 0.0;
    }
    let deflect = (target.def.armour / 300.0).min(0.35);
    men / (m.reload * 1.05) * hit_share(m, distance, target) * (1.0 - deflect) * target.rules.wounds(m.kind)
}

/// How many hits by this shooter a man of the target survives, plus one.
pub fn hits_to_kill(shooter: &UnitDef, target: &UnitDef) -> f32 {
    let Some(m) = &shooter.missile else { return f32::MAX };
    (target.hp / (m.damage * armour_factor(target.armour) + m.ap_damage)).ceil().max(1.0)
}

/// Share of men with at least `k` hits when they have `mean` on average.
fn fallen(k: f32, mean: f32) -> f32 {
    let (mut term, mut sum) = ((-mean).exp(), 0.0);
    for i in 0..k as u32 {
        sum += term;
        term *= mean / (i + 1) as f32;
    }
    (1.0 - sum).clamp(0.0, 1.0)
}

/// Morale after losing men, some of them just now, `felt` as strongly as the
/// rules say (as in `sim_core::morale`).
fn morale(t: &Troop, alive: f32, recent: f32, felt: f32) -> f32 {
    let all = t.def.soldiers as f32;
    let tired = if t.fatigue > 0.9 {
        14.0
    } else if t.fatigue > 0.7 {
        6.0
    } else {
        0.0
    };
    t.def.morale + t.spirit - tired - (1.0 - alive / all) * 45.0 - (recent * felt / all * 180.0).min(40.0)
}

/// Fitted: share of a unit that takes most of the hits, the men in front.
const EXPOSED: f32 = 0.5;

/// Seconds until a unit breaks under so many hits per second, each man falling
/// at the `k`-th; `HORIZON_S` if it doesn't. `loaded` shooters open with a
/// full volley, worth `opening` hits at once.
pub fn breaks_after(t: &Troop, hits: f32, k: f32, opening: f32) -> f32 {
    if hits <= 0.0 {
        return HORIZON_S;
    }
    let (mut mean, mut dead, mut recent) = (opening / (t.alive * EXPOSED).max(1.0), 0.0, 0.0);
    let mut s = 0.0;
    while s < HORIZON_S {
        s += 1.0;
        let now = fallen(k, mean) * t.alive * EXPOSED + fallen(k, mean * 0.3) * t.alive * (1.0 - EXPOSED);
        recent = recent * 0.865 + (now - dead);
        dead = now;
        // Arrows frighten whether they wound or not. Hits don't say which are arrows, so
        // `arrow_lethality` is left out: their fright is guessed a little too low.
        let landing = hits / t.rules.missile_lethality.max(0.01);
        let shot_at = (landing * 40.0 / t.alive.max(1.0)).min(12.0) * t.rules.missile_morale;
        if morale(t, t.alive - dead, recent, t.rules.missile_morale) - shot_at < 0.0 {
            return s;
        }
        // Whoever has fallen doesn't stop any more arrows.
        mean += hits / ((t.alive - dead) * EXPOSED).max(1.0);
    }
    HORIZON_S
}

/// How well a unit fights hand to hand: its men's chance to hit and what a hit
/// does, against this opponent.
fn blows(a: &Troop, d: &Troop, charge: bool, side: Side) -> f32 {
    let tired = |f: f32| 1.0 - 0.3 * ((f - 0.4).max(0.0) / 0.6);
    let horse = d.def.class.is_cavalry();
    let mut attack = a.def.melee_attack * tired(a.fatigue);
    if horse {
        attack += a.def.bonus_vs_cavalry;
    }
    if charge {
        attack += a.def.charge_bonus * 0.5 * if a.def.class.is_cavalry() { a.rules.cavalry_charge } else { 1.0 };
    }
    let guard = match side {
        Side::Front => 0.9, // some of them are fighting somebody else
        Side::Flank => 0.45,
        Side::Rear => 0.15,
    };
    let hit = (0.35 + (attack - d.def.melee_defence * tired(d.fatigue) * guard) / 100.0).clamp(0.08, 0.92) * a.rules.melee_lethality;
    let mut damage = a.def.weapon_damage * armour_factor(d.def.armour) + a.def.ap_damage;
    if horse {
        damage += a.def.bonus_vs_cavalry * 0.35;
    }
    hit * damage / d.def.hp / a.def.attack_interval
}

/// From where a unit is struck.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Front,
    Flank,
    Rear,
}

/// Fitted: share of a unit's men who are fighting at once, in contact.
const IN_CONTACT: f32 = 0.55;

/// Several units against one another at close quarters. Returns how much longer
/// we last than they do, in seconds: negative if we break first.
pub fn melee(us: &[(Troop, Side)], them: &Troop, their_front: &Troop) -> f32 {
    // What they do to the one in front of them, and all of us do to them.
    let theirs = blows(them, their_front, true, Side::Front) * them.alive * IN_CONTACT;
    let ours: f32 = us.iter().map(|(t, side)| blows(t, them, true, *side) * t.alive * IN_CONTACT).sum();
    let shaken = us.iter().map(|(_, s)| [0.0, 10.0, 20.0][*s as usize]).fold(0.0, f32::max) * them.rules.flank_morale;
    let them = Troop { spirit: them.spirit - shaken, ..*them };
    lasts(their_front, theirs) - lasts(&them, ours)
}

/// Seconds a unit stands losing so many men per second at the beginning.
fn lasts(t: &Troop, dead_per_s: f32) -> f32 {
    let (mut dead, mut recent, mut s) = (0.0, 0.0, 0.0);
    while s < HORIZON_S {
        s += 0.5;
        // Wounds first, deaths later: it takes a moment to gather pace.
        let now = dead_per_s * 0.5 * (s / 3.0).min(1.0);
        dead = (dead + now).min(t.alive);
        recent = recent * 0.93 + now;
        if morale(t, t.alive - dead, recent, t.rules.melee_morale) < 0.0 || dead >= t.alive {
            return s;
        }
    }
    HORIZON_S
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit(defs: &DefLibrary, id: &str) -> UnitDef {
        defs.defs.iter().find(|d| d.id == id).unwrap_or_else(|| panic!("no {id}")).clone()
    }

    #[test]
    fn more_arrows_break_a_unit_sooner() {
        let defs = DefLibrary::builtin();
        let (bow, spear) = (unit(&defs, "yumi_ashigaru"), unit(&defs, "yari_ashigaru"));
        let them = Troop::new(&spear, spear.soldiers, &defs.rules);
        let k = hits_to_kill(&bow, &spear);
        let hits = hits_per_s(&bow, 120.0, 80.0, &them);
        // One unit alone may take longer than the forecast looks ahead.
        let (two, six) = (breaks_after(&them, 2.0 * hits, k, 0.0), breaks_after(&them, 6.0 * hits, k, 0.0));
        assert!(six < two && two < HORIZON_S, "{six} s, {two} s");
        assert_eq!(breaks_after(&them, 0.0, k, 0.0), HORIZON_S);
        assert_eq!(hits_per_s(&bow, 120.0, 500.0, &them), 0.0, "out of range");
    }

    #[test]
    fn two_beat_one_and_a_blow_in_the_back_helps() {
        let defs = DefLibrary::builtin();
        let spear = unit(&defs, "yari_ashigaru");
        let t = Troop::new(&spear, spear.soldiers, &defs.rules);
        let alone = melee(&[(t, Side::Front)], &t, &t);
        assert!(melee(&[(t, Side::Front), (t, Side::Front)], &t, &t) > alone);
        assert!(melee(&[(t, Side::Rear)], &t, &t) > melee(&[(t, Side::Flank)], &t, &t));
        assert!(melee(&[(Troop { fatigue: 0.9, ..t }, Side::Front)], &t, &t) <= alone);
    }
}
