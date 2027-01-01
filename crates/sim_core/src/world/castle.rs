//! Castles: storeys of raised ground inside each other, open to the sky, with
//! stone faces around them, gates between them and a keep on the highest.
//! Why they are built this way: `docs/adr/0011-castles-are-ground.md`.
use super::air::{Air, TOO_HOT};
use super::mapgen::Facing;
use super::terrain::{Terrain, Work};
use crate::math::Vec2;
use serde::{Deserialize, Serialize};

/// Metres of a cell; the models are made for it.
pub const CASTLE_CELL: f32 = 4.0;
/// What a wall can be high.
pub const WALL_HEIGHTS: [f32; 3] = [4.0, 8.0, 12.0];
/// Metres a ramp falls from one cell to the next.
const RAMP_FALL: f32 = 2.0;
pub const PARAPET_HEIGHT: f32 = 1.6;
pub const GATE_HEIGHT: f32 = 9.0;
/// By its storeys, three and five.
pub const KEEP_HEIGHTS: [f32; 2] = [19.6, 29.1];
const KEEP_CELLS: usize = 5;
/// Cells of level ground kept around a castle.
const APRON: usize = 3;
/// Cells around it in which men are led by a [`super::flow::Flow`].
const REACH: usize = 7;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Corner {
    SouthWest,
    SouthEast,
    NorthEast,
    NorthWest,
}

impl Corner {
    pub const ALL: [Corner; 4] = [Corner::SouthWest, Corner::SouthEast, Corner::NorthEast, Corner::NorthWest];
    pub(super) fn mirrored(self) -> Corner {
        use Corner::*;
        [NorthWest, NorthEast, SouthEast, SouthWest][self as usize]
    }
    pub fn east(self) -> bool {
        matches!(self, Corner::SouthEast | Corner::NorthEast)
    }
    pub fn north(self) -> bool {
        matches!(self, Corner::NorthWest | Corner::NorthEast)
    }
}

/// A gate in a wall, `at` metres along the map's edge that the wall follows.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct GateDef {
    pub side: Facing,
    pub at: f32,
}

/// One storey: the ground within a wall this many metres high.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Tier {
    /// Its south-western corner and its size, the wall's face included.
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub wall: f32,
    #[serde(default)]
    pub gates: Vec<GateDef>,
    #[serde(default)]
    pub towers: Vec<Corner>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct KeepDef {
    pub x: f32,
    pub y: f32,
    /// Three or five.
    pub storeys: u8,
}

/// What a garrison builds in its baileys. Each is a piece of the castle.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Building {
    Barracks,
    /// Thick clay walls around rice.
    Storehouse,
    Stable,
    Hall,
    /// A storehouse full of gunpowder.
    Powder,
}

/// What a building is made of, in metres and seconds.
#[derive(Clone, Copy, Debug)]
pub struct Make {
    /// Its cells along its front and from front to back.
    pub cells: (usize, usize),
    pub high: f32,
    /// The damage that brings it down.
    strength: f32,
    /// How easily it catches fire and how fast that grows: a barracks has 1.
    pub catches: f32,
    /// How long it burns before it falls.
    burns: f32,
    /// How hot it is next to it when all of it burns: 1 kills in a few seconds.
    pub hot: f32,
}

impl Building {
    pub const ALL: [Building; 5] = [Building::Barracks, Building::Storehouse, Building::Stable, Building::Hall, Building::Powder];

    pub fn make(self) -> Make {
        let make = |cells, high, strength, catches, burns, hot| Make { cells, high, strength, catches, burns, hot };
        match self {
            Building::Barracks => make((4, 2), 5.4, 700.0, 1.0, 100.0, 1.0),
            Building::Storehouse => make((2, 2), 6.5, 1300.0, 0.25, 240.0, 0.6),
            Building::Stable => make((3, 2), 4.5, 450.0, 1.8, 70.0, 1.1),
            Building::Hall => make((5, 4), 7.2, 1700.0, 0.8, 160.0, 1.3),
            Building::Powder => make((2, 2), 5.0, 1500.0, 0.2, 240.0, 0.6),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Building::Barracks => "Barracks",
            Building::Storehouse => "Storehouse",
            Building::Stable => "Stable",
            Building::Hall => "Hall",
            Building::Powder => "Powder store",
        }
    }
}

/// A building, `x`, `y` its middle. Its door looks along `facing`.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct BuildingDef {
    pub kind: Building,
    pub x: f32,
    pub y: f32,
    pub facing: Facing,
}

