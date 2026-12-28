//! `headless lab`: what does the simulation reward? Fights between equal
//! forces, where side 0 does something clever and side 1 fights head-on.
//!
//!   headless lab [--fights 60] [--only NAME] [--csv FILE]
use crate::arena::{dice, field, fight, fights, Man, Report, Task};
use crate::cli::check_only;
use rand::RngExt;
use sim_core::*;
use std::fmt::Write;

struct Experiment {
    name: &'static str,
    what: String,
    /// The unit whose morale and flanks are reported.
    victim: usize,
    slope: f32,
    men: Vec<Man>,
}

const X: f32 = 400.0;
const Y: f32 = 400.0;

fn at(target: usize) -> Task {
    Task::Attack { target, after_s: 0.0, run: true }
}

/// Two lines of two units each; side 0's second unit strikes unit 2 from
/// somewhere, while side 1's second unit goes for the same line head-on.
fn strike(name: &'static str, line: &'static str, striker: &'static str, from: &str, after: f32, arrows: bool) -> Experiment {
    let gap = 45.0;
    let mut men = vec![Man::new(line, 0, X, Y - gap, at(2)), Man::new(striker, 0, X, Y, at(2)), Man::new(line, 1, X, Y + gap, at(0)), {
        // The enemy's second unit has the same job without the cleverness.
        let mut m = Man::new(striker, 1, X + 45.0, Y + gap, at(0));
        m.task = Task::Attack { target: 0, after_s: 0.0, run: true };
        m
    }];
    let (pos, facing) = match from {
        "front" => (Vec2::new(X - 45.0, Y - gap), Vec2::Y),
        "flank" => (Vec2::new(X - 110.0, Y + 10.0), Vec2::X),
        _ => (Vec2::new(X, Y + gap + 90.0), -Vec2::Y),
    };
    men[1].pos = pos;
    men[1].facing = facing;
    men[1].task = Task::Attack { target: 2, after_s: after, run: true };
    if arrows {
        men.push(Man::new("yumi_ashigaru", 0, X - 20.0, Y - gap - 40.0, Task::Hold));
        men.push(Man::new("yumi_ashigaru", 1, X + 20.0, Y + gap + 40.0, Task::Hold));
        if from == "rear" {
            men[1].pos.y += 60.0;
        }
    }
    let when = if after > 0.0 { format!(" after {after:.0} s") } else { String::new() };
    let missiles = if arrows { ", archers on both sides" } else { "" };
    Experiment { name, what: format!("{line} + {striker} from the {from}{when}{missiles}"), victim: 2, slope: 0.0, men }
}

