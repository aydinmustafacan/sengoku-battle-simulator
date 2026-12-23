//! A registry of clickable UI widgets by label, so input scripts can say
//! `ClickUi("Start Battle")` instead of hard-coding pixel positions.
//!
//! UI code calls `ui.tbutton(..)`, `ui.tselectable(..)`, `ui.tcheckbox(..)` …
//! (same arguments as egui's own widgets) or `track(&response, name)`. Each
//! frame's widgets are stored in the egui context's temporary data.
use bevy_egui::egui::{self, Id, Rect, Response, Ui, WidgetText};

#[derive(Clone, Debug)]
pub struct UiTarget {
    pub label: String,
    /// The clickable area, in egui points (= logical window pixels).
    pub rect: Rect,
    pub enabled: bool,
    /// For toggles (selectable labels, checkboxes): the state after this frame.
    pub selected: Option<bool>,
    /// It matters where on the widget the player clicks (minimap, sliders).
    pub positional: bool,
}

#[derive(Clone, Default)]
struct Targets {
    pass: u64,
    items: Vec<UiTarget>,
}

fn key() -> Id {
    Id::new("script_ui_targets")
}

/// Records a widget under `label` (whitespace-trimmed).
pub fn track(resp: &Response, label: &str) {
    track_state(resp, label, None);
}

fn track_state(resp: &Response, label: &str, selected: Option<bool>) {
    let rect = resp.interact_rect;
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let ctx = &resp.ctx;
    let pass = ctx.cumulative_pass_nr();
    let target =
        UiTarget { label: label.trim().to_string(), rect, enabled: resp.enabled(), selected, positional: resp.sense.senses_drag() };
    ctx.data_mut(|d| {
        let t = d.get_temp_mut_or_default::<Targets>(key());
        if t.pass != pass {
            t.pass = pass;
            t.items.clear();
        }
        t.items.push(target);
    });
}

/// The widgets drawn in the most recent UI pass.
pub fn current(ctx: &egui::Context) -> Vec<UiTarget> {
    let now = ctx.cumulative_pass_nr();
    ctx.data(|d| d.get_temp::<Targets>(key())).filter(|t| now.saturating_sub(t.pass) <= 1).map(|t| t.items).unwrap_or_default()
}

/// Finds a widget: an exact label match wins over a substring match, and
/// among several matches the last drawn (topmost window) wins.
pub fn find(targets: &[UiTarget], label: &str) -> Option<UiTarget> {
    let label = label.trim();
    targets.iter().rev().find(|t| t.label == label).or_else(|| targets.iter().rev().find(|t| t.label.contains(label))).cloned()
}

/// Tracked versions of egui's widgets.
pub trait UiExt {
    /// Text that scripts can look for with `UiVisible`.
    fn tlabel(&mut self, text: impl Into<WidgetText>) -> Response;
    fn tbutton(&mut self, text: impl Into<WidgetText>) -> Response;
    /// A button whose script name differs from its text (e.g. several "+" buttons).
    fn tbutton_named(&mut self, text: impl Into<WidgetText>, name: &str) -> Response;
    fn tselectable(&mut self, selected: bool, text: impl Into<WidgetText>) -> Response;
    fn tselectable_value<V: PartialEq + Clone>(&mut self, current: &mut V, value: V, text: impl Into<WidgetText>) -> Response;
    fn tcheckbox(&mut self, checked: &mut bool, text: impl Into<WidgetText>) -> Response;
}

impl UiExt for Ui {
    fn tlabel(&mut self, text: impl Into<WidgetText>) -> Response {
        let text = text.into();
        let label = text.text().to_string();
        let r = self.label(text);
        track(&r, &label);
        r
    }
    fn tbutton(&mut self, text: impl Into<WidgetText>) -> Response {
        let text = text.into();
        let label = text.text().to_string();
        let r = self.button(text);
        track(&r, &label);
        r
    }
    fn tbutton_named(&mut self, text: impl Into<WidgetText>, name: &str) -> Response {
        let r = self.button(text);
        track(&r, name);
        r
    }
    fn tselectable(&mut self, selected: bool, text: impl Into<WidgetText>) -> Response {
        let text = text.into();
        let label = text.text().to_string();
        let r = self.selectable_label(selected, text);
        track_state(&r, &label, Some(selected != r.clicked()));
        r
    }
    fn tselectable_value<V: PartialEq + Clone>(&mut self, current: &mut V, value: V, text: impl Into<WidgetText>) -> Response {
        let text = text.into();
        let label = text.text().to_string();
        let r = self.selectable_value(current, value.clone(), text);
        track_state(&r, &label, Some(*current == value));
        r
    }
    fn tcheckbox(&mut self, checked: &mut bool, text: impl Into<WidgetText>) -> Response {
        let text = text.into();
        let label = text.text().to_string();
        let r = self.checkbox(checked, text);
        track_state(&r, &label, Some(*checked));
        r
    }
}
