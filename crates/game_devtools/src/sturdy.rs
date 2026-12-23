//! Turns recorded input into the steps a person would write: widgets by
//! label, units by name and battlefield positions in metres, instead of
//! frame-by-frame pixels. Such a recording survives changes of layout and
//! balance, but its timing is only close to the original, not exact.
use crate::script::{Btn, RawFrame};
use bevy::math::Vec2;
use game_ui::uitarget::{self, UiTarget};

const FPS: f32 = 60.0;
/// Pixels the game lets the mouse slip during a click (see `mouse_orders`).
const CLICK_SLIP: f32 = 6.0;
/// The game's double click: this close in time (0.35 s) and space.
const DOUBLE_FRAMES: u64 = 21;
const DOUBLE_SLIP: f32 = 12.0;
/// A key held longer than this is a `Hold`, not a tap.
const TAP_FRAMES: u64 = 12;
/// Pauses shorter than this are not worth a `Wait`.
const MIN_WAIT: u64 = 6;

/// What the player saw under the cursor this frame.
#[derive(Default)]
pub struct Scene {
    pub cursor: Vec2,
    pub ui: Vec<UiTarget>,
    /// The cursor is over a panel, or there is no battlefield at all.
    pub over_ui: bool,
    /// Where the cursor points on the battlefield.
    pub ground: Option<Vec2>,
    /// The unit under the cursor: its name, and whether it is the player's.
    pub unit: Option<(String, bool)>,
}

impl Scene {
    /// The topmost widget under the cursor that its label finds again.
    fn widget(&self) -> Option<&UiTarget> {
        let at = (self.cursor.x, self.cursor.y).into();
        let w = self.ui.iter().rev().find(|t| self.over_ui && t.rect.contains(at))?;
        uitarget::find(&self.ui, &w.label).filter(|f| f.rect == w.rect && f.enabled).map(|_| w)
    }

    /// The exact place under the cursor.
    fn place(&self) -> String {
        if let Some(w) = self.widget() {
            let (x, y) = ((self.cursor.x - w.rect.min.x) / w.rect.width(), (self.cursor.y - w.rect.min.y) / w.rect.height());
            return format!("UiAt({:?}, {x:.3}, {y:.3})", w.label);
        }
        match self.ground {
            Some(p) if !self.over_ui => format!("World({:.1}, {:.1})", p.x, p.y),
            _ => self.pixel(),
        }
    }

    fn pixel(&self) -> String {
        format!("Screen({:.0}, {:.0})", self.cursor.x, self.cursor.y)
    }

    /// What a click here is meant for.
    fn click_target(&self, btn: Btn) -> String {
        match (btn, &self.unit) {
            (Btn::Middle, _) => self.pixel(),
            (Btn::Left, _) if self.widget().is_some_and(|w| !w.positional) => format!("Ui({:?})", self.widget().unwrap().label),
            // Units beyond the tenth of a type share the numeral "+".
            (_, Some((name, _))) if self.over_ui || name.ends_with('+') => self.place(),
            (_, Some((name, false))) => format!("At(EnemyNamed({name:?}))"),
            // A right click on one's own unit means the ground it stands on.
            (Btn::Left, Some((name, true))) => format!("At(OwnNamed({name:?}))"),
            _ => self.place(),
        }
    }
}

struct Press {
    btn: Btn,
    frame: u64,
    at: Vec2,
    target: String,
    place: String,
    /// The button under the cursor; releasing over it still counts as a click.
    widget: Option<UiTarget>,
}

enum Kind {
    KeyDown(String),
    Click(Btn, Vec2, String),
    Other,
}

struct Entry {
    start: u64,
    end: u64,
    text: String,
    kind: Kind,
}

#[derive(Default)]
pub struct Translator {
    out: Vec<Entry>,
    held: Vec<Press>,
    /// Where the steps so far leave the cursor.
    cursor: Option<Vec2>,
}

impl Translator {
    fn push(&mut self, start: u64, end: u64, text: String, kind: Kind) {
        self.out.push(Entry { start, end, text, kind });
    }

    /// One frame of input.
    pub fn frame(&mut self, frame: u64, input: &RawFrame, scene: &Scene) {
        for (key, down) in &input.keys {
            self.key(frame, key, *down);
        }
        for (btn, down) in &input.buttons {
            if *down {
                self.held.push(Press {
                    btn: *btn,
                    frame,
                    at: scene.cursor,
                    target: scene.click_target(*btn),
                    place: if *btn == Btn::Middle { scene.pixel() } else { scene.place() },
                    widget: scene.widget().filter(|w| !w.positional && *btn == Btn::Left).cloned(),
                });
            } else if let Some(i) = self.held.iter().position(|p| p.btn == *btn) {
                let press = self.held.remove(i);
                self.release(frame, press, scene);
            }
        }
        if input.wheel.is_some() || input.wheel_px.is_some() {
            // Scrolling zooms or scrolls a list, depending on what is below.
            if self.cursor.is_none_or(|c| c.distance(scene.cursor) > 20.0) {
                self.push(frame, frame, format!("MoveMouse({})", scene.place()), Kind::Other);
                self.cursor = Some(scene.cursor);
            }
        }
        if let Some(lines) = input.wheel {
            self.push(frame, frame, format!("Scroll({lines:?})"), Kind::Other);
        }
        if let Some(px) = input.wheel_px {
            self.push(frame, frame, format!("Raw((wheel_px: {px:?}))"), Kind::Other);
        }
    }

