//! Shade where men stand. Between their feet little of the sky is seen, and
//! without that they seem to float over the grass.
//!
//! Everybody near the camera is dabbed onto a small map of the ground every
//! frame, which the shaders of ground, grass and soldiers read. That costs a
//! fraction of ambient occlusion on the screen, and shades a crowd as a whole.
use crate::strays::Herd;
use crate::tuning::{RenderTuning, Soldiers};
use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use game_core::camera::MainCam;
use game_core::session::{BattleSession, SimClock};
use sim_core::SoldierState;

/// Texels along a side, and metres they span. The map repeats over the land,
/// so that it need not move with the camera: a place always has the same texel,
/// and only the stretch around `middle` is up to date. As in `contact.wesl`.
const SIZE: usize = 512;
const SPAN: f32 = 128.0;
const TEXEL: f32 = SPAN / SIZE as f32;
/// Metres from the camera to the middle of the map, when looking level.
const AHEAD: f32 = 56.0;

#[derive(Resource)]
pub struct ContactMap(pub Handle<Image>);

impl FromWorld for ContactMap {
    fn from_world(world: &mut World) -> Self {
        let extent = Extent3d { width: SIZE as u32, height: SIZE as u32, depth_or_array_layers: 1 };
        let image = Image::new(extent, TextureDimension::D2, vec![0; SIZE * SIZE], TextureFormat::R8Unorm, RenderAssetUsages::default());
        ContactMap(world.resource_mut::<Assets<Image>>().add(image))
    }
}

/// Middle of what the map shows, in world x and z.
fn middle(cam: &GlobalTransform) -> Vec2 {
    (cam.translation() + cam.forward() * AHEAD).xz()
}

/// Darkens a round spot, most in its middle. Spots add up.
fn dab(map: &mut [u8], at: Vec2, radius: f32, dark: f32) {
    let (c, r) = (at / TEXEL, radius / TEXEL);
    let (low, high) = ((c - r).floor().as_ivec2(), (c + r).ceil().as_ivec2());
    for y in low.y..high.y {
        for x in low.x..high.x {
            let off = (Vec2::new(x as f32, y as f32) + 0.5 - c) / r;
            let near = 1.0 - off.length_squared();
            if near > 0.0 {
                let wrap = |v: i32| v.rem_euclid(SIZE as i32) as usize;
                let v = &mut map[wrap(y) * SIZE + wrap(x)];
                *v = v.saturating_add((dark * near * near * 255.0) as u8);
            }
        }
    }
}

pub fn draw(
    map: Res<ContactMap>,
    session: Res<BattleSession>,
    clock: Res<SimClock>,
    (tuning, herd): (Res<RenderTuning>, Res<Herd>),
    cams: Query<&GlobalTransform, With<MainCam>>,
    mut images: ResMut<Assets<Image>>,
) {
    let Ok(cam) = cams.single() else { return };
    let Some(mut image) = images.get_mut(&map.0) else { return };
    let Some(texels) = image.data.as_mut() else { return };
    texels.fill(0);
    if tuning.soldiers == Soldiers::Hidden {
        return;
    }
    let (b, middle) = (&session.battle, middle(cam));
    let near = |p: Vec2| (Vec2::new(p.x, -p.y) - middle).abs().max_element() < SPAN * 0.5 - 1.5;
    let under_horse = |texels: &mut [u8], at: Vec2, along: Vec2| {
        dab(texels, at + along * 0.55, 0.90, 0.45);
        dab(texels, at - along * 0.55, 0.90, 0.45);
    };
    for (_, s) in herd.strays() {
        let (p, way) = (s.at(clock.alpha), s.facing());
        if near(p) {
            under_horse(texels, Vec2::new(p.x, -p.y), Vec2::new(way.x, -way.y));
        }
    }
    for (i, s) in b.soldiers.iter().enumerate() {
        if !near(s.pos) || s.state == SoldierState::Escaped || (s.alive() && !session.unit_visible(s.unit)) {
            continue;
        }
        let p = if s.alive() { clock.soldier_pos(b, i) } else { s.pos + s.thrown };
        let at = Vec2::new(p.x, -p.y);
        let along = Vec2::new(s.facing.x, -s.facing.y);
        let class = b.defs.defs[b.units[s.unit as usize].def].class;
        if !s.alive() {
            dab(texels, at, 0.95, 0.42);
        } else if s.is_general || class.is_cavalry() {
            under_horse(texels, at, along);
        } else {
            dab(texels, at, 0.75, 0.62);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dabs_wrap_around_and_add_up() {
        let mut map = vec![0; SIZE * SIZE];
        dab(&mut map, Vec2::ZERO, 0.7, 0.5);
        // All four corners of the map meet at the origin.
        let corners = [0, SIZE - 1, SIZE * (SIZE - 1), SIZE * SIZE - 1].map(|i| map[i]);
        assert!(corners[0] > 80 && corners.iter().all(|&v| v == corners[0]), "{corners:?}");
        assert_eq!(map[SIZE / 2 * SIZE + SIZE / 2], 0);
        // The same place, one span further.
        dab(&mut map, Vec2::new(SPAN, -SPAN), 0.7, 0.5);
        assert_eq!(map[0], corners[0] * 2);
        for _ in 0..5 {
            dab(&mut map, Vec2::ZERO, 0.7, 0.5);
        }
        assert_eq!(map[0], 255);
    }
}
