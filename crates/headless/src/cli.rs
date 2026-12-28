//! Command-line arguments. A mistake in them ends the program with exit code 2
//! instead of being ignored: a typo must not pass for a result.

/// Understood by every command.
const COMMON: &str = "--units= --rules=";

/// Every command and the flags it reads; `=` marks those that take a value.
const COMMANDS: &[(&str, &str)] = &[
    ("ai-vs-ai", "--battles= --budget= --seed= --a= --b= --map= --mirror --weather= --attacker-more="),
    ("bench", "--budget= --weather="),
    ("replay-check", "--seed= --weather= --attacker-more="),
    ("trace", "--seed= --every= --map= --budget= --weather= --attacker-more="),
    ("duel", "--a= --b= --params= --seeds= --budget= --seed= --map= --held-out --asym --list --weather= --attacker-more="),
    ("duel-trace", "--a= --b= --params= --seed= --map= --budget= --swap --every= --brief --weather= --attacker-more="),
    ("tune", "--out= --generations= --battles= --only= --budget= --weather= --attacker-more="),
    ("lab", "--fights= --only= --csv="),
    ("anatomy", "--a= --b= --seeds= --csv= --weather= --attacker-more="),
    ("exam", "--a= --b= --params= --variations= --only= --held-out --new --csv="),
    ("balance", "--ai= --try= --seeds= --seed= --fights= --budget= --csv= --weather= --attacker-more="),
    ("matchup", "--ai= --seeds= --seed= --budget= --only= --attacker-more="),
    ("evaluate", "--a= --b= --seeds= --only= --asym --list --weather= --attacker-more="),
    ("regret", "--a= --b= --role= --battles= --csv= --for= --horizon= --weather= --attacker-more="),
    ("forks", "--a= --foes= --battles= --seed= --tries= --for= --horizon= --csv= --weather= --attacker-more="),
    ("learn", "--data= --fresh= --out="),
    ("fights", "--n= --seed= --csv="),
    ("siege", "--battles= --seed= --map= --budget= --a= --b= --weather= --attacker-more= --trace --every="),
    ("scenarios", "--battles= --a= --b="),
    ("naval", "--battles= --a= --b= --map= --budget= --seed= --weather= --fleet-a= --fleet-b= --mirror --scenarios --check"),
];

/// Reports a mistake in the arguments and ends the program.
pub fn wrong(what: impl std::fmt::Display) -> ! {
    eprintln!("{what}");
    std::process::exit(2);
}

/// Ends the program if `--only` leaves nothing of `names`, which would look like
/// an empty result.
pub fn check_only<'a>(only: Option<&str>, names: impl IntoIterator<Item = &'a str>) {
    let names: Vec<&str> = names.into_iter().collect();
    if let Some(o) = only.filter(|o| !names.iter().any(|n| n.contains(o))) {
        wrong(format_args!("--only: nothing is called '{o}'; there are: {}", names.join(", ")));
    }
}

/// The first word is the command.
pub struct Args(Vec<String>);

impl Args {
    pub fn from_env() -> Args {
        let mut args: Vec<String> = std::env::args().skip(1).collect();
        if args.is_empty() {
            args.push("ai-vs-ai".into());
        }
        Args(args)
    }

    pub fn command(&self) -> &str {
        &self.0[0]
    }

    /// The flags of this command, or nothing if there is no such command.
    fn flags(&self) -> Option<impl Iterator<Item = &'static str>> {
        let (_, own) = COMMANDS.iter().find(|(c, _)| *c == self.command())?;
        Some(COMMON.split(' ').chain(own.split(' ')))
    }

    /// Unknown commands and flags, missing values and stray words.
    pub fn problems(&self) -> Vec<String> {
        let Some(flags) = self.flags() else {
            let all: Vec<&str> = COMMANDS.iter().map(|c| c.0).collect();
            return vec![format!("unknown command '{}'; there are: {}", self.command(), all.join(", "))];
        };
        let flags: Vec<&str> = flags.collect();
        let mut out = Vec::new();
        let mut args = self.0[1..].iter().peekable();
        while let Some(a) = args.next() {
            if !a.starts_with("--") {
                out.push(format!("unexpected '{a}'"));
            } else if flags.iter().any(|f| f.strip_suffix('=') == Some(a)) {
                if args.next_if(|v| !v.starts_with("--")).is_none() {
                    out.push(format!("{a} needs a value"));
                }
            } else if !flags.contains(&a.as_str()) {
                out.push(format!("{} has no {a}; it has: {}", self.command(), flags.join(" ")));
                // Its value, if it has one, is no second mistake.
                args.next_if(|v| !v.starts_with("--"));
            }
        }
        out
    }

    /// Catches a flag that isn't in `COMMANDS`, the first time it is read.
    fn assert_listed(&self, k: &str) {
        debug_assert!(self.flags().is_none_or(|mut f| f.any(|f| f.trim_end_matches('=') == k)), "add {k} to {}", self.command());
    }

    pub fn has(&self, k: &str) -> bool {
        self.assert_listed(k);
        self.0.iter().any(|a| a == k)
    }

    pub fn get(&self, k: &str) -> Option<&str> {
        self.assert_listed(k);
        self.0.iter().position(|a| a == k).and_then(|i| self.0.get(i + 1)).map(|s| s.as_str())
    }

    pub fn num<T: std::str::FromStr>(&self, k: &str, d: T) -> T {
        self.get(k).map_or(d, |v| v.parse().unwrap_or_else(|_| wrong(format_args!("{k}: '{v}' isn't a number it can take"))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn problems(line: &str) -> Vec<String> {
        Args(line.split_whitespace().map(str::to_string).collect()).problems()
    }

    #[test]
    fn mistakes_are_found() {
        for (line, says) in [
            ("dual --a hard", "unknown command 'dual'"),
            ("duel --sedes 3", "no --sedes"),
            ("lab --seeds 3", "no --seeds"),
            ("duel --seeds --list", "--seeds needs a value"),
            ("exam --a", "--a needs a value"),
            ("duel hard", "unexpected 'hard'"),
            ("duel --list yes", "unexpected 'yes'"),
        ] {
            let found = problems(line);
            assert!(found.len() == 1 && found[0].contains(says), "{line}: {found:?}");
        }
    }

    /// The README's examples, with every optional part.
    #[test]
    fn the_documented_commands_are_right() {
        let readme = include_str!("../../../README.md");
        let examples: Vec<&str> = readme.lines().filter_map(|l| l.strip_prefix("cargo run --release -p headless -- ")).collect();
        for example in &examples {
            // What is in quotes is one word.
            let line: String = example.split('"').enumerate().map(|(i, part)| if i % 2 == 1 { "quoted" } else { part }).collect();
            let line = line.split('#').next().unwrap().replace(['[', ']'], " ");
            assert_eq!(problems(&line), Vec::<String>::new(), "{example}");
        }
        for (command, _) in COMMANDS {
            assert!(examples.iter().any(|e| e.split(' ').next() == Some(command)), "the README doesn't mention {command}");
        }
    }
}
