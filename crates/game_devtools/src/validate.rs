//! Loads an input script and finds its mistakes before the game starts, so
//! that a typo is reported with its line instead of failing (or being
//! silently ignored) halfway through a run.
use crate::script::{parse_key, ron_options, Cond, Point, Script, Step, UnitRef};
use game_core::args::flag_problems;
use game_core::session::MAX_TICKS_PER_FRAME;
use game_core::state::Content;
use naval_session::NavalContent;
use serde::de::DeserializeOwned;
use serde::Deserialize;
use sim_core::{UnitClass, DT};
use std::path::{Path, PathBuf};

/// Faster than this, 60 frames a second can't keep up.
const MAX_SPEED: f32 = MAX_TICKS_PER_FRAME as f32 * DT * 60.0;
/// `Repeat` may not blow a script up beyond this.
const MAX_STEPS: usize = 100_000;

/// A valid script, with every `Repeat` and `Include` replaced by the steps it
/// stands for, and the place (`file:line`) each step came from.
#[derive(Debug)]
pub struct Loaded {
    pub script: Script,
    pub places: Vec<String>,
}

/// An included file.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Part {
    #[serde(default, rename = "name")]
    _name: String,
    steps: Vec<Step>,
}

/// Every problem found, as `file:line: message`.
pub fn load(path: &Path, content: &Content) -> Result<Loaded, Vec<String>> {
    let src = Source::read(path).map_err(|e| vec![e])?;
    let mut script: Script = src.parse().map_err(|e| vec![e])?;
    let mut x = Expander { content, steps: Vec::new(), places: Vec::new(), problems: Vec::new(), open_files: vec![canonical(path)] };
    x.problems.extend(launch_problems(&script.launch, content).iter().map(|p| format!("{}: launch: {p}", src.file)));
    x.list(&src, std::mem::take(&mut script.steps), src.steps(), "");
    if !x.problems.is_empty() {
        return Err(x.problems);
    }
    script.steps = x.steps;
    Ok(Loaded { script, places: x.places })
}

fn canonical(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

struct Expander<'a> {
    content: &'a Content,
    steps: Vec<Step>,
    places: Vec<String>,
    problems: Vec<String>,
    /// The file being read and those that include it.
    open_files: Vec<PathBuf>,
}

impl Expander<'_> {
    /// Appends a list of steps that start at `starts`. `via` says which
    /// `Include` led here.
    fn list(&mut self, src: &Source, steps: Vec<Step>, starts: Vec<usize>, via: &str) {
        for (step, start) in steps.into_iter().zip(starts) {
            let line = src.line(start);
            let at = format!("{}:{line}", src.file);
            self.problems.extend(step_problems(&step, self.content).iter().map(|p| format!("{at}: {p}")));
            match step {
                Step::Repeat(n, body) => {
                    let first = self.steps.len();
                    self.list(src, body, src.list_in(start), via);
                    let body = self.steps.split_off(first);
                    let places = self.places.split_off(first);
                    if first + body.len() * n as usize > MAX_STEPS {
                        self.problems.push(format!("{at}: this makes more than {MAX_STEPS} steps"));
                        continue;
                    }
                    for round in 1..=n {
                        self.steps.extend(body.iter().cloned());
                        self.places.extend(places.iter().map(|p| format!("{p} (round {round} of {n})")));
                    }
                }
                Step::Include(file) => {
                    if let Err(e) = self.include(src, &file, &format!(" (from {}:{line}{via})", src.name)) {
                        self.problems.push(format!("{at}: Include: {e}"));
                    }
                }
                step => {
                    self.steps.push(step);
                    self.places.push(format!("{}:{line}{via}", src.name));
                }
            }
        }
    }

    fn include(&mut self, from: &Source, file: &str, via: &str) -> Result<(), String> {
        let src = Source::read(&from.path.with_file_name(file))?;
        let path = canonical(&src.path);
        if self.open_files.contains(&path) {
            return Err(format!("{file} includes itself"));
        }
        let part: Part = src.parse().map_err(|e| format!("{e} (an included file has only `name` and `steps`)"))?;
        self.open_files.push(path);
        self.list(&src, part.steps, src.steps(), via);
        self.open_files.pop();
        Ok(())
    }
}

