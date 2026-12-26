//! `headless exam`: small situations with a known right answer. An AI commands
//! one side; the enemy follows a script.
//!
//!   headless exam --a hard [--b v3:hard] [--variations 20] [--only NAME] [--held-out] [--csv FILE]
//!
//! What the right answer is worth was measured, not assumed: both the expert's
//! script and the naive one are played as well (their results are printed),
//! and an AI's mark is where it lies between them. 0 is as good as the naive
//! script, 100 as good as the expert's; it may be worse or better than either.
use crate::arena::{field, fight_with, Man, Report, Task};
use crate::duel::{mean_ci, Spec};
use rayon::prelude::*;
use sim_core::*;

pub struct Scenario {
    pub name: &'static str,
    /// What the expert does, and what the naive general does instead.
    pub lesson: &'static str,
    /// Side 0 is ours.
    pub ours: Vec<Man>,
    pub theirs: Vec<Man>,
    pub expert: Vec<Task>,
    pub naive: Vec<Task>,
    /// Who must win before the time is up: 0 us, 1 them.
    pub attacker: Option<u8>,
    pub limit_s: f32,
}

const X: f32 = 400.0;
const Y: f32 = 400.0;

fn go(target: usize) -> Task {
    Task::Attack { target, after_s: 0.0, run: true }
}
fn later(target: usize, after_s: f32) -> Task {
    Task::Attack { target, after_s, run: true }
}
fn dash(target: usize, after_s: f32) -> Task {
    Task::Charge { target, after_s }
}

