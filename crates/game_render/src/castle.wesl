// Castles and siege engines from Blender. See castle_material.rs, and
// tools/blender/castle.py for what the vertices hold.
import bevy_pbr::render::{mesh_functions, view_transformations::position_world_to_clip};

@if(PREPASS_PIPELINE)
import bevy_pbr::prepass::io::{Vertex, VertexOutput, decompress_vertex};
@else
import bevy_pbr::render::{
    forward_io::{FragmentOutput, Vertex, VertexOutput, decompress_vertex},
    mesh_view_bindings::view,
    pbr_fragment::pbr_input_from_standard_material,
};
@if(!PREPASS_PIPELINE)
import package::matte_light::{lattice, matte_light};
@if(!PREPASS_PIPELINE)
import package::valley::{Valley, in_valley};

@if(!PREPASS_PIPELINE)
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var atlas: texture_2d<f32>;
@if(!PREPASS_PIPELINE)
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var atlas_sampler: sampler;
@if(!PREPASS_PIPELINE)
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var layers: texture_2d_array<f32>;
@if(!PREPASS_PIPELINE)
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var layer_sampler: sampler;
@if(!PREPASS_PIPELINE)
@group(constants::MATERIAL_BIND_GROUP) @binding(104) var slopes: texture_2d_array<f32>;
/// x: how much snow lies on what looks up, y: how bright windows are.
@if(!PREPASS_PIPELINE)
@group(constants::MATERIAL_BIND_GROUP) @binding(105) var<uniform> season: vec4<f32>;
@if(!PREPASS_PIPELINE)
@group(constants::MATERIAL_BIND_GROUP) @binding(106) var<uniform> valley: Valley;

// The second UV holds which passes draw a vertex, as for the plants, plus four
// times its layer: 0 is the atlas, then come those of castle_paint.py.
const SEEN = 1;
const SHADOW = 2;
const ISHIGAKI = 1;
const STOREY = 3;
const STONE = 6;
/// Metres that a repeat of the fitted stones covers.
const STONES = 8.0;

@vertex
fn vertex(packed: Vertex) -> VertexOutput {
    let i = packed.instance_index;
    let v = decompress_vertex(packed, i);
    var out: VertexOutput;
    let passes = i32(v.uv_b.x + 0.5) % 4;
@if(PREPASS_PIPELINE)
    let hidden = passes == SEEN;
@else
    let hidden = passes == SHADOW;
    if hidden {
        // Behind the camera, as is the rest of the face.
        out.position = vec4(0.0, 0.0, -1.0, 1.0);
        return out;
    }
    let world_from_local = mesh_functions::get_world_from_local(i);
    let p = mesh_functions::mesh_position_local_to_world(world_from_local, vec4(v.position, 1.0));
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
    return normalize(n + (t * slope.x + b * slope.y) * inverseSqrt(scale));
}

/// The light behind some windows of a storey: `wall` differs from one wall to the
/// next. They are where `storey` in castle_paint.py puts them, four to a repeat.
@if(!PREPASS_PIPELINE)
fn window(uv: vec2<f32>, wall: f32, green: f32) -> vec3<f32> {
    let u = uv.x * 4.0;
    let soft = vec2(fwidth(u), fwidth(uv.y)) * 0.7 + 0.008;
    let off = abs(vec2(fract(u) - 0.5, (1.0 - uv.y) - 0.640));
    let half = vec2(0.185, 0.122);
    let inside = smoothstep(half + soft, half - soft, off);
    let pick = fract(sin(dot(vec2(floor(u), floor(wall * 997.0)), vec2(12.9898, 4.1414))) * 43758.547);
    let lit = smoothstep(0.42, 0.48, pick) * (0.55 + 0.45 * fract(pick * 17.0));
    // The bars stand before the light.
    let bars = 1.0 - 0.72 * smoothstep(0.06, 0.28, green);
    return vec3(1.25, 0.56, 0.17) * inside.x * inside.y * lit * bars;
}

