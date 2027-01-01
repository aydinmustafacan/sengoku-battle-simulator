//! Fighting for a castle: gates, ladders, fire, falling walls and falling men.
use crate::army::*;
use crate::battle::{Battle, BattleEvent};
use crate::defs::MissileKind;
use crate::math::*;
use crate::orders::{Command, Gait};
use crate::systems::missiles::{Projectile, FLIGHT};
use crate::world::castle::falls_for;
use crate::world::mapgen::{Facing, PARAPET_HEIGHT};
use crate::world::{Piece, PieceKind, Post, Weather, Work};
use crate::{DT, SLOW_TICKS};
use rand::RngExt;
use sim_base::ballistics::launch_velocity;

/// Seconds the attackers have to hold the highest storey to win.
pub const HOLD_S: f32 = 180.0;
/// Fewer men than this hold nothing.
const HOLDERS: u32 = 15;
/// Seconds between two looks at the castle.
const SLOW: f32 = DT * SLOW_TICKS as f32;

/// Chance to lose one's hold, per second and metre above the foot of the wall.
const SLIP: f32 = 0.0011;
/// On a ladder it is this much of that.
const ON_LADDER: f32 = 0.2;
/// Chance to lose it when wounded, by hand and on a ladder.
const STRUCK: (f32, f32) = (0.4, 0.25);
/// Seconds to put up a ladder.
const RAISING: f32 = 6.0;

/// Growth per second of what is alight, and what one man takes off it with
/// buckets and mats, up to a crowd.
const SPREADS: f32 = 0.06;
const DOUSES: f32 = 0.0004;
const BUCKETS: u32 = 50;
/// What an arrow with a burning rag, and a man with a torch in a second, set alight.
const ARROW: f32 = 0.0035;
const TORCH: f32 = 0.0012;
/// Damage a man does in a second to a gate he rams and to a barricade.
const RAMS: f32 = 0.75;
const HACKS: f32 = 1.0;
/// How many have room at it.
const ROOM: u32 = 30;

/// Seconds for which a building that gives way creaks before it falls: when it
/// has burnt, and when it was shot to pieces.
const CREAKS: (f32, f32) = (2.5, 0.5);

impl Battle {
    /// Whether a unit can do anything about a piece of the castle.
    pub fn can_assault(&self, unit: UnitId, piece: u16) -> bool {
        let Some(castle) = &self.terrain.castle else { return false };
        let (Some(p), Some(u)) = (castle.pieces.get(piece as usize), self.units.get(unit as usize)) else { return false };
        let def = &self.defs.defs[u.def];
        let own = if p.kind == PieceKind::Gate { p.holder == u.side } else { castle.side == u.side };
        // The garrison may leave the enemy nothing but ashes.
        let burns_own = own && p.building().is_some() && def.engine.is_none();
        (!own || burns_own) && p.stands() && !def.class.is_cavalry() && (p.kind != PieceKind::Corner || def.engine.is_some())
    }

    /// Whether it does so from afar: with engines or burning arrows.
    fn assaults_from_afar(&self, ui: usize) -> Option<(f32, f32)> {
        let def = &self.defs.defs[self.units[ui].def];
        match (&def.engine, &def.missile) {
            (Some(e), _) => Some((e.min_range, e.range)),
            (_, Some(m)) if m.kind == MissileKind::Arrow && self.unit_ammo(ui) > 0 => Some((0.0, m.range)),
            _ => None,
        }
    }

    pub(crate) fn order_assault(&mut self, ui: usize, piece: u16, run: bool) {
        if !self.can_assault(ui as UnitId, piece) {
            return;
        }
        let Some(castle) = &self.terrain.castle else { return };
        let p = &castle.pieces[piece as usize];
        if p.has_parapet() && self.assaults_from_afar(ui).is_none() {
            // Over the wall, and form up behind it.
            let (dest, facing) = (p.centre() - p.facing.dir() * 7.0, -p.facing.dir());
            let side = self.units[ui].side;
            return self.obey(side, ui, Command::Move { unit: ui as UnitId, dest, facing: Some(facing), files: None, run });
        }
        let narrow = p.kind == PieceKind::Gate && self.assaults_from_afar(ui).is_none();
        let u = &mut self.units[ui];
        if narrow {
            // There is no room for more on a ramp.
            u.files = u.files.min(8);
        }
        u.order = Order::Assault { piece, run };
        u.gait = Gait::running(run);
        u.engage = false;
        u.marching = false;
        u.repath_timer = 0.0;
        u.missile_target = None;
    }

