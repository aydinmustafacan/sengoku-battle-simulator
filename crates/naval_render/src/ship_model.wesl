// Ships from Blender: rows their oars, hoists their sails, and shoots them to
// pieces. See ship_model.rs, and tools/blender/ships.py for the vertices.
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
import package::waves::{Waves, swell};
@if(!PREPASS_PIPELINE)
import package::surf::{SURF_DEPTH, shore_at, surf_on};
@if(!PREPASS_PIPELINE)
import game_render::matte_light::{lattice, shade_from, through_clouds};

@if(PREPASS_PIPELINE)
@group(0) @binding(1) var<uniform> globals: Globals;

struct Params {
    /// Linear colours of both sides.
    clans: array<vec4<f32>, 2>,
    /// x: how wet everything is, y: how hard it blows, z: height of her deck,
    /// w: 1 for a mast that has come down, and nothing else of her, 2 for her
    /// image in the water.
    weather: vec4<f32>,
    /// rgb: the tone of her wood, w: the pattern of her sail.
    paint: vec4<f32>,
    /// Lanterns in the model's axes, and how bright they are.
    lanterns: array<vec4<f32>, 4>,
    waves: Waves,
    /// Corner and size of the sea's chart, and the waves that reach land: as in
    /// sea.wesl.
    chart: vec4<f32>,
    surf: vec4<f32>,
    /// For her image in the water: the light in the sun, in the shade, and where
    /// it comes from.
    light: array<vec4<f32>, 3>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> params: Params;
@if(!PREPASS_PIPELINE)
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var layers: texture_2d_array<f32>;
@if(!PREPASS_PIPELINE)
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var layer_sampler: sampler;
@if(!PREPASS_PIPELINE)
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var surfaces: texture_2d_array<f32>;
/// As in sea.wesl.
@if(!PREPASS_PIPELINE)
@group(constants::MATERIAL_BIND_GROUP) @binding(104) var surf_map: texture_2d<f32>;
@if(!PREPASS_PIPELINE)
@group(constants::MATERIAL_BIND_GROUP) @binding(105) var surf_sampler: sampler;
@if(!PREPASS_PIPELINE)
@group(constants::MATERIAL_BIND_GROUP) @binding(106) var shore: texture_2d<f32>;

// What a vertex belongs to, times 32, with its layer in the second UV.
const OAR = 1;
const SAIL = 2;
const CLOTH = 3;

// Layers, as in ship_paint.py.
const HULL = 0;
const BOARDS = 3;
const TILES = 4;
const LAYER_SAIL = 5;
const BANNER = 6;
const IRON = 7;
const ROPE = 8;
const SHIELD = 9;

// When the mast goes, as in ships.py.
const MAST_GOES = 0.72;

struct State {
    phase: f32,
    stroke: f32,
    sail: f32,
    damage: f32,
    burnt: f32,
    side: u32,
    fire: f32,
}

fn state(tag: u32) -> State {
    return State(
        f32(tag & 255u) / 255.0,
        f32((tag >> 8u) & 7u) / 7.0,
        f32((tag >> 11u) & 63u) / 63.0,
        f32((tag >> 17u) & 31u) / 31.0,
        f32((tag >> 22u) & 31u) / 31.0,
        (tag >> 27u) & 1u,
        f32(tag >> 28u) / 15.0,
    );
}

@vertex
fn vertex(packed: Vertex) -> VertexOutput {
    let i = packed.instance_index;
    let v = decompress_vertex(packed, i);
    let s = state(mesh_functions::get_tag(i));
    var out: VertexOutput;
@if(VERTEX_COLORS) {
    // Shields, mast and flags go overboard one by one.
    // Her ropes snap when it falls.
    let made_of = i32(v.uv_b.x + 0.5) % 32;
    let mast = abs(v.color.g - MAST_GOES) < 0.002 && made_of != SHIELD && made_of != ROPE;
    let gone = v.color.g > 0.0 && s.damage >= v.color.g;
    if select(gone, !mast, params.weather.w == 1.0) {
        out.position = vec4(0.0, 0.0, -1.0, 1.0);
        return out;
    }
}
    let part = i32(v.uv_b.x + 0.5) / 32;
    var lever = v.uv_b.y;
    let world_from_local = mesh_functions::get_world_from_local(i);
    let root = world_from_local[3].xz;
    let own = dot(root, vec2(0.021, 0.037));
    var p = v.position;
    if part == OAR {
        // Sculling: the blade sweeps to and fro and comes up a little between.
        // At rest they trail along the ship's side.
        let turn = s.phase * 6.2831853 + v.position.z * 0.05;
        p.z += lever * (0.26 * sin(turn) * s.stroke + 0.30 * (1.0 - s.stroke));
        p.y += lever * (0.09 * max(cos(turn), 0.0) - 0.03) * s.stroke;
    } else if part == SAIL {
        p.y -= lever * (1.0 - s.sail);
        // It lies in folds on the yard until it is up.
        p.z += (1.0 - s.sail) * 0.25 * sin(lever * 9.0);
        p.z -= s.sail * 0.10 * sin(globals.time * 1.7 + p.x * 0.8 + lever * 0.6 + own) * min(lever, 2.0);
    } else if part == CLOTH {
@if(VERTEX_COLORS) {
        // Flags burn away towards their poles, one after the other. Not by
        // `discard`: the depth is drawn before that, and the sky would show.
        if v.color.g > 0.8 {
            let pole = sin(p.x * 2.1 + (p.z - lever) * 1.7);
            let left = 1.0 - smoothstep(0.35, 0.70, s.burnt + 0.15 * pole);
            p.z -= lever * (1.0 - left);
            lever *= left;
        }
}
        let gust = 0.35 + 0.65 * params.weather.y + 0.25 * sin(globals.time * 0.8 + own);
        let flap = sin(globals.time * 6.0 - lever * 5.0 + p.y * 1.4 + own * 3.0) + 0.4 * sin(globals.time * 10.5 - lever * 9.0 + p.y * 3.0);
        p.x += flap * lever * 0.17 * gust;
        p.y -= lever * lever * 0.10;
    }
    out.world_position = mesh_functions::mesh_position_local_to_world(world_from_local, vec4(p, 1.0));
    out.position = position_world_to_clip(out.world_position.xyz);
@if(PREPASS_PIPELINE && UNCLIPPED_DEPTH_ORTHO_EMULATION) {
    out.unclipped_depth = out.position.z;
    out.position.z = min(out.position.z, 1.0);
}
@if(!PREPASS_PIPELINE || NORMAL_PREPASS_OR_DEFERRED_PREPASS)
    out.world_normal = mesh_functions::mesh_normal_local_to_world(v.normal, i);
    out.uv = v.uv;
    // The fragment has no use for the lever, but for the height above the water.
    out.uv_b = vec2(v.uv_b.x, v.position.y);
@if(VERTEX_COLORS)
    out.color = v.color;
@if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = i;
    return out;
}

// Undyed cloth in the texture of the sail, and what is there for the dye.
const COTTON = vec3(0.604, 0.523, 0.367);
const DYED = 0.89;

/// 1 between `low` and `high`, with an edge as wide as a pixel.
fn band(x: f32, low: f32, high: f32, pixel: f32) -> f32 {
    let w = max(pixel, 0.0001);
    return clamp((x - low) / w + 0.5, 0.0, 1.0) * clamp((high - x) / w + 0.5, 0.0, 1.0);
}

/// How much of a sail is dyed at a place. `stripes`: every third panel.
fn dyed_part(pattern: i32, uv: vec2<f32>, pixel: vec2<f32>, stripes: f32, crest: f32) -> f32 {
    switch pattern {
        case 1: { return crest; }
        case 2: { return 1.0 - band(uv.x, 2.0 / 9.0, 7.0 / 9.0, pixel.x); }
        case 3: { return band(uv.y, 0.30, 0.43, pixel.y) + band(uv.y, 0.53, 0.66, pixel.y); }
        case 4: { return 1.0 - crest; }
        default: { return stripes; }
    }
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
    return normalize(n + (t * slope.x - b * slope.y) * inverseSqrt(scale));
}

@if(!PREPASS_PIPELINE)
@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    let s = state(mesh_functions::get_tag(in.instance_index));
    let kind = i32(in.uv_b.x + 0.5);
    let layer = kind % 32;
    let paint = textureSample(layers, layer_sampler, in.uv, layer);
    let surface = textureSample(surfaces, layer_sampler, in.uv, layer);
    let height = in.uv_b.y;
    let at = in.world_position.xyz;
    let open = in.color.r;

