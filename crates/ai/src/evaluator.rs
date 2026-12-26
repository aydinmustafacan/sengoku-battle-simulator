//! A learned judge of stances: how much better or worse than going by the rules
//! would it be to charge now, to shoot it out, or to pull back? It is a set of
//! small decision trees, learned from battles that were copied and played on
//! with either choice (`headless forks` and `headless learn`). It sees only what
//! the general knows.
use std::sync::OnceLock;

/// What the whole army does for a while, instead of what the rules say.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stance {
    /// Everybody goes in.
    Charge,
    /// The archers go up to them, the others stay out of range.
    Shoot,
    /// Out of their range, all of us.
    Back,
}

impl Stance {
    pub const ALL: [Stance; 3] = [Stance::Charge, Stance::Shoot, Stance::Back];

    pub fn label(self) -> &'static str {
        match self {
            Stance::Charge => "Charge",
            Stance::Shoot => "Shoot it out",
            Stance::Back => "Pull back",
        }
    }
}

/// What the judge looks at, in this order.
pub const FEATURES: [&str; 20] = [
    "attacks",
    "time_left",
    "power",
    "foot_power",
    "archer_power",
    "our_archers",
    "their_archers",
    "ammo",
    "distance",
    "fatigue",
    "charge_odds",
    "we_flee",
    "they_flee",
    "we_regroup",
    "fire_on_us",
    "fire_on_them",
    "height",
    "in_melee",
    "our_losses",
    "unseen",
];
pub type Features = [f32; FEATURES.len()];

/// A decision tree: every node asks whether a feature is below a limit; a leaf
/// has the value.
#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    Split { feature: usize, below: f32, yes: usize, no: usize },
    Leaf(f32),
}

/// One sum of trees for each stance. The value is how much of an army it gains.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Judge {
    pub trees: [Vec<Vec<Node>>; Stance::ALL.len()],
}

impl Judge {
    /// The one that comes with the game.
    pub fn learned() -> &'static Judge {
        static JUDGE: OnceLock<Judge> = OnceLock::new();
        JUDGE.get_or_init(|| Judge::from_text(include_str!("evaluator.txt")).unwrap_or_default())
    }

    pub fn value(&self, stance: Stance, x: &Features) -> f32 {
        self.trees[stance as usize].iter().map(|t| walk(t, x)).sum()
    }

    /// One tree per line: the stance's number, then the nodes, each
    /// `feature below yes no` or `= value`, separated by `;`.
    pub fn to_text(&self) -> String {
        let node = |n: &Node| match n {
            Node::Split { feature, below, yes, no } => format!("{feature} {below} {yes} {no}"),
            Node::Leaf(v) => format!("= {v}"),
        };
        let mut out = String::new();
        for (s, trees) in self.trees.iter().enumerate() {
            for t in trees {
                out += &format!("{s} | {}\n", t.iter().map(node).collect::<Vec<_>>().join("; "));
            }
        }
        out
    }

    pub fn from_text(text: &str) -> Option<Judge> {
        let mut judge = Judge::default();
        for line in text.lines().filter(|l| !l.trim().is_empty() && !l.starts_with('#')) {
            let (stance, nodes) = line.split_once('|')?;
            let mut tree = Vec::new();
            for n in nodes.split(';') {
                let w: Vec<&str> = n.split_whitespace().collect();
                tree.push(match w[..] {
                    ["=", v] => Node::Leaf(v.parse().ok()?),
                    [f, b, y, n] => {
                        Node::Split { feature: f.parse().ok()?, below: b.parse().ok()?, yes: y.parse().ok()?, no: n.parse().ok()? }
                    }
                    _ => return None,
                });
            }
            // Children come after their parent, so a walk always ends.
            let sound = tree.iter().enumerate().all(|(i, n)| match n {
                Node::Split { feature, yes, no, .. } => {
                    *feature < FEATURES.len() && *yes > i && *no > i && *yes < tree.len() && *no < tree.len()
                }
                Node::Leaf(_) => true,
            });
            if !sound {
                return None;
            }
            judge.trees.get_mut(stance.trim().parse::<usize>().ok()?)?.push(tree);
        }
        Some(judge)
    }
}

fn walk(tree: &[Node], x: &Features) -> f32 {
    let mut at = 0;
    loop {
        match tree.get(at) {
            Some(Node::Split { feature, below, yes, no }) => at = if x[*feature] < *below { *yes } else { *no },
            Some(Node::Leaf(v)) => return *v,
            None => return 0.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trees_survive_being_written_down() {
        let tree = vec![Node::Split { feature: 2, below: 0.5, yes: 1, no: 2 }, Node::Leaf(-0.25), Node::Leaf(0.75)];
        let judge = Judge { trees: [vec![tree.clone(), tree], vec![], vec![vec![Node::Leaf(0.1)]]] };
        assert_eq!(Judge::from_text(&judge.to_text()), Some(judge.clone()));
        let mut x = [0.0; FEATURES.len()];
        assert_eq!(judge.value(Stance::Charge, &x), -0.5);
        x[2] = 1.0;
        assert_eq!(judge.value(Stance::Charge, &x), 1.5);
        assert_eq!(judge.value(Stance::Shoot, &x), 0.0);
    }

    #[test]
    fn nonsense_is_refused() {
        for bad in ["0 | 99 0.5 1 2; = 1; = 2", "0 | 1 0.5 0 0", "7 | = 1", "0 | what"] {
            assert_eq!(Judge::from_text(bad), None, "{bad}");
        }
    }

    #[test]
    fn the_shipped_judge_can_be_read() {
        assert!(Judge::from_text(include_str!("evaluator.txt")).is_some());
    }
}