/// Units are numbered ours first, then theirs, as in `ours` and `theirs`.
pub fn scenarios() -> Vec<Scenario> {
    use Task::Hold;
    let us = |def, x: f32, y: f32| Man::new(def, 0, X + x, Y + y, Hold);
    let them = |def, x: f32, y: f32, task| Man::new(def, 1, X + x, Y + y, task);
    let base =
        |name, lesson, ours, theirs, expert, naive| Scenario { name, lesson, ours, theirs, expert, naive, attacker: None, limit_s: 240.0 };
    let walk = |target| Task::Attack { target, after_s: 0.0, run: false };
    vec![
        base(
            "let them come into range",
            "archers who stand and wait shoot first at those who walk up",
            [-40.0, 40.0].map(|x| us("yumi_ashigaru", x, -80.0)).to_vec(),
            [-40.0, 40.0].map(|x| them("yumi_ashigaru", x, 130.0, walk((x > 0.0) as usize))).to_vec(),
            vec![Hold; 2],
            vec![walk(2), walk(3)],
        ),
        base(
            "archers' duel",
            "each archer unit shoots its own opponent: two at one waste half their arrows",
            [-60.0, 0.0, 60.0].map(|x| us("yumi_ashigaru", x, -70.0)).to_vec(),
            (0..3).map(|i| them("yumi_ashigaru", i as f32 * 60.0 - 60.0, 60.0, later(i, 4.0))).collect(),
            vec![go(3), go(4), go(5)],
            vec![go(4); 3],
        ),
        base(
            "archers without guard",
            "horsemen don't charge archers who are ready for them: ours shoot first",
            vec![us("yari_cavalry", -100.0, -190.0), us("yari_cavalry", 100.0, -190.0), us("yumi_samurai", 0.0, -120.0)],
            vec![them("yumi_ashigaru", -40.0, 90.0, Hold), them("yumi_ashigaru", 40.0, 90.0, Hold)],
            vec![dash(3, 60.0), dash(4, 60.0), go(3)],
            vec![dash(3, 0.0), dash(4, 0.0), later(3, 30.0)],
        ),
        base(
            "spears guard the archers",
            "shoot the spears down before anybody charges them",
            vec![us("yari_cavalry", -80.0, -140.0), us("yari_cavalry", 80.0, -140.0), us("yumi_ashigaru", 0.0, -100.0)],
            [-70.0, 0.0, 70.0].map(|x| them("yari_samurai", x, 50.0, if x == 0.0 { later(2, 25.0) } else { Hold })).to_vec(),
            vec![Hold, Hold, go(4)],
            vec![dash(3, 0.0), dash(5, 0.0), go(3)],
        ),
        base(
            "all together or one by one",
            "three who arrive at once are a match for three; one by one they lose",
            [-50.0, 0.0, 50.0].map(|x| us("katana_samurai", x, -50.0)).to_vec(),
            [-50.0, 0.0, 50.0].map(|x| them("katana_samurai", x, 60.0, go(0))).to_vec(),
            vec![go(3), go(4), go(5)],
            vec![go(3), later(4, 30.0), later(5, 60.0)],
        ),
        base(
            "shot at from afar",
            "the archers clear the way first; the swords stay out of range till then",
            vec![us("katana_samurai", -40.0, -170.0), us("katana_samurai", 40.0, -170.0), us("yumi_samurai", 0.0, -140.0)],
            vec![them("yumi_ashigaru", -40.0, 50.0, Hold), them("yumi_ashigaru", 40.0, 50.0, Hold)],
            vec![later(3, 45.0), later(4, 45.0), go(3)],
            vec![walk(3), walk(4), later(3, 60.0)],
        ),
        base(
            "they come one by one",
            "everybody on the one who is near, before the next one arrives",
            [-50.0, 0.0, 50.0].map(|x| us("yari_samurai", x, -60.0)).to_vec(),
            vec![
                them("katana_samurai", 0.0, 10.0, go(1)),
                them("katana_samurai", 30.0, 150.0, go(1)),
                them("katana_samurai", -30.0, 290.0, go(1)),
            ],
            vec![go(3); 3],
            vec![Hold, go(3), Hold],
        ),
        base(
            "a friend in need",
            "the unit without an enemy of its own strikes the one that is locked",
            vec![us("yari_samurai", -20.0, -30.0), us("katana_samurai", 80.0, -20.0)],
            vec![them("katana_samurai", -20.0, 30.0, go(0)), them("yari_samurai", -60.0, 170.0, go(0))],
            vec![go(2), go(2)],
            vec![go(2), Hold],
        ),
        base(
            "tired from the march",
            "rest out of reach before the fight; the enemy waits",
            [-30.0, 30.0].map(|x| Man { fatigue: 0.85, ..us("katana_samurai", x, -130.0) }).to_vec(),
            vec![them("yari_samurai", -30.0, 90.0, Hold), them("yari_samurai", 30.0, 90.0, Hold)],
            vec![later(2, 110.0), later(3, 110.0)],
            vec![go(2), go(3)],
        ),
        Scenario {
            attacker: Some(1),
            limit_s: 300.0,
            ..base(
                "they gather in front of us",
                "a defender strikes first at an enemy who stops within reach to dress his ranks",
                vec![
                    us("yumi_ashigaru", -35.0, 0.0),
                    us("yumi_ashigaru", 35.0, 0.0),
                    us("yari_ashigaru", -35.0, -25.0),
                    us("yari_ashigaru", 35.0, -25.0),
                ],
                vec![
                    them("katana_samurai", -50.0, 260.0, later(0, 60.0)),
                    them("katana_samurai", 50.0, 260.0, later(1, 60.0)),
                    them("yumi_ashigaru", 0.0, 250.0, later(1, 60.0)),
                ],
                vec![walk(6), walk(6), go(4), go(5)],
                vec![go(4), go(5), Hold, Hold],
            )
        },
    ]
}

/// How well it went for us, from 0 to 1.
fn result(r: &Report, us: u8) -> f32 {
    let won = r.winner.map_or(0.5, |w| (w == us) as u32 as f32);
    let margin = r.losses[1 - us as usize] - r.losses[us as usize];
    0.6 * won + 0.4 * (0.5 + 0.5 * margin)
}

/// Who commands our side.
#[derive(Clone, Copy)]
pub enum Who<'a> {
    Expert,
    Naive,
    Ai(&'a Spec),
}