    /// Where those stand who go at a piece hand to hand.
    fn assault_place(&self, ui: usize, p: &Piece) -> Vec2 {
        let from = self.units[ui].centroid;
        let c = p.centre();
        let out = p.facing.dir();
        let inside = self.terrain.level_at(from) > p.tier;
        match p.kind {
            PieceKind::Gate if inside => c - out * 3.6,
            PieceKind::Gate => c + out * 3.2,
            PieceKind::Barricade => {
                let by = if (from - c).dot(out) > 0.0 { 3.6 } else { -3.6 };
                c + out * by
            }
            _ => {
                let half = |f: Facing| if f.is_along_x() { p.cells.y1 - p.cells.y0 } else { p.cells.x1 - p.cells.x0 } as f32;
                let sides = Facing::ALL.map(|f| c + f.dir() * (half(f) * self.terrain.cell * 0.5 + 2.0));
                let good = sides.into_iter().filter(|&s| self.terrain.passable(s) && self.terrain.level_at(s) == p.tier + 1);
                good.min_by(|a, b| a.distance(from).total_cmp(&b.distance(from))).unwrap_or(c)
            }
        }
    }

    pub(super) fn advance_assault(&mut self, ui: usize, piece: u16) {
        let Some(p) = self.terrain.castle.as_ref().map(|c| c.pieces[piece as usize].clone()) else { return };
        let gone = p.has_parapet() && p.parapet <= 0.0 && self.defs.defs[self.units[ui].def].engine.is_none();
        if gone || !self.can_assault(ui as UnitId, piece) {
            return self.halt(ui);
        }
        let from = self.units[ui].centroid;
        let c = p.centre();
        let there = if let Some((min, max)) = self.assaults_from_afar(ui) {
            let d = from.distance(c);
            let good = (min..=max * 0.93).contains(&d);
            if !good {
                self.approach(ui, c + safe_norm(from - c, p.facing.dir()) * (max * 0.85).max(min));
            }
            good
        } else {
            let place = self.assault_place(ui, &p);
            let there = self.units[ui].anchor.distance(place) < 1.5;
            if !there {
                self.approach(ui, place);
            }
            there
        };
        if there {
            let u = &mut self.units[ui];
            u.marching = false;
            u.path.clear();
            u.facing = rotate_toward(u.facing, safe_norm(c - u.anchor, u.facing), 1.0 * DT);
        }
    }

    pub(crate) fn update_siege(&mut self) {
        self.shoot_fire();
        self.land();
        if !self.tick.is_multiple_of(SLOW_TICKS) {
            return;
        }
        self.batter();
        self.tend_gates();
        self.tend_ladders();
        self.spread_fire();
        if self.defs.rules.real_fire() {
            self.blow_up();
        }
        self.update_air();
        self.count_top();
    }

    /// Archers told to set something alight.
    fn shoot_fire(&mut self) {
        for ui in 0..self.units.len() {
            let u = &self.units[ui];
            let Order::Assault { piece, .. } = u.order else { continue };
            let Some(m) = self.defs.defs[u.def].missile.clone().filter(|m| m.kind == MissileKind::Arrow) else { continue };
            if u.marching || u.in_melee || !u.is_active() {
                continue;
            }
            let Some(castle) = &self.terrain.castle else { return };
            let p = castle.pieces[piece as usize].clone();
            let (min, max) = p.cells.metres();
            let up = match p.kind {
                PieceKind::Gate => 4.0,
                PieceKind::Keep => 9.0,
                PieceKind::Tower => 3.0,
                // Its roof and what is right below it.
                PieceKind::Building(b) => 0.8 * b.make().high,
                _ => 0.8,
            };
            // Of a wall, what burns is at the back of its face.
            let back = if p.has_parapet() { -p.facing.dir() * 2.4 } else { Vec2::ZERO };
            let mut fired = false;
            for sid in self.units[ui].soldiers.clone() {
                let s = &self.soldiers[sid as usize];
                if !s.alive() || s.target.is_some() || s.reload > 0.0 || s.ammo == 0 {
                    continue;
                }
                let part = Vec2::new(self.rng.random_range(0.1..0.9), self.rng.random_range(0.1..0.9));
                let at = min + (max - min) * part + back;
                let s = &self.soldiers[sid as usize];
                if at.distance(s.pos) > m.range * 1.1 {
                    continue;
                }
                let from = s.pos.extend(self.terrain.height_at(s.pos) + 1.5);
                let aim = at.extend(self.terrain.height_at(at) + up * self.rng.random_range(0.4..1.2));
                let Some(vel) = launch_velocity(from, aim, m.speed, false) else { continue };
                let reload = m.reload * self.rng.random_range(1.0..1.5);
                let s = &mut self.soldiers[sid as usize];
                s.ammo -= 1;
                s.reload = reload;
                s.fire_anim = 0.6;
                s.facing = safe_norm(at - s.pos, s.facing);
                self.projectiles.push(Projectile {
                    pos: from + vel.normalize(),
                    vel,
                    kind: m.kind,
                    damage: m.damage,
                    ap: m.ap_damage,
                    unit: ui as UnitId,
                    ttl: FLIGHT,
                    lit: true,
                });
                fired = true;
            }
            if fired {
                self.give_up(ui, piece);
                let u = &mut self.units[ui];
                u.fired_recently = 6.0;
                self.events.push(BattleEvent::Fired { pos: u.centroid, kind: m.kind, unit: ui as UnitId });
            }
        }
    }

