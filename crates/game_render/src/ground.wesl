// Paints the battlefield ground. See ground.rs for the inputs.
import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
};

// The sky's diffuse light. Bevy declares these same bindings, but only under
// ENVIRONMENT_MAP, which ground.rs turns off.
@if(GROUND_SKY_LIGHT)
import bevy_pbr::render::mesh_view_bindings::{light_probes, view};
@if(GROUND_SKY_LIGHT)
@group(1) @binding(0) var sky_diffuse: texture_cube<f32>;
@if(GROUND_SKY_LIGHT)
@group(1) @binding(2) var sky_sampler: sampler;

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> params: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var masks: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var masks_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var noise: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(104) var noise_sampler: sampler;

// Linear colours.
const STRAW = vec3(0.34, 0.29, 0.10);
const EARTH = vec3(0.17, 0.115, 0.050);
const ROAD = vec3(0.36, 0.26, 0.155);
const STONE = vec3(0.27, 0.25, 0.21);
const LITTER = vec3(0.095, 0.098, 0.038);
const MUD = vec3(0.105, 0.075, 0.042);
const RICE = vec3(0.13, 0.27, 0.045);
const PADDY_WATER = vec3(0.045, 0.060, 0.050);

// Size of one paddy plot in metres.
const PLOT = vec2(24.0, 15.0);

