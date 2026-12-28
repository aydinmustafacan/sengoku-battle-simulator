//! Where the camera stands when a battle begins.
use crate::NavalSession;
use bevy::prelude::*;
use game_core::args::CliArgs;
use game_core::camera::{Cam2d, CamRig, Intro, PhotoMode};

pub fn look_at_the_fleet(
    session: Res<NavalSession>,
    cli: Res<CliArgs>,
    mut cam: ResMut<Cam2d>,
    mut rig: ResMut<CamRig>,
    mut intro: ResMut<Intro>,
    mut photo: ResMut<PhotoMode>,
) {
    let own: Vec<Vec2> = session.battle.ships.iter().filter(|s| s.side == session.player).map(|s| s.pos).collect();
    let ahead = if session.player == 0 { Vec2::Y } else { -Vec2::Y };
    let at = own.iter().sum::<Vec2>() / own.len().max(1) as f32 + ahead * 40.0;
    (cam.center, cam.scale) = (at, 0.6);
    let yaw = if session.player == 0 { 0.0 } else { std::f32::consts::PI };
    *rig = CamRig { focus: at, yaw, pitch: 0.42, dist: 190.0, lift: 0.0 };
    *photo = PhotoMode::default();
    *intro = Intro::over(session.battle.sea.size, &rig, session.replay, &cli);
}
