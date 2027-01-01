use super::air::{Air, TOO_HOT};
use super::castle::{Castle, PieceKind, GATE_HEIGHT, KEEP_HEIGHTS};
use crate::math::{Vec2, Vec3};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TerrainKind {
    Grass,
    Forest,
    Road,
    ShallowWater,
    DeepWater,
    Rough,
    Paddy,
}

impl TerrainKind {
    pub fn passable(self) -> bool {
        self != TerrainKind::DeepWater
    }
    /// Movement speed multiplier.
    pub fn speed_factor(self, cavalry: bool) -> f32 {
        match (self, cavalry) {
            (TerrainKind::Grass, _) => 1.0,
            (TerrainKind::Road, _) => 1.15,
            (TerrainKind::Forest, false) => 0.7,
            (TerrainKind::Forest, true) => 0.45,
            (TerrainKind::ShallowWater, false) => 0.45,
            (TerrainKind::ShallowWater, true) => 0.5,
            (TerrainKind::Rough, false) => 0.8,
            (TerrainKind::Rough, true) => 0.65,
            (TerrainKind::Paddy, false) => 0.6,
            (TerrainKind::Paddy, true) => 0.45,
            (TerrainKind::DeepWater, _) => 0.0,
        }
    }
    /// Extra fatigue multiplier from moving or fighting here.
    pub fn fatigue_factor(self) -> f32 {
        match self {
            TerrainKind::ShallowWater | TerrainKind::Paddy => 1.8,
            TerrainKind::Forest | TerrainKind::Rough => 1.3,
            _ => 1.0,
        }
    }
    /// Melee defence multiplier for soldiers standing here.
    pub fn defence_factor(self) -> f32 {
        match self {
            TerrainKind::ShallowWater => 0.75,
            TerrainKind::Paddy => 0.85,
            _ => 1.0,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            TerrainKind::Grass => "Grassland",
            TerrainKind::Forest => "Forest",
            TerrainKind::Road => "Road",
            TerrainKind::ShallowWater => "Ford / shallows",
            TerrainKind::DeepWater => "Deep water",
            TerrainKind::Rough => "Rough ground",
            TerrainKind::Paddy => "Rice paddy",
        }
    }
}

/// What people have built on a cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Work {
    None,
    /// The deck of this index, over ground of this kind.
    Bridge {
        deck: u8,
        over: TerrainKind,
    },
    /// Men on foot climb over it slowly; horses can't. It stops some missiles.
    Palisade,
    /// Nobody gets in, and it blocks sight and missiles.
    House,
    /// The steep stone face of a castle's wall, or the side of a ramp. Men on
    /// foot climb it, at their peril.
    Face,
    /// Level ground right behind a wall's parapet.
    Rampart,
    /// Trodden earth within a castle.
    Bailey,
    /// The way through a gatehouse. Whom it lets through, the castle knows.
    Gate,
    /// The slope up to a gate.
    Ramp,
    /// A wall that was shot down: a slope of stones.
    Rubble,
    /// Among the posts of a corner tower.
    Tower,
    /// Like a house, but higher.
    Keep,
    /// What is left of a building: a low heap to climb over, or to crouch behind.
    Ruin,
}

/// Height up to which a palisade or a house is in the way.
const PALISADE_HEIGHT: f32 = 1.7;
pub(crate) const RUIN_HEIGHT: f32 = 1.3;
pub const HOUSE_HEIGHT: f32 = 5.0;
/// Speed while climbing over a palisade.
const CLIMBING: f32 = 0.2;

/// Metres a man climbs in a second, by hand and on a ladder.
const CLIMB_RATE: (f32, f32) = (0.35, 0.75);

/// The roadway of a bridge, from bank to bank.
#[derive(Clone, Copy, Debug)]
pub struct Deck {
    pub from: Vec2,
    pub to: Vec2,
    /// At its two ends.
    pub heights: (f32, f32),
}

impl Deck {
    /// How far the middle rises above the ends.
    const ARCH: f32 = 0.5;

    pub fn height_at(&self, p: Vec2) -> f32 {
        let along = self.to - self.from;
        let t = ((p - self.from).dot(along) / along.length_squared()).clamp(0.0, 1.0);
        self.heights.0 + (self.heights.1 - self.heights.0) * t + Self::ARCH * 4.0 * t * (1.0 - t)
    }
}

