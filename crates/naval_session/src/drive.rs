//! Runs the battle on a fixed timestep inside Bevy.
use crate::{camera, input, narrate, Admirals, NavalContent, NavalSession};
use bevy::prelude::*;
use game_core::camera::commanding;
use game_core::input::InputSet;
use game_core::session::*;
use game_core::state::AppState;
use naval_core::{Phase, DT};

pub struct NavalSessionPlugin;

impl Plugin for NavalSessionPlugin {
    fn build(&self, app: &mut App) {
        let at_sea = in_state(AppState::NavalBattle);
        app.insert_resource(NavalContent::load())
            .init_resource::<input::Selection>()
            .init_resource::<input::DragState>()
            .configure_sets(Update, SimSet.after(InputSet))
            .add_systems(OnEnter(AppState::NavalBattle), camera::look_at_the_fleet)
            .add_systems(
                Update,
                (input::mouse_orders, input::hotkeys, input::hover).chain().in_set(InputSet).run_if(at_sea.clone().and_then(commanding)),
            )
            .add_systems(Update, step_sim.in_set(SimSet).run_if(at_sea));
    }
}

fn step_sim(
    time: Res<Time>,
    mut session: ResMut<NavalSession>,
    mut clock: ResMut<SimClock>,
    mut admirals: ResMut<Admirals>,
    mut next: ResMut<NextState<AppState>>,
    mut ended: Local<f32>,
) {
    let session = &mut *session;
    session.frame_events.clear();
    if session.battle.phase == Phase::Ended {
        // Time to see how it ended.
        *ended += time.delta_secs();
        if *ended > 2.5 {
            *ended = 0.0;
            next.set(AppState::NavalResults);
        }
        return;
    }
    *ended = 0.0;
    if clock.paused || session.battle.phase != Phase::Battle {
        clock.alpha = 1.0;
        return;
    }
    clock.acc += time.delta_secs() * clock.speed;
    let mut steps = 0;
    while clock.acc >= DT && steps < MAX_TICKS_PER_FRAME {
        clock.acc -= DT;
        steps += 1;
        if !admirals.give_orders(&mut session.battle) {
            session.battle.finish(None, "Replay finished".into());
            break;
        }
        session.remember();
        session.battle.step();
        narrate::tell(session);
        session.frame_events.extend(session.battle.events.iter().cloned());
        if session.battle.phase != Phase::Battle {
            break;
        }
    }
    if clock.acc > DT * 4.0 {
        clock.acc = 0.0; // can't keep up: drop time rather than spiral
    }
    clock.alpha = (clock.acc / DT).clamp(0.0, 1.0);
}
