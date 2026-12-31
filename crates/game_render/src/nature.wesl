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
@if(!PREPASS_PIPELINE)
import package::matte_light::matte_light;
@if(!PREPASS_PIPELINE)
import package::valley::{Valley, in_valley};

@if(PREPASS_PIPELINE)
@group(0) @binding(1) var<uniform> globals: Globals;

@if(!PREPASS_PIPELINE)
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var atlas: texture_2d<f32>;
@if(!PREPASS_PIPELINE)
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var atlas_sampler: sampler;
/// x: how much snow lies on what looks up.
@if(!PREPASS_PIPELINE)
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var<uniform> season: vec4<f32>;
@if(!PREPASS_PIPELINE)
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var<uniform> valley: Valley;

// Which passes draw a vertex, in the second UV.
const SEEN = 1;
const SHADOW = 2;
/// Seen, and a card of leaves.
const CARD = 3;

@vertex
fn vertex(packed: Vertex) -> VertexOutput {
    let i = packed.instance_index;
    let v = decompress_vertex(packed, i);
    var out: VertexOutput;
    let passes = i32(v.uv_b.x + 0.5);
@if(PREPASS_PIPELINE)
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
@if(!PREPASS_PIPELINE)
    out.world_normal = mesh_functions::mesh_normal_local_to_world(v.normal, i);
    out.uv = v.uv;
    out.uv_b = v.uv_b;
@if(VERTEX_COLORS)
    out.color = v.color;
@if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = i;
    return out;
}

@if(!PREPASS_PIPELINE)
@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    let paint = textureSample(atlas, atlas_sampler, in.uv);
    let to_eye = normalize(view.world_position.xyz - in.world_position.xyz);
    // A card seen from its edge gives itself away; let it fade out.
    let face = normalize(cross(dpdx(in.world_position.xyz), dpdy(in.world_position.xyz)));
    let leaf = in.color.g;
    let card = f32(in.uv_b.x > 2.5);
    let edge_on = card * (1.0 - smoothstep(0.08, 0.30, abs(dot(face, to_eye))));
    if paint.a < 0.5 + 0.5 * edge_on {
        discard;
    }
    let tag = mesh_functions::get_tag(in.instance_index);
    let tint = unpack4x8unorm(tag);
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
    var facing = normalize(n + vec3(0.0, 0.35 * leaf, 0.0));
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
