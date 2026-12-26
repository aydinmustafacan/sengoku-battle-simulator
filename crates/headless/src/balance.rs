//! `headless balance`: what battles are like by other `CombatRules`. The same
//! AI commands both sides, so whatever differs comes from the rules.
//!
//!   headless balance --try "missile_lethality=0.7; melee_lethality=0.5,rally_time=2" \
//!       [--ai v4:hard] [--seeds 40] [--seed 1] [--fights 40] [--budget 9000] [--attacker-more 10] [--csv FILE]
//!
//! Variants are parted by `;`; an empty one is the rules as they are in units.ron.
//! Every variant plays the same battles. FILE is added to, not overwritten.
use crate::anatomy::{examine, Anatomy};
use crate::arena::{dice, field, fight, Man, Task};
use crate::duel::{attacker_more, defenders, Spec};
use crate::stats::{grouped_ci, quantile};
use rand::RngExt;
use rayon::prelude::*;
use sim_core::*;
use std::fmt::Write;

/// A small fight, and what is of interest in it.
struct Fight {
    name: &'static str,
    men: Vec<Man>,
    measure: Measure,
}

enum Measure {
    /// How often side 0 wins, in %.
    Wins,
    /// Seconds until the first unit breaks.
    FirstRout,
    /// Seconds hand to hand that the first unit to break stood.
    Stood,
}

fn fights() -> Vec<Fight> {
    use Measure::*;
    let us = |def, x: f32, y: f32, task| Man::new(def, 0, 400.0 + x, 400.0 + y, task);
    let them = |def, x: f32, y: f32, task| Man::new(def, 1, 400.0 + x, 400.0 + y, task);
    let go = |target| Task::Attack { target, after_s: 0.0, run: true };
    let late = |target, after_s| Task::Charge { target, after_s };
    let duel = |a, b| vec![us(a, 0.0, -35.0, go(1)), them(b, 0.0, 35.0, go(0))];
    let hold = |a, b| vec![us(a, 0.0, -60.0, go(1)), them(b, 0.0, 40.0, Task::Hold)];
    // Two are locked; after 8 s help comes for ours. The enemy breaks the sooner, the more the blow is worth.
    let struck = |by, x: f32, y: f32| {
        vec![us("yari_samurai", 0.0, -30.0, go(1)), them("yari_samurai", 0.0, 30.0, go(0)), us(by, x, y, late(1, 8.0))]
    };
    let bows = |a, d: f32| vec![us(a, 0.0, -d / 2.0, go(1)), them(a, 0.0, d / 2.0, go(0))];
    vec![
        Fight { name: "archer_duel_s", men: bows("yumi_ashigaru", 110.0), measure: FirstRout },
        Fight { name: "samurai_archer_duel_s", men: bows("yumi_samurai", 110.0), measure: FirstRout },
        Fight { name: "gun_duel_s", men: bows("teppo_ashigaru", 80.0), measure: FirstRout },
        Fight { name: "spear_fight_s", men: duel("yari_ashigaru", "yari_ashigaru"), measure: Stood },
        Fight { name: "sword_fight_s", men: duel("katana_samurai", "katana_samurai"), measure: Stood },
        Fight { name: "sword_v_spear_s", men: duel("katana_samurai", "yari_samurai"), measure: Stood },
        Fight { name: "horse_v_swords_win", men: duel("yari_cavalry", "katana_samurai"), measure: Wins },
        Fight { name: "horse_v_spears_win", men: hold("yari_cavalry", "yari_ashigaru"), measure: Wins },
        Fight { name: "horse_v_archers_win", men: hold("yari_cavalry", "yumi_ashigaru"), measure: Wins },
        Fight { name: "swords_v_archers_win", men: hold("katana_samurai", "yumi_ashigaru"), measure: Wins },
        Fight { name: "no_help_s", men: duel("yari_samurai", "yari_samurai"), measure: Stood },
        Fight { name: "horse_in_front_s", men: struck("yari_cavalry", 60.0, -80.0), measure: Stood },
        Fight { name: "horse_in_rear_s", men: struck("yari_cavalry", 60.0, 80.0), measure: Stood },
        Fight { name: "swords_in_rear_s", men: struck("katana_samurai", 30.0, 70.0), measure: Stood },
    ]
}

fn small_fights(defs: &DefLibrary, n: u64) -> Vec<(String, f32)> {
    let mean = |f: &Fight| {
        let results: Vec<f32> = (0..n)
            .into_par_iter()
            .map(|seed| {
                let mut men = f.men.clone();
                let mut rng = dice(3, seed);
                men.iter_mut().for_each(|m| m.pos += Vec2::new(rng.random_range(-5.0..5.0), rng.random_range(-3.0..3.0)));
                let r = fight(field(0.0), &men, defs, seed, 400.0);
                match f.measure {
                    Measure::Wins => r.winner.map_or(50.0, |w| if w == 0 { 100.0 } else { 0.0 }),
                    Measure::FirstRout => r.first_rout.map_or(r.seconds, |x| x.1),
                    Measure::Stood => r.first_rout.map_or(r.seconds, |x| r.units[x.0].melee_s),
                }
            })
            .collect();
        results.iter().sum::<f32>() / n.max(1) as f32
    };
    fights().iter().map(|f| (f.name.to_string(), mean(f))).collect()
}