    let dye = params.clans[s.side].rgb;
    var color = mix(paint.rgb, paint.rgb * dye, paint.a);
    let across = fwidth(in.uv);
    // The crest of the shields, which is round on something square.
    let crest_uv = vec2(0.5, 0.36) + (in.uv - vec2(0.5, 0.42)) * 0.91;
    let slopes = vec4(dpdx(crest_uv), dpdy(crest_uv));
    if layer == LAYER_SAIL {
        // The texture has cotton and dyed panels: keep the weave, dye it anew.
        let weave = paint.rgb / mix(COTTON, vec3(DYED), paint.a);
        let mark = textureSampleGrad(layers, layer_sampler, crest_uv, SHIELD, slopes.xy, slopes.zw).a;
        let crest = mark * step(distance(crest_uv, vec2(0.5, 0.36)), 0.27);
        color = weave * mix(COTTON, dye * DYED, dyed_part(i32(params.paint.w + 0.5), in.uv, across, paint.a, crest));
    }
    var rough = clamp(surface.b, 0.089, 1.0);
    var metal = surface.a;
    // Old wood is not the same all over.
    let blotch = lattice(vec2(at.x + at.y * 0.7, at.z - at.y * 0.4) * 0.45 + f32(layer) * 7.0);
    let wood = layer != LAYER_SAIL && layer != BANNER;
    color *= select(1.0, 0.78 + 0.44 * blotch, wood);
    if layer <= BOARDS {
        color *= params.paint.rgb;
    }
    // Slime and weed below the water line, and salt just above it.
    if layer == HULL || layer == IRON {
        let slime = smoothstep(0.45, -0.05, height + 0.25 * (blotch - 0.5));
        color = mix(color, vec3(0.030, 0.036, 0.018), 0.75 * slime);
        color = mix(color, vec3(0.34, 0.34, 0.31), 0.16 * smoothstep(0.30, 0.55, height) * smoothstep(1.30, 0.60, height));
        metal *= 1.0 - slime;
    }
    // Fire blackens her from above, in patches that grow together.
    let soot = lattice(vec2(at.x * 0.6 + height * 0.5, at.z * 0.6 - height * 0.3)) * 0.65 + 0.35 * blotch;
    let char_ = s.burnt * 1.25 > soot;
    let burn = smoothstep(soot - 0.10, soot + 0.12, s.burnt * 1.2) * smoothstep(-0.2, 0.8, height);
    color = mix(color, vec3(0.012, 0.011, 0.010), burn * 0.94);
    metal *= 1.0 - 0.7 * burn;
    let edge = burn * (1.0 - burn) * 4.0;
    if params.weather.w == 2.0 {
        var n = normalize(in.world_normal);
        if !wood && dot(n, view.world_position - at) < 0.0 {
            n = -n;
        }
        let sunlit = clamp(dot(n, params.light[2].xyz) * 1.3, 0.0, 1.0);
        var light = mix(params.light[1].rgb * shade_from(n), params.light[0].rgb, sunlit) * (0.58 + 0.42 * open);
        light += vec3(1.9, 0.62, 0.13) * s.fire * smoothstep(params.weather.z - 2.2, params.weather.z + 0.8, height);
        return FragmentOutput(vec4(color * light, 1.0));
    }
    // The sea wets her sides as it rises and falls along them.
    var washed = 0.0;
    if (layer == HULL || layer == IRON) && at.y < 3.5 {
        let depth = shore_at(shore, surf_sampler, params.chart, at.xz);
        var sea = swell(params.waves, at.xz, depth, globals.time).x;
        if depth < SURF_DEPTH {
            sea += surf_on(surf_map, surf_sampler, params.chart, params.surf, at.xz, depth, globals.time).x;
        }
        let above = at.y - sea;
        washed = max(smoothstep(1.0, 0.2, height), smoothstep(0.75, 0.15, above + 0.35 * (blotch - 0.5)));
    }
    let wet = max(params.weather.x, washed * 0.9 * f32(layer == HULL || layer == IRON));

