//! Castles: how the AI takes them and holds them. It replaces all other layers,
//! which know of nothing but open fields.
//!
//! The attacker breaks or burns a way into one storey after the other, and sends
//! his men through it, or over the walls if there is none. The defender mans
//! the walls that are threatened, sends his swordsmen where the enemy gets in,
//! and gives up a storey once it is lost.
//!
//! Both send nobody into a fire, and use it: archers and mangonels burn the
//! buildings among which the enemy stands, and a garrison that falls back leaves
//! its own in flames.
use super::*;
use crate::view::Known;

#[derive(Clone, Default)]
pub(super) struct Siege {
    /// The attacker's foot has been sent in.
    assault: bool,
    /// The storey the defender holds, 0 for the lowest.
    hold: usize,
    /// Since when that storey has looked lost.
    losing_since: Option<u64>,
    /// Whom the attacker has sent where, so that they don't change their minds.
    way: BTreeMap<UnitId, (usize, u16)>,
    /// Who of the garrison sets what on fire before he falls back, and until when.
    torches: BTreeMap<UnitId, (u16, u64)>,
}

/// Seconds after which the attacker waits no longer for a breach.
const PATIENCE_S: f32 = 330.0;
/// Ways into the lowest storey that he wants before he sends anybody.
const WAYS: usize = 3;
/// Men who make a foothold on a storey.
const FOOTHOLD: u32 = 70;
/// Metres before the gate where the foot waits for the guns.
const STAGING: f32 = 185.0;
/// How near an enemy on the same storey is a target.
const NEAR: f32 = 55.0;
/// Enemies around a building that make it worth burning, and how near they are.
const SHELTERED: u32 = 25;
const BESIDE: f32 = 18.0;
/// Seconds that a garrison takes to burn what it leaves behind.
const TORCHING_S: u64 = 25;

/// What a unit is good for in a siege.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Use {
    Engine(EngineKind),
    Archers,
    Gunners,
    Foot,
    Horse,
    General,
}

fn use_of(b: &Battle, u: &Unit) -> Use {
    let def = b.def_of(u.id);
    match (&def.engine, &def.missile) {
        (Some(e), _) if u.engines.iter().any(|g| g.ammo > 0) => Use::Engine(e.kind),
        _ if u.is_general => Use::General,
        _ if def.class.is_cavalry() => Use::Horse,
        (_, Some(m)) if b.unit_ammo(u.id as usize) > u.alive => match m.kind {
            MissileKind::Arrow => Use::Archers,
            MissileKind::Bullet => Use::Gunners,
        },
        _ => Use::Foot,
    }
}

fn level(b: &Battle, p: Vec2) -> usize {
    b.terrain.level_at(p) as usize
}

fn go(unit: UnitId, dest: Vec2, facing: Vec2, files: Option<u32>, run: bool) -> (UnitId, Command) {
    (unit, Command::Move { unit, dest, facing: Some(facing), files, run })
}

/// Pieces of one kind on a storey.
fn pieces(c: &Castle, tier: usize, kind: PieceKind) -> impl Iterator<Item = (u16, &Piece)> {
    c.pieces.iter().enumerate().filter(move |(_, p)| p.tier as usize == tier && p.kind == kind).map(|(i, p)| (i as u16, p))
}

/// Whether men of `side` can walk through here.
fn is_open(c: &Castle, i: u16, p: &Piece, side: u8) -> bool {
    match p.kind {
        PieceKind::Gate => c.lets_through(i, side),
        PieceKind::Wall => !p.stands(),
        _ => false,
    }
}

impl AiCommander {
    pub(super) fn siege_layer(&mut self, b: &Battle, view: &SideView, out: &mut Vec<(UnitId, Command)>) {
        let Some(castle) = &b.terrain.castle else { return };
        if castle.side == self.side {
            self.hold_castle(b, castle, view, out);
        } else {
            self.storm_castle(b, castle, view, out);
        }
        self.siege_rally(b, out);
        // Nobody is sent to stand in a fire.
        for (_, cmd) in out.iter_mut() {
            if let Command::Move { dest, .. } = cmd {
                *dest = b.terrain.cool_place(*dest);
            }
        }
    }

