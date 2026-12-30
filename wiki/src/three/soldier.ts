import animationUrl from '@repo/assets/textures/soldiers_anim.ktx2?url';
import colorUrl from '@repo/assets/wiki/soldiers_color.webp?url';
import normalUrl from '@repo/assets/wiki/soldiers_normal.webp?url';
import surfaceUrl from '@repo/assets/wiki/soldiers_surface.webp?url';
import {
  BufferGeometry, Color, Mesh, MeshDepthMaterial, MeshStandardMaterial, RGBADepthPacking, SRGBColorSpace, Texture, TextureLoader, Vector2, Vector3,
  type Material, type WebGLRenderer,
} from 'three';
import { GLTFLoader } from 'three/addons/loaders/GLTFLoader.js';
import { KTX2Loader } from 'three/addons/loaders/KTX2Loader.js';
import type { Coat, Moment, UnitModel } from '../game/models';

/** Linear, as in `preview.py`: the blue side. */
const CLAN = new Color(0.03, 0.07, 0.42);
/** For men on foot, whose models have no horse. */
const NO_HORSE: Coat = { body: [1, 1, 1], points: [1, 1, 1], mane: [1, 1, 1], white: 0 };

/** The same skinning as in `soldier_model.wesl`: two bones a vertex, their matrices in the animation's rows. */
const POSE = /* glsl */ `
attribute vec2 bones;
uniform highp sampler2D animation;
uniform vec3 now;
uniform vec3 before;
uniform float fade;

mat3x4 boneAt(int index, vec3 m) {
  ivec2 a = ivec2(index * 3, int(m.x));
  ivec2 b = ivec2(index * 3, int(m.y));
  return mat3x4(
    mix(texelFetch(animation, a, 0), texelFetch(animation, b, 0), m.z),
    mix(texelFetch(animation, a + ivec2(1, 0), 0), texelFetch(animation, b + ivec2(1, 0), 0), m.z),
    mix(texelFetch(animation, a + ivec2(2, 0), 0), texelFetch(animation, b + ivec2(2, 0), 0), m.z)
  );
}

mat3x4 poseAt(vec3 m) {
  int pair = int(bones.x + 0.5);
  return boneAt(pair % 64, m) * (1.0 - bones.y) + boneAt(pair / 64, m) * bones.y;
}
`;

/** How the colours come together is the same as in `preview.py`, which made the pictures. */
const PAINT = /* glsl */ `
vec3 masks = texture2D(roughnessMap, vRoughnessMapUv).rgb;
bool hair = vColor.g > 0.25;
if (!hair) diffuseColor.rgb *= mix(vec3(1.0), clan, masks.r);
else if (vColor.g < 0.75) diffuseColor.rgb *= mane;
// Hooves and eyes have their own colour.
else {
  vec3 fur = mix(body, points, min(masks.b * 1.4, 1.0));
  // The clan's share says how soon a place turns white.
  if (white > 0.0) fur = mix(fur, vec3(1.35, 1.28, 1.17), clamp((masks.r - 0.975 + white) * 20.0, 0.0, 1.0));
  diffuseColor.rgb *= mix(fur, vec3(1.0), smoothstep(0.92, 1.0, masks.b));
}
diffuseColor.rgb *= vColor.r;
`;

/** On a horse the metal channel says where its dark points are. */
const METAL = /* glsl */ `
if (vColor.g > 0.25) metalnessFactor = 0.0;
`;

/** The triangles of what everyone has and of `wears`; the colour's blue is the part's number in sixteenths. */
function dress(geometry: BufferGeometry, wears: number[]) {
  const color = geometry.getAttribute('color');
  const index = geometry.getIndex();
  if (!color || !index) throw new Error('The model has no colours or no index');
  const worn = new Set([0, ...wears]);
  const kept: number[] = [];
  for (let i = 0; i < index.count; i += 3) {
    const corners = [index.getX(i), index.getX(i + 1), index.getX(i + 2)];
    if (corners.every((v) => worn.has(Math.round(color.getZ(v) * 16)))) kept.push(...corners);
  }
  geometry.setIndex(kept);
}

