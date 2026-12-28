// Rain streaks and splashes. See rain.rs.
import bevy_pbr::render::{
    mesh_view_bindings::{globals, view},
    view_transformations::{direction_view_to_world, position_world_to_clip},
};

/// Map width and depth, terrain cell size, brightness.
@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> params: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var corners: texture_2d<f32>;
/// Colour, and in w what it is: 0 rain, 1 snow, 2 petals, 3 leaves.
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var<uniform> look: vec4<f32>;

struct Varying {
    @builtin(position) position: vec4<f32>,
    @location(0) at: vec2<f32>,
    @location(1) alpha: f32,
    @location(2) splash: f32,
}

fn ground_at(p: vec2<f32>) -> f32 {
    let q = clamp(p / params.z, vec2(0.0), vec2<f32>(textureDimensions(corners)) - 1.001);
    let c = vec2<i32>(q);
    let f = q - floor(q);
    let a = mix(textureLoad(corners, c, 0).r, textureLoad(corners, c + vec2(1, 0), 0).r, f.x);
    let b = mix(textureLoad(corners, c + vec2(0, 1), 0).r, textureLoad(corners, c + vec2(1, 1), 0).r, f.x);
    return mix(a, b, f.y);
}

fn hash(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2(12.9898, 78.233))) * 43758.547);
}

/// The copy of a point, repeated every `size` metres, that is nearest to `middle`.
fn near(p: vec3<f32>, middle: vec3<f32>, size: vec3<f32>) -> vec3<f32> {
    return middle + (fract((p - middle) / size) - 0.5) * size;
}

@vertex
fn vertex(@location(0) own: vec3<f32>, @location(1) corner: vec3<f32>) -> Varying {
    let eye = view.world_position.xyz;
    let ahead = direction_view_to_world(vec3(0.0, 0.0, -1.0));
    let to_side = direction_view_to_world(vec3(1.0, 0.0, 0.0));
    var out: Varying;
    out.at = corner.xy;
    out.splash = corner.z;
    if corner.z > 0.5 {
        const SPAN = 44.0;
        const LIFE = 0.32;
        let age = globals.time / LIFE + own.x * 97.0;
        let turn = floor(age);
        let f = fract(age);
        // A new place every time.
        let spot = vec3(hash(own.xy + turn * 0.017), 0.0, hash(own.yz + turn * 0.013)) * SPAN;
        // Around where the view meets the ground, but not far off.
        let look = eye + normalize(vec3(ahead.x, 0.0, ahead.z) + 1e-4) * SPAN * 0.45;
        var p = near(spot, look, vec3(SPAN));
        p.y = ground_at(vec2(p.x, -p.z));
        let d = distance(p, eye);
        let size = (0.05 + 0.13 * f) * (0.7 + 0.6 * own.z);
        p += to_side * corner.x * size + vec3(0.0, corner.y * size * 1.1, 0.0);
        let inside = step(0.0, p.x) * step(p.x, params.x) * step(0.0, -p.z) * step(-p.z, params.y);
        out.alpha = 0.42 * (1.0 - f) * (1.0 - smoothstep(20.0, 40.0, d)) * inside;
        out.position = position_world_to_clip(p);
        return out;
    }
    if look.w > 0.5 {
        let snow = look.w < 1.5;
        const AIR = vec3(56.0, 22.0, 56.0);
        let t = globals.time;
        let fall = select(vec3(1.9, -0.75, 0.8), vec3(0.9, -1.5, -0.5), snow) * (0.75 + 0.5 * own.x);
        var p = near(own * AIR + fall * t, eye + ahead * 22.0, AIR);
        // It rocks from side to side on its way down.
        let rock = t * (1.1 + own.y) + own.z * 40.0;
        p += vec3(sin(rock), 0.25 * cos(rock * 2.0), cos(rock * 0.8)) * select(0.55, 0.22, snow);
        let d = distance(p, eye);
        let size = max(select(select(0.030, 0.045, look.w > 2.5), 0.016, snow) * (0.7 + 0.6 * own.z), d * 0.0009);
        // Flakes are round; petals turn over and over.
        let up = direction_view_to_world(vec3(0.0, 1.0, 0.0));
        let turn = select(rock * 1.7, 0.0, snow);
        let thin = select(0.25 + 0.75 * abs(sin(rock * 1.3)), 1.0, snow);
        let x = corner.x;
        let y = corner.y * 2.0 - 1.0;
        p += (to_side * (x * cos(turn) - y * thin * sin(turn)) + up * (x * sin(turn) + y * thin * cos(turn))) * size;
        out.alpha = select(0.95, 0.80, snow) * smoothstep(1.5, 5.0, d) * (1.0 - smoothstep(24.0, 40.0, d));
        out.position = position_world_to_clip(p);
        return out;
    }
    const BOX = vec3(64.0, 40.0, 64.0);
    let fall = vec3(2.4, -19.0, -1.2) * (0.9 + 0.2 * own.x);
    var p = near(own * BOX + fall * globals.time, eye + ahead * 24.0, BOX);
    let d = distance(p, eye);
    let along = normalize(fall);
    let across = normalize(cross(along, p - eye));
    // Never thinner than about a pixel, or it would sparkle.
    // Turned to the camera; the other way round it would be culled.
    p += along * (corner.y - 0.5) * 0.95 + across * -corner.x * max(0.006, d * 0.00068);
    out.alpha = 0.26 * smoothstep(1.0, 5.0, d) * (1.0 - smoothstep(30.0, 50.0, d));
    out.position = position_world_to_clip(p);
    return out;
}

@fragment
fn fragment(in: Varying) -> @location(0) vec4<f32> {
    var alpha = in.alpha;
    if look.w > 0.5 {
        let r = length(vec2(in.at.x * select(1.0, 1.5, look.w > 1.5), in.at.y * 2.0 - 1.0));
        alpha *= smoothstep(1.0, 0.55, r);
    } else if in.splash > 0.5 {
        // A small crown: high at its sides, open in the middle.
        let rim = abs(in.at.x);
        let top = 0.25 + 0.75 * rim * rim;
        alpha *= smoothstep(1.0, 0.75, rim) * smoothstep(top, top - 0.25, in.at.y);
    } else {
        alpha *= (1.0 - in.at.x * in.at.x) * smoothstep(0.0, 0.4, in.at.y) * smoothstep(1.0, 0.7, in.at.y);
    }
    return vec4(look.rgb * params.w, alpha);
}
