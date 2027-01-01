//! The air over a castle that burns: how hot it is, and how thick the smoke.
//! Both are worked out anew from what burns, so they are no state of their own.
use super::castle::{Piece, PieceKind, Rect};
use crate::math::Vec2;

/// Heat that wounds, and heat that men and horses keep away from.
pub const WOUNDS: f32 = 0.25;
pub const TOO_HOT: f32 = 0.12;
/// Smoke rises no higher above the ground than this before the wind has thinned it.
const SMOKE_TOP: f32 = 16.0;

/// A source of heat and smoke.
struct Source {
    cells: Rect,
    heat: f32,
    /// Metres from it at which it is no longer felt.
    reach: f32,
    smoke: f32,
}

impl Piece {
    /// How strongly it burns, standing or fallen, 0..1.
    pub fn flames(&self) -> f32 {
        self.fire.max(0.85 * self.embers.powf(1.3))
    }

    /// How much there is to burn, beside a barracks.
    pub(crate) fn fuel(&self) -> f32 {
        match self.kind {
            PieceKind::Wall | PieceKind::Flank => 0.12,
            PieceKind::Corner => 0.0,
            PieceKind::Barricade => 0.2,
            PieceKind::Gate => 0.7,
            PieceKind::Tower => 0.8,
            PieceKind::Keep => 2.0,
            PieceKind::Building(b) => {
                let m = b.make();
                ((m.cells.0 * m.cells.1) as f32 * m.high / 43.0).sqrt()
            }
        }
    }

