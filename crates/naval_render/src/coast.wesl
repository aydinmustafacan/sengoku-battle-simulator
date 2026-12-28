// Islands and coasts: wet rock and sand at the water, then grass, and the floor
// of the woods. See coast.rs for the inputs.
import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    mesh_view_bindings::view,
    pbr_fragment::pbr_input_from_standard_material,
};
import game_render::matte_light::matte_light;

struct Coast {
    /// In w: how much snow lies, and how wet it is.
    grass: vec4<f32>,
    rock: vec4<f32>,
    canopy: vec4<f32>,
    haze: vec4<f32>,
}
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> coast: Coast;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var layers: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var layer_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var noise: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(104) var noise_sampler: sampler;

// As in tools/textures/build_ground.py.
const GRASS = 0;
const EARTH = 2;
const LITTER = 4;
const STONES = 5;

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    let at = in.world_position.xyz;
    let p = vec2(at.x, -at.z);
    let n = normalize(in.world_normal);
    let far = distance(at, view.world_position.xyz);
    // Rock faces are seen from the side, so theirs is laid on from there.
    let wall = vec2(at.x * 0.7 + at.z * 0.7, at.y * 1.6);
    let wide = textureSample(noise, noise_sampler, p / 53.0);
    let fine = textureSample(noise, noise_sampler, p / 7.0);
    let grass = textureSample(layers, layer_sampler, p / 7.0, GRASS);
    let litter = textureSample(layers, layer_sampler, p / 6.0, LITTER);
    let sand = textureSample(layers, layer_sampler, p / 5.0, EARTH);
    let stones = textureSample(layers, layer_sampler, p / 8.0, STONES);
    // Two sizes of it, or its pattern would show on every far slope.
    let near_cliff = textureSample(layers, layer_sampler, wall / 9.0, STONES);
    let far_cliff = textureSample(layers, layer_sampler, wall.yx / 41.0, STONES);
    let cliff = mix(near_cliff, far_cliff, 0.35 + 0.45 * smoothstep(120.0, 500.0, far));

    let h = at.y + (wide.a - 0.5) * 2.2;
    let steep = 1.0 - n.y + (fine.r - 0.5) * 0.10;
    var color = mix(grass.rgb * coast.grass.rgb, litter.rgb, 0.65 * smoothstep(5.0, 14.0, h + 6.0 * (wide.r - 0.5)));
    color *= 0.80 + 0.45 * wide.a;
    // The beach.
    let beach = smoothstep(3.4, 1.7, h + (sand.a - 0.5));
    let sandy = vec3(dot(sand.rgb, vec3(0.4, 0.5, 0.1))) * vec3(1.75, 1.55, 1.20);
    color = mix(color, mix(sandy, stones.rgb * coast.rock.rgb, smoothstep(0.45, 0.62, wide.r)), beach);
    // Bare rock where it is steep.
    let rock = smoothstep(0.16, 0.34, steep + (cliff.a - 0.5) * 0.16);
    color = mix(color, cliff.rgb * coast.rock.rgb * (0.75 + 0.5 * fine.r), rock);
    // From afar only the crowns of its trees are seen.
    let woods = smoothstep(700.0, 2200.0, far) * smoothstep(3.0, 12.0, h);
    let crowns = textureSample(noise, noise_sampler, p / 330.0);
    let folds = textureSample(noise, noise_sampler, p / 1400.0);
    let rocky = smoothstep(0.55, 0.75, folds.r + 0.4 * (crowns.a - 0.5)) * smoothstep(60.0, 260.0, h);
    let afar = mix(coast.canopy.rgb * (0.45 + 1.1 * crowns.a), cliff.rgb * coast.rock.rgb * 0.7, rocky);
    color = mix(color, afar, woods);
    // Snow, but not where the waves reach.
    let snow = coast.grass.w * smoothstep(0.45, 0.80, n.y + (fine.a - 0.5) * 0.3) * smoothstep(1.8, 3.2, h);
    color = mix(color, vec3(0.60, 0.64, 0.71), snow * 0.9);
    // Wet up to where the last waves came, with a line of weed.
    let wet = max(smoothstep(1.25, 0.35, at.y + (fine.r - 0.5) * 0.8), 0.6 * coast.rock.w);
    let weed = smoothstep(0.55, 0.1, abs(at.y - 0.25)) * rock;
    color = mix(color, vec3(0.035, 0.042, 0.018), weed * 0.6) * (1.0 - 0.52 * wet);

    var pbr = pbr_input_from_standard_material(in, is_front);
    pbr.N = n;
    pbr.material.base_color = vec4(color, 1.0);
    // Rough enough for the cheap light; see matte_light.
    pbr.material.perceptual_roughness = mix(0.95, 0.72, wet);
    var out: FragmentOutput;
    out.color = matte_light(pbr);
    // Sea air: ridge stands behind paler ridge.
    out.color = vec4(mix(out.color.rgb, coast.haze.rgb, 0.62 * smoothstep(900.0, 4600.0, far)), out.color.a);
    return out;
}