    /// Rams, axes and torches.
    fn batter(&mut self) {
        for ui in 0..self.units.len() {
            let u = &self.units[ui];
            let Order::Assault { piece, .. } = u.order else { continue };
            if !u.is_active() || self.assaults_from_afar(ui).is_some() {
                continue;
            }
            let Some(castle) = &self.terrain.castle else { return };
            let p = &castle.pieces[piece as usize];
            if !p.stands() {
                continue;
            }
            let (kind, centre, cells) = (p.kind, p.centre(), p.cells);
            let level = self.terrain.height_at(centre);
            let mut men = 0;
            for &sid in &u.soldiers {
                let s = &mut self.soldiers[sid as usize];
                let near = s.alive() && s.target.is_none() && s.stun <= 0.0 && cells.distance(s.pos) < 5.0;
                if !near || men >= ROOM || (self.terrain.height_at(s.pos) - level).abs() > 4.0 {
                    continue;
                }
                men += 1;
                if (sid as u64 + self.tick / SLOW_TICKS).is_multiple_of(3) {
                    s.attack_anim = 0.45;
                }
            }
            if men == 0 {
                continue;
            }
            let work = men as f32 * SLOW;
            self.give_up(ui, piece);
            match kind {
                PieceKind::Gate => {
                    self.events.push(BattleEvent::Rammed { pos: centre });
                    self.damage_piece(piece, work * RAMS, level);
                }
                PieceKind::Barricade => {
                    self.events.push(BattleEvent::Rammed { pos: centre });
                    self.damage_piece(piece, work * HACKS, level);
                }
                _ => self.ignite(piece, work * TORCH),
            }
        }
    }

    /// What the garrison itself sets on fire, it doesn't put out.
    fn give_up(&mut self, ui: usize, piece: u16) {
        let side = self.units[ui].side;
        if let Some(castle) = self.terrain.castle.as_mut().filter(|c| c.side == side) {
            castle.pieces[piece as usize].given_up |= castle.pieces[piece as usize].building().is_some();
        }
    }

    /// Gates open for those who hold them, and fall to an enemy inside who is
    /// left alone with them.
    fn tend_gates(&mut self) {
        let Some(castle) = &self.terrain.castle else { return };
        let gates: Vec<(usize, Piece)> =
            castle.pieces.iter().cloned().enumerate().filter(|(_, p)| p.kind == PieceKind::Gate && p.stands()).collect();
        for (i, g) in gates {
            let centre = g.centre();
            let (mut passing, mut inside, mut within) = (false, [0u32; 2], false);
            let mut near = Vec::new();
            self.grid.query(centre, 17.0, |j, p| near.push((j, p)));
            for (j, p) in near {
                let s = &self.soldiers[j as usize];
                if !s.alive() || p.distance(centre) > 16.0 {
                    continue;
                }
                let u = &self.units[s.unit as usize];
                let at_gate = g.cells.distance(p) < 3.0;
                let moving = (u.marching || u.is_routing()) && s.vel.length_squared() > 0.3;
                passing |= s.side == g.holder && at_gate && moving;
                within |= s.side != g.holder && g.cells.distance(p) == 0.0;
                if self.terrain.level_at(p) == g.tier + 1 && u.is_active() {
                    inside[s.side as usize] += 1;
                }
            }
            let holder = g.holder as usize;
            let alone = inside[1 - holder] >= 5 && inside[1 - holder] > 3 * inside[holder];
            let Some(castle) = &mut self.terrain.castle else { return };
            let p = &mut castle.pieces[i];
            if passing || within {
                p.open_until = self.tick + SLOW_TICKS * 3;
            }
            p.taken = (p.taken + if alone { SLOW / 4.0 } else { -SLOW / 4.0 }).clamp(0.0, 1.0);
            if p.taken >= 1.0 {
                p.holder = 1 - p.holder;
                p.taken = 0.0;
                castle.version += 1;
                let side = 1 - g.holder;
                self.events.push(BattleEvent::GateTaken { piece: i as u16, side });
                self.shake(g.holder, centre, 80.0, 3.0);
            }
        }
    }

