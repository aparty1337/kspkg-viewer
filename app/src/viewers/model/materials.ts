import {
  DoubleSide,
  FrontSide,
  MeshPhysicalMaterial,
  ShaderChunk,
  Vector2,
  Vector3,
  Vector4,
  type WebGLProgramParametersWithUniforms,
} from "three";

import type { Color, Edit, Layer, Material, Normal, TextureMap, Value } from "./scene";
import type { Role, Slot, Textures } from "./textures";

/**
 * Turns the game's layered materials into shader code for three.js.
 *
 * The code depends on the structure of a material only; numbers and textures are uniforms, so that
 * materials with the same structure share a program.
 */
class Code {
  readonly samplers: Slot[] = [];
  readonly transforms: Vector3[] = [];
  readonly values: Vector2[] = [];
  readonly colors: Vector4[] = [];
  readonly coordinates = new Set<number>();
  readonly #names = new Map<string, number>();

  constructor(
    private readonly textures: Textures,
    private readonly maxSamplers: number,
  ) {}

  /** Gives a texture one of the few samplers. Call in order of importance. */
  reserve(map: TextureMap | null | undefined, role: Role) {
    if (!map || this.#names.has(map.texture) || this.samplers.length === this.maxSamplers) return;
    this.#names.set(map.texture, this.samplers.length);
    this.samplers.push(this.textures.slot(map.texture, role));
  }

  sample(map: TextureMap): string | null {
    const sampler = this.#names.get(map.texture);
    if (sampler === undefined) return null;
    const [a, b, c, d, e, f] = map.transform;
    const at = this.transforms.push(new Vector3(a, b, c), new Vector3(d, e, f)) - 2;
    this.coordinates.add(map.uv);
    const st = `vec3(vSt${map.uv}, 1.0)`;
    return `texture2D(map${sampler}, vec2(dot(${st}, transforms[${at}]), dot(${st}, transforms[${at + 1}])))`;
  }

  number(offset: number, scale = 0): string {
    return `values[${this.values.push(new Vector2(offset, scale)) - 1}]`;
  }

  value({ offset, scale, map }: Value): string {
    const sample = map && this.sample(map);
    if (!sample) return `${this.number(map ? offset + scale : offset)}.x`;
    const number = this.number(offset, scale);
    return `(${number}.x + ${number}.y * ${sample}.r)`;
  }

  color({ factor, map }: Color): string {
    const sample = map && this.sample(map);
    const color = `colors[${this.colors.push(new Vector4(...factor)) - 1}]`;
    return sample ? `(${color} * ${sample})` : color;
  }

  /** In tangent space. */
  normal({ map, scale, packed }: Normal): string | null {
    const sample = this.sample(map);
    return sample && `${packed ? "unpackXY" : "unpackXYZ"}(${sample}.xyz, ${this.number(scale)}.x)`;
  }

  /** `below` with a layer on top that shows with `weight`. */
  edit(below: string, { op }: Edit<unknown>, layer: string, weight: string): string {
    const result = op === "replace" ? layer : op === "multiply" ? `${below} * ${layer}` : `${below} + ${layer}`;
    return `${below} = mix(${below}, ${result}, ${weight});\n`;
  }
}

const HELPERS = `
vec3 unpackXYZ(vec3 texel, float scale) {
  vec3 n = texel * 2.0 - 1.0;
  return vec3(n.xy * scale, n.z);
}
vec3 unpackXY(vec3 texel, float scale) {
  vec2 n = (texel.xy * 2.0 - 1.0) * scale;
  return vec3(n, sqrt(max(0.0001, 1.0 - dot(n, n))));
}
// Tilts a normal the way the surface it lies on is tilted.
vec3 bend(vec3 below, vec3 n, float weight) {
  vec3 t = below + vec3(0.0, 0.0, 1.0);
  vec3 u = normalize(n) * vec3(-1.0, -1.0, 1.0);
  return normalize(mix(below, t * dot(t, u) / t.z - u, weight));
}
vec3 toView(vec3 n, vec3 normal) {
  vec3 bitangent = cross(vNormal, vFrame.xyz) * vFrame.w;
  vec3 result = vFrame.xyz * n.x + bitangent * n.y + normal * n.z;
  return dot(vFrame.xyz, vFrame.xyz) > 0.0 ? normalize(result) : normal;
}
`;

const SCALARS = ["roughness", "metalness", "occlusion", "reflectance", "clearcoat", "clearcoat_roughness"] as const;

const hasClearcoat = ({ base, layers }: Material) =>
  [base.clearcoat, ...layers.map((layer) => layer.clearcoat?.value)].some(
    (value) => value && (value.map ? value.scale > 0 : value.offset > 0),
  );

function reserveAll(code: Code, { base, splat, layers }: Material) {
  const all = <Key extends keyof Layer>(key: Key) => layers.map((layer) => layer[key]);
  code.reserve(splat?.map, "splat");
  code.reserve(base.color.map, "color");
  code.reserve(base.opacity?.map, "value");
  for (const edit of all("color")) code.reserve(edit?.value.map, "color");
  code.reserve(base.normal?.map, "normal");
  code.reserve(base.emissive?.map, "color");
  for (const key of SCALARS) code.reserve(base[key].map, "value");
  for (const normal of all("normal")) code.reserve(normal?.map, "normal");
  for (const key of SCALARS) for (const edit of all(key)) code.reserve(edit?.value.map, "value");
  code.reserve(base.clearcoat_normal?.map, "normal");
  for (const normal of all("clearcoat_normal")) code.reserve(normal?.map, "normal");
  for (const edit of all("emissive")) code.reserve(edit?.value.map, "color");
}

/** Computes every property of the surface into local variables. */
function surface(code: Code, material: Material): string {
  const { base, splat, layers, alpha, glass, opacity, vertex_occlusion } = material;
  let glsl = `vec4 color = ${code.color(base.color)};\n`;
  if (base.opacity) glsl += `color.a = ${code.value(base.opacity)};\n`;
  for (const key of SCALARS) glsl += `float ${key} = ${code.value(base[key])};\n`;
  glsl += `vec3 bump = ${(base.normal && code.normal(base.normal)) ?? "vec3(0.0, 0.0, 1.0)"};\n`;
  glsl += `vec3 coatBump = ${(base.clearcoat_normal && code.normal(base.clearcoat_normal)) ?? "vec3(0.0, 0.0, 1.0)"};\n`;
  glsl += `vec3 glow = ${base.emissive ? `${code.color(base.emissive)}.rgb` : "vec3(0.0)"};\n`;
  glsl += "bump = normalize(bump);\ncoatBump = normalize(coatBump);\nfloat baseAlpha = color.a;\n";

  if (splat) {
    const sample = splat.map && code.sample(splat.map);
    if (sample) {
      glsl += `vec3 weights = ${sample}.rgb;\nweights *= step(vec3(${code.number(splat.threshold)}.x), weights);\n`;
    } else {
      glsl += `vec3 weights = colors[${code.colors.push(new Vector4(...splat.constant, 0)) - 1}].rgb;\n`;
    }
    glsl += `weights = saturate(weights${splat.vertex ? " + vTint.rgb" : ""});\n`;
  }
  for (const layer of layers) {
    const weight = `weights[${layer.channel}]`;
    if (layer.color) glsl += code.edit("color", layer.color, code.color(layer.color.value), weight);
    for (const key of SCALARS) {
      const edit = layer[key];
      if (edit) glsl += code.edit(key, edit, code.value(edit.value), weight);
    }
    if (layer.emissive) glsl += code.edit("glow", layer.emissive, `${code.color(layer.emissive.value)}.rgb`, weight);
    const bump = layer.normal && code.normal(layer.normal);
    if (bump) glsl += `bump = bend(bump, ${bump}, ${weight});\n`;
    const coatBump = layer.clearcoat_normal && code.normal(layer.clearcoat_normal);
    if (coatBump) glsl += `coatBump = bend(coatBump, ${coatBump}, ${weight});\n`;
  }

  if (alpha === "mask") glsl += "color.a = baseAlpha;\n";
  if (opacity !== null) glsl += `color.a = ${code.number(opacity)}.x;\n`;
  if (glass) {
    glsl += `float facing = saturate(dot(normalize(vViewPosition), normalize(vNormal)) + 0.01);
color.a = mix(color.a, 1.0, saturate((1.0 - facing) * ${code.number(glass.edge)}.x));\n`;
  }
  glsl += `occlusion = mix(1.0, occlusion, ${code.number(material.occlusion)}.x);\n`;
  if (vertex_occlusion) {
    const [channel, intensity] = vertex_occlusion;
    glsl += `occlusion = saturate(occlusion * vTint[${channel}] * ${code.number(intensity)}.x);\n`;
  }
  return glsl;
}

const LIGHTING = `
#include <lights_physical_fragment>
material.specularColor = vec3(0.16 * reflectance * reflectance);
material.specularColorBlended = mix(material.specularColor, diffuseColor.rgb, metalness_);
material.specularF90 = 1.0;
#ifdef USE_CLEARCOAT
  material.clearcoat = saturate(clearcoat_);
  material.clearcoatRoughness = min(max(clearcoat_roughness, 0.045) + geometryRoughness, 1.0);
#endif
`;

const OCCLUSION = ShaderChunk.aomap_fragment
  .replace("#ifdef USE_AOMAP", "#if 1")
  .replace(/float ambientOcclusion = [^;]+;/, "float ambientOcclusion = saturate(occlusion);");

export function createMaterial(source: Material, textures: Textures, maxTextures: number): MeshPhysicalMaterial {
  // One sampler is taken by the environment.
  const code = new Code(textures, maxTextures - 1);
  reserveAll(code, source);
  // `metalness` and `clearcoat` are uniforms of three.js.
  const body = surface(code, source).replace(/\b(metalness|roughness|clearcoat)\b/g, "$1_");
  const tinted = source.splat?.vertex || source.vertex_occlusion;
  const coordinates = [...code.coordinates].sort();
  const varyings = [
    ...coordinates.map((set) => `varying vec2 vSt${set};`),
    "varying vec4 vFrame;",
    ...(tinted ? ["varying vec4 vTint;"] : []),
  ].join("\n");
  const attributes = [
    ...coordinates.map((set) => `attribute vec2 st${set};`),
    "attribute vec4 frame;",
    ...(tinted ? ["attribute vec4 tint;"] : []),
  ].join("\n");
  const copies = [
    ...coordinates.map((set) => `vSt${set} = st${set};`),
    "vFrame = vec4((modelViewMatrix * vec4(frame.xyz, 0.0)).xyz, frame.w);",
    ...(tinted ? ["vTint = tint;"] : []),
  ].join("\n");
  const uniforms = [
    ...code.samplers.map((_, at) => `uniform sampler2D map${at};`),
    `uniform vec3 transforms[${Math.max(1, code.transforms.length)}];`,
    `uniform vec2 values[${Math.max(1, code.values.length)}];`,
    `uniform vec4 colors[${Math.max(1, code.colors.length)}];`,
  ].join("\n");

  const material = new MeshPhysicalMaterial({
    clearcoat: hasClearcoat(source) || source.glass ? 1 : 0,
    side: source.double_sided ? DoubleSide : FrontSide,
    transparent: source.alpha === "blend",
    depthWrite: source.alpha !== "blend",
    alphaTest: source.alpha === "mask" ? Math.min(0.99, Math.max(0.01, source.cutoff)) : 0,
    alphaToCoverage: source.alpha === "mask",
  });
  material.name = source.name;
  material.onBeforeCompile = (shader: WebGLProgramParametersWithUniforms) => {
    code.samplers.forEach((slot, at) => (shader.uniforms[`map${at}`] = slot));
    Object.assign(shader.uniforms, {
      transforms: { value: code.transforms },
      values: { value: code.values },
      colors: { value: code.colors },
    });
    shader.vertexShader = shader.vertexShader
      .replace("#include <common>", `#include <common>\n${attributes}\n${varyings}`)
      .replace("#include <uv_vertex>", copies);
    shader.fragmentShader = shader.fragmentShader
      .replace("#include <clipping_planes_pars_fragment>", `${varyings}\n${uniforms}\n${HELPERS}`)
      .replace("#include <map_fragment>", `${body}\ndiffuseColor = color;`)
      .replace("#include <roughnessmap_fragment>", "float roughnessFactor = roughness_;")
      .replace("#include <metalnessmap_fragment>", "float metalnessFactor = saturate(metalness_);")
      .replace("#include <normal_fragment_maps>", "normal = toView(bump, normal);")
      .replace("#include <clearcoat_normal_fragment_maps>", "#ifdef USE_CLEARCOAT\nclearcoatNormal = toView(coatBump, nonPerturbedNormal);\n#endif")
      .replace("#include <emissivemap_fragment>", "totalEmissiveRadiance = glow;")
      .replace("#include <lights_physical_fragment>", LIGHTING)
      .replace("#include <aomap_fragment>", OCCLUSION);
  };
  material.customProgramCacheKey = () => `${attributes}${uniforms}${body}`;
  return material;
}
