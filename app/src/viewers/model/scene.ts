/** What the backend says about a model; mirrors `formats::model`. */

export interface Scene {
  parts: Part[];
  materials: Material[];
  rims: { name: string }[];
  liveries: Livery[];
  livery: number;
  shadow: { texture: string; center: [number, number]; size: [number, number] } | null;
  problems: string[];
}

export interface Part {
  mesh: string;
  /** Column-major. */
  matrix: number[];
  lods: Lod[];
}

export interface Lod {
  distance: number;
  vertices: number;
  triangles: number;
}

export interface Livery {
  path: string;
  name: string;
  version: string;
  thumbnail: string | null;
  rim: number;
  parts: Shown[];
  /** Rims and tyres for every entry of `Scene.rims`. */
  wheels: Shown[][];
  numbers: RaceNumber[];
}

/** A race number to project onto the car; see `formats::model::Number`. */
export interface RaceNumber {
  matrix: number[];
  digits: number[];
  font: string;
  background: string | null;
  color: Vector4;
  size: [width: number, height: number];
  start: [left: number, top: number];
  advance: number;
}

export interface Shown {
  part: number;
  hide: string[];
  /** Material index by level of detail and section. */
  materials: number[][];
}

export interface Material {
  name: string;
  shader: string;
  alpha: "opaque" | "mask" | "blend";
  cutoff: number;
  opacity: number | null;
  occlusion: number;
  double_sided: boolean;
  order: number;
  base: Surface;
  splat: Splat | null;
  layers: Layer[];
  glass: { edge: number } | null;
  vertex_occlusion: [channel: number, intensity: number] | null;
}

export interface Surface {
  color: Color;
  opacity: Value | null;
  normal: Normal | null;
  roughness: Value;
  metalness: Value;
  occlusion: Value;
  reflectance: Value;
  clearcoat: Value;
  clearcoat_roughness: Value;
  clearcoat_normal: Normal | null;
  emissive: Color | null;
}

export type Vector4 = [number, number, number, number];

export interface Color {
  factor: Vector4;
  map: TextureMap | null;
}

export interface Value {
  offset: number;
  scale: number;
  map: TextureMap | null;
}

export interface Normal {
  map: TextureMap;
  scale: number;
  packed: boolean;
}

/** A texture with the transform of its coordinates: `u' = m0 u + m1 v + m2`, `v' = m3 u + m4 v + m5`. */
export interface TextureMap {
  texture: string;
  uv: number;
  transform: [number, number, number, number, number, number];
}

export interface Splat {
  map: TextureMap | null;
  constant: [number, number, number];
  vertex: boolean;
  threshold: number;
}

export interface Edit<T> {
  op: "replace" | "multiply" | "add";
  value: T;
}

export interface Layer {
  channel: number;
  color: Edit<Color> | null;
  roughness: Edit<Value> | null;
  metalness: Edit<Value> | null;
  occlusion: Edit<Value> | null;
  reflectance: Edit<Value> | null;
  clearcoat: Edit<Value> | null;
  clearcoat_roughness: Edit<Value> | null;
  emissive: Edit<Color> | null;
  normal: Normal | null;
  clearcoat_normal: Normal | null;
}

/** Offsets are bytes into the payload. */
export interface Geometry {
  vertices: number;
  position: number;
  normal: number | null;
  tangent: number | null;
  uv: (number | null)[];
  color: number | null;
  bone: number | null;
  bones: string[];
  index: number;
  indices: number;
  sections: { name: string; start: number; count: number }[];
  min: [number, number, number];
  max: [number, number, number];
}