    /// Those at the foot of a wall put up ladders, those on it throw them down.
    fn tend_ladders(&mut self) {
        for ui in 0..self.units.len() {
            let u = &self.units[ui];
            let Some(flow) = u.flow.as_ref().filter(|_| u.ladders > 0 && u.is_active()) else { continue };
            let walker = self.walker(ui);
            let Some(castle) = &self.terrain.castle else { return };
            let free = |(x, y): (usize, usize)| {
                let far = |l: &crate::world::Ladder| l.cell.0.abs_diff(x).max(l.cell.1.abs_diff(y)) >= 2;
                // Ramps have no room for one, and their sides are low.
                castle.piece_at(x, y).is_some_and(|p| castle.pieces[p as usize].kind == PieceKind::Wall) && castle.ladders.iter().all(far)
            };
            let men = u.soldiers.iter().map(|&s| &self.soldiers[s as usize]).filter(|s| s.alive() && self.terrain.climbed(s.pos).is_none());
            let cell = men.filter_map(|s| flow.next(&self.terrain, s.pos, walker)).find(|&(c, climb)| climb && free(c)).map(|n| n.0);
            if let Some(cell) = cell {
                let side = u.side;
                self.units[ui].ladders -= 1;
                let ready = self.tick + (RAISING / DT) as u64;
                if let Some(castle) = &mut self.terrain.castle {
                    castle.ladders.push(crate::world::Ladder { cell, side, ready });
                    castle.version += 1;
                }
                self.events.push(BattleEvent::LadderRaised { pos: self.terrain.cell_center(cell.0, cell.1) });
            }
        }
        let Some(castle) = &self.terrain.castle else { return };
        let mut fallen = Vec::new();
        for l in castle.ladders.clone() {
            let foot = self.terrain.cell_center(l.cell.0, l.cell.1);
            let top = foot + self.terrain.slope_of_cell(foot).normalize_or_zero() * self.terrain.cell;
            let height = self.terrain.height_at(top);
            let mut men = [0u32; 2];
            self.grid.query(top, 5.0, |j, p| {
                let s = &self.soldiers[j as usize];
                if s.alive() && p.distance(top) < 5.0 && (self.terrain.height_at(p) - height).abs() < 1.5 && s.stun <= 0.0 {
                    men[s.side as usize] += 1;
                }
            });
            let (theirs, ours) = (men[l.side as usize], men[1 - l.side as usize]);
            if ours >= 2 && theirs == 0 && self.rng.random::<f32>() < 0.03 {
                fallen.push(l);
            }
        }
        for l in fallen {
            if let Some(castle) = &mut self.terrain.castle {
                castle.ladders.retain(|o| *o != l);
                castle.version += 1;
            }
            self.events.push(BattleEvent::LadderFell { pos: self.terrain.cell_center(l.cell.0, l.cell.1) });
            let on = |s: &Soldier| s.alive() && self.terrain.cell_of(s.pos) == Some(l.cell);
            let men: Vec<usize> = (0..self.soldiers.len()).filter(|&i| on(&self.soldiers[i])).collect();
            for i in men {
                if self.rng.random::<f32>() < 0.6 {
                    self.drop_man(i);
                }
            }
        }
    }

    /// How well something burns in this weather.
    pub(super) fn dryness(&self) -> f32 {
        match self.setup.weather {
            Weather::Clear => 1.0,
            Weather::Fog => 0.8,
            Weather::Rain => 0.3,
        }
    }

    pub(super) fn ignite(&mut self, piece: u16, much: f32) {
        let dry = self.dryness();
        let Some(castle) = &mut self.terrain.castle else { return };
        let p = &mut castle.pieces[piece as usize];
        if p.kind.burns() && p.burnt < 1.0 && (!p.has_parapet() || p.parapet > 0.0) && (p.has_parapet() || p.hp > 0.0) {
            p.fire = (p.fire + much * dry * p.kind.catches()).min(1.0);
        }
    }

    /// A burning arrow has come down.
    pub(super) fn burning_arrow(&mut self, at: Vec2) {
        let Some(castle) = &self.terrain.castle else { return };
        let near = castle.pieces.iter().enumerate().filter(|(_, p)| p.kind.burns()).map(|(i, p)| (p.cells.distance(at), i));
        if let Some((d, i)) = near.min_by(|a, b| a.0.total_cmp(&b.0)) {
            if d < 3.0 {
                self.ignite(i as u16, ARROW);
            }
        }
    }

