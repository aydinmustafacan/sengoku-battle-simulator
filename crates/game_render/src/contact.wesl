// Shade between the feet of men who stand together. See contact.rs.
import bevy_pbr::render::mesh_view_bindings::view;

// As in contact.rs.
const SPAN = 128.0;
const AHEAD = 56.0;

/// How much of the sky the men around a place take from it, 0 to 1.
fn crowded(map: texture_2d<f32>, repeating: sampler, at: vec3<f32>) -> f32 {
    let middle = view.world_position.xz - view.world_from_view[2].xz * AHEAD;
    let off = abs(at.xz - middle) / (SPAN * 0.5);
    let known = 1.0 - smoothstep(0.80, 0.96, max(off.x, off.y));
    return known * textureSampleLevel(map, repeating, at.xz / SPAN, 0.0).r;
}
