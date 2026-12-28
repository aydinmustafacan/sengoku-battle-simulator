//! Tutorial checklist: steps tick off as the player does them.
use crate::uitarget::UiExt;
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts, EguiPrimaryContextPass};
use game_core::input::DragState;
use game_core::session::*;
use game_core::state::*;
use sim_core::Command;
use sim_core::*;

pub struct TutorialPlugin;

const STEPS: [&str; 9] = [
    "Select a unit: left-click one of your soldiers, or click a card at the bottom.",
    "Move it: right-click on the ground inside the yellow deployment zone.",
    "Form a battle line: select several units (drag a box or Ctrl+A), then right-drag a line.",
    "Press 'Start Battle' in the top bar.",
    "Press Tab to see the battle in 3D (Tab again returns to the map).",
    "Attack: with a unit selected, right-click an enemy unit.",
    "Charge: double right-click an enemy with your cavalry - hit them in the flank or rear!",
    "Rally: when a unit wavers near your general, press G.",
    "Win the battle by breaking the enemy's morale.",
];

#[derive(Resource, Default)]
struct TutorialState {
    done: [bool; 9],
    seen_3d: bool,
}

impl Plugin for TutorialPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<TutorialState>()
            .add_systems(OnEnter(AppState::Battle), |mut t: ResMut<TutorialState>| *t = TutorialState::default())
            .add_systems(EguiPrimaryContextPass, tutorial_ui.run_if(in_state(AppState::Battle).and_then(game_core::camera::commanding)));
    }
}

fn tutorial_ui(
    mut contexts: EguiContexts,
    session: Res<BattleSession>,
    selection: Res<Selection>,
    drag: Res<DragState>,
    mode: Res<State<ViewMode>>,
    mut ts: ResMut<TutorialState>,
) {
    if !session.tutorial {
        return;
    }
    let Ok(ctx) = contexts.ctx_mut() else { return };
    let b = &session.battle;
    if *mode.get() == ViewMode::ThreeD {
        ts.seen_3d = true;
    }
    let mine = |f: &dyn Fn(&Command) -> bool| b.log.iter().any(|l| l.side == session.player && f(l.cmd.order()));
    let checks = [
        !selection.units.is_empty(),
        mine(&|c| matches!(c, Command::Move { .. } | Command::Deploy { .. })),
        drag.line_drag_used,
        b.phase != Phase::Deployment,
        ts.seen_3d,
        mine(&|c| matches!(c, Command::Attack { .. })),
        b.units.iter().any(|u| u.side == session.player && u.in_melee && b.defs.defs[u.def].class == UnitClass::Cavalry),
        mine(&|c| matches!(c, Command::Rally { .. })),
        b.result.as_ref().is_some_and(|r| r.winner == Some(session.player)),
    ];
    for (d, c) in ts.done.iter_mut().zip(checks) {
        *d |= c;
    }
    let current = ts.done.iter().position(|d| !d);
    egui::Window::new("Tutorial").anchor(egui::Align2::RIGHT_TOP, [-8.0, 40.0]).default_width(330.0).show(ctx, |ui| {
        for (i, step) in STEPS.iter().enumerate() {
            let (mark, col) = if ts.done[i] {
                ("[x]", egui::Color32::from_rgb(140, 220, 140))
            } else if Some(i) == current {
                ("[>]", egui::Color32::from_rgb(255, 220, 120))
            } else {
                ("[ ]", egui::Color32::GRAY)
            };
            ui.tlabel(egui::RichText::new(format!("{mark} {step}")).color(col));
        }
        ui.separator();
        ui.label(egui::RichText::new(
            "Tip: select a unit and read its morale breakdown (bottom left). Flank and rear attacks, losses, fatigue and a nearby general all matter more than raw numbers.",
        ).small().italics());
    });
}