    /// Whether fire would catch at all, and he is clever enough to think of it.
    fn may_burn(&self, b: &Battle) -> bool {
        b.defs.rules.fire_heat > 0.0 && b.setup.weather != Weather::Rain && self.cfg.difficulty != Difficulty::Easy && !ablated("burning")
    }

    /// The building that is best burnt from `at`: the enemy stands beside it, and
    /// none of ours.
    fn worth_burning(&self, b: &Battle, c: &Castle, view: &SideView, u: &Unit, reach: (f32, f32)) -> Option<u16> {
        if !self.may_burn(b) {
            return None;
        }
        let mut best: Option<(f32, u16)> = None;
        for (i, p) in c.pieces.iter().enumerate().filter(|(_, p)| p.stands() && p.fire < 0.35) {
            let Some(kind) = p.building() else { continue };
            let at = p.centre();
            if !(reach.0..reach.1 * 0.9).contains(&at.distance(u.centroid)) {
                continue;
            }
            // Powder takes everybody around with it.
            let beside = if kind == Building::Powder { 1.5 * BESIDE } else { BESIDE };
            let storey = p.tier as usize + 1;
            let foes = view.enemies.iter().filter(|e| e.visible && level(b, e.pos) == storey && p.cells.distance(e.pos) < beside);
            let foes: u32 = foes.map(|e| e.alive).sum();
            let ours = b.units.iter().any(|v| v.side == self.side && v.alive > 0 && p.cells.distance(v.centroid) < beside + 12.0);
            if foes < SHELTERED || ours {
                continue;
            }
            // He finishes what he has begun.
            let begun = matches!(u.order, Order::Assault { piece, .. } if piece as usize == i);
            let worth =
                foes as f32 * kind.make().catches * if kind == Building::Powder { 12.0 } else { 1.0 } * if begun { 2.0 } else { 1.0 };
            if best.is_none_or(|b| worth > b.0) {
                best = Some((worth, i as u16));
            }
        }
        best.map(|b| b.1)
    }

    /// The nearest building in reach on a storey that the garrison has given up.
    fn left_behind(&self, b: &Battle, c: &Castle, u: &Unit, reach: f32) -> Option<u16> {
        if !self.may_burn(b) {
            return None;
        }
        let lost = c.pieces.iter().enumerate().filter(|(_, p)| (p.tier as usize) < self.siege.hold && p.stands() && p.fire < 0.12);
        let lost = lost.filter(|(_, p)| p.building().is_some()).map(|(i, p)| (p.centre().distance(u.centroid), i as u16));
        lost.filter(|(d, _)| *d < reach * 0.9).min_by(|x, y| x.0.total_cmp(&y.0)).map(|l| l.1)
    }

    /// Who burns what on a storey that is being given up.
    fn leave_ashes(&mut self, b: &Battle, c: &Castle, view: &SideView, units: &[(&Unit, Use)], storey: usize) {
        if !self.may_burn(b) {
            return;
        }
        // Mostly archers and gunners: the others are in the fight that is being lost.
        let hands = units.iter().filter(|(u, k)| matches!(k, Use::Foot | Use::Archers | Use::Gunners) && !u.in_melee);
        let mut free: Vec<&Unit> = hands.filter(|(u, _)| level(b, u.centroid) == storey + 1).map(|u| u.0).collect();
        free.retain(|u| self.foe_at_hand(b, view, u, 15.0).is_none());
        let keep = c.keep().centre();
        for (i, p) in c.pieces.iter().enumerate().filter(|(_, p)| p.tier as usize == storey && p.stands() && !p.alight()) {
            if p.building().is_none() || p.building() == Some(Building::Powder) || self.siege.torches.len() >= 2 {
                continue;
            }
            // Not if the wind carries it to where he goes.
            let next = &c.storeys[storey + 1].cells;
            if next.distance(p.centre()) < 16.0 && b.wind.dot(keep - p.centre()) > 0.0 {
                continue;
            }
            let near = (0..free.len()).min_by(|&x, &y| p.cells.distance(free[x].centroid).total_cmp(&p.cells.distance(free[y].centroid)));
            let Some(k) = near.filter(|&k| p.cells.distance(free[k].centroid) < 70.0) else { continue };
            let u = free.swap_remove(k);
            self.siege.torches.insert(u.id, (i as u16, b.tick + TORCHING_S * TICK_HZ as u64));
        }
        if !self.siege.torches.is_empty() {
            self.note(format!("[{:.0}s] Leave them nothing but ashes!", b.time_s()));
        }
    }

