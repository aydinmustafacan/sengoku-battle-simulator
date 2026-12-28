import {
  AgXToneMapping, Color, DirectionalLight, Mesh, PerspectiveCamera, PlaneGeometry, PMREMGenerator, Scene, ShadowMaterial, Spherical, Timer, Vector3, WebGLRenderer,
} from 'three';
import { OrbitControls } from 'three/addons/controls/OrbitControls.js';
import { momentOf, type Moment, type Step, type UnitModel } from '../game/models';
import { loadSoldier } from './soldier';

/** Seconds to go from one clip to the next. */
const FADE = 0.18;
const TURN: Partial<Record<string, number>> = { ArrowLeft: -0.2, ArrowRight: 0.2 };

export interface Stage {
  play(steps: Step[]): void;
  dispose(): void;
}

/**
 * Puts a soldier on the canvas, first seen as in his picture: camera and light
 * are those of `wiki.py`, whose z is this one's y and whose y is its -z.
 */
export async function openStage(canvas: HTMLCanvasElement, model: UnitModel, mounted: boolean, steps: Step[], still: boolean): Promise<Stage> {
  const renderer = new WebGLRenderer({ canvas, antialias: true, alpha: true });
  let soldier;
  try {
    soldier = await loadSoldier(model, renderer);
  } catch (e) {
    renderer.dispose();
    throw e;
  }
  renderer.toneMapping = AgXToneMapping;
  renderer.toneMappingExposure = 2 ** 1.1;
  renderer.shadowMap.enabled = true;

  const scene = new Scene();
  scene.add(soldier.mesh);
  const sky = new Scene();
  sky.background = new Color(0.45, 0.55, 0.7);
  const baker = new PMREMGenerator(renderer);
  const light = baker.fromScene(sky);
  baker.dispose();
  scene.environment = light.texture;
  // Less than in Blender, where the man's own shape keeps much of it off him.
  scene.environmentIntensity = 0.4;
  const sun = new DirectionalLight(0xffffff, 4);
  sun.position.set(-0.507, 0.616, -0.604).multiplyScalar(12);
  sun.castShadow = true;
  sun.shadow.mapSize.set(2048, 2048);
  sun.shadow.normalBias = 0.01;
  Object.assign(sun.shadow.camera, { left: -3.5, right: 3.5, top: 3.5, bottom: -3.5, near: 1, far: 25 });
  scene.add(sun);
  const ground = new Mesh(new PlaneGeometry(30, 30), new ShadowMaterial({ opacity: 0.35 }));
  ground.rotation.x = -Math.PI / 2;
  ground.receiveShadow = true;
  scene.add(ground);

  const camera = new PerspectiveCamera((2 * Math.atan(0.18) * 180) / Math.PI, 1, 0.1, 60);
  const [height, far, yaw] = mounted ? [1.42, 9.6, 0.55] : [1.17, 7.8, 0.35];
  const controls = new OrbitControls(camera, canvas);
  controls.target.set(0, height, -0.35);
  camera.position.setFromSpherical(new Spherical(far, Math.PI / 2 - 0.06, Math.PI - yaw)).add(controls.target);
  controls.enablePan = false;
  controls.enableDamping = !still;
  controls.minDistance = 1.5;
  controls.maxDistance = far * 1.4;
  controls.maxPolarAngle = Math.PI / 2;
  controls.update();
  const up = new Vector3(0, 1, 0);
  const onKey = (e: KeyboardEvent) => {
    const angle = TURN[e.key];
    if (angle === undefined) return;
    e.preventDefault();
    camera.position.sub(controls.target).applyAxisAngle(up, angle).add(controls.target);
  };
  canvas.addEventListener('keydown', onKey);

  const resize = () => {
    const { clientWidth: w, clientHeight: h } = canvas;
    if (!w || !h) return;
    renderer.setPixelRatio(Math.min(devicePixelRatio, 2));
    renderer.setSize(w, h, false);
    camera.aspect = w / h;
    camera.updateProjectionMatrix();
  };
  const observer = new ResizeObserver(resize);
  observer.observe(canvas);
  resize();

  let at = 0;
  let time = still ? 0.23 : 0;
  let since = FADE;
  let before: Moment = momentOf(steps[0]!, time);
  let shown = before;
  // Someone who wants less motion sees him move only on request.
  let moving = !still;
  const next = (step: number) => {
    at = step;
    time = since = 0;
    before = shown;
  };
  const timer = new Timer();
  timer.connect(document);
  renderer.setAnimationLoop((now) => {
    timer.update(now);
    if (moving) {
      const dt = Math.min(timer.getDelta(), 0.1);
      time += dt;
      since += dt;
    }
    if (steps.length > 1 && time >= steps[at]!.seconds) next((at + 1) % steps.length);
    shown = momentOf(steps[at]!, time);
    soldier.pose(shown, before, Math.max(0, 1 - since / FADE));
    controls.update();
    renderer.render(scene, camera);
  });

  return {
    play(others) {
      steps = others;
      moving = true;
      next(0);
    },
    dispose() {
      renderer.setAnimationLoop(null);
      canvas.removeEventListener('keydown', onKey);
      observer.disconnect();
      timer.dispose();
      controls.dispose();
      soldier.dispose();
      ground.geometry.dispose();
      ground.material.dispose();
      sun.dispose();
      light.dispose();
      renderer.dispose();
    },
  };
}