impl BuildingDef {
    /// Its cells.
    fn rect(&self, cell: f32) -> Rect {
        let (w, d) = self.kind.make().cells;
        let (w, d) = if self.facing.is_along_x() { (w, d) } else { (d, w) };
        let low = |v: f32, n: usize| (v / cell - n as f32 * 0.5).round().max(0.0) as usize;
        let (x0, y0) = (low(self.x, w), low(self.y, d));
        Rect { x0, y0, x1: x0 + w, y1: y0 + d }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CastleDef {
    pub name: String,
    /// The outermost first, each inside the one before.
    pub tiers: Vec<Tier>,
    pub keep: KeepDef,
    /// Lines of planks and sacks across the baileys, along the grid.
    #[serde(default)]
    pub barricades: Vec<Vec<(f32, f32)>>,
    /// On the level ground of a storey, clear of walls and ways.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub buildings: Vec<BuildingDef>,
}

impl CastleDef {
    pub(super) fn mirrored(&self, depth: f32) -> CastleDef {
        let mut c = self.clone();
        for t in &mut c.tiers {
            t.y = depth - t.y - t.h;
            for g in &mut t.gates {
                g.side = g.side.mirrored();
            }
            for t in &mut t.towers {
                *t = t.mirrored();
            }
        }
        c.keep.y = depth - c.keep.y;
        for p in c.barricades.iter_mut().flatten() {
            p.1 = depth - p.1;
        }
        for b in &mut c.buildings {
            b.y = depth - b.y;
            b.facing = b.facing.mirrored();
        }
        c
    }
    /// Corners of the whole castle.
    pub fn bounds(&self) -> (Vec2, Vec2) {
        self.tiers.first().map_or((Vec2::ZERO, Vec2::ZERO), |t| (Vec2::new(t.x, t.y), Vec2::new(t.x + t.w, t.y + t.h)))
    }
    pub fn centre(&self) -> Vec2 {
        let (min, max) = self.bounds();
        (min + max) * 0.5
    }
    /// What would make it unusable, if anything.
    pub fn problem(&self, width: f32, depth: f32, cell: f32) -> Option<String> {
        if cell != CASTLE_CELL {
            return Some(format!("a castle needs cells of {CASTLE_CELL} m"));
        }
        if self.tiers.is_empty() || self.tiers.len() > 4 {
            return Some("a castle has one to four storeys".into());
        }
        let rects: Vec<Rect> = self.tiers.iter().map(|t| Rect::of(t, cell)).collect();
        let map = Rect { x0: 8, y0: 8, x1: (width / cell) as usize - 8, y1: (depth / cell) as usize - 8 };
        for (i, (t, r)) in self.tiers.iter().zip(&rects).enumerate() {
            let outside = if i == 0 { map } else { rects[i - 1].grown(-3) };
            if !outside.holds(r) {
                return Some(format!("storey {} doesn't fit into what is around it", i + 1));
            }
            if r.x1 - r.x0 < 12 || r.y1 - r.y0 < 12 {
                return Some(format!("storey {} is less than 12 cells wide", i + 1));
            }
            if !WALL_HEIGHTS.contains(&t.wall) {
                return Some(format!("walls are {WALL_HEIGHTS:?} m high"));
            }
            if t.gates.is_empty() {
                return Some(format!("storey {} has no gate", i + 1));
            }
            for g in &t.gates {
                let c = gate_column(g, cell);
                let (from, to) = if g.side.is_along_x() { (r.x0, r.x1) } else { (r.y0, r.y1) };
                if c < from + 4 || c + 6 > to {
                    return Some(format!("a gate of storey {} is too close to a corner", i + 1));
                }
                let run = (t.wall / RAMP_FALL) as usize + 2;
                let gap = match g.side {
                    Facing::North => outside.y1 - r.y1,
                    Facing::South => r.y0 - outside.y0,
                    Facing::East => outside.x1 - r.x1,
                    Facing::West => r.x0 - outside.x0,
                };
                if gap + 2 < run {
                    return Some(format!("no room for the ramp to a gate of storey {}", i + 1));
                }
            }
        }
        let keep = keep_rect(&self.keep, cell);
        if !rects.last()?.grown(-3).holds(&keep) {
            return Some("the keep doesn't stand on the highest storey".into());
        }
        let mut taken = vec![keep];
        for b in &self.buildings {
            let r = b.rect(cell);
            let name = format!("the {} at {}, {}", b.kind.label().to_lowercase(), b.x, b.y);
            // Inside one storey, off its wall, and off the face of the next.
            let Some(storey) = rects.iter().rposition(|s| s.grown(-3).holds(&r)) else {
                return Some(format!("{name} stands on no storey"));
            };
            if rects.get(storey + 1).is_some_and(|next| next.grown(1).meets(&r)) || taken.iter().any(|t| t.meets(&r)) {
                return Some(format!("{name} stands in the way of something else"));
            }
            taken.push(r);
        }
        None
    }
}

/// Cells from `x0`, `y0` up to but without `x1`, `y1`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x0: usize,
    pub y0: usize,
    pub x1: usize,
    pub y1: usize,
}

impl Rect {
    fn of(t: &Tier, cell: f32) -> Rect {
        let c = |v: f32| (v / cell).round().max(0.0) as usize;
        Rect { x0: c(t.x), y0: c(t.y), x1: c(t.x + t.w), y1: c(t.y + t.h) }
    }
    pub fn grown(&self, by: isize) -> Rect {
        let f = |v: usize, by: isize| v.saturating_add_signed(by);
        Rect { x0: f(self.x0, -by), y0: f(self.y0, -by), x1: f(self.x1, by), y1: f(self.y1, by) }
    }
    pub fn has(&self, cx: usize, cy: usize) -> bool {
        (self.x0..self.x1).contains(&cx) && (self.y0..self.y1).contains(&cy)
    }
    fn holds(&self, o: &Rect) -> bool {
        o.x0 >= self.x0 && o.y0 >= self.y0 && o.x1 <= self.x1 && o.y1 <= self.y1
    }
    fn meets(&self, o: &Rect) -> bool {
        self.x0 < o.x1 && o.x0 < self.x1 && self.y0 < o.y1 && o.y0 < self.y1
    }
    /// Metres between the edges of two of them.
    pub fn gap(&self, o: &Rect) -> f32 {
        let ((a0, a1), (b0, b1)) = (self.metres(), o.metres());
        (b0 - a1).max(a0 - b1).max(Vec2::ZERO).length()
    }
    pub fn cells(self) -> impl Iterator<Item = (usize, usize)> {
        (self.y0..self.y1).flat_map(move |y| (self.x0..self.x1).map(move |x| (x, y)))
    }
    /// Its corners in metres.
    pub fn metres(&self) -> (Vec2, Vec2) {
        (Vec2::new(self.x0 as f32, self.y0 as f32) * CASTLE_CELL, Vec2::new(self.x1 as f32, self.y1 as f32) * CASTLE_CELL)
    }
    pub fn centre(&self) -> Vec2 {
        let (a, b) = self.metres();
        (a + b) * 0.5
    }
    /// How far a point is from it, 0 inside.
    pub fn distance(&self, p: Vec2) -> f32 {
        let (a, b) = self.metres();
        p.distance(p.clamp(a, b))
    }
}

/// The first of a gate's two cells along its wall.
fn gate_column(g: &GateDef, cell: f32) -> usize {
    ((g.at / cell).round() as usize).saturating_sub(1)
}

fn keep_rect(k: &KeepDef, cell: f32) -> Rect {
    let c = |v: f32| ((v / cell - KEEP_CELLS as f32 * 0.5).round().max(0.0)) as usize;
    Rect { x0: c(k.x), y0: c(k.y), x1: c(k.x) + KEEP_CELLS, y1: c(k.y) + KEEP_CELLS }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PieceKind {
    /// Up to three cells of a face with the parapet on it.
    Wall,
    /// A cell of face beside a gate, which its stones hold up.
    Flank,
    /// Where two faces meet.
    Corner,
    Gate,
    Tower,
    Keep,
    Barricade,
    Building(Building),
}

impl PieceKind {
    pub fn label(self) -> &'static str {
        match self {
            PieceKind::Wall => "Wall",
            PieceKind::Flank => "Gate wall",
            PieceKind::Corner => "Corner of the wall",
            PieceKind::Gate => "Gate",
            PieceKind::Tower => "Tower",
            PieceKind::Keep => "Keep",
            PieceKind::Barricade => "Barricade",
            PieceKind::Building(b) => b.label(),
        }
    }
    /// What it takes to bring it down.
    fn strength(self, wall: f32) -> f32 {
        match self {
            PieceKind::Wall => 1600.0 + 140.0 * wall,
            PieceKind::Flank | PieceKind::Corner => f32::INFINITY,
            PieceKind::Gate => 1500.0,
            PieceKind::Tower => 1000.0,
            PieceKind::Keep => 8000.0,
            PieceKind::Barricade => 260.0,
            PieceKind::Building(b) => b.make().strength,
        }
    }
    /// Whether anything on it burns: of a wall, the parapet.
    pub fn burns(self) -> bool {
        self != PieceKind::Corner
    }
    /// How easily it catches fire, beside a tower.
    pub fn catches(self) -> f32 {
        self.building().map_or(1.0, |b| b.make().catches)
    }
    pub fn building(self) -> Option<Building> {
        if let PieceKind::Building(b) = self {
            Some(b)
        } else {
            None
        }
    }
    /// Seconds in which it burns down once all of it is alight.
    pub fn burning_time(self) -> f32 {
        match self {
            PieceKind::Gate => 110.0,
            PieceKind::Tower => 150.0,
            PieceKind::Keep => 300.0,
            PieceKind::Building(b) => b.make().burns,
            _ => 70.0,
        }
    }
}

/// Something that can be brought down as a whole.
#[derive(Clone, Debug)]
pub struct Piece {
    pub kind: PieceKind,
    /// The storey it belongs to, 0 for the outermost.
    pub tier: u8,
    /// Away from the storey.
    pub facing: Facing,
    pub cells: Rect,
    /// Metres of the wall it is part of.
    pub wall: f32,
    pub hp: f32,
    pub max_hp: f32,
    /// Of a wall's parapet, 1 whole and 0 gone.
    pub parapet: f32,
    /// How much of it is alight, 0..1, and how much has burnt.
    pub fire: f32,
    pub burnt: f32,
    /// How hot its ruin still is, 1 when it has just burnt down.
    pub embers: f32,
    /// It gives way: the tick at which it has come down.
    pub lands_at: Option<u64>,
    /// Its own garrison set it on fire, and lets it burn.
    pub given_up: bool,
    /// Whose gate it is. Others pass once it is broken or open.
    pub holder: u8,
    /// The tick until which it stands open for its holder's men.
    pub open_until: u64,
    /// How far the enemy inside has got with taking it, 0..1.
    pub taken: f32,
}

/// Ticks between the moment at which something so high starts to fall and the one
/// at which it has come down. As long as `debris.rs` takes to show it.
pub fn falls_for(high: f32) -> u64 {
    ((0.35 + (high / 3.04).sqrt()) / crate::DT) as u64
}

impl Piece {
    pub(super) fn new(kind: PieceKind, tier: u8, facing: Facing, cells: Rect, wall: f32, holder: u8) -> Piece {
        let max_hp = kind.strength(wall);
        Piece {
            kind,
            tier,
            facing,
            cells,
            wall,
            hp: max_hp,
            max_hp,
            parapet: f32::from(matches!(kind, PieceKind::Wall | PieceKind::Flank)),
            fire: 0.0,
            burnt: 0.0,
            embers: 0.0,
            lands_at: None,
            given_up: false,
            holder,
            open_until: 0,
            taken: 0.0,
        }
    }
    pub fn building(&self) -> Option<Building> {
        self.kind.building()
    }
    /// It has neither been shot to pieces nor burnt down.
    pub fn stands(&self) -> bool {
        self.hp > 0.0 && (self.burnt < 1.0 || matches!(self.kind, PieceKind::Wall | PieceKind::Flank | PieceKind::Corner))
    }
    /// Whether it still holds together at this tick, though it may be giving way.
    pub fn holds(&self, high: f32, tick: u64) -> bool {
        self.stands() || self.lands_at.is_some_and(|t| t > tick + falls_for(high))
    }
    /// Too hot to go near, let alone through.
    pub fn ablaze(&self) -> bool {
        self.fire > 0.3 && self.stands() && matches!(self.kind, PieceKind::Gate | PieceKind::Tower | PieceKind::Barricade)
    }
    /// A ruin too hot to step into.
    pub fn glows(&self) -> bool {
        self.embers > 0.4
    }
    pub fn alight(&self) -> bool {
        self.fire > 0.0
    }
    pub fn centre(&self) -> Vec2 {
        self.cells.centre()
    }
    pub fn has_parapet(&self) -> bool {
        matches!(self.kind, PieceKind::Wall | PieceKind::Flank)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ladder {
    pub cell: (usize, usize),
    pub side: u8,
    /// The tick at which it stands.
    pub ready: u64,
}

/// One storey as it lies on the grid.
#[derive(Clone, Copy, Debug)]
pub struct Storey {
    /// The wall's face included.
    pub cells: Rect,
    pub wall: f32,
    /// How high its ground lies.
    pub height: f32,
}

impl Storey {
    /// The level ground within the wall's face.
    pub fn ground(&self) -> Rect {
        self.cells.grown(-1)
    }
}

/// A stretch of wall for men to stand behind.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Post {
    pub tier: u8,
    pub facing: Facing,
    /// Where the middle of the front rank stands.
    pub at: Vec2,
    pub length: f32,
    /// It looks down on a gate's ramp.
    pub gate: Option<u16>,
}

const NONE: u16 = u16::MAX;

/// A castle as it stands during a battle.
#[derive(Clone, Debug)]
pub struct Castle {
    /// Who had it at the start.
    pub side: u8,
    pub storeys: Vec<Storey>,
    pub pieces: Vec<Piece>,
    pub ladders: Vec<Ladder>,
    /// The castle, its ramps and what is right around it.
    pub area: Rect,
    /// Counts up whenever ways open or close.
    pub version: u32,
    /// Fire has shut or opened ways since `version` last counted up.
    pub(crate) ways_changed: bool,
    /// Heat and smoke of what burns.
    pub air: Air,
    pub(super) cols: usize,
    great: bool,
    /// Per cell of the map: the piece there, or behind whose parapet it lies.
    piece: Vec<u16>,
    /// Per cell: 0 outside, 1 for the lowest storey and so on.
    level: Vec<u8>,
}

impl Castle {
    #[inline]
    pub fn piece_at(&self, cx: usize, cy: usize) -> Option<u16> {
        self.piece.get(cy * self.cols + cx).copied().filter(|&i| i != NONE)
    }
    /// The storey of a cell, 0 outside the castle.
    pub fn level(&self, cx: usize, cy: usize) -> u8 {
        self.level[cy * self.cols + cx]
    }
    pub fn top(&self) -> &Storey {
        self.storeys.last().expect("a castle has a storey")
    }
    pub fn keep(&self) -> &Piece {
        self.pieces.iter().find(|p| p.kind == PieceKind::Keep).expect("a castle has a keep")
    }
    /// Five storeys rather than three.
    /// How high a piece stands above its storey.
    pub fn height_of(&self, p: &Piece) -> f32 {
        match p.kind {
            PieceKind::Keep => KEEP_HEIGHTS[usize::from(self.keep_is_great())],
            PieceKind::Tower => 10.0,
            PieceKind::Gate => 9.0,
            PieceKind::Building(b) => b.make().high,
            _ => PARAPET_HEIGHT,
        }
    }

