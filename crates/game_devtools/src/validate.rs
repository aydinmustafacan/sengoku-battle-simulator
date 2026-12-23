//! Loads an input script and finds its mistakes before the game starts, so
//! that a typo is reported with its line instead of failing (or being
//! silently ignored) halfway through a run.
use crate::script::{parse_key, ron_options, Cond, Point, Script, Step, UnitRef};
use game_core::args::flag_problems;
use game_core::state::Content;
use sim_core::UnitClass;

/// A valid script and the source line of each step.
#[derive(Debug)]
pub struct Loaded {
    pub script: Script,
    pub lines: Vec<usize>,
}

/// Every problem found, as `file:line: message`.
pub fn load(file: &str, text: &str, content: &Content) -> Result<Loaded, Vec<String>> {
    let script: Script = ron_options().from_str(text).map_err(|e| vec![format!("{file}:{}: {}", e.span.start.line, e.code)])?;
    let lines = step_lines(text);
    let mut problems: Vec<String> = launch_problems(&script.launch, content).iter().map(|p| format!("{file}: launch: {p}")).collect();
    for (i, step) in script.steps.iter().enumerate() {
        let line = lines.get(i).copied().unwrap_or(0);
        problems.extend(step_problems(step, content).iter().map(|p| format!("{file}:{line}: {p}")));
    }
    if problems.is_empty() {
        Ok(Loaded { script, lines })
    } else {
        Err(problems)
    }
}

fn launch_problems(launch: &[String], content: &Content) -> Vec<String> {
    let mut out = flag_problems(launch);
    // The game falls back to another map or battle if these don't exist.
    let value = |flag: &str| launch.iter().position(|a| a == flag).and_then(|i| launch.get(i + 1));
    if let Some(m) = value("--map").filter(|m| content.map(m).is_none()) {
        out.push(format!("no map '{m}'"));
    }
    if let Some(s) = value("--scenario").filter(|s| !content.scenarios.iter().any(|(stem, _)| stem == *s)) {
        out.push(format!("no scenario '{s}'"));
    }
    for flag in ["--input-script", "--record-script", "--script-out", "--script-report"] {
        if launch.iter().any(|a| a == flag) {
            out.push(format!("'{flag}' only works on the command line"));
        }
    }
    out
}

