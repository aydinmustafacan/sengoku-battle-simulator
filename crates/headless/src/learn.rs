//! Teaching the judge in `ai::evaluator`.
//!
//! `headless forks` copies battles at many moments and plays each copy on with
//! another stance (or with none: the rules). It writes down what the general
//! knew and what each stance gained over the rules, on the same luck.
//!
//! `headless learn` grows boosted trees from that, and says how much army their
//! choices gain on battles they haven't seen, next to simpler ways to choose.
use crate::duel::{defenders, Commander, Game, Spec};
use crate::regret::{moments, value};
use crate::stats::grouped_ci;
use ai::evaluator::{Features, Judge, Node, Stance, FEATURES};
use rayon::prelude::*;
use sim_core::*;
use std::fmt::Write;

const STANCES: usize = Stance::ALL.len();

/// One moment: what was known, and what each stance gained.
#[derive(Clone, Debug)]
pub struct Moment {
    pub battle: u64,
    pub x: Features,
    pub gain: [f32; STANCES],
}

pub struct ForkOptions<'a> {
    pub battles: u64,
    pub seed: u64,
    pub tries: u64,
    pub for_s: f32,
    pub horizon_s: f32,
    pub csv: &'a str,
}

/// A battle copied at a moment.
struct Fork {
    battle: u64,
    side: u8,
    x: Features,
    game: Game,
}

fn with_stance(game: &Game, side: u8, stance: Option<Stance>, seed: u64, for_s: f32, horizon_s: f32) -> f32 {
    let mut g = game.clone();
    g.b.reseed(seed);
    let until = g.b.tick + (for_s * TICK_HZ as f32) as u64;
    if let Commander::New(a) = &mut g.ais[side as usize] {
        a.force(stance, until);
    }
    g.run(horizon_s);
    value(&g.b, side)
}

/// Battles of `who` against each of `foes` in turn, attacking and defending.
pub fn forks(
    maps: &[(String, MapDef)],
    defs: &DefLibrary,
    who: &Spec,
    foes: &[Spec],
    o: ForkOptions,
    make_setup: impl Fn(MapDef, &DefLibrary, u32, u64) -> BattleSetup + Sync,
) {
    let found: Vec<Fork> = (0..o.battles)
        .into_par_iter()
        .flat_map_iter(|k| {
            let seed = o.seed + k;
            let side = (k % 2) as u8;
            let foe = &foes[(k / 2) as usize % foes.len()];
            let mut setup = make_setup(maps[(k / 2) as usize % maps.len()].1.clone(), defs, 9000, seed);
            setup.armies[1].units = defenders(&setup.armies[0].units);
            let (south, north) = if side == 0 { (who, foe) } else { (foe, who) };
            // Not always at the same point of a fight.
            let every = 37.0 + (seed * 7 % 23) as f32;
            moments(Game::new(setup, defs.clone(), south, north), every, 9).into_iter().filter_map(move |g| {
                let x = match &g.ais[side as usize] {
                    Commander::New(a) => a.judged_on(&g.b)?,
                    _ => return None,
                };
                (x[8] < 1.7).then_some(Fork { battle: seed, side, x, game: g })
            })
        })
        .collect();
    let options: Vec<Option<Stance>> = [None].into_iter().chain(Stance::ALL.map(Some)).collect();
    let jobs: Vec<(usize, usize, u64)> =
        (0..found.len()).flat_map(|m| (0..options.len()).flat_map(move |k| (0..o.tries).map(move |t| (m, k, t)))).collect();
    let values: Vec<f32> = jobs
        .par_iter()
        .map(|&(m, k, t)| with_stance(&found[m].game, found[m].side, options[k], 77_000 + 100 * m as u64 + t, o.for_s, o.horizon_s))
        .collect();
    let mean = |m: usize, k: usize| {
        let i = (m * options.len() + k) * o.tries as usize;
        values[i..i + o.tries as usize].iter().sum::<f32>() / o.tries as f32
    };
    let mut table = format!("battle,{},rules,charge,shoot,back\n", FEATURES.join(","));
    for (m, Fork { battle, x, .. }) in found.iter().enumerate() {
        let x: Vec<String> = x.iter().map(|v| format!("{v:.3}")).collect();
        let v: Vec<String> = (0..options.len()).map(|k| format!("{:.3}", mean(m, k))).collect();
        let _ = writeln!(table, "{battle},{},{}", x.join(","), v.join(","));
    }
    std::fs::write(o.csv, table).unwrap_or_else(|e| eprintln!("{}: {e}", o.csv));
    println!("{} moments in {} battles, written to {}", found.len(), o.battles, o.csv);
    for (k, s) in Stance::ALL.iter().enumerate() {
        for side in [0u8, 1] {
            let ours = (0..found.len()).filter(|&m| found[m].side == side);
            let gain: Vec<(u64, f32)> = ours.map(|m| (found[m].battle, mean(m, k + 1) - mean(m, 0))).collect();
            let (m, ci) = grouped_ci(&gain);
            println!("  {:<13} as the {}: {m:+.3} ± {ci:.3} over the rules", s.label(), ["attacker", "defender"][side as usize]);
        }
    }
}

