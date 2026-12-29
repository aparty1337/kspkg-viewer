import { open } from "@tauri-apps/plugin-dialog";

import * as api from "./api";
import { baseName, type Mode } from "./files";
import { formatBytes, t } from "./i18n.svelte";

export interface OpenPackage extends api.PackageInfo {
  color: string;
  /** Counts how often the file was replaced while open. */
  revision: number;
}

export interface FileTab {
  kind: "file";
  key: string;
  package: number;
  file: number;
  path: string;
  /** Replaced by the next file unless kept. */
  preview: boolean;
  mode?: Mode;
}

export interface ToolTab {
  kind: "mods" | "languages" | "compare" | "settings";
  key: string;
}

export type Tab = FileTab | ToolTab;

export interface Toast {
  id: number;
  text: string;
  kind: "info" | "error";
  action?: { label: string; run: () => void };
}

export interface RunningJob {
  label: string;
  total: number;
  done: number;
  cancel: () => void;
}

const COLORS = ["#6aa5ff", "#8fb93e", "#d976b0", "#e3b341", "#8d8ff5", "#4fc3b5", "#f0616d"];
const TEXTURES = "extract.textures";

class AppState {
  game = $state<api.Game | null>(null);
  /** The game has been looked for. */
  ready = $state(false);
  packages = $state<OpenPackage[]>([]);
  tabs = $state<Tab[]>([]);
  activeKey = $state<string | null>(null);
  /** Package shown in the file panel. */
  packageId = $state<number | null>(null);
  filesVisible = $state(true);
  toasts = $state<Toast[]>([]);
  job = $state<RunningJob | null>(null);
  textures = $state<api.TextureOutput>((localStorage.getItem(TEXTURES) as api.TextureOutput | null) ?? "original");

  active = $derived(this.tabs.find((tab) => tab.key === this.activeKey) ?? null);
  package = $derived(this.packages.find((item) => item.id === this.packageId) ?? null);

  #nextToast = 0;
  #nextColor = 0;

  async start() {
    try {
      // A folder chosen by hand comes first, as long as the game is still there.
      const folder = localStorage.getItem("game.folder");
      if (folder) this.game = await api.setGameFolder(folder).catch(() => null);
      this.game ??= await api.game();
      if (this.game) await this.openPackage(this.game.package);
    } catch (error) {
      this.fail(error);
    } finally {
      this.ready = true;
    }
  }

  async pickGameFolder() {
    const folder = await open({ directory: true, title: t("game.pick") });
    if (!folder) return;
    await this.attempt(async () => {
      this.game = await api.setGameFolder(folder);
      localStorage.setItem("game.folder", folder);
      await this.openPackage(this.game.package);
    });
  }

  async pickPackage(): Promise<OpenPackage | null> {
    const path = await open({ title: t("package.open"), filters: [{ name: "kspkg", extensions: ["kspkg"] }] });
    return path ? this.openPackage(path) : null;
  }

