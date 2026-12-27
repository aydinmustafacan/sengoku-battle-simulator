// Unit banners: waving cloth with a crest and a symbol. See banner.rs.
import bevy_pbr::render::{mesh_functions, view_transformations::position_world_to_clip};

@if(PREPASS_PIPELINE)
import bevy_pbr::prepass::io::{Vertex, VertexOutput, decompress_vertex};
@if(PREPASS_PIPELINE)
import bevy_render::globals::Globals;
@else
import bevy_pbr::render::{
    forward_io::{FragmentOutput, Vertex, VertexOutput, decompress_vertex},
    mesh_view_bindings::{globals, view},
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
};

@if(PREPASS_PIPELINE)
@group(0) @binding(1) var<uniform> globals: Globals;

struct Params {
    clans: array<vec4<f32>, 2>,
    /// x: whether lanterns burn, y: how hard the wind blows.
    air: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> params: Params;
@if(!PREPASS_PIPELINE)
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var symbols: texture_2d<f32>;
@if(!PREPASS_PIPELINE)
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var symbols_sampler: sampler;

// As in banner.rs and symbols.rs.
const CLOTH = vec2(1.2, 3.7);
const SHEET = vec2(4.0, 3.0);
const FIRST_CREST = 8u;

@vertex
fn vertex(packed: Vertex) -> VertexOutput {
    let i = packed.instance_index;
    let v = decompress_vertex(packed, i);
    let tag = mesh_functions::get_tag(i);
    var p = v.position;
@if(!PREPASS_PIPELINE)
    var n = v.normal;
    if v.color.r > 0.5 {
        // Held by the pole and the bar along the top, loose everywhere else.
        let loose = v.uv.x * (0.22 + 0.78 * v.uv.y);
        let size = 0.17 * params.air.y;
        let a = globals.time * (2.2 + 2.4 * params.air.y) - v.uv.x * 4.2 + v.uv.y * 2.4 + f32((tag >> 8u) & 255u) * 0.0246;
        let b = a * 1.9 + v.uv.y * 2.0;
        let wave = sin(a) + 0.4 * sin(b);
        p.z += size * loose * wave;
        p.x -= 0.10 * loose * (1.0 + 0.4 * sin(a * 0.7));
@if(!PREPASS_PIPELINE) {
        let across = size * ((0.22 + 0.78 * v.uv.y) * wave - loose * 4.2 * (cos(a) + 0.76 * cos(b)));
        let down = size * (0.78 * v.uv.x * wave + loose * (2.4 * cos(a) + 2.6 * cos(b)));
        n = normalize(vec3(-across / CLOTH.x, down / CLOTH.y, 1.0));
}
    } else if v.color.g > 0.5 && params.air.x < 0.5 {
        // No lanterns by day.
        p = vec3(0.0);
    }
    let world_from_local = mesh_functions::get_world_from_local(i);
    var out: VertexOutput;
    out.world_position = mesh_functions::mesh_position_local_to_world(world_from_local, vec4(p, 1.0));
    out.position = position_world_to_clip(out.world_position.xyz);
@if(PREPASS_PIPELINE && UNCLIPPED_DEPTH_ORTHO_EMULATION) {
    out.unclipped_depth = out.position.z;
    out.position.z = min(out.position.z, 1.0);
}
@if(!PREPASS_PIPELINE)
    out.world_normal = mesh_functions::mesh_normal_local_to_world(n, i);
    out.uv = v.uv;
@if(VERTEX_COLORS)
    out.color = v.color;
@if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = i;
    return out;
}

/// How much ink a symbol puts at a place in its square.
@if(!PREPASS_PIPELINE)
fn ink(symbol: u32, at: vec2<f32>) -> f32 {
    let cell = vec2(f32(symbol % 4u), f32(symbol / 4u));
    let a = textureSample(symbols, symbols_sampler, (cell + clamp(at, vec2(0.01), vec2(0.99))) / SHEET).r;
    let within = step(vec2(0.0), at) * step(at, vec2(1.0));
    return a * within.x * within.y;
}

@if(!PREPASS_PIPELINE)
@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    // Close to the camera a banner would hide the fighting.
    let grain = fract(52.9829189 * fract(dot(floor(in.position.xy), vec2(0.06711056, 0.00583715))));
    if smoothstep(7.0, 17.0, distance(view.world_position.xyz, in.world_position.xyz)) <= grain {
        discard;
    }
    let tag = mesh_functions::get_tag(in.instance_index);
    let marked = (tag & 32u) != 0u;
    let routing = (tag & 64u) != 0u;
    let side = (tag >> 4u) & 1u;
    let clan = params.clans[side].rgb;

    // From behind, symbols would be mirrored.
    let uv = vec2(select(1.0 - in.uv.x, in.uv.x, is_front), in.uv.y);
    let square = vec2(1.0 / 0.80, CLOTH.y / (CLOTH.x * 0.80));
    let crest = ink(FIRST_CREST + side, vec2((uv.x - 0.5) * square.x + 0.5, (uv.y - 0.055) * square.y));
    let symbol = ink(tag & 15u, vec2((uv.x - 0.5) * square.x + 0.5, (uv.y - 0.375) * square.y));
    let bars = step(0.72, uv.y) * step(uv.y, 0.755) + step(0.78, uv.y) * step(uv.y, 0.795);

    // Those who run show the pale side of the cloth.
    let pale = vec3(0.68, 0.64, 0.54);
    let dark = dot(clan, vec3(0.2126, 0.7152, 0.0722)) > 0.35;
    var ground = clan * 0.95;
    var print = select(pale, vec3(0.03), dark);
    if routing {
        ground = pale * 0.9;
        print = clan * 0.6;
    }
    var color = mix(ground, print, clamp(crest + symbol + bars, 0.0, 1.0));
    let from_edge = min(min(uv.x, 1.0 - uv.x) * CLOTH.x, min(uv.y, 1.0 - uv.y) * CLOTH.y);
    let gold = vec3(0.62, 0.40, 0.09);
    let hem = 1.0 - smoothstep(0.045, 0.055, from_edge);
    color = mix(color, select(color * 0.55, gold * 1.6, marked), hem);

    let cloth = in.color.r > 0.5;
    if !cloth {
        color = mix(vec3(0.022, 0.016, 0.013), gold, in.color.b);
    }
    var pbr = pbr_input_from_standard_material(in, is_front);
    pbr.material.base_color = vec4(color, 1.0);
    pbr.material.perceptual_roughness = select(0.45, 0.9, cloth);
    // Alpha 0: brightness on the screen, whatever the exposure.
    if in.color.g > 0.5 {
        let flicker = 0.88 + 0.12 * sin(globals.time * 9.0 + f32(tag >> 8u)) * sin(globals.time * 5.3);
        pbr.material.emissive = vec4(vec3(2.6, 1.15, 0.33) * flicker, 0.0);
    } else {
        // Thin cloth lets some light through, and has to stay readable in the dark.
        pbr.material.emissive = vec4(color * select(0.05, 0.16, marked) * f32(cloth), 0.0);
    }
    var out: FragmentOutput;
    out.color = main_pass_post_lighting_processing(pbr, apply_pbr_lighting(pbr));
    return out;
}