pub fn read(path: &str) -> Vec<Moment> {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{path}: {e}"));
    // By name: older files have more columns.
    let head: Vec<&str> = text.lines().next().unwrap_or("").split(',').collect();
    let column = |name: &str| head.iter().position(|h| *h == name).unwrap_or_else(|| panic!("{path} has no {name}"));
    let (xs, gains) = (FEATURES.map(column), ["charge", "shoot", "back"].map(column));
    let (battle, rules) = (column("battle"), column("rules"));
    let row = |l: &str| {
        let w: Vec<f32> = l.split(',').map(|v| v.parse().unwrap_or(0.0)).collect();
        let at = |i: usize| w.get(i).copied().unwrap_or(0.0);
        Moment { battle: at(battle) as u64, x: xs.map(at), gain: gains.map(|g| at(g) - at(rules)) }
    };
    text.lines().skip(1).map(row).collect()
}

#[derive(Clone, Copy, Debug)]
pub struct Growth {
    pub trees: usize,
    pub depth: usize,
    /// Fewest moments in a leaf.
    pub leaf: usize,
    pub rate: f32,
}

/// The tree that best explains `y`, by squares.
fn grow(xs: &[&Features], y: &[f32], g: Growth) -> Vec<Node> {
    fn add(nodes: &mut Vec<Node>, xs: &[&Features], y: &[f32], rows: Vec<usize>, depth: usize, g: Growth) -> usize {
        let at = nodes.len();
        let sum: f32 = rows.iter().map(|&i| y[i]).sum();
        let n = rows.len() as f32;
        // Small leaves are pulled towards nothing.
        nodes.push(Node::Leaf(g.rate * sum / (n + 10.0)));
        if depth == 0 || rows.len() < 2 * g.leaf {
            return at;
        }
        let mut best = (1e-6, 0, 0.0);
        for f in 0..FEATURES.len() {
            let mut order = rows.clone();
            order.sort_by(|&a, &b| xs[a][f].total_cmp(&xs[b][f]));
            let mut left = 0.0;
            for i in 1..order.len() {
                left += y[order[i - 1]];
                let (a, b) = (xs[order[i - 1]][f], xs[order[i]][f]);
                if i < g.leaf || order.len() - i < g.leaf || b - a < 1e-6 {
                    continue;
                }
                let (nl, nr) = (i as f32, n - i as f32);
                let gain = left * left / nl + (sum - left) * (sum - left) / nr - sum * sum / n;
                if gain > best.0 {
                    best = (gain, f, (a + b) / 2.0);
                }
            }
        }
        if best.0 <= 1e-6 {
            return at;
        }
        let (_, feature, below) = best;
        let (l, r): (Vec<usize>, Vec<usize>) = rows.into_iter().partition(|&i| xs[i][feature] < below);
        let yes = add(nodes, xs, y, l, depth - 1, g);
        let no = add(nodes, xs, y, r, depth - 1, g);
        nodes[at] = Node::Split { feature, below, yes, no };
        at
    }
    let mut nodes = Vec::new();
    add(&mut nodes, xs, y, (0..xs.len()).collect(), g.depth, g);
    nodes
}