    fn key(&mut self, frame: u64, key: &str, down: bool) {
        if down {
            self.push(frame, frame, format!("KeyDown({key:?})"), Kind::KeyDown(key.into()));
            return;
        }
        match self.out.last_mut() {
            // Nothing happened while it was held: a tap or a hold.
            Some(e) if self.held.is_empty() && matches!(&e.kind, Kind::KeyDown(k) if k == key) => {
                let frames = frame - e.start;
                e.text = if frames <= TAP_FRAMES { format!("Key({key:?})") } else { format!("Hold({key:?}, {:.2})", frames as f32 / FPS) };
                e.end = frame;
                e.kind = Kind::Other;
            }
            _ => self.push(frame, frame, format!("KeyUp({key:?})"), Kind::Other),
        }
    }

    fn release(&mut self, frame: u64, press: Press, scene: &Scene) {
        self.cursor = Some(scene.cursor);
        let Press { btn, frame: start, at, target, .. } = press;
        let on_widget = press.widget.is_some_and(|w| w.rect.contains((scene.cursor.x, scene.cursor.y).into()));
        if !on_widget && at.distance(scene.cursor) > CLICK_SLIP {
            let to = if btn == Btn::Middle { scene.pixel() } else { scene.place() };
            let secs = (frame - start) as f32 / FPS;
            self.push(start, frame, format!("Drag({btn:?}, {}, {to}, {secs:.2})", press.place), Kind::Other);
            return;
        }
        if let Some(e) = self.out.last_mut() {
            if let Kind::Click(b, p, first) = &e.kind {
                if *b == btn && frame - e.end < DOUBLE_FRAMES && p.distance(scene.cursor) < DOUBLE_SLIP {
                    e.text = format!("DoubleClick({btn:?}, {first})");
                    e.end = frame;
                    e.kind = Kind::Other;
                    return;
                }
            }
        }
        let text = match target.strip_prefix("Ui(") {
            Some(label) => format!("ClickUi({label}"),
            None => format!("Click({btn:?}, {target})"),
        };
        self.push(start, frame, text, Kind::Click(btn, scene.cursor, target));
    }

