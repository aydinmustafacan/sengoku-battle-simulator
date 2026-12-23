// Gun smoke and dust: camera-facing squares shaded as soft, ragged puffs.
// See smoke.rs for the inputs. Output is premultiplied by alpha.
import bevy_pbr::render::{
    forward_io::VertexOutput,
    mesh_functions,
    mesh_view_bindings::view,
    view_transformations::depth_ndc_to_view_z,
};

@if(DEPTH_PREPASS)
import bevy_pbr::prepass::utils::prepass_depth;
@if(DISTANCE_FOG)
import bevy_pbr::render::{mesh_view_bindings::fog, pbr_functions::apply_fog};

struct Smoke {
    lit: vec4<f32>,
    shade: vec4<f32>,
    /// Towards the sun.
    sun: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> smoke: Smoke;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var noise: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var noise_sampler: sampler;

const DUST = vec3(0.56, 0.42, 0.24);

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let p = in.uv * 2.0 - 1.0;
    let r2 = dot(p, p);
    let tag = mesh_functions::get_tag(in.instance_index);
    let age = f32(tag & 0xfffu) / 4095.0;
    let seed = f32((tag >> 12u) & 0xffu) / 256.0;
    let dust = (tag & 0x100000u) != 0u;

    // Two layers sliding over each other make the smoke churn as it ages.
    let at = p * 0.17 + vec2(seed * 7.13, seed * 3.71);
    let a = textureSample(noise, noise_sampler, at + vec2(age * 0.10, 0.0)).a;
    let b = textureSample(noise, noise_sampler, at * 1.9 - vec2(0.0, age * 0.16)).a;
    let n = a * 0.6 + b * 0.4;

    // Solid in the middle, eaten away by the noise towards the rim and with age.
    var alpha = smoothstep(0.0, 0.6, (1.0 - r2) * 1.25 - (1.0 - n) * (0.95 + 0.3 * age));
    alpha *= smoothstep(0.0, 0.03, age) * (1.0 - age) * (1.0 - age) * select(0.75, 0.5, dust);

    // Fade out where the square cuts into the ground or men, and near the camera.
    let depth = -depth_ndc_to_view_z(in.position.z);
@if(DEPTH_PREPASS) {
    let behind = -depth_ndc_to_view_z(prepass_depth(in.position, 0u));
    alpha *= saturate((behind - depth) / 1.2);
}
    alpha *= saturate((depth - 1.5) / 6.0);

    // Light it as a lumpy ball.
    let back = normalize(in.world_normal);
    let right = normalize(cross(vec3(0.0, 1.0, 0.0), back));
    let up = cross(back, right);
    let normal = right * p.x - up * p.y + back * sqrt(max(1.0 - r2, 0.0));
    let light = saturate(dot(normal, smoke.sun.xyz) * 0.4 + 0.5 + (n - 0.5) * 0.7);
    var color = mix(smoke.shade.rgb, smoke.lit.rgb, light) * select(vec3(1.0), DUST, dust);
@if(DISTANCE_FOG)
    color = apply_fog(fog, vec4(color, 1.0), in.world_position.xyz, view.world_position, in.position.xy).rgb;
    return vec4(color * alpha, alpha);
}