/// A tree that only speaks for one role (feature 0 is "attacks").
fn only_for(attacks: bool, tree: Vec<Node>) -> Vec<Node> {
    let n = tree.len();
    let shift = tree.into_iter().map(|t| match t {
        Node::Split { feature, below, yes, no } => Node::Split { feature, below, yes: yes + 1, no: no + 1 },
        leaf => leaf,
    });
    let (yes, no) = if attacks { (n + 1, 1) } else { (1, n + 1) };
    [Node::Split { feature: 0, below: 0.5, yes, no }].into_iter().chain(shift).chain([Node::Leaf(0.0)]).collect()
}

pub fn teach(data: &[&Moment], g: Growth, separate: bool) -> Judge {
    let mut judge = Judge::default();
    let groups: Vec<(Option<bool>, Vec<&Moment>)> = if separate {
        [true, false].map(|a| (Some(a), data.iter().copied().filter(|m| (m.x[0] > 0.5) == a).collect())).into()
    } else {
        vec![(None, data.to_vec())]
    };
    for (role, data) in groups.iter().filter(|g| !g.1.is_empty()) {
        let xs: Vec<&Features> = data.iter().map(|m| &m.x).collect();
        for s in Stance::ALL {
            let mut left: Vec<f32> = data.iter().map(|m| m.gain[s as usize]).collect();
            for _ in 0..g.trees {
                let tree = grow(&xs, &left, g);
                let one = Judge { trees: std::array::from_fn(|k| if k == s as usize { vec![tree.clone()] } else { vec![] }) };
                for (l, x) in left.iter_mut().zip(&xs) {
                    *l -= one.value(s, x);
                }
                judge.trees[s as usize].push(match role {
                    Some(a) => only_for(*a, tree),
                    None => tree,
                });
            }
        }
    }
    judge
}

/// What the judge's choices gain over the rules.
fn gained(judge: &Judge, m: &Moment, sure: f32) -> f32 {
    let best = Stance::ALL.into_iter().map(|s| (judge.value(s, &m.x), s)).max_by(|a, b| a.0.total_cmp(&b.0));
    best.filter(|(v, _)| *v > sure).map_or(0.0, |(_, s)| m.gain[s as usize])
}

/// A battle, and what a choice in it gained. Moments of the same battle have
/// much in common, so the intervals go by battles.
type Gain = (u64, f32);

/// Every battle's moments are judged by a judge that hasn't seen that battle.
fn unseen(data: &[Moment], g: Growth, separate: bool, sure: &[f32]) -> Vec<Vec<Gain>> {
    const PARTS: u64 = 5;
    let parts: Vec<Vec<Vec<Gain>>> = (0..PARTS)
        .into_par_iter()
        .map(|p| {
            let (test, train): (Vec<&Moment>, Vec<&Moment>) = data.iter().partition(|m| m.battle / 2 % PARTS == p);
            let judge = teach(&train, g, separate);
            sure.iter().map(|&s| test.iter().map(|m| (m.battle, gained(&judge, m, s))).collect()).collect()
        })
        .collect();
    (0..sure.len()).map(|s| parts.iter().flat_map(|p| p[s].iter().copied()).collect()).collect()
}

