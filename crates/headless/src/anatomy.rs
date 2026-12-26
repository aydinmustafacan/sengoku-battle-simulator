//! `headless anatomy`: what breaks units in whole battles between two AIs, and
//! how the men on either side die.
//!
//!   headless anatomy [--a v4:hard] [--b v4:hard] [--seeds 20] [--csv FILE]
use crate::contact::{Assault, Spell, Watch};
use crate::duel::{defenders, Commander, Spec};
use crate::stats::quantile;
use rayon::prelude::*;
use sim_core::*;
use std::collections::BTreeMap;
use std::fmt::Write;

/// One unit breaking.
pub struct Rout {
    pub attacker: bool,
    class: UnitClass,
    /// The biggest things that brought its morale down.
    causes: Vec<(&'static str, f32)>,
    pub melee_s: f32,
    under_fire: bool,
    flanked: u8,
    fatigue: f32,
    foes: usize,
    friends: usize,
    rallied: bool,
}

#[derive(Default)]
pub struct Anatomy {
    pub routs: Vec<Rout>,
    /// Men lost by role of the side: in melee, to missiles, while fleeing.
    pub deaths: [[u32; 3]; 2],
    pub initial: [u32; 2],
    /// Volleys: share of the missile units' time in the battle's hot phase
    /// (an enemy within range) that they were shooting, walking, in melee.
    archers: [[u32; 4]; 2],
    ammo_left: [f32; 2],
    pub attacker_won: bool,
    pub timeout: bool,
    pub seconds: f32,
    pub hash: u64,
    /// By class: men killed, and what the units cost.
    pub worth: BTreeMap<String, (u32, u32)>,
    pub watch: Watch,
}

pub fn examine(setup: BattleSetup, defs: &DefLibrary, south: &Spec, north: &Spec) -> Anatomy {
    let seed = setup.seed;
    let mut b = Battle::new(setup, defs.clone());
    let mut ais = [Commander::new(south, 0, seed), Commander::new(north, 1, seed + 1)];
    ais.iter_mut().for_each(|a| a.deploy(&mut b));
    let _ = b.issue(0, Command::StartBattle);
    let mut a = Anatomy::default();
    let n = b.units.len();
    let mut melee_since: Vec<Option<u64>> = vec![None; n];
    let mut last_melee = vec![0u64; n];
    let mut open: Vec<Option<usize>> = vec![None; n];
    let mut alive: Vec<u32> = b.units.iter().map(|u| u.alive).collect();
    for u in &b.units {
        a.initial[u.side as usize] += u.initial;
    }
    while b.phase == Phase::Battle {
        for ai in ais.iter_mut() {
            for c in ai.think(&b) {
                let _ = b.issue(ai.side(), c);
            }
        }
        let was: Vec<bool> = b.units.iter().map(|u| u.is_routing()).collect();
        b.step();
        a.watch.look(&b);
        for i in 0..n {
            let u = &b.units[i];
            let died = alive[i].saturating_sub(u.alive);
            alive[i] = u.alive;
            let how = if was[i] { 2 } else { !u.in_melee as usize };
            a.deaths[u.side as usize][how] += died;
            if u.in_melee {
                melee_since[i].get_or_insert(b.tick);
                last_melee[i] = b.tick;
            } else if b.tick > last_melee[i] + 60 {
                melee_since[i] = None;
            }
            if u.is_routing() && !was[i] {
                let mut causes: Vec<(&'static str, f32)> = u.morale_breakdown.iter().filter(|m| m.1 < 0.0).copied().collect();
                causes.sort_by(|x, y| x.1.total_cmp(&y.1));
                let near = |side: u8| {
                    b.units
                        .iter()
                        .filter(|o| o.side == side && o.is_active() && o.centroid.distance(u.centroid) < o.radius + u.radius + 12.0)
                        .count()
                };
                open[i] = Some(a.routs.len());
                a.routs.push(Rout {
                    attacker: u.side == 0,
                    class: b.defs.defs[u.def].class,
                    causes,
                    melee_s: melee_since[i].map_or(0.0, |t| (b.tick - t) as f32 / TICK_HZ as f32),
                    under_fire: u.under_fire / u.alive.max(1) as f32 * 40.0 > 3.0,
                    flanked: u.flanked,
                    fatigue: u.fatigue,
                    foes: near(1 - u.side),
                    friends: near(u.side).saturating_sub(0),
                    rallied: false,
                });
            } else if was[i] && u.is_active() {
                if let Some(k) = open[i].take() {
                    a.routs[k].rallied = true;
                }
            }
        }
        if b.tick.is_multiple_of(20) {
            for u in b.units.iter().filter(|u| u.is_active()) {
                let def = &b.defs.defs[u.def];
                let Some(m) = &def.missile else { continue };
                if def.class.is_cavalry() || b.unit_ammo(u.id as usize) == 0 {
                    continue;
                }
                let near = b.units.iter().any(|e| e.side != u.side && e.is_active() && e.centroid.distance(u.centroid) < m.range);
                if near {
                    let doing = if u.in_melee {
                        3
                    } else if u.marching {
                        1
                    } else if u.fired_recently > 0.0 || u.missile_target.is_some() && !u.missile_blocked {
                        0
                    } else {
                        2
                    };
                    a.archers[u.side as usize][doing] += 1;
                }
            }
        }
    }
    for (side, left_over) in a.ammo_left.iter_mut().enumerate() {
        let (mut left, mut full) = (0, 0);
        for u in b.units.iter().filter(|u| u.side as usize == side) {
            if let Some(m) = &b.defs.defs[u.def].missile {
                full += m.ammo * u.initial;
                left += u.soldiers.iter().map(|&s| b.soldiers[s as usize].ammo).sum::<u32>();
            }
        }
        *left_over = left as f32 / full.max(1) as f32;
    }
    for u in b.units.iter().filter(|u| !u.is_general) {
        let def = &b.defs.defs[u.def];
        let e = a.worth.entry(def.class.label().to_string()).or_default();
        *e = (e.0 + u.kills, e.1 + def.cost);
    }
    a.timeout = b.result.as_ref().is_some_and(|r| r.reason.contains("Time"));
    (a.seconds, a.hash) = (b.time_s(), b.state_hash());
    a.attacker_won = b.result.as_ref().is_some_and(|r| r.winner == Some(0));
    a
}

fn describe_spells(spells: &[&Spell], battles: f32) -> String {
    let k = spells.len().max(1) as f32;
    let share = |f: &dyn Fn(&Spell) -> bool| spells.iter().filter(|s| f(s)).count() as f32 / k * 100.0;
    let length: Vec<f32> = spells.iter().map(|s| s.seconds).collect();
    format!(
        "{:.1} a battle, half of them over in {:.0} s, a tenth last {:.0} s; a reserve could have come in time {:.1} times a battle; alone against several {:.0}%",
        k / battles,
        quantile(&length, 0.5),
        quantile(&length, 0.9),
        share(&Spell::helpable) / 100.0 * k / battles,
        share(&|s| s.alone)
    )
}

fn describe_assaults(assaults: &[&Assault], battles: f32) -> String {
    let k = assaults.len().max(1) as f32;
    let mean = |f: &dyn Fn(&Assault) -> f32| assaults.iter().map(|a| f(a)).sum::<f32>() / k;
    format!(
        "{:.1} a battle by {:.1} units; {:.0}% of the units arrive within 5 s of the first, {:.0}% at all; first to last {:.1} s; everybody at once in {:.0}% of assaults; {:.0}% go in with more men on the spot; {:.1}% of the men lost before the last arrives",
        k / battles,
        mean(&|a| a.units as f32),
        mean(&|a| a.together as f32 / a.units as f32) * 100.0,
        mean(&|a| a.arrived as f32 / a.units as f32) * 100.0,
        mean(&|a| a.gap_s),
        mean(&|a| (a.together == a.units) as u32 as f32) * 100.0,
        mean(&|a| (a.odds > 1.0) as u32 as f32) * 100.0,
        mean(&|a| a.lost_waiting) * 100.0
    )
}

pub fn run(
    maps: &[(String, MapDef)],
    defs: &DefLibrary,
    (south, north): (&Spec, &Spec),
    seeds: u64,
    csv: Option<&str>,
    make_setup: impl Fn(MapDef, &DefLibrary, u32, u64) -> BattleSetup + Sync,
) {
    let all: Vec<Anatomy> = (0..seeds)
        .into_par_iter()
        .map(|seed| {
            let mut setup = make_setup(maps[seed as usize % maps.len()].1.clone(), defs, 9000, 7000 + seed);
            setup.armies[1].units = defenders(&setup.armies[0].units);
            examine(setup, defs, south, north)
        })
        .collect();
    let n = all.len() as f32;
    println!(
        "{} attacks {}: won {:.0}% of {n}",
        south.label(),
        north.label(),
        all.iter().filter(|a| a.attacker_won).count() as f32 / n * 100.0
    );
    for (side, who) in ["attacker", "defender"].iter().enumerate() {
        let sum = |k: usize| all.iter().map(|a| a.deaths[side][k]).sum::<u32>() as f32;
        let men = all.iter().map(|a| a.initial[side]).sum::<u32>() as f32;
        println!(
            "  {who} lost: {:.1}% in melee, {:.1}% outside it (missiles), {:.1}% while fleeing",
            sum(0) / men * 100.0,
            sum(1) / men * 100.0,
            sum(2) / men * 100.0
        );
        let t: Vec<f32> = (0..4).map(|k| all.iter().map(|a| a.archers[side][k]).sum::<u32>() as f32).collect();
        let tot = t.iter().sum::<f32>().max(1.0);
        println!("    foot archers with an enemy in range: shooting {:.0}%, marching {:.0}%, idle or blocked {:.0}%, in melee {:.0}% ({:.0} unit-seconds a battle); ammunition left {:.0}%",
            t[0] / tot * 100.0, t[1] / tot * 100.0, t[2] / tot * 100.0, t[3] / tot * 100.0, tot / n, all.iter().map(|a| a.ammo_left[side]).sum::<f32>() / n * 100.0);
    }
    for (side, who) in ["attacker", "defender"].iter().enumerate() {
        let of_side = |s: u8| s as usize == side;
        let spells: Vec<&Spell> = all.iter().flat_map(|a| &a.watch.spells).filter(|s| of_side(s.side)).collect();
        let assaults: Vec<&Assault> = all.iter().flat_map(|a| &a.watch.assaults).filter(|s| of_side(s.side)).collect();
        println!("  {who}'s fights hand to hand: {}", describe_spells(&spells, n));
        println!("  {who}'s assaults: {}", describe_assaults(&assaults, n));
    }
    let routs: Vec<&Rout> = all.iter().flat_map(|a| &a.routs).collect();
    let mut table = String::from("role,class,melee_s,under_fire,flanked,fatigue,foes,friends,rallied,causes\n");
    for attacker in [true, false] {
        let r: Vec<&&Rout> = routs.iter().filter(|r| r.attacker == attacker).collect();
        let k = r.len().max(1) as f32;
        let share = |f: &dyn Fn(&Rout) -> bool| r.iter().filter(|x| f(x)).count() as f32 / k * 100.0;
        println!("  {} units break {:.1} times a battle:", if attacker { "attacking" } else { "defending" }, r.len() as f32 / n);
        println!(
            "    never in melee {:.0}%, in melee under 10 s {:.0}%, 10-30 s {:.0}%, longer {:.0}%",
            share(&|x| x.melee_s == 0.0),
            share(&|x| x.melee_s > 0.0 && x.melee_s < 10.0),
            share(&|x| (10.0..30.0).contains(&x.melee_s)),
            share(&|x| x.melee_s >= 30.0)
        );
        println!("    under fire {:.0}%, flanked {:.0}%, struck in the rear {:.0}%, tired (> 0.7) {:.0}%, outnumbered {:.0}%, rallied later {:.0}%", share(&|x| x.under_fire), share(&|x| x.flanked == 1), share(&|x| x.flanked == 2), share(&|x| x.fatigue > 0.7), share(&|x| x.foes > x.friends + 1), share(&|x| x.rallied));
        let mut causes: BTreeMap<&str, f32> = BTreeMap::new();
        for x in &r {
            for c in &x.causes {
                *causes.entry(c.0).or_default() += -c.1 / k;
            }
        }
        let mut causes: Vec<_> = causes.into_iter().collect();
        causes.sort_by(|a, b| b.1.total_cmp(&a.1));
        println!(
            "    mean loss of morale by cause: {}",
            causes.iter().map(|c| format!("{} {:.1}", c.0, c.1)).collect::<Vec<_>>().join(", ")
        );
    }
    for r in routs {
        let causes: Vec<String> = r.causes.iter().map(|c| format!("{}:{:.0}", c.0, -c.1)).collect();
        let _ = writeln!(
            table,
            "{},{:?},{:.1},{},{},{:.2},{},{},{},{}",
            if r.attacker { "attacker" } else { "defender" },
            r.class,
            r.melee_s,
            r.under_fire,
            r.flanked,
            r.fatigue,
            r.foes,
            r.friends,
            r.rallied,
            causes.join(" ")
        );
    }
    if let Some(path) = csv {
        std::fs::write(path, table).unwrap_or_else(|e| eprintln!("{path}: {e}"));
    }
}