    fn spread_fire(&mut self) {
        let dry = self.dryness();
        let Some(castle) = &self.terrain.castle else { return };
        let hot: Vec<usize> = (0..castle.pieces.len()).filter(|&i| castle.pieces[i].flames() > 0.0).collect();
        let burning: Vec<usize> = hot.iter().copied().filter(|&i| castle.pieces[i].alight()).collect();
        if self.defs.rules.real_fire() {
            self.throw_sparks(&hot);
        }
        let Some(castle) = &self.terrain.castle else { return };
        if burning.is_empty() {
            return;
        }
        let real = self.defs.rules.real_fire();
        // Sparks fly to what stands close by.
        let mut sparks = vec![0.0f32; castle.pieces.len()];
        for &i in burning.iter().filter(|_| !real) {
            let p = &castle.pieces[i];
            if p.fire < 0.4 {
                continue;
            }
            for (j, q) in castle.pieces.iter().enumerate() {
                let far = p.cells.distance(q.cells.centre()) - (q.cells.x1 - q.cells.x0) as f32 * self.terrain.cell * 0.5;
                if j != i && far < 5.0 {
                    sparks[j] += p.fire * SLOW * if p.has_parapet() { 0.001 } else { 0.003 };
                }
            }
        }
        for (j, s) in sparks.into_iter().enumerate().filter(|(_, s)| *s > 0.0) {
            self.ignite(j as u16, s);
        }
        for i in burning {
            let Some(castle) = &self.terrain.castle else { return };
            let p = castle.pieces[i].clone();
            if p.lands_at.is_some() {
                continue;
            }
            let mut buckets = 0;
            let mut hurt = Vec::new();
            let reach = 14.0 + p.cells.metres().0.distance(p.centre());
            self.grid.query(p.centre(), reach, |j, at| {
                let s = &self.soldiers[j as usize];
                let u = &self.units[s.unit as usize];
                if !s.alive() || (self.terrain.height_at(at) - self.terrain.height_at(p.centre())).abs() > 14.0 {
                    return;
                }
                let d = p.cells.distance(at);
                buckets += u32::from(s.side == castle.side && u.is_active() && s.target.is_none() && d < 14.0);
                if !real && d <= 0.5 && p.fire > 0.3 && p.kind != PieceKind::Keep {
                    hurt.push(j);
                }
            });
            // Once most of it is alight, there is little left to save.
            let hopeless = if p.fire > 0.6 { 0.25 } else { 1.0 };
            let buckets = if p.given_up { 0 } else { buckets.min(BUCKETS) };
            let douse = DOUSES * buckets as f32 * hopeless;
            let fire = p.fire + (SPREADS * p.kind.catches().sqrt() * dry * p.fire * (1.0 - p.fire) - douse) * SLOW;
            let burnt = (p.burnt + p.fire * SLOW / p.kind.burning_time()).min(1.0);
            let Some(castle) = &mut self.terrain.castle else { return };
            let was = castle.pieces[i].ablaze();
            let q = &mut castle.pieces[i];
            q.fire = if fire < 0.004 { 0.0 } else { fire.min(1.0) };
            q.burnt = burnt;
            q.given_up &= q.fire > 0.0;
            if q.ablaze() != was {
                castle.version += 1;
            }
            for j in hurt {
                let s = &mut self.soldiers[j as usize];
                s.hp -= 6.0 * p.fire * SLOW;
                let (dead, ui) = (s.hp <= 0.0, s.unit as usize);
                self.units[ui].shock += 0.04;
                if dead {
                    self.kill(j, None);
                }
            }
            if burnt >= 1.0 {
                self.burn_down(i as u16);
            }
        }
    }

    fn burn_down(&mut self, piece: u16) {
        let Some(castle) = &mut self.terrain.castle else { return };
        let p = &mut castle.pieces[piece as usize];
        p.fire = 0.0;
        if p.has_parapet() {
            // The stones below don't mind.
            p.parapet = 0.0;
            self.events.push(BattleEvent::PieceFell { piece, burnt: true });
            return;
        }
        self.give_way(piece, true);
    }

    /// For tests and pictures: a piece has had one shot too many.
    pub fn break_piece(&mut self, piece: u16) {
        self.damage_piece(piece, 1e9, -99.0);
    }

    /// Something high doesn't vanish: it creaks, and then comes down.
    fn give_way(&mut self, piece: u16, burnt: bool) {
        let Some(castle) = &mut self.terrain.castle else { return };
        let high = castle.height_of(&castle.pieces[piece as usize]);
        let p = &mut castle.pieces[piece as usize];
        let falls = matches!(p.kind, PieceKind::Tower | PieceKind::Keep | PieceKind::Building(_));
        if self.defs.rules.collapse <= 0.0 || !falls {
            return self.collapse(piece, burnt);
        }
        let creaks = if burnt { CREAKS.0 } else { CREAKS.1 };
        p.lands_at = Some(self.tick + (creaks / DT) as u64 + falls_for(high));
        if burnt {
            // It is all in flames until it lies on the ground.
            p.fire = 0.9;
        }
        castle.version += 1;
        self.events.push(BattleEvent::PieceGivesWay { piece, burnt });
    }

    /// What gave way a moment ago hits the ground.
    fn land(&mut self) {
        let Some(castle) = &mut self.terrain.castle else { return };
        let now = self.tick;
        let mut down = Vec::new();
        for (i, p) in castle.pieces.iter_mut().enumerate().filter(|(_, p)| p.lands_at.is_some_and(|t| t <= now)) {
            down.push((i as u16, p.burnt >= 1.0));
            (p.lands_at, p.fire) = (None, 0.0);
        }
        for (piece, burnt) in down {
            self.collapse(piece, burnt);
        }
    }

