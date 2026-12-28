// Sheets of mist over low ground. See mist.rs. Output is premultiplied by alpha.
import bevy_pbr::render::{
    forward_io::VertexOutput,
    mesh_view_bindings::{globals, view},
};
import package::valley::towards_sun;

@if(DISTANCE_FOG)
import bevy_pbr::render::{mesh_view_bindings::fog, pbr_functions::apply_fog};

/// Final colour, and how thick it is.
@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> mist: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var noise: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var noise_sampler: sampler;
/// What it gains when you look towards the sun.
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var<uniform> glow: vec4<f32>;

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let sheet = in.uv.x;
    let t = globals.time;
    // Higher sheets drift faster and are more torn.
    let p = in.world_position.xz + sheet * vec2(37.0, 61.0) + t * vec2(0.9, 0.4) * (1.0 + 0.35 * sheet);
    let a = textureSample(noise, noise_sampler, p / vec2(260.0, 190.0)).a;
    // The large billows bend the small ones, so that they curl.
    let curl = (a - 0.5) * vec2(0.55, -0.45);
    let b = textureSample(noise, noise_sampler, (p.yx - t * vec2(0.5, 1.3)) / vec2(96.0, 78.0) + 0.3 + curl).a;
    let c = textureSample(noise, noise_sampler, (p + t * vec2(0.8, -0.3)) / vec2(41.0, 33.0) + curl * 1.6).a;
    let torn = 0.04 * sheet;
    let wisps = smoothstep(0.34 + torn, 0.82, a * 0.50 + b * 0.34 + c * 0.16 + 0.22 * (in.color.a - 0.5));
    let to_eye = view.world_position.xyz - in.world_position.xyz;
    let d = length(to_eye);
    // Looking along a sheet the eye goes through more of it.
    let through = 1.0 / max(abs(to_eye.y) / d, 0.10);
    var alpha = 1.0 - exp(-0.36 * mist.w * in.color.a * wisps * through);
    // Nobody stands in front of a wall of it.
    alpha = min(alpha, 0.55) * smoothstep(3.0, 34.0, d);
    var color = mist.rgb + glow.rgb * towards_sun(-to_eye / d);
@if(DISTANCE_FOG)
    color = apply_fog(fog, vec4(color, 1.0), in.world_position.xyz, view.world_position, in.position.xy).rgb;
    return vec4(color * alpha, alpha);
}
