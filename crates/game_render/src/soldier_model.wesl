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
import bevy_pbr::render::shadows::fetch_directional_shadow;
@if(!PREPASS_PIPELINE)
import package::{contact::crowded, matte_light::{shade_from, through_clouds}};

@if(PREPASS_PIPELINE)
@group(0) @binding(1) var<uniform> globals: Globals;

/// How many clips there are, and the first in which someone dies: as in `Clip`
/// in soldier_model.rs, which has a test for it.
const CLIPS = 31u;
const FIRST_DEATH = 24u;
const WALK = 2u;
const RUN = 3u;
const ROUT = 11u;
// Of horses; for men on foot these are other clips.
const TROT = 18u;
const CANTER = 19u;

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

/// How far a horse's stride throws its mane at one moment of a clip: how much
/// at all, and where in the stride it is.
fn bounce(clip: u32, time: f32) -> vec2<f32> {
    var much = 0.0;
    if clip == WALK {
        much = 0.22;
    } else if clip == TROT {
        much = 0.55;
    } else if clip == CANTER {
        much = 0.80;
    } else if clip == RUN || clip == ROUT {
        much = 1.0;
    }
    return vec2(much, time * 6.2832);
}

/// How far wind and stride move a horse's hair, in the world. `loose` is 0 at
/// the roots and 1 at the tips, `rest` the place on the horse at rest.
fn sway(loose: f32, rest: vec3<f32>, tag: u32, man: u32, back: vec3<f32>) -> vec3<f32> {
    let give = loose * loose;
    let own = f32(man) * 1.7;
    let t = globals.time;
    let gust = 0.6 + 0.4 * sin(t * 0.8 + own);
    // Neighbouring locks move almost, but not quite, together.
    let wave = 0.6 * sin(t * 2.7 + own - loose * 2.0 + rest.z * 7.0) + 0.4 * sin(t * 5.3 + own - loose * 3.0 - rest.z * 13.0 + rest.x * 25.0);
    // The way the clouds pass.
    var drift = vec3(0.91, 0.0, 0.42) * (0.022 + 0.030 * wave) * gust;
    // Bones move the tail already.
    if rest.z < 0.0 {
        let now = bounce(tag & 31u, f32((tag >> 5u) & 1023u) / 1023.0);
        let before = bounce((tag >> 15u) & 31u, f32((tag >> 20u) & 31u) / 31.0);
        let fade = f32((tag >> 25u) & 15u) / 15.0;
        let s = mix(now, before, fade).x;
        let beat = select(now.y, before.y, before.x * fade > now.x * (1.0 - fade)) - loose * 1.6 - rest.z * 1.5;
        drift += s * (back * (0.075 + 0.030 * sin(beat)) + vec3(0.0, 0.050 + 0.055 * sin(beat), 0.0));
    }
    // It lies still under whoever is dead.
    return drift * give * select(1.0, 0.15, (tag & 31u) >= FIRST_DEATH);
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
@if(VERTEX_COLORS) {
    if v.color.g > 0.25 && v.color.g < 0.75 {
        let back = normalize(world_from_local[2].xyz);
        out.world_position = vec4(out.world_position.xyz + sway(v.color.a, v.position, tag, number(i), back), 1.0);
    }
}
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
{
    out.color = v.color;
    if v.color.g > 0.25 {
        // Where on the horse this is, at rest: from left to right and from the
        // tail to the nose, both in half metres. See `markings`.
        out.color.b = v.position.x * 2.0;
        out.color.a = -v.position.z * 2.0;
    }
}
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

/// The colours of a horse, all linear.
@if(!PREPASS_PIPELINE)
struct Coat {
    body: vec3<f32>,
    /// Mane and tail.
    mane: vec3<f32>,
    /// Lower legs, muzzle and the rims of the ears.
    points: vec3<f32>,
    /// How strongly light and dark show: dapples most of all.
    contrast: f32,
    /// A dark line along the back.
    stripe: f32,
}

/// Which coat a horse has, by a number from 0 to 63. Most horses of the time
/// were bays; the pale ones stand out because there are few.
@if(!PREPASS_PIPELINE)
fn coat_of(roll: u32) -> Coat {
    const BLACK = vec3(0.016, 0.014, 0.014);
    // Bright bay, bay and dark bay.
    if roll < 9u { return Coat(vec3(0.150, 0.050, 0.018), BLACK, BLACK, 1.0, 0.0); }
    if roll < 19u { return Coat(vec3(0.092, 0.032, 0.013), BLACK, BLACK, 1.1, 0.0); }
    if roll < 27u { return Coat(vec3(0.040, 0.018, 0.011), BLACK, BLACK, 1.3, 0.0); }
    // Chestnut, the same with a flaxen mane, and liver chestnut.
    if roll < 34u { return Coat(vec3(0.170, 0.050, 0.016), vec3(0.120, 0.036, 0.013), vec3(0.115, 0.036, 0.014), 1.0, 0.0); }
    if roll < 37u { return Coat(vec3(0.150, 0.049, 0.018), vec3(0.420, 0.280, 0.140), vec3(0.110, 0.038, 0.016), 1.0, 0.0); }
    if roll < 41u { return Coat(vec3(0.062, 0.023, 0.013), vec3(0.046, 0.018, 0.011), vec3(0.042, 0.017, 0.011), 1.1, 0.0); }
    // Black.
    if roll < 48u { return Coat(vec3(0.026, 0.022, 0.021), BLACK, BLACK, 1.1, 0.0); }
    // Greys: born dark, then dappled, white when old.
    if roll < 51u { return Coat(vec3(0.150, 0.152, 0.160), vec3(0.060, 0.060, 0.064), vec3(0.036, 0.036, 0.040), 2.3, 0.0); }
    if roll < 55u { return Coat(vec3(0.340, 0.340, 0.340), vec3(0.260, 0.260, 0.255), vec3(0.090, 0.090, 0.094), 1.9, 0.0); }
    if roll < 57u { return Coat(vec3(0.600, 0.580, 0.540), vec3(0.620, 0.600, 0.550), vec3(0.300, 0.280, 0.265), 0.9, 0.0); }
    // Dun, buckskin and palomino.
    if roll < 60u { return Coat(vec3(0.200, 0.128, 0.070), BLACK * 1.8, BLACK * 1.8, 1.0, 1.0); }
    if roll < 62u { return Coat(vec3(0.265, 0.150, 0.056), BLACK, BLACK, 1.0, 0.0); }
    return Coat(vec3(0.320, 0.170, 0.054), vec3(0.600, 0.510, 0.360), vec3(0.230, 0.125, 0.050), 0.9, 0.0);
}

/// How much white a horse has here, 0 to 1: on the face, and on every leg of
/// its own. `place` is where on the horse this is, see `vertex`.
@if(!PREPASS_PIPELINE)
fn markings(place: vec2<f32>, horse: u32) -> f32 {
    if place.y > 1.35 {
        // Nothing, a star, a stripe, a blaze, a bald face.
        let roll = (horse * 27u + 9u) % 64u;
        return select(select(select(select(0.0, 0.25, roll > 27u), 0.46, roll > 42u), 0.72, roll > 52u), 0.92, roll > 61u);
    }
    let leg = select(0u, 1u, place.x > 0.0) + select(0u, 2u, place.y > 0.0);
    let roll = (horse * 45u + leg * 23u + 5u) % 64u;
    // Hind legs have it more often than forelegs.
    let has = roll < select(15u, 7u, leg > 1u);
    return select(0.0, 0.16 + 0.055 * f32((horse * 7u + leg * 5u) % 9u), has);
}

/// The sun on hair that lies along `along`: a band across it that moves with
/// the eye, rather than a spot as on something polished.
@if(!PREPASS_PIPELINE)
fn sheen(n: vec3<f32>, v: vec3<f32>, l: vec3<f32>, along: vec3<f32>) -> f32 {
    let t = normalize(along - n * dot(along, n) + vec3(0.0001));
    let h = dot(t, normalize(l + v));
    let band = pow(max(1.0 - h * h, 0.0), 14.0);
    return band * smoothstep(0.0, 0.5, dot(n, l));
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
    var color = mix(paint.rgb * tone, paint.rgb * clan, paint.a);
    // Green marks a horse's coat, half as much its mane and tail.
    let hair = in.color.g > 0.25;
    var metal = surface.a;
    if hair {
        metal = 0.0;
        let horse = (man * 53u + ((tag >> 30u) & 3u) * 19u + 11u) % 64u;
        let coat = coat_of(horse);
        // No two bays are quite the same.
        let own = (0.86 + 0.28 * f32((man * 31u) % 16u) / 15.0);
        if in.color.g < 0.75 {
            color = coat.mane * paint.rgb * 2.4;
        } else {
            // See `paint` in horse_body.py for what the texture holds.
            let light = pow(paint.g / 0.46, coat.contrast);
            let back = coat.stripe * smoothstep(0.060, 0.035, abs(in.color.b)) * step(in.color.a, 0.75) * smoothstep(0.2, 0.6, in.world_normal.y);
            let fur = mix(coat.body * own, coat.points, max(smoothstep(0.05, 0.72, surface.a), 0.85 * back)) * light;
            let much = markings(in.color.ba, horse);
            let white = smoothstep(0.975 - much, 1.025 - much, paint.a) * step(0.01, much);
            // Horn under white hair is pale.
            let bare = paint.rgb * (1.0 + 1.6 * white);
            color = mix(mix(fur, vec3(0.62, 0.59, 0.54) * min(light, 1.15), white), bare, smoothstep(0.86, 0.95, surface.a));
        }
    }
    color *= 0.65 + 0.35 * open;
    // Mud and dust from the march: thick on the feet, thinner up to the hips.
    let world_from_local = mesh_functions::get_world_from_local(in.instance_index);
    let height = in.world_position.y - world_from_local[3].y;
    let grime = f32((man * 41u) % 64u) / 63.0;
    let splash = textureSample(surface_map, color_sampler, uv * 3.0).r - 0.5;
    var dirt = clamp(smoothstep(0.35 + 0.65 * grime, 0.0, height + splash * 0.25) * (0.45 + 0.45 * grime) + 0.10 * grime, 0.0, 0.85);
    // Hooves throw it off, and a horse is groomed.
    dirt *= select(1.0, 0.55, hair);
    // Whoever lies on the ground is all at its height, but not all muddy.
    dirt *= select(1.0, 0.45, (tag & 31u) >= FIRST_DEATH);
    color = mix(color, vec3(0.135, 0.098, 0.060) * (0.8 + 0.5 * open), dirt);
    pbr.material.base_color = vec4(color, 1.0);
    // Soaked cloth is dark, and wet armour shines.
    let wet = params.look.y;
    pbr.material.base_color = vec4(color * (1.0 - 0.28 * wet), 1.0);
    pbr.material.perceptual_roughness = mix(clamp(surface.b, 0.089, 1.0), 0.95, dirt) * (1.0 - 0.38 * wet);
    pbr.material.metallic = metal * (1.0 - dirt);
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
    // Hair more than anything, as it stands up from the skin.
    let rim = edge * edge * edge * open * open * (1.0 - crowd) * smoothstep(-0.2, 0.7, pbr.N.y) * select(1.0, 1.8, hair);
    let sky = lights.ambient_color.rgb * view.exposure * rim * 0.16;
    var gleam = vec3(0.0);
    if hair && open > 0.3 {
        // Down and backwards on the body, down on the legs.
        let back = normalize(world_from_local[2].xyz);
        let band = sheen(pbr.N, pbr.V, light.direction_to_light, back * 0.8 - vec3(0.0, 0.6, 0.0));
        if band > 0.02 {
            let view_z = dot(vec4(view.view_from_world[0].z, view.view_from_world[1].z, view.view_from_world[2].z, view.view_from_world[3].z), in.world_position);
            let shadow = fetch_directional_shadow(0u, in.world_position, in.world_normal, view_z, in.position.xy);
            gleam = (color * 0.30 + 0.010) * light.color.rgb * view.exposure * band * shadow * open * (1.0 - dirt) * (1.0 + wet) * sun;
        }
    }
    out.color = main_pass_post_lighting_processing(pbr, vec4(lit.rgb * sun + sky + glow + gleam, lit.a));
    return out;
}