fn step_problems(step: &Step, content: &Content) -> Vec<String> {
    let mut keys: Vec<&String> = Vec::new();
    let mut units: Vec<&UnitRef> = Vec::new();
    match step {
        Step::Key(k) | Step::KeyDown(k) | Step::KeyUp(k) | Step::Hold(k, _) => keys.push(k),
        Step::Chord(ks) => keys.extend(ks),
        Step::Raw(f) => keys.extend(f.keys.iter().map(|(k, _)| k)),
        Step::MoveMouse(p) | Step::Click(_, p) | Step::DoubleClick(_, p) | Step::Focus(p) => units.extend(point_unit(p)),
        Step::Drag(_, a, b, _) => units.extend(point_unit(a).into_iter().chain(point_unit(b))),
        Step::Expect(c) | Step::ExpectNow(c) | Step::Require(c) | Step::WaitUntil(c, _) => cond_units(c, &mut units),
        Step::Wait(_)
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
    bad_keys.chain(bad_units).collect()
}

fn point_unit(p: &Point) -> Option<&UnitRef> {
    match p {
        Point::At(r) | Point::Rel(r, ..) => Some(r),
        Point::Screen(..) | Point::ScreenFrac(..) | Point::World(..) | Point::Ui(_) => None,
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
        | Cond::FireAtWill(r, _)
        | Cond::AliveBetween(r, ..)
        | Cond::MoraleBetween(r, ..)
        | Cond::Morale(r, _)
        | Cond::Routing(r, _)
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
        | Cond::Phase(_)
        | Cond::Winner(_)
        | Cond::Screen(_)
        | Cond::NoCommandErrors
        | Cond::OverUi(_)
        | Cond::UiVisible(_)
        | Cond::UiEnabled(_)
        | Cond::UiSelected(..)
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

/// The line on which each entry of `steps: [...]` starts. RON doesn't report
/// positions of parsed values, so this scans the (already parsed, so
/// well-formed) text.
fn step_lines(text: &str) -> Vec<usize> {
    let b = text.as_bytes();
    let (mut i, mut line, mut depth) = (0, 1, 0u32);
    let mut lines = Vec::new();
    let mut word = String::new(); // the last identifier at header level
    let mut in_steps = false;
    let mut entry_next = false;
    while i < b.len() {
        let start = i;
        let rest = &text[i..];
        if rest.starts_with("//") {
            i += rest.find('\n').unwrap_or(rest.len());
            continue;
        }
        if rest.starts_with("/*") {
            // Block comments nest.
            let mut open = 0;
            loop {
                match &b[i..] {
                    [b'/', b'*', ..] => (open, i) = (open + 1, i + 2),
                    [b'*', b'/', ..] => (open, i) = (open - 1, i + 2),
                    [] => break,
                    _ => i += 1,
                }
                if open == 0 {
                    break;
                }
            }
            line += text[start..i].matches('\n').count();
            continue;
        }
        let c = b[i];
        if c.is_ascii_whitespace() {
            line += (c == b'\n') as usize;
            i += 1;
            continue;
        }
        if in_steps && depth == 2 && entry_next && c != b']' {
            lines.push(line);
            entry_next = false;
        }
        let hashes = rest[1..].bytes().take_while(|&h| h == b'#').count();
        match c {
            b'r' if b.get(i + 1 + hashes) == Some(&b'"') => {
                let close = format!("\"{}", "#".repeat(hashes));
                let body = i + 2 + hashes;
                i = text[body..].find(&close).map_or(b.len(), |n| body + n + close.len());
            }
            b'"' => {
                i += 1;
                while i < b.len() && b[i] != b'"' {
                    i += if b[i] == b'\\' { 2 } else { 1 };
                }
                i += 1;
            }
            b'(' | b'[' | b'{' => {
                depth += 1;
                if c == b'[' && depth == 2 && word == "steps" {
                    in_steps = true;
                    entry_next = true;
                }
                i += 1;
            }
            b')' | b']' | b'}' => {
                depth = depth.saturating_sub(1);
                if in_steps && depth == 1 {
                    return lines;
                }
                i += 1;
            }
            b',' => {
                entry_next |= depth == 2;
                i += 1;
            }
            _ if c.is_ascii_alphabetic() || c == b'_' => {
                while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                    i += 1;
                }
                if depth == 1 {
                    word = text[start..i].to_string();
                }
            }
            _ => i += rest.chars().next().map_or(1, char::len_utf8),
        }
        line += text[start..i.min(b.len())].matches('\n').count();
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    fn problems(text: &str) -> Vec<String> {
        load("t.ron", text, &Content::load()).err().unwrap_or_default()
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
            let text = std::fs::read_to_string(&path).unwrap();
            let loaded = load(&path.display().to_string(), &text, &content).unwrap_or_else(|p| panic!("{p:#?}"));
            assert_eq!(loaded.lines.len(), loaded.script.steps.len());
            // Each step's name is what stands on the line reported for it.
            let source: Vec<&str> = text.lines().collect();
            for (step, line) in loaded.script.steps.iter().zip(&loaded.lines) {
                let debug = format!("{step:?}");
                let name = debug.split('(').next().unwrap();
                assert!(source[line - 1].contains(name), "{}:{line} should hold {name}", path.display());
            }
            seen += 1;
        }
        assert!(seen >= 2);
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
    fn step_lines_skip_comments_and_strings() {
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
        assert_eq!(step_lines(text), vec![7, 7, 8, 10, 14]);
        let steps = load("t.ron", text, &Content::load()).unwrap().script.steps;
        assert_eq!(steps.len(), 5);
        assert!(step_lines("(steps: [])").is_empty());
    }
}
