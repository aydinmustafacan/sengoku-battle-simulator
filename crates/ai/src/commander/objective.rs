//! What the time limit asks of us. The clock favours the defender, who wins by
//! still being there when the time is up; the attacker has to come and win.
use super::AiCommander;
use crate::config::{ablated, Difficulty};
use crate::plan::{Plan, Role};
use crate::view::SideView;
use sim_core::math::right_of;
use sim_core::*;

/// With less time than this left, an attacker stops waiting for anything.
const HURRY: u64 = 8 * 60 * TICK_HZ as u64;
/// Where an attacker gathers for the assault: this far from the nearest enemy,
/// out of reach of their arrows.
pub(super) const ASSEMBLE: f32 = 220.0;
/// How close the line walks up together before it charges.
const CHARGE: f32 = 80.0;
/// How rested the line should be for the assault, and how long to wait for that.
const RESTED: f32 = 0.25;
const REST_AT_MOST: u64 = 90 * TICK_HZ as u64;
/// An attacker doesn't wait longer than this for stragglers to fall in, after
/// the time it takes to walk there.
const DRESS_AT_MOST: u64 = 45 * TICK_HZ as u64;
/// How long a defender lets itself be shot at before it goes for the shooters.
const SHOT_AT: u64 = 100 * TICK_HZ as u64;
/// A defender fights enemies who come this close to its position, and lets
/// others go: whoever is lured away from good ground loses it.
pub(super) const DEFENDED: f32 = 170.0;

impl AiCommander {
    /// Without a time limit nobody gains by waiting, so nobody has a role.
    fn role_matters(b: &Battle) -> bool {
        b.ticks_left().is_some() && !ablated("roles")
    }

    pub(super) fn defends(&self, b: &Battle) -> bool {
        b.setup.attacker == Some(1 - self.side) && Self::role_matters(b)
    }

    pub(super) fn attacks(&self, b: &Battle) -> bool {
        b.setup.attacker == Some(self.side) && Self::role_matters(b)
    }

    /// An attacker who is running out of time.
    pub(super) fn in_a_hurry(&self, b: &Battle) -> bool {
        self.attacks(b) && b.ticks_left().is_some_and(|t| t < HURRY)
    }

    /// Distance from the line to the nearest enemy who isn't on horseback.
    fn foot_distance(view: &SideView, line_centre: Vec2) -> f32 {
        view.nearest_active(line_centre, |e| !e.class.is_cavalry()).map_or(f32::MAX, |e| e.pos.distance(line_centre))
    }

    /// Whether an attacker's line, gathered before the enemy, goes in. All at
    /// once: units that go in singly are beaten singly.
    pub(super) fn assault_now(&mut self, b: &Battle, view: &SideView, line_centre: Vec2) -> bool {
        if Self::foot_distance(view, line_centre) > ASSEMBLE + 25.0 {
            self.assembled_since = None;
            return false;
        }
        let since = *self.assembled_since.get_or_insert(b.tick);
        let line = self.own(b, Role::Line);
        let fatigue = line.iter().map(|u| u.fatigue).sum::<f32>() / line.len().max(1) as f32;
        let gathered = line.iter().all(|u| !u.marching);
        gathered && fatigue < RESTED || b.tick > since + REST_AT_MOST || self.in_a_hurry(b)
    }

    /// The line is on its way in, but too far away to charge.
    pub(super) fn walking_up(view: &SideView, line_centre: Vec2) -> bool {
        (CHARGE..f32::MAX).contains(&Self::foot_distance(view, line_centre))
    }

    /// An assault that has been beaten off, or has run out of enemies nearby:
    /// gather again before the next one. Easy goes in on sight, and keeps going.
    pub(super) fn assault_over(&self, b: &Battle, view: &SideView, line_centre: Vec2) -> bool {
        self.cfg.difficulty != Difficulty::Easy && !self.in_a_hurry(b) && Self::foot_distance(view, line_centre) > ASSEMBLE + 40.0
    }

    /// The line has been dressing its ranks for too long.
    pub(super) fn waited_enough(&self, b: &Battle) -> bool {
        self.attacks(b) && b.tick > self.dressed_by
    }

    /// Note a new place for the line to form up, and when to stop waiting for it.
    pub(super) fn form_up_by(&mut self, b: &Battle, distance: f32) {
        // Infantry walks about 1.4 m/s, and slower through water.
        self.dressed_by = b.tick + DRESS_AT_MOST + (distance * TICK_HZ as f32) as u64;
    }

    /// Where an attacker's line forms up next. It crosses a river in one go:
    /// half a line on either bank blocks the ford for the other half.
    pub(super) fn next_step(&self, b: &Battle, anchor: Vec2, facing: Vec2, step: f32) -> Vec2 {
        const FURTHEST: f32 = 200.0;
        let right = right_of(facing);
        let half = self.line_half_width(b);
        let wet = |p: Vec2| {
            (-4..=4).any(|i| {
                let q = p + right * half * i as f32 / 4.0;
                [-15.0, 0.0, 15.0].iter().any(|&d| {
                    let q = q + facing * d;
                    b.terrain.in_bounds(q) && matches!(b.terrain.kind_at(q), TerrainKind::ShallowWater | TerrainKind::DeepWater)
                })
            })
        };
        let mut go = step;
        while go < FURTHEST && wet(anchor + facing * go) {
            go += 10.0;
        }
        anchor + facing * if go < FURTHEST { go } else { step }
    }

    /// Where a defender makes its stand: the best high ground near its line,
    /// or where the line is if there is none.
    pub(super) fn defensive_position(&self, b: &Battle) -> Vec2 {
        let line = self.own(b, Role::Line);
        let centre = match line.len() {
            0 => self.own_centre(b),
            n => line.iter().map(|u| u.centroid).sum::<Vec2>() / n as f32,
        };
        // Easy doesn't look at the ground.
        if self.cfg.difficulty == Difficulty::Easy {
            return centre;
        }
        self.find_high_ground(b, centre, 200.0).unwrap_or(centre)
    }

    /// Whether a defender keeps to its position, or marches out.
    pub(super) fn keep_defending(&mut self, b: &Battle, view: &SideView, pos: Vec2) -> Plan {
        let us: f32 = b.units.iter().filter(|u| u.side == self.side && u.is_active()).map(|u| Self::power(b, u)).sum();
        let them: f32 = view.active().map(|e| e.power).sum();
        // Only a fight shows how strong they really are; before that we may
        // have seen just their first few units.
        let won = self.fought && them > 0.0 && us > them * 1.8;
        let line = self.own(b, Role::Line);
        let shot_at = line.iter().any(|u| u.under_fire > 2.0) && !line.iter().any(|u| u.in_melee);
        // Shooting back is as good an answer as going out there.
        if !shot_at || self.missile_ammo_share(b) > 0.3 && self.missile_share(b) >= Self::missile_share_seen(view) {
            self.shot_at_since = None;
        } else if self.shot_at_since.is_none() {
            self.shot_at_since = Some(b.tick);
        }
        let suffering = self.shot_at_since.is_some_and(|t| b.tick > t + SHOT_AT);
        if won || suffering {
            Plan::AdvanceInLine
        } else {
            Plan::HoldPosition { pos }
        }
    }
}
