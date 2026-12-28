//! What a new admiral has to know, as a list that ticks itself off.
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts, EguiPrimaryContextPass};
use game_core::camera::commanding;
use game_core::state::AppState;
use game_ui::uitarget::UiExt;
use naval_core::{NavalCommand, Phase};
use naval_session::{DragState, NavalSession, Selection};

pub struct LessonsPlugin;

const LESSONS: [&str; 8] = [
    "Pick a ship: left-click her or her card. Drag a box for several, Ctrl+A for all.",
    "Draw up your fleet: right-click in the yellow zone, or right-drag a line.",
    "Press 'Start Battle' in the top bar.",
    "Send ships somewhere: right-click on the water. L picks the formation they take.",
    "Shoot: right-click an enemy. Your ships keep her in range and show her their sides.",
    "Burn her: V loads fire arrows. Rain puts fires out, iron hardly burns.",
    "Board: double right-click an enemy, best with two ships at once.",
    "Beat the drum with G when crews waver around your flagship.",
];

#[derive(Resource, Default)]
pub struct Lessons {
    pub on: bool,
    learned: [bool; LESSONS.len()],
}

impl Lessons {
    pub fn new(on: bool) -> Self {
        Lessons { on, ..default() }
    }
}

impl Plugin for LessonsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Lessons>()
            .add_systems(EguiPrimaryContextPass, show.run_if(in_state(AppState::NavalBattle).and_then(commanding)));
    }
}

fn show(
    mut contexts: EguiContexts,
    session: Res<NavalSession>,
    (selection, drag): (Res<Selection>, Res<DragState>),
    mut lessons: ResMut<Lessons>,
) {
    if !lessons.on || session.replay {
        return;
    }
    let Ok(ctx) = contexts.ctx_mut() else { return };
    let b = &session.battle;
    let started = b.phase != Phase::Deployment;
    let ordered = |f: &dyn Fn(&NavalCommand) -> bool| b.log.iter().any(|l| l.side == session.player && f(&l.cmd));
    use NavalCommand::*;
    let now = [
        !selection.ships.is_empty(),
        drag.line_drawn || started || ordered(&|c| matches!(c, Deploy { .. })),
        started,
        ordered(&|c| matches!(c, Move { .. })),
        ordered(&|c| matches!(c, Attack { board: false, .. })),
        ordered(&|c| matches!(c, FireArrows { on: true, .. })),
        ordered(&|c| matches!(c, Attack { board: true, .. })),
        ordered(&|c| matches!(c, Drum { .. })),
    ];
    for (learned, now) in lessons.learned.iter_mut().zip(now) {
        *learned |= now;
    }
    let current = lessons.learned.iter().position(|l| !l);
    egui::Window::new("How to fight at sea").anchor(egui::Align2::RIGHT_TOP, [-8.0, 40.0]).default_width(320.0).show(ctx, |ui| {
        for (i, text) in LESSONS.iter().enumerate() {
            let (mark, color) = match lessons.learned[i] {
                true => ("[x]", egui::Color32::from_rgb(140, 220, 140)),
                false if Some(i) == current => ("[>]", egui::Color32::from_rgb(255, 220, 120)),
                false => ("[ ]", egui::Color32::GRAY),
            };
            ui.tlabel(egui::RichText::new(format!("{mark} {text}")).color(color));
        }
        ui.separator();
        let tip =
            "Tip: a ship going with the tide needs no oars. Tired rowers can neither catch anyone nor get away, so save their strength.";
        ui.label(egui::RichText::new(tip).small().italics());
        if ui.tbutton("I know all this").clicked() {
            lessons.on = false;
        }
    });
}
