//! `headless duel`: measures one AI against another fairly.
//!
//!   headless duel --a hard --b base:hard [--seeds 40] [--map STEM] [--budget 9000] [--seed 1] [--weather rain|fog]
//!
//! Each seed gives one map and one army. South attacks with it; North defends
//! with a smaller one of the same mix, as a defender's budget allows
//! (`--attacker-more PERCENT` for another difference; it was 50 up to v4). The pair is
//! played twice with the AIs swapped, so each plays both roles. A's score counts
//! a win as 1 and a draw as 0.5. Battles run in parallel. The intervals come from
//! drawing the seeds again, both battles of a seed together.
//!
//! An AI is `easy|normal|hard` (the current `ai` crate), `v2:easy|...` or
//! `v4:`, `v3:` and `base:` (the frozen `ai_baseline*` crates).
//! `hard/cunning` is Hard with that personality.
//! `--params FILE` gives A other numbers (see `ai::AiParams`).
use crate::cli::wrong;
use crate::stats::grouped_ci;
use rayon::prelude::*;
use sim_core::*;

/// Which generation of the AI plays.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Version {
    Current,
    /// `ai_baseline`: before there were attackers and defenders.
    Base,
    /// `ai_baseline_v2`: the last one with fixed rules for its plans.
    V2,
    /// `ai_baseline_v3`: the last one without a tactical layer.
    V3,
    /// `ai_baseline_v4`: the last one whose charges don't arrive together.
    V4,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Spec {
    pub version: Version,
    pub level: u8, // 0 easy, 1 normal, 2 hard
    /// Whose character the current AI has.
    pub personality: ai::Personality,
    /// Numbers for the current AI instead of its own.
    pub params: Option<ai::AiParams>,
}

impl Spec {
    pub fn parse(s: &str) -> Spec {
        let (version, lvl) = match s.split_once(':') {
            Some(("base", r)) => (Version::Base, r),
            Some(("v2", r)) => (Version::V2, r),
            Some(("v3", r)) => (Version::V3, r),
            Some(("v4", r)) => (Version::V4, r),
            Some((other, _)) => wrong(format_args!("no AI '{other}:' in '{s}': base, v2, v3 or v4")),
            None => (Version::Current, s),
        };
        let (lvl, name) = lvl.split_once('/').unwrap_or((lvl, "balanced"));
        let personality = ai::Personality::parse(name).unwrap_or_else(|| wrong(format_args!("no personality '{name}'")));
        let level = match lvl {
            "easy" => 0,
            "normal" => 1,
            "hard" => 2,
            other => wrong(format_args!("no difficulty '{other}' in '{s}': easy, normal or hard")),
        };
        Spec { version, level, personality, params: None }
    }
    pub fn label(&self) -> String {
        let version = match self.version {
            Version::Current => "",
            Version::Base => "base:",
            Version::V2 => "v2:",
            Version::V3 => "v3:",
            Version::V4 => "v4:",
        };
        let own = if self.params.is_some() { "*" } else { "" };
        let who = match self.personality {
            ai::Personality::Balanced => String::new(),
            p => format!("/{}", p.label().to_lowercase()),
        };
        format!("{version}{}{who}{own}", ["easy", "normal", "hard"][self.level as usize])
    }
}

/// Any of the AIs behind one interface.
#[derive(Clone)]
pub enum Commander {
    New(Box<ai::AiCommander>),
    Base(ai_baseline::AiCommander),
    V2(ai_baseline_v2::AiCommander),
    V3(Box<ai_baseline_v3::AiCommander>),
    V4(Box<ai_baseline_v4::AiCommander>),
}

/// The same expression for whichever AI it is.
macro_rules! each {
    ($c:expr, $a:ident => $e:expr) => {
        match $c {
            Commander::New($a) => $e,
            Commander::Base($a) => $e,
            Commander::V2($a) => $e,
            Commander::V3($a) => $e,
            Commander::V4($a) => $e,
        }
    };
}

