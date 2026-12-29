import {
  Box3,
  BufferAttribute,
  BufferGeometry,
  CompressedTexture,
  CustomToneMapping,
  DirectionalLight,
  Group,
  Matrix4,
  Mesh,
  MeshBasicMaterial,
  type MeshPhysicalMaterial,
  PerspectiveCamera,
  Scene as World,
  ShaderChunk,
  Vector2,
  Vector3,
  WebGLRenderer,
  type WebGLRenderTarget,
} from "three";
import { OrbitControls } from "three/addons/controls/OrbitControls.js";

import * as api from "../../lib/api";
import { createMaterial } from "./materials";
import { createNumberMaterial, projectNumber } from "./numbers";
import type { Geometry, Livery, Part, Scene, Shown } from "./scene";
import { createEnvironment, Floor } from "./studio";
import { type Slot, Textures } from "./textures";

/** What the user chose to see. */
export interface Choice {
  livery: number;
  rim: number;
  lod: number;
  wireframe: boolean;
}

export interface Hooks {
  /** Called when a selection is on screen. */
  shown(vertices: number, triangles: number): void;
  /** Called when the number of textures still to load changes. */
  loading(textures: number): void;
  problem(text: string): void;
}

/** Vertex data of one level of detail of a mesh, shared by everything that draws it. */
interface Shape {
  header: Geometry;
  attributes: Map<string, BufferAttribute>;
  index: Uint32Array;
  bones: Uint16Array | null;
  /** Sections by the bones they leave out. */
  sections: Map<string, (BufferGeometry | null)[]>;
}

/** Where the camera starts, seen from the middle of the model. */
const VIEW = new Vector3(0.72, 0.3, 1);
const FIELD_OF_VIEW = 30;

// Like the game, a filmic curve for every channel by itself. Compared to the curves of three.js it
// keeps bright paint saturated and lets orange turn yellow and blue turn cyan in the light.
ShaderChunk.tonemapping_pars_fragment = ShaderChunk.tonemapping_pars_fragment.replace(
  "vec3 CustomToneMapping( vec3 color ) { return color; }",
  `vec3 CustomToneMapping( vec3 color ) {
    color *= toneMappingExposure;
    return saturate( color * ( 2.51 * color + 0.03 ) / ( color * ( 2.43 * color + 0.59 ) + 0.14 ) );
  }`,
);

/** Draws a scene from the backend. Renders only when something changed. */
export class Viewer {
  readonly #renderer: WebGLRenderer;
  readonly #world = new World();
  readonly #camera = new PerspectiveCamera(FIELD_OF_VIEW);
  readonly #controls: OrbitControls;
  readonly #environment: WebGLRenderTarget;
  readonly #floor = new Floor();
  readonly #textures: Textures;
  readonly #materials = new Map<number, MeshPhysicalMaterial>();
  /** Race numbers by livery and level of detail. */
  readonly #numbers = new Map<string, Mesh[]>();
  readonly #wire = new MeshBasicMaterial({ color: 0x8fb8f5, wireframe: true, transparent: true, opacity: 0.35 });
  readonly #shapes = new Map<string, Promise<Shape>>();
  readonly #resize: ResizeObserver;
  #model = new Group();
  #bounds = new Box3();
  #shadow: Slot | null = null;
  /** Pixels on the right that a panel covers. */
  #covered = 0;
  /** Aspect ratio of the rest. */
  #free = 1;
  #frame = 0;
  #turn = 0;
  #disposed = false;

  constructor(
    private readonly canvas: HTMLCanvasElement,
    private readonly packageId: number,
    private readonly scene: Scene,
    private readonly hooks: Hooks,
  ) {
    this.#renderer = new WebGLRenderer({ canvas, antialias: true, powerPreference: "high-performance" });
    this.#renderer.toneMapping = CustomToneMapping;
    this.#renderer.toneMappingExposure = 0.7;
    this.#environment = createEnvironment(this.#renderer);
    this.#world.environment = this.#environment.texture;
    const sun = new DirectionalLight(0xffffff, 1.6);
    sun.position.set(4, 7, 5);
    this.#world.add(sun, this.#floor, this.#model);
    this.#textures = new Textures(packageId, this.#renderer, this.#texturesChanged, (path, error) =>
      hooks.problem(`${path}: ${api.errorText(error)}`),
    );
    if (scene.shadow) this.#shadow = this.#textures.slot(scene.shadow.texture, "value");

