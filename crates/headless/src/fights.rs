//! `headless fights`: thousands of small fights with everything varied, to fit
//! and to check the forecasts of `ai::odds`.
//!
//!   headless fights [--n 2000] [--seed 1] [--csv FILE]
//!
//! Seeds below 1,000,000 are for fitting, those above only for checking.
use crate::arena::{field, fight, Man, Task};
use ai::odds::{self, Side, Troop, HORIZON_S};
use rand::{RngExt, SeedableRng};
use rand_chacha::ChaCha8Rng;
use rayon::prelude::*;
use sim_core::*;
use std::fmt::Write;

const BOWS: [&str; 5] = ["yumi_ashigaru", "yumi_samurai", "teppo_ashigaru", "yumi_monk", "teppo_samurai"];
const FOOT: [&str; 5] = ["yari_ashigaru", "yari_samurai", "katana_samurai", "naginata_samurai", "naginata_monk"];
const ALL: [&str; 12] = [
    "yari_ashigaru",
    "yari_samurai",
    "katana_samurai",
    "naginata_samurai",
    "yumi_ashigaru",
    "yumi_samurai",
    "teppo_ashigaru",
    "yari_cavalry",
    "naginata_monk",
    "yumi_monk",
    "teppo_samurai",
    "katana_cavalry",
];

struct Row {
    what: String,
    /// What was forecast and what happened. For shooting: seconds until the
    /// target broke. For melee: how much longer they lasted than we did.
    forecast: f32,
    real: f32,
    /// The simple guess: power against power.
    power: f32,
}

fn shoot(defs: &DefLibrary, seed: u64) -> Row {
    let mut rng = ChaCha8Rng::seed_from_u64(seed);
    let bow = BOWS[rng.random_range(0..BOWS.len())];
    let target = ALL[rng.random_range(0..ALL.len())];
    let (bd, td) = (defs.get(bow).expect("a unit"), defs.get(target).expect("a unit"));
    let range = bd.missile.as_ref().map_or(0.0, |m| m.range);
    let n = rng.random_range(1..=3);
    let d = rng.random_range(50.0..range * 0.88);
    let mut men: Vec<Man> = (0..n)
        .map(|i| {
            let x = 400.0 + (i as f32 - (n - 1) as f32 / 2.0) * 50.0;
            Man {
                left: rng.random_range(0.5..1.0),
                ..Man::new(bow, 0, x, 400.0 - d / 2.0, Task::Attack { target: n, after_s: 0.0, run: false })
            }
        })
        .collect();
    let left = rng.random_range(0.5..1.0);
    // Archers stand with their backs turned to be told apart from a shoot-out.
    men.push(Man { left, ..Man::new(target, 1, 400.0, 400.0 + d / 2.0, Task::Quiet) });
    let r = fight(field(0.0), &men, defs, seed, HORIZON_S);
    let t = Troop::new(td, (td.soldiers as f32 * left) as u32, &defs.rules);
    let mut hits = 0.0;
    let mut power = 0.0;
    for m in &men[..n] {
        let alive = bd.soldiers as f32 * m.left;
        hits += odds::hits_per_s(bd, alive, m.pos.distance(men[n].pos), &t);
        power += alive * bd.power();
    }
    let reload = bd.missile.as_ref().map_or(1.0, |m| m.reload);
    let forecast = odds::breaks_after(&t, hits, odds::hits_to_kill(bd, td), hits * reload);
    let real = r.units[n].routed_at.unwrap_or(HORIZON_S);
    let what = format!("shoot,{n}x{bow},{target},{d:.0},{left:.2}");
    Row { what, forecast, real, power: t.alive * td.power() / power * 20.0 }
}

