// Soldiers from Blender: skins them from the baked animation and shades them.
//
// UV 1 holds a vertex's two bones and the weight of the second; the mesh tag
// says where in the roster to read what the soldier is doing, who he is and
// what he has been through. See soldier_model.rs and roster.rs.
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
const CLIPS = 42u;
const FIRST_DEATH = 33u;
const WALK = 2u;
const RUN = 3u;
const ROUT = 11u;
const TRUDGE = 24u;
const LIMP = 25u;
const CHARGE = 26u;
// Of horses; for men on foot these are other clips.
const TROT = 18u;
const CANTER = 19u;

struct Params {
    /// Linear colours of both sides.
    clans: array<vec4<f32>, 2>,
    /// x: how wet everybody is. y: 1 if they ride.
    weather: vec4<f32>,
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

@group(constants::MATERIAL_BIND_GROUP) @binding(106) var roster: texture_2d<u32>;

// Trousers and neck cloths: undyed, indigo, bark brown, grey, bleached.
const CLOTHS = array<vec3<f32>, 5>(vec3(1.0), vec3(0.34, 0.46, 0.72), vec3(0.72, 0.50, 0.34), vec3(0.58, 0.60, 0.60), vec3(1.55, 1.50, 1.38));
// How the lacquer, cloth and skin of the four variants differ.
const SHADES = array<vec3<f32>, 4>(vec3(1.0), vec3(1.35, 1.0, 0.82), vec3(0.80, 0.84, 0.88), vec3(1.10, 1.14, 1.02));

// Ranks, as in roster.rs.
const OFFICER = 2u;
const BEARER = 3u;
// Bones, as in tools/blender/skeleton.py.
const HEAD_BONE = 3u;
const FLAG_BONE = 17u;

/// A man's texel in the roster, taken apart.
struct Man {
    stance: u32,
    /// 0 to 65535: decides his face, his gear and how his flag flutters.
    seed: u32,
    side: u32,
    variant: u32,
    rank: u32,
    /// What he wears of all that the model has.
    kit: u32,
    flag_broken: bool,
    /// The dead man alone, or his horse alone. See `strays.rs`.
    parted: bool,
    /// Near enough to the camera for the details to show.
    close: bool,
    /// Each 0 to 1.
    soaked: f32,
    /// How the ground rises to his right and ahead.
    slope: vec2<f32>,
    /// Radians he turns his head to the left, and leans forward.
    look: f32,
    lean: f32,
    /// How hot his horse has run, 0 to 1.
    lather: f32,
    /// Blood, that of others, dust and dents, each 0 to 1.
    wear: vec4<f32>,
}

fn man_of(instance: u32) -> Man {
    let i = mesh_functions::get_tag(instance);
    let t = textureLoad(roster, vec2(i % 256u, i / 256u), 0);
    let bearing = unpack4x8snorm(t.z);
    return Man(
        t.x,
        t.y & 0xffffu,
        (t.y >> 16u) & 1u,
        (t.y >> 17u) & 3u,
        (t.y >> 19u) & 3u,
        t.w >> 24u,
        ((t.y >> 22u) & 1u) == 1u,
        ((t.y >> 21u) & 1u) == 1u,
        ((t.y >> 23u) & 1u) == 1u,
        f32(t.y >> 24u) / 255.0,
        bearing.xy * 0.7,
        bearing.z * 1.2,
        select(bearing.w * 0.5, 0.0, params.weather.y > 0.5),
        select(0.0, max(bearing.w, 0.0), params.weather.y > 0.5),
        vec4<f32>(vec4(t.w, t.w >> 6u, t.w >> 12u, t.w >> 18u) & vec4(63u)) / 63.0,
    );
}

/// A number from 0 to 63 of a man's own, another for every `salt`. The seed is
/// as random as can be already.
fn roll(seed: u32, salt: u32) -> u32 {
    return (((seed + 1u) * ((salt * 2u + 1u) * 0x9E3779B1u)) >> 20u) & 63u;
}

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

fn bone(index: i32, m: Moment, exact: bool) -> mat3x4<f32> {
    let x = index * 3;
    if !exact {
        let y = select(m.a, m.b, m.t > 0.5);
        return mat3x4<f32>(textureLoad(animation, vec2(x, y), 0), textureLoad(animation, vec2(x + 1, y), 0), textureLoad(animation, vec2(x + 2, y), 0));
    }
    return mat3x4<f32>(
        mix(textureLoad(animation, vec2(x, m.a), 0), textureLoad(animation, vec2(x, m.b), 0), m.t),
        mix(textureLoad(animation, vec2(x + 1, m.a), 0), textureLoad(animation, vec2(x + 1, m.b), 0), m.t),
        mix(textureLoad(animation, vec2(x + 2, m.a), 0), textureLoad(animation, vec2(x + 2, m.b), 0), m.t),
    );
}

/// The vertex's matrix at one moment, its rows as columns. Unless it must be
/// `exact`, the nearest frame will do: most men are far away, and this halves
/// what they cost.
fn skin(bones: vec2<f32>, m: Moment, exact: bool) -> mat3x4<f32> {
    let pair = i32(bones.x + 0.5);
    let first = bone(pair % 64, m, exact);
    if bones.y < 0.004 {
        return first;
    }
    return first * (1.0 - bones.y) + bone(pair / 64, m, exact) * bones.y;
}

/// Whether he wears a piece. See `Person::kit` in roster.rs.
fn wears(piece: u32, kit: u32) -> bool {
    // A beard, a straw cape, an iron mask, a surcoat; or something on his head.
    let extra = piece >= 7u && piece <= 10u;
    return select(piece == (kit & 15u), ((kit >> ((piece - 3u) & 31u)) & 1u) == 1u, extra);
}

/// Whether a place in the atlas is the cloth of a flag on the back. All three
/// kinds are 256 x 512 texels.
fn on_flag(at: vec2<f32>) -> bool {
    return at.x > 1792.0 || (at.x > 768.0 && at.x < 1024.0 && at.y < 512.0);
}

/// Whether a vertex is the horse's, or something it wears. The stirrups go with
/// the rider's feet; nothing else there has the colours of lacquer, iron, gold
/// or leather. `at` is its place in the atlas.
fn of_horse(bone: u32, at: vec2<f32>) -> bool {
    let stirrup = (at.x > 896.0 && at.x < 1024.0 && at.y > 512.0 && at.y < 576.0)
        || (at.x > 768.0 && at.x < 896.0 && at.y > 640.0 && at.y < 768.0)
        || (at.x > 1536.0 && at.x < 1792.0 && at.y < 128.0);
    return bone >= 21u || ((bone == 12u || bone == 15u) && stirrup);
}

/// How far a flag's cloth is blown out of its plane, in metres, and the slope
/// of that sideways and upwards. `q` runs from the pole to the free edge, `t`
/// from the arm at the top down. Every man's flutters in its own time.
fn flutter(q: f32, t: f32, man: u32) -> vec3<f32> {
    let own = f32(man % 1024u) * 2.4;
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

/// How far a stride throws a horse's mane or a man's skirts at one moment of a
/// clip: how much at all, and where in the stride it is.
fn bounce(clip: u32, time: f32, horse: bool) -> vec2<f32> {
    var much = 0.0;
    if clip == WALK {
        much = 0.22;
    } else if horse && clip == TROT {
        much = 0.55;
    } else if horse && clip == CANTER {
        much = 0.80;
    } else if !horse && (clip == TRUDGE || clip == LIMP) {
        much = 0.16;
    } else if clip == RUN || clip == ROUT || clip == CHARGE {
        much = 1.0;
    }
    return vec2(much, time * 6.2832);
}

/// The clip a man is in, and how far through it he is; those he comes from.
fn clip_now(stance: u32) -> u32 {
    return stance & 63u;
}

fn time_now(stance: u32) -> f32 {
    return f32((stance >> 6u) & 1023u) / 1023.0;
}

fn clip_before(stance: u32) -> u32 {
    return (stance >> 16u) & 63u;
}

fn time_before(stance: u32) -> f32 {
    return f32((stance >> 22u) & 63u) / 63.0;
}

fn fade_of(stance: u32) -> f32 {
    return f32(stance >> 28u) / 15.0;
}

/// How far wind and stride move a horse's hair, in the world. `loose` is 0 at
/// the roots and 1 at the tips, `rest` the place on the horse at rest.
fn sway(loose: f32, rest: vec3<f32>, stance: u32, man: u32, back: vec3<f32>) -> vec3<f32> {
    let give = loose * loose;
    let own = f32(man % 1024u) * 1.7;
    let t = globals.time;
    let gust = 0.6 + 0.4 * sin(t * 0.8 + own);
    // Neighbouring locks move almost, but not quite, together.
    let wave = 0.6 * sin(t * 2.7 + own - loose * 2.0 + rest.z * 7.0) + 0.4 * sin(t * 5.3 + own - loose * 3.0 - rest.z * 13.0 + rest.x * 25.0);
    // The way the clouds pass.
    var drift = vec3(0.91, 0.0, 0.42) * (0.022 + 0.030 * wave) * gust;
    // Bones move the tail already.
    if rest.z < 0.0 {
        let now = bounce(clip_now(stance), time_now(stance), true);
        let before = bounce(clip_before(stance), time_before(stance), true);
        let fade = fade_of(stance);
        let s = mix(now, before, fade).x;
        let beat = select(now.y, before.y, before.x * fade > now.x * (1.0 - fade)) - loose * 1.6 - rest.z * 1.5;
        drift += s * (back * (0.075 + 0.030 * sin(beat)) + vec3(0.0, 0.050 + 0.055 * sin(beat), 0.0));
    }
    // It lies still under whoever is dead.
    return drift * give * select(1.0, 0.15, clip_now(stance) >= FIRST_DEATH);
}

/// How far wind and stride move cloth and lames that hang: skirts, neck cloths,
/// capes, sleeves, and the tassels of a horse's `tack`. `loose` is 0 where they
/// are tied and 1 at the hem.
fn drape(loose: f32, rest: vec3<f32>, stance: u32, man: u32, back: vec3<f32>, tack: bool) -> vec3<f32> {
    let own = f32(man % 1024u) * 1.3;
    let around = atan2(rest.x, rest.z);
    let gust = 0.55 + 0.45 * sin(globals.time * 0.7 + own);
    let wave = sin(globals.time * 3.1 + own + around * 2.0 - loose * 1.5);
    var by = vec3(0.91, 0.0, 0.42) * (0.010 + 0.016 * wave) * gust;
    let now = bounce(clip_now(stance), time_now(stance), tack);
    let before = bounce(clip_before(stance), time_before(stance), tack);
    let s = mix(now.x, before.x, fade_of(stance));
    // Each foot shakes it once, and it swings after the legs.
    let beat = select(now.y, before.y, now.x == 0.0) * 2.0 - loose * 1.4;
    by += s * (back * (0.040 + 0.022 * sin(beat + around)) + vec3(0.0, 0.012 + 0.018 * sin(beat - 0.8), 0.0));
    return by * loose * select(1.0, 0.1, clip_now(stance) >= FIRST_DEATH);
}

/// How far a bone goes along when a man leans from the hips.
fn leans(bone: u32) -> f32 {
    if bone == 1u {
        return 0.5;
    }
    return select(0.0, 1.0, (bone >= 2u && bone <= 9u) || (bone >= 16u && bone <= 20u));
}

/// Metres above his feet at which the pole of a flag breaks, and where it
/// stands. As in `flag` in soldiers.py.
const BREAK = 1.64;
const POLE = vec2<f32>(-0.05, 0.17);

/// The flag on a man's back: larger for a bearer, dangling once it is broken.
fn hoisted(at: vec3<f32>, man: Man) -> vec3<f32> {
    var p = at;
    if man.rank == BEARER {
        p = vec3(POLE.x + (p.x - POLE.x) * 1.5, 1.15 + (p.y - 1.15) * 1.5, p.z);
    }
    if man.flag_broken && p.y > BREAK {
        // Over backwards, some further than others.
        let a = 1.9 + 0.6 * f32(roll(man.seed, 12u)) / 63.0;
        let up = p.y - BREAK;
        let out = p.z - POLE.y;
        p = vec3(p.x, BREAK + up * cos(a) - out * sin(a), POLE.y + up * sin(a) + out * cos(a));
    }
    return p;
}

@vertex
fn vertex(packed: Vertex) -> VertexOutput {
    let i = packed.instance_index;
    var v = decompress_vertex(packed, i);
    let man = man_of(i);
@if(VERTEX_COLORS) {
    let piece = u32(v.color.b * 16.0 + 0.5);
    if piece > 0u && !wears(piece, man.kit) {
        // Behind the camera, as is the rest of the face.
        var none: VertexOutput;
        none.position = vec4(0.0, 0.0, -1.0, 1.0);
        return none;
    }
}
    let at = v.uv * vec2(2048.0, 1024.0);
    let pair = u32(v.uv_b.x + 0.5);
    let bone = pair % 64u;
    if man.parted {
        let horse = of_horse(bone, at);
        if horse == (clip_now(man.stance) >= FIRST_DEATH) {
            var none: VertexOutput;
            none.position = vec4(0.0, 0.0, -1.0, 1.0);
            return none;
        }
        // Nobody holds the reins: they drop onto the mane.
        let rein = bone >= 21u && at.x > 768.0 && at.x < 896.0 && at.y > 512.0 && at.y < 576.0;
        if rein && v.position.y > 1.42 && v.position.z < -0.25 {
            v.position.y -= 0.075 * smoothstep(-0.50, -0.38, v.position.z);
        }
    }
    let rest = v.position;
    if on_flag(at) {
        let blown = flutter(fract(at.x / 256.0), fract(at.y / 512.0), man.seed);
        v.position.z += blown.x;
    @if(!PREPASS_PIPELINE || NORMAL_PREPASS_OR_DEFERRED_PREPASS) {
        // The shadow maps' vertices have no normal.
        let facing = select(-1.0, 1.0, v.normal.z > 0.0);
        v.normal = normalize(v.normal - vec3(blown.yz, 0.0) * facing);
    }
    }
    if bone == FLAG_BONE {
        v.position = hoisted(v.position, man);
    }
@if(PREPASS_PIPELINE && !NORMAL_PREPASS_OR_DEFERRED_PREPASS)
    let exact = false;
@if(!PREPASS_PIPELINE || NORMAL_PREPASS_OR_DEFERRED_PREPASS)
    let exact = man.close;
    var m = skin(v.uv_b, moment(clip_now(man.stance), time_now(man.stance)), exact);
    let fade = fade_of(man.stance);
    if fade > 0.0 {
        m = m * (1.0 - fade) + skin(v.uv_b, moment(clip_before(man.stance), time_before(man.stance)), exact) * fade;
    }
    var position = vec4(v.position, 1.0) * m;
    var look = vec2(1.0, 0.0);
    var lean = vec2(1.0, 0.0);
    // Shadows do without all this: nobody can tell.
@if(!PREPASS_PIPELINE || NORMAL_PREPASS_OR_DEFERRED_PREPASS) {
    if man.close {
        // He turns his head...
        if bone == HEAD_BONE {
            let much = man.look * (1.0 - v.uv_b.y);
            look = vec2(cos(much), sin(much));
            let neck = vec4(0.0, 1.43, 0.0, 1.0) * m;
            let p = position - neck;
            position = neck + vec3(p.x * look.x + p.z * look.y, p.y, p.z * look.x - p.x * look.y);
        }
        // ...leans from the hips...
        let much = man.lean * mix(leans(bone), leans(pair / 64u), v.uv_b.y);
        if much != 0.0 {
            lean = vec2(cos(much), sin(much));
            let p = position - vec3(0.0, 0.92, 0.0);
            position = vec3(p.x, p.y * lean.x + p.z * lean.y + 0.92, p.z * lean.x - p.y * lean.y);
        }
        // ...and stands with each foot at the height of the ground below it.
        let near = clamp(position.xz, vec2(-0.6), vec2(0.6));
        position.y += dot(man.slope, vec2(near.x, -near.y)) * (1.0 - smoothstep(0.12, 0.88, position.y));
    }
}
    let world_from_local = mesh_functions::get_world_from_local(i);

    var out: VertexOutput;
    out.world_position = mesh_functions::mesh_position_local_to_world(world_from_local, vec4(position, 1.0));
@if(VERTEX_COLORS && (!PREPASS_PIPELINE || NORMAL_PREPASS_OR_DEFERRED_PREPASS)) {
    if v.color.a > 0.01 {
        let back = normalize(world_from_local[2].xyz);
        if v.color.g > 0.25 && v.color.g < 0.75 {
            out.world_position = vec4(out.world_position.xyz + sway(v.color.a, rest, man.stance, man.seed, back), 1.0);
        } else if man.close && v.color.g < 0.25 {
            out.world_position = vec4(out.world_position.xyz + drape(v.color.a, rest, man.stance, man.seed, back, bone >= 21u), 1.0);
        }
    }
}
    out.position = position_world_to_clip(out.world_position.xyz);
@if(PREPASS_PIPELINE && UNCLIPPED_DEPTH_ORTHO_EMULATION) {
    out.unclipped_depth = out.position.z;
    out.position.z = min(out.position.z, 1.0);
}
@if(!PREPASS_PIPELINE || NORMAL_PREPASS_OR_DEFERRED_PREPASS) {
    var normal = vec4(v.normal, 0.0) * m;
    if man.close {
        normal = vec3(normal.x * look.x + normal.z * look.y, normal.y, normal.z * look.x - normal.x * look.y);
        normal = vec3(normal.x, normal.y * lean.x + normal.z * lean.y, normal.z * lean.x - normal.y * lean.y);
    }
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
        out.color.b = rest.x * 2.0;
        out.color.a = -rest.z * 2.0;
        // And how high. Nothing needs its bones any more.
        out.uv_b = vec2(rest.y, 0.0);
    } else {
        // Where on the man this is, at rest, and whether it is something he
        // holds. See `stained`.
        out.uv_b = rest.xy;
        out.color.a = rest.z;
        out.color.b = select(0.0, 1.0, bone >= 16u && bone <= 20u);
    }
}
@if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = i;
    return out;
}

/// Smooth noise in 0..1 at a point in space, a bump to the unit, and in xyz how
/// steeply it rises.
@if(!PREPASS_PIPELINE)
fn cloud(p: vec3<f32>) -> vec4<f32> {
    let i = vec3<u32>(vec3<i32>(floor(p)) + 1024);
    let f = fract(p);
    let w = f * f * (3.0 - 2.0 * f);
    let dw = 6.0 * f * (1.0 - f);
    var sum = vec4(0.0);
    for (var k = 0u; k < 8u; k++) {
        let c = vec3<u32>(k & 1u, (k >> 1u) & 1u, k >> 2u);
        let q = i + c;
        var h = (q.x * 0x9E3779B1u) ^ (q.y * 0x85EBCA6Bu) ^ (q.z * 0xC2B2AE35u);
        h = (h ^ (h >> 15u)) * 0x27D4EB2Fu;
        let v = f32((h ^ (h >> 14u)) & 0xffffu) / 65535.0;
        let up = vec3<f32>(c);
        let s = mix(1.0 - w, w, up);
        let d = (2.0 * up - 1.0) * dw;
        sum += v * vec4(d.x * s.y * s.z, s.x * d.y * s.z, s.x * s.y * d.z, s.x * s.y * s.z);
    }
    return sum;
}

/// How bloody a man is at a place on him at rest, 0 to 1: up to three wounds
/// that run down him, and the drops of others in front.
@if(!PREPASS_PIPELINE)
fn stained(rest: vec3<f32>, man: Man, held: bool, noise: f32, fine: f32) -> f32 {
    if held {
        // On blades and the wood behind them.
        return smoothstep(1.02 - 0.75 * man.wear.y, 1.22 - 0.75 * man.wear.y, 0.85 * noise + 0.15 * fine + 0.12) * step(0.02, man.wear.y);
    }
    var much = 0.0;
    for (var k = 0u; k < 3u; k++) {
        let has = man.wear.x - 0.30 * f32(k);
        if has <= 0.0 {
            break;
        }
        let a = (f32(roll(man.seed, 20u + k)) / 63.0 - 0.5) * 3.6;
        let wound = vec3(-sin(a) * 0.19, 0.62 + 0.92 * f32(roll(man.seed, 30u + k)) / 63.0, -cos(a) * 0.15);
        var d = rest - wound;
        // It runs down.
        d.y *= select(1.0, 0.42, d.y < 0.0);
        let wide = 0.045 + 0.065 * min(has * 1.6, 1.0);
        much = max(much, smoothstep(wide, wide * 0.55, length(d) + (noise - 0.5) * 0.09 + (fine - 0.5) * 0.05));
    }
    let front = smoothstep(0.05, -0.08, rest.z) * smoothstep(0.35, 0.9, rest.y);
    let drops = smoothstep(0.90 - 0.30 * man.wear.y, 0.94 - 0.30 * man.wear.y, fine * 0.7 + noise * 0.3) * front * step(0.02, man.wear.y);
    return max(much, drops);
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
    let band = pow(max(1.0 - h * h, 0.0), 18.0);
    return band * smoothstep(0.0, 0.5, dot(n, l));
}

@if(!PREPASS_PIPELINE)
@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    let who = man_of(in.instance_index);
    let man = who.seed;
    let clip = clip_now(who.stance);
    // Far away a man is a few pixels: what tells the sides apart must win over
    // dirt and dark lacquer.
    let far = smoothstep(18.0, 90.0, distance(view.world_position.xyz, in.world_position.xyz));
    let near = smoothstep(9.0, 4.0, distance(view.world_position.xyz, in.world_position.xyz));
    // The regions of the atlas are in tools/blender/atlas.py.
    let uv = in.uv;
    let at = uv * vec2(2048.0, 1024.0);
    let dpdx_uv = dpdx(uv);
    let dpdy_uv = dpdy(uv);
    var paint = textureSample(color_map, color_sampler, uv);
    // Kept as roughness, normal y, metal, normal x: BC3 stores the last best.
    let surface = textureSample(surface_map, color_sampler, uv).agrb;
    if who.side == 1u {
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
    let faded = f32(roll(man, 2u)) / 63.0 * select(1.0, 0.2, who.rank >= OFFICER);
    let dye = params.clans[who.side].rgb;
    let clan = mix(dye, vec3(dot(dye, vec3(0.30, 0.55, 0.15))) * 1.15 + 0.015, 0.28 * faded * faded) * (0.84 + 0.30 * f32(roll(man, 3u)) / 63.0) * (1.0 + 0.22 * far);
    // Some units' flags show the crest in the clan's colour on white.
    let flag = within(at, vec4(768.0, 0.0, 256.0, 512.0)) || within(at, vec4(1792.0, 0.0, 256.0, 512.0));
    if flag && roll(man, 4u) < 7u && who.rank != BEARER {
        paint = mix(vec4(0.62, 0.60, 0.53, 0.0), vec4(0.60, 0.60, 0.60, 1.0), 1.0 - paint.a);
    }
    // Lacquer, cloth and skin differ a little from man to man.
    let shade = SHADES[who.variant];

    var pbr = pbr_input_from_standard_material(in, is_front);
    // The vertex colour is baked occlusion. It is for light from the sky, but
    // a touch of it on the sunlit side brings the shapes out.
    let open = in.color.r;
    var tone = shade;
    // Whether this is lacquered iron, which can be dented.
    var armour = 0.0;
    let skin = within(at, vec4(512.0, 0.0, 256.0, 256.0)) || within(at, vec4(640.0, 768.0, 128.0, 128.0)) || within(at, vec4(832.0, 896.0, 192.0, 128.0));
    if skin {
        // Faces and hands: from pale to weathered.
        let tan = f32(roll(man, 5u)) / 63.0;
        tone = mix(vec3(1.10, 1.06, 1.02), vec3(0.62, 0.52, 0.44), tan * tan);
    } else if within(at, vec4(0.0, 0.0, 512.0, 640.0)) || within(at, vec4(512.0, 256.0, 256.0, 128.0)) || within(at, vec4(1024.0, 0.0, 512.0, 640.0)) {
        // Lacquer: mostly black, some russet, red or bare iron. Gilding stays.
        let kind = roll(man, 6u);
        var lacquer = vec3(1.0);
        if who.rank == OFFICER {
            // Kept black, as only the rich could.
            lacquer = vec3(0.75);
        } else if kind > 58u {
            lacquer = vec3(2.6, 2.9, 3.3);
        } else if kind > 49u {
            lacquer = vec3(7.5, 1.4, 0.9);
        } else if kind > 34u {
            lacquer = vec3(3.6, 1.9, 1.2);
        }
        tone = mix(lacquer, shade, smoothstep(0.03, 0.10, max(paint.r, paint.b)));
        armour = 1.0;
    } else if within(at, vec4(0.0, 640.0, 384.0, 256.0)) {
        // Trousers and neck cloths are of whatever there was: undyed, indigo,
        // bark brown, grey or bleached.
        tone = shade * CLOTHS[min(roll(man, 11u) / 11u, 4u)];
    } else if within(at, vec4(384.0, 640.0, 256.0, 256.0)) {
        armour = 1.0;
    }
    var color = mix(paint.rgb * tone, paint.rgb * clan, paint.a);
    // Green marks a horse's coat, half as much its mane and tail.
    let hair = in.color.g > 0.25;
    var metal = surface.a;
    // From afar the lacing's colour spreads over the plates between the cords.
    color = mix(color, clan * 0.62, 0.34 * far * armour * (1.0 - paint.a));
    if hair {
        metal = 0.0;
        let horse = roll(man, 13u);
        let coat = coat_of(horse);
        // No two bays are quite the same.
        let own = (0.86 + 0.28 * f32(roll(man, 14u)) / 63.0);
        if in.color.g < 0.75 {
            // Darker at the roots, where little light gets in between the locks.
            color = coat.mane * paint.rgb * 2.4 * mix(0.45, 1.10, smoothstep(0.05, 0.75, in.color.a));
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
    // What a man wears must look like what it is: lacquer black with a soft
    // gloss, cords and cloth matt and full of colour, iron and gilding bright.
    let glaze = armour * (1.0 - paint.a) * (1.0 - metal) * smoothstep(0.62, 0.42, surface.b);
    let woven = select(smoothstep(0.62, 0.82, surface.b) * (1.0 - metal), 0.0, hair || skin);
    color *= 1.0 - 0.60 * glaze;
    color *= 0.65 + 0.35 * open;
    let held = !hair && in.color.b > 0.5;
    let rest = vec3(in.uv_b, in.color.a);
    var bend = vec3(0.0);
    var blood = 0.0;
    var gloss = 0.0;
    // All this is too small to see on men far away. One noise serves both the
    // man and the splashes on his horse: another would cost every pixel.
    let own = f32(man % 97u);
    var noise = vec4(0.0, 0.0, 0.0, 0.5);
    if who.close && !flag {
        noise = cloud(select(rest * 21.0, vec3(in.color.b * 0.5, in.uv_b.x, in.color.a * 0.5) * 42.0, hair) + own);
    }
    if who.close && !hair && !flag {
        if armour > 0.5 && who.wear.w > 0.02 && far < 0.02 {
            // Scratches down to the iron, and the dents they are in.
            let scratch = cloud(rest * vec3(150.0, 26.0, 150.0) + own).w * 0.6 + noise.w * 0.4;
            let bare = smoothstep(0.86 - 0.26 * who.wear.w, 0.92 - 0.26 * who.wear.w, scratch);
            color = mix(color, vec3(0.105, 0.100, 0.095), bare * 0.85);
            metal = mix(metal, 0.75, bare);
            bend = noise.xyz * 0.30 * who.wear.w;
        }
        let blade = within(at, vec4(768.0, 576.0, 128.0, 64.0)) || within(at, vec4(768.0, 768.0, 128.0, 128.0));
        if max(who.wear.x, who.wear.y) > 0.01 && (!held || blade) {
            var fine = 0.5;
            if far < 0.15 {
                fine = cloud(rest * 95.0 + own).w;
            }
            blood = stained(rest, who, held, noise.w, fine);
            // Dark where it has dried.
            color = mix(color, mix(vec3(0.070, 0.006, 0.005), vec3(0.026, 0.007, 0.005), noise.w), blood * 0.88 * (1.0 - 0.5 * far));
            metal *= 1.0 - blood;
            gloss = blood * (1.0 - noise.w);
        }
        if skin && near > 0.0 {
            // Pores and blotches, which the atlas has no room for, and sweat.
            let pores = cloud(rest * 520.0);
            bend += pores.xyz * 0.13 * near;
            color *= 1.0 + near * (vec3(0.10, -0.06, -0.08) * (noise.w - 0.5) + 0.16 * (pores.w - 0.5));
            gloss = max(gloss, near * 0.45 * smoothstep(0.35, 0.8, noise.w + 0.1));
        }
    }
    // Mud and dust from the march: thick on the feet, thinner up to the hips.
    let world_from_local = mesh_functions::get_world_from_local(in.instance_index);
    let height = in.world_position.y - world_from_local[3].y;
    let grime = f32(roll(man, 15u)) / 63.0 * 0.6 + 0.4 * who.wear.z;
    let splash = textureSample(surface_map, color_sampler, uv * 3.0).r - 0.5;
    var dirt = clamp(smoothstep(0.35 + 0.65 * grime, 0.0, height + splash * 0.25) * (0.45 + 0.45 * grime) + 0.10 * grime + 0.22 * who.wear.z * (0.4 + 0.6 * splash * 2.0 + 0.6 * max(in.world_normal.y, 0.0)), 0.0, 0.85);
    dirt *= 1.0 - 0.45 * far;
    // Hooves throw it off, and a horse is groomed.
    dirt *= select(1.0, 0.55, hair);
    // Whoever lies on the ground is all at its height, but not all muddy.
    dirt *= select(1.0, 0.45, clip >= FIRST_DEATH);
    var sweat = 0.0;
    // Too small to see from afar, where most of them are.
    let seen = 1.0 - smoothstep(0.25, 0.55, far);
    if params.weather.y > 0.5 && seen > 0.0 {
        // What hooves throw up lands in splashes on legs and belly, and on the
        // rider's boots and the hems of his saddle cloth.
        let up = select(height, in.uv_b.x, hair);
        let place = select(in.world_position.xz - world_from_local[3].xz, in.color.ba * 0.5, hair);
        // The weave of the grime breaks up their edges.
        let spots = noise.w + 0.5 * splash;
        let blot = 0.5 + 0.5 * sin(place.y * 13.0 + own) * sin(up * 11.0 + own * 1.7 + place.x * 5.0 + 1.3 * sin(place.y * 5.0));
        let alive = select(1.0, 0.4, clip >= FIRST_DEATH && !hair);
        let reach = who.wear.z * smoothstep(1.45, 0.45, up) * alive * seen;
        dirt = max(dirt, 0.70 * smoothstep(0.88 - 0.62 * reach, 1.24 - 0.62 * reach, blot * 0.45 + spots * 0.55 + 0.18) * step(0.02, reach));
        if hair && in.color.g > 0.75 && who.lather > 0.01 {
            // Sweat darkens neck, chest and flanks first, then all of it but the legs.
            let ahead = in.color.a * 0.5;
            let aside = abs(in.color.b) * 0.5;
            let neck = smoothstep(0.22, 0.46, ahead) * smoothstep(1.15, 0.92, ahead) * smoothstep(0.80, 1.00, up);
            let flank = smoothstep(-0.62, -0.40, ahead) * smoothstep(0.35, 0.10, ahead) * smoothstep(1.34, 1.08, up) * smoothstep(0.62, 0.80, up);
            let groin = smoothstep(0.16, 0.07, aside) * smoothstep(-0.38, -0.52, ahead) * smoothstep(0.50, 0.66, up) * smoothstep(1.05, 0.90, up);
            let spot = max(max(neck, 0.85 * flank), max(groin, 0.35 * smoothstep(0.70, 0.95, up)));
            sweat = smoothstep(0.70, 1.40, spot * (0.45 + 0.95 * who.lather) + 0.55 * blot * spot + 0.1) * seen;
            // It froths where straps and reins rub, and between the legs.
            let chest = smoothstep(0.055, 0.015, abs(up - 1.075 - 0.10 * smoothstep(0.65, 0.15, ahead))) * smoothstep(0.12, 0.25, ahead) * smoothstep(0.85, 0.72, ahead);
            let rein = smoothstep(0.07, 0.02, abs(up - 1.47)) * smoothstep(0.42, 0.55, ahead) * smoothstep(0.95, 0.80, ahead);
            let girth = smoothstep(0.06, 0.02, abs(ahead - 0.31)) * smoothstep(1.20, 1.10, up) * smoothstep(0.70, 0.80, up);
            let rub = max(max(chest, 0.8 * rein), max(0.8 * girth, 0.8 * groin));
            let foam = 0.75 * smoothstep(0.80, 1.12, rub * (0.15 + 0.75 * who.lather) + 0.45 * spots) * smoothstep(0.35, 0.60, who.lather) * select(0.3, 1.0, who.close) * seen;
            color = mix(color * (1.0 - 0.42 * sweat), vec3(0.52, 0.50, 0.45), foam);
            sweat *= 1.0 - foam;
        }
    }
    color = mix(color, vec3(0.135, 0.098, 0.060) * (0.8 + 0.5 * open), dirt);
    pbr.material.base_color = vec4(color, 1.0);
    // Soaked cloth is dark, and wet armour shines.
    let wet = max(max(params.weather.x, 0.75 * sweat), who.soaked * (1.0 - smoothstep(0.75, 1.05, height)));
    pbr.material.base_color = vec4(color * (1.0 - 0.28 * wet), 1.0);
    pbr.material.perceptual_roughness = mix(mix(clamp(surface.b, 0.089, 1.0), 0.95, dirt), 0.38, gloss * 0.8) * (1.0 - 0.38 * wet);
    pbr.material.metallic = metal * (1.0 - dirt);
    if !hair {
        // White light all over would turn red cords pink and black lacquer grey.
        pbr.material.reflectance = vec3(0.5 * mix(mix(1.0, 0.80, glaze), 0.35, woven));
        pbr.material.perceptual_roughness = max(pbr.material.perceptual_roughness - (0.08 * glaze + 0.10 * metal) * (1.0 - dirt), 0.12);
    }
    if hair {
        // Most of what hair throws back has been through it and has its colour.
        // White light all over would make a brown horse look chalky.
        let hue = color / max(max(color.r, color.g), max(color.b, 0.001));
        // The long hair of mane and tail least of all: black would be grey.
        let shine = select(0.65, 0.12, in.color.g < 0.75);
        pbr.material.reflectance = 0.5 * sqrt(shine * mix(vec3(1.0), hue, 0.55));
        pbr.material.perceptual_roughness -= 0.08 * (1.0 - dirt);
    }
    // His neighbours stand in the light of his legs.
    let crowd = crowded(contact_map, color_sampler, in.world_position.xyz) * (1.0 - smoothstep(0.0, 1.35, height));
    pbr.material.base_color = vec4(pbr.material.base_color.rgb * (1.0 - 0.50 * crowd), 1.0);
    pbr.diffuse_occlusion *= open;
    // The flat light in the shade would lay a grey veil over cloth, but iron,
    // gilding and lacquer are nothing without what they mirror.
    let polish = max(pbr.material.metallic, smoothstep(0.55, 0.25, pbr.material.perceptual_roughness));
    pbr.specular_occlusion *= open * mix(0.30, 1.0, polish);
    pbr.N = bump(pbr.N, in.world_position.xyz, uv, (surface.rg - 0.5) * 2.0);
    // Good enough at any pose: dents have no direction of their own.
    pbr.N = normalize(pbr.N - bend);
    pbr.diffuse_occlusion *= shade_from(pbr.N);
    if hair {
        // A horse's belly and legs see its own shade and that of the others, not
        // the sky. Armour is dark enough without this.
        pbr.diffuse_occlusion *= mix(0.40, 0.90, smoothstep(-0.7, 0.6, pbr.N.y));
    }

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
            // White hair is bright enough as it is.
            gleam = (min(color, vec3(0.30)) * 0.90 + 0.006) * select(1.0, 0.35, in.color.g < 0.75) * light.color.rgb * view.exposure * band * shadow * open * (1.0 - dirt) * (1.0 + wet) * sun;
        }
    }
    out.color = main_pass_post_lighting_processing(pbr, vec4(lit.rgb * sun + sky + glow + gleam, lit.a));
    return out;
}