/// What the battles were like, by name.
fn figures(all: &[Anatomy]) -> Vec<(String, f32)> {
    let n = all.len().max(1) as f32;
    let mean = |f: &dyn Fn(&Anatomy) -> f32| all.iter().map(f).sum::<f32>() / n;
    let routs = || all.iter().flat_map(|a| &a.routs);
    let spells = || all.iter().flat_map(|a| &a.watch.spells);
    let assaults: Vec<_> = all.iter().flat_map(|a| &a.watch.assaults).collect();
    let per_assault =
        |f: &dyn Fn(&crate::contact::Assault) -> f32| assaults.iter().map(|a| f(a)).sum::<f32>() / assaults.len().max(1) as f32;
    let length: Vec<f32> = spells().map(|s| s.seconds).collect();
    let share = |k: usize, of: usize| k as f32 / of.max(1) as f32 * 100.0;
    let won: Vec<(u64, f32)> = all.iter().enumerate().map(|(i, a)| (i as u64, a.attacker_won as u32 as f32 * 100.0)).collect();
    let lost = |how: usize| {
        let dead: u32 = all.iter().map(|a| a.deaths[0][how] + a.deaths[1][how]).sum();
        share(dead as usize, all.iter().map(|a| a.initial[0] + a.initial[1]).sum::<u32>() as usize)
    };
    let (wins, ci) = grouped_ci(&won);
    let mut out: Vec<(String, f32)> = [
        ("attacker_win", wins),
        ("attacker_win_ci", ci),
        ("timeouts", mean(&|a| a.timeout as u32 as f32) * 100.0),
        ("minutes", mean(&|a| a.seconds) / 60.0),
        ("melee_median_s", quantile(&length, 0.5)),
        ("melee_p90_s", quantile(&length, 0.9)),
        ("melee_20_60", share(length.iter().filter(|s| (20.0..=60.0).contains(*s)).count(), length.len())),
        ("fights", length.len() as f32 / n),
        ("routs", routs().count() as f32 / n),
        ("routs_before_melee", share(routs().filter(|r| r.melee_s == 0.0).count(), routs().count())),
        ("lost_in_melee", lost(0)),
        ("lost_to_missiles", lost(1)),
        ("lost_fleeing", lost(2)),
        ("reserve_chances", spells().filter(|s| s.helpable()).count() as f32 / n),
        ("alone", share(spells().filter(|s| s.alone).count(), length.len())),
        ("assaults", assaults.len() as f32 / n),
        ("arrive_together", per_assault(&|a| a.together as f32 / a.units as f32) * 100.0),
        ("arrival_gap_s", per_assault(&|a| a.gap_s)),
        ("outnumbering", per_assault(&|a| (a.odds > 1.0) as u32 as f32) * 100.0),
    ]
    .map(|(name, v)| (name.to_string(), v))
    .into();
    // Men killed for 1,000 points of each class.
    for class in ["Spear infantry", "Sword infantry", "Polearm infantry", "Missile infantry", "Shock cavalry", "Missile cavalry"] {
        let (kills, cost) = all.iter().filter_map(|a| a.worth.get(class)).fold((0, 0), |s, w| (s.0 + w.0, s.1 + w.1));
        out.push((format!("kills_{}", class.to_lowercase().replace(' ', "_")), kills as f32 / cost.max(1) as f32 * 1000.0));
    }
    out
}

pub struct Options<'a> {
    pub ai: Spec,
    pub tries: &'a str,
    pub seeds: u64,
    pub seed: u64,
    pub fights: u64,
    /// What a defender may spend.
    pub budget: u32,
    pub csv: Option<&'a str>,
}

pub fn run(
    maps: &[(String, MapDef)],
    defs: &DefLibrary,
    o: Options,
    make_setup: impl Fn(MapDef, &DefLibrary, u32, u64) -> BattleSetup + Sync,
) -> Result<(), String> {
    let mut rows = Vec::new();
    for changes in o.tries.split(';').map(str::trim) {
        let mut defs = defs.clone();
        defs.rules = defs.rules.with(changes)?;
        let all: Vec<Anatomy> = (o.seed..o.seed + o.seeds)
            .into_par_iter()
            .map(|seed| {
                let mut setup = make_setup(maps[seed as usize % maps.len()].1.clone(), &defs, o.budget, seed);
                setup.armies[1].units = defenders(&setup.armies[0].units);
                examine(setup, &defs, &o.ai, &o.ai)
            })
            .collect();
        let mut row = figures(&all);
        row.extend(small_fights(&defs, o.fights));
        let get = |name: &str| row.iter().find(|r| r.0 == name).map_or(0.0, |r| r.1);
        println!(
            "{:<60} attacker {:>3.0}% ± {:.0}, time up {:>2.0}%, {:>4.1} min | melee {:>4.1} s (p90 {:>3.0}), {:>4.1} fights | before melee {:>3.0}% of {:>4.1} routs | reserve {:>4.1} | bows {:>4.1} s, spears {:>4.1} s, swords {:>4.1} s",
            if changes.is_empty() { "(as they are)" } else { changes },
            get("attacker_win"),
            get("attacker_win_ci"),
            get("timeouts"),
            get("minutes"),
            get("melee_median_s"),
            get("melee_p90_s"),
            get("fights"),
            get("routs_before_melee"),
            get("routs"),
            get("reserve_chances"),
            get("archer_duel_s"),
            get("spear_fight_s"),
            get("sword_fight_s"),
        );
        rows.push((changes, row));
    }
    let Some(path) = o.csv else { return Ok(()) };
    let mut table = std::fs::read_to_string(path).unwrap_or_default();
    for (changes, row) in rows {
        if table.is_empty() {
            table =
                format!("rules,ai,battles,first_seed,attacker_more,{}\n", row.iter().map(|r| r.0.as_str()).collect::<Vec<_>>().join(","));
        }
        let values: Vec<String> = row.iter().map(|r| format!("{:.2}", r.1)).collect();
        let _ = writeln!(table, "\"{changes}\",{},{},{},{},{}", o.ai.label(), o.seeds, o.seed, attacker_more(), values.join(","));
    }
    std::fs::write(path, table).map_err(|e| format!("{path}: {e}"))
}
