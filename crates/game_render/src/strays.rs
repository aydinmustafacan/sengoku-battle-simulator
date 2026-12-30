//! Horses that have lost their riders. Some don't fall with them: they bolt,
//! away from the fighting and round whoever stands in the way, slow down once
//! they are clear of it, and graze.
//!
//! They are only for the eye. The simulation knows nothing of them, so they
//! can't change how a battle ends. Like the traces they live on in either view.
use crate::stage::hash01;
use bevy::prelude::*;
use game_core::session::BattleSession;
use sim_core::{Battle, Season, SoldierState, Terrain, TerrainKind, UnitId, DT};
use std::f32::consts::{PI, TAU};

/// Most of them at a time. Then riders fall with their horses.
pub const HERD: usize = 96;
/// How many of the riders who fall leave their horses standing.
const SHARE: f32 = 0.42;

/// Ticks between two looks round.
const LOOK_EVERY: u64 = 6;
/// Metres along a side of a cell of [`Herd::crowd`].
const CELL: f32 = 2.0;
/// m/s, on good ground.
const GALLOP: f32 = 10.5;
const TROT: f32 = 4.4;
const WALK: f32 = 1.5;
/// m/s gained and lost in a second, and radians turned.
const SPURT: f32 = 6.0;
const BRAKE: f32 = 2.6;
const TURN: f32 = 2.6;
/// Metres to the nearest men within which a horse gallops, trots and walks away.
const FEARS: [f32; 3] = [14.0, 28.0, 45.0];
/// Metres that horses at rest keep between each other.
const ROOM: f32 = 3.4;
/// Which ways it may turn, from where it is going.
const WAYS: [f32; 11] = [0.0, 0.3, -0.3, 0.7, -0.7, 1.2, -1.2, 1.9, -1.9, 2.6, -2.6];

#[derive(Clone, Copy, Debug)]
pub struct Stray {
    /// Whose it was: his place in `Battle::soldiers`.
    pub rider: usize,
    pos: Vec2,
    /// Where it was a tick ago.
    before: Vec2,
    /// Radians, as in `Vec2::from_angle`.
    heading: f32,
    toward: f32,
    pub speed: f32,
    want: f32,
    /// The tick until which it gallops, whatever is near.
    bolts_until: u64,
    /// Seconds it has stood still.
    pub rested: f32,
    /// Whether anybody is near enough to keep it from grazing.
    uneasy: bool,
}

impl Stray {
    /// Where it is, `alpha` of the way from the last tick to the next.
    pub fn at(&self, alpha: f32) -> Vec2 {
        self.before.lerp(self.pos, alpha)
    }

    pub fn facing(&self) -> Vec2 {
        Vec2::from_angle(self.heading)
    }

    /// Whether it has its head down to eat, now and then looking up.
    pub fn grazes(&self, b: &Battle) -> bool {
        let green = matches!(b.terrain.kind_at(self.pos), TerrainKind::Grass | TerrainKind::Rough | TerrainKind::Forest);
        let turn = (self.rested / 9.0) as u32;
        green
            && b.setup.map.season != Season::Winter
            && !self.uneasy
            && self.rested > 2.0
            && hash01((self.rider as u32).wrapping_add(turn.wrapping_mul(7919)), 71) < 0.72
    }
}

#[derive(Resource, Default)]
pub struct Herd {
    /// A slot is empty once its horse has left the map.
    strays: Vec<Option<Stray>>,
    /// All who ride, with the speed of each in the last frame he lived.
    riders: Vec<(usize, Vec2)>,
    /// By soldier: his death has been dealt with, and his horse lives.
    settled: Vec<bool>,
    parted: Vec<bool>,
    /// How many men the player sees in each cell of the map, and strays.
    crowd: Vec<u8>,
    cols: usize,
    tick: u64,
}