fn clash(defs: &DefLibrary, seed: u64) -> Row {
    let mut rng = ChaCha8Rng::seed_from_u64(seed ^ 0xC1A5);
    let n = rng.random_range(1..=3);
    let foe = ALL[rng.random_range(0..ALL.len() - 1)];
    let mut sides = Vec::new();
    let mut men = Vec::new();
    for i in 0..n {
        let def = if rng.random::<f32>() < 0.2 { "yari_cavalry" } else { FOOT[rng.random_range(0..FOOT.len())] };
        let side = if i == 0 { Side::Front } else { [Side::Front, Side::Flank, Side::Rear][rng.random_range(0..3)] };
        let speed = defs.get(def).expect("a unit").run_speed;
        let away = 12.0 + speed * rng.random_range(4.0..7.0);
        let (dir, x) = match side {
            Side::Front => (-Vec2::Y, [0.0, -40.0, 40.0][i]),
            Side::Flank => (if i == 1 { -Vec2::X } else { Vec2::X }, 0.0),
            Side::Rear => (Vec2::Y, [0.0, -20.0, 20.0][i]),
        };
        sides.push(side);
        men.push(Man {
            pos: Vec2::new(400.0 + x, 400.0) + dir * away,
            facing: -dir,
            left: rng.random_range(0.5..1.0),
            fatigue: rng.random_range(0.0..0.9),
            ..Man::new(def, 0, 0.0, 0.0, Task::Charge { target: n, after_s: 0.0 })
        });
    }
    let quiet = defs.get(foe).expect("a unit").missile.is_some();
    let task = if quiet { Task::Quiet } else { Task::Attack { target: 0, after_s: 0.0, run: true } };
    men.push(Man { left: rng.random_range(0.5..1.0), fatigue: rng.random_range(0.0..0.9), ..Man::new(foe, 1, 400.0, 415.0, task) });
    let r = fight(field(0.0), &men, defs, seed, HORIZON_S);
    let troop = |m: &Man| {
        let d = defs.get(m.def).expect("a unit");
        Troop { fatigue: m.fatigue, ..Troop::new(d, (d.soldiers as f32 * m.left) as u32, &defs.rules) }
    };
    let us: Vec<(Troop, Side)> = men[..n].iter().map(troop).zip(sides.iter().copied()).collect();
    let forecast = odds::melee(&us, &troop(&men[n]), &us[0].0);
    let began = 5.0;
    let real_them = r.units[n].routed_at.unwrap_or(HORIZON_S) - began;
    let real_us = r.units[0].routed_at.unwrap_or(HORIZON_S) - began;
    let power = |t: &Troop| t.alive * t.def.power();
    let ratio = us.iter().map(|u| power(&u.0)).sum::<f32>() / power(&troop(&men[n]));
    let what = format!("melee,{},{foe},{sides:?},{:.2}", men[..n].iter().map(|m| m.def).collect::<Vec<_>>().join("+"), men[n].left);
    // Positive when they break first.
    Row { what: what.replace(", ", "/"), forecast, real: real_us - real_them, power: ratio.ln() }
}

/// Rank correlation (Spearman) of two lists.
fn rank_correlation(a: &[f32], b: &[f32]) -> f32 {
    let ranks = |v: &[f32]| {
        let mut order: Vec<usize> = (0..v.len()).collect();
        order.sort_by(|&x, &y| v[x].total_cmp(&v[y]));
        let mut r = vec![0.0f32; v.len()];
        order.iter().enumerate().for_each(|(i, &k)| r[k] = i as f32);
        r
    };
    let (x, y) = (ranks(a), ranks(b));
    let m = (a.len() as f32 - 1.0) / 2.0;
    let sum = |f: &dyn Fn(usize) -> f32| (0..a.len()).map(f).sum::<f32>();
    sum(&|i| (x[i] - m) * (y[i] - m)) / (sum(&|i| (x[i] - m).powi(2)) * sum(&|i| (y[i] - m).powi(2))).sqrt().max(1.0)
}

pub fn run(defs: &DefLibrary, n: u64, seed: u64, csv: Option<&str>) {
    let seeds: Vec<u64> = (seed..seed + n).collect();
    let mut table = String::from("kind,us,them,where,left,forecast_s,real_s,power\n");
    let shots: Vec<Row> = seeds.par_iter().map(|&s| shoot(defs, s)).collect();
    let clashes: Vec<Row> = seeds.par_iter().map(|&s| clash(defs, s)).collect();
    let column = |rows: &[Row], f: fn(&Row) -> f32| rows.iter().map(f).collect::<Vec<f32>>();
    let share = |rows: &[Row], f: &dyn Fn(&Row) -> bool| rows.iter().filter(|r| f(r)).count() as f32 / rows.len() as f32 * 100.0;
    let real = column(&shots, |r| r.real);
    println!(
        "shooting: {n} targets; seconds until they break: rank correlation {:.2} (power alone {:.2})",
        rank_correlation(&column(&shots, |r| r.forecast), &real),
        rank_correlation(&column(&shots, |r| r.power), &real)
    );
    for limit in [10.0, 20.0, 40.0] {
        println!(
            "  breaks within {limit:.0} s: {:.0}% do, {:.0}% are forecast to; right in {:.0}%",
            share(&shots, &|r| r.real <= limit),
            share(&shots, &|r| r.forecast <= limit),
            share(&shots, &|r| (r.real <= limit) == (r.forecast <= limit))
        );
    }
    let clear: Vec<Row> = clashes.into_iter().filter(|r| r.real.abs() > 0.5).collect();
    let real = column(&clear, |r| r.real);
    println!(
        "melee: {} fights with a clear end; who breaks first: forecast right in {:.0}%, power alone in {:.0}%; rank correlation {:.2} (power {:.2})",
        clear.len(),
        share(&clear, &|r| (r.real > 0.0) == (r.forecast > 0.0)),
        share(&clear, &|r| (r.real > 0.0) == (r.power > 0.0)),
        rank_correlation(&column(&clear, |r| r.forecast), &real),
        rank_correlation(&column(&clear, |r| r.power), &real)
    );
    for r in shots.iter().chain(&clear) {
        let _ = writeln!(table, "{},{:.1},{:.1},{:.3}", r.what, r.forecast, r.real, r.power);
    }
    if let Some(path) = csv {
        std::fs::write(path, table).unwrap_or_else(|e| eprintln!("{path}: {e}"));
    }
}