    fn siege_rally(&self, b: &Battle, out: &mut Vec<(UnitId, Command)>) {
        let Some(g) = b.general_unit(self.side).filter(|g| g.is_active() && g.rally_cooldown <= 0.0) else { return };
        let shaken = |u: &&Unit| {
            u.side == self.side
                && matches!(u.morale_state, MoraleState::Wavering | MoraleState::Routing)
                && u.centroid.distance(g.centroid) < 90.0
        };
        if b.units.iter().filter(shaken).count() >= 2 {
            out.push((g.id, Command::Rally { unit: g.id }));
        }
    }

    /// The nearest enemy in sight on the same ground.
    fn foe_at_hand<'a>(&self, b: &Battle, view: &'a SideView, u: &Unit, reach: f32) -> Option<&'a Known> {
        let here = level(b, u.centroid);
        let near = view.enemies.iter().filter(|e| e.visible && !e.routing && level(b, e.pos) == here);
        let near = near.map(|e| (e.pos.distance(u.centroid) - e.radius, e)).filter(|(d, _)| *d < reach);
        near.min_by(|a, b| a.0.total_cmp(&b.0)).map(|n| n.1)
    }

    fn storm_castle(&mut self, b: &Battle, c: &Castle, view: &SideView, out: &mut Vec<(UnitId, Command)>) {
        let storeys = c.storeys.len();
        let units: Vec<(&Unit, Use)> = b.units.iter().filter(|u| u.side == self.side && u.is_active()).map(|u| (u, use_of(b, u))).collect();
        let men_at = |l: usize| units.iter().filter(|(u, _)| level(b, u.centroid) >= l).map(|(u, _)| u.alive).sum::<u32>();
        // The storey to get into next.
        let goal = (0..storeys).take_while(|&t| men_at(t + 1) >= FOOTHOLD).count();
        let from = if goal == 0 {
            self.own_centre(b)
        } else {
            let inside: Vec<Vec2> = units.iter().map(|(u, _)| u.centroid).filter(|&p| level(b, p) >= goal).collect();
            inside.iter().sum::<Vec2>() / inside.len().max(1) as f32
        };
        // Where to get into a storey: the gate closest to us, and the walls beside it.
        let gate_of = |t: usize, from: Vec2| {
            pieces(c, t, PieceKind::Gate).min_by(|x, y| x.1.centre().distance(from).total_cmp(&y.1.centre().distance(from)))
        };
        let walls_of = |t: usize, gate: &Piece| {
            let mut walls: Vec<(u16, &Piece)> = pieces(c, t, PieceKind::Wall).filter(|(_, p)| p.facing == gate.facing).collect();
            walls.sort_by(|x, y| x.1.centre().distance(gate.centre()).total_cmp(&y.1.centre().distance(gate.centre())));
            walls
        };
        let side = self.side;
        let ways = |t: usize| -> Vec<(u16, &Piece)> {
            let gates = pieces(c, t, PieceKind::Gate).chain(pieces(c, t, PieceKind::Wall));
            gates.filter(|(i, p)| is_open(c, *i, p, side)).collect()
        };
        let Some((_, front)) = gate_of(0, from) else { return };
        let (gate_at, outward) = (front.centre(), front.facing.dir());
        let aside = Vec2::new(-outward.y, outward.x);

        let engines = units.iter().any(|(_, k)| matches!(k, Use::Engine(_)));
        let patience = if engines { PATIENCE_S } else { 60.0 };
        if !self.siege.assault && (ways(0).len() >= WAYS || goal > 0 || b.time_s() > patience) {
            self.siege.assault = true;
            self.note(format!("[{:.0}s] Into the castle!", b.time_s()));
        }

        // Guns break the wall beside the gate, on the lowest storey that has no
        // breach; mangonels burn the gate, then the towers.
        let closed =
            (goal..storeys).find(|&t| pieces(c, t, PieceKind::Wall).filter(|(_, p)| !p.stands()).count() < if t == 0 { 2 } else { 1 });
        let shut = (goal..storeys).find(|&t| ways(t).is_empty());
        for (u, _) in units.iter().filter(|(_, k)| matches!(k, Use::Engine(_))) {
            let kind = use_of(b, u);
            let target = if kind == Use::Engine(EngineKind::Cannon) {
                closed.and_then(|t| gate_of(t, from).and_then(|(_, g)| walls_of(t, g).into_iter().find(|(_, p)| p.stands()))).map(|w| w.0)
            } else {
                let gate = shut.and_then(|t| gate_of(t, from)).filter(|(_, g)| g.fire < 0.6).map(|g| g.0);
                let tower = || {
                    let towers = (goal..storeys).flat_map(|t| pieces(c, t, PieceKind::Tower)).filter(|(_, p)| p.stands() && p.fire < 0.6);
                    towers.min_by(|x, y| x.1.centre().distance(u.centroid).total_cmp(&y.1.centre().distance(u.centroid))).map(|t| t.0)
                };
                let reach = b.def_of(u.id).engine.as_ref().map_or((0.0, 0.0), |e| (e.min_range, e.range));
                gate.or_else(|| self.worth_burning(b, c, view, u, reach)).or_else(tower)
            };
            match target {
                Some(piece) => out.push((u.id, Command::Assault { unit: u.id, piece, run: false })),
                None if matches!(u.order, Order::Assault { .. }) => out.push((u.id, Command::Halt { unit: u.id })),
                None => {}
            }
        }

        // Archers and gunners before the front, and later within the walls.
        let shooters: Vec<&(&Unit, Use)> = units.iter().filter(|(_, k)| matches!(k, Use::Archers | Use::Gunners)).collect();
        let n = shooters.len() as f32;
        let mut lighting = false;
        for (k, (u, what)) in shooters.into_iter().enumerate() {
            if u.in_melee {
                continue;
            }
            let here = level(b, u.centroid);
            let gate = gate_of(goal.min(storeys - 1), from);
            let burnable = gate.filter(|(_, g)| g.stands() && g.holder != self.side && g.fire < 0.45 && goal == 0);
            if *what == Use::Archers && !lighting && self.siege.assault && b.setup.weather != Weather::Rain {
                if let Some((piece, _)) = burnable {
                    lighting = true;
                    out.push((u.id, Command::Assault { unit: u.id, piece, run: false }));
                    continue;
                }
            }
            if *what == Use::Archers && self.siege.assault {
                let reach = b.def_of(u.id).missile.as_ref().map_or(0.0, |m| m.range);
                if let Some(piece) = self.worth_burning(b, c, view, u, (0.0, reach)) {
                    out.push((u.id, Command::Assault { unit: u.id, piece, run: false }));
                    continue;
                }
            }
            if goal == 0 {
                // Out of reach of those on the walls, until the foot goes in.
                let far = match (self.siege.assault, *what) {
                    (false, _) => 150.0,
                    (_, Use::Gunners) => 62.0,
                    _ => 84.0,
                };
                let place = gate_at + outward * far + aside * ((k as f32 - (n - 1.0) * 0.5) * 40.0);
                out.push(go(u.id, Self::inside(b, place, 20.0), -outward, None, false));
            } else if here < goal && goal < storeys && !ways(goal - 1).is_empty() {
                // Up behind the foot, to where they see the next wall.
                let Some((_, g)) = gate else { continue };
                let (out_, side) = (g.facing.dir(), Vec2::new(-g.facing.dir().y, g.facing.dir().x));
                let place = g.centre() + out_ * 30.0 + side * ((k as f32 - (n - 1.0) * 0.5) * 30.0);
                let place = b.terrain.nearest_passable(place);
                if level(b, place) == goal {
                    out.push(go(u.id, place, -out_, Some(20), false));
                }
            }
        }

        // The foot, the horse once there is a way for them, and the general.
        let foot: Vec<&(&Unit, Use)> = units.iter().filter(|(_, k)| matches!(k, Use::Foot | Use::Horse)).collect();
        let mut rams = 0;
        let mut through: BTreeMap<u16, usize> = BTreeMap::new();
        let mut climbers: BTreeMap<usize, usize> = BTreeMap::new();
        for (k, (u, what)) in foot.iter().enumerate() {
            if u.in_melee {
                continue;
            }
            let here = level(b, u.centroid);
            if let Some(foe) = self.foe_at_hand(b, view, u, NEAR) {
                out.push((u.id, Command::Attack { unit: u.id, target: foe.id, run: true }));
                continue;
            }
            if !self.siege.assault {
                let row = (k / 5) as f32;
                let place = gate_at + outward * (STAGING + row * 28.0) + aside * (((k % 5) as f32 - 2.0) * 44.0);
                out.push(go(u.id, Self::inside(b, place, 20.0), -outward, None, false));
                continue;
            }
            if here >= storeys {
                // All that is left to do is to stay.
                let keep = c.keep();
                let place = keep.centre() + keep.facing.dir() * 18.0 + Vec2::X * ((k % 3) as f32 - 1.0) * 14.0;
                let place = b.terrain.nearest_passable(place);
                if level(b, place) == storeys && u.centroid.distance(place) > 25.0 {
                    out.push(go(u.id, place, keep.facing.dir(), Some(16), false));
                }
                continue;
            }
            if here > 0
                && men_at(here) < FOOTHOLD
                && b.units.iter().any(|v| v.side == self.side && v.alive > 0 && level(b, v.centroid) < here)
            {
                // Not alone.
                continue;
            }
            // Nobody gets through one that is still in flames.
            let mut open = ways(here);
            open.retain(|(_, p)| !b.terrain.is_deadly(p.centre()));
            // Two companies at a time have room in a gate or a breach.
            let room = |i: u16| *what == Use::Horse || through.get(&i).copied().unwrap_or(0) < 2;
            let nearest = open
                .iter()
                .filter(|(i, _)| room(*i))
                .min_by(|x, y| x.1.centre().distance(u.centroid).total_cmp(&y.1.centre().distance(u.centroid)));
            if let Some((i, p)) = nearest {
                *through.entry(*i).or_default() += 1;
                let inward = -p.facing.dir();
                let place = p.centre() + inward * 16.0;
                self.siege.way.remove(&u.id);
                let files = Some((u.alive / 6).clamp(6, 16));
                // Out of breath they would be cut down in the breach.
                let run = u.fatigue < 0.75 && p.centre().distance(u.centroid) < 70.0;
                out.push(go(u.id, b.terrain.nearest_passable(place), inward, files, run));
                continue;
            }
            if *what == Use::Horse {
                continue;
            }
            let Some((gate, g)) = gate_of(here, if here == goal { from } else { u.centroid }) else { continue };
            if let Some(&(tier, piece)) = self.siege.way.get(&u.id) {
                if tier == here && c.pieces[piece as usize].stands() {
                    rams += usize::from(piece == gate);
                    if !matches!(u.order, Order::Idle) {
                        *climbers.entry(here).or_default() += usize::from(piece != gate);
                        continue;
                    }
                }
            }
            // One company rams the gate; the others climb on both sides of it.
            let piece = if rams == 0 && g.stands() && g.fire < 0.3 && open.is_empty() {
                rams += 1;
                gate
            } else {
                let nth = climbers.entry(here).or_default();
                let walls = walls_of(here, g);
                let Some(&(piece, _)) = walls.get(*nth % walls.len().max(1)) else { continue };
                *nth += 1;
                piece
            };
            self.siege.way.insert(u.id, (here, piece));
            self.last.remove(&u.id);
            out.push((u.id, Command::Assault { unit: u.id, piece, run: false }));
        }
        for (u, _) in units.iter().filter(|(_, k)| *k == Use::General) {
            let place = gate_at + outward * if goal > 0 { 90.0 } else { STAGING - 25.0 };
            out.push(go(u.id, Self::inside(b, place, 20.0), -outward, None, false));
        }
    }

    fn hold_castle(&mut self, b: &Battle, c: &Castle, view: &SideView, out: &mut Vec<(UnitId, Command)>) {
        let storeys = c.storeys.len();
        let units: Vec<(&Unit, Use)> = b.units.iter().filter(|u| u.side == self.side && u.is_active()).map(|u| (u, use_of(b, u))).collect();
        let foes: Vec<&Known> = view.enemies.iter().filter(|e| e.visible && !e.routing).collect();
        // Give up a storey on which the enemy is the stronger.
        let hold = self.siege.hold;
        let theirs: u32 = foes.iter().filter(|e| level(b, e.pos) > hold).map(|e| e.alive).sum();
        let ours: u32 = units.iter().filter(|(u, _)| level(b, u.centroid) == hold + 1).map(|(u, _)| u.alive).sum();
        if hold + 1 < storeys && theirs >= FOOTHOLD && theirs * 10 > ours * 11 {
            if self.siege.losing_since.is_none() {
                self.leave_ashes(b, c, view, &units, hold);
            }
            let since = *self.siege.losing_since.get_or_insert(b.tick);
            if b.tick > since + 8 * TICK_HZ as u64 {
                self.siege.hold += 1;
                self.siege.losing_since = None;
                self.note(format!("[{:.0}s] Fall back to storey {}", b.time_s(), self.siege.hold + 1));
            }
        } else {
            self.siege.losing_since = None;
        }
        let hold = self.siege.hold;
        let mut torches = std::mem::take(&mut self.siege.torches);
        torches.retain(|u, (piece, until)| {
            let (u, p) = (&b.units[*u as usize], &c.pieces[*piece as usize]);
            b.tick < *until && u.is_active() && !u.in_melee && p.stands() && p.fire < 0.12 && self.foe_at_hand(b, view, u, 10.0).is_none()
        });
        self.siege.torches = torches;
        out.extend(self.siege.torches.iter().map(|(&unit, &(piece, _))| (unit, Command::Assault { unit, piece, run: true })));
        // Burning arrows from above, at where the enemy has got in.
        for (u, _) in units.iter().filter(|(u, k)| *k == Use::Archers && !u.in_melee && level(b, u.centroid) > hold) {
            let reach = b.def_of(u.id).missile.as_ref().map_or(0.0, |m| m.range);
            if let Some(piece) = self.worth_burning(b, c, view, u, (0.0, reach)).or_else(|| self.left_behind(b, c, u, reach)) {
                out.push((u.id, Command::Assault { unit: u.id, piece, run: false }));
                break;
            }
        }

        // Where he is getting in, the worst first: behind it, and which way to face.
        let mut spots: Vec<(f32, Vec2, Vec2)> = Vec::new();
        let near = |p: Vec2, far: f32| {
            foes.iter().filter(|e| e.pos.distance(p) - e.radius < far && level(b, e.pos) <= hold).map(|e| e.alive).sum::<u32>() as f32
        };
        for (i, p) in c.pieces.iter().enumerate().filter(|(_, p)| p.tier as usize == hold) {
            let (at, dir) = (p.centre(), p.facing.dir());
            let danger = near(at + dir * 10.0, 45.0);
            match p.kind {
                PieceKind::Gate if danger > 0.0 => {
                    let weight = if is_open(c, i as u16, p, 1 - self.side) { 3.0 } else { 1.0 };
                    spots.push((danger * weight, at - dir * 9.0, dir));
                }
                PieceKind::Wall if !p.stands() && danger > 0.0 => spots.push((danger * 3.0, at - dir * 8.0, dir)),
                _ => {}
            }
        }
        for l in c.ladders.iter().filter(|l| l.side != self.side) {
            let foot = b.terrain.cell_center(l.cell.0, l.cell.1);
            let piece = c.piece_at(l.cell.0, l.cell.1).map(|i| &c.pieces[i as usize]);
            let Some(p) = piece.filter(|p| p.tier as usize == hold && near(foot, 30.0) > 0.0) else { continue };
            spots.push((near(foot, 30.0) * 1.5, foot - p.facing.dir() * 5.0, p.facing.dir()));
        }
        // Those who climb without ladders.
        for e in foes.iter().filter(|e| level(b, e.pos) <= hold) {
            let post = c.posts().into_iter().filter(|p| p.tier as usize == hold && p.gate.is_none());
            let post = post.min_by(|x, y| x.at.distance(e.pos).total_cmp(&y.at.distance(e.pos)));
            if let Some(p) = post.filter(|p| p.at.distance(e.pos) - e.radius < 14.0) {
                spots.push((e.alive as f32, p.at - p.facing.dir() * 1.5, p.facing.dir()));
            }
        }
        spots.sort_by(|a, b| b.0.total_cmp(&a.0));
        // One company for each stretch of 20 m.
        let mut apart: Vec<(f32, Vec2, Vec2)> = Vec::new();
        for s in spots {
            if apart.iter().all(|o| o.1.distance(s.1) > 20.0) {
                apart.push(s);
            }
        }

        let mut free: Vec<&Unit> = Vec::new();
        let mut homeless: Vec<(&Unit, Use)> = Vec::new();
        for &(u, what) in &units {
            if self.siege.torches.contains_key(&u.id) {
                continue;
            }
            if u.in_melee && !(level(b, u.centroid) <= hold && what != Use::Foot) {
                continue;
            }
            let here = level(b, u.centroid);
            if matches!(what, Use::Foot | Use::Horse) || what == Use::General && here > hold && hold + 1 == storeys {
                if here > hold {
                    if let Some(foe) = self.foe_at_hand(b, view, u, 90.0) {
                        out.push((u.id, Command::Attack { unit: u.id, target: foe.id, run: true }));
                        continue;
                    }
                }
                if what == Use::Foot {
                    free.push(u);
                    continue;
                }
            }
            if here <= hold {
                homeless.push((u, what));
            }
        }
        for (_, at, facing) in apart {
            let nearest = (0..free.len()).min_by(|&x, &y| free[x].centroid.distance(at).total_cmp(&free[y].centroid.distance(at)));
            let Some(k) = nearest else { break };
            let u = free.swap_remove(k);
            let place = b.terrain.nearest_passable(at);
            if level(b, place) == hold + 1 {
                out.push(go(u.id, place, facing, Some(18.min(u.alive.max(1))), true));
            }
        }
        homeless.extend(free.into_iter().filter(|u| level(b, u.centroid) <= hold).map(|u| (u, Use::Foot)));
        // Up to the walls of the storey that is held now.
        let threat = |p: &Post| {
            foes.iter().map(|e| (e.alive as f32) / (e.pos.distance(p.at) + 40.0)).sum::<f32>()
                * p.facing.dir().dot(self.line_facing).max(0.2)
        };
        let mut posts: Vec<Post> = c.posts().into_iter().filter(|p| p.tier as usize == hold && p.length >= 8.0).collect();
        let taken = |p: &Post| units.iter().any(|(u, _)| level(b, u.centroid) == hold + 1 && u.anchor.distance(p.at) < p.length * 0.4);
        posts.retain(|p| !taken(p));
        posts.sort_by(|x, y| threat(y).total_cmp(&threat(x)));
        for (u, what) in homeless {
            let walls = !matches!(what, Use::Horse | Use::General | Use::Engine(_));
            // He keeps the post he was sent to.
            if let Some(Command::Move { dest, .. }) = self.last.get(&u.id) {
                if level(b, *dest) > hold && u.marching {
                    posts.retain(|p| p.at.distance(*dest) > 4.0);
                    continue;
                }
            }
            if walls && !posts.is_empty() {
                let (at, facing, files) = b.at_post(u.id, &posts.remove(0));
                out.push(go(u.id, at, facing, Some(files), true));
            } else {
                let keep = c.keep();
                let place = b.terrain.nearest_passable(keep.centre() + keep.facing.dir() * 16.0);
                out.push(go(u.id, place, keep.facing.dir(), None, true));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_util::battle;

    /// The Great Castle in a calm. `stormers` stand beside a barracks or the like
    /// on its lowest storey, or `garrison` does, and the others 45 m away.
    fn in_the_bailey(stormers: &[&str], garrison: &[&str], stormers_beside: bool, weather: Weather) -> Battle {
        let maps = content::load_maps(&content::find_assets_dir());
        let mut map = maps.into_iter().find(|(stem, _)| stem == "castle_great").expect("the great castle").1;
        map.wind = Some((0.0, 0.0));
        let mut b = battle(map, stormers, garrison, 1);
        b.setup.weather = weather;
        b.setup.attacker = Some(0);
        b.issue(0, Command::StartBattle).unwrap();
        let c = b.terrain.castle.as_ref().unwrap();
        assert_eq!(c.side, 1);
        let houses = c.pieces.iter().filter(|p| p.tier == 0 && p.building().is_some_and(|k| k != Building::Powder));
        let free = |p: Vec2| b.terrain.passable(p) && b.terrain.level_at(p) == 1;
        // Beside one of them, and from there along the bailey where nothing is in the way.
        let places = houses.flat_map(|p| {
            [Vec2::X, Vec2::NEG_X, Vec2::Y, Vec2::NEG_Y].into_iter().flat_map(move |d| {
                let half = (p.cells.metres().1 - p.cells.metres().0) * 0.5;
                let near = p.centre() + d * (half.dot(d.abs()) + 5.0);
                [d, d.perp(), -d.perp()].map(|away| (near, near + away * 45.0))
            })
        });
        let clear = |(near, far): &(Vec2, Vec2)| (0..=15).all(|k| free(near.lerp(*far, k as f32 / 15.0)));
        let (near, far) = places.into_iter().find(clear).expect("room in the bailey");
        for id in 0..b.units.len() as UnitId {
            let beside = (b.units[id as usize].side == 0) == stormers_beside;
            b.teleport_unit(id, if beside { near } else { far }, Vec2::Y);
        }
        // Long enough for both to see each other.
        b.step();
        b
    }

    /// The buildings that a side is told to burn.
    fn burns(b: &Battle, side: u8, difficulty: Difficulty) -> usize {
        let mut ai = AiCommander::new(side, AiConfig::new(difficulty), 1);
        ai.siege.assault = true;
        let castle = b.terrain.castle.as_ref().unwrap();
        let house = |c: &Command| matches!(c, Command::Assault { piece, .. } if castle.pieces[*piece as usize].building().is_some());
        ai.think(b).iter().filter(|c| house(c)).count()
    }

    #[test]
    fn a_garrison_burns_what_it_is_about_to_lose() {
        // Gunners: archers would also shoot fire at stormers beside a building.
        let many = ["yari_samurai"; 4];
        let b = in_the_bailey(&many, &["teppo_ashigaru"], false, Weather::Clear);
        assert!(burns(&b, 1, Difficulty::Hard) > 0);
        assert_eq!(burns(&b, 1, Difficulty::Easy), 0);
        let rain = in_the_bailey(&many, &["teppo_ashigaru"], false, Weather::Rain);
        assert_eq!(burns(&rain, 1, Difficulty::Hard), 0);
        // Not while it has the upper hand.
        let holds = in_the_bailey(&["yari_samurai"], &["teppo_ashigaru"; 4], false, Weather::Clear);
        assert_eq!(burns(&holds, 1, Difficulty::Hard), 0);
    }

    #[test]
    fn stormers_burn_the_buildings_among_which_the_enemy_stands() {
        let b = in_the_bailey(&["yumi_ashigaru"], &["yari_samurai"], false, Weather::Clear);
        assert!(burns(&b, 0, Difficulty::Hard) > 0);
        // Not with their own men beside it.
        let mixed = in_the_bailey(&["yumi_ashigaru"], &["yari_samurai"], true, Weather::Clear);
        assert_eq!(burns(&mixed, 0, Difficulty::Hard), 0);
    }
}
