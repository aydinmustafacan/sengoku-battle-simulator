// Castles and siege engines from Blender. See castle_material.rs, and
// tools/blender/castle.py for what the vertices hold.
import bevy_pbr::render::{mesh_functions, view_transformations::position_world_to_clip};

@if(PREPASS_PIPELINE)
import bevy_pbr::prepass::io::{Vertex, VertexOutput, decompress_vertex};
@else
import bevy_pbr::render::{
    forward_io::{FragmentOutput, Vertex, VertexOutput, decompress_vertex},
    mesh_view_bindings::{globals, view},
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
const TILES = 2;
const STOREY = 3;
const PLASTER = 4;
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
fn window(uv: vec2<f32>, wall: f32, green: f32, burning: f32) -> vec3<f32> {
    let u = uv.x * 4.0;
    let soft = vec2(fwidth(u), fwidth(uv.y)) * 0.7 + 0.008;
    let off = abs(vec2(fract(u) - 0.5, (1.0 - uv.y) - 0.640));
    let half = vec2(0.185, 0.122);
    let inside = smoothstep(half + soft, half - soft, off);
    let pick = fract(sin(dot(vec2(floor(u), floor(wall * 997.0)), vec2(12.9898, 4.1414))) * 43758.547);
    let lamp = smoothstep(0.42, 0.48, pick) * (0.55 + 0.45 * fract(pick * 17.0));
    // With the house on fire the whole room is, one room after the other.
    let room = smoothstep(pick * 0.8, pick * 0.8 + 0.15, burning) * (1.25 + 0.55 * sin(globals.time * 9.0 + pick * 40.0) * sin(globals.time * 5.3 + pick * 70.0));
    let lit = max(lamp * season.y * smoothstep(0.25, 0.0, burning), room);
    // The bars stand before the light.
    let bars = 1.0 - 0.72 * smoothstep(0.06, 0.28, green);
    let color = mix(vec3(1.25, 0.56, 0.17), vec3(1.45, 0.36, 0.045) * (0.6 + 0.9 * smoothstep(0.76, 0.52, 1.0 - uv.y)), smoothstep(0.0, 0.2, room));
    return color * inside.x * inside.y * lit * bars;
}

/// A number for a place on a grid, 0 to 1.
@if(!PREPASS_PIPELINE)
fn chance(at: vec2<f32>) -> f32 {
    return fract(sin(dot(at, vec2(12.9898, 78.233))) * 43758.547);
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
    if layer == TILES {
        // Courses were laid and mended at different times, which is seen from
        // afar; here and there lichen grows, and dirt runs down.
        let course = floor(uv * vec2(14.0, 14.0));
        let soft = smoothstep(0.35, 0.10, max(fwidth(uv.x), fwidth(uv.y)) * 14.0);
        color *= 1.0 + (0.30 * chance(course) - 0.15) * soft;
        color *= mix(vec3(0.84, 0.86, 0.90), vec3(1.14, 1.10, 1.02), lattice(place * 0.19 + 7.0));
        let old = smoothstep(0.66, 0.90, lattice(place * 0.9 + 3.0)) * smoothstep(0.40, 0.75, wide);
        color = mix(color, vec3(0.20, 0.205, 0.145), old * 0.42);
    } else if layer == PLASTER || layer == STOREY {
        // Rain draws streaks on white walls, and the foot is splashed with mud.
        let run = lattice(vec2((at.x + at.z) * 2.3, at.y * 0.16 + 5.0));
        let streak = smoothstep(0.58, 0.95, run) * smoothstep(0.35, 0.75, near + 0.25 * wide);
        color *= mix(vec3(1.0), vec3(0.70, 0.68, 0.62), streak * 0.55);
        color *= mix(vec3(0.93, 0.92, 0.88), vec3(1.03, 1.02, 1.0), lattice(place * 0.13 + 13.0));
    }
    var glow = vec3(0.0);
    // What burns has no green and no blue in its tag: red is how hot it is.
    let burning = (tag & 0xffff00u) == 0u;
    let heat = select(0.0, tint.r, burning);
    let shines = max(season.y, heat) > 0.0;
    if layer == STOREY && shines {
        glow = window(uv, in.uv_b.y, paint.g, heat * smoothstep(0.75, 0.55, tint.a));
        if heat > 0.0 {
            // What is behind them is not a lamp: it licks up past the bars.
            let along = select(at.z, at.x, abs(n.z) > abs(n.x));
            glow *= 0.35 + 1.1 * lattice(vec2(along * 2.1, at.y * 1.5 - globals.time * 3.2));
        }
    }
    if burning && tint.a + heat > 0.0 {
        // Char eats its way across in patches, from the eaves up.
        let level = abs(n.y) > 0.8;
        let here = select(vec2(select(at.z, at.x, abs(n.z) > abs(n.x)), at.y), at.xz, level);
        let grain = lattice(here * 0.55 + 17.0) * 0.6 + lattice(here * 1.3 + 5.0) * 0.4;
        let fine = lattice(here * 4.3) * 0.5 + lattice(here * 9.7 + 3.0) * 0.5;
        let holds = 0.30 * wide + 0.44 * grain + 0.16 * fine + 0.10 * in.color.r;
        let front = tint.a * 1.25 - holds * 1.05;
        var char = smoothstep(-0.02, 0.06, front);
        let scorched = smoothstep(-0.22, 0.02, front);
        if stones {
            // They don't burn; soot runs down from what does, at the top.
            char = scorched * 0.75 * smoothstep(0.87, 1.0, in.color.r - 0.05 * near);
        } else if layer == STONE {
            char *= 0.35;
        } else {
            color *= mix(vec3(1.0), vec3(0.60, 0.47, 0.34), scorched);
            // Its edge glows, and so do cracks in what is black already.
            let breath = 0.6 + 0.4 * sin(globals.time * 1.7 + grain * 25.0 + fine * 6.0);
            let edge = smoothstep(-0.012, 0.004, front) * smoothstep(0.034, 0.010, front) * smoothstep(0.30, 0.60, fine);
            let cracks = smoothstep(0.66, 0.84, fine) * smoothstep(0.50, 0.78, grain) * char;
            glow += (vec3(1.9, 0.40, 0.040) * edge + vec3(0.62, 0.095, 0.008) * cracks) * heat * breath;
        }
        color *= mix(vec3(1.0), vec3(0.17, 0.155, 0.150), char);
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