export interface Soldier {
  mesh: Mesh;
  /** Shows `now`, mixed with a share `fade` of `before`. */
  pose(now: Moment, before: Moment, fade: number): void;
  dispose(): void;
}

export async function loadSoldier(model: UnitModel, renderer: WebGLRenderer): Promise<Soldier> {
  const images = new TextureLoader();
  const ktx2 = new KTX2Loader().detectSupport(renderer);
  const file = new GLTFLoader().loadAsync(model.url);
  const textures: Promise<Texture>[] = [ktx2.loadAsync(animationUrl), ...[colorUrl, normalUrl, surfaceUrl].map((url) => images.loadAsync(url))];
  const all = Promise.all([file, Promise.all(textures)]);
  all.catch(() => textures.forEach((t) => t.then((loaded) => loaded.dispose(), () => {})));
  const [gltf, [animation, color, normal, surface]] = await all.finally(() => ktx2.dispose());
  if (!animation || !color || !normal || !surface) throw new Error('A texture is missing');

  let geometry: BufferGeometry | undefined;
  gltf.scene.traverse((o) => {
    if (o instanceof Mesh) geometry = o.geometry;
  });
  if (!geometry) throw new Error('The file has no model');
  geometry.setAttribute('bones', geometry.getAttribute('uv1'));
  dress(geometry, model.wears);

  color.colorSpace = SRGBColorSpace;
  for (const map of [color, normal, surface]) {
    map.flipY = false;
    map.anisotropy = 8;
  }
  const coat = model.coat ?? NO_HORSE;
  const uniforms = { animation: { value: animation }, now: { value: new Vector3() }, before: { value: new Vector3() }, fade: { value: 0 }, clan: { value: CLAN }, body: { value: new Color(...coat.body) }, points: { value: new Color(...coat.points) }, mane: { value: new Color(...coat.mane) }, white: { value: coat.white } };
  const posed = <M extends Material>(material: M): M => {
    material.onBeforeCompile = (shader) => {
      Object.assign(shader.uniforms, uniforms);
      shader.vertexShader = shader.vertexShader
        .replace('#include <common>', `#include <common>\n${POSE}`)
        .replace('#include <uv_vertex>', '#include <uv_vertex>\nmat3x4 skin = poseAt(now) * (1.0 - fade) + poseAt(before) * fade;')
        .replace('#include <beginnormal_vertex>', 'vec3 objectNormal = vec4(normal, 0.0) * skin;')
        .replace('#include <begin_vertex>', 'vec3 transformed = vec4(position, 1.0) * skin;');
      shader.fragmentShader = shader.fragmentShader
        .replace('#include <common>', '#include <common>\nuniform vec3 clan;\nuniform vec3 body;\nuniform vec3 points;\nuniform vec3 mane;\nuniform float white;')
        .replace('#include <color_fragment>', PAINT)
        .replace('#include <metalnessmap_fragment>', `#include <metalnessmap_fragment>\n${METAL}`);
    };
    return material;
  };
  const material = posed(
    new MeshStandardMaterial({
      map: color,
      normalMap: normal,
      // v runs down the image, the normal's y up.
      normalScale: new Vector2(1, -1),
      roughnessMap: surface,
      metalnessMap: surface,
      roughness: 1,
      metalness: 1,
      vertexColors: true,
    }),
  );
  const depth = posed(new MeshDepthMaterial({ depthPacking: RGBADepthPacking }));

  const mesh = new Mesh(geometry, material);
  mesh.customDepthMaterial = depth;
  mesh.castShadow = mesh.receiveShadow = true;
  // The box around the resting pose says nothing about where he is.
  mesh.frustumCulled = false;
  return {
    mesh,
    pose(now, before, fade) {
      uniforms.now.value.set(...now);
      uniforms.before.value.set(...before);
      uniforms.fade.value = fade;
    },
    dispose() {
      for (const d of [geometry!, material, depth, animation, color, normal, surface]) d.dispose();
    },
  };
}