    fn source(&self, smokes: f32) -> Source {
        // How hot it is right beside it, and how far that is felt.
        let (hot, reach) = match self.kind {
            PieceKind::Wall | PieceKind::Flank | PieceKind::Corner => (0.45, 2.0),
            PieceKind::Barricade => (0.5, 2.5),
            PieceKind::Gate => (1.0, 5.0),
            PieceKind::Tower => (1.1, 6.5),
            PieceKind::Keep => (1.5, 11.0),
            PieceKind::Building(b) => (b.make().hot, 1.05 * b.make().high),
        };
        let flames = self.flames();
        let reach = if self.embers > 0.0 { reach * 0.7 } else { reach };
        Source { cells: self.cells, heat: hot * flames, reach, smoke: smokes * self.fuel() * (1.6 * flames).min(1.0) }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Air {
    area: Option<Rect>,
    heat: Vec<f32>,
    /// The same with what else men keep away from: what is about to fall or to
    /// blow up.
    dread: Vec<f32>,
    smoke: Vec<f32>,
    /// Where fires burn, and how far each lights up the night.
    lights: Vec<(Vec2, f32)>,
    /// How hot each cell was when ways were last looked for.
    shunned: Vec<bool>,
}

impl Air {
    /// Nothing burns.
    pub fn is_clear(&self) -> bool {
        self.area.is_none()
    }

    fn at(&self, grid: &[f32], cx: usize, cy: usize) -> f32 {
        match &self.area {
            Some(a) if a.has(cx, cy) => grid.get((cy - a.y0) * (a.x1 - a.x0) + cx - a.x0).copied().unwrap_or(0.0),
            _ => 0.0,
        }
    }

    pub(super) fn heat_cell(&self, cx: usize, cy: usize) -> f32 {
        self.at(&self.heat, cx, cy)
    }

    pub(super) fn dread_cell(&self, cx: usize, cy: usize) -> f32 {
        self.at(&self.dread, cx, cy)
    }

    pub(super) fn smoke_cell(&self, cx: usize, cy: usize) -> f32 {
        self.at(&self.smoke, cx, cy)
    }

    /// Between the middles of the cells around it.
    pub(super) fn heat_at(&self, p: Vec2, cell: f32) -> f32 {
        self.between(&self.heat, p, cell)
    }

    pub(super) fn dread_at(&self, p: Vec2, cell: f32) -> f32 {
        self.between(&self.dread, p, cell)
    }

    fn between(&self, grid: &[f32], p: Vec2, cell: f32) -> f32 {
        if self.is_clear() {
            return 0.0;
        }
        let q = (p / cell - 0.5).max(Vec2::ZERO);
        let (x, y, f) = (q.x as usize, q.y as usize, q.fract());
        let row = |y: usize| self.at(grid, x, y) * (1.0 - f.x) + self.at(grid, x + 1, y) * f.x;
        row(y) * (1.0 - f.y) + row(y + 1) * f.y
    }

    /// How brightly fires light a place, 0..1.
    pub fn light_at(&self, p: Vec2) -> f32 {
        self.lights.iter().map(|(at, far)| 1.0 - at.distance(p) / far).fold(0.0, f32::max)
    }

    /// Looks at what burns in `area`. `height` of a cell's middle; `wind` points
    /// where it blows to. `perils`: what to keep away from, and how far. The last
    /// three are whether there is heat, how thick the smoke is, and whether fire
    /// lights the night.
    /// True if men have to look for other ways.
    pub(crate) fn renew(
        &mut self,
        pieces: &[Piece],
        perils: &[(Rect, f32)],
        area: Rect,
        cell: f32,
        height: impl Fn(usize, usize) -> f32,
        wind: Vec2,
        (heats, smokes, lights): (bool, f32, bool),
    ) -> bool {
        let burning: Vec<&Piece> = pieces.iter().filter(|p| p.flames() > 0.02).collect();
        if burning.is_empty() && perils.is_empty() {
            let had = self.shunned.iter().any(|s| *s);
            *self = Air::default();
            return had;
        }
        let (w, h) = (area.x1 - area.x0, area.y1 - area.y0);
        self.area = Some(area);
        for grid in [&mut self.heat, &mut self.smoke] {
            grid.clear();
            grid.resize(w * h, 0.0);
        }
        self.lights.clear();
        let force = wind.length();
        let way = if force > 0.0 { wind / force } else { Vec2::X };
        for p in burning {
            let s = p.source(smokes);
            let level = height((s.cells.x0 + s.cells.x1) / 2, (s.cells.y0 + s.cells.y1) / 2);
            let middle = s.cells.centre();
            if lights && p.flames() > 0.15 {
                self.lights.push((middle, 25.0 + 45.0 * p.fuel().min(1.6) * p.flames()));
            }
            // The cells of `area` within this box, in metres.
            let within = |min: Vec2, max: Vec2| {
                let c = |v: f32, lo: usize, hi: usize| ((v / cell).max(0.0) as usize).clamp(lo, hi);
                let (x0, y0) = (c(min.x, area.x0, area.x1), c(min.y, area.y0, area.y1));
                let (x1, y1) = (c(max.x + cell, area.x0, area.x1), c(max.y + cell, area.y0, area.y1));
                Rect { x0, y0, x1, y1 }
            };
            let (min, max) = s.cells.metres();
            if heats {
                for (x, y) in within(min - s.reach, max + s.reach).cells() {
                    let at = Vec2::new(x as f32 + 0.5, y as f32 + 0.5) * cell;
                    // A cell is as hot as where men stand in it, not as its far side.
                    let gap = (s.cells.distance(at) - 0.5 * cell).max(0.0);
                    let near = 1.0 - gap / s.reach;
                    if near <= 0.0 {
                        continue;
                    }
                    let lean = 1.0 + 0.4 * force * crate::math::safe_norm(at - middle, Vec2::ZERO).dot(way);
                    let apart = 1.0 - ((height(x, y) - level).abs() / 12.0).min(1.0);
                    self.heat[(y - area.y0) * w + x - area.x0] += s.heat * near * near.sqrt() * lean * apart;
                }
            }
            if s.smoke > 0.01 {
                // It lies low and goes far in a strong wind, and climbs in a calm.
                let long = 14.0 + 55.0 * force;
                let low = s.smoke * (0.35 + 0.65 * force.min(1.0));
                let half = (max - min).max_element() * 0.5;
                let ends = [middle - way * (half + 6.0), middle + way * 2.5 * long];
                let wide = half + 6.0 + 0.6 * long;
                for (x, y) in within(ends[0].min(ends[1]) - wide, ends[0].max(ends[1]) + wide).cells() {
                    let off = Vec2::new(x as f32 + 0.5, y as f32 + 0.5) * cell - middle;
                    let (along, across) = (off.dot(way), off.perp_dot(way));
                    let spread = half + 3.0 + 0.22 * along.max(0.0);
                    let aside = across / spread;
                    let fades = if along > 0.0 { 1.0 - along / (2.5 * long) } else { 1.0 + along / (half + 6.0) };
                    if fades > 0.0 && aside.abs() < 2.0 {
                        let thick = low * fades * fades / (1.0 + aside * aside).powi(2);
                        self.smoke[(y - area.y0) * w + x - area.x0] += thick;
                    }
                }
            }
        }
        self.dread.clone_from(&self.heat);
        for (cells, far) in perils {
            for (x, y) in cells.grown((far / cell) as isize + 1).cells().filter(|&(x, y)| area.has(x, y)) {
                let gap = cells.distance(Vec2::new(x as f32 + 0.5, y as f32 + 0.5) * cell);
                self.dread[(y - area.y0) * w + x - area.x0] += (1.0 - gap / (far + 0.5 * cell)).max(0.0);
            }
        }
        self.smoke.iter_mut().for_each(|v| *v = v.min(1.5));
        // A little either way changes no plans.
        let was = std::mem::take(&mut self.shunned);
        let mut changed = was.len() != w * h && self.dread.iter().any(|v| *v > TOO_HOT);
        self.shunned =
            self.dread.iter().enumerate().map(|(i, v)| *v > TOO_HOT * if was.get(i) == Some(&true) { 0.7 } else { 1.3 }).collect();
        changed |= was.len() == w * h && was != self.shunned;
        changed
    }

    /// Whether smoke at this height above the ground hides anything.
    pub(super) fn reaches(above: f32) -> bool {
        above < SMOKE_TOP
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::castle::Building;
    use crate::world::mapgen::Facing;

    fn air(wind: Vec2) -> Air {
        let cells = Rect { x0: 40, y0: 40, x1: 44, y1: 42 };
        let mut p = Piece::new(PieceKind::Building(Building::Barracks), 0, Facing::South, cells, 0.0, 1);
        p.fire = 1.0;
        let mut a = Air::default();
        assert!(a.renew(&[p], &[], Rect { x0: 0, y0: 0, x1: 100, y1: 100 }, 4.0, |_, _| 0.0, wind, (true, 1.0, true)));
        a
    }

    #[test]
    fn heat_falls_with_the_distance() {
        let a = air(Vec2::ZERO);
        let h = |d: f32| a.heat_at(Vec2::new(168.0, 168.0 + d), 4.0);
        assert!(h(0.5) > 2.0 * WOUNDS && h(3.0) < h(0.5) && h(12.0) == 0.0, "{} {} {}", h(0.5), h(3.0), h(12.0));
    }

    #[test]
    fn smoke_goes_with_the_wind() {
        let a = air(Vec2::new(0.8, 0.0));
        let (down, up) = (a.smoke_cell(52, 41), a.smoke_cell(33, 41));
        assert!(down > 0.3 && up < 0.05, "{down} {up}");
        // In a calm it stays around and is thinner.
        let calm = air(Vec2::ZERO);
        assert!(calm.smoke_cell(60, 41) < a.smoke_cell(60, 41));
    }
}