    /// Leaves nothing of a piece at once.
    pub(super) fn raze(&mut self, piece: u16, burnt: bool) {
        let Some(castle) = &mut self.terrain.castle else { return };
        let p = &mut castle.pieces[piece as usize];
        (p.hp, p.parapet, p.fire) = (0.0, 0.0, 0.0);
        self.collapse(piece, burnt);
    }

    /// `z` is where it was hit.
    pub(super) fn damage_piece(&mut self, piece: u16, damage: f32, z: f32) {
        let Some(castle) = &mut self.terrain.castle else { return };
        let top = castle.storeys[castle.pieces[piece as usize].tier as usize].height;
        let p = &mut castle.pieces[piece as usize];
        if !p.stands() {
            return;
        }
        p.hp -= damage;
        if p.has_parapet() && z > top - 2.0 {
            p.parapet = (p.parapet - damage / 200.0).max(0.0);
        }
        if p.hp <= 0.0 {
            p.hp = 0.0;
            p.parapet = 0.0;
            p.fire = 0.0;
            self.give_way(piece, false);
        }
    }

    /// A piece comes down on whoever is on it or right beside it.
    fn collapse(&mut self, piece: u16, burnt: bool) {
        let Some(castle) = &self.terrain.castle else { return };
        let (p, side) = (castle.pieces[piece as usize].clone(), castle.side);
        let falls = matches!(p.kind, PieceKind::Tower | PieceKind::Keep | PieceKind::Building(_));
        let deadlier = self.defs.rules.collapse;
        let high = castle.height_of(&p);
        // Near it most are crushed, and beams fly as far again.
        let crushed = (0.6 * high).min(9.0);
        let (reach, deadly) = match p.kind {
            PieceKind::Tower | PieceKind::Keep | PieceKind::Building(_) if deadlier > 0.0 => (2.0 * crushed, deadlier),
            PieceKind::Wall => (4.2, 0.4),
            PieceKind::Gate => (0.5, 0.3),
            PieceKind::Tower => (1.0, 0.5),
            PieceKind::Keep => (6.0, 0.35),
            PieceKind::Building(b) => (0.45 * b.make().high, 0.5),
            _ => (0.0, 0.0),
        };
        let hit: Vec<usize> = (0..self.soldiers.len())
            .filter(|&i| self.soldiers[i].alive() && p.cells.distance(self.soldiers[i].pos) < reach && reach > 0.0)
            .collect();
        self.terrain.bring_down(piece);
        if self.defs.rules.real_fire() && !p.has_parapet() && (burnt || p.burnt > 0.3) {
            if let Some(castle) = &mut self.terrain.castle {
                castle.pieces[piece as usize].embers = 1.0;
            }
        }
        self.events.push(BattleEvent::PieceFell { piece, burnt });
        let level = self.terrain.height_at(p.centre());
        for i in hit {
            let mut deadly = deadly;
            if deadlier > 0.0 && reach > 0.5 && falls {
                let at = self.soldiers[i].pos;
                // It falls on those below, not on those on the wall above.
                if self.terrain.height_at(at) > level + 3.0 {
                    continue;
                }
                let d = p.cells.distance(at);
                deadly *= if d < crushed { 1.0 - 0.5 * d / crushed } else { 0.3 * (2.0 - d / crushed) };
                // Of those further off only some are struck at all.
                if d > crushed && self.rng.random::<f32>() > 0.4 {
                    continue;
                }
            }
            let lucky = self.rng.random::<f32>() > deadly;
            let s = &mut self.soldiers[i];
            s.stun = 0.0;
            if lucky {
                s.hp *= 0.7;
                s.stun = 2.0;
            } else {
                s.hp = 0.0;
                self.kill(i as SoldierId, None);
            }
        }
        let shock = match p.kind {
            PieceKind::Keep => 14.0,
            PieceKind::Barricade => 0.0,
            _ => 4.0,
        };
        let far = if p.kind == PieceKind::Keep { 1e4 } else { 70.0 };
        self.shake(side, p.centre(), far, shock);
    }

    fn shake(&mut self, side: u8, at: Vec2, far: f32, shock: f32) {
        for u in self.units.iter_mut().filter(|u| u.side == side && u.centroid.distance(at) < far) {
            u.shock += shock;
        }
    }