fn launch_problems(launch: &[String], content: &Content) -> Vec<String> {
    let mut out = flag_problems(launch);
    // The game falls back to another map or battle if these don't exist.
    let value = |flag: &str| launch.iter().position(|a| a == flag).and_then(|i| launch.get(i + 1));
    let naval = launch.iter().any(|a| a == "--naval" || a == "--naval-scenario").then(NavalContent::load);
    let known = |map: &str| naval.as_ref().map_or(content.map(map).is_some(), |n| n.map(map).is_some());
    if let Some(m) = value("--map").filter(|m| !known(m)) {
        out.push(format!("no map '{m}'"));
    }
    if let (Some(s), Some(n)) = (value("--naval-scenario"), &naval) {
        if !n.scenarios.iter().any(|(stem, _)| stem == s) {
            out.push(format!("no naval scenario '{s}'"));
        }
    }
    if let Some(s) = value("--scenario").filter(|s| !content.scenarios.iter().any(|(stem, _)| stem == *s)) {
        out.push(format!("no scenario '{s}'"));
    }
    if let Some(w) = value("--weather").filter(|w| !matches!(w.as_str(), "rain" | "fog")) {
        out.push(format!("no weather '{w}' (rain or fog)"));
    }
    if let Some(s) = value("--season").filter(|s| sim_core::Season::parse(s).is_none()) {
        out.push(format!("no season '{s}' (spring, summer, autumn or winter)"));
    }
    for flag in ["--input-script", "--record-script", "--script-out", "--script-report", "--sturdy"] {
        if launch.iter().any(|a| a == flag) {
            out.push(format!("'{flag}' only works on the command line"));
        }
    }
    out
}

fn step_problems(step: &Step, content: &Content) -> Vec<String> {
    let mut other = None;
    let mut keys: Vec<&String> = Vec::new();
    let mut units: Vec<&UnitRef> = Vec::new();
    match step {
        Step::Key(k) | Step::KeyDown(k) | Step::KeyUp(k) | Step::Hold(k, _) => keys.push(k),
        Step::Chord(ks) => keys.extend(ks),
        Step::Raw(f) => keys.extend(f.keys.iter().map(|(k, _)| k)),
        Step::MoveMouse(p) | Step::Click(_, p) | Step::DoubleClick(_, p) | Step::Focus(p) => units.extend(point_unit(p)),
        Step::Drag(_, a, b, _) => units.extend(point_unit(a).into_iter().chain(point_unit(b))),
        Step::Expect(c) | Step::ExpectNow(c) | Step::Require(c) | Step::WaitUntil(c, _) => cond_units(c, &mut units),
        Step::SetSpeed(v) if !(*v > 0.0 && *v <= MAX_SPEED) => {
            other = Some(format!("speed must be above 0 and at most {MAX_SPEED} (pause with Key(\"B\"))"));
        }
        Step::Repeat(0, _) => other = Some("Repeat(0) does nothing".to_string()),
        Step::SetSpeed(_)
        | Step::RunTicks(_)
        | Step::Repeat(..) // its steps are checked one by one
        | Step::Include(_)
        | Step::Wait(_)
        | Step::WaitFrames(_)
        | Step::Log(_)
        | Step::Press(_)
        | Step::Release(_)
        | Step::ClickUi(_)
        | Step::Scroll(_)
        | Step::ClearErrors
        | Step::DumpUnits
        | Step::DumpUi
        | Step::Screenshot(_)
        | Step::Quit => {}
    }
    let bad_keys = keys.into_iter().filter(|k| parse_key(k).is_none()).map(|k| format!("unknown key '{k}'"));
    let bad_units = units.into_iter().filter_map(|u| match u {
        UnitRef::OwnNamed(n) | UnitRef::EnemyNamed(n) if !is_unit_name(n, content) => {
            Some(format!("no unit type is called '{n}' (names look like \"Yari Ashigaru I\")"))
        }
        _ => None,
    });
    bad_keys.chain(bad_units).chain(other).collect()
}

