// Lighting for ground and grass: Bevy's, without what earth and grass are too
// matte to show, the sun's highlight and the sky's reflection. They cover most
// of the picture. See `matte_light` in ground.rs.
import bevy_pbr::render::{
    clustered_forward as clustering,
    mesh_view_bindings as view_bindings,
    pbr_ambient::ambient_light,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
    pbr_types::PbrInput,
    shadows::fetch_directional_shadow,
};
@if(ATMOSPHERE)
import bevy_pbr::render::pbr_lighting::sample_transmittance_lut;

// The sky's diffuse light. Bevy declares these same bindings, but only under
// ENVIRONMENT_MAP, which ground.rs turns off.
@if(MATTE_SKY_LIGHT)
import bevy_pbr::render::mesh_view_bindings::{light_probes, view};
@if(MATTE_SKY_LIGHT)
@group(1) @binding(0) var sky_diffuse: texture_cube<f32>;
@if(MATTE_SKY_LIGHT)
@group(1) @binding(2) var sky_sampler: sampler;

/// The sky's light from a direction, blurred over half of it.
fn sky_light(n: vec3<f32>) -> vec3<f32> {
@if(MATTE_SKY_LIGHT)
    if light_probes.view_cubemap_index >= 0 {
        // Cube maps are left-handed.
        let sky = textureSampleLevel(sky_diffuse, sky_sampler, n * vec3(1.0, 1.0, -1.0), 0.0).rgb;
        return sky * light_probes.intensity_for_view * view.exposure;
    }
    return vec3(0.0);
}

/// How much light a surface in the shade gets for the way it faces: the sky
/// above is brighter than the ground below.
fn shade_from(n: vec3<f32>) -> f32 {
    return mix(0.56, 1.10, n.y * 0.5 + 0.5);
}

/// Whether lanterns, fires or shots shine here.
fn lamps_near(pbr: PbrInput, view_z: f32) -> bool {
    let at = clustering::view_fragment_cluster_index(pbr.frag_coord.xy, view_z, pbr.is_orthographic);
    let lamps = clustering::unpack_clusterable_object_index_ranges(at);
    return lamps.first_point_light_index_offset < lamps.first_spot_light_index_offset;
}

fn schlick(f90: f32, cosine: f32) -> f32 {
    return 1.0 + (f90 - 1.0) * pow(1.0 - cosine, 5.0);
}

/// What the air leaves of the sun's light; at dusk, little but red. The sun
/// itself is always above the horizon, and the field is too flat for its height
/// to matter.
fn through_air(to_sun: vec3<f32>) -> vec3<f32> {
@if(ATMOSPHERE) {
    return sample_transmittance_lut(view_bindings::atmosphere.inner_radius + 30.0, to_sun.y);
}
@else {
    return vec3(1.0);
}
}

/// Corners of a lattice with a random number each, blended.
fn lattice(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = p - i;
    let s = f * f * (3.0 - 2.0 * f);
    // Without a sine, of which there would be dozens for every pixel.
    let q = fract(vec4(i, i + 1.0) * vec4(0.1031, 0.1030, 0.1031, 0.1030));
    let k = fract((q.xzxz + 19.19) * (q.yyww + 33.33) * 1.37);
    let h = fract((k + q.xzxz * 7.13) * (k + q.yyww * 5.91 + 0.71) * 31.7);
    return mix(mix(h.x, h.y, s.x), mix(h.z, h.w, s.x), s.y);
}

/// The sun's share that passing clouds let through. Only in clear weather are
/// there gaps between them.
fn through_clouds(at: vec3<f32>) -> f32 {
@if(ATMOSPHERE) {
    let p = (at.xz + view_bindings::globals.time * vec2(6.5, 3.0)) / 190.0;
    var n = lattice(p) * 0.60 + lattice(p * 2.1 + 17.0) * 0.28;
    // The finest part only matters at the edges of clouds.
    if n > 0.40 && n < 0.66 {
        n += lattice(p * 4.7 - 9.0) * 0.12;
    }
    return mix(1.0, 0.40, smoothstep(0.52, 0.66, n));
}
@else {
    return 1.0;
}
}

/// The light that Bevy's `apply_pbr_lighting` gives a rough surface from all
/// around and from the sun, the only directional light there is. `clouds`: what
/// `through_clouds` gives here, or less than 0 to have it worked out.
fn rough_light(pbr: PbrInput, view_z: f32, clouds: f32) -> vec3<f32> {
    let color = pbr.material.base_color.rgb;
    let roughness = pbr.material.perceptual_roughness * pbr.material.perceptual_roughness;
    let n_dot_v = max(dot(pbr.N, pbr.V), 0.0001);
    var light = ambient_light(pbr.world_position, pbr.N, pbr.V, n_dot_v, color, vec3(0.0), 1.0, pbr.diffuse_occlusion);
    let sun = &view_bindings::lights.directional_lights[0];
    let to_sun = (*sun).direction_to_light.xyz;
    let n_dot_l = saturate(dot(pbr.N, to_sun));
    if view_bindings::lights.n_directional_lights > 0u && n_dot_l > 0.0 {
        let l_dot_h = saturate(dot(to_sun, normalize(to_sun + pbr.V)));
        let f90 = 0.5 + 2.0 * roughness * l_dot_h * l_dot_h;
        let shadow = fetch_directional_shadow(0u, pbr.world_position, pbr.world_normal, view_z, pbr.frag_coord.xy);
        if shadow > 0.0 {
            var open = clouds;
            if open < 0.0 {
                open = through_clouds(pbr.world_position.xyz);
            }
            light += color * (*sun).color.rgb * through_air(to_sun) * (schlick(f90, n_dot_l) * schlick(f90, n_dot_v) * n_dot_l * shadow * open / 3.14159265);
        }
    }
    return light * view_bindings::view.exposure;
}

fn matte_light(surface: PbrInput) -> vec4<f32> {
    return matte_light_under(surface, -1.0);
}

/// The same where it is known how much sun the clouds let through.
fn matte_light_under(surface: PbrInput, clouds: f32) -> vec4<f32> {
    var pbr = surface;
    pbr.diffuse_occlusion *= shade_from(pbr.N);
    let view = &view_bindings::view;
    let view_z = dot(vec4((*view).view_from_world[0].z, (*view).view_from_world[1].z, (*view).view_from_world[2].z, (*view).view_from_world[3].z), pbr.world_position);
    var out: vec4<f32>;
    if pbr.material.perceptual_roughness < 0.7 || lamps_near(pbr, view_z) {
        // Wet ground glistens.
        out = apply_pbr_lighting(pbr);
        out = vec4(out.rgb * (0.25 + 0.75 * through_clouds(pbr.world_position.xyz)), out.a);
    } else {
        out = vec4(rough_light(pbr, view_z, clouds), pbr.material.base_color.a);
    }
    out = vec4(out.rgb + pbr.material.base_color.rgb * sky_light(pbr.N) * pbr.diffuse_occlusion, out.a);
    return main_pass_post_lighting_processing(pbr, out);
}
