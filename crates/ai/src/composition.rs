//! What kind of army it is, and how to fight one kind with another.
use crate::params::AiParams;
use crate::view::SideView;
use sim_core::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ArmyKind {
    /// Nothing seen of it yet.
    #[default]
    Unknown,
    Balanced,
    Missile,
    Cavalry,
    /// Swords and polearms: strong in the attack, helpless against arrows.
    Shock,
    /// A solid line that is slow to win.
    Spear,
}

impl ArmyKind {
    pub fn label(self) -> &'static str {
        match self {
            ArmyKind::Unknown => "unknown",
            ArmyKind::Balanced => "balanced",
            ArmyKind::Missile => "missile",
            ArmyKind::Cavalry => "cavalry",
            ArmyKind::Shock => "shock",
            ArmyKind::Spear => "spear",
        }
    }

    /// From the units' classes and power.
    pub fn of(units: impl Iterator<Item = (UnitClass, f32)>) -> ArmyKind {
        let (mut missile, mut horse, mut shock, mut spear, mut all) = (0.0, 0.0, 0.0, 0.0, 0.0);
        for (class, power) in units {
            all += power;
            match class {
                UnitClass::MissileInfantry => missile += power,
                UnitClass::Cavalry | UnitClass::MissileCavalry => horse += power,
                UnitClass::SwordInfantry | UnitClass::PolearmInfantry => shock += power,
                UnitClass::SpearInfantry => spear += power,
                UnitClass::General => all -= power, // every army has one
            }
        }
        if all <= 0.0 {
            return ArmyKind::Unknown;
        }
        let kinds = [
            (missile / all / 0.38, ArmyKind::Missile),
            (horse / all / 0.38, ArmyKind::Cavalry),
            (shock / all / 0.42, ArmyKind::Shock),
            (spear / all / 0.55, ArmyKind::Spear),
        ];
        let most = kinds.into_iter().fold((1.0, ArmyKind::Balanced), |best, k| if k.0 > best.0 { k } else { best });
        most.1
    }

    pub fn ours(b: &Battle, side: u8) -> ArmyKind {
        let mine = b.units.iter().filter(|u| u.side == side && u.is_active());
        Self::of(mine.map(|u| (b.defs.defs[u.def].class, u.alive as f32 * b.defs.defs[u.def].power())))
    }

    pub fn theirs(view: &SideView) -> ArmyKind {
        Self::of(view.active().map(|e| (e.class, e.power)))
    }
}

/// The commander's numbers, adapted to who fights whom.
pub fn adapt(base: &AiParams, ours: ArmyKind, theirs: ArmyKind) -> AiParams {
    let mut p = base.clone();
    let k = base.adapt;
    let scale = |v: &mut f32, by: f32| *v *= 1.0 + (by - 1.0) * k;
    if ours == ArmyKind::Missile && theirs != ArmyKind::Missile {
        // Let the arrows do the work before anybody closes in.
        scale(&mut p.contact_s, 1.8);
        scale(&mut p.rest_at_most_s, 1.5);
        scale(&mut p.missile_fall_back, 1.25);
    }
    if theirs == ArmyKind::Missile && ours != ArmyKind::Missile {
        // Every minute under their arrows costs men: rest out of range, then
        // close in without stopping again.
        scale(&mut p.contact_s, 0.2);
        scale(&mut p.assemble, 1.1);
        scale(&mut p.charge, 1.3);
        scale(&mut p.shot_at_s, 0.6);
        scale(&mut p.cav_missile, 1.5);
    }
    if theirs == ArmyKind::Cavalry {
        // Don't let the line be strung out or tired when they come.
        scale(&mut p.step, 0.8);
        scale(&mut p.matchup, 1.5);
        scale(&mut p.reach, 0.8);
    }
    if ours == ArmyKind::Cavalry {
        scale(&mut p.cav_withdraw_s, 1.3);
        scale(&mut p.cav_rear, 1.2);
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;
    use UnitClass::*;

    #[test]
    fn armies_are_named_after_what_they_mostly_are() {
        let of = |v: &[(UnitClass, f32)]| ArmyKind::of(v.iter().copied());
        assert_eq!(of(&[]), ArmyKind::Unknown);
        assert_eq!(of(&[(General, 500.0)]), ArmyKind::Unknown);
        assert_eq!(of(&[(MissileInfantry, 50.0), (SpearInfantry, 50.0)]), ArmyKind::Missile);
        assert_eq!(of(&[(Cavalry, 60.0), (SpearInfantry, 40.0)]), ArmyKind::Cavalry);
        assert_eq!(of(&[(SwordInfantry, 60.0), (SpearInfantry, 40.0)]), ArmyKind::Shock);
        assert_eq!(of(&[(SpearInfantry, 80.0), (MissileInfantry, 20.0)]), ArmyKind::Spear);
        assert_eq!(of(&[(SpearInfantry, 40.0), (MissileInfantry, 25.0), (Cavalry, 20.0), (SwordInfantry, 15.0)]), ArmyKind::Balanced);
    }

    #[test]
    fn adapting_can_be_turned_off_and_leaves_even_armies_alone() {
        let p = AiParams::default();
        assert_eq!(adapt(&p, ArmyKind::Balanced, ArmyKind::Balanced), p);
        assert_ne!(adapt(&p, ArmyKind::Shock, ArmyKind::Missile), p);
        let off = AiParams { adapt: 0.0, ..p };
        assert_eq!(adapt(&off, ArmyKind::Shock, ArmyKind::Missile), off);
    }
}
