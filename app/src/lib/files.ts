/** Ways to look at a file, best first. */
export type Mode = "model" | "texture" | "image" | "font" | "text" | "data" | "hex" | "strings";

const TEXT = new Set("txt ini json html css js ts loc md lut csv less svg xml data".split(" "));
const IMAGE = new Set("png jpg jpeg svg ico webp".split(" "));
const FONT = new Set("ttf otf".split(" "));
const MODEL = new Set("mesh actor visualcarpreset carfinalstate".split(" "));
/** Formats that are neither text nor protobuf. */
const BINARY = new Set("texturemips bank dds bin roadcache track_layout 0".split(" "));

export const baseName = (path: string) => path.slice(path.lastIndexOf("\\") + 1);
export const dirName = (path: string) => path.slice(0, Math.max(0, path.lastIndexOf("\\")));

export function extension(path: string): string {
  const name = baseName(path);
  const dot = name.lastIndexOf(".");
  return dot < 0 ? "" : name.slice(dot + 1).toLowerCase();
}

export function modes(path: string): Mode[] {
  const type = extension(path);
  if (type === "svg") return ["image", "text", "hex"];
  if (TEXT.has(type)) return ["text", "hex"];
  if (IMAGE.has(type)) return ["image", "hex"];
  if (FONT.has(type)) return ["font", "hex"];
  if (type === "texturemips") return ["texture", "hex"];
  if (type === "texture") return ["texture", "data", "hex"];
  if (BINARY.has(type) || type === "") return ["hex", "strings"];
  if (MODEL.has(type)) return ["model", "data", "hex", "strings"];
  return ["data", "hex", "strings"];
}

export const isText = (path: string) => TEXT.has(extension(path));
export const isImage = (path: string) => IMAGE.has(extension(path));
export const isMessage = (path: string) => modes(path).includes("data");

/** A string inside a game file that names another file. */
export const looksLikePath = (text: string) => /^[\w .()+&'-]+([\\/][\w .()+&'-]+)+\.\w+$/.test(text);

const MIME = new Map([
  ["svg", "image/svg+xml"],
  ["jpg", "image/jpeg"],
  ["ico", "image/x-icon"],
]);
export const mimeType = (path: string) => MIME.get(extension(path)) ?? `image/${extension(path)}`;

/** The `.texture` that belongs to a `.texture` or `.texturemips` path. */
export const textureHeader = (path: string) => path.replace(/mips$/i, "");
