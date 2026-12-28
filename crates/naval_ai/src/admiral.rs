//! How the admiral decides.
use naval_core::math::{safe_norm, Vec2};
use naval_core::*;
use rand::{RngExt, SeedableRng};
use rand_chacha::ChaCha8Rng;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Difficulty {
    Easy,
    #[default]
    Normal,
    Hard,
}

impl Difficulty {
    pub const ALL: [Difficulty; 3] = [Difficulty::Easy, Difficulty::Normal, Difficulty::Hard];

    pub fn label(self) -> &'static str {
        match self {
            Difficulty::Easy => "Easy",
            Difficulty::Normal => "Normal",
            Difficulty::Hard => "Hard",
        }
    }
    /// Ticks between decisions.
    fn interval(self) -> u64 {
        match self {
            Difficulty::Easy => 160,
            Difficulty::Normal => 70,
            Difficulty::Hard => 30,
        }
    }
    /// By how much its boarders must outweigh the crew they attack.
    fn caution(self) -> f32 {
        match self {
            Difficulty::Easy => 0.5,
            Difficulty::Normal => 0.8,
            Difficulty::Hard => 1.25,
        }
    }
    /// How far off its judgement of a target may be, as a share.
    fn error(self) -> f32 {
        match self {
            Difficulty::Easy => 0.9,
            Difficulty::Normal => 0.25,
            Difficulty::Hard => 0.0,
        }
    }
}

/// An enemy as this side knows it.
struct Foe {
    id: ShipId,
    pos: Vec2,
    crew: f32,
    cost: f32,
}

pub struct Admiral {
    side: u8,
    difficulty: Difficulty,
    rng: ChaCha8Rng,
    /// The fleets have met; from here on every ship has its own enemy.
    engaged: bool,
    /// What each ship was last told, so as not to repeat it.
    told: Vec<Option<NavalCommand>>,
}

/// Distance at which formation is given up for the fight, and at which a
/// defender comes out.
const MEET: f32 = 400.0;
const SALLY: f32 = 420.0;

impl Admiral {
    pub fn new(side: u8, difficulty: Difficulty, seed: u64) -> Admiral {
        Admiral { side, difficulty, rng: ChaCha8Rng::seed_from_u64(seed ^ (side as u64 + 0xAD)), engaged: false, told: vec![] }
    }

    /// Draws up the fleet, big ships in the middle and forward.
    fn deploy(&self, b: &NavalBattle) -> Vec<NavalCommand> {
        if self.difficulty == Difficulty::Easy {
            return vec![];
        }
        let (lo, hi) = b.map().deploy_zone(self.side);
        let facing = if self.side == 0 { Vec2::Y } else { -Vec2::Y };
        let ids: Vec<ShipId> = b.ships.iter().filter(|s| s.side == self.side).map(|s| s.id).collect();
        let (first, second) = ids.split_at(ids.len().min(10));
        let mut out = vec![];
        for (ships, back) in [(first, 0.0), (second, 75.0)] {
            let at = Vec2::new((lo.x + hi.x) * 0.5, if self.side == 0 { hi.y - 35.0 } else { lo.y + 35.0 }) - facing * back;
            for p in b.place(ships, Formation::Abreast, at, facing) {
                out.push(NavalCommand::Deploy { ship: p.ship, pos: p.dest.clamp(lo, hi), facing });
            }
        }
        out
    }

    fn foes(&self, b: &NavalBattle) -> Vec<Foe> {
        let side = self.side as usize;
        b.ships
            .iter()
            .filter(|s| s.side != self.side && s.in_the_fight())
            .filter_map(|s| {
                let pos = b.last_seen[side][s.id as usize]?;
                // Its crew can only be counted while it is in sight.
                let crew = if b.ship_visible(self.side, s.id) { s.crew } else { s.crew_max } as f32;
                Some(Foe { id: s.id, pos, crew, cost: b.def_of(s.id).cost as f32 })
            })
            .collect()
    }