    pub fn keep_is_great(&self) -> bool {
        self.great
    }
    pub fn ladder_at(&self, cx: usize, cy: usize, tick: u64) -> bool {
        self.ladders.iter().any(|l| l.cell == (cx, cy) && l.ready <= tick)
    }
    pub(super) fn has_ladder(&self, cx: usize, cy: usize) -> bool {
        self.ladders.iter().any(|l| l.cell == (cx, cy))
    }
    /// Whether men of this side can go through a gate, without counting on its
    /// being open for the other side's.
    pub fn lets_through(&self, gate: u16, side: u8) -> bool {
        let g = &self.pieces[gate as usize];
        !g.stands() || g.holder == side && !g.ablaze()
    }

    /// Stretches of wall a company can man, storey by storey from the outside.
    /// Broken walls are left out.
    pub fn posts(&self) -> Vec<Post> {
        let mut out = Vec::new();
        for (tier, s) in self.storeys.iter().enumerate() {
            let g = s.ground();
            for facing in Facing::ALL {
                let (from, to) = if facing.is_along_x() { (g.x0, g.x1) } else { (g.y0, g.y1) };
                let front = match facing {
                    Facing::North => s.cells.y1 - 1,
                    Facing::South => s.cells.y0,
                    Facing::East => s.cells.x1 - 1,
                    Facing::West => s.cells.x0,
                };
                let piece = |c: usize| {
                    let (x, y) = if facing.is_along_x() { (c, front) } else { (front, c) };
                    self.piece_at(x, y).map(|i| (i, &self.pieces[i as usize]))
                };
                // Runs of cells up to about 36 m, gates by themselves.
                let mut start = from;
                while start < to {
                    let Some((i, p)) = piece(start) else {
                        start += 1;
                        continue;
                    };
                    let gate = p.kind == PieceKind::Gate;
                    let same =
                        |c: usize| piece(c).is_some_and(|(j, q)| if gate { j == i } else { q.kind != PieceKind::Gate && q.stands() });
                    let mut end = start;
                    while end < to && same(end) {
                        end += 1;
                    }
                    if end == start {
                        start += 1;
                        continue;
                    }
                    let parts = ((end - start) as f32 / 9.0).ceil().max(1.0) as usize;
                    for k in 0..parts {
                        let a = start + (end - start) * k / parts;
                        let b = start + (end - start) * (k + 1) / parts;
                        let mid = (a + b) as f32 * 0.5 * CASTLE_CELL;
                        let line = match facing {
                            Facing::North | Facing::East => front as f32 * CASTLE_CELL - 1.0,
                            _ => (front + 1) as f32 * CASTLE_CELL + 1.0,
                        };
                        let at = if facing.is_along_x() { Vec2::new(mid, line) } else { Vec2::new(line, mid) };
                        out.push(Post { tier: tier as u8, facing, at, length: (b - a) as f32 * CASTLE_CELL, gate: gate.then_some(i) });
                    }
                    start = end;
                }
            }
        }
        out
    }

