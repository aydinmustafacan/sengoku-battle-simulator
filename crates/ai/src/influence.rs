//! Influence maps: who holds which part of the field, on a coarse grid. Built
//! only from our own units and what we have seen of the enemy; old sightings
//! count for less and less.
use crate::view::SideView;
use sim_core::*;

const CELL: f32 = 20.0;
/// How far a formation makes itself felt.
const REACH: f32 = 160.0;
/// Half of what we saw is worth nothing after this many seconds.
const HALF_LIFE_S: f32 = 60.0;

#[derive(Clone, Debug, Default)]
pub struct Influence {
    nx: usize,
    ny: usize,
    /// Fighting power within reach, per cell.
    ours: Vec<f32>,
    theirs: Vec<f32>,
    /// Power of the enemy's archers and guns who can shoot there.
    missiles: Vec<f32>,
}

/// How much of a formation's power is felt at a distance.
fn felt(d: f32) -> f32 {
    let x = (1.0 - d / REACH).max(0.0);
    x * x
}

impl Influence {
    /// `age` says how many seconds ago an enemy was last seen.
    pub fn new(b: &Battle, view: &SideView, age: impl Fn(UnitId) -> f32) -> Self {
        let nx = (b.terrain.width() / CELL).ceil() as usize + 1;
        let ny = (b.terrain.depth() / CELL).ceil() as usize + 1;
        let mut m = Influence { nx, ny, ours: vec![0.0; nx * ny], theirs: vec![0.0; nx * ny], missiles: vec![0.0; nx * ny] };
        for u in b.units.iter().filter(|u| u.side == view.side && u.is_active()) {
            let power = u.alive as f32 * b.defs.defs[u.def].power();
            splat(&mut m.ours, nx, ny, u.centroid, REACH, |d| power * felt(d));
        }
        for e in view.active() {
            let power = e.power * 0.5f32.powf(age(e.id) / HALF_LIFE_S);
            splat(&mut m.theirs, nx, ny, e.pos, REACH, |d| power * felt(d));
            // What kind of unit it is can be seen, so its range is known.
            let range = b.defs.defs[b.units[e.id as usize].def].missile.as_ref().map(|m| m.range);
            if let Some(range) = range {
                splat(&mut m.missiles, nx, ny, e.pos, range, |d| if d < range { power } else { 0.0 });
            }
        }
        m
    }

    fn at(&self, field: &[f32], p: Vec2) -> f32 {
        if field.is_empty() {
            return 0.0;
        }
        let x = ((p.x / CELL).round().max(0.0) as usize).min(self.nx - 1);
        let y = ((p.y / CELL).round().max(0.0) as usize).min(self.ny - 1);
        field[y * self.nx + x]
    }

    pub fn ours(&self, p: Vec2) -> f32 {
        self.at(&self.ours, p)
    }
    pub fn theirs(&self, p: Vec2) -> f32 {
        self.at(&self.theirs, p)
    }
    pub fn missiles(&self, p: Vec2) -> f32 {
        self.at(&self.missiles, p)
    }

    /// Who holds the place: 1 only we, -1 only they, 0 nobody or both.
    pub fn control(&self, p: Vec2) -> f32 {
        let (a, e) = (self.ours(p), self.theirs(p));
        (a - e) / (a + e).max(1.0)
    }

    /// The enemy's power along a route, averaged over it.
    pub fn danger_along(&self, route: &[Vec2]) -> f32 {
        let (mut sum, mut n) = (0.0, 0);
        for leg in route.windows(2) {
            let steps = (leg[0].distance(leg[1]) / CELL).ceil().max(1.0) as usize;
            for i in 0..=steps {
                let p = leg[0].lerp(leg[1], i as f32 / steps as f32);
                sum += self.theirs(p) + self.missiles(p) * 0.3;
                n += 1;
            }
        }
        sum / n.max(1) as f32
    }

    /// The field's extent in metres; None before the first look at it.
    pub fn size(&self) -> Option<Vec2> {
        (self.nx > 1).then(|| Vec2::new((self.nx - 1) as f32, (self.ny - 1) as f32) * CELL)
    }
    pub fn cell(&self) -> f32 {
        CELL
    }

    /// Cells for display: centre, and who holds it (see `control`).
    pub fn cells(&self) -> impl Iterator<Item = (Vec2, f32)> + '_ {
        (0..self.ny).flat_map(move |y| (0..self.nx).map(move |x| Vec2::new(x as f32, y as f32) * CELL)).map(|p| (p, self.control(p)))
    }
}

fn splat(field: &mut [f32], nx: usize, ny: usize, at: Vec2, reach: f32, value: impl Fn(f32) -> f32) {
    let cells =
        |lo: f32, hi: f32, n: usize| ((lo / CELL).ceil().max(0.0) as usize)..((hi / CELL).floor().max(-1.0) + 1.0).min(n as f32) as usize;
    for y in cells(at.y - reach, at.y + reach, ny) {
        for x in cells(at.x - reach, at.x + reach, nx) {
            field[y * nx + x] += value(at.distance(Vec2::new(x as f32, y as f32) * CELL));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_util::*;

    fn map_of(b: &Battle, view: &SideView, age: f32) -> Influence {
        Influence::new(b, view, |_| age)
    }

    #[test]
    fn each_side_holds_its_own_ground() {
        let b = battle(flat_map(), &["yari_ashigaru"; 3], &["yari_ashigaru"; 3], 1);
        let m = map_of(&b, &SideView::new(&b, 0, true), 0.0);
        let at = |side| b.units.iter().find(|u| u.side == side).unwrap().centroid;
        assert!(m.control(at(0)) > 0.9, "{}", m.control(at(0)));
        assert!(m.control(at(1)) < -0.9, "{}", m.control(at(1)));
        // Off the map is as good as its edge, not a crash.
        m.control(Vec2::new(-500.0, 99999.0));
    }

    #[test]
    fn unseen_enemies_leave_no_trace() {
        let mut b = battle(flat_map(), &["yari_ashigaru"], &["yumi_ashigaru"; 3], 1);
        b.visible[0].iter_mut().for_each(|v| *v = false);
        b.last_seen[0].iter_mut().for_each(|p| *p = None);
        let m = map_of(&b, &SideView::new(&b, 0, false), 0.0);
        assert!(m.theirs.iter().chain(&m.missiles).all(|&v| v == 0.0));
    }

    #[test]
    fn old_sightings_fade() {
        let b = battle(flat_map(), &["yari_ashigaru"], &["yari_ashigaru"], 1);
        let view = SideView::new(&b, 0, true);
        let at = view.enemies[0].pos;
        let (fresh, old) = (map_of(&b, &view, 0.0).theirs(at), map_of(&b, &view, HALF_LIFE_S).theirs(at));
        assert!((old / fresh - 0.5).abs() < 0.01, "{old} of {fresh}");
    }

    #[test]
    fn archers_threaten_their_range_and_a_way_round_is_safer() {
        let b = battle(flat_map(), &["yari_ashigaru"], &["yumi_ashigaru"], 1);
        let view = SideView::new(&b, 0, true);
        let m = map_of(&b, &view, 0.0);
        let at = view.enemies[0].pos;
        assert!(m.missiles(at - Vec2::Y * 100.0) > 0.0);
        assert_eq!(m.missiles(at - Vec2::Y * 250.0), 0.0);
        let (from, to) = (at - Vec2::X * 300.0, at + Vec2::X * 300.0);
        let round = m.danger_along(&[from, at - Vec2::Y * 300.0, to]);
        assert!(round < m.danger_along(&[from, to]) * 0.5);
    }
}
