// River water: ripples that drift with the current, clear at the edges and
// dark where it is deep, with foam along the shore. See water.rs.
import bevy_pbr::render::{
    forward_io::{FragmentOutput, VertexOutput},
    mesh_view_bindings::{globals, view},
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
};

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var noise: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var noise_sampler: sampler;
/// x: how hard it rains.
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var<uniform> params: vec4<f32>;

/// Slope of the ripples, in map axes, and their height in z. Two copies that
/// start over in turn, so that the drift never stretches the pattern.
fn ripples(p: vec2<f32>, flow: vec2<f32>, size: f32, speed: f32) -> vec3<f32> {
    let t = globals.time * speed / size;
    let a = fract(t);
    let b = fract(t + 0.5);
    let na = textureSample(noise, noise_sampler, p / size - flow * a).rgb;
    let nb = textureSample(noise, noise_sampler, p / size + 0.37 - flow * b).rgb;
    let n = mix(na, nb, abs(a * 2.0 - 1.0));
    return vec3(n.gb - 0.5, n.r);
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    let p = vec2(in.world_position.x, -in.world_position.z);
    let depth = in.uv.x;
    let flow = in.uv_b;
    let texel = fwidth(p.x) + fwidth(p.y);
    let deep = in.color.a;

    let small = ripples(p, flow, 3.1, 0.55);
    let large = ripples(p.yx, flow.yx, 11.0, 0.8);
    // Ripples smaller than a pixel only make the surface duller.
    let near = 1.0 - smoothstep(0.05, 0.6, texel);
    var slope = small.xy * 0.42 * near + large.yx * 0.50 * (0.35 + 0.65 * near);
    // Drops leave rings all over it.
    slope += params.x * (textureSample(noise, noise_sampler, p / 0.9 + fract(globals.time * vec2(3.1, 5.7))).gb - 0.5) * 0.5 * near;

    var pbr = pbr_input_from_standard_material(in, is_front);
    pbr.N = normalize(vec3(-slope.x, 1.0, slope.y));
    let clear = 1.0 - exp(-max(depth, 0.0) * mix(1.1, 2.2, deep));
    // Foam where the water runs thin, and streaks of it in fast shallows.
    let lace = small.z * 0.6 + large.z * 0.4;
    let edge = smoothstep(0.30, 0.05, depth) * smoothstep(0.42, 0.62, lace);
    let streaks = (1.0 - deep) * smoothstep(0.70, 0.84, lace) * 0.22;
    let foam = clamp(edge * 0.45 + streaks, 0.0, 1.0) * near;
    pbr.material.base_color = vec4(mix(in.color.rgb, vec3(0.62, 0.66, 0.64), foam), 1.0);
    pbr.material.perceptual_roughness = mix(mix(0.24, 0.11, near), 0.8, foam);
    // The flat light in the shade would turn the whole surface to milk.
    pbr.diffuse_occlusion *= 0.55;
    pbr.specular_occlusion *= 0.30;
    var out: FragmentOutput;
    let lit = apply_pbr_lighting(pbr);
    // Looking down you see the bed, looking across only the sky's reflection.
    let to_eye = normalize(view.world_position.xyz - in.world_position.xyz);
    let glance = pow(1.0 - max(dot(pbr.N, to_eye), 0.0), 4.0);
    let shore = smoothstep(0.0, 0.10, depth);
    let alpha = shore * clamp(mix(0.48, 0.96, clear) + glance * 0.6 + foam, 0.0, 1.0);
    out.color = main_pass_post_lighting_processing(pbr, vec4(lit.rgb, alpha));
    return out;
}