fn experiments() -> Vec<Experiment> {
    let mut all = Vec::new();
    for line in ["yari_ashigaru", "katana_samurai"] {
        for striker in ["yari_cavalry", "katana_samurai", "yari_ashigaru"] {
            for (name, from, after, arrows) in [
                ("A front", "front", 0.0, false),
                ("B flank", "flank", 0.0, false),
                ("C rear", "rear", 0.0, false),
                ("D rear, late", "rear", 45.0, false),
                ("E front, arrows", "front", 0.0, true),
                ("E rear, arrows", "rear", 0.0, true),
            ] {
                all.push(strike(name, line, striker, from, after, arrows));
            }
        }
    }
    let mut add =
        |name, what: &str, slope, men: Vec<Man>| all.push(Experiment { name, what: what.into(), victim: men_side1(&men), slope, men });
    for line in ["yari_ashigaru", "katana_samurai"] {
        let duel = |f: &dyn Fn(&mut Man)| {
            let mut men = vec![Man::new(line, 0, X, Y - 30.0, at(1)), Man::new(line, 1, X, Y + 30.0, at(0))];
            f(&mut men[0]);
            men
        };
        add("1v1 even", line, 0.0, duel(&|_| {}));
        add("1v1 walks in", line, 0.0, duel(&|m| m.task = Task::Attack { target: 1, after_s: 0.0, run: false }));
        add("1v1 stands", line, 0.0, duel(&|m| m.task = Task::Hold));
        add("1v1 wide x1.5", line, 0.0, duel(&|m| m.wide = 1.5));
        add("1v1 wide x2", line, 0.0, duel(&|m| m.wide = 2.0));
        add("1v1 narrow x0.6", line, 0.0, duel(&|m| m.wide = 0.6));
        add("1v1 tired 0.5", line, 0.0, duel(&|m| m.fatigue = 0.5));
        add("1v1 tired 0.8", line, 0.0, duel(&|m| m.fatigue = 0.8));
        add("1v1 at 75% men", line, 0.0, duel(&|m| m.left = 0.75));
        add("1v1 downhill", line, -0.1, duel(&|_| {}));
        let mut two = duel(&|m| m.pos.x -= 35.0);
        two.push(Man::new(line, 0, X + 35.0, Y - 30.0, at(1)));
        add("2v1 front", line, 0.0, two.clone());
        two[2] = Man { pos: Vec2::new(X + 90.0, Y + 30.0), facing: -Vec2::X, ..two[2].clone() };
        two[0].pos.x = X;
        add("2v1 with a flank", line, 0.0, two);
        // Three against three: all head-on, or two gang up while one holds the
        // other two off for as long as it can.
        let three = |targets: [usize; 3], xs: [f32; 3]| {
            let mut men: Vec<Man> = (0..3).map(|i| Man::new(line, 0, X + xs[i], Y - 35.0, at(targets[i]))).collect();
            men.extend((0..3).map(|i| Man::new(line, 1, X - 50.0 + 50.0 * i as f32, Y + 35.0, at(i))));
            men
        };
        add("3v3 head-on", line, 0.0, three([3, 4, 5], [-50.0, 0.0, 50.0]));
        add("3v3 two on the wing", line, 0.0, three([3, 3, 4], [-90.0, -40.0, 20.0]));
    }
    for (a, b) in [
        ("katana_samurai", "yari_samurai"),
        ("naginata_samurai", "katana_samurai"),
        ("yari_cavalry", "katana_samurai"),
        ("yari_cavalry", "yumi_ashigaru"),
        ("katana_samurai", "yari_ashigaru"),
        ("naginata_monk", "naginata_samurai"),
        ("naginata_monk", "katana_samurai"),
        ("naginata_monk", "yari_samurai"),
        ("naginata_monk", "yari_cavalry"),
        ("katana_cavalry", "yari_cavalry"),
        ("katana_cavalry", "katana_samurai"),
        ("katana_cavalry", "yumi_ashigaru"),
        ("yumi_monk", "yumi_samurai"),
        ("yumi_monk", "naginata_monk"),
        ("teppo_samurai", "teppo_ashigaru"),
        ("teppo_samurai", "naginata_monk"),
        ("teppo_samurai", "yari_cavalry"),
        ("teppo_ashigaru", "yari_cavalry"),
        ("yumi_samurai", "yari_cavalry"),
        ("naginata_samurai", "yari_cavalry"),
        ("yumi_samurai", "naginata_monk"),
        ("yumi_samurai", "naginata_samurai"),
    ] {
        add("match-up", &format!("{a} v {b}"), 0.0, vec![Man::new(a, 0, X, Y - 40.0, at(1)), Man::new(b, 1, X, Y + 40.0, at(0))]);
    }
    for rider in ["yari_cavalry", "katana_cavalry"] {
        add(
            "charge into spears",
            &format!("{rider} v braced yari_ashigaru"),
            0.0,
            vec![Man::new(rider, 0, X, Y - 60.0, at(1)), Man::new("yari_ashigaru", 1, X, Y + 40.0, Task::Hold)],
        );
    }
    // How long an engaged unit lasts once it is struck, by where from and when.
    for (line, foe) in [("yari_samurai", "yari_samurai"), ("yari_ashigaru", "katana_samurai")] {
        let pair = || vec![Man::new(line, 0, X, Y - 20.0, at(1)), Man::new(foe, 1, X, Y + 20.0, at(0))];
        add("strike: nobody", &format!("{line} v {foe}"), 0.0, pair());
        for (striker, speed) in [("yari_cavalry", 9.0), ("katana_samurai", 4.2), ("yari_ashigaru", 3.7)] {
            for (from, dir) in [("front", Vec2::new(-0.5, -0.86)), ("flank", -Vec2::X), ("rear", Vec2::Y)] {
                for late in [0.0, 6.0] {
                    let mut men = pair();
                    // The lines meet after about 4 s.
                    let pos = Vec2::new(X, Y) + dir * (12.0 + speed * (5.0 + late));
                    let task = Task::Charge { target: 1, after_s: 0.0 };
                    men.push(Man { pos, facing: -dir, ..Man::new(striker, 0, X, Y, task) });
                    add("strike", &format!("{line} v {foe}, {striker} from the {from}, {late:.0} s late"), 0.0, men);
                }
            }
        }
    }
    // Arrows: all at one unit, or each at its own.
    for bow in ["yumi_ashigaru", "yumi_samurai", "teppo_ashigaru"] {
        for foe in ["yari_ashigaru", "katana_samurai", "yari_cavalry"] {
            for (how, targets) in [("each its own", [3, 4, 5]), ("all at one", [4, 4, 4])] {
                let x = |i: usize| X - 60.0 + 60.0 * i as f32;
                let mut men: Vec<Man> = (0..3).map(|i| Man::new(bow, 0, x(i), Y - 60.0, at(targets[i]))).collect();
                let come = |i| Task::Charge { target: i, after_s: 0.0 };
                men.extend((0..3).map(|i| Man::new(foe, 1, x(i), Y + 60.0, come(i))));
                add("volley", &format!("3 {bow}, {how}, v 3 {foe} charging"), 0.0, men);
            }
        }
    }
    // One archer unit at one target that stands there: distance, width, facing.
    for bow in ["yumi_ashigaru", "yumi_samurai", "teppo_ashigaru"] {
        for d in [60.0, 90.0, 120.0, 145.0] {
            add(
                "shoot",
                &format!("{bow} at yari_samurai, {d:.0} m"),
                0.0,
                vec![Man::new(bow, 0, X, Y - d / 2.0, at(1)), Man::new("yari_samurai", 1, X, Y + d / 2.0, Task::Hold)],
            );
        }
        for wide in [0.5, 2.0] {
            let target = Man { wide, ..Man::new("yari_samurai", 1, X, Y + 50.0, Task::Hold) };
            add(
                "shoot",
                &format!("{bow} at yari_samurai, 100 m, target {wide}x as wide"),
                0.0,
                vec![Man::new(bow, 0, X, Y - 50.0, at(1)), target.clone()],
            );
            let shooter = Man { wide, ..Man::new(bow, 0, X, Y - 50.0, at(1)) };
            add("shoot", &format!("{bow} {wide}x as wide, at yari_samurai, 100 m"), 0.0, vec![shooter, Man { wide: 1.0, ..target }]);
        }
    }
    // Shooting it out: two against two, each at its own or both at one.
    for bow in ["yumi_ashigaru", "teppo_ashigaru"] {
        for (how, t) in [("each its own", [2, 3]), ("both at one", [2, 2])] {
            let d = if bow == "teppo_ashigaru" { 45.0 } else { 60.0 };
            let men = vec![
                Man::new(bow, 0, X - 30.0, Y - d, at(t[0])),
                Man::new(bow, 0, X + 30.0, Y - d, at(t[1])),
                Man::new(bow, 1, X - 30.0, Y + d, at(0)),
                Man::new(bow, 1, X + 30.0, Y + d, at(1)),
            ];
            add("shoot-out", &format!("2 {bow} v 2, {how}"), 0.0, men);
        }
        let first = Man { task: Task::Attack { target: 1, after_s: 6.0, run: false }, ..Man::new(bow, 1, X, Y + 50.0, at(0)) };
        add(
            "shoot-out",
            &format!("1 {bow} v 1, 6 s earlier"),
            0.0,
            vec![
                Man::new(bow, 0, X, Y - 50.0, at(1)),
                Man { task: Task::Attack { target: 0, after_s: 6.0, run: false }, pos: first.pos + Vec2::Y * 60.0, ..first },
            ],
        );
    }
    // The dear units against about the same price of cheap ones.
    for unit in ["naginata_monk", "yumi_monk", "teppo_samurai", "katana_cavalry"] {
        for (cheap, n) in [("yari_ashigaru", 3), ("yumi_ashigaru", 2), ("teppo_ashigaru", 2)] {
            let mut men = vec![Man::new(unit, 0, X, Y - 60.0, at(1))];
            men.extend((0..n).map(|i| Man::new(cheap, 1, X + (i as f32 - (n - 1) as f32 / 2.0) * 45.0, Y + 60.0, at(0))));
            add("same price", &format!("{unit} v {n} {cheap}"), 0.0, men);
        }
    }
    // Leaving a lost fight.
    for leave_s in [3.0, 6.0, 9.0, 99.0] {
        for (a, b) in [("yari_ashigaru", "katana_samurai"), ("yari_samurai", "katana_samurai"), ("yari_cavalry", "katana_samurai")] {
            add(
                "leaves",
                &format!("{a} v {b}, breaks off after {leave_s:.0} s"),
                0.0,
                vec![Man::new(a, 0, X, Y - 30.0, Task::HitAndRun { target: 1, leave_s }), Man::new(b, 1, X, Y + 30.0, at(0))],
            );
        }
    }
    all
}

