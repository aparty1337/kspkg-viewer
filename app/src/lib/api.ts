import { Channel, invoke } from "@tauri-apps/api/core";

/** A binary answer: JSON header plus payload (see `frame.rs`). */
export interface Frame<Header> {
  header: Header;
  data: Uint8Array<ArrayBuffer>;
}

async function frame<Header>(command: string, args: Record<string, unknown>): Promise<Frame<Header>> {
  const buffer = await invoke<ArrayBuffer>(command, args);
  const length = new DataView(buffer).getUint32(0, true);
  const header = JSON.parse(new TextDecoder().decode(new Uint8Array(buffer, 4, length))) as Header;
  return { header, data: new Uint8Array(buffer, Math.ceil((4 + length) / 8) * 8) };
}

export interface Game {
  folder: string;
  build: string | null;
  package: string;
  /** Message schemas were found in the executable. */
  schemas: boolean;
}

export interface PackageInfo {
  id: number;
  name: string;
  path: string;
  files: number;
  bytes: number;
}

export interface DirRow {
  id: number;
  name: string;
  files: number;
  bytes: number;
}

export interface FileRow {
  id: number;
  name: string;
  size: number;
}

export interface Listing {
  dirs: DirRow[];
  files: FileRow[];
}

export interface SearchPage {
  total: number;
  bytes: number;
  rows: { id: number; path: string; size: number }[];
}

export interface FileInfo {
  size: number;
  offset: number;
  encrypted: boolean;
  hash: string;
}

export interface FileRef {
  package: number;
  file: number;
}

export const game = () => invoke<Game | null>("game");
export const setGameFolder = (folder: string) => invoke<Game>("set_game_folder", { folder });
export const openPackage = (path: string) => invoke<PackageInfo>("open_package", { path });
export const closePackage = (id: number) => invoke<void>("close_package", { package: id });
export const listDir = (id: number, dir: number) => invoke<Listing>("list_dir", { package: id, dir });
/** Directories that lead to a file, from the root down. */
export const reveal = (id: number, file: number) => invoke<number[]>("reveal", { package: id, file });
export const search = (id: number, query: string, start: number, count: number) =>
  invoke<SearchPage>("search", { package: id, query, start, count });
export const fileInfo = (id: number, file: number) => invoke<FileInfo>("file_info", { package: id, file });
/** Looks a path up in the given package, then in every other open one. */
export const findFile = (id: number, path: string) =>
  invoke<FileRef | null>("find_file", { package: id, path });

/** Whether the game's own package has a file. */
export const inGame = (path: string) => invoke<boolean>("in_game", { path });
export const openFolder = (folder: string) => invoke<void>("open_folder", { folder });

export const readFile = async (id: number, file: number, start = 0, length?: number) =>
  new Uint8Array(await invoke<ArrayBuffer>("read_file", { package: id, file, start, length }));
export const strings = (id: number, file: number) =>
  invoke<{ strings: { offset: number; text: string }[]; truncated: boolean }>("strings", { package: id, file });

export type NodeValue =
  | { kind: "message"; range: Range; type: number | null; type_name: string | null; summary: string }
  /** `cut` when `text` is only the start of what is at `range`. */
  | { kind: "text"; text: string; range: Range; cut: boolean }
  | { kind: "number"; text: string }
  | { kind: "bool"; value: boolean }
  | { kind: "enum"; name: string | null; number: number }
  | { kind: "list"; range: Range; count: number; item: string; preview: string[] }
  | { kind: "bytes"; range: Range };

export type Node = NodeValue & { number: number; name: string | null };

export interface Range {
  start: number;
  end: number;
}

export interface Decoded {
  /** Name of the message, when the file type is known. */
  type_name: string | null;
  nodes: Node[];
  /** The message has more fields than are listed. */
  truncated: boolean;
}

/** Decodes a file, or the nested message at `range`. */
export const decodeFile = (id: number, file: number, range?: Range, type?: number | null) =>
  invoke<Decoded>("decode_file", { package: id, file, range, type });

/** A decoded file as text, for comparing versions. */
export const decodeText = (id: number, file: number) => invoke<string>("decode_text", { package: id, file });

export type Encoding = "bc1" | "bc3" | "bc4" | "bc5" | "bc6h" | "bc7" | "rgba8";