    var pbr = pbr_input_from_standard_material(in, is_front);
    pbr.material.base_color = vec4(color * (0.58 + 0.42 * open) * (1.0 - 0.42 * wet), 1.0);
    pbr.material.perceptual_roughness = mix(rough, 0.95, burn) * (1.0 - 0.38 * wet);
    pbr.material.metallic = metal;
    pbr.diffuse_occlusion *= open;
    let polish = max(metal, smoothstep(0.55, 0.25, pbr.material.perceptual_roughness));
    pbr.specular_occlusion *= open * mix(0.30, 1.0, polish);
    // Cloth is two sheets so close that either may show: both turn to the eye.
    if !wood && dot(pbr.N, view.world_position - at) < 0.0 {
        pbr.N = -pbr.N;
        pbr.world_normal = -pbr.world_normal;
    }
    pbr.N = bump(pbr.N, at, in.uv, (surface.rg - 0.5) * 2.0);
    pbr.diffuse_occlusion *= shade_from(pbr.N);

    var out: FragmentOutput;
    let lit = apply_pbr_lighting(pbr);
    let world_from_local = mesh_functions::get_world_from_local(in.instance_index);
    let root = world_from_local[3].xyz;
    var light = lit.rgb * (0.25 + 0.75 * through_clouds(root));
    // Light shines through sails and flags.
    if !wood {
        light += color * lit.rgb * 0.25;
    }
    // Embers glow while she burns, on deck and just below it.
    let deck = params.weather.z;
    let grain = lattice(vec2(at.x + at.z, height * 1.7) * 2.6) * 0.6 + 0.4 * lattice(at.xz * 2.1 + globals.time * 0.7 + height);
    let embers = smoothstep(0.42, 0.72, grain) * smoothstep(deck * 0.35, deck, height);
    light += vec3(3.2, 0.75, 0.08) * edge * s.fire * embers * f32(char_);
    // The flames light up what stands around them.
    let flicker = 0.80 + 0.14 * sin(globals.time * 9.0 + root.x) + 0.08 * sin(globals.time * 23.0 + root.z);
    let flames = smoothstep(deck - 2.2, deck + 0.8, height) * (0.35 + 0.65 * smoothstep(0.3, 0.7, lattice(at.xz * 0.35 + globals.time * 0.25)));
    light += pbr.material.base_color.rgb * vec3(1.9, 0.62, 0.13) * s.fire * flicker * flames * open;
    for (var i = 0; i < 4; i++) {
        let lantern = params.lanterns[i];
        if lantern.w <= 0.0 {
            break;
        }
        let there = (world_from_local * vec4(lantern.xyz, 1.0)).xyz;
        let way = there - at;
        let d2 = dot(way, way);
        let faces = 0.35 + 0.65 * max(dot(pbr.N, way * inverseSqrt(d2 + 0.01)), 0.0);
        light += pbr.material.base_color.rgb * vec3(1.5, 0.78, 0.30) * lantern.w * faces * step(0.0, there.y) / (0.6 + 0.10 * d2);
    }
    out.color = main_pass_post_lighting_processing(pbr, vec4(light, 1.0));
    return out;
}