@if(!PREPASS_PIPELINE)
@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    let at = in.world_position.xyz;
    let n = normalize(in.world_normal);
    let layer = i32(in.uv_b.x + 0.5) / 4;
    let stones = layer == ISHIGAKI;
    var uv = in.uv;
    if stones {
        // Along the wall by where it stands: no two cells look alike.
        uv.x = select(at.z, at.x, abs(n.z) * 1.05 >= abs(n.x)) / STONES;
    }
    // Both are read, since only that is allowed to depend on the place.
    let single = textureSample(atlas, atlas_sampler, in.uv);
    let many = textureSample(layers, layer_sampler, uv, max(layer - 1, 0));
    let slope = textureSample(slopes, layer_sampler, uv, max(layer - 1, 0)).rg * 2.0 - 1.0;
    let repeats = layer > 0;
    let paint = select(vec4(single.rgb, 1.0), many, repeats);
    let tag = mesh_functions::get_tag(in.instance_index);
    let tint = unpack4x8unorm(tag);
    var color = paint.rgb;
    let facing = select(n, bump(n, at, uv, slope), repeats);

    // Weather is not the same all over, which hides what repeats.
    let place = vec2(at.x + at.y * 0.6, at.z - at.y * 0.4);
    let wide = lattice(place * 0.085);
    let near = lattice(place * 0.41 + 31.0);
    if repeats {
        color *= 0.80 + 0.26 * wide + 0.14 * near;
    }
    if stones {
        // Damp and moss at the foot, and in the seams further up.
        let up = -in.uv.y * STONES;
        let damp = smoothstep(3.2, 0.0, up + 2.2 * (near - 0.5));
        color *= mix(vec3(1.0), vec3(0.58, 0.60, 0.56), damp * 0.8);
        let moss = clamp(damp * 0.75 + smoothstep(0.58, 0.85, wide) * 0.30, 0.0, 1.0) * smoothstep(0.98, 0.45, paint.a - 0.30 * near);
        color = mix(color, vec3(0.050, 0.058, 0.030), moss * 0.60);
    }
    var glow = vec3(0.0);
    if layer == STOREY && season.y > 0.0 {
        glow = window(uv, in.uv_b.y, paint.g) * season.y;
    }
    // Fire blackens from the eaves up, in patches.
    if (tag & 0xffffffu) == 0u && tint.a > 0.0 {
        var licked = smoothstep(0.0, 0.45, tint.a * 1.5 - 0.5 * near - 0.25 * in.color.r);
        if stones {
            // They don't burn; soot runs down from what does, at the top.
            licked *= 0.75 * smoothstep(0.87, 1.0, in.color.r - 0.05 * near);
        } else if layer == STONE {
            licked *= 0.35;
        }
        color *= mix(vec3(1.0), vec3(0.24, 0.215, 0.20), licked);
        glow *= 1.0 - smoothstep(0.0, 0.2, tint.a);
    }
    if season.x > 0.0 {
        // Only on ledges of a steep wall, but all over a roof.
        let ledge = 0.5 * (n.y + facing.y) + clamp((paint.g - 0.10) * 0.4, -0.2, 0.06);
        let lies = smoothstep(0.46, 0.68, ledge) * smoothstep(0.30, 0.75, in.color.r);
        color = mix(color, vec3(0.60, 0.64, 0.71), 0.94 * season.x * lies * (1.0 - tint.a));
    }
    let shade = in.color.r;
    var pbr = pbr_input_from_standard_material(in, true);
    pbr.material.base_color = vec4(color * mix(0.70, 1.0, shade), 1.0);
    pbr.diffuse_occlusion *= mix(0.5, 1.0, shade) * paint.a;
    pbr.N = facing;
    pbr.world_normal = n;
    var out: FragmentOutput;
    out.color = matte_light(pbr);
    out.color = vec4(out.color.rgb + glow, out.color.a);
    out.color = vec4(in_valley(valley, out.color.rgb, at), out.color.a);
    return out;
}