impl Herd {
    fn begin(&mut self, b: &Battle) {
        let rides = |s: &sim_core::Soldier| s.is_general || b.def_of(s.unit).class.is_cavalry();
        let t = &b.terrain;
        let cols = (t.width() / CELL).ceil() as usize + 1;
        *self = Herd {
            riders: b.soldiers.iter().enumerate().filter(|(_, s)| rides(s)).map(|(i, s)| (i, s.vel)).collect(),
            // Those who died before anybody looked fell with their horses.
            settled: b.soldiers.iter().map(|s| s.state == SoldierState::Dead).collect(),
            parted: vec![false; b.soldiers.len()],
            crowd: vec![0; cols * ((t.depth() / CELL).ceil() as usize + 1)],
            cols,
            tick: b.tick,
            ..default()
        };
    }

    /// Whether what this knows is of another battle.
    fn is_stale(&self, b: &Battle) -> bool {
        self.settled.len() != b.soldiers.len() || b.tick < self.tick || self.crowd.is_empty()
    }

    /// Whether the `i`th soldier fell from a horse that ran on.
    pub fn parted(&self, i: usize) -> bool {
        self.parted.get(i).is_some_and(|&p| p)
    }

    /// The horses there are, each with its slot, which is below [`HERD`].
    pub fn strays(&self) -> impl Iterator<Item = (usize, &Stray)> {
        self.strays.iter().enumerate().filter_map(|(k, s)| Some((k, s.as_ref()?)))
    }

    /// `seen`: whether the player sees a unit. A horse that shied from the
    /// others would give them away.
    fn follow(&mut self, b: &Battle, seen: impl Fn(UnitId) -> bool) {
        for k in 0..self.riders.len() {
            let (i, vel) = self.riders[k];
            let s = &b.soldiers[i];
            if s.alive() {
                self.riders[k].1 = s.vel;
            } else if !std::mem::replace(&mut self.settled[i], true) && s.state == SoldierState::Dead {
                self.part(b, i, vel, seen(s.unit));
            }
        }
        for tick in self.tick + 1..=b.tick {
            if self.strays().any(|(_, s)| looks(s, tick)) {
                self.count(b, &seen);
            }
            for k in 0..self.strays.len() {
                let Some(mut s) = self.strays[k] else { continue };
                if looks(&s, tick) {
                    self.look_round(b, &mut s, tick, &seen);
                }
                step(&b.terrain, &mut s);
                self.strays[k] = b.terrain.in_bounds(s.pos).then_some(s);
            }
        }
        self.tick = b.tick;
    }

    /// A rider has died: does his horse run on?
    fn part(&mut self, b: &Battle, i: usize, vel: Vec2, seen: bool) {
        let s = &b.soldiers[i];
        // A charge that throws a man throws his horse as well.
        if !seen || s.thrown != Vec2::ZERO || s.fall.is_some() || hash01(i as u32, 70) >= SHARE {
            return;
        }
        let slot = self.strays.iter().position(Option::is_none).unwrap_or(self.strays.len());
        if slot == HERD || !b.terrain.can_enter(s.pos, true) {
            return;
        }
        if slot == self.strays.len() {
            self.strays.push(None);
        }
        let heading = s.facing.to_angle();
        self.strays[slot] = Some(Stray {
            rider: i,
            pos: s.pos,
            before: s.pos,
            heading,
            toward: heading,
            speed: vel.length(),
            want: GALLOP,
            bolts_until: b.tick + ((3.0 + 5.0 * hash01(i as u32, 72)) / DT) as u64,
            rested: 0.0,
            uneasy: true,
        });
        self.parted[i] = true;
    }

    fn count(&mut self, b: &Battle, seen: &impl Fn(UnitId) -> bool) {
        self.crowd.fill(0);
        for u in b.units.iter().filter(|u| u.alive > 0 && seen(u.id)) {
            for s in u.soldiers.iter().map(|&i| &b.soldiers[i as usize]).filter(|s| s.alive()) {
                if let Some(n) = self.cell(s.pos).and_then(|c| self.crowd.get_mut(c)) {
                    *n = n.saturating_add(1);
                }
            }
        }
        for s in self.strays.iter().flatten() {
            if let Some(n) = self.cell(s.pos).and_then(|c| self.crowd.get_mut(c)) {
                *n = n.saturating_add(1);
            }
        }
    }