fn point_unit(p: &Point) -> Option<&UnitRef> {
    match p {
        Point::At(r) | Point::Rel(r, ..) => Some(r),
        Point::Screen(..)
        | Point::ScreenFrac(..)
        | Point::World(..)
        | Point::Ui(_)
        | Point::UiAt(..)
        | Point::Ship(_)
        | Point::OffShip(..) => None,
    }
}

/// The units a condition refers to.
pub(crate) fn cond_units<'a>(c: &'a Cond, out: &mut Vec<&'a UnitRef>) {
    match c {
        Cond::Selected(r)
        | Cond::Hovered(r)
        | Cond::Order(r, _)
        | Cond::Facing(r, ..)
        | Cond::FilesBetween(r, ..)
        | Cond::Running(r, _)
        | Cond::Gait(r, _)
        | Cond::Queued(r, _)
        | Cond::FireAtWill(r, _)
        | Cond::AliveBetween(r, ..)
        | Cond::MoraleBetween(r, ..)
        | Cond::Morale(r, _)
        | Cond::Routing(r, _)
        | Cond::Storey(r, _)
        | Cond::Exists(r) => out.push(r),
        Cond::Attacking(a, b) => out.extend([a, b]),
        Cond::DestNear(r, p, _) | Cond::AnchorNear(r, p, _) => out.extend(std::iter::once(r).chain(point_unit(p))),
        Cond::Not(c) => cond_units(c, out),
        Cond::All(cs) | Cond::Any(cs) => cs.iter().for_each(|c| cond_units(c, out)),
        Cond::SelectionCount(_)
        | Cond::GroupSize(..)
        | Cond::Paused(_)
        | Cond::Speed(_)
        | Cond::View(_)
        | Cond::PhotoMode(_)
        | Cond::Pictures(_)
        | Cond::Intro(_)
        | Cond::Phase(_)
        | Cond::Winner(_)
        | Cond::Screen(_)
        | Cond::NoCommandErrors
        | Cond::OverUi(_)
        | Cond::UiVisible(_)
        | Cond::UiEnabled(_)
        | Cond::UiSelected(..)
        | Cond::PiecesFallen(_)
        | Cond::PiecesAlight(_)
        | Cond::Ship(..)
        | Cond::BattleTick(_)
        | Cond::BattleHash(_) => {}
    }
}

/// Could the sim give a unit this name? Generals carry the plain type name,
/// others a numeral after it.
fn is_unit_name(name: &str, content: &Content) -> bool {
    content.defs.defs.iter().any(|d| match name.strip_prefix(d.name.as_str()) {
        Some(rest) if d.class == UnitClass::General => rest.is_empty(),
        Some(rest) => rest.strip_prefix(' ').is_some_and(|n| !n.is_empty() && n.chars().all(|c| "IVX".contains(c))),
        None => false,
    })
}

/// A script file. RON doesn't report where parsed values stand, so this finds
/// list entries by scanning the (already parsed, so well-formed) text.
struct Source {
    path: PathBuf,
    /// The path as given, for problems, and just the file name, for the run.
    file: String,
    name: String,
    text: String,
    newlines: Vec<usize>,
}

impl Source {
    fn read(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        Ok(Source {
            path: path.to_path_buf(),
            file: path.display().to_string(),
            name: path.file_name().unwrap_or_default().to_string_lossy().to_string(),
            newlines: text.match_indices('\n').map(|(i, _)| i).collect(),
            text,
        })
    }

