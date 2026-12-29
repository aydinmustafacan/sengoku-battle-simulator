// Soldiers from Blender: skins them from the baked animation and shades them.
//
// UV 1 holds a vertex's two bones and the weight of the second, the mesh tag
// what the soldier is doing. See soldier_model.rs for both.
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
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
};

@if(!PREPASS_PIPELINE)
import package::{contact::crowded, matte_light::{shade_from, through_clouds}};

@if(PREPASS_PIPELINE)
@group(0) @binding(1) var<uniform> globals: Globals;

/// How many clips there are, and the first in which someone dies: as in `Clip`
/// in soldier_model.rs, which has a test for it.
const CLIPS = 31u;
const FIRST_DEATH = 24u;

struct Params {
    /// Linear colours of both sides.
    clans: array<vec4<f32>, 2>,
    /// x: which headgear there is to choose from: 0 what ashigaru wear, 1 what a
    /// samurai's helmet carries, 2 none. y: how wet everybody is. z: whether
    /// straw capes are out.
    look: vec4<f32>,
    /// Per clip: first row in the animation, frames, whether it repeats, and
    /// for clips that run on their own their length in seconds, else 0.
    clips: array<vec4<f32>, CLIPS>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> params: Params;
/// A row per frame, three texels per bone: the rows of its matrix.
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var animation: texture_2d<f32>;
@if(!PREPASS_PIPELINE)
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var color_map: texture_2d<f32>;
@if(!PREPASS_PIPELINE)
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var color_sampler: sampler;
@if(!PREPASS_PIPELINE)
@group(constants::MATERIAL_BIND_GROUP) @binding(104) var surface_map: texture_2d<f32>;
@if(!PREPASS_PIPELINE)
@group(constants::MATERIAL_BIND_GROUP) @binding(105) var contact_map: texture_2d<f32>;

/// A place between two frames of the animation.
struct Moment {
    a: i32,
    b: i32,
    t: f32,
}

fn moment(clip: u32, time: f32) -> Moment {
    let c = params.clips[min(clip, CLIPS - 1u)];
    // Clips that run on their own use the time to be out of step.
    let at = select(time, fract(time + globals.time / max(c.w, 0.01)), c.w > 0.0);
    if c.z > 0.5 {
        let f = at * c.y;
        let i = floor(f);
        return Moment(i32(c.x + i % c.y), i32(c.x + (i + 1.0) % c.y), f - i);
    }
    let f = at * (c.y - 1.0);
    let i = min(floor(f), c.y - 2.0);
    return Moment(i32(c.x + i), i32(c.x + i) + 1, f - i);
}

fn bone(index: i32, m: Moment) -> mat3x4<f32> {
    let x = index * 3;
    return mat3x4<f32>(
        mix(textureLoad(animation, vec2(x, m.a), 0), textureLoad(animation, vec2(x, m.b), 0), m.t),
        mix(textureLoad(animation, vec2(x + 1, m.a), 0), textureLoad(animation, vec2(x + 1, m.b), 0), m.t),
        mix(textureLoad(animation, vec2(x + 2, m.a), 0), textureLoad(animation, vec2(x + 2, m.b), 0), m.t),
    );
}

/// The vertex's matrix at one moment, its rows as columns.
fn skin(bones: vec2<f32>, m: Moment) -> mat3x4<f32> {
    let pair = i32(bones.x + 0.5);
    let first = bone(pair % 64, m);
    if bones.y < 0.004 {
        return first;
    }
    return first * (1.0 - bones.y) + bone(pair / 64, m) * bones.y;
}

/// A man's number, 0 to 63, which is also his size. See `size_of`.
fn number(instance: u32) -> u32 {
    let scale = length(mesh_functions::get_world_from_local(instance)[0].xyz);
    return u32(clamp((scale - 0.94) / 0.12 * 63.0 + 0.5, 0.0, 63.0));
}

/// Whether he wears a piece; the numbers are those in soldiers.py.
fn wears(piece: u32, man: u32) -> bool {
    switch piece {
        // A beard, a straw cape, an iron mask, a surcoat.
        // Monks shave.
        case 7u: { return params.look.x < 2.5 && (man * 45u + 11u) % 64u < 24u; }
        case 8u: { return params.look.z > 0.5 && (man * 51u + 5u) % 64u < 40u; }
        case 9u: { return man % 5u >= 2u; }
        case 10u: { return (man * 19u + 7u) % 64u < 11u; }
        default: {}
    }
    let roll = (man * 37u) % 64u;
    if params.look.x > 2.5 {
        // A cowl or a headband.
        return piece == select(11u, 2u, roll < 15u);
    }
    if params.look.x < 0.5 {
        // Hat, cap or headband.
        return piece == select(select(1u, 3u, roll < 20u), 2u, roll < 10u);
    }
    // Horns, crescent, disc, antlers, a tall cap, or a bare helmet.
    return piece == select(select(select(select(select(0u, 5u, roll < 57u), 4u, roll < 51u), 3u, roll < 44u), 2u, roll < 34u), 1u, roll < 22u);
}

/// Whether a place in the atlas is the cloth of a flag on the back. All three
/// kinds are 256 x 512 texels.
fn on_flag(at: vec2<f32>) -> bool {
    return at.x > 1792.0 || (at.x > 768.0 && at.x < 1024.0 && at.y < 512.0);
}

/// How far a flag's cloth is blown out of its plane, in metres, and the slope
/// of that sideways and upwards. `q` runs from the pole to the free edge, `t`
/// from the arm at the top down. Every man's flutters in its own time.
fn flutter(q: f32, t: f32, man: u32) -> vec3<f32> {
    let own = f32(man) * 2.4;
    let gust = 0.65 + 0.35 * sin(globals.time * 0.9 + own * 0.37);
    let loose = q * (0.12 + 0.88 * t) * gust;
    let slow = q * 5.0 + t * 2.0 - globals.time * 6.5 + own;
    let fast = q * 10.0 - t * 4.0 - globals.time * 11.0 + own * 1.7;
    let out = 0.050 * sin(slow) + 0.018 * sin(fast);
    let across = 0.25 * cos(slow) + 0.18 * cos(fast);
    let down = 0.10 * cos(slow) - 0.072 * cos(fast);
    // The cloth is 0.33 m wide and 0.62 m high.
    return vec3(out * loose, (across * loose + out * (0.12 + 0.88 * t) * gust) / 0.33, -(down * loose + out * 0.88 * q * gust) / 0.62);
}

@vertex
fn vertex(packed: Vertex) -> VertexOutput {
    let i = packed.instance_index;
    var v = decompress_vertex(packed, i);
    let at = v.uv * vec2(2048.0, 1024.0);
    if on_flag(at) {
        let blown = flutter(fract(at.x / 256.0), fract(at.y / 512.0), number(i));
        v.position.z += blown.x;
    @if(!PREPASS_PIPELINE || NORMAL_PREPASS_OR_DEFERRED_PREPASS) {
        // The shadow maps' vertices have no normal.
        let facing = select(-1.0, 1.0, v.normal.z > 0.0);
        v.normal = normalize(v.normal - vec3(blown.yz, 0.0) * facing);
    }
    }
    let tag = mesh_functions::get_tag(i);
@if(VERTEX_COLORS) {
    let piece = u32(v.color.b * 16.0 + 0.5);
    if piece > 0u && !wears(piece, number(i)) {
        // Behind the camera, as is the rest of the face.
        var none: VertexOutput;
        none.position = vec4(0.0, 0.0, -1.0, 1.0);
        return none;
    }
}
    var m = skin(v.uv_b, moment(tag & 31u, f32((tag >> 5u) & 1023u) / 1023.0));
    let fade = f32((tag >> 25u) & 15u) / 15.0;
    if fade > 0.0 {
        m = m * (1.0 - fade) + skin(v.uv_b, moment((tag >> 15u) & 31u, f32((tag >> 20u) & 31u) / 31.0)) * fade;
    }
    let position = vec4(v.position, 1.0) * m;
    let world_from_local = mesh_functions::get_world_from_local(i);

    var out: VertexOutput;
    out.world_position = mesh_functions::mesh_position_local_to_world(world_from_local, vec4(position, 1.0));
    out.position = position_world_to_clip(out.world_position.xyz);
@if(PREPASS_PIPELINE && UNCLIPPED_DEPTH_ORTHO_EMULATION) {
    out.unclipped_depth = out.position.z;
    out.position.z = min(out.position.z, 1.0);
}
@if(!PREPASS_PIPELINE || NORMAL_PREPASS_OR_DEFERRED_PREPASS) {
    let normal = vec4(v.normal, 0.0) * m;
    out.world_normal = mesh_functions::mesh_normal_local_to_world(normal, i);
}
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
    // The texture's y runs up the image, v down.
    return normalize(n + (t * slope.x - b * slope.y) * inverseSqrt(scale));
}

/// Whether a place in the atlas lies in a region: left, top, width, height.
@if(!PREPASS_PIPELINE)
fn within(at: vec2<f32>, region: vec4<f32>) -> bool {
    return all(at > region.xy) && all(at < region.xy + region.zw);
}

@if(!PREPASS_PIPELINE)
@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    let tag = mesh_functions::get_tag(in.instance_index);
    let man = number(in.instance_index);
    // The regions of the atlas are in tools/blender/atlas.py.
    let uv = in.uv;
    let at = uv * vec2(2048.0, 1024.0);
    let dpdx_uv = dpdx(uv);
    let dpdy_uv = dpdy(uv);
    var paint = textureSample(color_map, color_sampler, uv);
    // Kept as roughness, normal y, metal, normal x: BC3 stores the last best.
    let surface = textureSample(surface_map, color_sampler, uv).agrb;
    if (tag & 0x20000000u) != 0u {
        // The other side's crest goes over the three stars on flags.
        let plain_flag = within(at, vec4(768.0, 0.0, 256.0, 512.0));
        let general = within(at, vec4(1792.0, 512.0, 256.0, 512.0));
        if plain_flag || general {
            let v = fract(at.y / 512.0);
            let place = (vec2(fract(at.x / 256.0), v) - vec2(0.5, 0.385)) / vec2(0.74, 0.37) + 0.5;
            let d = length(place - 0.5);
            if d < 0.70 {
                let size = vec2(128.0 / 2048.0, 128.0 / 1024.0);
                let to = size / vec2(0.74 * 0.125, 0.37 * 0.5);
                let coin = textureSampleGrad(color_map, color_sampler, vec2(0.0, 0.875) + clamp(place, vec2(0.02), vec2(0.98)) * size, dpdx_uv * to, dpdy_uv * to).a;
                // First the cloth without its crest, then the coins.
                // The border stays; see `border` in atlas.py.
                let side = fract(at.x / 256.0);
                let cover = smoothstep(0.70, 0.60, d) * smoothstep(0.095, 0.115, min(side, 1.0 - side));
                let cloth = select(vec4(0.604, 0.604, 0.604, 1.0), vec4(0.604, 0.319, 0.022, 0.0), general);
                let print = select(vec4(0.71, 0.68, 0.55, 0.0), vec4(0.71, 0.71, 0.71, 1.0), general);
                paint = mix(mix(paint, cloth, cover), print, coin * cover);
            }
        }
    }
    // Sun and rain have faded some men's cloth more than others'.
    let faded = f32((man * 29u) % 32u) / 31.0;
    let dye = params.clans[(tag >> 29u) & 1u].rgb;
    let clan = mix(dye, vec3(dot(dye, vec3(0.30, 0.55, 0.15))) * 1.15 + 0.015, 0.28 * faded * faded) * (0.84 + 0.30 * f32((man * 13u) % 16u) / 15.0);
    // Some units' flags show the crest in the clan's colour on white.
    let flag = within(at, vec4(768.0, 0.0, 256.0, 512.0)) || within(at, vec4(1792.0, 0.0, 256.0, 512.0));
    if flag && man % 9u == 4u {
        paint = mix(vec4(0.62, 0.60, 0.53, 0.0), vec4(0.60, 0.60, 0.60, 1.0), 1.0 - paint.a);
    }
    // Lacquer, cloth and skin differ a little from man to man.
    let shades = array<vec3<f32>, 4>(vec3(1.0), vec3(1.35, 1.0, 0.82), vec3(0.80, 0.84, 0.88), vec3(1.10, 1.14, 1.02));
    let shade = shades[(tag >> 30u) & 3u];

