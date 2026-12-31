//! Crowns that stand between the camera and the units the player has selected
//! lose most of their leaves, so that he sees what he commands in a wood. Only
//! his own selection does that: nothing else in there gives itself away.
use crate::nature::{thinned_tag, Plant, Planted};
use crate::render3d::w3;
use bevy::mesh::MeshTag;
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use game_core::camera::MainCam;
use game_core::camera::PhotoMode;
use game_core::session::{BattleSession, Selection};

/// The share of a crown's pixels that stays.
const LEFT: f32 = 0.16;
/// Seconds in which it gets there.
const TIME: f32 = 0.3;
/// Seconds between looking which crowns are in the way.
const EVERY: f32 = 0.1;
/// Cells of the screen, across and up.
const GRID: (usize, usize) = (64, 36);

/// How far the furthest selected soldier in each cell of the screen is away.
struct Marks([f32; GRID.0 * GRID.1]);

/// The cells that lie between two places on the screen, each from -1 to 1.
fn cells(from: Vec2, to: Vec2) -> impl Iterator<Item = usize> {
    let cell = |v: f32, n: usize| ((v * 0.5 + 0.5) * n as f32).floor();
    let range = |a: f32, b: f32, n: usize| {
        let (a, b) = (cell(a, n).max(0.0), cell(b, n).min(n as f32 - 1.0));
        a as usize..if b < a { a as usize } else { b as usize + 1 }
    };
    let across = range(from.x, to.x, GRID.0);
    range(from.y, to.y, GRID.1).flat_map(move |y| across.clone().map(move |x| y * GRID.0 + x))
}

impl Marks {
    fn of(points: impl Iterator<Item = Vec3>, eye: Vec3, clip: Mat4) -> Marks {
        let mut marks = Marks([0.0; GRID.0 * GRID.1]);
        for p in points {
            let at = clip * p.extend(1.0);
            let on_screen = at.truncate().truncate() / at.w;
            if at.w > 0.0 && on_screen.abs().max_element() < 1.0 {
                for k in cells(on_screen, on_screen) {
                    marks.0[k] = marks.0[k].max(p.distance(eye));
                }
            }
        }
        marks
    }

    /// Whether a crown, a ball around `c`, hides any of them.
    fn behind(&self, c: Vec3, r: f32, eye: Vec3, clip: Mat4) -> bool {
        let at = clip * c.extend(1.0);
        // Too close to say where on the screen it is, but then it is small to
        // miss: the camera is among its leaves.
        if at.w < r {
            return false;
        }
        let middle = at.truncate().truncate() / at.w;
        let half = Vec2::new(clip.row(0).truncate().length(), clip.row(1).truncate().length()) * r / at.w;
        let far = c.distance(eye);
        cells(middle - half, middle + half).any(|k| self.0[k] > far)
    }
}

/// Middle and radius of a tree's crown at scale 1; None for what hides nobody.
fn crown(plant: Plant) -> Option<(f32, f32)> {
    match plant {
        Plant::Cedar => Some((8.0, 3.2)),
        Plant::Pine => Some((6.2, 3.2)),
        Plant::Broadleaf | Plant::Maple | Plant::Cherry | Plant::Bare => Some((6.0, 3.6)),
        Plant::Bamboo => Some((6.5, 3.0)),
        _ => None,
    }
}

/// A crown that is thin, or on its way there or back.
pub struct Thin {
    tag: u32,
    left: f32,
    wanted: bool,
}

#[allow(clippy::too_many_arguments)]
pub fn thin_crowns(
    session: Res<BattleSession>,
    selection: Res<Selection>,
    photo: Res<PhotoMode>,
    time: Res<Time<Real>>,
    cam: Single<(&GlobalTransform, &Camera), With<MainCam>>,
    (mut thin, mut wait): (Local<HashMap<Entity, Thin>>, Local<f32>),
    trees: Query<(Entity, &Planted, &Transform, &InheritedVisibility)>,
    mut tags: Query<&mut MeshTag>,
) {
    let dt = time.delta_secs();
    *wait -= dt;
    if *wait <= 0.0 {
        *wait = EVERY;
        thin.values_mut().for_each(|t| t.wanted = false);
        if !selection.units.is_empty() && !photo.on {
            let (tf, camera) = *cam;
            let (eye, clip) = (tf.translation(), camera.clip_from_view() * tf.to_matrix().inverse());
            let (b, land) = (&session.battle, &session.land.shape);
            let men = selection.units.iter().flat_map(|&u| b.units[u as usize].soldiers.iter().step_by(2));
            let men = men.map(|&s| &b.soldiers[s as usize]).filter(|s| s.alive()).map(|s| w3(land, s.pos, 1.2));
            let marks = Marks::of(men, eye, clip);
            for (e, p, at, seen) in &trees {
                let Some((up, r)) = crown(p.plant).filter(|_| seen.get()) else { continue };
                if marks.behind(at.translation + Vec3::Y * up * at.scale.y, r * at.scale.x, eye, clip) {
                    if let Some(t) = thin.get_mut(&e) {
                        t.wanted = true;
                    } else if let Some(tag) = tags.get(e).ok().filter(|t| !crate::nature::is_blending(t.value)) {
                        thin.insert(e, Thin { tag: tag.value, left: 1.0, wanted: true });
                    }
                }
            }
        }
    }
    thin.retain(|&e, t| {
        let Ok(mut tag) = tags.get_mut(e) else { return false };
        let before = t.left;
        t.left = (t.left + if t.wanted { -dt } else { dt } * (1.0 - LEFT) / TIME).clamp(LEFT, 1.0);
        if t.left >= 1.0 && !t.wanted {
            tag.value = t.tag;
            return false;
        }
        if t.left != before {
            tag.value = thinned_tag(t.tag, t.left);
        }
        true
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::camera::CameraProjection;

    #[test]
    fn only_crowns_in_the_way_are_thinned() {
        // Looking down on men 40 m away.
        let eye = Vec3::new(0.0, 30.0, 26.0);
        let view = Transform::from_translation(eye).looking_at(Vec3::ZERO, Vec3::Y);
        let clip = PerspectiveProjection::default().get_clip_from_view() * view.to_matrix().inverse();
        let marks = Marks::of([Vec3::ZERO, Vec3::X * 4.0].into_iter(), eye, clip);
        let hides = |c: Vec3| marks.behind(c, 3.0, eye, clip);
        assert!(hides(eye * 0.3), "between them");
        assert!(!hides(-eye * 0.3), "behind them");
        assert!(!hides(eye * 0.3 + Vec3::X * 12.0), "beside them");
        assert!(!hides(eye * 1.5), "behind the camera");
        let nobody = Marks::of(std::iter::empty(), eye, clip);
        assert!(!nobody.behind(eye * 0.3, 3.0, eye, clip));
    }
}