    fn cell(&self, p: Vec2) -> Option<usize> {
        (p.x >= 0.0 && p.y >= 0.0 && p.x < self.cols as f32 * CELL).then(|| (p.y / CELL) as usize * self.cols + (p.x / CELL) as usize)
    }

    /// How crowded a place is for a horse that is itself counted at `own`.
    fn others_at(&self, p: Vec2, own: Vec2) -> f32 {
        let cell = self.cell(p);
        let itself = (cell == self.cell(own)) as u32 as f32;
        (cell.and_then(|c| self.crowd.get(c)).map_or(0.0, |&n| n as f32) - itself).max(0.0)
    }

    /// Decides where to go, and how fast.
    fn look_round(&self, b: &Battle, s: &mut Stray, tick: u64, seen: &impl Fn(UnitId) -> bool) {
        let t = &b.terrain;
        let mut away = Vec2::ZERO;
        let mut nearest = f32::INFINITY;
        for u in b.units.iter().filter(|u| u.alive > 0 && seen(u.id)) {
            let from = s.pos - u.centroid;
            let gap = (from.length() - u.radius).max(0.0);
            nearest = nearest.min(gap);
            if gap < 80.0 {
                // More from a fight than from men who only stand there.
                away += from.normalize_or_zero() * if u.in_melee { 2.0 } else { 1.0 } / (6.0 + gap);
            }
        }
        let bolts = tick < s.bolts_until;
        s.uneasy = bolts || nearest < FEARS[2];
        s.want = match nearest {
            _ if bolts => GALLOP,
            // At rest it lets them come closer, or it would never settle.
            d if d < FEARS[0] * if s.speed < 0.3 { 0.7 } else { 1.0 } => GALLOP,
            d if d < FEARS[1] && s.speed > 0.3 => TROT,
            d if d < FEARS[2] && s.speed > 0.3 => WALK,
            _ => 0.0,
        };
        if s.want == 0.0 {
            // It doesn't stop in a ford, nor right beside another.
            if t.kind_at(s.pos) == TerrainKind::ShallowWater {
                s.want = TROT;
            } else if self.strays.iter().flatten().any(|o| o.rider < s.rider && o.pos.distance(s.pos) < ROOM) {
                s.want = WALK;
            } else {
                // Each turns its own way as it comes to a halt.
                s.toward = hash01(s.rider as u32, 74) * TAU;
                return;
            }
        }
        let ahead = s.facing();
        // Every horse has its own idea of where it is safe.
        let own = Vec2::from_angle(hash01(s.rider as u32, 73) * TAU) * 0.25;
        let wish = (away * 14.0 + ahead * 0.6 + own).normalize_or(ahead);
        let worth = |turn: f32| {
            let way = Vec2::from_angle(s.heading + turn);
            let mut worth = way.dot(wish) - 0.16 * turn.abs();
            for (d, weight) in [(2.5, 0.50), (4.5, 0.40), (7.0, 0.28), (10.0, 0.18)] {
                let p = s.pos + way * d;
                worth -= weight * self.others_at(p, s.pos).min(3.0);
                worth -= match t.kind_at(p) {
                    _ if !clear(t, s.pos, p) => 6.0 * weight,
                    TerrainKind::ShallowWater | TerrainKind::Paddy => weight,
                    TerrainKind::Forest => 0.6 * weight,
                    _ => 0.0,
                };
            }
            worth
        };
        let turn = WAYS.into_iter().map(|w| (w, worth(w))).max_by(|a, b| a.1.total_cmp(&b.1)).map_or(0.0, |w| w.0);
        s.toward = s.heading + turn;
        // It pushes its way through men, but doesn't gallop over them.
        if self.others_at(s.pos + ahead * 2.2, s.pos) + self.others_at(s.pos + ahead * 3.8, s.pos) >= 1.0 {
            s.want = s.want.min(TROT);
        }
    }
}