    fn parse<T: DeserializeOwned>(&self) -> Result<T, String> {
        ron_options().from_str(&self.text).map_err(|e| format!("{}:{}: {}", self.file, e.span.start.line, e.code))
    }

    fn line(&self, offset: usize) -> usize {
        self.newlines.partition_point(|&n| n < offset) + 1
    }

    /// Where each entry of the header's `steps: [...]` starts.
    fn steps(&self) -> Vec<usize> {
        let (mut at, mut depth, mut word) = (0, 0, "");
        while let Some((start, end)) = next_token(&self.text, at) {
            let token = &self.text[start..end];
            match token {
                "[" if depth == 1 && word == "steps" => return self.entries(end),
                "(" | "[" | "{" => depth += 1,
                ")" | "]" | "}" => depth -= 1,
                ":" => {}
                _ if depth == 1 => word = token,
                _ => {}
            }
            at = end;
        }
        Vec::new()
    }

    /// Where each entry of the first list after `offset` starts.
    fn list_in(&self, offset: usize) -> Vec<usize> {
        let mut at = offset;
        while let Some((start, end)) = next_token(&self.text, at) {
            if &self.text[start..end] == "[" {
                return self.entries(end);
            }
            at = end;
        }
        Vec::new()
    }

    /// Where each entry starts, up to the bracket that closes the list.
    fn entries(&self, mut at: usize) -> Vec<usize> {
        let (mut depth, mut expect_entry, mut out) = (0, true, Vec::new());
        while let Some((start, end)) = next_token(&self.text, at) {
            let token = &self.text[start..end];
            if token == "]" && depth == 0 {
                break;
            }
            if std::mem::take(&mut expect_entry) {
                out.push(start);
            }
            match token {
                "(" | "[" | "{" => depth += 1,
                ")" | "]" | "}" => depth -= 1,
                "," => expect_entry = depth == 0,
                _ => {}
            }
            at = end;
        }
        out
    }
}

