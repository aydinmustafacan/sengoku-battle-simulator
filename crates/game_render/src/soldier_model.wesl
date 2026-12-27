// Soldiers from Blender: skins them from the baked animation and shades them.
//
// UV 1 holds a vertex's two bones and the weight of the second, the mesh tag
// what the soldier is doing. See soldier_model.rs for both.
import bevy_pbr::render::{mesh_functions, view_transformations::position_world_to_clip};

@if(PREPASS_PIPELINE)
import bevy_pbr::prepass::io::{Vertex, VertexOutput, decompress_vertex};
@if(PREPASS_PIPELINE)
import bevy_render::globals::Globals;
@else
import bevy_pbr::render::{
    forward_io::{FragmentOutput, Vertex, VertexOutput, decompress_vertex},
    mesh_view_bindings::globals,
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
};

@if(PREPASS_PIPELINE)
@group(0) @binding(1) var<uniform> globals: Globals;

struct Params {
    /// Linear colours of both sides.
    clans: array<vec4<f32>, 2>,
    /// Per clip: first row in the animation, frames, whether it repeats, and
    /// for clips that run on their own their length in seconds, else 0.
    clips: array<vec4<f32>, 10>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> params: Params;
/// A row per frame, three texels per bone: the rows of its matrix.
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var animation: texture_2d<f32>;
@if(!PREPASS_PIPELINE)
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var color_map: texture_2d<f32>;
@if(!PREPASS_PIPELINE)
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var color_sampler: sampler;
@if(!PREPASS_PIPELINE)
@group(constants::MATERIAL_BIND_GROUP) @binding(104) var surface_map: texture_2d<f32>;

/// A place between two frames of the animation.
struct Moment {
    a: i32,
    b: i32,
    t: f32,
}

fn moment(clip: u32, time: f32) -> Moment {
    let c = params.clips[min(clip, 9u)];
    // Clips that run on their own use the time to be out of step.
    let at = select(time, fract(time + globals.time / max(c.w, 0.01)), c.w > 0.0);
    if c.z > 0.5 {
        let f = at * c.y;
        let i = floor(f);
        return Moment(i32(c.x + i % c.y), i32(c.x + (i + 1.0) % c.y), f - i);
    }
    let f = at * (c.y - 1.0);
    let i = min(floor(f), c.y - 2.0);
    return Moment(i32(c.x + i), i32(c.x + i) + 1, f - i);
}

fn bone(index: i32, m: Moment) -> mat3x4<f32> {
    let x = index * 3;
    return mat3x4<f32>(
        mix(textureLoad(animation, vec2(x, m.a), 0), textureLoad(animation, vec2(x, m.b), 0), m.t),
        mix(textureLoad(animation, vec2(x + 1, m.a), 0), textureLoad(animation, vec2(x + 1, m.b), 0), m.t),
        mix(textureLoad(animation, vec2(x + 2, m.a), 0), textureLoad(animation, vec2(x + 2, m.b), 0), m.t),
    );
}

/// The vertex's matrix at one moment, its rows as columns.
fn skin(bones: vec2<f32>, m: Moment) -> mat3x4<f32> {
    let pair = i32(bones.x + 0.5);
    let first = bone(pair % 64, m);
    if bones.y < 0.004 {
        return first;
    }
    return first * (1.0 - bones.y) + bone(pair / 64, m) * bones.y;
}

@vertex
fn vertex(packed: Vertex) -> VertexOutput {
    let i = packed.instance_index;
    let v = decompress_vertex(packed, i);
    let tag = mesh_functions::get_tag(i);
    var m = skin(v.uv_b, moment(tag & 15u, f32((tag >> 4u) & 2047u) / 2047.0));
    let fade = f32((tag >> 25u) & 15u) / 15.0;
    if fade > 0.0 {
        m = m * (1.0 - fade) + skin(v.uv_b, moment((tag >> 15u) & 15u, f32((tag >> 19u) & 63u) / 63.0)) * fade;
    }
    let position = vec4(v.position, 1.0) * m;
    let world_from_local = mesh_functions::get_world_from_local(i);

    var out: VertexOutput;
    out.world_position = mesh_functions::mesh_position_local_to_world(world_from_local, vec4(position, 1.0));
    out.position = position_world_to_clip(out.world_position.xyz);
@if(PREPASS_PIPELINE && UNCLIPPED_DEPTH_ORTHO_EMULATION) {
    out.unclipped_depth = out.position.z;
    out.position.z = min(out.position.z, 1.0);
}
@if(!PREPASS_PIPELINE || NORMAL_PREPASS_OR_DEFERRED_PREPASS) {
    let normal = vec4(v.normal, 0.0) * m;
    out.world_normal = mesh_functions::mesh_normal_local_to_world(normal, i);
}
    out.uv = v.uv;
    out.uv_b = v.uv_b;
@if(VERTEX_COLORS)
    out.color = v.color;
@if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = i;
    return out;
}

/// Bends the normal by the texture's, without tangents in the mesh.
@if(!PREPASS_PIPELINE)
fn bump(n: vec3<f32>, position: vec3<f32>, uv: vec2<f32>, slope: vec2<f32>) -> vec3<f32> {
    let dx = dpdx(position);
    let dy = dpdy(position);
    let du = dpdx(uv);
    let dv = dpdy(uv);
    let across = cross(dy, n);
    let along = cross(n, dx);
    let t = across * du.x + along * dv.x;
    let b = across * du.y + along * dv.y;
    let scale = max(dot(t, t), dot(b, b));
    if scale <= 0.0 {
        return n;
    }
    // The texture's y runs up the image, v down.
    return normalize(n + (t * slope.x - b * slope.y) * inverseSqrt(scale));
}

@if(!PREPASS_PIPELINE)
@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    let tag = mesh_functions::get_tag(in.instance_index);
    let paint = textureSample(color_map, color_sampler, in.uv);
    let surface = textureSample(surface_map, color_sampler, in.uv);
    let clan = params.clans[(tag >> 29u) & 1u].rgb;
    // Lacquer, cloth and skin differ a little from man to man.
    let shades = array<vec3<f32>, 4>(vec3(1.0), vec3(1.35, 1.0, 0.82), vec3(0.80, 0.84, 0.88), vec3(1.10, 1.14, 1.02));
    let shade = shades[(tag >> 30u) & 3u];

    var pbr = pbr_input_from_standard_material(in, is_front);
    // The vertex colour is baked occlusion. It is for light from the sky, but
    // a touch of it on the sunlit side brings the shapes out.
    let open = in.color.r;
    // Green marks a horse's hair: bay, black, chestnut or grey.
    let coats = array<vec3<f32>, 4>(vec3(0.17, 0.070, 0.030), vec3(0.050, 0.042, 0.040), vec3(0.29, 0.110, 0.040), vec3(0.62, 0.60, 0.57));
    let own = mix(shade, coats[(tag >> 30u) & 3u], in.color.g);
    let color = mix(paint.rgb * own, paint.rgb * clan, paint.a) * (0.65 + 0.35 * open);
    pbr.material.base_color = vec4(color, 1.0);
    pbr.material.perceptual_roughness = clamp(surface.b, 0.089, 1.0);
    pbr.material.metallic = surface.a;
    pbr.diffuse_occlusion *= open;
    pbr.specular_occlusion *= open;
    pbr.N = bump(pbr.N, in.world_position.xyz, in.uv, (surface.rg - 0.5) * 2.0);

    var out: FragmentOutput;
    out.color = main_pass_post_lighting_processing(pbr, apply_pbr_lighting(pbr));
    return out;
}