pub fn learn(data: &[Moment], fresh: Option<&[Moment]>, out: Option<&str>) {
    const SURE: [f32; 4] = [0.0, 0.03, 0.06, 0.1];
    println!("{} moments. Gain over the rules, in shares of an army, on battles not learned from:", data.len());
    let show = |name: String, gain: &[Gain]| {
        let (m, ci) = grouped_ci(gain);
        let used = gain.iter().filter(|g| g.1 != 0.0).count() as f32 / gain.len().max(1) as f32;
        println!("  {name:<58} {m:+.4} ± {ci:.4}, used in {:.0}%", used * 100.0);
        m
    };
    for s in Stance::ALL {
        show(format!("always {}", s.label()), &data.iter().map(|m| (m.battle, m.gain[s as usize])).collect::<Vec<_>>());
    }
    for odds in [0.0, 0.5, 1.0, 1.5] {
        let charge = |m: &Moment| if m.x[10] > odds { m.gain[Stance::Charge as usize] } else { 0.0 };
        show(format!("the forecast alone: charge above {odds}"), &data.iter().map(|m| (m.battle, charge(m))).collect::<Vec<_>>());
    }
    let mut best = (f32::MIN, Growth { trees: 0, depth: 0, leaf: 1, rate: 0.0 }, false, 0.0);
    for separate in [false, true] {
        for (trees, depth, leaf) in [(30, 1, 30), (60, 1, 30), (30, 2, 30), (60, 2, 30), (60, 3, 40), (120, 2, 40)] {
            let g = Growth { trees, depth, leaf, rate: 0.1 };
            for (gain, sure) in unseen(data, g, separate, &SURE).iter().zip(SURE) {
                let roles = if separate { "a judge per role" } else { "one judge" };
                let m = show(format!("{roles}, {trees} trees of depth {depth}, when sure of {sure}"), gain);
                if m > best.0 {
                    best = (m, g, separate, sure);
                }
            }
        }
    }
    let (_, g, separate, sure) = best;
    println!("best: {g:?}, a judge per role: {separate}, sure of {sure}");
    let judge = teach(&data.iter().collect::<Vec<_>>(), g, separate);
    if let Some(fresh) = fresh {
        // The best of many is flattered; these battles had no say in the choice.
        println!("on {} moments that had no part in any choice:", fresh.len());
        show("the judge".into(), &fresh.iter().map(|m| (m.battle, gained(&judge, m, sure))).collect::<Vec<_>>());
        for odds in [0.0, 0.5, 1.0] {
            let charge = |m: &Moment| if m.x[10] > odds { m.gain[Stance::Charge as usize] } else { 0.0 };
            show(format!("the forecast alone: charge above {odds}"), &fresh.iter().map(|m| (m.battle, charge(m))).collect::<Vec<_>>());
        }
    }
    if let Some(path) = out {
        let text = format!("# learned by `headless learn` from {} moments; see evaluator.rs\n{}", data.len(), judge.to_text());
        std::fs::write(path, text).unwrap_or_else(|e| eprintln!("{path}: {e}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Charging pays when feature 3 is high, for attackers only.
    fn made_up(n: u64) -> Vec<Moment> {
        (0..n)
            .map(|i| {
                let mut x = [0.0; FEATURES.len()];
                x[0] = (i % 2) as f32;
                x[3] = (i * 8 % 23) as f32 / 11.5 - 1.0;
                x[5] = (i * 13 % 11) as f32 / 11.0;
                let pays = if x[0] > 0.5 && x[3] > 0.0 { 0.5 } else { -0.3 };
                Moment { battle: i, x, gain: [pays, -0.1, -0.1] }
            })
            .collect()
    }

    #[test]
    fn the_judge_learns_when_a_charge_pays() {
        let g = Growth { trees: 60, depth: 2, leaf: 10, rate: 0.1 };
        for separate in [false, true] {
            let data = made_up(600);
            let judge = teach(&data.iter().collect::<Vec<_>>(), g, separate);
            assert!(data.iter().all(|m| gained(&judge, m, 0.05) >= 0.0));
            let right: f32 = unseen(&data, g, separate, &[0.05])[0].iter().map(|g| g.1).sum();
            let best: f32 = data.iter().map(|m| m.gain[0].max(0.0)).sum();
            assert!(right > best * 0.95, "{right} of {best}");
        }
    }
}