impl Commander {
    pub fn new(spec: &Spec, side: u8, seed: u64) -> Self {
        let level = spec.level as usize;
        match spec.version {
            Version::Current => {
                let d = [ai::Difficulty::Easy, ai::Difficulty::Normal, ai::Difficulty::Hard][level];
                let mut cfg = ai::AiConfig { personality: spec.personality, ..ai::AiConfig::new(d) };
                if let Some(p) = &spec.params {
                    cfg.params = p.clone();
                }
                Commander::New(Box::new(ai::AiCommander::new(side, cfg, seed)))
            }
            Version::Base => {
                use ai_baseline::*;
                let difficulty = [Difficulty::Easy, Difficulty::Normal, Difficulty::Hard][level];
                Commander::Base(AiCommander::new(side, AiConfig { difficulty, cheat_vision: false }, seed))
            }
            Version::V2 => {
                use ai_baseline_v2::*;
                let difficulty = [Difficulty::Easy, Difficulty::Normal, Difficulty::Hard][level];
                Commander::V2(AiCommander::new(side, AiConfig { difficulty, cheat_vision: false }, seed))
            }
            Version::V3 => {
                use ai_baseline_v3::*;
                let d = [Difficulty::Easy, Difficulty::Normal, Difficulty::Hard][level];
                let personality = Personality::parse(&spec.personality.label().to_lowercase()).unwrap_or(Personality::Balanced);
                Commander::V3(Box::new(AiCommander::new(side, AiConfig { personality, ..AiConfig::new(d) }, seed)))
            }
            Version::V4 => {
                use ai_baseline_v4::*;
                let d = [Difficulty::Easy, Difficulty::Normal, Difficulty::Hard][level];
                let personality = Personality::parse(&spec.personality.label().to_lowercase()).unwrap_or(Personality::Balanced);
                Commander::V4(Box::new(AiCommander::new(side, AiConfig { personality, ..AiConfig::new(d) }, seed)))
            }
        }
    }
    pub fn side(&self) -> u8 {
        each!(self, a => a.side)
    }
    pub fn deploy(&mut self, b: &mut Battle) {
        each!(self, a => a.deploy(b))
    }
    pub fn think(&mut self, b: &Battle) -> Vec<Command> {
        each!(self, a => a.think(b))
    }
    pub fn thoughts(&self) -> Vec<String> {
        each!(self, a => a.thoughts.clone())
    }
    /// Its latest forecast for a charge.
    pub fn odds(&self) -> Option<f32> {
        match self {
            Commander::New(a) => a.odds,
            _ => None,
        }
    }
    /// The manoeuvres it tried, and how they ended.
    pub fn manoeuvres(&self) -> Vec<(String, String)> {
        match self {
            Commander::New(a) => a.outcomes.iter().map(|(g, why)| (g.label().to_string(), why.to_string())).collect(),
            _ => Vec::new(),
        }
    }
    pub fn plan_label(&self) -> String {
        each!(self, a => a.plan.label().to_string())
    }
}

/// Per-battle measurements for one side.
#[derive(Clone, Default, Debug)]
pub struct SideStats {
    /// Share of non-cavalry unit-time spent with the unit centre in forest
    /// while not in melee (marching through woods).
    pub forest_time: f32,
    /// How its horsemen got about while not fleeing: seconds of units at a walk, trot,
    /// canter and gallop.
    pub gaits: [f32; 4],
    /// How tired horsemen were when they got into melee, added up, and how often they did.
    pub horse_tired: (f32, u32),
    /// Share of the side's soldiers lost.
    pub losses: f32,
    pub plans: Vec<String>,
    pub manoeuvres: Vec<(String, String)>,
}

pub struct DuelResult {
    pub reason: String,
    pub winner: Option<u8>,
    pub duration: f32,
    pub timeout: bool,
    pub hash: u64,
    pub stats: [SideStats; 2],
}

pub fn play(setup: BattleSetup, defs: DefLibrary, south: &Spec, north: &Spec) -> DuelResult {
    play_traced(setup, defs, south, north, 0)
}

