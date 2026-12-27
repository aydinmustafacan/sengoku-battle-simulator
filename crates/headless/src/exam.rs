//! `headless exam`: small situations with a known right answer. An AI commands
//! one side; the enemy follows a script.
//!
//!   headless exam --a hard [--b v4:hard] [--variations 20] [--only NAME] [--held-out] [--new] [--csv FILE]
//!
//! `--held-out` plays variations that nothing was developed on, `--new` other
//! situations that no skill was developed for. Use both only to check a result.
//!
//! What the right answer is worth was measured, not assumed: both the expert's
//! script and the naive one are played as well (their results are printed),
//! and an AI's mark is where it lies between them. 0 is as good as the naive
//! script, 100 as good as the expert's; it may be worse or better than either.
use crate::arena::{dice, field, fight_with, Man, Report, Task};
use crate::cli::check_only;
use crate::duel::Spec;
use crate::stats::resampled;
use rand::RngExt;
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
                "a defender stays in his position and shoots at those who come: going out to them loses",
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
                vec![Hold; 4],
                vec![walk(6), walk(6), go(4), go(5)],
            )
        },
    ]
}

/// Other situations, which no skill was developed for.
pub fn new_scenarios() -> Vec<Scenario> {
    use Task::Hold;
    let us = |def, x: f32, y: f32| Man::new(def, 0, X + x, Y + y, Hold);
    let them = |def, x: f32, y: f32, task| Man::new(def, 1, X + x, Y + y, task);
    let new =
        |name, lesson, ours, theirs, expert, naive| Scenario { name, lesson, ours, theirs, expert, naive, attacker: None, limit_s: 240.0 };
    vec![
        new(
            "round the spears",
            "horsemen ride past the spears, at the archers behind them",
            vec![us("yari_samurai", 0.0, -60.0), us("yari_cavalry", -110.0, -60.0), us("yari_cavalry", 110.0, -60.0)],
            vec![them("yari_ashigaru", -35.0, 40.0, Hold), them("yari_ashigaru", 35.0, 40.0, Hold), them("yumi_ashigaru", 0.0, 75.0, Hold)],
            vec![go(3), dash(5, 0.0), dash(5, 0.0)],
            vec![go(3), dash(3, 0.0), dash(4, 0.0)],
        ),
        new(
            "a long way to go",
            "whoever runs all the way arrives out of breath",
            [-30.0, 30.0].map(|x| us("katana_samurai", x, -220.0)).to_vec(),
            vec![them("yari_samurai", -30.0, 90.0, Hold), them("yari_samurai", 30.0, 90.0, Hold)],
            vec![go(2), go(3)],
            vec![dash(2, 0.0), dash(3, 0.0)],
        ),
        new(
            "the reserve is needed",
            "a reserve that never comes might as well not be there",
            vec![us("yari_samurai", -25.0, -30.0), us("yari_samurai", 25.0, -30.0), us("katana_samurai", 0.0, -110.0)],
            vec![
                them("katana_samurai", -25.0, 40.0, go(0)),
                them("katana_samurai", 25.0, 40.0, go(1)),
                them("yari_ashigaru", 70.0, 60.0, go(1)),
            ],
            vec![go(3), go(4), go(4)],
            vec![go(3), go(4), Hold],
        ),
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

/// Other places, tiredness and strengths.
fn vary(men: &mut [Man], variation: u64) {
    let mut rng = dice(1, variation);
    for m in men {
        m.pos += Vec2::new(rng.random_range(-12.0..12.0), rng.random_range(-8.0..8.0));
        m.fatigue = (m.fatigue + rng.random_range(0.0..0.12)).min(1.0);
        m.left = 1.0 - rng.random_range(0.0..0.15);
    }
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
    vary(&mut men, variation);
    let mirror = variation % 2 == 1;
    for m in men.iter_mut() {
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

/// The results in one scenario: of the naive general, the expert and each AI,
/// for every variation and end of the field.
struct Results {
    name: &'static str,
    lesson: &'static str,
    of: Vec<Vec<f32>>,
}

/// Too small a lesson would blow up the marks.
const LEAST_SPAN: f32 = 0.05;

impl Results {
    /// Mean of one general over these variations; each was played from both ends.
    fn mean(&self, who: usize, variations: &[usize]) -> f32 {
        variations.iter().map(|&v| self.of[who][2 * v] + self.of[who][2 * v + 1]).sum::<f32>() / (2 * variations.len()) as f32
    }

    fn mark(&self, ai: usize, variations: &[usize]) -> f32 {
        let (naive, expert) = (self.mean(0, variations), self.mean(1, variations));
        (self.mean(ai + 2, variations) - naive) / (expert - naive).max(LEAST_SPAN) * 100.0
    }
}

/// One very bad or very good scenario shouldn't hide all others.
fn clamped(mark: f32) -> f32 {
    mark.clamp(-50.0, 150.0)
}

/// What an AI got: its marks as they are, and their mean, clamped, with its interval.
pub struct Marks {
    pub raw: Vec<(&'static str, f32)>,
    pub mean: f32,
    pub ci95: f32,
}

pub struct Options<'a> {
    pub variations: u64,
    pub only: Option<&'a str>,
    pub held_out: bool,
    /// The scenarios that no skill was developed for.
    pub new: bool,
    pub csv: Option<&'a str>,
}

pub fn run(defs: &DefLibrary, ais: &[Spec], o: Options) -> Vec<Marks> {
    let all = if o.new { new_scenarios() } else { scenarios() };
    check_only(o.only, all.iter().map(|s| s.name));
    let first = if o.held_out { HELD_OUT } else { 0 };
    let jobs: Vec<(u64, bool)> = (first..first + o.variations).flat_map(|v| [(v, false), (v, true)]).collect();
    let who: Vec<Who> = [Who::Naive, Who::Expert].into_iter().chain(ais.iter().map(Who::Ai)).collect();
    let results: Vec<Results> = all
        .iter()
        .filter(|s| o.only.is_none_or(|o| s.name.contains(o)))
        .map(|s| Results {
            name: s.name,
            lesson: s.lesson,
            of: who.iter().map(|w| jobs.par_iter().map(|&(v, t)| play(s, defs, v, t, *w)).collect()).collect(),
        })
        .collect();
    let every: Vec<usize> = (0..o.variations as usize).collect();

    print!("{:<28}{:>7}{:>8}", "", "naive", "expert");
    ais.iter().for_each(|a| print!("{:>14}", a.label()));
    println!("   marks: 0 like the naive general, 100 like the expert");
    for r in &results {
        let (naive, expert) = (r.mean(0, &every), r.mean(1, &every));
        print!("{:<28}{naive:>7.2}{expert:>8.2}", r.name);
        for k in 0..ais.len() {
            print!("{:>14}", format!("{:.0} ± {:.0}", r.mark(k, &every), resampled(every.len(), |v| r.mark(k, v))));
        }
        println!("   {}", if expert - naive < LEAST_SPAN { "(the lesson doesn't pay!)" } else { r.lesson });
    }
    let marks: Vec<Marks> = (0..ais.len())
        .map(|k| {
            let mean = |v: &[usize]| results.iter().map(|r| clamped(r.mark(k, v))).sum::<f32>() / results.len().max(1) as f32;
            Marks {
                raw: results.iter().map(|r| (r.name, r.mark(k, &every))).collect(),
                mean: mean(&every),
                ci95: resampled(every.len(), mean),
            }
        })
        .collect();
    print!("{:<43}", "mean of marks within -50..150");
    marks.iter().for_each(|m| print!("{:>14}", format!("{:.0} ± {:.0}", m.mean, m.ci95)));
    print!("\n{:<43}", "mean of the marks as they are");
    marks.iter().for_each(|m| print!("{:>14.0}", m.raw.iter().map(|r| r.1).sum::<f32>() / m.raw.len().max(1) as f32));
    print!("\n{:<43}", "worst mark");
    marks.iter().for_each(|m| print!("{:>14.0}", m.raw.iter().map(|r| r.1).fold(f32::MAX, f32::min)));
    println!();

    if let Some(path) = o.csv {
        use std::fmt::Write;
        let mut table = String::from("scenario,general,variation,turned,result,naive,expert\n");
        for r in &results {
            for (k, ai) in ais.iter().enumerate() {
                for (j, (v, turned)) in jobs.iter().enumerate() {
                    let of = |who: usize| r.of[who][j];
                    let _ = writeln!(table, "{},{},{v},{turned},{:.3},{:.3},{:.3}", r.name, ai.label(), of(k + 2), of(0), of(1));
                }
            }
        }
        std::fs::write(path, table).unwrap_or_else(|e| eprintln!("{path}: {e}"));
    }
    marks
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_unit_has_a_task_and_the_expert_does_better() {
        let defs = DefLibrary::builtin();
        for s in scenarios().into_iter().chain(new_scenarios()) {
            assert_eq!(s.expert.len(), s.ours.len(), "{}", s.name);
            assert_eq!(s.naive.len(), s.ours.len(), "{}", s.name);
            // Enough for the noisiest of them: with 8, chance could decide.
            const N: u64 = 40;
            let mean = |who: Who| (0..N).into_par_iter().map(|v| play(&s, &defs, v, v % 4 == 1, who)).sum::<f32>() / N as f32;
            let (naive, expert) = (mean(Who::Naive), mean(Who::Expert));
            assert!(expert > naive, "{}: expert {expert}, naive {naive}", s.name);
        }
    }

    #[test]
    fn held_out_starts_are_not_the_ones_developed_on() {
        let men = scenarios().remove(0).ours;
        let start = |v: u64| {
            let mut men = men.clone();
            vary(&mut men, v);
            men.iter().map(|m| [m.pos.x, m.pos.y, m.fatigue, m.left].map(f32::to_bits)).collect::<Vec<_>>()
        };
        let all: std::collections::HashSet<_> = (0..200).chain(HELD_OUT..HELD_OUT + 200).map(start).collect();
        assert_eq!(all.len(), 400, "some starts are the same");
    }
}