  async openPackage(path: string): Promise<OpenPackage | null> {
    return this.attempt(async () => {
      const info = await api.openPackage(path);
      let item = this.packages.find((other) => other.id === info.id);
      if (!item) {
        this.packages.push({ ...info, color: COLORS[this.#nextColor++ % COLORS.length]!, revision: 0 });
        item = this.packages.at(-1)!;
      }
      this.packageId = item.id;
      return item;
    });
  }

  /** Catches up with a package file that was replaced or deleted. */
  async packageChanged(path: string) {
    const item = this.packages.find((other) => other.path.toLowerCase() === path.toLowerCase());
    if (!item) return;
    this.#closeFiles(item.id);
    try {
      Object.assign(item, await api.openPackage(path), { revision: item.revision + 1 });
    } catch {
      this.closePackage(item.id);
    }
  }

  #closeFiles(id: number) {
    for (const tab of this.tabs.filter((tab) => tab.kind === "file" && tab.package === id)) this.closeTab(tab.key);
  }

  closePackage(id: number) {
    this.#closeFiles(id);
    this.packages = this.packages.filter((item) => item.id !== id);
    if (this.packageId === id) this.packageId = this.packages[0]?.id ?? null;
    void this.attempt(() => api.closePackage(id));
  }

  openFile(packageId: number, file: number, path: string, keep = false) {
    const key = `file:${packageId}:${file}`;
    const existing = this.tabs.find((tab) => tab.key === key);
    if (existing) {
      if (keep && existing.kind === "file") existing.preview = false;
    } else {
      const tab: FileTab = { kind: "file", key, package: packageId, file, path, preview: !keep };
      const preview = this.tabs.findIndex((other) => other.kind === "file" && other.preview);
      if (preview >= 0) this.tabs[preview] = tab;
      else this.tabs.push(tab);
    }
    this.activate(key);
  }

  /** Follows a path found inside a file. */
  async openPath(packageId: number, path: string) {
    await this.attempt(async () => {
      const found = await api.findFile(packageId, path);
      if (found) this.openFile(found.package, found.file, path.toLowerCase().replaceAll("/", "\\"));
      else this.toast(t("file.missing", { path }), "error");
    });
  }

  openTool(kind: ToolTab["kind"]) {
    if (!this.tabs.some((tab) => tab.key === kind)) this.tabs.push({ kind, key: kind });
    this.activate(kind);
  }

  activate(key: string) {
    this.activeKey = key;
    if (this.active?.kind === "file") this.packageId = this.active.package;
  }

  closeTab(key: string) {
    const at = this.tabs.findIndex((tab) => tab.key === key);
    if (at < 0) return;
    this.tabs.splice(at, 1);
    if (this.activeKey === key) {
      const next = this.tabs[Math.min(at, this.tabs.length - 1)];
      this.activeKey = null;
      if (next) this.activate(next.key);
    }
  }

  setTextures(output: api.TextureOutput) {
    this.textures = output;
    localStorage.setItem(TEXTURES, output);
  }

  async extract(packageId: number, selection: api.Selection, bytes: number, name: string) {
    const target = await open({ directory: true, title: t("extract.target") });
    if (!target) return;
    const result = await this.run(t("extract.running", { name }), bytes, (job) =>
      api.extract(job, packageId, selection, target, this.textures),
    );
    if (!result) return;
    const [failure] = result.failed;
    if (failure) {
      const reason = `${baseName(failure.path)}: ${failure.error}`;
      this.toast(t("extract.failed", { count: result.failed.length, reason }), "error");
    }
    const key = result.cancelled ? "extract.cancelled" : "extract.done";
    this.toast(t(key, { count: result.files, size: formatBytes(result.bytes) }), "info", {
      label: t("extract.show"),
      run: () => void this.attempt(() => api.openFolder(target)),
    });
  }

  /** Runs a cancellable operation and shows its progress; one at a time. */
  async run<T>(label: string, total: number, start: (job: api.Job) => Promise<T>): Promise<T | null> {
    if (this.job) {
      this.toast(t("job.busy"), "error");
      return null;
    }
    const job = new api.Job((done) => {
      if (this.job) this.job.done = done;
    });
    this.job = { label, total, done: 0, cancel: () => void job.cancel() };
    try {
      return await this.attempt(() => start(job));
    } finally {
      this.job = null;
    }
  }

  /** Runs `action` and reports a failure to the user. */
  async attempt<T>(action: () => Promise<T>): Promise<T | null> {
    try {
      return await action();
    } catch (error) {
      this.fail(error);
      return null;
    }
  }

  fail(error: unknown) {
    this.toast(api.errorText(error), "error");
  }

  toast(text: string, kind: Toast["kind"] = "info", action?: Toast["action"]) {
    const id = this.#nextToast++;
    this.toasts.push({ id, text, kind, action });
    setTimeout(() => this.dismiss(id), kind === "error" ? 10000 : 6000);
  }

  dismiss(id: number) {
    this.toasts = this.toasts.filter((toast) => toast.id !== id);
  }
}

export const app = new AppState();