/// Whether it is this horse's turn to look round.
fn looks(s: &Stray, tick: u64) -> bool {
    (tick + s.rider as u64).is_multiple_of(LOOK_EVERY)
}

/// Whether a horse could get from one place to the other. The land goes on
/// beyond the map.
fn clear(t: &Terrain, from: Vec2, to: Vec2) -> bool {
    let steep = || (t.height_at(to) - t.height_at(from)).abs() > 1.1 * from.distance(to).max(0.5);
    !t.in_bounds(to) || t.can_enter(to, true) && !steep()
}

/// A tick's worth of movement.
fn step(t: &Terrain, s: &mut Stray) {
    s.before = s.pos;
    let want = s.want * t.speed_factor(s.pos, true).min(1.0);
    s.speed = if want > s.speed { (s.speed + SPURT * DT).min(want) } else { (s.speed - BRAKE * DT).max(want) };
    if s.speed < 0.05 {
        s.rested += DT;
        return;
    }
    s.rested = 0.0;
    let off = (s.toward - s.heading + PI).rem_euclid(TAU) - PI;
    s.heading += off.clamp(-TURN * DT, TURN * DT);
    let next = s.pos + s.facing() * s.speed * DT;
    if clear(t, s.pos, next) {
        s.pos = next;
    } else {
        // Up against something: it stops and turns on the spot.
        s.speed = (s.speed - 12.0 * DT).max(0.4);
        s.heading += TURN * DT * if off < 0.0 { -1.0 } else { 1.0 };
    }
}