/// One line about each side: who still fights, who shoots, and how close they are.
fn brief(b: &Battle) -> String {
    let side = |s: u8| {
        let mine = || b.units.iter().filter(move |u| u.side == s && !u.is_general);
        let active = || mine().filter(|u| u.is_active());
        let class = |u: &Unit| b.defs.defs[u.def].class;
        let bows = |u: &&Unit| class(u) == UnitClass::MissileInfantry && b.unit_ammo(u.id as usize) > 0;
        let power: f32 = active().map(|u| u.alive as f32 * b.defs.defs[u.def].power()).sum();
        let all: f32 = mine().map(|u| u.initial as f32 * b.defs.defs[u.def].power()).sum();
        let front = active().map(|u| if s == 0 { u.centroid.y } else { -u.centroid.y }).fold(f32::MIN, f32::max).abs();
        format!(
            "{} {:>3.0}% fit | archers {:>2} ({:>2} shoot, {:>2} walk) | foot {:>2} ({} fight) | horse {} | flee {:>2} | front y={front:.0}",
            ["S", "N"][s as usize],
            power / all * 100.0,
            active().filter(bows).count(),
            active().filter(bows).filter(|u| u.fired_recently > 0.0).count(),
            active().filter(bows).filter(|u| u.marching).count(),
            active().filter(|u| !bows(u) && !class(u).is_cavalry()).count(),
            active().filter(|u| !bows(u) && u.in_melee).count(),
            active().filter(|u| class(u).is_cavalry()).count(),
            mine().filter(|u| u.alive > 0 && u.is_routing()).count(),
        )
    };
    format!("{}\n  {}", side(0), side(1))
}

/// `trace_every` > 0 prints every unit each that many seconds.
pub fn play_traced(setup: BattleSetup, defs: DefLibrary, south: &Spec, north: &Spec, trace_every: u64) -> DuelResult {
    let seed = setup.seed;
    let mut b = Battle::new(setup, defs);
    let mut ais = [Commander::new(south, 0, seed), Commander::new(north, 1, seed + 1)];
    for ai in ais.iter_mut() {
        ai.deploy(&mut b);
    }
    b.issue(0, Command::StartBattle).unwrap();
    let mut forest = [0u64; 2];
    let mut samples = [0u64; 2];
    let mut gaits = [[0.0f32; 4]; 2];
    let mut tired = [(0.0f32, 0u32); 2];
    let mut fought = vec![false; b.units.len()];
    let mut plans: [Vec<String>; 2] = Default::default();
    while b.phase == Phase::Battle {
        for ai in ais.iter_mut() {
            for c in ai.think(&b) {
                let _ = b.issue(ai.side(), c);
            }
        }
        b.step();
        if trace_every > 0 && b.tick.is_multiple_of(20 * trace_every) {
            println!(
                "===== t={:.0}s  plans: S {} / N {}  odds {:?}",
                b.time_s(),
                ais[0].plan_label(),
                ais[1].plan_label(),
                [0, 1].map(|s: usize| ais[s].odds())
            );
            for (s, ai) in ais.iter().enumerate() {
                println!("  thoughts {}: {:?}", ["S", "N"][s], ai.thoughts().iter().rev().take(3).collect::<Vec<_>>());
            }
            println!("  {}", brief(&b));
            for u in b.units.iter().filter(|u| u.alive > 0 && !std::env::args().any(|a| a == "--brief")) {
                println!(
                    "  s{} {:<22} {:>3}/{:<3} {:<9} mor {:>5.1} fat {:.2} melee {:<5} vis-by-enemy {:<5} ({:>4.0},{:>4.0}) {:?}",
                    u.side,
                    u.name,
                    u.alive,
                    u.initial,
                    u.morale_state.label(),
                    u.morale,
                    u.fatigue,
                    u.in_melee,
                    b.visible[1 - u.side as usize][u.id as usize],
                    u.centroid.x,
                    u.centroid.y,
                    u.order
                );
            }
        }
        if b.tick.is_multiple_of(20) {
            for u in b.units.iter().filter(|u| u.is_active() && b.def_of(u.id).class.is_cavalry()) {
                let s = u.side as usize;
                if u.in_melee && !fought[u.id as usize] {
                    tired[s] = (tired[s].0 + u.fatigue, tired[s].1 + 1);
                }
                fought[u.id as usize] = u.in_melee;
                let at = match b.pace(u.id) {
                    _ if u.in_melee => continue,
                    Pace::Standing => continue,
                    Pace::Walking => 0,
                    Pace::Trotting => 1,
                    Pace::Cantering => 2,
                    Pace::Running => 3,
                };
                gaits[s][at] += 20.0 / TICK_HZ as f32;
            }
            for u in b.units.iter().filter(|u| u.is_active() && !u.in_melee) {
                let class = b.defs.defs[u.def].class;
                if class.is_cavalry() || class == UnitClass::General {
                    continue;
                }
                let s = u.side as usize;
                samples[s] += 1;
                if b.terrain.kind_at(u.centroid) == TerrainKind::Forest {
                    forest[s] += 1;
                }
            }
            for (s, ai) in ais.iter().enumerate() {
                let p = ai.plan_label();
                if plans[s].last() != Some(&p) {
                    plans[s].push(p);
                }
            }
        }
    }
    let r = b.result.clone().unwrap();
    let mut stats: [SideStats; 2] = Default::default();
    for s in 0..2 {
        let (lost, total) =
            b.units.iter().filter(|u| u.side as usize == s).fold((0, 0), |(l, t), u| (l + u.initial - u.alive, t + u.initial));
        stats[s] = SideStats {
            forest_time: forest[s] as f32 / samples[s].max(1) as f32,
            gaits: gaits[s],
            horse_tired: tired[s],
            losses: lost as f32 / total.max(1) as f32,
            plans: std::mem::take(&mut plans[s]),
            manoeuvres: ais[s].manoeuvres(),
        };
    }
    DuelResult {
        reason: r.reason.clone(),
        winner: r.winner,
        duration: r.duration_s,
        timeout: r.reason.contains("Time"),
        hash: b.state_hash(),
        stats,
    }
}

