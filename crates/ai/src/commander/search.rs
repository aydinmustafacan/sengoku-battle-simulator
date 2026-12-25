//! Looking for the enemy. An army advances on where it last saw the enemy, or
//! at first on their deployment zone. In hilly country two armies can march past
//! each other without knowing; both then stood at the other's start for good.
use super::AiCommander;
use crate::plan::Plan;
use crate::view::SideView;
use sim_core::*;

/// The line counts as arrived this close to a place.
const ARRIVED: f32 = 5.0;
/// Ticks without an enemy in sight before we believe that they are gone, and
/// not just behind a wood.
const LOST_AFTER: u64 = 60 * TICK_HZ as u64;

impl AiCommander {
    /// The place to search next, or `None` while we know where to go. Starts
    /// once the line has halted before the expected place and has seen nobody
    /// for a while.
    pub(super) fn search_target(&mut self, b: &Battle, view: &SideView, anchor: Vec2, settled: bool) -> Option<Vec2> {
        let in_sight = view.active().any(|e| e.visible);
        if in_sight {
            self.last_contact = b.tick;
        }
        let advancing = matches!(self.plan, Plan::AdvanceInLine | Plan::RefuseFlank { .. });
        if self.engaged || !advancing || in_sight {
            self.searching = None;
            return None;
        }
        let expected = self.enemy_target_point(b, view);
        let (side, attacks) = (self.side, self.attacks(b));
        let place = |tried: usize| match tried {
            0 => expected,
            n => Self::search_place(b, side, n - 1, attacks),
        };
        let tried = match self.searching {
            None if settled
                && b.tick > self.last_contact + LOST_AFTER
                && anchor.distance(expected) < self.cfg.params.stand_off + ARRIVED =>
            {
                self.note(format!("[{:.0}s] Nobody here: search for them", b.time_s()));
                0
            }
            None => return None,
            Some(tried) if settled && anchor.distance(place(tried)) < ARRIVED => tried + 1,
            Some(tried) => tried,
        };
        self.searching = Some(tried);
        Some(place(tried))
    }

    /// Places spread over the whole map, again and again. In fog by night sight
    /// is too short to overlook everything between them. The centre comes first: an
    /// enemy who is searching too will come there. A defender won't: look for
    /// them on their own side first, in the corners.
    fn search_place(b: &Battle, side: u8, n: usize, defended: bool) -> Vec2 {
        // Across the map, and from our edge of it (0) to theirs (1).
        const PLACES: [(f32, f32); 9] =
            [(0.5, 0.5), (0.5, 0.2), (0.2, 0.2), (0.2, 0.5), (0.2, 0.8), (0.5, 0.8), (0.8, 0.8), (0.8, 0.5), (0.8, 0.2)];
        const DEFENDED: [(f32, f32); 9] =
            [(0.85, 0.88), (0.15, 0.88), (0.5, 0.65), (0.2, 0.5), (0.5, 0.5), (0.8, 0.5), (0.8, 0.2), (0.5, 0.2), (0.2, 0.2)];
        let places = if defended { DEFENDED } else { PLACES };
        let (x, y) = places[n % places.len()];
        let t = &b.terrain;
        t.nearest_passable(Vec2::new(x * t.width(), if side == 0 { y } else { 1.0 - y } * t.depth()))
    }
}