    fn tell(&mut self, out: &mut Vec<NavalCommand>, ship: ShipId, cmd: NavalCommand) {
        let last = &mut self.told[ship as usize];
        let same = match (&*last, &cmd) {
            (Some(NavalCommand::Move { dest: a, .. }), NavalCommand::Move { dest: b, .. }) => a.distance(*b) < 15.0,
            (Some(a), b) => a == b,
            _ => false,
        };
        if !same {
            *last = Some(cmd.clone());
            out.push(cmd);
        }
    }

    /// Brings the fleet on in formation.
    fn advance(&mut self, b: &NavalBattle, mine: &[ShipId], foes: &[Foe], out: &mut Vec<NavalCommand>) {
        let middle = |of: &mut dyn Iterator<Item = Vec2>| {
            let (sum, n) = of.fold((Vec2::ZERO, 0), |(s, n), p| (s + p, n + 1));
            sum / n.max(1) as f32
        };
        let own = middle(&mut mine.iter().map(|&s| b.ships[s as usize].pos));
        let goal = if foes.is_empty() {
            // Where the enemy must have started from.
            let (lo, hi) = b.map().deploy_zone(1 - self.side);
            (lo + hi) * 0.5
        } else {
            middle(&mut foes.iter().map(|f| f.pos))
        };
        let near = foes.iter().flat_map(|f| mine.iter().map(move |&s| b.ships[s as usize].pos.distance(f.pos))).fold(f32::MAX, f32::min);
        let defends = b.setup.attacker == Some(1 - self.side);
        if near < if defends { SALLY } else { MEET } {
            self.engaged = true;
            return;
        }
        if defends {
            return;
        }
        let ahead = safe_norm(goal - own, Vec2::Y);
        // With the tide against it, it waits for the turn, if that isn't far off.
        if self.difficulty == Difficulty::Hard && b.sea.has_tide() && b.time_s() < 400.0 {
            let run = b.sea.current_at(own + ahead * 150.0, b.time_s()).dot(ahead);
            if run < -0.5 && near < 600.0 {
                return;
            }
        }
        // A bound at a time, so that the slow keep up with the quick.
        let formation = if mine.len() >= 5 { Formation::CraneWing } else { Formation::Abreast };
        let step = 110.0f32.min(own.distance(goal));
        for p in b.place(mine, formation, own + ahead * step, ahead) {
            self.tell(out, p.ship, NavalCommand::Move { ship: p.ship, dest: p.dest, facing: Some(ahead), queue: false });
        }
        let wind = b.sea.wind.dot(ahead);
        for &s in mine {
            let sail = wind > 0.3 && near > 350.0 || near == f32::MAX && wind > 0.3;
            if b.ships[s as usize].sail != sail {
                out.push(NavalCommand::SetSail { ship: s, on: sail });
            }
        }
    }

