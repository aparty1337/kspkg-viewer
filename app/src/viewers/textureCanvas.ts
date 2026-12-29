import type { Encoding, Frame, TextureHeader } from "../lib/api";

export interface Look {
  /** Which channels are shown; a single one is shown in grey. */
  channels: [boolean, boolean, boolean, boolean];
  /** Exposure in stops. */
  exposure: number;
}

const VERTEX = `#version 300 es
out vec2 uv;
void main() {
  uv = vec2(gl_VertexID & 1, gl_VertexID >> 1);
  gl_Position = vec4(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0);
}`;

const FRAGMENT = `#version 300 es
precision highp float;
uniform sampler2D image;
uniform bvec4 channels;
uniform float gain;
uniform bool srgb;
uniform int components;
uniform vec2 used;
in vec2 uv;
out vec4 color;

vec3 encode(vec3 c) {
  return mix(c * 12.92, 1.055 * pow(max(c, 0.0), vec3(1.0 / 2.4)) - 0.055, step(0.0031308, c));
}

void main() {
  vec4 texel = texture(image, uv * used);
  if (components == 1) texel = vec4(texel.rrr, 1.0);
  if (components == 2) texel = vec4(texel.rg, 0.0, 1.0);
  texel.rgb *= gain;
  if (srgb) texel.rgb = encode(clamp(texel.rgb, 0.0, 1.0));
  float alpha = channels.a ? texel.a : 1.0;
  ivec3 on = ivec3(channels.rgb);
  int count = on.r + on.g + on.b;
  vec3 rgb = count == 1 ? vec3(dot(texel.rgb, vec3(on))) : texel.rgb * vec3(on);
  if (count == 0) { rgb = vec3(texel.a); alpha = 1.0; }
  color = vec4(clamp(rgb, 0.0, 1.0) * alpha, alpha);
}`;

const COMPONENTS: Partial<Record<Encoding, number>> = { bc4: 1, bc5: 2 };

/** Shows textures in the GPU's own formats. */
export class TextureCanvas {
  readonly #gl: WebGL2RenderingContext;
  readonly #program: WebGLProgram;
  #texture: WebGLTexture | null = null;
  #header: TextureHeader | null = null;
  /** Part of the texture that holds the image. */
  #used: [number, number] = [1, 1];

  constructor(private readonly canvas: HTMLCanvasElement) {
    const gl = canvas.getContext("webgl2", { premultipliedAlpha: true, antialias: false });
    if (!gl) throw new Error("WebGL 2 is not available");
    this.#gl = gl;
    this.#program = gl.createProgram();
    for (const [type, source] of [
      [gl.VERTEX_SHADER, VERTEX],
      [gl.FRAGMENT_SHADER, FRAGMENT],
    ] as const) {
      const shader = gl.createShader(type)!;
      gl.shaderSource(shader, source);
      gl.compileShader(shader);
      gl.attachShader(this.#program, shader);
      gl.deleteShader(shader);
    }
    gl.linkProgram(this.#program);
    if (!gl.getProgramParameter(this.#program, gl.LINK_STATUS)) {
      throw new Error(gl.getProgramInfoLog(this.#program) ?? "shader error");
    }
  }

  load({ header, data }: Frame<TextureHeader>) {
    const gl = this.#gl;
    const level = header.levels[0]!;
    const pixels = data.subarray(level.offset, level.offset + level.length);
    gl.deleteTexture(this.#texture);
    this.#texture = gl.createTexture();
    this.#header = header;
    gl.bindTexture(gl.TEXTURE_2D, this.#texture);
    for (const side of [gl.TEXTURE_WRAP_S, gl.TEXTURE_WRAP_T]) gl.texParameteri(gl.TEXTURE_2D, side, gl.CLAMP_TO_EDGE);
    for (const filter of [gl.TEXTURE_MIN_FILTER, gl.TEXTURE_MAG_FILTER]) {
      gl.texParameteri(gl.TEXTURE_2D, filter, gl.NEAREST);
    }
    this.#used = [1, 1];
    if (header.encoding === "rgba8") {
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, level.width, level.height, 0, gl.RGBA, gl.UNSIGNED_BYTE, pixels);
    } else {
      // D3D-backed drivers want whole blocks at the top level, so small mips are padded.
      const [width, height] = [level.width, level.height].map((side) => Math.ceil(side / 4) * 4) as [number, number];
      gl.compressedTexImage2D(gl.TEXTURE_2D, 0, this.#format(header.encoding), width, height, 0, pixels);
      this.#used = [level.width / width, level.height / height];
    }
    const error = gl.getError();
    if (error) throw new Error(`the GPU refused the texture (0x${error.toString(16)})`);
    this.canvas.width = level.width;
    this.canvas.height = level.height;
  }

  draw(look: Look) {
    const gl = this.#gl;
    const header = this.#header;
    if (!header) return;
    const uniform = (name: string) => gl.getUniformLocation(this.#program, name);
    gl.viewport(0, 0, this.canvas.width, this.canvas.height);
    gl.useProgram(this.#program);
    gl.uniform4iv(uniform("channels"), look.channels.map(Number));
    gl.uniform2fv(uniform("used"), this.#used);
    gl.uniform1f(uniform("gain"), 2 ** look.exposure);
    // Light values need the curve a display expects; stored sRGB bytes already have it.
    gl.uniform1i(uniform("srgb"), Number(header.encoding === "bc6h"));
    gl.uniform1i(uniform("components"), COMPONENTS[header.encoding] ?? 4);
    gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
  }

  dispose() {
    this.#gl.getExtension("WEBGL_lose_context")?.loseContext();
  }

  /** Formats without sRGB decoding: the bytes go to the screen as they are. */
  #format(encoding: Exclude<Encoding, "rgba8">): number {
    const extension = <Name extends string>(name: Name) => {
      const found = this.#gl.getExtension(name);
      if (!found) throw new Error(`the GPU does not support ${encoding.toUpperCase()}`);
      return found;
    };
    switch (encoding) {
      case "bc1":
        return extension("WEBGL_compressed_texture_s3tc").COMPRESSED_RGBA_S3TC_DXT1_EXT;
      case "bc3":
        return extension("WEBGL_compressed_texture_s3tc").COMPRESSED_RGBA_S3TC_DXT5_EXT;
      case "bc4":
        return extension("EXT_texture_compression_rgtc").COMPRESSED_RED_RGTC1_EXT;
      case "bc5":
        return extension("EXT_texture_compression_rgtc").COMPRESSED_RED_GREEN_RGTC2_EXT;
      case "bc6h":
        return extension("EXT_texture_compression_bptc").COMPRESSED_RGB_BPTC_UNSIGNED_FLOAT_EXT;
      case "bc7":
        return extension("EXT_texture_compression_bptc").COMPRESSED_RGBA_BPTC_UNORM_EXT;
    }
  }
}