    pub(crate) fn hash(&self, mut write: impl FnMut(f32)) {
        for p in &self.pieces {
            for v in [p.hp.min(1e9), p.parapet, p.fire, p.burnt, p.taken, p.holder as f32] {
                write(v);
            }
            // Not in older replays.
            if p.embers > 0.0 || p.given_up {
                write(p.embers + f32::from(p.given_up) * 2.0);
            }
            if let Some(t) = p.lands_at {
                write(t as f32);
            }
        }
        write(self.ladders.len() as f32);
    }
}

/// Who wants to get somewhere.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Walker {
    pub side: u8,
    /// Neither on a horse nor with an engine on wheels: he can climb.
    pub foot: bool,
}

/// What it takes to get onto a cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Open,
    /// Hand over hand up a wall's face.
    Climb,
    Shut,
}

impl Terrain {
    pub fn step_onto(&self, cx: usize, cy: usize, w: Walker) -> Step {
        let open = |yes: bool| if yes { Step::Open } else { Step::Shut };
        // Neither horses nor powder go near a fire.
        if !w.foot && self.castle.as_ref().is_some_and(|c| c.air.heat_cell(cx, cy) > TOO_HOT) {
            return Step::Shut;
        }
        match self.work_cell(cx, cy) {
            Work::House | Work::Keep => Step::Shut,
            Work::Palisade | Work::Tower => {
                let ablaze = self.castle.as_ref().is_some_and(|c| c.piece_at(cx, cy).is_some_and(|p| c.pieces[p as usize].ablaze()));
                open(!ablaze && (w.foot || self.work_cell(cx, cy) == Work::Tower))
            }
            Work::Ruin => open(!self.castle.as_ref().is_some_and(|c| c.piece_at(cx, cy).is_some_and(|p| c.pieces[p as usize].glows()))),
            Work::Face if w.foot => Step::Climb,
            Work::Face => Step::Shut,
            Work::Gate => {
                let castle = self.castle.as_ref();
                open(castle.is_none_or(|c| c.piece_at(cx, cy).is_none_or(|p| c.lets_through(p, w.side))))
            }
            _ => open(self.kind_cell(cx, cy).passable()),
        }
    }