    /// Gives every ship an enemy.
    fn assign(&mut self, b: &NavalBattle, mine: &[ShipId], foes: &[Foe], out: &mut Vec<NavalCommand>) {
        // Blades and cost already sent against each foe.
        let mut sent: Vec<(f32, f32)> = vec![(0.0, 0.0); foes.len()];
        let mut order: Vec<ShipId> = mine.to_vec();
        order.sort_by(|a, c| b.def_of(*c).cost.cmp(&b.def_of(*a).cost).then(a.cmp(c)));
        for id in order {
            let s = &b.ships[id as usize];
            let (def, deck) = (b.def_of(id), b.deck_of(id));
            let mut best: Option<(f32, usize)> = None;
            for (k, f) in foes.iter().enumerate() {
                let dist = s.pos.distance(f.pos);
                let t = &b.ships[f.id as usize];
                // Hard: whoever is near, before he finds friends. It counts for more
                // than what he is worth.
                let mut score = f.cost.sqrt() / (dist + 60.0).powf(if self.difficulty == Difficulty::Hard { 2.0 } else { 1.0 });
                // Enough is enough; but a big ship needs several.
                let load = sent[k].1 / f.cost;
                if self.difficulty != Difficulty::Easy {
                    if load > 1.4 {
                        score *= 0.45;
                    }
                    if t.flagship {
                        score *= 1.25;
                    }
                    if t.spirit == Spirit::Fleeing {
                        score *= 0.25;
                    }
                }
                // Changing one's mind costs time.
                if matches!(s.order, Order::Attack { target, .. } if target == f.id) {
                    score *= 1.5;
                }
                if b.grapples.iter().any(|g| g.other(id) == Some(f.id)) {
                    score *= 20.0;
                }
                score *= 1.0 + self.difficulty.error() * self.rng.random_range(-0.5..0.5);
                if best.is_none_or(|x| score > x.0) {
                    best = Some((score, k));
                }
            }
            let Some((_, k)) = best else { continue };
            let f = &foes[k];
            let t = &b.ships[f.id as usize];
            let men = |id: ShipId, blades: bool| {
                let r = &b.ships[id as usize].men;
                b.men[r.start as usize..r.end as usize].iter().filter(|m| m.fit() && (!blades || m.arm == Arm::Blade)).count() as f32
            };
            let blades = men(id, true);
            // Those who climb aboard meet the whole crew, a high side counts for the defence.
            let climb = (b.deck_of(f.id).deck - deck.deck).max(0.0);
            let odds = (sent[k].0 + blades) / (f.crew * 0.55 * (1.0 + climb * 0.13)).max(1.0);
            let throwers = def.crew.bombers * 2 >= def.crew.blades
                && b.men[s.men.start as usize..s.men.end as usize].iter().any(|m| m.fit() && m.bombs > 0);
            let need = if s.flagship { 1.5 * self.difficulty.caution() } else { self.difficulty.caution() };
            let now = matches!(s.order, Order::Attack { board: true, target } if target == f.id);
            // Once begun, it is seen through unless it goes badly wrong.
            let board =
                blades >= 3.0 && odds > if now { need * 0.6 } else { need } && t.fire < 0.35 && (!throwers || climb < 1.0) && s.fire < 0.4;
            sent[k].1 += def.cost as f32;
            if board {
                sent[k].0 += blades;
            }
            self.tell(out, id, NavalCommand::Attack { ship: id, target: f.id, board, queue: false });
            let dist = s.pos.distance(f.pos);
            // Rowing hard brings the ships on one by one and tired. Only the
            // hot-headed do it; boarders row hard for the last stretch anyway.
            let hard = self.difficulty == Difficulty::Easy && dist < 300.0 && s.stamina > if s.row_hard { 0.05 } else { 0.4 };
            if hard != s.row_hard {
                out.push(NavalCommand::SetRowHard { ship: id, on: hard });
            }
            // Fire is for what they don't mean to take, and doesn't take to iron.
            let burn = !board && b.def_of(f.id).burns > 0.5 && b.setup.weather == Weather::Clear && dist < 130.0;
            if burn != s.fire_arrows && self.difficulty != Difficulty::Easy {
                out.push(NavalCommand::FireArrows { ship: id, on: burn });
            }
            if s.sail {
                out.push(NavalCommand::SetSail { ship: id, on: false });
            }
            // Away from a prize that burns.
            let ablaze = b.grapples.iter().filter_map(|g| g.other(id)).any(|o| b.ships[o as usize].fire > 0.55);
            if ablaze && !s.boarded() && s.crew == s.aboard[self.side as usize] {
                out.push(NavalCommand::CutLoose { ship: id });
                self.told[id as usize] = None;
            }
        }
        if let Some(f) = b.flagship(self.side).filter(|f| f.active() && f.drum_cooldown <= 0.0) {
            let shaken =
                b.ships.iter().filter(|s| s.side == self.side && s.active() && s.morale < 45.0 && s.pos.distance(f.pos) < 250.0).count();
            if shaken > 0 && self.difficulty != Difficulty::Easy {
                out.push(NavalCommand::Drum { ship: f.id });
            }
        }
    }
}

