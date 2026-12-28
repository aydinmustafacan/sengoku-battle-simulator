// Shafts of sunlight between the trees. See shafts.rs. They only add light, so
// their alpha is 0.
import bevy_pbr::render::{
    forward_io::Vertex,
    mesh_view_bindings::{globals, view},
    view_transformations::position_world_to_clip,
};

/// Colour and brightness.
@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> light: vec4<f32>;
/// Towards the sun.
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var<uniform> sun: vec4<f32>;

struct Shaft {
    @builtin(position) position: vec4<f32>,
    /// Across, -1 to 1, and along from the ground up, 0 to 1.
    @location(0) at: vec2<f32>,
    @location(1) bright: f32,
    @location(2) own: f32,
}

@vertex
fn vertex(v: Vertex) -> Shaft {
    var out: Shaft;
    let foot = v.position;
    let eye = view.world_position.xyz;
    let d = distance(eye, foot);
    let near = smoothstep(5.0, 16.0, d) * (1.0 - smoothstep(110.0, 190.0, d));
    // Dust scatters most of the light onwards, so they stand out against the sun.
    let ahead = max(dot(normalize(foot + sun.xyz * v.uv_b.y * 0.5 - eye), sun.xyz), 0.0);
    out.bright = light.w * near * (0.22 + 0.78 * ahead * ahead) * v.color.r;
    if out.bright < 0.002 {
        // Behind the camera, as is the rest of the shaft.
        out.position = vec4(0.0, 0.0, -1.0, 1.0);
        return out;
    }
    let p = foot + sun.xyz * v.uv.y * v.uv_b.y;
    // Turned about its length to face the camera.
    let aside = normalize(cross(sun.xyz, eye - p));
    // Light widens a little on its way down.
    out.position = position_world_to_clip(p + aside * v.uv.x * v.uv_b.x * mix(1.0, 0.75, v.uv.y));
    out.at = v.uv;
    out.own = v.color.g;
    return out;
}

@fragment
fn fragment(in: Shaft) -> @location(0) vec4<f32> {
    let rim = 1.0 - in.at.x * in.at.x;
    // Several rays side by side, between the twigs.
    let rays = 0.65 + 0.35 * sin(in.at.x * 7.0 + in.own * 40.0) * sin(in.at.x * 3.1 + in.own * 17.0);
    // Leaves move in front of the sun.
    let breath = 0.78 + 0.22 * sin(globals.time * (0.25 + 0.3 * in.own) + in.own * 31.0);
    let ends = smoothstep(0.0, 0.22, in.at.y) * smoothstep(1.0, 0.55, in.at.y);
    return vec4(light.rgb * in.bright * rim * rim * rays * breath * ends, 0.0);
}
