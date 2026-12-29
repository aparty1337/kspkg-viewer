import {
  type CompressedPixelFormat,
  CompressedTexture,
  DataTexture,
  HalfFloatType,
  LinearFilter,
  LinearMipmapLinearFilter,
  NoColorSpace,
  RED_GREEN_RGTC2_Format,
  RED_RGTC1_Format,
  RepeatWrapping,
  RGB_BPTC_UNSIGNED_Format,
  RGBA_BPTC_Format,
  RGBA_S3TC_DXT1_Format,
  RGBA_S3TC_DXT5_Format,
  SRGBColorSpace,
  type Texture,
  UnsignedByteType,
  type WebGLRenderer,
} from "three";

import * as api from "../../lib/api";

/** What a texture is for; decides what stands in for it until it is there, and how large it gets. */
export type Role = "color" | "splat" | "normal" | "value" | "decal";

/** Holds the current texture, as three.js uniforms do. */
export interface Slot {
  value: Texture;
}

const MAX_SIDE: Record<Role, number> = { color: 2048, splat: 2048, normal: 1024, value: 1024, decal: 2048 };
const PARALLEL = 4;

const FORMATS: Record<Exclude<api.Encoding, "rgba8">, CompressedPixelFormat> = {
  bc1: RGBA_S3TC_DXT1_Format,
  bc3: RGBA_S3TC_DXT5_Format,
  bc4: RED_RGTC1_Format,
  bc5: RED_GREEN_RGTC2_Format,
  bc6h: RGB_BPTC_UNSIGNED_Format,
  bc7: RGBA_BPTC_Format,
};

const plain = (r: number, g: number, b: number, a = 255) => {
  const texture = new DataTexture(new Uint8Array([r, g, b, a]), 1, 1);
  texture.needsUpdate = true;
  return texture;
};

function build({ header, data }: api.Frame<api.TextureHeader>): Texture {
  const mips = header.levels.map(({ width, height, offset, length }) => ({
    data: data.subarray(offset, offset + length),
    width,
    height,
  }));
  const { width, height } = mips[0]!;
  let texture: Texture;
  if (header.encoding === "rgba8") {
    const pixels = new DataTexture(mips[0]!.data, width, height);
    pixels.generateMipmaps = true;
    texture = pixels;
  } else {
    texture = new CompressedTexture(mips, width, height, FORMATS[header.encoding]);
    texture.type = header.encoding === "bc6h" ? HalfFloatType : UnsignedByteType;
  }
  texture.colorSpace = header.srgb ? SRGBColorSpace : NoColorSpace;
  texture.wrapS = texture.wrapT = RepeatWrapping;
  texture.minFilter = header.encoding === "rgba8" || mips.length > 1 ? LinearMipmapLinearFilter : LinearFilter;
  texture.magFilter = LinearFilter;
  texture.needsUpdate = true;
  return texture;
}

/** Loads textures in the background, a few at a time, each one once. */
export class Textures {
  readonly #placeholders: Record<Role, Texture> = {
    color: plain(128, 128, 128),
    // The red layer is the paint.
    splat: plain(255, 0, 0),
    normal: plain(128, 128, 255),
    value: plain(255, 255, 255),
    decal: plain(255, 255, 255, 0),
  };
  readonly #loaded = new Map<string, { texture: Texture | null; slots: Slot[] }>();
  readonly #queue: { path: string; role: Role }[] = [];
  readonly #anisotropy: number;
  #running = 0;
  #disposed = false;

  constructor(
    private readonly packageId: number,
    private readonly renderer: WebGLRenderer,
    private readonly changed: () => void,
    private readonly failed: (path: string, error: unknown) => void,
  ) {
    this.#anisotropy = Math.min(8, renderer.capabilities.getMaxAnisotropy());
  }

  get pending(): number {
    return this.#queue.length + this.#running;
  }

  /** A slot that shows the texture as soon as it is loaded. */
  slot(path: string, role: Role): Slot {
    const key = path.toLowerCase();
    let entry = this.#loaded.get(key);
    if (!entry) {
      entry = { texture: null, slots: [] };
      this.#loaded.set(key, entry);
      this.#queue.push({ path, role });
      // Lets the caller ask for everything it needs before the first request goes out.
      queueMicrotask(() => this.#next());
    }
    const slot = { value: entry.texture ?? this.#placeholders[role] };
    if (!entry.texture) entry.slots.push(slot);
    return slot;
  }

  dispose() {
    this.#disposed = true;
    this.#queue.length = 0;
    for (const { texture } of this.#loaded.values()) texture?.dispose();
    for (const texture of Object.values(this.#placeholders)) texture.dispose();
  }

  #next() {
    // Colours and where they go make the biggest difference, so they come first.
    while (this.#running < PARALLEL && this.#queue.length > 0) {
      const colored = this.#queue.findIndex(({ role }) => role === "color" || role === "splat");
      const [{ path, role }] = this.#queue.splice(Math.max(0, colored), 1) as [{ path: string; role: Role }];
      this.#running++;
      void this.#load(path, role).finally(() => {
        this.#running--;
        if (this.#disposed) return;
        this.#next();
        this.changed();
      });
    }
  }

  async #load(path: string, role: Role) {
    try {
      const frame = await api.texture(this.packageId, path, { maxSide: MAX_SIDE[role], allMips: true });
      if (this.#disposed) return;
      const texture = build(frame);
      texture.anisotropy = this.#anisotropy;
      this.renderer.initTexture(texture);
      const entry = this.#loaded.get(path.toLowerCase())!;
      entry.texture = texture;
      for (const slot of entry.slots) slot.value = texture;
      entry.slots = [];
    } catch (error) {
      if (!this.#disposed) this.failed(path, error);
    }
  }
}
