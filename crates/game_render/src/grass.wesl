// Grass blades around the camera. See grass.rs.
//
// Each vertex holds its place in the patch in UV and its offset from the
// blade's root in the position. The root is put on the terrain here, so one
// patch mesh serves the whole map.
import bevy_pbr::render::{
    mesh_functions,
    view_transformations::position_world_to_clip,
    forward_io::{FragmentOutput, Vertex, VertexOutput, decompress_vertex},
    pbr_fragment::pbr_input_from_standard_material,
    mesh_view_bindings::{globals, view},
};
import package::contact::crowded;
import package::matte_light::{matte_light_under, through_clouds};

/// Map width and depth, terrain cell size, distance at which the grass ends.
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> params: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var masks: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var masks_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var noise: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(104) var noise_sampler: sampler;
/// Per terrain corner: height and how much grass grows there.
@group(constants::MATERIAL_BIND_GROUP) @binding(105) var corners: texture_2d<f32>;
/// R: how trampled the ground is, G: blood.
@group(constants::MATERIAL_BIND_GROUP) @binding(106) var wear_map: texture_2d<f32>;
/// Footpaths, gullies, rock and how dry the grass is. See ground.wesl.
@group(constants::MATERIAL_BIND_GROUP) @binding(107) var lie_map: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(108) var<uniform> green_tint: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(109) var<uniform> straw_tint: vec4<f32>;
/// Snow, fallen leaves, rice from green over ripe to stubble, and the share
/// of the blades that the player's settings leave.
@group(constants::MATERIAL_BIND_GROUP) @binding(110) var<uniform> season: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(111) var contact_map: texture_2d<f32>;
/// Share of the tufts that the player's settings leave, and where the last ends.
@group(constants::MATERIAL_BIND_GROUP) @binding(112) var<uniform> tufts: vec4<f32>;

// As in ground.wesl: the distance between rows of rice, and a plot's size.
const ROW = 0.8975979;
const PLOT = vec2(24.0, 15.0);

fn hash(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2(12.9898, 78.233))) * 43758.547);
}

/// Height and growth, matching the two triangles of each terrain cell.
fn ground_at(p: vec2<f32>) -> vec2<f32> {
    let q = clamp(p / params.z, vec2(0.0), vec2<f32>(textureDimensions(corners)) - 1.001);
    let c = vec2<i32>(q);
    let f = q - floor(q);
    let a = textureLoad(corners, c, 0).rg;
    let d = textureLoad(corners, c + vec2(1, 1), 0).rg;
    if f.x > f.y {
        let b = textureLoad(corners, c + vec2(1, 0), 0).rg;
        return a + (b - a) * f.x + (d - b) * f.y;
    }
    let e = textureLoad(corners, c + vec2(0, 1), 0).rg;
    return a + (d - e) * f.x + (e - a) * f.y;
}

/// Share of the blades that stand `d` metres away. Every tenth carries on
/// until the tufts have taken over. As in grass.rs.
fn standing(d: f32) -> f32 {
    return max(1.0 - smoothstep(7.0, 31.0, d), 0.10 * (1.0 - smoothstep(params.w * 0.62, params.w, d)));
}

/// The same for tufts.
fn tufts_standing(d: f32) -> f32 {
    return 1.0 - smoothstep(tufts.y * 0.467, tufts.y, d);
}

