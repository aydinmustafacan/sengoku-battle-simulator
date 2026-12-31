// Trees, undergrowth, reeds and rocks from Blender. See nature.rs, and
// tools/blender/nature.py for what the vertices hold.
import bevy_pbr::render::{mesh_functions, view_transformations::position_world_to_clip};

@if(PREPASS_PIPELINE)
import bevy_pbr::prepass::io::{Vertex, VertexOutput, decompress_vertex};
@if(PREPASS_PIPELINE)
import bevy_render::globals::Globals;
@else
import bevy_pbr::render::{
    forward_io::{FragmentOutput, Vertex, VertexOutput, decompress_vertex},
    mesh_view_bindings::{globals, lights, view},
    pbr_fragment::pbr_input_from_standard_material,
};
@if(PREPASS_PIPELINE && NORMAL_PREPASS)
import bevy_pbr::prepass::io::FragmentOutput;
@if(PREPASS_PIPELINE && NORMAL_PREPASS)
import bevy_pbr::render::mesh_view_bindings::view;
@if(!PREPASS_PIPELINE)
import package::matte_light::matte_light;
@if(!PREPASS_PIPELINE)
import package::valley::{Valley, in_valley};

@if(PREPASS_PIPELINE)
@group(0) @binding(1) var<uniform> globals: Globals;

// Shadow maps draw without a fragment shader, and so without textures.
@if(!PREPASS_PIPELINE || NORMAL_PREPASS)
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var atlas: texture_2d<f32>;
@if(!PREPASS_PIPELINE || NORMAL_PREPASS)
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var atlas_sampler: sampler;
/// x: how much snow lies on what looks up.
@if(!PREPASS_PIPELINE)
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var<uniform> season: vec4<f32>;
@if(!PREPASS_PIPELINE)
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var<uniform> valley: Valley;
@if(!PREPASS_PIPELINE && NEAR_PLANTS)
@group(constants::MATERIAL_BIND_GROUP) @binding(104) var slopes: texture_2d<f32>;

// Which passes draw a vertex, in the second UV.
const SEEN = 1;
const SHADOW = 2;
/// Seen, and a card of leaves.
const CARD = 3;
// Bits of the tag, as in nature.rs.
const BLENDING = 0x10000u;
const LEAVING = 0x20000u;
const THINNED = 0x40000u;

@vertex
fn vertex(packed: Vertex) -> VertexOutput {
    let i = packed.instance_index;
    let v = decompress_vertex(packed, i);
    var out: VertexOutput;
    let passes = i32(v.uv_b.x + 0.5);
@if(PREPASS_PIPELINE && !NORMAL_PREPASS)
    let hidden = passes == SEEN || passes == CARD;
@else
    let hidden = passes == SHADOW;
    if hidden {
        // Behind the camera, as is the rest of the face.
        out.position = vec4(0.0, 0.0, -1.0, 1.0);
        return out;
    }
    let world_from_local = mesh_functions::get_world_from_local(i);
    var p = mesh_functions::mesh_position_local_to_world(world_from_local, vec4(v.position, 1.0));
    // Gusts roll over the field; each part of a crown also trembles by itself.
    let root = world_from_local[3].xz;
    let gust = sin(globals.time * 1.1 + root.x * 0.05 + root.y * 0.03) * 0.6 + 0.5;
    let shiver = sin(globals.time * 3.1 + dot(p.xyz, vec3(1.9, 1.3, 2.3)));
    let sway = v.uv_b.y * (0.05 + 0.012 * v.position.y);
    p += vec4(gust + 0.35 * shiver, 0.0, 0.6 * gust - 0.3 * shiver, 0.0) * sway;
    out.world_position = p;
    out.position = position_world_to_clip(p.xyz);
@if(PREPASS_PIPELINE && UNCLIPPED_DEPTH_ORTHO_EMULATION) {
    out.unclipped_depth = out.position.z;
    out.position.z = min(out.position.z, 1.0);
}
@if(!PREPASS_PIPELINE || NORMAL_PREPASS)
    out.world_normal = mesh_functions::mesh_normal_local_to_world(v.normal, i);
@if(!PREPASS_PIPELINE || NORMAL_PREPASS)
    out.uv = v.uv;
    out.uv_b = v.uv_b;
@if(VERTEX_COLORS)
    out.color = v.color;
@if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = i;
    return out;
}

/// Whether the picture has a hole here.
@if(!PREPASS_PIPELINE || NORMAL_PREPASS)
fn hole(alpha: f32, at: vec3<f32>, to_eye: vec3<f32>, passes: f32) -> bool {
    // A card seen from its edge gives itself away; let it fade out.
    let face = normalize(cross(dpdx(at), dpdy(at)));
    let card = f32(passes > 2.5);
    let edge_on = card * (1.0 - smoothstep(0.08, 0.30, abs(dot(face, to_eye))));
    return alpha < 0.5 + 0.5 * edge_on;
}

/// While a plant changes to another model, each of the two has some of the
/// pixels and leaves the rest to the other. See `Blend` in nature.rs. Trees in
/// front of selected units lose leaves and branches, but not their trunk, which
/// is all that both passes draw; see see_through.rs.
@if(!PREPASS_PIPELINE || NORMAL_PREPASS)
fn left_out(tag: u32, pixel: vec2<f32>, passes: f32) -> bool {
    if (tag & BLENDING) == 0u || ((tag & THINNED) != 0u && passes < 0.5) {
        return false;
    }
    let turn = fract(52.9829189 * fract(dot(floor(pixel), vec2(0.06711056, 0.00583715))));
    let new_has_it = turn < f32(tag >> 24u) / 255.0;
    return new_has_it == ((tag & LEAVING) != 0u);
}