impl Commander for Admiral {
    fn side(&self) -> u8 {
        self.side
    }

    fn command(&mut self, b: &NavalBattle) -> Vec<NavalCommand> {
        if self.told.len() != b.ships.len() {
            self.told = vec![None; b.ships.len()];
        }
        if b.phase == Phase::Deployment {
            return self.deploy(b);
        }
        if b.phase != Phase::Battle || !(b.tick + self.side as u64 * 7).is_multiple_of(self.difficulty.interval()) {
            return vec![];
        }
        // A ship that has done what it was told needs telling again.
        for s in &b.ships {
            if s.order == Order::Idle {
                self.told[s.id as usize] = None;
            }
        }
        let mine: Vec<ShipId> = b.ships.iter().filter(|s| s.side == self.side && s.active()).map(|s| s.id).collect();
        let foes = self.foes(b);
        let mut out = vec![];
        if mine.is_empty() {
            return out;
        }
        if self.engaged && foes.iter().all(|f| mine.iter().all(|&s| b.ships[s as usize].pos.distance(f.pos) > 500.0)) {
            self.engaged = false;
        }
        if !self.engaged {
            self.advance(b, &mine, &foes, &mut out);
        }
        if self.engaged {
            self.assign(b, &mine, &foes, &mut out);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn battle(a: &[&str], c: &[&str], attacker: Option<u8>) -> NavalBattle {
        let fleet = |s: &[&str]| FleetSetup { name: "Fleet".into(), color: [1.0; 3], ships: s.iter().map(|s| s.to_string()).collect() };
        let setup = NavalSetup {
            map: SeaMap::open(1400.0, 1300.0),
            fleets: [fleet(a), fleet(c)],
            seed: 5,
            weather: Weather::Clear,
            time_of_day: TimeOfDay::Day,
            time_limit_s: 0.0,
            attacker,
        };
        NavalBattle::new(setup, ShipLibrary::builtin())
    }

    fn fight(b: &mut NavalBattle, admirals: &mut [Admiral], seconds: u32) {
        for a in admirals.iter_mut() {
            for c in a.command(b) {
                b.issue(a.side(), c).expect("deploys where it may");
            }
        }
        b.issue(0, NavalCommand::StartBattle).unwrap();
        for _ in 0..seconds * TICK_HZ {
            for a in admirals.iter_mut() {
                for c in a.command(b) {
                    b.issue(a.side(), c).expect("gives only orders that can be obeyed");
                }
            }
            b.step();
            if b.phase == Phase::Ended {
                return;
            }
        }
    }

    #[test]
    fn two_admirals_fight_it_out() {
        let ships = ["atakebune", "sekibune", "sekibune", "kobaya", "kobaya", "kobaya"];
        let mut b = battle(&ships, &ships, None);
        fight(&mut b, &mut [Admiral::new(0, Difficulty::Hard, 1), Admiral::new(1, Difficulty::Normal, 1)], 1800);
        assert_eq!(b.phase, Phase::Ended, "still at it after half an hour");
        assert!(b.log.iter().any(|l| matches!(l.cmd, NavalCommand::Attack { board: true, .. })));
    }

    #[test]
    fn a_defender_waits_for_the_attacker() {
        let mut b = battle(&["sekibune", "sekibune"], &["sekibune", "sekibune"], Some(0));
        fight(&mut b, &mut [Admiral::new(1, Difficulty::Hard, 1)], 60);
        assert!(b.log.iter().all(|l| !matches!(l.cmd, NavalCommand::Move { .. } | NavalCommand::Attack { .. })));
    }
}