/// A battle in progress with both its generals: a copy goes on exactly like the
/// original, unless it is given other luck or other orders.
#[derive(Clone)]
pub struct Game {
    pub b: Battle,
    pub ais: [Commander; 2],
}

impl Game {
    pub fn new(setup: BattleSetup, defs: DefLibrary, south: &Spec, north: &Spec) -> Game {
        let seed = setup.seed;
        let mut b = Battle::new(setup, defs);
        let mut ais = [Commander::new(south, 0, seed), Commander::new(north, 1, seed + 1)];
        ais.iter_mut().for_each(|a| a.deploy(&mut b));
        let _ = b.issue(0, Command::StartBattle);
        Game { b, ais }
    }

    pub fn step(&mut self) {
        for ai in self.ais.iter_mut() {
            for c in ai.think(&self.b) {
                let _ = self.b.issue(ai.side(), c);
            }
        }
        self.b.step();
    }

    /// Plays on for so long, or to the end.
    pub fn run(&mut self, seconds: f32) {
        let until = self.b.tick + (seconds * TICK_HZ as f32) as u64;
        while self.b.phase == Phase::Battle && self.b.tick < until {
            self.step();
        }
    }
}

pub struct Summary {
    pub score: f32,
    pub ci95: f32,
    /// B's losses minus A's, as shares of their armies, with its interval. It
    /// tells two AIs apart with fewer battles than who won does.
    pub margin: f32,
    pub margin_ci95: f32,
    pub wins: u32,
    pub draws: u32,
    pub losses: u32,
    pub timeouts: u32,
    pub avg_duration: f32,
    pub forest: [f32; 2],
    /// See `SideStats`, added up.
    pub gaits: [[f32; 4]; 2],
    pub horse_tired: [(f32, u32); 2],
    pub loss_rate: [f32; 2],
    pub plan_counts: [std::collections::BTreeMap<String, u32>; 2],
    /// A's score as the attacker and as the defender: (score sum, battles).
    pub by_role: [(f32, u32); 2],
    /// A's score by the set of plans A used in that battle: (score sum, battles).
    pub by_plan: std::collections::BTreeMap<String, (f32, u32)>,
    /// The same by manoeuvre, and how often each ended in which way.
    pub by_manoeuvre: std::collections::BTreeMap<String, (f32, u32)>,
    pub outcomes: std::collections::BTreeMap<(String, String), u32>,
}

/// The defender's share of an attacking army, with the same mix of units.
pub fn defenders(attackers: &[String]) -> Vec<String> {
    share_of(attackers, 100.0 / (100 + attacker_more()) as f32)
}

/// By how many percent the attacker's army is bigger: as in the game, unless
/// `--attacker-more` says otherwise.
pub fn attacker_more() -> u32 {
    let args: Vec<String> = std::env::args().collect();
    let given = args.iter().position(|a| a == "--attacker-more").and_then(|i| args.get(i + 1));
    given.map_or(ATTACKER_MORE, |v| v.parse().unwrap_or_else(|_| wrong(format_args!("--attacker-more: '{v}' isn't a whole number"))))
}