/// Finds out which leaf is in front, so that only that one gets lit: dozens of
/// cards lie behind each other in a crown. Only for plants near the camera.
@if(PREPASS_PIPELINE && NORMAL_PREPASS)
@fragment
fn fragment(in: VertexOutput) -> FragmentOutput {
    let to_eye = normalize(view.world_position.xyz - in.world_position.xyz);
    let tag = mesh_functions::get_tag(in.instance_index);
    if hole(textureSample(atlas, atlas_sampler, in.uv).a, in.world_position.xyz, to_eye, in.uv_b.x) || left_out(tag, in.position.xy, in.uv_b.x) {
        discard;
    }
    var out: FragmentOutput;
    out.normal = vec4(normalize(in.world_normal) * 0.5 + 0.5, 1.0);
    return out;
}

/// How far the relief of bark and leaves turns the light, in the world. It is
/// gone where the plants begin that don't have it.
@if(!PREPASS_PIPELINE && NEAR_PLANTS)
fn relief(uv: vec2<f32>, at: vec3<f32>, n: vec3<f32>, distance: f32) -> vec3<f32> {
    let slope = textureSample(slopes, atlas_sampler, uv).rg * 2.0 - 1.0;
    // Which way the picture's sides run, from how it lies on the screen.
    let x = cross(dpdy(at), n);
    let y = cross(n, dpdx(at));
    let du = dpdx(uv);
    let dv = dpdy(uv);
    let right = x * du.x + y * dv.x;
    let down = x * du.y + y * dv.y;
    let scale = inverseSqrt(max(max(dot(right, right), dot(down, down)), 1e-20));
    return (right * slope.x - down * slope.y) * scale * (1.0 - smoothstep(30.0, 55.0, distance));
}

@if(!PREPASS_PIPELINE)
@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    let paint = textureSample(atlas, atlas_sampler, in.uv);
@if(NEAR_PLANTS)
    let bump = relief(in.uv, in.world_position.xyz, normalize(in.world_normal), distance(view.world_position.xyz, in.world_position.xyz));
    let to_eye = normalize(view.world_position.xyz - in.world_position.xyz);
    let tag = mesh_functions::get_tag(in.instance_index);
    if hole(paint.a, in.world_position.xyz, to_eye, in.uv_b.x) || left_out(tag, in.position.xy, in.uv_b.x) {
        discard;
    }
    let leaf = in.color.g;
    var tint = unpack4x8unorm(tag);
    if (tag & BLENDING) != 0u {
        tint.a = 0.0;
    }
    var pbr = pbr_input_from_standard_material(in, true);
    var color = paint.rgb * mix(vec3(1.0), tint.rgb * 2.0, leaf);
    // Fire blackens a house from the eaves up, in patches.
    if (tag & 0xffffffu) == 0u && tint.a > 0.0 {
        let licked = smoothstep(0.0, 0.45, tint.a * 1.5 - 0.5 * paint.g - 0.25 * in.color.r);
        color *= mix(vec3(1.0), vec3(0.24, 0.215, 0.20), licked);
    }
    // Rock is warmer and paler out in the weather than in the atlas.
    color *= mix(vec3(1.0), vec3(1.55, 1.42, 1.22), in.color.b);
    // Moss and grass grow on top of rocks; only those have any.
    let n = normalize(in.world_normal);
    let moss = in.color.b * tint.a * smoothstep(0.55, 0.85, n.y + (paint.r - 0.3) * 0.8);
    color = mix(color, vec3(0.075, 0.105, 0.030), moss);
    if season.x > 0.0 {
        // Leaves carry it in lumps, by how light the paint is; roofs evenly.
        let lumps = clamp((paint.g - 0.10) * mix(0.8, 3.0, leaf), -0.3, 0.25);
        let lies = smoothstep(0.42, 0.68, n.y + lumps - 0.10 * leaf) * smoothstep(0.30, 0.75, in.color.r);
        color = mix(color, vec3(0.60, 0.64, 0.71), 0.94 * season.x * lies * (1.0 - tint.a * (1.0 - in.color.b)));
    }
    // Both sides of a leaf are lit alike.
    var facing = n + vec3(0.0, 0.35 * leaf, 0.0);
@if(NEAR_PLANTS) {
    facing += bump * mix(2.0, 1.1, leaf);
}
    facing = normalize(facing);
    var through = 1.0;
    if leaf > 0.5 && lights.n_directional_lights > 0u {
        let sun = lights.directional_lights[0].direction_to_light.xyz;
        let lit = dot(facing, sun);
        if lit < 0.0 {
            // The sun is behind it: some of its light comes through, yellower
            // than the light a leaf reflects, and most when looking into it.
            facing -= 2.0 * lit * sun;
            through = 0.45 + 0.55 * pow(max(dot(-to_eye, sun), 0.0), 2.0);
            color *= mix(vec3(1.0), vec3(1.18, 1.10, 0.70), min(1.0, -4.0 * lit)) * through;
        }
    }
    let shade = in.color.r;
    pbr.material.base_color = vec4(color * mix(0.70, 1.0, shade), 1.0);
    // A crown shades itself from the sun, so what lights its dark side is the sky:
    // that comes through the leaves, and from one leaf to the next, which reaches
    // the inside too.
    pbr.diffuse_occlusion *= mix(mix(0.5, 1.0, shade), 2.0 + 0.5 * shade, leaf) / through;
    pbr.N = facing;
    pbr.world_normal = mix(n, facing, leaf);
    var out: FragmentOutput;
    out.color = matte_light(pbr);
    out.color = vec4(in_valley(valley, out.color.rgb, in.world_position.xyz), out.color.a);
    return out;
}