    /// The step onto the ground at `p`. An enemy's gate that happens to be open
    /// at this `tick` counts as open.
    pub(crate) fn step_at(&self, p: Vec2, w: Walker, tick: u64) -> Step {
        let Some((cx, cy)) = self.cell_of(p) else { return Step::Shut };
        match self.step_onto(cx, cy, w) {
            Step::Shut if self.work_cell(cx, cy) == Work::Gate => {
                let ajar = self.castle.as_ref().and_then(|c| c.piece_at(cx, cy).map(|i| c.pieces[i as usize].open_until > tick));
                if ajar == Some(true) {
                    Step::Open
                } else {
                    Step::Shut
                }
            }
            step => step,
        }
    }

    /// How far one gets on foot on the straight way from `from` to `to` without
    /// climbing; with `climbs`, faces are no hindrance.
    pub(crate) fn straight_way(&self, from: Vec2, to: Vec2, w: Walker, climbs: bool, tick: u64) -> Vec2 {
        let n = (from.distance(to) / 1.5).ceil().max(1.0) as usize;
        let mut last = from;
        for i in 1..=n {
            let p = from.lerp(to, i as f32 / n as f32);
            match self.step_at(p, w, tick) {
                Step::Open => {}
                Step::Climb if climbs => {}
                _ => return last,
            }
            last = p;
        }
        to
    }

