// Paints the battlefield ground. See ground.rs for the inputs.
import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    mesh_view_bindings::{globals, view},
    pbr_fragment::pbr_input_from_standard_material,
};
import package::contact::crowded;
import package::matte_light::{matte_light, sky_light};
import package::valley::{Valley, in_valley};

struct Land {
    /// Map width and depth, wetness, unused.
    size: vec4<f32>,
    /// Colours relative to those of the materials, but for the last, which is
    /// that of distant woods. In w: how dry the grass is, how much snow lies,
    /// how many leaves have fallen, and rice from green over ripe to stubble.
    grass: vec4<f32>,
    straw: vec4<f32>,
    earth: vec4<f32>,
    rock: vec4<f32>,
    canopy: vec4<f32>,
    /// The sky at the horizon and overhead, as wet ground reflects it.
    skies: array<vec4<f32>, 2>,
    valley: Valley,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> land: Land;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var masks: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var masks_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var noise: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(104) var noise_sampler: sampler;

@group(constants::MATERIAL_BIND_GROUP) @binding(105) var layer_colors: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(106) var layer_normals: texture_2d_array<f32>;
/// R: how trampled the ground is, G: blood.
@group(constants::MATERIAL_BIND_GROUP) @binding(107) var wear_map: texture_2d<f32>;
/// Sharp at a grazing angle, which the noise, being smooth, can do without.
@group(constants::MATERIAL_BIND_GROUP) @binding(108) var layer_sampler: sampler;
/// R: distance to a footpath up to 4 m, G: gullies, B: bare rock, A: how dry
/// the grass is.
@group(constants::MATERIAL_BIND_GROUP) @binding(109) var lie_map: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(110) var contact_map: texture_2d<f32>;
/// RG: slope of the humps, B: their height, A: blotches. See `relief_image`.
@group(constants::MATERIAL_BIND_GROUP) @binding(111) var relief_map: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(112) var relief_sampler: sampler;
/// The land around. RG: slope, B: how far it stands out. See outland.rs.
@group(constants::MATERIAL_BIND_GROUP) @binding(113) var hills_map: texture_2d<f32>;
/// Crowns from above. R: height, GB: slope, A: a number for each tree.
@group(constants::MATERIAL_BIND_GROUP) @binding(114) var canopy_map: texture_2d<f32>;

// Layers of the scanned materials, in the order of tools/textures/build_ground.py.
const GRASS = 0;
const DRY_GRASS = 1;
const EARTH = 2;
const MUD = 3;
const LITTER = 4;
const STONES = 5;

// Linear colours.
const ROAD = vec3(1.24, 1.33, 1.42); // relative to EARTH
const RICE = vec3(0.115, 0.185, 0.042);
const RIPE_RICE = vec3(0.330, 0.225, 0.055);
const SNOW = vec3(0.60, 0.64, 0.71);
const PADDY_WATER = vec3(0.045, 0.060, 0.050);
// What `grass_color` in terrain_tex.rs gives for level ground.
const PLAIN_GRASS = vec3(0.147, 0.264, 0.064);

/// The steepest slope that the relief can hold. As in ground.rs.
const HUMP_SLOPE = 0.6;

/// Whether this is the land around the map, not the map.
@if(AROUND_MAP)
const AROUND = true;
@if(!AROUND_MAP)
const AROUND = false;

/// Metres of land around the map, and the steepest slope there. As in outland.rs.
const SURROUNDINGS = 5000.0;
const STEEPEST = 1.5;
/// Metres that the picture of the crowns spans.
const CANOPY = 270.0;

// Size of one paddy plot in metres.
const PLOT = vec2(24.0, 15.0);

fn hash(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2(12.9898, 78.233))) * 43758.547);
}

/// The ground so far, and what gets laid over it.
struct Ground {
    color: vec3<f32>,
    slope: vec2<f32>,
}

/// Map position with its screen derivatives: branches can't compute their own.
struct Place {
    p: vec2<f32>,
    dx: vec2<f32>,
    dy: vec2<f32>,
    /// Metres per pixel.
    texel: f32,
}

/// Colour and height of a layer whose image spans `size` metres.
fn layer_color(at: Place, layer: i32, size: f32) -> vec4<f32> {
    // A little finer than the graphics card would choose: it errs on the soft side.
    return textureSampleGrad(layer_colors, layer_sampler, at.p / size, layer, at.dx * 0.72 / size, at.dy * 0.72 / size);
}