    /// Who has the highest storey, and for how long.
    fn count_top(&mut self) {
        let Some(castle) = &self.terrain.castle else { return };
        let top = castle.storeys.len() as u8;
        let mut men = [0u32; 2];
        for s in self.soldiers.iter().filter(|s| s.alive() && self.units[s.unit as usize].is_active()) {
            if self.terrain.level_at(s.pos) == top {
                men[s.side as usize] += 1;
            }
        }
        let (theirs, ours) = (men[1 - castle.side as usize], men[castle.side as usize]);
        let held = theirs >= HOLDERS && theirs > 3 * ours;
        self.top_held = (self.top_held + if held { SLOW } else { -2.0 * SLOW }).max(0.0);
    }

    /// Whether a shut gate, or the storey above it, stops a missile.
    pub(super) fn gate_stops(&self, from: Vec2, at: Vec2) -> bool {
        let gate = |p: Vec2| self.terrain.piece_at(p).filter(|_| self.terrain.work_at(p) == Work::Gate);
        let ajar = |i: u16| self.terrain.castle.as_ref().is_some_and(|c| c.pieces[i as usize].open_until > self.tick);
        // Whoever stands in the gateway shoots out of it.
        gate(at).is_some_and(|i| gate(from) != Some(i) && !ajar(i))
    }

    /// How much is left of what covers those at `p`, 0..1.
    pub(super) fn parapet_at(&self, p: Vec2) -> f32 {
        let piece = self.terrain.castle.as_ref().zip(self.terrain.piece_at(p)).map(|(c, i)| &c.pieces[i as usize]);
        piece.map_or(0.0, |p| match p.kind {
            PieceKind::Tower | PieceKind::Gate => f32::from(p.stands()),
            _ => p.parapet,
        })
    }

    /// Whether the parapet stops a missile that comes over the wall.
    pub(super) fn cover_stops(&mut self, at: Vec3, ground: f32) -> bool {
        let p = at.truncate();
        let tower = self.terrain.work_at(p) == Work::Tower;
        let (height, stops) = if tower { (2.5, 0.75) } else { (PARAPET_HEIGHT, 0.65) };
        let cover = self.parapet_at(p);
        at.z < ground + height && cover > 0.0 && self.rng.random::<f32>() < stops * cover
    }

    /// Men on a wall's face may lose their hold.
    pub(crate) fn update_falls(&mut self) {
        let wet = if self.setup.weather == Weather::Rain { 1.8 } else { 1.0 };
        let mut climbing = vec![0u32; self.units.len()];
        for i in 0..self.soldiers.len() {
            let s = &self.soldiers[i];
            if !s.alive() {
                continue;
            }
            let Some(up) = self.terrain.climbed(s.pos) else {
                let hp = s.hp;
                self.soldiers[i].hp_seen = hp;
                continue;
            };
            let ui = s.unit as usize;
            climbing[ui] += 1;
            let (hurt, stunned) = (s.hp < s.hp_seen - 0.5, s.stun > 0.0);
            let ladder = self
                .terrain
                .cell_of(s.pos)
                .is_some_and(|(x, y)| self.terrain.castle.as_ref().is_some_and(|c| c.ladder_at(x, y, self.tick)));
            let mut chance = SLIP * up * DT * wet * (1.0 + 2.0 * self.units[ui].fatigue) * if ladder { ON_LADDER } else { 1.0 };
            if hurt {
                chance += if ladder { STRUCK.1 } else { STRUCK.0 };
            }
            let hp = s.hp;
            self.soldiers[i].hp_seen = hp;
            if self.rng.random::<f32>() < chance || stunned && up > 0.5 {
                self.drop_man(i);
            }
        }
        for (ui, n) in climbing.into_iter().enumerate().filter(|(_, n)| *n > 0) {
            // It takes the breath of those who climb.
            let u = &mut self.units[ui];
            u.fatigue = (u.fatigue + 0.004 * DT * n as f32 / u.alive.max(1) as f32).min(1.0);
        }
    }

    /// Lets a man fall from where he hangs to the foot of the wall.
    fn drop_man(&mut self, i: usize) {
        let from = self.soldiers[i].pos;
        let Some(height) = self.terrain.climbed(from) else { return };
        let out = -self.terrain.slope_of_cell(from).normalize_or(Vec2::Y);
        let foot = self.terrain.foot_below(from);
        let far = foot + out * self.rng.random_range(0.2..1.2);
        let cavalry = !self.walker(self.soldiers[i].unit as usize).foot;
        let to = if self.terrain.climbed(far).is_none() && self.terrain.can_enter(far, cavalry) { far } else { foot };
        // Few get up again from the top of a high wall.
        let dies = self.rng.random::<f32>() < ((height - 2.5) / 8.5).clamp(0.0, 0.97);
        let tick = self.tick;
        let s = &mut self.soldiers[i];
        s.fall = Some(Fall { from, height, tick });
        s.pos = to;
        s.vel = Vec2::ZERO;
        s.target = None;
        s.hp *= (1.0 - 0.09 * height).clamp(0.1, 1.0);
        s.hp_seen = s.hp;
        s.stun = 0.0;
        if height > 2.0 {
            self.events.push(BattleEvent::Fell { pos: to, height });
        }
        if dies {
            self.soldiers[i].hp = 0.0;
            self.kill(i as SoldierId, None);
        } else {
            self.soldiers[i].stun = 0.8 + 0.4 * height;
        }
    }