/// Runs in both views.
pub fn roam(session: Res<BattleSession>, mut herd: ResMut<Herd>) {
    let b = &session.battle;
    if herd.is_stale(b) {
        herd.begin(b);
    }
    if herd.tick != b.tick {
        herd.follow(b, |u| session.unit_visible(u));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim_core::mapgen::MapDef;
    use sim_core::{ArmySetup, BattleSetup, DefLibrary, TimeOfDay, Weather};

    fn battle() -> Battle {
        let army = |unit: &str| ArmySetup { name: "Test".into(), color: [1.0; 3], units: vec![unit.into()], no_general: true };
        let setup = BattleSetup {
            map: MapDef::test_field(),
            armies: [army("yari_cavalry"), army("yari_ashigaru")],
            seed: 1,
            weather: Weather::Clear,
            time_of_day: TimeOfDay::Day,
            time_limit_s: 0.0,
            attacker: None,
        };
        Battle::new(setup, DefLibrary::builtin())
    }

    fn kill_riders(b: &mut Battle, many: usize) {
        let riders = b.units[0].soldiers.clone();
        for &i in riders.iter().take(many) {
            b.soldiers[i as usize].state = SoldierState::Dead;
        }
    }

    /// Lets time pass for the horses alone.
    fn pass(herd: &mut Herd, b: &mut Battle, seconds: f32) {
        for _ in 0..(seconds / DT) as u32 {
            b.tick += 1;
            herd.follow(b, |_| true);
        }
    }

    #[test]
    fn some_horses_outlive_their_riders() {
        let mut b = battle();
        let mut herd = Herd::default();
        herd.begin(&b);
        let many = b.units[0].soldiers.len();
        kill_riders(&mut b, many);
        herd.follow(&b, |_| true);
        let share = herd.strays().count() as f32 / many as f32;
        assert!((0.2..0.65).contains(&share), "{share}");
        for (_, s) in herd.strays() {
            assert!(herd.parted(s.rider));
        }
        assert_eq!((0..b.soldiers.len()).filter(|&i| herd.parted(i)).count(), herd.strays().count());
    }

    #[test]
    fn nobody_notices_what_the_player_cannot_see() {
        let mut b = battle();
        let mut herd = Herd::default();
        herd.begin(&b);
        kill_riders(&mut b, 40);
        herd.follow(&b, |_| false);
        assert_eq!(herd.strays().count(), 0);
        // Nor does it change once he looks.
        herd.follow(&b, |_| true);
        assert_eq!(herd.strays().count(), 0);
    }

    #[test]
    fn those_who_died_before_fell_with_their_horses() {
        let mut b = battle();
        kill_riders(&mut b, 40);
        let mut herd = Herd::default();
        herd.begin(&b);
        herd.follow(&b, |_| true);
        assert_eq!(herd.strays().count(), 0);
    }

    #[test]
    fn they_run_from_men_and_then_come_to_rest() {
        let mut b = battle();
        let mut herd = Herd::default();
        herd.begin(&b);
        kill_riders(&mut b, 40);
        herd.follow(&b, |_| true);
        let from: Vec<_> = herd.strays().map(|(_, s)| (s.rider, s.pos)).collect();
        pass(&mut herd, &mut b, 3.0);
        assert!(herd.strays().filter(|(_, s)| s.speed > 5.0).count() * 3 > from.len(), "they bolt");
        pass(&mut herd, &mut b, 90.0);
        let gap = |p: Vec2| b.units.iter().map(|u| p.distance(u.centroid) - u.radius).fold(f32::INFINITY, f32::min);
        let mut grazing = 0;
        for (_, s) in herd.strays() {
            let start = from.iter().find(|f| f.0 == s.rider).unwrap().1;
            assert!(s.pos.distance(start) > 15.0, "{s:?} hardly moved");
            assert!(s.speed == 0.0 && gap(s.pos) > FEARS[1] * 0.8, "{s:?}, {} m from men", gap(s.pos));
            grazing += s.grazes(&b) as usize;
        }
        for (k, a) in herd.strays() {
            assert!(herd.strays().all(|(n, o)| n == k || o.pos.distance(a.pos) > 2.5), "{a:?} stands in another");
        }
        assert!(grazing > 0 || herd.strays().count() == 0);
    }

    #[test]
    fn they_keep_out_of_deep_water() {
        let mut b = battle();
        // A river all along one side of them.
        let (cols, rows) = (b.terrain.cols, b.terrain.rows);
        let y = b.units[0].centroid.y;
        for cy in 0..rows {
            let far = (cy as f32 + 0.5) * b.terrain.cell - y;
            if (20.0..40.0).contains(&far.abs()) {
                b.terrain.kinds[cy * cols..][..cols].fill(TerrainKind::DeepWater);
            }
        }
        let mut herd = Herd::default();
        herd.begin(&b);
        kill_riders(&mut b, 40);
        for _ in 0..40 {
            pass(&mut herd, &mut b, 1.0);
            for (_, s) in herd.strays() {
                assert_ne!(b.terrain.kind_at(s.pos), TerrainKind::DeepWater, "{s:?}");
            }
        }
    }

    /// It is counted among the crowd itself, and once shied from that.
    #[test]
    fn a_horse_is_not_in_its_own_way() {
        let mut b = battle();
        let mut herd = Herd::default();
        herd.begin(&b);
        let i = b.units[0].soldiers.iter().copied().find(|&i| hash01(i, 70) < SHARE).unwrap() as usize;
        b.soldiers[i].state = SoldierState::Dead;
        // Far from anybody, on its way in every direction.
        b.soldiers[i].pos = Vec2::new(120.0, 500.0);
        for k in 0..16 {
            herd.settled[i] = false;
            herd.strays.clear();
            b.soldiers[i].facing = Vec2::from_angle(k as f32 / 16.0 * TAU);
            herd.follow(&b, |_| true);
            pass(&mut herd, &mut b, 2.5);
            let (_, s) = herd.strays().next().expect("one horse");
            assert!(s.speed > 0.95 * GALLOP, "{s:?}");
        }
    }

    #[test]
    fn a_full_herd_takes_no_more() {
        let mut b = battle();
        let mut herd = Herd::default();
        herd.begin(&b);
        for i in 0..b.soldiers.len() {
            b.soldiers[i].state = SoldierState::Dead;
            herd.part(&b, i, Vec2::ZERO, true);
        }
        assert!(herd.strays.len() <= HERD);
    }
}
