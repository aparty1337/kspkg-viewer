import {
  BufferAttribute,
  BufferGeometry,
  Euler,
  Matrix4,
  Mesh,
  MeshPhysicalMaterial,
  Vector2,
  Vector3,
  Vector4,
  type WebGLProgramParametersWithUniforms,
} from "three";
import { DecalGeometry } from "three/addons/geometries/DecalGeometry.js";

import type { RaceNumber } from "./scene";
import type { Textures } from "./textures";

const MAX_DIGITS = 4;
/** Surfaces turned further away than this (as a cosine) do not get the decal. */
const MIN_FACING = 0.2;
/** Turns the axes of `DecalGeometry` (X right, Y up, seen along -Z) into the game's (X right, -Z up, along -Y). */
const AXES = new Matrix4().makeRotationX(-Math.PI / 2);

const DIGITS = `
vec2 at = vec2(vDecal.x, 1.0 - vDecal.y);
vec4 paper = hasBackground ? texture2D(background, at) : vec4(0.0);
float ink = 0.0;
for (int i = 0; i < count; i++) {
  vec2 inside = (at * 1024.0 - start - vec2(float(i) * advance, 0.0)) / size;
  vec2 cell = vec2(mod(digits[i], 8.0), floor(digits[i] / 8.0));
  vec2 st = (cell + clamp(inside, 0.0, 1.0)) / vec2(8.0, 2.0);
  vec2 texels = 1024.0 / size / vec2(8.0, 2.0);
  // The coordinates jump at the edges of a digit, so their own derivatives are of no use.
  float covered = textureGrad(font, st, dFdx(at) * texels, dFdy(at) * texels).a;
  if (all(greaterThanEqual(inside, vec2(0.0))) && all(lessThanEqual(inside, vec2(1.0)))) ink = max(ink, covered);
}
diffuseColor = vec4(mix(paper.rgb, ink_color.rgb, ink * ink_color.a), max(paper.a, ink * ink_color.a));
`;

/** Draws one race number onto whatever it is projected on. */
export function createNumberMaterial(number: RaceNumber, textures: Textures): MeshPhysicalMaterial {
  const digits = [...number.digits, ...Array<number>(MAX_DIGITS).fill(0)].slice(0, MAX_DIGITS);
  const uniforms = {
    font: textures.slot(number.font, "decal"),
    background: textures.slot(number.background ?? number.font, "decal"),
    hasBackground: { value: number.background !== null },
    digits: { value: digits },
    count: { value: number.digits.length },
    ink_color: { value: new Vector4(...number.color) },
    size: { value: new Vector2(...number.size) },
    start: { value: new Vector2(...number.start) },
    advance: { value: number.advance },
  };
  const material = new MeshPhysicalMaterial({
    roughness: 0.4,
    clearcoat: 1,
    transparent: true,
    depthWrite: false,
    polygonOffset: true,
    polygonOffsetFactor: -4,
    polygonOffsetUnits: -4,
  });
  material.onBeforeCompile = (shader: WebGLProgramParametersWithUniforms) => {
    Object.assign(shader.uniforms, uniforms);
    shader.vertexShader = shader.vertexShader
      .replace("#include <common>", "#include <common>\nvarying vec2 vDecal;")
      .replace("#include <uv_vertex>", "vDecal = uv;");
    shader.fragmentShader = shader.fragmentShader
      .replace(
        "#include <clipping_planes_pars_fragment>",
        `varying vec2 vDecal;
        uniform sampler2D font, background;
        uniform bool hasBackground;
        uniform float digits[${MAX_DIGITS}];
        uniform int count;
        uniform vec4 ink_color;
        uniform vec2 size, start;
        uniform float advance;`,
      )
      .replace("#include <map_fragment>", DIGITS);
  };
  material.customProgramCacheKey = () => "number";
  return material;
}

/** The surface below a decal, cut out of `sections` and placed in the world; `null` if there is none. */
export function projectNumber(number: RaceNumber, sections: { geometry: BufferGeometry; matrix: Matrix4 }[]) {
  const box = new Matrix4().fromArray(number.matrix).multiply(AXES);
  const toBox = new Matrix4();
  const corners = [new Vector3(), new Vector3(), new Vector3()] as const;
  const [ab, ac] = [new Vector3(), new Vector3()];
  const positions: number[] = [];
  const normals: number[] = [];
  const normal = new Vector3();
  for (const { geometry, matrix } of sections) {
    toBox.copy(box).invert().multiply(matrix);
    const position = geometry.getAttribute("position");
    const shading = geometry.getAttribute("normal");
    const index = geometry.index!;
    for (let at = 0; at < index.count; at += 3) {
      corners.forEach((corner, side) =>
        corner.fromBufferAttribute(position, index.getX(at + side)).applyMatrix4(toBox),
      );
      const outside = (["x", "y", "z"] as const).some(
        (axis) => corners.every((corner) => corner[axis] > 0.5) || corners.every((corner) => corner[axis] < -0.5),
      );
      if (outside) continue;
      ab.subVectors(corners[1], corners[0]);
      ac.subVectors(corners[2], corners[0]);
      if (ab.cross(ac).normalize().z < MIN_FACING) continue;
      for (let side = 0; side < 3; side++) {
        const vertex = index.getX(at + side);
        positions.push(...ac.fromBufferAttribute(position, vertex).applyMatrix4(matrix).toArray());
        normals.push(...normal.fromBufferAttribute(shading, vertex).transformDirection(matrix).toArray());
      }
    }
  }
  if (positions.length === 0) return null;
  const surface = new BufferGeometry();
  surface.setAttribute("position", new BufferAttribute(new Float32Array(positions), 3));
  surface.setAttribute("normal", new BufferAttribute(new Float32Array(normals), 3));
  const [place, size] = [new Vector3(), new Vector3()];
  const turn = new Matrix4().extractRotation(box);
  place.setFromMatrixPosition(box);
  size.setFromMatrixScale(box);
  return new DecalGeometry(new Mesh(surface), place, new Euler().setFromRotationMatrix(turn), size);
}