    var pbr = pbr_input_from_standard_material(in, is_front);
    // The vertex colour is baked occlusion. It is for light from the sky, but
    // a touch of it on the sunlit side brings the shapes out.
    let open = in.color.r;
    // Green marks a horse's hair: bay, black, chestnut or grey.
    let coats = array<vec3<f32>, 4>(vec3(0.17, 0.070, 0.030), vec3(0.050, 0.042, 0.040), vec3(0.29, 0.110, 0.040), vec3(0.62, 0.60, 0.57));
    var tone = shade;
    let skin = within(at, vec4(512.0, 0.0, 256.0, 256.0)) || within(at, vec4(640.0, 768.0, 128.0, 128.0)) || within(at, vec4(832.0, 896.0, 192.0, 128.0));
    if skin {
        // Faces and hands: from pale to weathered.
        let tan = f32((man * 11u) % 16u) / 15.0;
        tone = mix(vec3(1.10, 1.06, 1.02), vec3(0.62, 0.52, 0.44), tan * tan);
    } else if within(at, vec4(0.0, 0.0, 512.0, 640.0)) || within(at, vec4(512.0, 256.0, 256.0, 128.0)) || within(at, vec4(1024.0, 0.0, 512.0, 640.0)) {
        // Lacquer: mostly black, some russet, red or bare iron. Gilding stays.
        let roll = (man * 23u) % 64u;
        var lacquer = vec3(1.0);
        if roll > 58u {
            lacquer = vec3(2.6, 2.9, 3.3);
        } else if roll > 49u {
            lacquer = vec3(7.5, 1.4, 0.9);
        } else if roll > 34u {
            lacquer = vec3(3.6, 1.9, 1.2);
        }
        tone = mix(lacquer, shade, smoothstep(0.03, 0.10, max(paint.r, paint.b)));
    }
    let own = mix(tone, coats[(tag >> 30u) & 3u], in.color.g);
    // On a horse the clan's share is where some have white hair.
    let hair = in.color.g > 0.5;
    let second = select(clan, mix(own, vec3(1.15), select(0.0, 1.0, man % 5u < 2u)), hair);
    var color = mix(paint.rgb * own, paint.rgb * second, paint.a) * (0.65 + 0.35 * open);
    // Mud and dust from the march: thick on the feet, thinner up to the hips.
    let world_from_local = mesh_functions::get_world_from_local(in.instance_index);
    let height = in.world_position.y - world_from_local[3].y;
    let grime = f32((man * 41u) % 64u) / 63.0;
    let splash = textureSample(surface_map, color_sampler, uv * 3.0).r - 0.5;
    var dirt = clamp(smoothstep(0.35 + 0.65 * grime, 0.0, height + splash * 0.25) * (0.45 + 0.45 * grime) + 0.10 * grime, 0.0, 0.85);
    // Whoever lies on the ground is all at its height, but not all muddy.
    dirt *= select(1.0, 0.45, (tag & 31u) >= FIRST_DEATH);
    color = mix(color, vec3(0.135, 0.098, 0.060) * (0.8 + 0.5 * open), dirt);
    pbr.material.base_color = vec4(color, 1.0);
    // Soaked cloth is dark, and wet armour shines.
    let wet = params.look.y;
    pbr.material.base_color = vec4(color * (1.0 - 0.28 * wet), 1.0);
    pbr.material.perceptual_roughness = mix(clamp(surface.b, 0.089, 1.0), 0.95, dirt) * (1.0 - 0.38 * wet);
    pbr.material.metallic = surface.a * (1.0 - dirt);
    // His neighbours stand in the light of his legs.
    let crowd = crowded(contact_map, color_sampler, in.world_position.xyz) * (1.0 - smoothstep(0.0, 1.35, height));
    pbr.material.base_color = vec4(pbr.material.base_color.rgb * (1.0 - 0.50 * crowd), 1.0);
    pbr.diffuse_occlusion *= open;
    // The flat light in the shade would lay a grey veil over cloth, but iron,
    // gilding and lacquer are nothing without what they mirror.
    let polish = max(pbr.material.metallic, smoothstep(0.55, 0.25, pbr.material.perceptual_roughness));
    pbr.specular_occlusion *= open * mix(0.30, 1.0, polish);
    pbr.N = bump(pbr.N, in.world_position.xyz, uv, (surface.rg - 0.5) * 2.0);
    pbr.diffuse_occlusion *= shade_from(pbr.N);

    var out: FragmentOutput;
    // Most of the light on him is the sun's.
    let lit = apply_pbr_lighting(pbr);
    let sun = 0.25 + 0.75 * through_clouds(world_from_local[3].xyz);
    // Where the sun only grazes skin, its red light comes through.
    let light = lights.directional_lights[0];
    let graze = dot(pbr.N, light.direction_to_light);
    let through = select(0.0, 0.055, skin) * smoothstep(-0.35, 0.05, graze) * smoothstep(0.55, 0.05, graze) * open;
    let glow = color * vec3(1.0, 0.28, 0.14) * light.color.rgb * view.exposure * through * sun;
    // The sky catches his edges from above, which sets him off from the grass
    // and from the man behind him.
    let edge = 1.0 - max(dot(pbr.N, pbr.V), 0.0);
    let rim = edge * edge * edge * open * open * (1.0 - crowd) * smoothstep(-0.2, 0.7, pbr.N.y);
    let sky = lights.ambient_color.rgb * view.exposure * rim * 0.16;
    out.color = main_pass_post_lighting_processing(pbr, vec4(lit.rgb * sun + sky + glow, lit.a));
    return out;
}