/// Grid terrain: a heightmap on cell corners plus a terrain kind per cell.
#[derive(Clone, Debug)]
pub struct Terrain {
    pub cols: usize,
    pub rows: usize,
    pub cell: f32,
    /// (cols + 1) * (rows + 1) corner heights.
    pub heights: Vec<f32>,
    pub kinds: Vec<TerrainKind>,
    /// Water surface height per cell (only meaningful for water cells).
    pub water: Vec<f32>,
    /// What is built on each cell; empty on maps where nothing is.
    pub works: Vec<Work>,
    pub decks: Vec<Deck>,
    pub castle: Option<Castle>,
}

impl Terrain {
    pub fn width(&self) -> f32 {
        self.cols as f32 * self.cell
    }
    pub fn depth(&self) -> f32 {
        self.rows as f32 * self.cell
    }
    #[inline]
    pub fn vertex_h(&self, ix: usize, iy: usize) -> f32 {
        self.heights[iy.min(self.rows) * (self.cols + 1) + ix.min(self.cols)]
    }
    #[inline]
    pub fn height_at(&self, p: Vec2) -> f32 {
        if let Work::Bridge { deck, .. } = self.work_at(p) {
            return self.decks[deck as usize].height_at(p);
        }
        let fx = (p.x / self.cell).clamp(0.0, self.cols as f32 - 0.0001);
        let fy = (p.y / self.cell).clamp(0.0, self.rows as f32 - 0.0001);
        let ix = fx as usize;
        let iy = fy as usize;
        let tx = fx - ix as f32;
        let ty = fy - iy as f32;
        let h00 = self.vertex_h(ix, iy);
        let h10 = self.vertex_h(ix + 1, iy);
        let h01 = self.vertex_h(ix, iy + 1);
        let h11 = self.vertex_h(ix + 1, iy + 1);
        let a = h00 + (h10 - h00) * tx;
        let b = h01 + (h11 - h01) * tx;
        a + (b - a) * ty
    }
    /// Height gradient (rise per metre along x and y).
    pub fn gradient_at(&self, p: Vec2) -> Vec2 {
        let e = self.cell * 0.5;
        Vec2::new(
            (self.height_at(p + Vec2::X * e) - self.height_at(p - Vec2::X * e)) / (2.0 * e),
            (self.height_at(p + Vec2::Y * e) - self.height_at(p - Vec2::Y * e)) / (2.0 * e),
        )
    }
    pub fn in_bounds(&self, p: Vec2) -> bool {
        p.x >= 0.0 && p.y >= 0.0 && p.x < self.width() && p.y < self.depth()
    }
    #[inline]
    pub fn cell_of(&self, p: Vec2) -> Option<(usize, usize)> {
        if !self.in_bounds(p) {
            return None;
        }
        Some(((p.x / self.cell) as usize, (p.y / self.cell) as usize))
    }
    #[inline]
    pub fn kind_cell(&self, cx: usize, cy: usize) -> TerrainKind {
        self.kinds[cy * self.cols + cx]
    }
    pub fn kind_at(&self, p: Vec2) -> TerrainKind {
        match self.cell_of(p) {
            Some((x, y)) => self.kind_cell(x, y),
            None => TerrainKind::Grass,
        }
    }
    #[inline]
    pub fn work_cell(&self, cx: usize, cy: usize) -> Work {
        self.works.get(cy * self.cols + cx).copied().unwrap_or(Work::None)
    }
    #[inline]
    pub fn work_at(&self, p: Vec2) -> Work {
        if self.works.is_empty() {
            return Work::None;
        }
        self.cell_of(p).map_or(Work::None, |(x, y)| self.work_cell(x, y))
    }
    /// The kind of the ground itself, which a bridge hides from those who cross.
    pub fn ground_kind(&self, cx: usize, cy: usize) -> TerrainKind {
        match self.work_cell(cx, cy) {
            Work::Bridge { over, .. } => over,
            _ => self.kind_cell(cx, cy),
        }
    }
    pub fn label_at(&self, p: Vec2) -> &'static str {
        match self.work_at(p) {
            Work::Bridge { .. } => "Bridge",
            Work::Palisade => "Palisade",
            Work::Face => "Wall face",
            Work::Rampart => "Rampart",
            Work::Bailey => "Bailey",
            Work::Gate => "Gate",
            Work::Ramp => "Ramp",
            Work::Rubble => "Breach",
            Work::Tower => "Tower",
            Work::Keep => "Keep",
            Work::House => self.piece_at(p).zip(self.castle.as_ref()).map_or("House", |(i, c)| c.pieces[i as usize].kind.label()),
            Work::Ruin => "Ruin",
            _ => self.kind_at(p).label(),
        }
    }
    /// Good ground to stand on. A palisade isn't, though men can climb it.
    pub fn passable(&self, p: Vec2) -> bool {
        self.in_bounds(p)
            && self.kind_at(p).passable()
            && !matches!(self.work_at(p), Work::Palisade | Work::House | Work::Face | Work::Keep)
    }
    /// Whether a soldier can get there at all.
    pub fn can_enter(&self, p: Vec2, cavalry: bool) -> bool {
        self.passable(p) || !cavalry && matches!(self.work_at(p), Work::Palisade | Work::Face)
    }
    /// Movement speed multiplier at a point.
    pub fn speed_factor(&self, p: Vec2, cavalry: bool) -> f32 {
        match self.work_at(p) {
            Work::Palisade if !cavalry => CLIMBING,
            Work::Rubble => {
                if cavalry {
                    0.3
                } else {
                    0.45
                }
            }
            Work::Ruin => {
                if cavalry {
                    0.25
                } else {
                    0.4
                }
            }
            _ => self.kind_at(p).speed_factor(cavalry),
        }
    }
    /// Melee defence multiplier at a point.
    pub fn defence_factor(&self, p: Vec2) -> f32 {
        match self.work_at(p) {
            Work::Palisade => 0.6,
            Work::Face => 0.45,
            Work::Rubble | Work::Ruin => 0.8,
            _ => self.kind_at(p).defence_factor(),
        }
    }
    /// Whether such a work stands between two points, not counting the cells
    /// they are in: someone on a palisade is not behind it.
    pub fn between(&self, a: Vec2, b: Vec2, work: Work) -> bool {
        if self.works.is_empty() {
            return false;
        }
        let n = a.distance(b).ceil().max(1.0) as usize;
        let ends = [self.cell_of(a), self.cell_of(b)];
        (1..n).map(|i| a.lerp(b, i as f32 / n as f32)).any(|p| self.work_at(p) == work && !ends.contains(&self.cell_of(p)))
    }
    /// Whether a missile low enough to be stopped by it is at such a work.
    pub fn in_the_way(&self, p: Vec3) -> Work {
        let above = |h: f32| p.z > self.height_at(p.truncate()) + h;
        match self.work_at(p.truncate()) {
            Work::House if !above(self.house_height(p.truncate())) => Work::House,
            Work::Ruin if !above(RUIN_HEIGHT) => Work::Ruin,
            Work::Palisade if !above(PALISADE_HEIGHT) => Work::Palisade,
            work @ (Work::Gate | Work::Keep) => {
                let Some((castle, i)) = self.castle.as_ref().zip(self.piece_at(p.truncate())) else { return Work::None };
                let piece = &castle.pieces[i as usize];
                let height = match piece.kind {
                    PieceKind::Gate => GATE_HEIGHT,
                    _ => KEEP_HEIGHTS[usize::from(castle.keep_is_great())],
                };
                // Of a keep its stone base remains.
                let height = match (piece.stands(), piece.kind) {
                    (true, _) => height,
                    (false, PieceKind::Keep) => 3.5,
                    _ => return Work::None,
                };
                if above(height) {
                    Work::None
                } else {
                    work
                }
            }
            _ => Work::None,
        }
    }
    /// Of a house on a field, or of a building in a castle.
    fn house_height(&self, p: Vec2) -> f32 {
        let piece = self.castle.as_ref().zip(self.piece_at(p)).map(|(c, i)| &c.pieces[i as usize]);
        piece.and_then(|p| p.building()).map_or(HOUSE_HEIGHT, |b| b.make().high)
    }
    /// How fast a man gets along on a wall's face, on the map: the steeper, the
    /// slower. None anywhere else.
    pub(crate) fn climbing_speed(&self, p: Vec2, tick: u64) -> Option<f32> {
        if self.castle.is_none() || self.work_at(p) != Work::Face {
            return None;
        }
        let (cx, cy) = self.cell_of(p)?;
        let ladder = self.castle.as_ref().is_some_and(|c| c.ladder_at(cx, cy, tick));
        let rate = if ladder { CLIMB_RATE.1 } else { CLIMB_RATE.0 };
        let (low, high) = self.face_span(cx, cy);
        Some(rate * self.cell / (high - low).max(2.0))
    }
    /// How hot it is at a point, 1 beside a house that is all in flames.
    pub fn heat_at(&self, p: Vec2) -> f32 {
        self.castle.as_ref().map_or(0.0, |c| c.air.heat_at(p, self.cell))
    }
    /// The same, and how badly men want to be away from there for other reasons.
    pub(crate) fn dread_at(&self, p: Vec2) -> f32 {
        self.castle.as_ref().map_or(0.0, |c| c.air.dread_at(p, self.cell))
    }
    /// Which way it gets cooler, if it is hot at all.
    pub(crate) fn away_from_heat(&self, p: Vec2) -> Vec2 {
        let h = |d: Vec2| self.dread_at(p + d);
        const E: f32 = 2.0;
        let up = Vec2::new(h(Vec2::X * E) - h(Vec2::NEG_X * E), h(Vec2::Y * E) - h(Vec2::NEG_Y * E));
        -up.normalize_or_zero()
    }
    /// Too hot to walk through, or something is about to fall there.
    pub fn is_deadly(&self, p: Vec2) -> bool {
        self.dread_at(p) > 3.0 * TOO_HOT
    }
    /// The nearest place from `p` that men can bear, going away from the fire.
    pub fn cool_place(&self, p: Vec2) -> Vec2 {
        let mut q = p;
        for _ in 0..16 {
            if self.dread_at(q) <= TOO_HOT {
                break;
            }
            q += self.away_from_heat(q);
        }
        q
    }
    /// How thick the smoke is at a point.
    pub fn smoke_at(&self, p: Vec2) -> f32 {
        let Some((c, (x, y))) = self.castle.as_ref().filter(|c| !c.air.is_clear()).zip(self.cell_of(p)) else { return 0.0 };
        c.air.smoke_cell(x, y)
    }
    pub fn cell_center(&self, cx: usize, cy: usize) -> Vec2 {
        Vec2::new((cx as f32 + 0.5) * self.cell, (cy as f32 + 0.5) * self.cell)
    }
    pub fn clamp_inside(&self, p: Vec2) -> Vec2 {
        Vec2::new(p.x.clamp(1.0, self.width() - 1.0), p.y.clamp(1.0, self.depth() - 1.0))
    }
    /// Speed multiplier from slope when moving in direction `dir` (unit).
    pub fn slope_factor(&self, p: Vec2, dir: Vec2) -> f32 {
        let rise = self.gradient_at(p).dot(dir);
        1.0 - (rise * 1.5).clamp(-0.1, 0.45)
    }
    /// Line of sight between two 3D points (z is absolute height).
    /// Blocked by terrain and by long stretches of forest.
    pub fn line_of_sight(&self, a: Vec3, b: Vec3) -> bool {
        let a2 = a.truncate();
        let b2 = b.truncate();
        let dist = a2.distance(b2);
        if dist < 1.0 {
            return true;
        }
        let step = self.cell * 0.75;
        let n = (dist / step).ceil() as usize;
        let mut forest_run = 0.0;
        /// Metres of the thickest smoke through which nobody sees.
        const SMOKE: f32 = 12.0;
        let smoky = self.castle.as_ref().is_some_and(|c| !c.air.is_clear());
        let mut smoke = 0.0;
        for i in 1..n {
            let t = i as f32 / n as f32;
            let p = a2.lerp(b2, t);
            let line_h = a.z + (b.z - a.z) * t;
            let ground = self.height_at(p);
            if ground > line_h || matches!(self.in_the_way(p.extend(line_h)), Work::House | Work::Gate | Work::Keep) {
                return false;
            }
            if smoky && Air::reaches(line_h - ground) {
                smoke += self.smoke_at(p) * step;
                if smoke > SMOKE {
                    return false;
                }
            }
            // Forest blocks once the ray has passed through a deep belt of trees
            // (soldiers at the forest edge can still see out / be seen).
            let d_from_ends = (t * dist).min((1.0 - t) * dist);
            if self.kind_at(p) == TerrainKind::Forest && line_h < ground + 10.0 && d_from_ends > 10.0 {
                forest_run += step;
                if forest_run > 28.0 {
                    return false;
                }
            }
        }
        true
    }
    /// Snap a point to the nearest passable location (spiral search).
    pub fn nearest_passable(&self, p: Vec2) -> Vec2 {
        let p = self.clamp_inside(p);
        if self.passable(p) {
            return p;
        }
        for r in 1..60 {
            let rf = r as f32 * self.cell;
            for k in 0..(8 * r) {
                let ang = k as f32 / (8 * r) as f32 * std::f32::consts::TAU;
                let q = p + Vec2::new(ang.cos(), ang.sin()) * rf;
                if self.passable(q) {
                    return q;
                }
            }
        }
        p
    }
}
