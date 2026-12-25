//! The general's battle plans and the roles units play in them.
use sim_core::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Plan {
    /// Hold a strong position and let the enemy come.
    HoldHighGround { pos: Vec2 },
    /// The defender's plan: stand here until the time is up.
    HoldPosition { pos: Vec2 },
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
    pub(crate) const KINDS: usize = 5;

    pub(crate) fn index(&self) -> usize {
        match self {
            Plan::HoldHighGround { .. } => 0,
            Plan::HoldPosition { .. } => 1,
            Plan::AdvanceInLine => 2,
            Plan::MissileDefence { .. } => 3,
            Plan::RefuseFlank { .. } => 4,
        }
    }

    /// The same plan, perhaps for another place or wing.
    pub(crate) fn same_kind(&self, other: &Plan) -> bool {
        self.index() == other.index()
    }

    pub fn label(&self) -> &'static str {
        match self {
            Plan::HoldHighGround { .. } => "Hold the high ground",
            Plan::HoldPosition { .. } => "Hold the position",
            Plan::AdvanceInLine => "Advance in line",
            Plan::MissileDefence { .. } => "Missile defence",
            Plan::RefuseFlank { side } if *side < 0.0 => "Refuse the left flank",
            Plan::RefuseFlank { .. } => "Refuse the right flank",
        }
    }
    /// Plans that wait for the enemy at a fixed position.
    pub(crate) fn holds(&self) -> Option<Vec2> {
        match self {
            Plan::HoldHighGround { pos } | Plan::HoldPosition { pos } | Plan::MissileDefence { pos } => Some(*pos),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_defensive_plans_hold_a_position() {
        let p = Vec2::new(10.0, 20.0);
        assert_eq!(Plan::HoldHighGround { pos: p }.holds(), Some(p));
        assert_eq!(Plan::HoldPosition { pos: p }.holds(), Some(p));
        assert_eq!(Plan::MissileDefence { pos: p }.holds(), Some(p));
        assert_eq!(Plan::AdvanceInLine.holds(), None);
        assert_eq!(Plan::RefuseFlank { side: 1.0 }.holds(), None);
    }

    #[test]
    fn refused_flank_label_names_the_side() {
        assert_eq!(Plan::RefuseFlank { side: -1.0 }.label(), "Refuse the left flank");
        assert_eq!(Plan::RefuseFlank { side: 1.0 }.label(), "Refuse the right flank");
    }
}
