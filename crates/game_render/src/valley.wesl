// Mist in the valleys around the battlefield: it lies deepest on the plain and
// thins out up the slopes, so that ridge stands behind ridge. Worked out per
// pixel of whatever stands there, which costs less than sheets to look through.
// See `Valley` in mist.rs.
import bevy_pbr::render::mesh_view_bindings::{globals, lights, view};
import package::matte_light::lattice;

struct Valley {
    /// Final colour, and how much of it there is in a metre of air.
    mist: vec4<f32>,
    /// What it gains when you look towards the sun.
    glow: vec4<f32>,
    /// Map width and depth, height of the plain, metres in which it thins to a third.
    lie: vec4<f32>,
}

/// How much brighter mist is in the direction of the sun, 0 to 1.
fn towards_sun(ahead: vec3<f32>) -> f32 {
    if lights.n_directional_lights == 0u {
        return 0.0;
    }
    let near = max(dot(ahead, lights.directional_lights[0].direction_to_light.xyz), 0.0);
    return 0.35 * near * near + 0.65 * pow(near, 8.0);
}

/// Something of this colour at `at`, seen through the mist.
fn in_valley(valley: Valley, color: vec3<f32>, at: vec3<f32>) -> vec3<f32> {
    let p = vec2(at.x, -at.z);
    let outside = length(max(max(-p, p - valley.lie.xy), vec2(0.0)));
    // The field itself stays clear; mist.rs lays its own there.
    let there = smoothstep(50.0, 650.0, outside);
    if there <= 0.0 {
        return color;
    }
    let eye = view.world_position.xyz;
    let way = at - eye;
    let far = length(way);
    // Mean over the line of sight of what falls off exponentially with height.
    let low = exp(-max(vec2(eye.y, at.y) - valley.lie.z, vec2(0.0)) / valley.lie.w);
    let climb = way.y / valley.lie.w;
    let mean = select((low.x - low.y) / climb, low.x, abs(climb) < 0.02);
    // It lies in banks, which reach along the slopes at one height.
    let drift = p + globals.time * vec2(2.2, 1.1);
    let wave = lattice(drift / 520.0);
    let bank = lattice(vec2((drift.x - drift.y) / 760.0, (at.y - valley.lie.z) / valley.lie.w * 1.5 + 2.5 * wave));
    let amount = valley.mist.w * min(far, 3000.0) * max(mean, 0.0) * there * (0.35 + 0.8 * wave) * (0.5 + 1.0 * bank);
    let mist = valley.mist.rgb + valley.glow.rgb * towards_sun(way / far);
    return mix(mist, color, exp(-amount));
}
