// Sheets of mist over low ground. See mist.rs. Output is premultiplied by alpha.
import bevy_pbr::render::{
    forward_io::VertexOutput,
    mesh_view_bindings::{globals, view},
};

@if(DISTANCE_FOG)
import bevy_pbr::render::{mesh_view_bindings::fog, pbr_functions::apply_fog};

/// Final colour, and how thick it is.
@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> mist: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var noise: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var noise_sampler: sampler;

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let sheet = in.uv.x;
    let p = in.world_position.xz + sheet * vec2(13.0, 29.0);
    let t = globals.time;
    let a = textureSample(noise, noise_sampler, (p + t * vec2(1.1, 0.5)) / vec2(230.0, 170.0)).a;
    let b = textureSample(noise, noise_sampler, (p.yx - t * vec2(0.5, 1.6)) / vec2(90.0, 74.0) + 0.3).a;
    let wisps = smoothstep(0.30, 0.78, a * 0.62 + b * 0.38 + 0.18 * (in.color.a - 0.5));
    let to_eye = view.world_position.xyz - in.world_position.xyz;
    let d = length(to_eye);
    // Looking along a sheet the eye goes through more of it.
    let through = 1.0 / max(abs(to_eye.y) / d, 0.09);
    var alpha = 1.0 - exp(-0.42 * mist.w * in.color.a * wisps * through);
    // Nobody stands in front of a wall of it.
    alpha = min(alpha, 0.62) * smoothstep(3.0, 30.0, d);
    var color = mist.rgb;
@if(DISTANCE_FOG)
    color = apply_fog(fog, vec4(color, 1.0), in.world_position.xyz, view.world_position, in.position.xy).rgb;
    return vec4(color * alpha, alpha);
}
