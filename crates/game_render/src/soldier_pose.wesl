// Vertex shader for soldiers: bends the rigid model at its joints.
//
// UV.x names the body part, UV.y is the height of the joint it turns about, and
// the mesh tag holds what the soldier is doing. See soldier_anim.rs for both.
// Models face -Z, so a positive turn about X swings a hanging limb forwards.
import bevy_pbr::render::{mesh_functions, view_transformations::position_world_to_clip};

@if(PREPASS_PIPELINE)
import bevy_pbr::prepass::io::{Vertex, VertexOutput, decompress_vertex};
@else
import bevy_pbr::render::forward_io::{Vertex, VertexOutput, decompress_vertex};

const TAU: f32 = 6.2831853;
const HIP: f32 = 0.84;

struct Pose {
    position: vec3<f32>,
    normal: vec3<f32>,
}

/// Turns a point about a line parallel to X through `joint` (y, z).
fn turn(p: Pose, joint: vec2<f32>, angle: f32) -> Pose {
    let c = cos(angle);
    let s = sin(angle);
    let d = p.position.yz - joint;
    return Pose(
        vec3(p.position.x, joint.x + d.x * c - d.y * s, joint.y + d.x * s + d.y * c),
        vec3(p.normal.x, p.normal.y * c - p.normal.z * s, p.normal.y * s + p.normal.z * c),
    );
}

/// Limbs of a dying soldier. `t` runs from 0 to 1; the instance transform
/// topples the body as a whole.
fn fallen(start: Pose, part: u32, joint: f32, t: f32, mounted: bool) -> Pose {
    var p = start;
    let limp = smoothstep(0.1, 0.8, t);
    if mounted {
        // The horse draws its legs in.
        if part >= 6u && part <= 9u {
            let front = part <= 7u;
            let near = f32(part & 1u);
            p = turn(p, vec2(joint, select(0.6, -0.6, front)), select(-0.5, 0.6, front) * limp * (0.5 + near));
        }
        return p;
    }
    // The knees give way first; seen from outside, the legs shorten.
    let buckle = 0.3 * smoothstep(0.0, 0.35, t) * (1.0 - smoothstep(0.45, 0.85, t));
    if part == 1u || part == 2u {
        let side = select(1.0, -1.0, part == 1u);
        p.position.x += side * (HIP - p.position.y) * 0.28 * limp;
        p.position.y *= 1.0 - buckle;
        return p;
    }
    // Weapons end up along the body, so they lie on the ground with it.
    let shoulder = vec2(joint, 0.0);
    if part == 3u || part == 5u {
        p = turn(p, shoulder, 1.5 * limp);
    } else if part == 4u {
        p = turn(p, shoulder, 0.75 * limp);
    } else if part == 10u {
        p.position.z += 0.35 * limp;
    }
    p.position.y -= HIP * buckle;
    return p;
}

fn pose(position: vec3<f32>, normal: vec3<f32>, uv: vec2<f32>, tag: u32) -> Pose {
    var p = Pose(position, normal);
    if tag == 0u {
        return p;
    }
    let part = u32(uv.x + 0.5);
    let mounted = (tag & 0x04000000u) != 0u;
    if (tag & 0x08000000u) != 0u {
        return fallen(p, part, uv.y, f32(tag & 0xffu) / 255.0, mounted);
    }
    let phase = f32(tag & 0xffu) / 256.0 * TAU;
    let stride = f32((tag >> 8u) & 63u) / 63.0 * 0.9;
    let attack = f32((tag >> 14u) & 63u) / 63.0;
    let fire = f32((tag >> 20u) & 63u) / 63.0;

    // Legs. Opposite legs, and a horse's diagonal pairs, are half a stride apart.
    if part == 1u || part == 2u || (part >= 6u && part <= 9u) {
        let second = part == 2u || part == 7u || part == 8u;
        let beat = phase + select(0.0, 0.5 * TAU, second);
        let z = select(0.0, select(0.6, -0.6, part <= 7u), part >= 6u);
        p = turn(p, vec2(uv.y, z), sin(beat) * stride);
        // The foot clears the ground on its way forward.
        p.position.y += max(cos(beat), 0.0) * stride * 0.16;
        return p;
    }

    // Wind up, strike, recover.
    let wind = smoothstep(0.0, 0.22, attack) * (1.0 - smoothstep(0.25, 0.45, attack));
    let strike = smoothstep(0.25, 0.45, attack) * (1.0 - smoothstep(0.6, 1.0, attack));
    let recoil = smoothstep(0.0, 0.08, fire) * (1.0 - smoothstep(0.15, 1.0, fire));

    // Arms and whatever they hold.
    let shoulder = vec2(uv.y, 0.0);
    if part == 3u {
        p.position.z += 0.25 * wind - 0.55 * strike;
    } else if part == 4u {
        p = turn(p, shoulder, 1.3 * wind - 0.75 * strike);
    } else if part == 5u || part == 10u {
        p = turn(p, shoulder, 0.16 * recoil);
        p.position.z += 0.10 * recoil;
    }
    // A slight swing of the arms with the step.
    if (part >= 3u && part <= 5u) || part == 10u {
        p = turn(p, shoulder, sin(phase * 2.0) * stride * 0.06);
    }

    if mounted {
        p.position.y += sin(phase * 2.0) * stride * 0.10;
        // Only the rider leans into a blow (UV.y is 0 on the horse).
        if uv.y > 0.0 {
            p = turn(p, vec2(HIP + 1.05, 0.0), 0.08 * wind - 0.22 * strike);
        }
    } else {
        p = turn(p, vec2(HIP, 0.0), 0.10 * wind - 0.28 * strike - 0.14 * stride);
        p.position.y -= abs(sin(phase)) * stride * 0.07;
    }
    return p;
}

@vertex
fn vertex(packed: Vertex) -> VertexOutput {
    let i = packed.instance_index;
    let v = decompress_vertex(packed, i);
    var normal = vec3(0.0, 1.0, 0.0);
@if(!PREPASS_PIPELINE || NORMAL_PREPASS_OR_DEFERRED_PREPASS)
    normal = v.normal;
    let posed = pose(v.position, normal, v.uv, mesh_functions::get_tag(i));
    let world_from_local = mesh_functions::get_world_from_local(i);

    var out: VertexOutput;
    out.world_position = mesh_functions::mesh_position_local_to_world(world_from_local, vec4(posed.position, 1.0));
    out.position = position_world_to_clip(out.world_position.xyz);
@if(PREPASS_PIPELINE && UNCLIPPED_DEPTH_ORTHO_EMULATION) {
    out.unclipped_depth = out.position.z;
    out.position.z = min(out.position.z, 1.0);
}
@if(!PREPASS_PIPELINE || NORMAL_PREPASS_OR_DEFERRED_PREPASS)
    out.world_normal = mesh_functions::mesh_normal_local_to_world(posed.normal, i);
    out.uv = v.uv;
@if(VERTEX_COLORS)
    out.color = v.color;
@if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = i;
    return out;
}