    /// Whether a point is on a wall's face, and how many metres above its foot.
    pub fn climbed(&self, p: Vec2) -> Option<f32> {
        if self.castle.is_none() || self.work_at(p) != Work::Face {
            return None;
        }
        let (cx, cy) = self.cell_of(p)?;
        Some((self.height_at(p) - self.face_span(cx, cy).0).max(0.0))
    }

    /// The lowest and the highest corner of a cell.
    pub(super) fn face_span(&self, cx: usize, cy: usize) -> (f32, f32) {
        let h = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(x, y)| self.vertex_h(cx + x, cy + y));
        (h.iter().copied().fold(f32::MAX, f32::min), h.iter().copied().fold(f32::MIN, f32::max))
    }

    /// The foot of the wall below a point on its face.
    pub(crate) fn foot_below(&self, p: Vec2) -> Vec2 {
        let mut q = p;
        for _ in 0..16 {
            if self.work_at(q) != Work::Face {
                break;
            }
            q -= self.slope_of_cell(q).normalize_or(Vec2::Y) * 0.5;
        }
        q
    }

    /// The gradient of the cell alone, which its neighbours don't soften.
    pub fn slope_of_cell(&self, p: Vec2) -> Vec2 {
        let Some((cx, cy)) = self.cell_of(p) else { return Vec2::ZERO };
        let f = p / self.cell - Vec2::new(cx as f32, cy as f32);
        let h = |x: usize, y: usize| self.vertex_h(cx + x, cy + y);
        Vec2::new(
            (h(1, 0) - h(0, 0)) * (1.0 - f.y) + (h(1, 1) - h(0, 1)) * f.y,
            (h(0, 1) - h(0, 0)) * (1.0 - f.x) + (h(1, 1) - h(1, 0)) * f.x,
        ) / self.cell
    }

    /// The storey at a point, 0 outside a castle.
    pub fn level_at(&self, p: Vec2) -> u8 {
        match (&self.castle, self.cell_of(p)) {
            (Some(c), Some((x, y))) => c.level(x, y),
            _ => 0,
        }
    }

    /// What of the castle is at a point.
    pub fn piece_at(&self, p: Vec2) -> Option<u16> {
        let (cx, cy) = self.cell_of(p)?;
        self.castle.as_ref()?.piece_at(cx, cy)
    }

    /// Turns the cells of a piece that fell into what is left of it.
    pub(crate) fn bring_down(&mut self, piece: u16) {
        let Some(castle) = &mut self.castle else { return };
        castle.version += 1;
        let p = &castle.pieces[piece as usize];
        let kind = p.kind;
        for (x, y) in p.cells.cells() {
            let i = y * self.cols + x;
            self.works[i] = match kind {
                PieceKind::Wall => Work::Rubble,
                PieceKind::Gate => Work::Gate,
                PieceKind::Keep => Work::Keep,
                PieceKind::Flank | PieceKind::Corner => self.works[i],
                PieceKind::Tower | PieceKind::Barricade => Work::Bailey,
                PieceKind::Building(_) => Work::Ruin,
            };
        }
        let cells = p.cells;
        castle.ladders.retain(|l| !cells.has(l.cell.0, l.cell.1));
    }
}