@vertex
fn vertex(packed: Vertex) -> VertexOutput {
    let i = packed.instance_index;
    let v = decompress_vertex(packed, i);
    let patch_at = mesh_functions::get_world_from_local(i)[3].xyz;
    var root = vec2(patch_at.x + v.uv.x, patch_at.z + v.uv.y);
    // Whole tufts, further off than the blades. See MIDDLE_MARK in grass.rs.
    let middle = patch_at.y > 0.5;
    var none: VertexOutput;
    none.position = vec4(0.0, 0.0, -1.0, 1.0);
    let roll = v.color.r;
    // Most are out of reach already on the map, where they are no further than
    // in space. They end here, before any texture is read. The metre is for
    // rice, which moves.
    let on_map = max(distance(view.world_position.xz, root) - 1.0, 0.0);
    let share = select(season.w, tufts.x, middle);
    if select(standing(on_map), tufts_standing(on_map), middle) * share <= roll * 0.95 {
        return none;
    }
    // In paddies the blades are rice, planted in the rows that ground.wesl paints.
    let rice = !middle && textureSampleLevel(masks, masks_sampler, vec2(root.x, -root.y) / params.xy, 0.0).a > 0.55;
    if rice {
        let row = (floor(root.x / ROW) + 0.25) * ROW;
        root.x = row + (root.x - row - 0.25 * ROW) * 0.28;
    }
    let p = vec2(root.x, -root.y);
    let ground = ground_at(p);
    let chance = hash(floor(p * 50.0));

    // Thinner with distance; none in water and beyond the map.
    let d = distance(view.world_position.xyz, vec3(root.x, ground.x, root.y));
    var thinned = standing(d);
    if middle {
        // None among the blades.
        thinned = smoothstep(22.0, 42.0, d) * tufts_standing(d);
    }
    let far = thinned * share;
    let edge = min(min(p.x, p.y), min(params.x - p.x, params.y - p.y));
    if far * ground.y <= roll * 0.95 || edge < 0.0 {
        return none;
    }

    // The same mottling as the ground's, so that patches of dry and lush grass
    // carry on into the blades.
    let mid = textureSampleLevel(noise, noise_sampler, vec2(0.80 * p.x - 0.60 * p.y, 0.60 * p.x + 0.80 * p.y) / 43.0, 1.0);
    let broad = textureSampleLevel(noise, noise_sampler, vec2(0.45 * p.x + 0.89 * p.y, 0.45 * p.y - 0.89 * p.x) / 290.0, 0.0).a;
    let m = textureSampleLevel(masks, masks_sampler, p / params.xy, 0.0);
    let lie = textureSampleLevel(lie_map, masks_sampler, p / params.xy, 0.0);
    let sun = lie.a - 0.5 + green_tint.w * 0.25;
    let dry = smoothstep(0.46, 0.74, broad * 0.35 + mid.a * 0.40 + 0.125 + sun * 0.75);
    let lush = smoothstep(0.55, 0.20, broad * 0.3 + mid.a * 0.5 + 0.10 + sun * 0.6);
    let worn = smoothstep(0.60, 0.72, mid.r * 0.35 + mid.a * 0.25 + broad * 0.4);

    // Thinner on worn earth and under trees; none on roads and paddies.
    var amount = far * ground.y * (1.0 - 0.85 * worn) * (1.0 - smoothstep(0.25, 0.6, m.g) * 0.85);
    amount *= (1.0 - smoothstep(0.38, 0.50, m.r + (mid.r - 0.5) * 0.12 + (mid.a - 0.5) * 0.14));
    amount *= 1.0 - smoothstep(0.35, 0.75, lie.b + (mid.r - 0.5) * 0.4);
    amount *= smoothstep(0.10, 0.30, lie.r + (mid.r - 0.5) * 0.12);
    if rice {
        let plot = p / PLOT;
        let from_line = (0.5 - abs(fract(plot) - 0.5)) * PLOT;
        let growth = 0.25 + 0.6 * hash(floor(plot));
        amount = far * mix(0.55, 1.0, smoothstep(0.25, 0.6, growth)) * step(1.0, min(from_line.x, from_line.y)) * (1.0 - smoothstep(0.36, 0.44, m.r));
    } else {
        amount *= 1.0 - smoothstep(0.35, 0.45, m.a);
    }
    if middle {
        // They stand together, where the ground is not dry.
        amount *= 0.25 + 0.75 * smoothstep(0.38, 0.62, mid.r + 0.3 * (chance - 0.5));
    }
    let wear = textureSampleLevel(wear_map, masks_sampler, p / params.xy, 0.0).rg;
    amount *= 1.0 - 0.80 * smoothstep(0.15, 0.85, wear.r);
    // Only the longest stick out of the snow.
    amount *= 1.0 - 0.72 * season.x;
    // Blades shrink away rather than pop.
    let grown = smoothstep(0.0, 0.25, amount - roll * 0.95);
    if grown <= 0.0 {
        return none;
    }

    let tip = v.color.a;
    var height = (0.55 + 0.95 * mid.a + 0.35 * chance) * mix(1.0, 0.8, dry);
    // What a tuft is. The same mesh lies everywhere, so the patch has a say.
    let kind = fract(v.color.g + hash(patch_at.xz * 0.173));
    // Clumps of long dead grass stand together, weeds with broad leaves in
    // the damp.
    let clump = select(0.0, 1.0, !rice && kind > 1.0 - select(1.0, 0.5, middle) * (0.05 + 0.30 * smoothstep(0.50, 0.72, mid.r * 0.5 + dry * 0.5)));
    let weed = select(0.0, 1.0, !rice && kind < 0.035 + 0.11 * lush);
    height *= 1.0 + select(1.05, 0.55, middle) * clump - 0.30 * weed;
    if rice {
        height = (0.8 + 1.1 * hash(floor(p / PLOT)) + 0.3 * chance) * (1.0 - 0.65 * smoothstep(1.0, 2.0, season.z));
    }
    // Trodden grass lies flat.
    let flat = smoothstep(0.02, 0.45, wear.r);
    var offset = v.position * vec3(1.0 + 0.9 * flat, height * (1.0 - 0.72 * flat), 1.0 + 0.9 * flat) * grown;
    // The few that are left further off are wider, to cover the same ground.
    var broader = 1.0 + 1.6 * (1.0 - thinned) + 1.7 * smoothstep(22.0, 40.0, d);
    var taller = 1.0 + 0.30 * smoothstep(22.0, 40.0, d);
    if middle {
        broader = 1.0 + 0.8 * smoothstep(60.0, 150.0, d) + 0.7 * smoothstep(150.0, 260.0, d);
        taller = 1.0;
    }
    offset *= vec3(broader, taller, broader);
    if rice {
        offset *= vec3(2.6, 1.0, 2.6);
    }
    let wide = 1.0 + select(1.7, 0.25, middle) * weed + 0.25 * clump;
    offset *= vec3(wide, 1.0, wide);
    let gust = sin(globals.time * 1.7 + p.x * 0.35 + p.y * 0.22) * 0.6 + sin(globals.time * 3.9 + chance * 6.3) * 0.4;
    offset += vec3(0.045, 0.0, 0.03) * (gust + 0.6) * tip * tip * height;

    var out: VertexOutput;
    out.world_position = vec4(root.x + offset.x, ground.x + offset.y - 0.01, root.y + offset.z, 1.0);
    out.position = position_world_to_clip(out.world_position.xyz);
    // Lit like the ground it stands on, or every blade would flicker.
    out.world_normal = normalize(vec3(v.normal.x * 0.35, 1.0, v.normal.z * 0.35));
    let green = mix(vec3(0.120, 0.150, 0.044), vec3(0.080, 0.122, 0.034), 0.7 * lush);
    let straw = vec3(0.250, 0.205, 0.090);
    var color = mix(green * green_tint.rgb, straw * straw_tint.rgb, clamp(dry * 0.75 + (chance - 0.75) * 1.2, 0.0, 1.0));
    color = mix(color, vec3(0.300, 0.245, 0.120) * straw_tint.rgb * (0.8 + 0.4 * chance), 0.80 * clump);
    color = mix(color, vec3(0.062, 0.115, 0.030) * green_tint.rgb, 0.85 * weed);
    if rice {
        color = mix(vec3(0.125, 0.215, 0.045), vec3(0.330, 0.235, 0.070), min(season.z, 1.0));
    }
    color = mix(color, vec3(0.080, 0.011, 0.007), 0.75 * smoothstep(0.25, 0.65, wear.g + (chance - 0.5) * 0.3));
    color *= 1.0 - 0.78 * crowded(contact_map, noise_sampler, out.world_position.xyz);
    // Little light gets down to the roots, less the thicker it grows. Further
    // off the dark would only make the meadow look dirty.
    let deep = mix(0.55, 0.20, clamp(amount * 1.4, 0.0, 1.0) * (1.0 - smoothstep(14.0, 38.0, d)));
    out.color = vec4(color * mix(deep, 1.38, pow(tip, 0.8)) * (0.72 + 0.56 * hash(floor(p * 31.0))), through_clouds(out.world_position.xyz));
@if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = i;
    return out;
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var out: FragmentOutput;
    // Clouds are far larger than a blade, so its corners will do.
    var pbr = pbr_input_from_standard_material(in, is_front);
    pbr.material.base_color.a = 1.0;
    out.color = matte_light_under(pbr, in.color.a);
    return out;
}