/// The range of the next word, string or symbol, skipping space and comments.
fn next_token(text: &str, mut at: usize) -> Option<(usize, usize)> {
    loop {
        let rest = &text[at..];
        let first = rest.chars().next()?;
        if first.is_whitespace() {
            at += first.len_utf8();
        } else if rest.starts_with("//") {
            at += rest.find('\n').unwrap_or(rest.len());
        } else if rest.starts_with("/*") {
            // Block comments nest.
            let mut open = 1;
            at += 2;
            while open > 0 {
                let i = text[at..].find(['/', '*'])? + at;
                (open, at) = match text.as_bytes().get(i..i + 2) {
                    Some(b"/*") => (open + 1, i + 2),
                    Some(b"*/") => (open - 1, i + 2),
                    _ => (open, i + 1),
                };
            }
        } else {
            break;
        }
    }
    let rest = &text[at..];
    let hashes = rest.bytes().skip(1).take_while(|&b| b == b'#').count();
    let len = if rest.starts_with('r') && rest[1 + hashes..].starts_with('"') {
        let close = format!("\"{}", "#".repeat(hashes));
        let body = hashes + 2;
        body + rest[body..].find(&close)? + close.len()
    } else if let Some(body) = rest.strip_prefix('"') {
        let mut escaped = false;
        let end = body.find(|c| {
            let end = c == '"' && !escaped;
            escaped = c == '\\' && !escaped;
            end
        })?;
        end + 2
    } else {
        let word = rest.find(|c: char| !c.is_alphanumeric() && c != '_').unwrap_or(rest.len());
        word.max(rest.chars().next()?.len_utf8())
    };
    Some((at, at + len))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    /// A folder of script files, removed afterwards.
    struct Files(PathBuf);

    impl Files {
        fn new(files: &[(&str, &str)]) -> Self {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let dir = std::env::temp_dir().join(format!("script-test-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
            std::fs::create_dir_all(&dir).unwrap();
            for (name, text) in files {
                std::fs::write(dir.join(name), text).unwrap();
            }
            Files(dir)
        }
        fn load(&self) -> Result<Loaded, Vec<String>> {
            let shorten = |p: String| p.replace(&format!("{}/", self.0.display()), "");
            load(&self.0.join("t.ron"), &Content::load()).map_err(|ps| ps.into_iter().map(shorten).collect())
        }
    }

    impl Drop for Files {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn problems(text: &str) -> Vec<String> {
        Files::new(&[("t.ron", text)]).load().err().unwrap_or_default()
    }

    fn assert_problem(text: &str, expected: &str) {
        let p = problems(text);
        assert!(p.len() == 1 && p[0].contains(expected), "wanted one problem with '{expected}', got {p:#?}");
    }

    /// CI can't run the play-tests, but it can tell that they are well-formed.
    #[test]
    fn shipped_scripts_are_valid() {
        let content = Content::load();
        let mut seen = 0;
        for f in std::fs::read_dir(content.assets.join("scripts")).unwrap() {
            let path = f.unwrap().path();
            if path.is_dir() {
                continue; // `parts/` is checked through the scripts that include it
            }
            let loaded = load(&path, &content).unwrap_or_else(|p| panic!("{p:#?}"));
            assert_eq!(loaded.places.len(), loaded.script.steps.len());
            // Each step's name is what stands on the line reported for it.
            for (step, place) in loaded.script.steps.iter().zip(&loaded.places) {
                let debug = format!("{step:?}");
                let name = debug.split('(').next().unwrap();
                let mut at = place.split([':', ' ']);
                let file = at.next().unwrap();
                let line: usize = at.next().unwrap().parse().unwrap();
                let text = [path.with_file_name(file), path.with_file_name("parts").join(file)];
                let text = text.iter().find_map(|f| std::fs::read_to_string(f).ok()).unwrap();
                assert!(text.lines().nth(line - 1).unwrap().contains(name), "{place} should hold {name}");
            }
            seen += 1;
        }
        assert!(seen >= 3);
    }

    #[test]
    fn header_typos_are_reported_with_their_line() {
        assert_problem("(\n    windw: Some((800, 600)),\n    steps: [],\n)", "t.ron:2: ");
        assert_problem("(steps: [\n  Raw((cursr: Some((1, 2)))),\n])", "t.ron:2: ");
    }

    #[test]
    fn bad_launch_arguments_are_reported() {
        let launch = |args: &str| format!("(launch: [{args}], steps: [])");
        assert_eq!(problems(&launch(r#""--quick", "--map", "open_plains", "--seed", "3", "--mute""#)), Vec::<String>::new());
        assert_problem(&launch(r#""--quik""#), "unknown flag '--quik'");
        assert_problem(&launch(r#""--quick", "--seed", "--3d""#), "'--seed' needs a value");
        assert_problem(&launch(r#""--quick", "7""#), "unexpected '7'");
        assert_problem(&launch(r#""--quick", "--map", "open_plain""#), "no map 'open_plain'");
        assert_problem(&launch(r#""--scenario", "nope""#), "no scenario 'nope'");
        assert_eq!(problems(&launch(r#""--naval", "--map", "open_bay""#)), Vec::<String>::new());
        assert_problem(&launch(r#""--naval", "--map", "open_plains""#), "no map 'open_plains'");
        assert_problem(&launch(r#""--naval-scenario", "nope""#), "no naval scenario 'nope'");
        assert_problem(&launch(r#""--quick", "--weather", "snow""#), "no weather 'snow'");
        assert_problem(&launch(r#""--quick", "--season", "monsoon""#), "no season 'monsoon'");
        assert_problem(&launch(r#""--script-out", "x""#), "only works on the command line");
    }

    #[test]
    fn every_bad_step_is_reported() {
        let p = problems(
            r#"(steps: [
                Key("Spce"),
                Chord(["Ctrl", "A"]),
                Hold("Nope", 1),
                Click(Left, At(OwnNamed("Katana Samurai"))),
                Expect(Not(Any([Selected(OwnNamed("Katana Samurai I")), Routing(EnemyNamed("Katanas II"), true)]))),
                Expect(Selected(OwnNamed("General's Hatamoto"))),
            ])"#,
        );
        assert_eq!(p.len(), 4, "{p:#?}");
        assert!(p[0].starts_with("t.ron:2: unknown key 'Spce'"));
        assert!(p[1].starts_with("t.ron:4: unknown key 'Nope'"));
        assert!(p[2].starts_with("t.ron:5: ") && p[2].contains("'Katana Samurai'"));
        assert!(p[3].starts_with("t.ron:6: ") && p[3].contains("'Katanas II'"));
    }

    #[test]
    fn places_skip_comments_and_strings() {
        let text = r##"// steps: [
(
    name: "steps: [ \" (",
    launch: ["--quick"], /* [ /* nested */
    */
    steps: [ // Key("A"),
        Log("a ] ( // \" b"), Wait(1),
        Log(r#"raw " ]
            two lines"#),
        Expect(All([
            Paused(true),
        ])),

        Quit
    ],
    verbose: true,
)"##;
        let loaded = Files::new(&[("t.ron", text)]).load().unwrap();
        assert_eq!(loaded.places, ["t.ron:7", "t.ron:7", "t.ron:8", "t.ron:10", "t.ron:14"]);
        assert!(Files::new(&[("t.ron", "(steps: [])")]).load().unwrap().places.is_empty());
    }

    #[test]
    fn repeat_and_include_expand_in_place() {
        let files = Files::new(&[
            ("t.ron", "(steps: [\nWait(1),\nRepeat(2, [\n  Key(\"A\"),\n  Include(\"part.ron\"),\n]),\nQuit])"),
            ("part.ron", "(\nname: \"part\", steps: [\nWait(2)])"),
        ]);
        let loaded = files.load().unwrap();
        let steps: Vec<String> = loaded.script.steps.iter().map(|s| format!("{s:?}")).collect();
        assert_eq!(steps, ["Wait(1.0)", "Key(\"A\")", "Wait(2.0)", "Key(\"A\")", "Wait(2.0)", "Quit"]);
        assert_eq!(loaded.places[2], "part.ron:3 (from t.ron:5) (round 1 of 2)");
        assert_eq!(loaded.places[3], "t.ron:4 (round 2 of 2)");
        assert_eq!(loaded.places[5], "t.ron:7");
    }

    #[test]
    fn mistakes_in_repeat_and_include_are_reported_once() {
        assert_problem("(steps: [\nRepeat(3, [\nKey(\"Spce\")])])", "t.ron:3: unknown key");
        assert_problem("(steps: [Repeat(0, [Quit])])", "Repeat(0)");
        assert_problem("(steps: [Repeat(1000, [Repeat(1000, [Quit])])])", "more than");
        assert_problem("(steps: [\nInclude(\"nope.ron\")])", "t.ron:2: Include: cannot read");
        assert_problem("(steps: [Include(\"t.ron\")])", "includes itself");
        let files = Files::new(&[("t.ron", "(steps: [Include(\"b.ron\")])"), ("b.ron", "(launch: [\"--quick\"], steps: [])")]);
        assert!(files.load().unwrap_err()[0].contains("only `name` and `steps`"));
        let files = Files::new(&[("t.ron", "(steps: [Include(\"b.ron\")])"), ("b.ron", "(steps: [\n\nKey(\"Nope\")])")]);
        assert_eq!(files.load().unwrap_err(), ["b.ron:3: unknown key 'Nope'"]);
    }

    #[test]
    fn speeds_the_game_cannot_keep_are_rejected() {
        assert_problem("(steps: [SetSpeed(0)])", "speed must be");
        assert_problem("(steps: [SetSpeed(1000)])", "speed must be");
        assert!(problems("(steps: [SetSpeed(20), RunTicks(100)])").is_empty());
    }
}