    this.#controls = new OrbitControls(this.#camera, canvas);
    this.#controls.enableDamping = true;
    this.#controls.dampingFactor = 0.12;
    this.#controls.zoomToCursor = true;
    this.#controls.addEventListener("change", this.invalidate);
    this.#resize = new ResizeObserver(() => this.#fit());
    // Also reports a move to a screen with another scale.
    this.#resize.observe(canvas.parentElement!, { box: "device-pixel-content-box" });
  }

  invalidate = () => {
    if (!this.#frame && !this.#disposed) this.#frame = requestAnimationFrame(this.#render);
  };

  /** Shows a selection. Resolves when its geometry is on screen; textures follow. */
  async show(choice: Choice): Promise<void> {
    const turn = ++this.#turn;
    const livery = this.scene.liveries[choice.livery]!;
    const shown = [...livery.parts, ...(livery.wheels[choice.rim] ?? [])];
    const main = this.scene.parts[shown[0]!.part]!;
    const distance = main.lods[choice.lod]?.distance ?? 0;
    const levels = shown.map(({ part }) =>
      this.scene.parts[part] === main ? choice.lod : levelAt(this.scene.parts[part]!, distance),
    );
    const loaded = await Promise.allSettled(
      shown.map(({ part }, at) => this.#shape(this.scene.parts[part]!, levels[at]!)),
    );
    if (turn !== this.#turn || this.#disposed) return;
    // A part that cannot be loaded is left out, but something has to be there.
    const shapes = loaded.map((result) => (result.status === "fulfilled" ? result.value : null));
    if (loaded.every(({ status }) => status === "rejected")) throw (loaded[0] as PromiseRejectedResult).reason;

    const model = new Group();
    let vertices = 0;
    let triangles = 0;
    shown.forEach((entry, at) => {
      const shape = shapes[at];
      if (!shape) return;
      const part = new Group();
      part.matrixAutoUpdate = false;
      part.matrix.fromArray(this.scene.parts[entry.part]!.matrix);
      vertices += shape.header.vertices;
      sectionsOf(shape, entry.hide).forEach((geometry, section) => {
        if (!geometry) return;
        triangles += geometry.index!.count / 3;
        const index = entry.materials[levels[at]!]![section]!;
        const mesh = new Mesh(geometry, choice.wireframe ? this.#wire : this.#material(index));
        mesh.renderOrder = this.scene.materials[index]!.order;
        mesh.frustumCulled = false;
        part.add(mesh);
      });
      model.add(part);
    });
    if (!choice.wireframe) {
      for (const number of this.#raceNumbers(`${choice.livery}|${choice.lod}`, livery, levels, shapes)) model.add(number);
    }

    await this.#renderer.compileAsync(model, this.#camera, this.#world);
    if (turn !== this.#turn || this.#disposed) return;
    const first = this.#bounds.isEmpty();
    this.#world.remove(this.#model);
    this.#world.add(model);
    this.#model = model;
    this.#measure(shown, shapes);
    if (first) this.reset();
    this.invalidate();
    this.hooks.shown(vertices, triangles);
  }

  /** Centres the picture in what a panel on the right leaves free. */
  cover(width: number) {
    if (width === this.#covered) return;
    this.#covered = width;
    this.#fit();
  }

  /** Puts the whole model in view. */
  reset() {
    const center = this.#bounds.getCenter(new Vector3());
    const direction = VIEW.clone().normalize();
    this.#controls.target.copy(center);
    this.#camera.position.copy(center).add(direction);
    this.#camera.lookAt(center);
    this.#camera.updateMatrixWorld();

    // The distance at which every corner of the box is inside the view.
    const vertical = Math.tan((FIELD_OF_VIEW / 360) * Math.PI);
    const horizontal = vertical * this.#free;
    const turn = new Matrix4().extractRotation(this.#camera.matrixWorldInverse);
    const { min, max } = this.#bounds;
    let distance = 0;
    for (let corner = 0; corner < 8; corner++) {
      const point = new Vector3(corner & 1 ? max.x : min.x, corner & 2 ? max.y : min.y, corner & 4 ? max.z : min.z);
      point.sub(center).applyMatrix4(turn);
      distance = Math.max(distance, point.z + Math.max(Math.abs(point.x) / horizontal, Math.abs(point.y) / vertical));
    }
    const size = this.#bounds.getSize(new Vector3()).length();
    this.#camera.position.copy(center).addScaledVector(direction, distance * 1.08);
    this.#controls.minDistance = size * 0.01;
    this.#controls.maxDistance = distance * 6;
    this.#controls.update();
    this.invalidate();
  }

  dispose() {
    this.#disposed = true;
    cancelAnimationFrame(this.#frame);
    this.#resize.disconnect();
    this.#controls.dispose();
    this.#textures.dispose();
    for (const material of this.#materials.values()) material.dispose();
    for (const number of [...this.#numbers.values()].flat()) (number.material as MeshPhysicalMaterial).dispose();
    this.#wire.dispose();
    this.#floor.dispose();
    this.#environment.dispose();
    this.#renderer.dispose();
    // Frees every buffer at once, and the context itself, of which browsers allow only a few.
    this.#renderer.forceContextLoss();
  }

  #texturesChanged = () => {
    if (this.#shadow && this.#shadow.value instanceof CompressedTexture) this.#floor.shadow = this.#shadow.value;
    this.hooks.loading(this.#textures.pending);
    this.invalidate();
  };

  #material(index: number): MeshPhysicalMaterial {
    let material = this.#materials.get(index);
    if (!material) {
      const { maxTextures } = this.#renderer.capabilities;
      material = createMaterial(this.scene.materials[index]!, this.#textures, maxTextures);
      this.#materials.set(index, material);
    }
    return material;
  }

  #raceNumbers(key: string, livery: Livery, levels: number[], shapes: (Shape | null)[]): Mesh[] {
    let numbers = this.#numbers.get(key);
    if (!numbers) {
      const sections = livery.parts.flatMap(({ part, hide, materials }, entry) => {
        const shape = shapes[entry];
        if (!shape) return [];
        const matrix = new Matrix4().fromArray(this.scene.parts[part]!.matrix);
        const level = materials[levels[entry]!]!;
        return sectionsOf(shape, hide).flatMap((geometry, section) =>
          geometry && this.scene.materials[level[section]!]?.alpha === "opaque" ? [{ geometry, matrix }] : [],
        );
      });
      numbers = livery.numbers.flatMap((number) => {
        const geometry = projectNumber(number, sections);
        return geometry ? [new Mesh(geometry, createNumberMaterial(number, this.#textures))] : [];
      });
      this.#numbers.set(key, numbers);
    }
    return numbers;
  }

  #shape({ mesh }: Part, lod: number): Promise<Shape> {
    const key = `${mesh}|${lod}`;
    let shape = this.#shapes.get(key);
    if (!shape) {
      shape = api.modelGeometry<Geometry>(this.packageId, mesh, lod).then(readShape);
      this.#shapes.set(key, shape);
      shape.catch((error) => this.hooks.problem(`${mesh}: ${api.errorText(error)}`));
    }
    return shape;
  }

  #measure(shown: Shown[], shapes: (Shape | null)[]) {
    this.#bounds.makeEmpty();
    shown.forEach(({ part }, at) => {
      const header = shapes[at]?.header;
      if (!header) return;
      const box = new Box3(new Vector3(...header.min), new Vector3(...header.max));
      this.#bounds.union(box.applyMatrix4(new Matrix4().fromArray(this.scene.parts[part]!.matrix)));
    });
    if (this.#bounds.isEmpty()) return;
    const center = this.#bounds.getCenter(new Vector3());
    const size = this.#bounds.getSize(new Vector3());
    // Soft light reaches further below something tall, but only up to a point.
    const spread = 0.3 * Math.min(size.y, Math.max(size.x, size.z));
    const radius = Math.hypot(size.x, size.z) * 1.15;
    const { shadow } = this.scene;
    this.#floor.place(
      this.#bounds.min.y - size.y * 0.002,
      shadow ? new Vector2(...shadow.center) : new Vector2(center.x, center.z),
      shadow ? new Vector2(...shadow.size) : new Vector2(size.x, size.z).addScalar(spread),
      radius,
    );
  }

  #fit() {
    const { clientWidth, clientHeight } = this.canvas.parentElement!;
    if (!clientWidth || !clientHeight) return;
    this.#renderer.setPixelRatio(window.devicePixelRatio);
    this.#renderer.setSize(clientWidth, clientHeight);
    // In a narrow view a panel may cover the model, or nothing would be left for it.
    const covered = Math.min(this.#covered, clientWidth / 3);
    this.#free = (clientWidth - covered) / clientHeight;
    // Sets the aspect ratio, too.
    this.#camera.setViewOffset(clientWidth, clientHeight, covered / 2, 0, clientWidth, clientHeight);
    // Resizing clears the canvas; without this it would stay black until the next frame.
    if (!this.#disposed) this.#draw();
  }

  #render = () => {
    this.#frame = 0;
    // Fires "change" while the damping is still moving the camera, which asks for the next frame.
    this.#controls.update();
    this.#draw();
  };

  #draw() {
    const distance = this.#camera.position.distanceTo(this.#controls.target);
    const size = this.#bounds.isEmpty() ? 1 : this.#bounds.getSize(new Vector3()).length();
    this.#camera.near = Math.max(size * 0.0005, Math.min(distance * 0.05, size * 0.05));
    this.#camera.far = distance + size * 4;
    this.#camera.updateProjectionMatrix();
    this.#renderer.render(this.#world, this.#camera);
  }
}

/** The level of detail that a part shows when the main part is seen from `distance`. */
function levelAt({ lods }: Part, distance: number): number {
  const further = distance > 0 ? lods.findIndex((lod, at) => at > 0 && lod.distance > distance) : 1;
  return Math.min(lods.length, further < 0 ? lods.length : further) - 1;
}

function readShape({ header, data }: api.Frame<Geometry>): Shape {
  const attributes = new Map<string, BufferAttribute>();
  const add = (name: string, offset: number | null, components: number) => {
    if (offset === null) return;
    const array = new Float32Array(data.buffer, data.byteOffset + offset, header.vertices * components);
    attributes.set(name, new BufferAttribute(array, components));
  };
  add("position", header.position, 3);
  add("normal", header.normal, 3);
  add("frame", header.tangent, 4);
  add("tint", header.color, 4);
  header.uv.forEach((offset, set) => add(`st${set}`, offset, 2));
  const index = new Uint32Array(data.buffer, data.byteOffset + header.index, header.indices);
  const bones =
    header.bone === null ? null : new Uint16Array(data.buffer, data.byteOffset + header.bone, header.vertices);
  if (header.normal === null) {
    const geometry = new BufferGeometry();
    geometry.setAttribute("position", attributes.get("position")!);
    geometry.setIndex(new BufferAttribute(index, 1));
    geometry.computeVertexNormals();
    attributes.set("normal", geometry.getAttribute("normal") as BufferAttribute);
  }
  return { header, attributes, index, bones, sections: new Map() };
}

/** One geometry per section, without the triangles of the hidden bones; `null` if nothing is left. */
function sectionsOf(shape: Shape, hide: string[]): (BufferGeometry | null)[] {
  const { header, attributes, index, bones } = shape;
  const hidden = new Set(hide.map((name) => header.bones.indexOf(name)));
  hidden.delete(-1);
  const key = [...hidden].sort((a, b) => a - b).join();
  let sections = shape.sections.get(key);
  if (!sections) {
    sections = header.sections.map(({ start, count }) => {
      let triangles = index.subarray(start, start + count);
      if (bones && hidden.size > 0) {
        triangles = triangles.filter((_, at) => !hidden.has(bones[triangles[at - (at % 3)]!]!));
      }
      if (triangles.length === 0) return null;
      const geometry = new BufferGeometry();
      for (const [name, attribute] of attributes) geometry.setAttribute(name, attribute);
      return geometry.setIndex(new BufferAttribute(triangles, 1));
    });
    shape.sections.set(key, sections);
  }
  return sections;
}
