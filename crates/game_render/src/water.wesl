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
struct Water {
    /// x: how hard it rains.
    params: vec4<f32>,
    /// The sky at the horizon and overhead, and the woods along the horizon.
    skies: array<vec4<f32>, 2>,
    woods: vec4<f32>,
}
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var<uniform> water: Water;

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

/// Streaks along the current, from ripples smeared out in its direction.
fn streaks(p: vec2<f32>, flow: vec2<f32>, speed: f32) -> f32 {
    const SIZE = 2.6;
    let t = globals.time * speed / SIZE;
    let a = fract(t);
    let b = fract(t + 0.5);
    var sum = vec2(0.0);
    for (var k = -1; k <= 1; k += 1) {
        let q = p / SIZE + flow * f32(k) * 0.24;
        sum += vec2(textureSample(noise, noise_sampler, q - flow * a).r, textureSample(noise, noise_sampler, q + 0.61 - flow * b).r);
    }
    return mix(sum.x, sum.y, abs(a * 2.0 - 1.0)) / 3.0;
}

/// What the surface mirrors: the sky, and low down the far bank's trees.
fn mirrored(dir: vec3<f32>) -> vec3<f32> {
    let up = max(dir.y, 0.0);
    var sky = mix(water.skies[0].rgb, water.skies[1].rgb, sqrt(up));
    // River water is never as blue as the sky in it.
    sky = mix(vec3(dot(sky, vec3(0.21, 0.72, 0.07))), sky, 0.55) * vec3(0.90, 0.94, 0.86);
    let clouds = textureSampleLevel(noise, noise_sampler, dir.xz / (up + 0.15) * 0.10 + globals.time * 0.0006, 1.0).a;
    let crowns = textureSampleLevel(noise, noise_sampler, vec2(atan2(dir.x, dir.z) * 0.9, 0.3), 0.0);
    let trees = smoothstep(0.02, -0.03, up - 0.05 - 0.10 * crowns.r * smoothstep(0.35, 0.6, crowns.a));
    return mix(sky * (0.88 + 0.35 * clouds), water.woods.rgb, 0.75 * trees);
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    let p = vec2(in.world_position.x, -in.world_position.z);
    // The water's edge comes and goes a little.
    let depth = in.uv.x + 0.035 * sin(globals.time * 0.9 + p.x * 0.31 + p.y * 0.23) * smoothstep(0.7, 0.1, in.uv.x);
    let flow = in.uv_b;
    let texel = fwidth(p.x) + fwidth(p.y);
    let deep = in.color.a;
    let rain = water.params.x;
    // Shallows run faster.
    let speed = mix(1.35, 0.75, deep);

    let small = ripples(p, flow, 3.1, 0.75 * speed);
    let large = ripples(p.yx, flow.yx, 11.0, 1.0 * speed);
    // Ripples smaller than a pixel only make the surface duller.
    let near = 1.0 - smoothstep(0.05, 0.6, texel);
    let rough = mix(1.35, 0.85, deep);
    var slope = (small.xy * 0.42 * near + large.yx * 0.50 * (0.35 + 0.65 * near)) * rough;
    // Drops leave rings all over it.
    slope += rain * (textureSample(noise, noise_sampler, p / 0.9 + fract(globals.time * vec2(3.1, 5.7))).gb - 0.5) * 0.5 * near;

    var pbr = pbr_input_from_standard_material(in, is_front);
    pbr.N = normalize(vec3(-slope.x, 1.0, slope.y));
    let clear = 1.0 - exp(-max(depth, 0.0) * mix(1.1, 2.2, deep));
    // Foam where the water runs thin, in fast shallows and in lines along the current.
    let lace = small.z * 0.6 + large.z * 0.4;
    let run = streaks(p, flow, speed);
    // Patches as wide as a man is tall, torn at their rims by the ripples.
    let patches = textureSample(noise, noise_sampler, (p - flow * globals.time * 0.55 * speed) / 17.0).a;
    // At the edge only a thin broken line, where the last ripple turns over.
    let turn = depth + (lace - 0.5) * 0.22;
    let edge = smoothstep(0.02, 0.08, turn) * smoothstep(0.24, 0.10, turn) * smoothstep(0.44, 0.60, small.z * 0.5 + patches * 0.5);
    let rapids = (1.0 - deep) * smoothstep(0.50, 0.74, patches * 0.42 + run * 0.40 + lace * 0.18 + 0.08 * smoothstep(0.9, 0.3, depth));
    let lines = deep * 0.16 * smoothstep(0.58, 0.80, run) * smoothstep(0.45, 0.65, large.z);
    let foam = clamp(edge * 0.38 + rapids * 0.50 + lines, 0.0, 1.0) * near;
    pbr.material.base_color = vec4(mix(in.color.rgb, vec3(0.66, 0.70, 0.68), foam), 1.0);
    pbr.material.perceptual_roughness = mix(mix(0.24, 0.11, near), 0.8, foam);
    // The flat light in the shade would turn the whole surface to milk.
    pbr.diffuse_occlusion *= 0.55;
    // Its reflections come from `mirrored`.
    pbr.specular_occlusion = 0.0;
    var out: FragmentOutput;
    let lit = apply_pbr_lighting(pbr);
    // Looking down you see the bed, looking across only what it mirrors.
    let to_eye = normalize(view.world_position.xyz - in.world_position.xyz);
    // Far ripples are too small to see, but they still tilt the surface to the eye.
    let mirror = 0.02 + 0.98 * pow(1.0 - max(dot(pbr.N, to_eye), 0.05), 5.0);
    var back = reflect(-to_eye, normalize(mix(vec3(0.0, 1.0, 0.0), pbr.N, 0.55)));
    let shine = clamp(mirror * 1.25, 0.0, 0.88) * (1.0 - foam);
    // The banks and what grows on them stand dark in the water beside them.
    let banks = smoothstep(0.95, 0.15, depth + 0.35 * (lace - 0.5)) * smoothstep(0.55, 0.10, to_eye.y);
    let image = mix(mirrored(back), water.woods.rgb * vec3(1.5, 1.45, 1.1), 0.45 * banks);
    let color = mix(lit.rgb, image, shine);
    // Clear over the first stones, so that no line shows where it begins.
    let shore = smoothstep(-0.02, 0.30, depth);
    let alpha = shore * clamp(mix(0.30, 0.96, clear) + shine * smoothstep(0.0, 0.35, depth) + foam, 0.0, 1.0);
    out.color = main_pass_post_lighting_processing(pbr, vec4(color, alpha));
    return out;
}