    /// The steps so far, with the pauses between them, up to `now`.
    pub fn steps(&self, now: u64) -> Vec<String> {
        let mut out = Vec::new();
        let mut at = 0;
        let mut wait_until = |out: &mut Vec<String>, start: u64, end: u64| {
            let gap = start.saturating_sub(at);
            if gap >= MIN_WAIT {
                out.push(format!("Wait({:.2}),", gap as f32 / FPS));
            }
            at = at.max(end);
        };
        for e in &self.out {
            wait_until(&mut out, e.start, e.end);
            out.push(format!("{},", e.text));
        }
        wait_until(&mut out, now, now);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::script::{ron_options, Script};
    use bevy_egui::egui::Rect;

    fn widget(label: &str, x: f32, positional: bool) -> UiTarget {
        let rect = Rect::from_min_max((x, 0.0).into(), (x + 100.0, 50.0).into());
        UiTarget { label: label.into(), rect, enabled: true, selected: None, positional }
    }
    fn panel(x: f32, y: f32) -> Scene {
        let ui = vec![widget("Pause", 0.0, false), widget("Minimap", 200.0, true)];
        Scene { cursor: Vec2::new(x, y), ui, over_ui: true, ..Default::default() }
    }
    /// Battlefield, one metre a pixel.
    fn field(x: f32, y: f32) -> Scene {
        Scene { cursor: Vec2::new(x, y), ground: Some(Vec2::new(x, y)), ..Default::default() }
    }
    fn on_unit(name: &str, own: bool) -> Scene {
        Scene { unit: Some((name.into(), own)), ..field(500.0, 300.0) }
    }
    fn button(btn: Btn, down: bool) -> RawFrame {
        RawFrame { buttons: vec![(btn, down)], ..Default::default() }
    }
    fn key(k: &str, down: bool) -> RawFrame {
        RawFrame { keys: vec![(k.into(), down)], ..Default::default() }
    }
    fn drag(t: &mut Translator, btn: Btn, (f0, a): (u64, Scene), (f1, b): (u64, Scene)) {
        t.frame(f0, &button(btn, true), &a);
        t.frame(f1, &button(btn, false), &b);
    }
    /// The steps without pauses, which must also be a valid script.
    fn steps(t: &Translator) -> Vec<String> {
        let all = t.steps(0);
        ron_options().from_str::<Script>(&format!("(steps: [{}])", all.join(""))).unwrap();
        all.into_iter().filter(|s| !s.starts_with("Wait")).collect()
    }

    #[test]
    fn clicks_name_what_they_hit() {
        let mut t = Translator::default();
        let click = |t: &mut Translator, btn, f, a: fn() -> Scene| drag(t, btn, (f, a()), (f + 5, a()));
        click(&mut t, Btn::Left, 100, || panel(10.0, 10.0));
        click(&mut t, Btn::Left, 200, || panel(250.0, 10.0));
        click(&mut t, Btn::Left, 300, || panel(150.0, 10.0));
        click(&mut t, Btn::Left, 400, || on_unit("Yari Ashigaru I", true));
        click(&mut t, Btn::Right, 500, || on_unit("Yari Ashigaru I", true));
        click(&mut t, Btn::Right, 600, || on_unit("Yari Ashigaru II", false));
        click(&mut t, Btn::Left, 700, || on_unit("Yari Ashigaru +", true));
        let expected = [
            r#"ClickUi("Pause"),"#,
            r#"Click(Left, UiAt("Minimap", 0.500, 0.200)),"#,
            "Click(Left, Screen(150, 10)),",
            r#"Click(Left, At(OwnNamed("Yari Ashigaru I"))),"#,
            "Click(Right, World(500.0, 300.0)),",
            r#"Click(Right, At(EnemyNamed("Yari Ashigaru II"))),"#,
            "Click(Left, World(500.0, 300.0)),",
        ];
        assert_eq!(steps(&t), expected);
    }

    #[test]
    fn a_label_that_finds_another_widget_is_not_used() {
        let mut scene = panel(10.0, 10.0);
        scene.ui.push(widget("Pause", 400.0, false));
        assert_eq!(scene.click_target(Btn::Left), "Screen(10, 10)");
    }

    #[test]
    fn drags_and_double_clicks() {
        let mut t = Translator::default();
        drag(&mut t, Btn::Right, (10, field(300.0, 200.0)), (40, field(400.0, 200.0)));
        drag(&mut t, Btn::Middle, (100, field(300.0, 200.0)), (130, field(400.0, 200.0)));
        // A sloppy click that stays on the button is still a click.
        drag(&mut t, Btn::Left, (200, panel(5.0, 5.0)), (210, panel(90.0, 40.0)));
        drag(&mut t, Btn::Right, (300, field(600.0, 200.0)), (304, field(600.0, 200.0)));
        drag(&mut t, Btn::Right, (310, field(601.0, 200.0)), (314, field(601.0, 200.0)));
        drag(&mut t, Btn::Right, (400, field(601.0, 200.0)), (404, field(601.0, 200.0)));
        let expected = [
            "Drag(Right, World(300.0, 200.0), World(400.0, 200.0), 0.50),",
            "Drag(Middle, Screen(300, 200), Screen(400, 200), 0.50),",
            r#"ClickUi("Pause"),"#,
            "DoubleClick(Right, World(600.0, 200.0)),",
            "Click(Right, World(601.0, 200.0)),",
        ];
        assert_eq!(steps(&t), expected);
    }

    #[test]
    fn keys_become_taps_holds_and_modifiers() {
        let mut t = Translator::default();
        let s = || field(1.0, 1.0);
        for (f, k, down) in [(1, "Space", true), (4, "Space", false), (100, "KeyW", true), (160, "KeyW", false)] {
            t.frame(f, &key(k, down), &s());
        }
        t.frame(200, &key("ShiftLeft", true), &s());
        drag(&mut t, Btn::Left, (210, on_unit("Yari Ashigaru I", true)), (214, on_unit("Yari Ashigaru I", true)));
        t.frame(220, &key("ShiftLeft", false), &s());
        let expected = [
            r#"Key("Space"),"#,
            r#"Hold("KeyW", 1.00),"#,
            r#"KeyDown("ShiftLeft"),"#,
            r#"Click(Left, At(OwnNamed("Yari Ashigaru I"))),"#,
            r#"KeyUp("ShiftLeft"),"#,
        ];
        assert_eq!(steps(&t), expected);
    }

    #[test]
    fn scrolling_moves_the_cursor_there_first() {
        let mut t = Translator::default();
        let wheel = RawFrame { wheel: Some(1.0), ..Default::default() };
        t.frame(5, &wheel, &field(50.0, 60.0));
        t.frame(6, &wheel, &field(52.0, 60.0));
        assert_eq!(steps(&t), ["MoveMouse(World(50.0, 60.0)),", "Scroll(1.0),", "Scroll(1.0),"]);
    }

    #[test]
    fn pauses_are_kept() {
        let mut t = Translator::default();
        drag(&mut t, Btn::Left, (60, panel(10.0, 10.0)), (66, panel(10.0, 10.0)));
        drag(&mut t, Btn::Left, (126, panel(10.0, 10.0)), (130, panel(10.0, 10.0)));
        let click = r#"ClickUi("Pause"),"#;
        assert_eq!(t.steps(250), ["Wait(1.00),", click, "Wait(1.00),", click, "Wait(2.00),"]);
    }
}