    /// The nearest place in the castle where one can stand.
    pub(crate) fn nearest_in_castle(&self, p: Vec2) -> Vec2 {
        let Some(castle) = &self.terrain.castle else { return p };
        let good = castle.storeys[0].cells.cells().map(|(x, y)| self.terrain.cell_center(x, y));
        let good = good.filter(|&c| self.terrain.level_at(c) > 0 && self.terrain.passable(c));
        good.min_by(|a, b| a.distance_squared(p).total_cmp(&b.distance_squared(p))).unwrap_or(p)
    }

    /// Where a unit stands to hold a stretch of wall: the middle of its front
    /// rank, the way it faces and its frontage.
    pub fn at_post(&self, unit: UnitId, post: &Post) -> (Vec2, Vec2, u32) {
        let u = &self.units[unit as usize];
        let def = &self.defs.defs[u.def];
        let files = ((post.length / def.spacing_x) as u32).clamp(1, u.alive.max(1));
        (post.at, post.facing.dir(), files)
    }

    /// Puts the garrison on the walls that face the enemy: archers and guns
    /// first, the others behind the gates and beside them, a reserve inside.
    pub(crate) fn man_the_castle(&mut self, side: u8) {
        let Some(castle) = &self.terrain.castle else { return };
        let front = if side == 1 { Facing::South } else { Facing::North };
        let mut posts = castle.posts();
        // Broad walls before narrow ones, or gates before all others.
        let rank = |p: &Post, gates: bool| {
            let ahead = if p.facing == front { 0 } else { 2 } + if p.facing.dir() == -front.dir() { 2 } else { 0 };
            (p.tier as i32 * 2 + ahead + i32::from(p.gate.is_some() != gates) * 2, -(p.length as i32))
        };
        posts.retain(|p| p.length >= 8.0);
        let keep = castle.keep().centre();
        let mut ids: Vec<(u8, UnitId)> = self
            .units
            .iter()
            .filter(|u| u.side == side)
            .map(|u| {
                let def = &self.defs.defs[u.def];
                let order = match () {
                    _ if def.engine.is_some() || def.class.is_cavalry() => 2,
                    _ if def.class.is_missile() => 0,
                    _ => 1,
                };
                (order, u.id)
            })
            .collect();
        ids.sort();
        let mut reserves = 0;
        // Everybody else waits around the keep and behind the walls.
        let mut yards: Vec<Vec2> = Vec::new();
        for s in castle.storeys.iter().rev() {
            let g = s.ground();
            let spots = (g.y0 + 3..g.y1 - 2).step_by(5).flat_map(|y| (g.x0 + 4..g.x1 - 3).step_by(6).map(move |x| (x, y)));
            let here = castle.storeys.iter().position(|o| o.height == s.height).unwrap_or(0) as u8 + 1;
            yards.extend(spots.map(|(x, y)| self.terrain.cell_center(x, y)).filter(|&p| {
                let clear = |d: Vec2| self.terrain.work_at(p + d) == Work::Bailey && self.terrain.level_at(p + d) == here;
                [Vec2::ZERO, Vec2::X * 6.0, Vec2::NEG_X * 6.0, Vec2::Y * 3.0, Vec2::NEG_Y * 3.0].into_iter().all(clear)
            }));
        }
        let before_keep = |p: &Vec2| (*p - keep).dot(front.dir());
        yards.sort_by(|a, b| {
            let level = |p: &Vec2| std::cmp::Reverse(self.terrain.level_at(*p));
            level(a).cmp(&level(b)).then(before_keep(b).total_cmp(&before_keep(a)))
        });
        let mut placed = Vec::new();
        for (order, id) in ids {
            let gates = order == 1;
            let best = (0..posts.len()).min_by_key(|&k| rank(&posts[k], gates)).filter(|_| order < 2);
            if let Some(k) = best.filter(|&k| posts[k].facing.dir() != -front.dir() || reserves >= 2) {
                let post = posts.swap_remove(k);
                let (at, facing, files) = self.at_post(id, &post);
                placed.push((id, at, facing, files));
                continue;
            }
            reserves += 1;
            let at = if yards.is_empty() { keep + front.dir() * 14.0 } else { yards.remove(0) };
            let u = &self.units[id as usize];
            let files = ((20.0 / self.defs.defs[u.def].spacing_x) as u32).clamp(1, u.alive.max(1));
            placed.push((id, at, front.dir(), files));
        }
        for (id, at, facing, files) in placed {
            self.units[id as usize].files = files;
            self.place_unit(id, at, facing);
        }
    }
}