/// One variation: other places, tiredness and strengths, and `turned` round so
/// that we fight from the other end of the field.
pub fn play(s: &Scenario, defs: &DefLibrary, variation: u64, turned: bool, who: Who) -> f32 {
    let mut men: Vec<Man> = s.ours.iter().chain(&s.theirs).cloned().collect();
    if let Who::Expert | Who::Naive = who {
        let tasks = if matches!(who, Who::Expert) { &s.expert } else { &s.naive };
        for (m, t) in men.iter_mut().zip(tasks) {
            m.task = *t;
        }
    }
    let mirror = variation % 2 == 1;
    for (i, m) in men.iter_mut().enumerate() {
        let r = |k: u64| ((variation * 7919 + i as u64 * 104729 + k * 1299709) % 1000) as f32 / 1000.0;
        m.pos += Vec2::new(r(1) * 24.0 - 12.0, r(2) * 16.0 - 8.0);
        m.fatigue = (m.fatigue + r(3) * 0.12).min(1.0);
        m.left = 1.0 - r(4) * 0.15;
        if mirror {
            m.pos.x = 2.0 * X - m.pos.x;
            m.facing.x = -m.facing.x;
        }
        if turned {
            m.pos = Vec2::splat(2.0 * X) - m.pos;
            m.facing = -m.facing;
            m.side = 1 - m.side;
        }
    }
    let us = turned as u8;
    let ai = if let Who::Ai(spec) = who { Some((us, spec)) } else { None };
    let attacker = s.attacker.map(|a| if turned { 1 - a } else { a });
    result(&fight_with(field(0.0), &men, defs, variation, s.limit_s, ai, attacker), us)
}

/// Variations that nothing was developed on.
const HELD_OUT: u64 = 10_000;

pub fn run(defs: &DefLibrary, ais: &[Spec], variations: u64, only: Option<&str>, held_out: bool, csv: Option<&str>) {
    let all = scenarios();
    let first = if held_out { HELD_OUT } else { 0 };
    let mut table = String::from("scenario,general,variation,turned,result,naive,expert\n");
    let mut total = vec![Vec::new(); ais.len()];
    print!("{:<28}{:>7}{:>8}", "", "naive", "expert");
    ais.iter().for_each(|a| print!("{:>12}", a.label()));
    println!("   marks: 0 like the naive general, 100 like the expert");
    for s in all.iter().filter(|s| only.is_none_or(|o| s.name.contains(o))) {
        let who: Vec<Who> = [Who::Naive, Who::Expert].into_iter().chain(ais.iter().map(Who::Ai)).collect();
        let jobs: Vec<(u64, bool)> = (first..first + variations).flat_map(|v| [(v, false), (v, true)]).collect();
        let results: Vec<Vec<f32>> = who.iter().map(|w| jobs.par_iter().map(|&(v, t)| play(s, defs, v, t, *w)).collect()).collect();
        let mean: Vec<f32> = results.iter().map(|r| mean_ci(r).0).collect();
        let span = (mean[1] - mean[0]).max(0.05);
        print!("{:<28}{:>7.2}{:>8.2}", s.name, mean[0], mean[1]);
        for (k, r) in results.iter().skip(2).enumerate() {
            let mark = (mean[k + 2] - mean[0]) / span * 100.0;
            print!("{mark:>12.0}");
            // One very bad or very good scenario shouldn't hide all others.
            total[k].push(mark.clamp(-50.0, 150.0));
            for (j, x) in r.iter().enumerate() {
                use std::fmt::Write;
                let _ = writeln!(
                    table,
                    "{},{},{},{},{x:.3},{:.3},{:.3}",
                    s.name,
                    ais[k].label(),
                    jobs[j].0,
                    jobs[j].1,
                    results[0][j],
                    results[1][j]
                );
            }
        }
        println!("   {}", if mean[1] - mean[0] < 0.05 { "(the lesson doesn't pay!)" } else { s.lesson });
    }
    print!("{:<43}", "mean mark");
    total.iter().for_each(|t| print!("{:>12.0}", mean_ci(t).0));
    println!();
    if let Some(path) = csv {
        std::fs::write(path, table).unwrap_or_else(|e| eprintln!("{path}: {e}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_unit_has_a_task_and_the_expert_does_better() {
        let defs = DefLibrary::builtin();
        for s in scenarios() {
            assert_eq!(s.expert.len(), s.ours.len(), "{}", s.name);
            assert_eq!(s.naive.len(), s.ours.len(), "{}", s.name);
            let mean = |who: Who| (0..3).map(|v| play(&s, &defs, v, v == 1, who)).sum::<f32>() / 3.0;
            let (naive, expert) = (mean(Who::Naive), mean(Who::Expert));
            assert!(expert > naive, "{}: expert {expert}, naive {naive}", s.name);
        }
    }
}