/// Slope (east, north) of a layer; none once it is too fine to see.
fn layer_slope(at: Place, layer: i32, size: f32) -> vec2<f32> {
    if at.texel > 0.07 {
        return vec2(0.0);
    }
    let n = textureSampleGrad(layer_normals, layer_sampler, at.p / size, layer, at.dx / size, at.dy / size).rg * 2.0 - 1.0;
    return n * (1.0 - smoothstep(0.03, 0.07, at.texel));
}

/// Lays a material over the ground. It shows first where it stands highest,
/// so the edge follows its stones and tufts instead of fading.
fn cover(under: Ground, at: Place, layer: i32, size: f32, tint: vec3<f32>, amount: f32) -> Ground {
    if amount <= 0.003 {
        return under;
    }
    let c = layer_color(at, layer, size);
    // From afar its stones and tufts are too small to see, and only a slow
    // change from one to the other looks like ground.
    let soft = 0.42 * smoothstep(0.03, 0.30, at.texel);
    let k = smoothstep(0.2 - soft, 0.8 + soft, amount * 2.0 - 1.0 + mix(c.a, 0.5, soft));
    return Ground(mix(under.color, c.rgb * tint, k), mix(under.slope, layer_slope(at, layer, size), k));
}

/// One layer of fallen leaves: colour, and whether a leaf lies here. Every
/// cell of a grid may hold one.
fn leaves(p: vec2<f32>, cell: f32, share: f32, texel: f32) -> vec4<f32> {
    let q = p / cell;
    let id = floor(q);
    let own = vec4(hash(id), hash(id + 17.3), hash(id + 41.7), hash(id + 73.1));
    if own.x > share {
        return vec4(0.0);
    }
    let turn = own.y * 6.2831853;
    let c = vec2(cos(turn), sin(turn));
    var at = fract(q) - 0.5 - (own.zw - 0.5) * 0.30;
    at = vec2(at.x * c.x + at.y * c.y, at.y * c.x - at.x * c.y);
    // Maple stars and plain ovals.
    let around = atan2(at.y, at.x);
    let star = 0.25 + 0.10 * cos(around * 5.0);
    let r = length(at * select(vec2(1.0, 1.75), vec2(1.0), own.z > 0.45));
    let rim = select(0.31, star, own.z > 0.45);
    let blur = max(texel / cell, 0.03);
    let lies = smoothstep(rim + blur, rim - blur, r);
    // Rust, ochre and brown, a dark rib, one half in the light.
    var color = mix(vec3(0.180, 0.064, 0.028), vec3(0.245, 0.150, 0.052), own.w);
    color = mix(color, vec3(0.105, 0.062, 0.034), smoothstep(0.55, 0.75, own.y));
    color *= (0.75 + 0.5 * own.z) * select(0.82, 1.12, at.y > 0.0) * (1.0 - 0.30 * smoothstep(0.03, 0.0, abs(at.y)));
    return vec4(color, lies);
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
    var mid = textureSample(noise, noise_sampler, vec2(0.80 * p.x - 0.60 * p.y, 0.60 * p.x + 0.80 * p.y) / 43.0);
    // On the hills far around, the middle one repeats too often as well.
    mid = mix(mid, vec4(0.5), 0.85 * smoothstep(250.0, 700.0, length(max(max(-p, p - land.size.xy), vec2(0.0)))));
    let broad = textureSample(noise, noise_sampler, vec2(0.45 * p.x + 0.89 * p.y, 0.45 * p.y - 0.89 * p.x) / 290.0).a;

    // Masks end at the map edge; fade them over the land outside it.
    let outside = length(max(max(-p, p - land.size.xy), vec2(0.0)));
    let inside = 1.0 - smoothstep(0.0, 25.0, outside);
    let m = textureSample(masks, masks_sampler, p / land.size.xy);
    // Metres inside the edge; noise roughens the outline.
    let ragged = (mid.r - 0.5) * 1.4 + (fine.r - 0.5) * 0.5;
    let road_in = (m.r - 0.5) * 16.0 + ragged - outside * 0.2;
    let river_in = (in.color.a - 0.5) * 32.0;
    let lie = textureSample(lie_map, masks_sampler, clamp(p, vec2(0.0), land.size.xy) / land.size.xy);
    // Dry slopes against moist hollows, over a hundred metres and more.
    let hump = mix(vec4(0.5), textureSample(relief_map, relief_sampler, p / land.size.xy), inside);
    let sun = lie.a - 0.5 + land.grass.w * 0.25 + 0.30 * (hump.b - 0.5);
    let blotch = (mid.a - 0.5) * 0.45 + (fine.r - 0.5) * 0.15;

    let at = Place(p, dpdx(p), dpdy(p), texel);

    // What lies over the meadow. Where that hides all of it, the meadow isn't
    // painted: it takes half of the time that the ground does.
    let forest = smoothstep(0.30, 0.62, m.g + blotch) * inside;
    let bank_at = river_in + ragged * 1.6 + (mid.a - 0.5) * 5.0;
    let bed = smoothstep(-7.5, -2.0, bank_at) * inside;
    // Beyond the map the hills are wooded, more so the higher they rise. How
    // much so is in the mesh, since the trees themselves stand there too; see
    // `Outland`.
    var woods = 0.0;
    if AROUND {
        woods = step(60.0, outside) * smoothstep(0.30, 0.80, in.color.a / 0.3 + (mid.r - 0.5) * 0.35 + (broad - 0.5) * 0.2);
    }
    let hidden = max(forest, bed) > 0.999 || (woods > 0.999 && texel > 0.12);

    let turned = Place(vec2(0.86 * p.x - 0.51 * p.y, 0.51 * p.x + 0.86 * p.y), vec2(0.86 * at.dx.x - 0.51 * at.dx.y, 0.51 * at.dx.x + 0.86 * at.dx.y), vec2(0.86 * at.dy.x - 0.51 * at.dy.y, 0.51 * at.dy.x + 0.86 * at.dy.y), texel);
    let clumps = (hump.a - 0.5) * 0.30 + (fine.r - 0.5) * 0.16;
    let gust = textureSample(noise, noise_sampler, (p - globals.time * vec2(5.0, 3.1)) / vec2(150.0, 95.0)).a;
    let gully = lie.g * inside;
    let bare = lie.b * inside;
    let rocky = smoothstep(0.30, 0.74, bare * 0.85 + (mid.a - 0.5) * 0.85 + (mid.r - 0.5) * 0.45 + (fine.r - 0.5) * 0.15) * smoothstep(0.02, 0.2, bare);
    var g = Ground(vec3(0.0), vec2(0.0));
    var grass = vec3(0.0);
    // How high the stalks stand here.
    var stalks = 0.5;
    var roughness = 0.95;
    if !hidden {
        // Grass: the vertex colour carries the large-scale tint. A second, larger
        // copy takes over in the distance, where the first one's repeats would show.
        let tint = in.color.rgb / PLAIN_GRASS * land.grass.rgb;
        var blade = layer_color(turned, GRASS, 13.0).rgb;
        if texel < 0.12 {
            let near = layer_color(at, GRASS, 2.6);
            stalks = near.a;
            blade = mix(near.rgb, blade, 0.12 + 0.88 * smoothstep(0.02, 0.12, texel));
            // What lies deep between the stalks is dark.
            blade *= mix(1.0, 0.55 + 0.90 * near.a, 1.0 - smoothstep(0.02, 0.10, texel));
        }
        g = Ground(blade * tint * (0.72 + 0.56 * mid.r), layer_slope(at, GRASS, 2.6) * 0.9);
        let dry = 0.88 * smoothstep(0.46, 0.74, broad * 0.35 + mid.a * 0.40 + 0.125 + sun * 0.75);
        g = cover(g, at, DRY_GRASS, 3.1, 0.92 * land.straw.rgb, dry);
        let lush = smoothstep(0.55, 0.20, broad * 0.3 + mid.a * 0.5 + 0.10 + sun * 0.6);
        g.color = mix(g.color, g.color * vec3(0.62, 0.78, 0.66), 0.7 * lush);
        // Tufts, which stay in sight long after single blades are too small. Tops
        // are pale and dry, and hollows are dark.
        let tufts = 1.0 - smoothstep(0.25, 1.1, texel);
        g.color *= 1.0 + tufts * 0.60 * (fine.r - 0.5) + 0.90 * (hump.b - 0.5);
        // Gusts run over the grass and show its paler underside, most when looking along it.
        let along = 1.0 - pbr.V.y;
        g.color *= 1.0 + smoothstep(0.52, 0.74, gust) * along * along * vec3(0.30, 0.27, 0.24);
        grass = g.color;
        // The blades in grass.wesl shade the soil they stand on.
        g.color *= 1.0 - 0.25 * inside * (1.0 - smoothstep(8.0, 34.0, distance(view.world_position.xyz, in.world_position.xyz)));

        // Bare earth: worn spots, more of it where the slope is steep.
        let up = normalize(in.world_normal).y;
        let steep = smoothstep(0.965, 0.90, up) * inside;
        // Grass gets short and yellow before it gives way, and some of it holds out
        // in clumps.
        let wear_out = mid.r * 0.35 + mid.a * 0.25 + broad * 0.4 + steep * 0.22;
        let thin = smoothstep(0.50, 0.72, wear_out + 0.5 * clumps);
        g.color = mix(g.color, mix(g.color, land.straw.rgb * vec3(0.235, 0.200, 0.092), 0.62) * vec3(1.02, 0.98, 0.94), 0.75 * thin);
        let worn = smoothstep(0.58, 0.88, wear_out + clumps);
        g = cover(g, at, EARTH, 2.8, 0.88 * land.earth.rgb, 0.80 * worn);

        // Watercourses: rank grass on their banks, washed earth and stones in them.
        if gully > 0.02 {
            g.color *= 1.0 - 0.30 * smoothstep(0.05, 0.5, gully);
            g = cover(g, at, EARTH, 2.8, 0.72 * land.earth.rgb, 0.9 * smoothstep(0.42, 0.85, gully + (mid.r - 0.5) * 0.5));
            g = cover(g, at, STONES, 2.6, 0.80 * land.rock.rgb, 0.8 * smoothstep(0.62, 1.0, gully + (mid.a - 0.5) * 0.6));
        }

        // Steep slopes shed their soil: scree, and ledges of rock in it. The same
        // stones at two sizes don't look like a pattern.
        if rocky > 0.0 {
            g = cover(g, at, EARTH, 3.3, 0.88 * land.earth.rgb, 0.9 * rocky);
            g = cover(g, turned, STONES, 9.0, land.rock.rgb * vec3(0.98, 0.90, 0.78) * (0.62 + 0.5 * mid.r), rocky * smoothstep(0.55, 0.85, mid.a + 0.45 * bare));
            g = cover(g, at, STONES, 3.1, land.rock.rgb * 0.95, 0.55 * rocky * smoothstep(0.62, 0.42, mid.r));
            // Ledges run across the slope, one above the other.
            let ledge = fract(in.world_position.y * 0.55 + (mid.r - 0.5) * 1.6);
            g.color *= 1.0 - 0.42 * smoothstep(0.55, 0.95, bare) * smoothstep(0.30, 0.0, ledge) * (1.0 - smoothstep(0.3, 1.2, texel));
        }

        // Rough ground: earth and scrub full of stones.
        let rough = smoothstep(0.42, 0.58, m.b + blotch) * inside;
        let scrub = smoothstep(0.42, 0.62, mid.a + (fine.a - 0.5) * 0.5);
        g = cover(g, at, STONES, 4.0, land.rock.rgb * (0.75 + 0.5 * mid.r), rough * (1.0 - 0.55 * scrub));
    }

    // Forest floor: leaf litter and moss.
    g = cover(g, at, LITTER, 3.4, mix(vec3(0.50, 0.56, 0.52), vec3(0.80, 0.76, 0.70), smoothstep(0.4, 0.7, mid.r)), forest);

    // Leaves of the woods' own trees, and what the wind took further.
    if land.earth.w > 0.0 {
        let drift = (fine.r - 0.5) * 0.9 + (mid.r - 0.5) * 0.8;
        let fallen = land.earth.w * smoothstep(0.30, 0.95, drift + 0.55 * smoothstep(0.05, 0.6, m.g + blotch) * inside + 0.14);
        // Single leaves up close; from afar what they add up to.
        let single = 1.0 - smoothstep(0.015, 0.060, texel);
        let dead = mix(vec3(0.128, 0.074, 0.038), vec3(0.160, 0.110, 0.052), smoothstep(0.35, 0.65, fine.a));
        g.color = mix(g.color, dead * (0.55 + 0.9 * fine.r), 0.50 * fallen * (1.0 - 0.75 * single));
        if single > 0.0 && fallen > 0.01 {
            for (var k = 0; k < 3; k++) {
                let turn = 0.4 + 1.1 * f32(k);
                let q = vec2(p.x * cos(turn) - p.y * sin(turn), p.x * sin(turn) + p.y * cos(turn));
                let leaf = leaves(q + 3.7 * f32(k), 0.150 - 0.022 * f32(k), 0.85 * fallen, texel);
                g.color = mix(g.color, leaf.rgb, leaf.a * single);
            }
        }
    }

    // Footpaths: a tread of bare earth between worn grass.
    let from_path = lie.r * 4.0 + (mid.r - 0.5) * 0.9 + (fine.r - 0.5) * 0.5;
    // In places they are nearly grown over.
    let used = 0.60 + 0.40 * smoothstep(0.30, 0.62, mid.a * 0.6 + broad * 0.4);
    let path = smoothstep(2.7, 0.7, from_path) * inside * used;
    if path > 0.0 {
        g.color = mix(g.color, g.color * vec3(0.95, 0.86, 0.70), path);
        let tread = smoothstep(1.8, 0.4, from_path) * inside * used;
        g.color = mix(g.color, g.color * vec3(1.05, 0.90, 0.68), 0.6 * tread);
        g = cover(g, at, EARTH, 2.8, vec3(0.90, 0.95, 0.98) * land.earth.rgb, 0.80 * tread);
    }

    // Thousands of feet tread the grass into earth, or into mud when it rains.
    let wear = textureSample(wear_map, masks_sampler, p / land.size.xy).rg * step(outside, 0.0);
    let trodden = clamp(wear.r * 1.35 * (0.55 + 0.9 * mid.r) + (fine.r - 0.5) * 0.4 * smoothstep(0.0, 0.2, wear.r), 0.0, 1.0);
    if trodden > 0.0 {
        g.color = mix(g.color, g.color * vec3(0.80, 0.72, 0.60), smoothstep(0.0, 0.3, trodden));
        g = cover(g, at, EARTH, 2.8, 0.80 * land.earth.rgb, 0.80 * trodden);
        g = cover(g, at, MUD, 2.4, vec3(0.95), (0.25 + 0.65 * land.size.z) * smoothstep(0.35, 1.0, trodden));
    }

    // Snow doesn't lie as deep under trees.
    var sheltered = 0.45 * forest;
    var crowns = vec2(0.0);
    if AROUND && outside > 150.0 {
        let around = textureSampleLevel(hills_map, masks_sampler, (p + SURROUNDINGS) / (land.size.xy + 2.0 * SURROUNDINGS), 0.0);
        let lean = (around.rg * 2.0 - 1.0) * STEEPEST;
        pbr.N = normalize(mix(pbr.N, normalize(vec3(-lean.x, 1.0, lean.y)), smoothstep(150.0, 400.0, outside)));
        // Valleys see less of the sky than ridges.
        let open = clamp((around.b - 0.5) * 2.0, -1.0, 1.0);
        pbr.diffuse_occlusion *= 1.0 + 0.65 * open;
        if woods > 0.0 {
            // Two pictures of crowns, turned against each other, in patches.
            let one = textureSampleGrad(canopy_map, noise_sampler, p / CANOPY, 0.5 * at.dx / CANOPY, 0.5 * at.dy / CANOPY);
            let other = textureSampleGrad(canopy_map, noise_sampler, turned.p / (1.27 * CANOPY), 0.5 * turned.dx / (1.27 * CANOPY), 0.5 * turned.dy / (1.27 * CANOPY));
            let patchy = smoothstep(0.42, 0.58, broad);
            let wood = mix(one, other, patchy);
            let steps = mix(one.gb, vec2(0.86 * other.g + 0.51 * other.b, -0.51 * other.g + 0.86 * other.b) + vec2(-0.185, 0.325), patchy);
            crowns = (steps - 0.5) * 2.4 * woods;
            // Cedars in the damp valleys, broad-leaved trees and pines above.
            let stand = textureSampleLevel(noise, noise_sampler, p / 1100.0, 0.0).a;
            let leafy = smoothstep(0.38, 0.62, stand + 0.35 * open + 0.25 * (wood.a - 0.5));
            let kind = mix(vec3(0.72, 0.84, 0.90), vec3(1.40, 1.22, 0.90), leafy);
            g.color = mix(g.color, land.canopy.rgb * kind * (0.10 + 1.55 * wood.r) * (0.65 + 0.7 * wood.a), woods);
            // Snow lies on the crowns, and between them it is dark.
            sheltered = woods * (0.85 - 0.8 * wood.r);
        }
    }
    var color = g.color;
    var slope = g.slope;

    // Paddies: plots between earth banks, some flooded, some green with rice.
    let paddy = smoothstep(0.47, 0.53, m.a + (fine.r - 0.5) * 0.05) * inside;
    var open_water = 0.0;
    if paddy > 0.0 {
        let plot = p / PLOT;
        let from_line = (0.5 - abs(fract(plot) - 0.5)) * PLOT;
        let bank_in = 0.75 + (fine.r - 0.5) * 0.35 - min(from_line.x, from_line.y);
        let blur = max(texel, 0.1);
        let bank = smoothstep(-blur, blur, bank_in);
        let growth = 0.25 + 0.6 * hash(floor(plot));
        // Hills of rice along rows, blended to their average once they get too
        // small to see. The plants spread as they grow, until the water is hidden.
        let row = 0.5 + 0.5 * sin(p.x * 7.0 + (fine.g - 0.5) * 2.2);
        let hill = 0.5 + 0.5 * sin(p.y * 13.0 + floor(p.x * 7.0 / 6.2831853 + 0.25) * 2.4 + (fine.b - 0.5) * 3.0);
        let plants = smoothstep(1.05 - growth, 1.45 - 0.7 * growth, row * (0.72 + 0.35 * hill) + (fine.r - 0.5) * 0.5);
        let seen = 1.0 - smoothstep(0.05, 0.20, texel);
        let left = 1.0 - 0.72 * smoothstep(1.0, 2.0, land.rock.w);
        let rice = left * clamp(mix(growth * 0.85 + (mid.r - 0.5) * 0.5, plants, seen), 0.0, 1.0);
        let ripe = hash(floor(plot) + 7.0);
        let green = mix(RICE, RICE * vec3(1.55, 1.12, 0.95), ripe * ripe) * (0.70 + 0.35 * mid.r + 0.35 * fine.r);
        let leaf = mix(green, RIPE_RICE * (0.55 + 0.35 * mid.r + 0.45 * fine.r), min(land.rock.w, 1.0));
        // Mud shows through the shallow water.
        let floor_ = mix(PADDY_WATER, PADDY_WATER * vec3(1.9, 1.45, 1.1), smoothstep(0.35, 0.7, mid.a * 0.6 + mid.r * 0.4));
        let field = mix(floor_, leaf, rice);
        let weeds = smoothstep(0.35, 0.60, mid.r * 0.5 + fine.r * 0.5);
        // Banks are trodden on top and grow grass on their sides.
        let crest = smoothstep(0.30, 0.62, bank_in);
        let bank_color = mix(layer_color(at, EARTH, 2.8).rgb * 0.85, grass, mix(0.92, 0.35, crest) * (0.55 + 0.45 * weeds));
        let foot = 1.0 - 0.45 * smoothstep(-0.45, 0.0, bank_in) * (1.0 - bank);
        color = mix(color, mix(field * foot, bank_color * mix(0.72, 1.0, smoothstep(0.0, 0.35, bank_in)), bank), paddy);
        open_water = (1.0 - bank) * (1.0 - rice) * paddy;
        roughness = mix(roughness, 0.22, open_water);
        slope *= 1.0 - paddy * mix(0.4, 0.97, open_water);
    }

    // Road: packed earth, two muddy wheel ruts sunk into it, gravel and tufts
    // on the crown, stones thrown to the verge.
    // Its edge is no line: the grass creeps in, and feet and wheels stray.
    let frayed = road_in + (mid.a - 0.5) * 2.2 + clumps * 2.4;
    let verge = smoothstep(-3.4, 0.8, frayed);
    let road = smoothstep(-1.1 - 1.2 * smoothstep(0.05, 0.4, texel), 0.9, frayed) * smoothstep(-2.4, -1.2, road_in);
    let from_rut = road_in - ragged * 0.6 - 2.0;
    let rut = smoothstep(0.55, 0.12, abs(from_rut));
    if verge > 0.0 {
        let earth = layer_color(at, EARTH, 2.8);
        var track = Ground(earth.rgb * ROAD * land.earth.rgb * (0.85 + 0.3 * mid.a), layer_slope(at, EARTH, 2.8) * 0.8);
        let crown = smoothstep(2.7, 3.4, road_in);
        let thrown = 0.45 * smoothstep(1.6, 0.2, road_in) * smoothstep(0.55, 0.72, mid.r);
        track = cover(track, at, STONES, 2.3, ROAD * 0.95, 0.62 * max(crown * smoothstep(0.35, 0.6, mid.a), thrown) * (1.0 - rut));
        track = cover(track, at, MUD, 2.4, ROAD * 1.15, 0.72 * rut);
        track.color *= 1.0 - 0.10 * rut;
        track.color = mix(track.color, color, 0.55 * crown * smoothstep(0.42, 0.58, mid.r));
        // The sides of a rut face away from each other. The mask says which way
        // the road's middle lies.
        let sides = smoothstep(0.12, 0.33, abs(from_rut)) * smoothstep(0.55, 0.33, abs(from_rut)) * (1.0 - smoothstep(0.06, 0.4, texel));
        if sides > 0.0 {
            let here = textureSampleLevel(masks, masks_sampler, p / land.size.xy, 0.0).r;
            let inward = vec2(
                textureSampleLevel(masks, masks_sampler, (p + vec2(1.0, 0.0)) / land.size.xy, 0.0).r - here,
                textureSampleLevel(masks, masks_sampler, (p + vec2(0.0, 1.0)) / land.size.xy, 0.0).r - here,
            );
            track.slope -= inward / max(length(inward), 0.02) * sign(from_rut) * sides * 0.55;
        }
        // Beside it the grass is trodden short and yellow, with earth showing through.
        color = mix(color, mix(color * vec3(1.02, 0.90, 0.68), earth.rgb * land.earth.rgb, 0.15 + 0.45 * verge), 0.75 * verge * verge);
        // Tufts hold out along the edge.
        let held = 1.0 - 0.7 * smoothstep(0.52, 0.66, stalks) * smoothstep(1.4, 0.2, frayed) * (1.0 - smoothstep(0.03, 0.15, texel));
        color = mix(color, track.color, road * held);
        slope = mix(slope, track.slope, road);
    }
    roughness = mix(roughness, 0.9, road);
    open_water *= 1.0 - road;

    // River bed and the damp bank beside it.
    // From the meadow down: worn grass, a strip of sand and shingle, wet mud.
    if bed > 0.0 || bank_at > -13.0 {
        color = mix(color, color * vec3(0.86, 0.80, 0.66), 0.8 * smoothstep(-13.0, -6.0, bank_at) * inside);
        let sand = cover(Ground(color, slope), at, EARTH, 2.2, vec3(1.45, 1.42, 1.30), bed);
        let shingle = cover(sand, at, STONES, 2.6, vec3(0.95, 0.95, 0.92), bed * smoothstep(0.36, 0.58, mid.r + 0.25 * (broad - 0.5)));
        let wet_mud = cover(shingle, at, MUD, 3.0, vec3(0.80), smoothstep(-2.4, 0.8, bank_at) * inside);
        color = wet_mud.color * (1.0 - 0.42 * smoothstep(-3.2, -0.6, bank_at) * inside);
        slope = wet_mud.slope;
    }
    roughness = mix(roughness, 0.6, bed);

    // Snow: whole on open ground, thin where it is steep, trodden or wet.
    if land.straw.w > 0.0 {
        let bare_spots = 0.42 * road + 0.30 * rut * road + 0.9 * trodden + 1.2 * bed + 0.35 * path + 0.45 * rocky + 0.25 * gully + sheltered + open_water;
        let deep = 0.98 + (mid.a - 0.5) * 0.9 + (broad - 0.5) * 0.4 + (mid.r - 0.5) * 0.35 + (fine.r - 0.5) * 0.35 - bare_spots;
        let snow = land.straw.w * smoothstep(0.34, 0.66, deep);
        // What thaws and is trodden is wet, dark and grey.
        let slush = land.straw.w * clamp(verge + trodden + path, 0.0, 1.0);
        color = mix(color, mix(vec3(dot(color, vec3(0.30, 0.55, 0.15))), color, 0.50) * 0.74, slush);
        // Wind packs it into low waves; thin snow is grey with what it covers.
        color = mix(color, SNOW * (0.90 + 0.20 * mid.r) * mix(0.82, 1.0, snow), 0.96 * snow);
        slope *= 1.0 - 0.65 * snow;
        roughness = mix(roughness, 0.75, snow);
        g.color = color;
    }

    // Blood soaks in: dark, in ragged patches, washed out by water.
    let stain = smoothstep(0.20, 0.62, wear.g + (fine.r - 0.5) * 0.55 * smoothstep(0.0, 0.15, wear.g)) * (1.0 - bed);
    color = mix(color, vec3(0.050, 0.0100, 0.0065), 0.66 * stain);
    roughness = mix(roughness, 0.55, stain);

    // Rain darkens the ground, and leaves puddles where a road dips.
    let wet = land.size.z;
    // Also where feet have churned it up, and in the hollows of meadows.
    let dip = mid.r * 0.6 + mid.a * 0.4;
    let sodden = smoothstep(0.52, 0.30, lie.a) * inside * (1.0 - paddy) * (1.0 - bed);
    let pool = max(sodden * smoothstep(0.40, 0.33, dip + (fine.r - 0.5) * 0.06), smoothstep(0.35, 0.8, trodden) * smoothstep(0.50, 0.42, dip + (fine.r - 0.5) * 0.10));
    let puddle = wet * max(road * smoothstep(0.48, 0.38, dip - rut * 0.10), pool * (1.0 - road));
    color *= 1.0 - 0.32 * wet - 0.25 * puddle;
    roughness = mix(roughness * (1.0 - 0.25 * wet), 0.08, puddle);
    slope *= 1.0 - puddle;

    // Little light gets between the feet of a crowd.
    let crowd = crowded(contact_map, noise_sampler, in.world_position.xyz);
    pbr.material.base_color = vec4(color * (1.0 - 0.78 * crowd), 1.0);
    // In a wood light goes from leaf to leaf until it reaches the floor, or it
    // would be black under closed crowns.
    pbr.diffuse_occlusion *= 1.0 + 0.45 * forest;
    pbr.material.perceptual_roughness = roughness;
    // Slopes are in map space; north is -Z in the world.
    // Inside the map it has its own; roads and fields are made level.
    // Like the folds of the land they are lit as if they were steeper.
    let humps = (hump.rg * 2.0 - 1.0) * HUMP_SLOPE * 2.2 * (1.0 - 0.85 * road) * (1.0 - bed) * (1.0 - 0.7 * land.straw.w);
    let swell = (humps + crowns + (mid.gb - 0.5) * 0.9 * (1.0 - inside) * (1.0 - woods)) * (1.0 - paddy);
    pbr.N = normalize(pbr.N + vec3(slope.x - swell.x, 0.0, swell.y - slope.y));
    if puddle > 0.0 && texel < 0.2 {
        // Rings where drops fall.
        let ring = textureSampleGrad(noise, noise_sampler, p / 0.8 + fract(globals.time * vec2(3.1, 5.7)), at.dx / 0.8, at.dy / 0.8).gb - 0.5;
        pbr.N = normalize(mix(pbr.N, vec3(0.0, 1.0, 0.0), 0.9 * puddle) + vec3(ring.x, 0.0, ring.y) * 0.30 * puddle);
    }

    var out: FragmentOutput;
    out.color = matte_light(pbr);
    // Still water mirrors the sky, more so the flatter you look at it.
    let mirror = max(open_water, puddle);
    if mirror > 0.0 {
        let glance = pow(1.0 - max(dot(pbr.N, pbr.V), 0.0), 3.0);
        // In bad weather there is no map of the sky's light.
        let across = reflect(-pbr.V, pbr.N).y;
        out.color = vec4(mix(out.color.rgb, mix(land.skies[0].rgb, land.skies[1].rgb, sqrt(max(across, 0.0))), puddle * (0.10 + 0.75 * glance)), 1.0);
        out.color = vec4(out.color.rgb + sky_light(vec3(0.0, 1.0, 0.0)) * mirror * (0.04 + 0.5 * glance), 1.0);
    }
    out.color = vec4(in_valley(land.valley, out.color.rgb, in.world_position.xyz), 1.0);
    return out;
}