fn men_side1(men: &[Man]) -> usize {
    men.iter().position(|m| m.side == 1).unwrap_or(0)
}

pub fn run(defs: &DefLibrary, n: u64, only: Option<&str>, csv: Option<&str>) {
    let experiments = experiments();
    check_only(only, experiments.iter().map(|e| e.name));
    let mut table = String::from("name,what,fights,win_pct,win_ci,lost_us_pct,lost_them_pct,first_rout_s,first_rout_theirs_pct,victim_routs_s,min_morale,flank_pct,rear_pct,disorder_m\n");
    println!(
        "{:<20} {:>6} {:>5} {:>5} {:>6} {:>6} {:>6} {:>6} {:>5} {:>5}  what",
        "", "win%", "lost", "their", "1st s", "theirs", "morale", "flank%", "rear%", "disord"
    );
    for e in experiments.iter().filter(|e| only.is_none_or(|o| e.name.contains(o))) {
        let seeds: Vec<u64> = (0..n).collect();
        let results = fights(&seeds, |&seed| {
            let mut men = e.men.clone();
            // Not always exactly the same start.
            let mut rng = dice(2, seed);
            for m in men.iter_mut() {
                m.pos += Vec2::new(rng.random_range(-5.0..5.0), rng.random_range(-3.0..3.0));
            }
            fight(field(e.slope), &men, defs, seed, 400.0)
        });
        let mean = |f: &dyn Fn(&Report) -> f32| results.iter().map(f).sum::<f32>() / n as f32;
        let win = mean(&|r| r.winner.map_or(0.5, |w| (w == 0) as u32 as f32)) * 100.0;
        let ci = 1.96 * (win * (100.0 - win) / n as f32).sqrt();
        let routs: Vec<(usize, f32)> = results.iter().filter_map(|r| r.first_rout).collect();
        let first = routs.iter().map(|r| r.1).sum::<f32>() / routs.len().max(1) as f32;
        let theirs = routs.iter().filter(|r| e.men[r.0].side == 1).count() as f32 / routs.len().max(1) as f32 * 100.0;
        let v = e.victim;
        let breaks = mean(&|r| r.units[v].routed_at.unwrap_or(r.seconds));
        let morale = mean(&|r| if r.units[v].min_morale == f32::MAX { 0.0 } else { r.units[v].min_morale });
        let melee = mean(&|r| r.units[v].melee_s).max(0.1);
        let (flank, rear) = (mean(&|r| r.units[v].flank_s) / melee * 100.0, mean(&|r| r.units[v].rear_s) / melee * 100.0);
        let (us, them) = (mean(&|r| r.losses[0]) * 100.0, mean(&|r| r.losses[1]) * 100.0);
        let disorder = mean(&|r| r.units[v].disorder);
        println!(
            "{:<20} {win:>6.0} {us:>5.0} {them:>5.0} {first:>6.0} {theirs:>6.0} {morale:>6.0} {flank:>6.0} {rear:>5.0} {disorder:>5.1}  {}",
            e.name, e.what
        );
        let _ = writeln!(table, "\"{}\",\"{}\",{n},{win:.1},{ci:.1},{us:.1},{them:.1},{first:.1},{theirs:.0},{breaks:.1},{morale:.1},{flank:.1},{rear:.1},{disorder:.2}", e.name, e.what);
    }
    if let Some(path) = csv {
        std::fs::write(path, table).unwrap_or_else(|e| eprintln!("{path}: {e}"));
    }
}