/// A smaller army with the same mix of units.
pub fn share_of(army: &[String], share: f32) -> Vec<String> {
    let n = ((army.len() as f32 * share + 1e-3) as usize).clamp(1, army.len());
    (0..n).map(|i| army[i * army.len() / n].clone()).collect()
}

/// Plays every seed twice (sides swapped). Index 0 of the arrays is A.
pub fn duel(
    maps: &[(String, MapDef)],
    defs: &DefLibrary,
    a: &Spec,
    b: &Spec,
    seeds: u64,
    seed0: u64,
    budget: u32,
    make_setup: impl Fn(MapDef, &DefLibrary, u32, u64) -> BattleSetup + Sync,
) -> Summary {
    // Mirror (default): both armies have the same mix of units.
    // `--asym`: the seed's two different armies.
    let asym = std::env::args().any(|a| a == "--asym");
    // An AI against itself would play the same battle again when swapped.
    let swaps: &[bool] = if a == b { &[false] } else { &[false, true] };
    let jobs: Vec<(u64, bool)> = (0..seeds).flat_map(|k| swaps.iter().map(move |&w| (seed0 + k, w))).collect();
    let list = std::env::args().any(|a| a == "--list");
    let results: Vec<(bool, DuelResult)> = jobs
        .par_iter()
        .map(|&(seed, swapped)| {
            let (_, map) = &maps[(seed as usize) % maps.len()];
            let mut setup = make_setup(map.clone(), defs, budget, seed);
            if !asym {
                setup.armies[1].units = defenders(&setup.armies[0].units);
            }
            let (south, north) = if swapped { (b, a) } else { (a, b) };
            (swapped, play(setup, defs.clone(), south, north))
        })
        .collect();
    let mut s = Summary {
        score: 0.0,
        ci95: 0.0,
        margin: 0.0,
        margin_ci95: 0.0,
        wins: 0,
        draws: 0,
        losses: 0,
        timeouts: 0,
        avg_duration: 0.0,
        forest: [0.0; 2],
        gaits: [[0.0; 4]; 2],
        horse_tired: [(0.0, 0); 2],
        loss_rate: [0.0; 2],
        plan_counts: Default::default(),
        by_role: Default::default(),
        by_plan: Default::default(),
        by_manoeuvre: Default::default(),
        outcomes: Default::default(),
    };
    let mut scores = Vec::new();
    let mut margins = Vec::new();
    for ((seed, _), (swapped, r)) in jobs.iter().zip(&results) {
        let a_side = if *swapped { 1u8 } else { 0 };
        if list {
            let res = match r.winner {
                Some(w) if w == a_side => "A wins",
                Some(_) => "B wins",
                None => "draw",
            };
            println!(
                "seed {seed:<3} {:<15} A={} {res:<6} {:>5.0}s lostA {:>3.0}% lostB {:>3.0}% {:016x} {}",
                maps[(*seed as usize) % maps.len()].0,
                if *swapped { "N" } else { "S" },
                r.duration,
                r.stats[a_side as usize].losses * 100.0,
                r.stats[1 - a_side as usize].losses * 100.0,
                r.hash,
                r.reason
            );
        }
        let sc = match r.winner {
            Some(w) if w == a_side => {
                s.wins += 1;
                1.0
            }
            Some(_) => {
                s.losses += 1;
                0.0
            }
            None => {
                s.draws += 1;
                0.5
            }
        };
        scores.push((*seed, sc));
        margins.push((*seed, r.stats[1 - a_side as usize].losses - r.stats[a_side as usize].losses));
        let role = &mut s.by_role[a_side as usize]; // South attacks
        role.0 += sc;
        role.1 += 1;
        let key =
            r.stats[a_side as usize].plans.iter().filter(|p| p.as_str() != "Advance in line").cloned().collect::<Vec<_>>().join(" > ");
        let key = if key.is_empty() { "Advance in line only".to_string() } else { key };
        let e = s.by_plan.entry(key).or_default();
        e.0 += sc;
        e.1 += 1;
        let tried = &r.stats[a_side as usize].manoeuvres;
        for goal in tried.iter().map(|t| &t.0).collect::<std::collections::BTreeSet<_>>() {
            let e = s.by_manoeuvre.entry(goal.clone()).or_default();
            e.0 += sc;
            e.1 += 1;
        }
        for t in tried {
            *s.outcomes.entry(t.clone()).or_default() += 1;
        }
        s.timeouts += r.timeout as u32;
        s.avg_duration += r.duration;
        for who in 0..2 {
            let side = if who == 0 { a_side } else { 1 - a_side } as usize;
            s.forest[who] += r.stats[side].forest_time;
            for (sum, x) in s.gaits[who].iter_mut().zip(r.stats[side].gaits) {
                *sum += x;
            }
            s.horse_tired[who].0 += r.stats[side].horse_tired.0;
            s.horse_tired[who].1 += r.stats[side].horse_tired.1;
            s.loss_rate[who] += r.stats[side].losses;
            for p in &r.stats[side].plans {
                *s.plan_counts[who].entry(p.clone()).or_default() += 1;
            }
        }
    }
    let n = scores.len() as f32;
    (s.score, s.ci95) = grouped_ci(&scores);
    (s.margin, s.margin_ci95) = grouped_ci(&margins);
    s.avg_duration /= n;
    for who in 0..2 {
        s.forest[who] /= n;
        s.loss_rate[who] /= n;
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_smaller_army_has_the_same_mix() {
        let army: Vec<String> = ["spear", "sword", "bow"].iter().flat_map(|u| vec![u.to_string(); 6]).collect();
        let small = share_of(&army, 2.0 / 3.0);
        for u in ["spear", "sword", "bow"] {
            assert_eq!(small.iter().filter(|s| *s == u).count(), 4);
        }
    }

    fn small_battle() -> BattleSetup {
        let army = |units: &[&str]| ArmySetup {
            name: "Test".into(),
            color: [1.0; 3],
            units: units.iter().map(|u| u.to_string()).collect(),
            no_general: false,
        };
        let units = ["yari_ashigaru", "yumi_ashigaru", "katana_samurai", "yari_cavalry"];
        BattleSetup {
            map: MapDef::test_field(),
            armies: [army(&units), army(&units[..3])],
            seed: 3,
            weather: Weather::Clear,
            time_of_day: TimeOfDay::Day,
            time_limit_s: 600.0,
            attacker: Some(0),
        }
    }

    /// Whether the generals of `new` give the same orders as those of `old`, but
    /// for the gaits that horses have learned since.
    fn same_orders(new: [&str; 2], old: [&str; 2]) {
        let spec = |who: &str| {
            let mut params = ai::AiParams::default();
            params.set("gait_gain", 1000.0);
            Spec { params: Some(params), ..Spec::parse(who) }
        };
        let game = |who: [&str; 2]| Game::new(small_battle(), DefLibrary::builtin(), &spec(who[0]), &spec(who[1]));
        let (mut game, before) = (game(new), game(old));
        assert_eq!(game.b.state_hash(), before.b.state_hash());
        // The old generals look on, and would give the same orders.
        let mut old = before.ais;
        for _ in 0..400 * TICK_HZ {
            for (new, old) in game.ais.iter_mut().zip(&mut old) {
                let orders = new.think(&game.b);
                assert_eq!(format!("{orders:?}"), format!("{:?}", old.think(&game.b)), "at {:.0} s", game.b.time_s());
                for c in orders {
                    let _ = game.b.issue(new.side(), c);
                }
            }
            game.b.step();
        }
        assert!(game.b.soldiers.iter().any(|s| !s.alive()), "nothing happened");
    }

    /// The new skills are Hard's: the easier levels stay as they were.
    #[test]
    fn easy_and_normal_play_as_before() {
        same_orders(["easy", "normal"], ["v3:easy", "v3:normal"]);
    }

    /// Until Hard learns something new, which ends this test.
    #[test]
    fn v4_is_the_hard_of_today() {
        same_orders(["hard", "hard"], ["v4:hard", "v4:hard"]);
    }

    #[test]
    fn a_copied_battle_goes_on_like_the_original() {
        let mut game = Game::new(small_battle(), DefLibrary::builtin(), &Spec::parse("hard"), &Spec::parse("v3:hard"));
        game.run(330.0);
        let (mut same, mut other) = (game.clone(), game.clone());
        other.b.reseed(99);
        game.run(60.0);
        same.run(60.0);
        other.run(60.0);
        assert!(game.b.soldiers.iter().any(|s| !s.alive()), "nothing happened");
        assert_eq!(same.b.state_hash(), game.b.state_hash());
        assert_ne!(other.b.state_hash(), game.b.state_hash());
    }
}