/// The heights of a castle over `ground`, its works and its state, written into
/// the layers of a map.
pub(super) struct Layout {
    pub castle: Castle,
    pub ground: f32,
    /// Per corner of the grid: its height, where the castle sets it.
    pub heights: Vec<Option<f32>>,
    pub works: Vec<(usize, Work)>,
}

pub(super) fn lay_out(def: &CastleDef, cols: usize, rows: usize, cell: f32, ground: f32) -> Layout {
    let mut heights: Vec<Option<f32>> = vec![None; (cols + 1) * (rows + 1)];
    let mut work = vec![Work::None; cols * rows];
    let mut piece = vec![NONE; cols * rows];
    let mut level = vec![0u8; cols * rows];
    let mut pieces: Vec<Piece> = Vec::new();
    let mut storeys: Vec<Storey> = Vec::new();
    let side = u8::from(def.centre().y > rows as f32 * cell * 0.5);
    let outer = Rect::of(&def.tiers[0], cell);
    // Level ground all round, wide enough for the ramps.
    let ramp = (def.tiers[0].wall / RAMP_FALL) as usize;
    let apron = outer.grown((APRON + ramp) as isize);
    for y in apron.y0..=apron.y1.min(rows) {
        for x in apron.x0..=apron.x1.min(cols) {
            heights[y * (cols + 1) + x] = Some(ground);
        }
    }
    let mut below = ground;
    for (ti, t) in def.tiers.iter().enumerate() {
        let r = Rect::of(t, cell);
        let height = below + t.wall;
        let tier = ti as u8;
        for y in r.y0 + 1..r.y1 {
            for x in r.x0 + 1..r.x1 {
                heights[y * (cols + 1) + x] = Some(height);
            }
        }
        for (x, y) in r.cells() {
            let i = y * cols + x;
            let inner = r.grown(-1);
            let on_rampart = inner.has(x, y) && !inner.grown(-1).has(x, y);
            work[i] = if !inner.has(x, y) {
                Work::Face
            } else if on_rampart {
                Work::Rampart
            } else {
                Work::Bailey
            };
            level[i] = if inner.has(x, y) { tier + 1 } else { tier };
        }
        let mut add = |kind: PieceKind, facing: Facing, cells: Rect, piece: &mut Vec<u16>| {
            for (x, y) in cells.cells() {
                piece[y * cols + x] = pieces.len() as u16;
            }
            pieces.push(Piece::new(kind, tier, facing, cells, t.wall, side));
        };
        for facing in Facing::ALL {
            let along_x = facing.is_along_x();
            let (from, to) = if along_x { (r.x0 + 1, r.x1 - 1) } else { (r.y0 + 1, r.y1 - 1) };
            let front = match facing {
                Facing::North => r.y1 - 1,
                Facing::South => r.y0,
                Facing::East => r.x1 - 1,
                Facing::West => r.x0,
            };
            // Cells `a..b` along the face, `out` cells before it.
            let strip = |a: usize, b: usize, out: isize| {
                let f = match facing {
                    Facing::North | Facing::East => front.saturating_add_signed(out),
                    _ => front.saturating_add_signed(-out),
                };
                if along_x {
                    Rect { x0: a, y0: f, x1: b, y1: f + 1 }
                } else {
                    Rect { x0: f, y0: a, x1: f + 1, y1: b }
                }
            };
            let gates: Vec<usize> = t.gates.iter().filter(|g| g.side == facing).map(|g| gate_column(g, cell)).collect();
            for &c in &gates {
                add(PieceKind::Gate, facing, strip(c, c + 2, 0), &mut piece);
                add(PieceKind::Flank, facing, strip(c - 1, c, 0), &mut piece);
                add(PieceKind::Flank, facing, strip(c + 2, c + 3, 0), &mut piece);
                for (x, y) in strip(c, c + 2, 0).cells() {
                    work[y * cols + x] = Work::Gate;
                    level[y * cols + x] = tier + 1;
                }
                let run = (t.wall / RAMP_FALL) as usize;
                for k in 0..=run {
                    // The line of corners `k` cells before the gate.
                    let line = match facing {
                        Facing::North | Facing::East => front + 1 + k,
                        _ => front - k,
                    };
                    for a in c..=c + 2 {
                        let (x, y) = if along_x { (a, line) } else { (line, a) };
                        heights[y * (cols + 1) + x] = Some(height - RAMP_FALL * k as f32);
                    }
                    if k > 0 {
                        for (x, y) in strip(c, c + 2, k as isize).cells() {
                            work[y * cols + x] = Work::Ramp;
                        }
                        // Its sides are as steep as they are high.
                        let steep = if k < run { Work::Face } else { Work::Ramp };
                        for b in [c - 1, c + 2] {
                            for (x, y) in strip(b, b + 1, k as isize).cells() {
                                work[y * cols + x] = steep;
                            }
                        }
                    }
                }
            }
            let taken = |c: usize| gates.iter().any(|&g| (g - 1..g + 3).contains(&c));
            let mut a = from;
            while a < to {
                if taken(a) {
                    a += 1;
                    continue;
                }
                let run = (a..to).take_while(|&c| !taken(c)).count();
                // Threes, and a rest that isn't a single cell if it can be helped.
                let n = if run == 4 { 2 } else { run.min(3) };
                add(PieceKind::Wall, facing, strip(a, a + n, 0), &mut piece);
                a += n;
            }
            // Whoever stands behind a wall is covered by its parapet.
            for c in from..to {
                let (Some((x, y)), Some((u, v))) = (strip(c, c + 1, 0).cells().next(), strip(c, c + 1, -1).cells().next()) else {
                    continue;
                };
                piece[v * cols + u] = piece[y * cols + x];
            }
        }
        for corner in Corner::ALL {
            let (e, n) = (corner.east(), corner.north());
            let facing = if n { Facing::North } else { Facing::South };
            let at = |out: usize, size: usize| {
                let (x, y) = (if e { r.x1 - out - size } else { r.x0 + out }, if n { r.y1 - out - size } else { r.y0 + out });
                Rect { x0: x, y0: y, x1: x + size, y1: y + size }
            };
            add(PieceKind::Corner, facing, at(0, 1), &mut piece);
            if t.towers.contains(&corner) {
                add(PieceKind::Tower, facing, at(1, 2), &mut piece);
                for (x, y) in at(1, 2).cells() {
                    work[y * cols + x] = Work::Tower;
                }
            }
        }
        if ti + 1 == def.tiers.len() {
            let k = keep_rect(&def.keep, cell);
            add(PieceKind::Keep, if side == 1 { Facing::South } else { Facing::North }, k, &mut piece);
            for (x, y) in k.cells() {
                work[y * cols + x] = Work::Keep;
            }
        }
        storeys.push(Storey { cells: r, wall: t.wall, height });
        below = height;
    }
    for line in &def.barricades {
        for (a, b) in line.iter().zip(line.iter().skip(1)) {
            let (a, b) = (Vec2::from(*a) / cell, Vec2::from(*b) / cell);
            let along_x = (b - a).x.abs() >= (b - a).y.abs();
            let (lo, hi) = (a.min(b), a.max(b));
            let mut cells: Vec<(usize, usize)> = if along_x {
                (lo.x as usize..(hi.x.ceil() as usize)).map(|x| (x, lo.y as usize)).collect()
            } else {
                (lo.y as usize..(hi.y.ceil() as usize)).map(|y| (lo.x as usize, y)).collect()
            };
            cells.retain(|&(x, y)| x < cols && y < rows && work[y * cols + x] == Work::Bailey);
            let facing = match (along_x, side) {
                (true, 1) => Facing::South,
                (true, _) => Facing::North,
                (false, _) => Facing::East,
            };
            for part in cells.chunks(3) {
                let ((x0, y0), (x1, y1)) = (part[0], part[part.len() - 1]);
                if x1 - x0 + y1 - y0 + 1 != part.len() {
                    continue;
                }
                let tier = level[y0 * cols + x0].saturating_sub(1);
                for &(x, y) in part {
                    piece[y * cols + x] = pieces.len() as u16;
                    work[y * cols + x] = Work::Palisade;
                }
                pieces.push(Piece::new(PieceKind::Barricade, tier, facing, Rect { x0, y0, x1: x1 + 1, y1: y1 + 1 }, 0.0, side));
            }
        }
    }
    // Last, so that the numbers of all other pieces don't depend on them.
    for b in &def.buildings {
        let (cells, kind) = (b.rect(cell), PieceKind::Building(b.kind));
        let tier = level[cells.y0 * cols + cells.x0].saturating_sub(1);
        for (x, y) in cells.cells() {
            piece[y * cols + x] = pieces.len() as u16;
            work[y * cols + x] = Work::House;
        }
        pieces.push(Piece::new(kind, tier, b.facing, cells, 0.0, side));
    }
    let around = outer.grown((ramp + REACH) as isize);
    let area = Rect { x1: around.x1.min(cols), y1: around.y1.min(rows), ..around };
    let works = work.into_iter().enumerate().filter(|(_, w)| *w != Work::None).collect();
    let castle = Castle {
        side,
        storeys,
        pieces,
        ladders: Vec::new(),
        area,
        version: 0,
        ways_changed: false,
        air: Air::default(),
        cols,
        great: def.keep.storeys > 3,
        piece,
        level,
    };
    Layout { castle, ground, heights, works }
}