export interface TextureHeader {
  width: number;
  height: number;
  mips: number;
  layers: number;
  volume: boolean;
  /** Pixel format in the file. */
  format: string;
  /** How the payload is encoded; formats a GPU cannot sample directly arrive as `rgba8`. */
  encoding: Encoding;
  srgb: boolean;
  /** Mips in the payload, largest first; offsets into `data`. */
  levels: { width: number; height: number; offset: number; length: number }[];
}

/**
 * Pixels of one layer of a `.texture` file, starting at the largest mip whose longer side is at
 * most `maxSide`. With `allMips` the smaller mips follow.
 */
export const texture = (id: number, path: string, options: { layer?: number; maxSide?: number; allMips?: boolean } = {}) =>
  frame<TextureHeader>("texture", {
    package: id,
    path,
    layer: options.layer ?? 0,
    maxSide: options.maxSide ?? 16384,
    allMips: options.allMips ?? false,
  });

/** What a `.mesh`, `.actor` or preset shows; see `formats::model`. */
export const modelScene = <Scene>(id: number, path: string) => invoke<Scene>("model_scene", { package: id, path });
/** Vertex and index data of one level of detail of a `.mesh`. */
export const modelGeometry = <Header>(id: number, path: string, lod: number) =>
  frame<Header>("model_geometry", { package: id, path, lod });

export class Job {
  static #next = 0;
  readonly id = Job.#next++;
  readonly channel = new Channel<number>();

  constructor(progress: (bytes: number) => void) {
    this.channel.onmessage = progress;
  }

  cancel() {
    return invoke<void>("cancel", { job: this.id });
  }
}

export type Selection = { files: number[] } | { dir: number } | { query: string };
export type TextureOutput = "original" | "png" | "dds";

export interface Extracted {
  files: number;
  bytes: number;
  failed: { path: string; error: string }[];
  cancelled: boolean;
}

export const extract = (job: Job, id: number, selection: Selection, target: string, textures: TextureOutput) =>
  invoke<Extracted>("extract", { job: job.id, progress: job.channel, package: id, selection, target, textures });

export interface Change {
  kind: "added" | "removed" | "changed";
  path: string;
  old: number | null;
  new: number | null;
  old_size: number | null;
  new_size: number | null;
}

export interface DiffResult {
  changes: Change[];
  same: number;
  /** Files only the old package has, listed or not. */
  removed: number;
  cancelled: boolean;
}

export const diff = (job: Job, old: number, next: number, skipRemoved: boolean) =>
  invoke<DiffResult>("diff", { job: job.id, progress: job.channel, old, new: next, skipRemoved });

export interface Mod {
  path: string;
  name: string;
  bytes: number;
  files: number;
  /** Files that also exist in the game's own package. */
  replaced: number;
  /** Files the game still takes from its own package. */
  lost: string[];
  /** Files the game takes from another mod, by mod name. */
  overridden: Record<string, number>;
  error: string | null;
}

export interface Mods {
  folder: string;
  mods: Mod[];
}

export interface PlannedFile {
  source: string;
  path: string;
  size: number;
  /** A file with this path exists in the game. */
  replaces: boolean;
}

export interface Built {
  path: string;
  files: number;
  replaced: number;
  lost: string[];
  /** Files of other mods that the game will take from its own package. */
  others_lost: number;
}

export const mods = () => invoke<Mods>("mods");
/** Lists the files a mod would contain when built from these files and folders. */
export const planMod = (sources: string[]) => invoke<PlannedFile[]>("plan_mod", { sources });
export const buildMod = (job: Job, files: { source: string; path: string }[], target: string) =>
  invoke<Built | null>("build_mod", { job: job.id, progress: job.channel, files, target });
export const fixMod = (path: string) => invoke<Built>("fix_mod", { path });
export const deleteMod = (path: string) => invoke<void>("delete_mod", { path });

export interface GameLanguage {
  code: string;
  name: string;
  translated: number;
  total: number;
  installed: boolean;
}

export interface GameLanguages {
  languages: GameLanguage[];
  /** Why the installed pack should be installed again. */
  problem: "overridden" | "outdated" | null;
}

export const languages = () => invoke<GameLanguages>("languages");
/** Replaces the installed language pack; an empty list removes it. */
export const installLanguages = (codes: string[]) => invoke<Built | null>("install_languages", { codes });

export const errorText = (error: unknown) => (error instanceof Error ? error.message : String(error));