fn hash(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2(12.9898, 78.233))) * 43758.547);
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr = pbr_input_from_standard_material(in, is_front);
    // Map coordinates in metres: x east, y north.
    let p = vec2(in.world_position.x, -in.world_position.z);

    // Three scales, rotated against each other so that no tiling shows.
    var fine = textureSample(noise, noise_sampler, vec2(0.93 * p.x + 0.37 * p.y, 0.93 * p.y - 0.37 * p.x) / 7.0);
    // Metres per pixel. Far off, the smallest tile would line up into streaks.
    let texel = fwidth(p.x) + fwidth(p.y);
    fine = mix(fine, vec4(0.5), smoothstep(0.12, 0.8, texel));
    let mid = textureSample(noise, noise_sampler, vec2(0.80 * p.x - 0.60 * p.y, 0.60 * p.x + 0.80 * p.y) / 43.0);
    let broad = textureSample(noise, noise_sampler, vec2(0.45 * p.x + 0.89 * p.y, 0.45 * p.y - 0.89 * p.x) / 290.0).a;

    // Masks end at the map edge; fade them over the land outside it.
    let outside = length(max(max(-p, p - params.xy), vec2(0.0)));
    let inside = 1.0 - smoothstep(0.0, 25.0, outside);
    let m = textureSample(masks, masks_sampler, p / params.xy);
    // Metres inside the edge; noise roughens the outline.
    let ragged = (mid.r - 0.5) * 1.4 + (fine.r - 0.5) * 0.5;
    let road_in = (m.r - 0.5) * 16.0 + ragged - outside * 0.2;
    let river_in = (in.color.a - 0.5) * 32.0;
    let blotch = (mid.a - 0.5) * 0.45 + (fine.r - 0.5) * 0.15;

    // Grass: the vertex colour carries the large-scale tint.
    let grass = pbr.material.base_color.rgb;
    var color = grass * (0.62 + 0.55 * fine.r) * (0.84 + 0.32 * mid.r);
    color = mix(color, STRAW * (0.7 + 0.5 * fine.r), 0.55 * smoothstep(0.50, 0.85, broad * 0.6 + mid.a * 0.4));
    color = mix(color, color * vec3(0.62, 0.80, 0.70), 0.7 * smoothstep(0.55, 0.20, broad * 0.5 + mid.a * 0.5));
    var roughness = 0.95;
    var bump = 0.9;

    // Bare earth: worn spots, more of it where the slope is steep.
    let up = normalize(in.world_normal).y;
    let steep = smoothstep(0.955, 0.89, up);
    let worn = smoothstep(0.65, 0.77, mid.r * 0.35 + mid.a * 0.25 + broad * 0.4 + steep * 0.22 + (fine.r - 0.5) * 0.12);
    color = mix(color, EARTH * (0.75 + 0.6 * fine.r), 0.8 * worn);

    // Rough ground: earth, scrub and stones.
    let rough = smoothstep(0.42, 0.58, m.b + blotch) * inside;
    let scrub = mix(EARTH * (0.8 + 0.6 * mid.r), grass * 0.62, smoothstep(0.42, 0.62, mid.a + (fine.a - 0.5) * 0.5));
    let stones = smoothstep(0.66, 0.74, fine.r + (mid.r - 0.5) * 0.3);
    color = mix(color, mix(scrub * (0.7 + 0.5 * fine.r), STONE, stones), rough);
    bump = mix(bump, 1.7, rough);

    // Forest floor: leaf litter and moss.
    let forest = smoothstep(0.30, 0.62, m.g + blotch) * inside;
    let floor_color = mix(LITTER, vec3(0.155, 0.098, 0.046), smoothstep(0.4, 0.7, mid.r)) * (0.6 + 0.8 * fine.r);
    color = mix(color, floor_color, 0.9 * forest);

    // Paddies: plots between earth banks, some flooded, some green with rice.
    let paddy = smoothstep(0.47, 0.53, m.a + (fine.r - 0.5) * 0.05) * inside;
    if paddy > 0.0 {
        let plot = p / PLOT;
        let from_line = (0.5 - abs(fract(plot) - 0.5)) * PLOT;
        let bank_in = 0.75 + (fine.r - 0.5) * 0.35 - min(from_line.x, from_line.y);
        let blur = max(texel, 0.1);
        let bank = smoothstep(-blur, blur, bank_in);
        let growth = 0.25 + 0.6 * hash(floor(plot));
        // Seedling rows, blended to their average once they get too small to see.
        let rows = smoothstep(0.25, 0.75, 0.5 + 0.5 * sin(p.x * 7.0));
        let seen = 1.0 - smoothstep(0.10, 0.45, texel);
        let rice = growth * mix(1.0, 0.45 + 1.1 * rows * (0.6 + 0.8 * fine.r), seen);
        let field = mix(PADDY_WATER, RICE * (0.75 + 0.5 * mid.r), clamp(rice, 0.0, 1.0));
        let bank_color = mix(EARTH, grass * 0.8, 0.55) * (0.7 + 0.6 * fine.r);
        color = mix(color, mix(field, bank_color, bank), paddy);
        let open_water = (1.0 - bank) * (1.0 - clamp(rice, 0.0, 1.0)) * paddy;
        roughness = mix(roughness, 0.22, open_water);
        bump *= 1.0 - open_water * 0.95;
    }

    // Road: packed earth, two wheel ruts, a grassier crown and a worn verge.
    let verge = smoothstep(-1.6, 0.3, road_in);
    let road = smoothstep(-0.25, 0.35, road_in);
    let rut = smoothstep(0.6, 0.15, abs(road_in - ragged * 0.6 - 2.0));
    var track = ROAD * (0.72 + 0.42 * fine.r) * (0.85 + 0.3 * mid.a);
    track *= 1.0 - 0.42 * rut;
    track = mix(track, color, 0.35 * smoothstep(2.8, 3.6, road_in) * smoothstep(0.4, 0.6, mid.r));
    color = mix(color, mix(color, EARTH, 0.5), verge);
    color = mix(color, track, road);
    roughness = mix(roughness, 0.9, road);
    bump = mix(bump, 0.6, road);

    // River bed and the damp bank beside it.
    let bed = smoothstep(-5.0, -1.5, river_in + ragged) * inside;
    color = mix(color, mix(MUD, STONE * 0.7, stones * 0.8) * (0.7 + 0.6 * fine.r), bed);
    roughness = mix(roughness, 0.6, bed);

    // Rain darkens the ground, and leaves puddles where a road dips.
    let wet = params.z;
    let puddle = wet * road * smoothstep(0.48, 0.38, mid.r * 0.6 + mid.a * 0.4 - rut * 0.10);
    color *= 1.0 - 0.32 * wet - 0.25 * puddle;
    roughness = mix(roughness * (1.0 - 0.25 * wet), 0.08, puddle);
    bump *= 1.0 - puddle;

    pbr.material.base_color = vec4(color, 1.0);
    pbr.material.perceptual_roughness = roughness;
    // The noise holds map-space slopes; north is -Z in the world.
    let slope = ((fine.gb - 0.5) * 1.6 + (mid.gb - 0.5) * 0.9) * bump;
    pbr.N = normalize(pbr.N + vec3(-slope.x, 0.0, slope.y));

    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr);
@if(GROUND_SKY_LIGHT)
    if light_probes.view_cubemap_index >= 0 {
        // Cube maps are left-handed.
        let sky = textureSampleLevel(sky_diffuse, sky_sampler, pbr.N * vec3(1.0, 1.0, -1.0), 0.0).rgb;
        let light = sky * light_probes.intensity_for_view * view.exposure;
        out.color = vec4(out.color.rgb + color * light * pbr.diffuse_occlusion, out.color.a);
    }
    out.color = main_pass_post_lighting_processing(pbr, out.color);
    return out;
}
