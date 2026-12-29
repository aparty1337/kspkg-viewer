<script lang="ts">
  import CircleAlert from "@lucide/svelte/icons/circle-alert";
  import CircleCheck from "@lucide/svelte/icons/circle-check";
  import FilePlus from "@lucide/svelte/icons/file-plus";
  import FolderOpen from "@lucide/svelte/icons/folder-open";
  import FolderPlus from "@lucide/svelte/icons/folder-plus";
  import RefreshCw from "@lucide/svelte/icons/refresh-cw";
  import Trash2 from "@lucide/svelte/icons/trash-2";
  import Wrench from "@lucide/svelte/icons/wrench";
  import X from "@lucide/svelte/icons/x";
  import { ask, open, save } from "@tauri-apps/plugin-dialog";
  import { untrack } from "svelte";

  import * as api from "../lib/api";
  import { app } from "../lib/app.svelte";
  import { baseName } from "../lib/files";
  import { formatBytes, t } from "../lib/i18n.svelte";
  import VirtualList from "../lib/VirtualList.svelte";
  import ToolPage from "./ToolPage.svelte";

  const ROW = 34;

  let installed = $state<api.Mods | null>(null);
  let files = $state<api.PlannedFile[]>([]);
  let name = $state("");
  let busy = $state<string | null>(null);

  const total = $derived(files.reduce((sum, file) => sum + file.size, 0));
  const replaced = $derived(files.filter((file) => file.replaces).length);
  const fileName = $derived(name.trim().replace(/[\\/:*?"<>|]+/g, "-") || "my-mod");

  const refresh = () => app.attempt(async () => (installed = await api.mods()));

  // The view stays alive in the background, and mods come and go without it.
  $effect(() => {
    if (app.activeKey === "mods") void untrack(refresh);
  });

  /** Adds files and folders to the mod being built. */
  export async function add(paths: string[]) {
    await app.attempt(async () => {
      const added = await api.planMod(paths);
      const known = new Set(added.map((file) => file.path));
      files = [...files.filter((file) => !known.has(file.path)), ...added].sort((a, b) => (a.path < b.path ? -1 : 1));
      if (!name && paths[0]) name = baseName(paths[0]).replace(/\.\w+$/, "");
    });
  }

  async function pick(directory: boolean) {
    const paths = await open({ directory, multiple: true, title: t(directory ? "mods.addFolder" : "mods.addFiles") });
    if (paths) await add(paths);
  }

  async function build(target: string | null) {
    if (!target) return;
    const list = files.map(({ source, path }) => ({ source, path }));
    const built = await app.run(t("mods.building", { name: baseName(target) }), total, (job) =>
      api.buildMod(job, list, target),
    );
    if (!built) return;
    report(built);
    await app.packageChanged(built.path);
    await refresh();
  }

  async function install() {
    if (!installed) return;
    const target = `${installed.folder}\\${fileName}.kspkg`;
    const exists = installed.mods.some((mod) => mod.path.toLowerCase() === target.toLowerCase());
    if (exists && !(await ask(t("mods.overwrite", { name: baseName(target) }), { kind: "warning" }))) return;
    await build(target);
  }

  const saveAs = async () =>
    build(await save({ defaultPath: `${fileName}.kspkg`, filters: [{ name: "kspkg", extensions: ["kspkg"] }] }));

  function report(built: api.Built) {
    const params = { files: built.files, replaced: built.replaced, lost: built.lost.length };
    if (built.lost.length) app.toast(t("mods.built.lost", params), "error");
    else if (built.others_lost) app.toast(t("mods.built.others", { count: built.others_lost }), "error");
    else app.toast(t("mods.built", params));
  }

  async function fix(mod: api.Mod) {
    busy = mod.path;
    await app.attempt(async () => report(await api.fixMod(mod.path)));
    await app.packageChanged(mod.path);
    busy = null;
    await refresh();
  }

  async function remove(mod: api.Mod) {
    if (!(await ask(t("mods.delete.confirm", { name: mod.name }), { kind: "warning" }))) return;
    await app.attempt(() => api.deleteMod(mod.path));
    await app.packageChanged(mod.path);
    await refresh();
  }

  function note(mod: api.Mod): string {
    const parts = [t("files.count", { count: mod.files }), formatBytes(mod.bytes)];
    if (mod.replaced) parts.push(t("mods.replaces", { count: mod.replaced }));
    return parts.join(" · ");
  }
</script>

{#snippet planned(at: number)}
  {const file = $derived(files[at]!)}
  <div class="planned" title={file.source}>
    <input
      class={["mono", { invalid: !file.path.trim() }]}
      bind:value={file.path}
      onchange={() => app.attempt(async () => (file.replaces = await api.inGame(file.path)))}
      spellcheck="false"
    />
    {#if file.replaces}<span class="badge">{t("mods.replacement")}</span>{/if}
    <span class="size">{formatBytes(file.size)}</span>
    <button class="icon" title={t("mods.exclude")} onclick={() => files.splice(at, 1)}><X size={14} /></button>
  </div>
{/snippet}

<ToolPage title={t("tool.mods")} hint={t("mods.hint")}>
  <h2>
    {t("mods.installed")}
    <button class="icon" title={t("mods.refresh")} onclick={refresh}><RefreshCw size={14} /></button>
    <button class="icon" title={t("mods.folder")} onclick={() => installed && app.attempt(() => api.openFolder(installed!.folder))}
      ><FolderOpen size={15} /></button
    >
  </h2>
  {#if installed?.mods.length}
    <ul>
      {#each installed.mods as mod (mod.path)}
        {const conflicts = $derived(Object.entries(mod.overridden))}
        <li>
          <span class={["status", { bad: mod.error || mod.lost.length, warn: conflicts.length }]}>
            {#if mod.error || mod.lost.length || conflicts.length}<CircleAlert size={17} />{:else}<CircleCheck
                size={17}
              />{/if}
          </span>
          <div class="about">
            <button class="name ellipsis" title={mod.path} onclick={() => app.openPackage(mod.path)}>{mod.name}</button>
            <span class="note">{mod.error ?? note(mod)}</span>
            {#if mod.lost.length}
              <span class="problem" title={mod.lost.slice(0, 30).join("\n")}
                >{t("mods.lost", { count: mod.lost.length })}</span
              >
            {/if}
            {#each conflicts as [other, count] (other)}
              <span class="note">{t("mods.conflict", { count, name: other })}</span>
            {/each}
          </div>
          {#if mod.lost.length}
            <button class="button primary" disabled={busy !== null || app.job !== null} onclick={() => fix(mod)}
              ><Wrench size={14} />{busy === mod.path ? t("mods.fixing") : t("mods.fix")}</button
            >
          {/if}
          <button class="icon" title={t("mods.delete")} onclick={() => remove(mod)}><Trash2 size={15} /></button>
        </li>
      {/each}
    </ul>
  {:else if installed}
    <div class="empty">{t("mods.none")}</div>
  {/if}

  <h2>{t("mods.new")}</h2>
  <div class="builder">
    <div class="bar">
      <button class="button" onclick={() => pick(true)}><FolderPlus size={15} />{t("mods.addFolder")}</button>
      <button class="button" onclick={() => pick(false)}><FilePlus size={15} />{t("mods.addFiles")}</button>
      {#if files.length}
        <span class="note">{t("mods.planned", { count: files.length, replaced })} · {formatBytes(total)}</span>
        <button class="button" onclick={() => (files = [])}>{t("mods.clear")}</button>
      {/if}
    </div>
    {#if files.length}
      <div style:height="{Math.min(files.length, 10) * ROW + 2}px">
        <VirtualList count={files.length} rowHeight={ROW} row={planned} />
      </div>
      <div class="bar">
        <input class="field" bind:value={name} placeholder={t("mods.name")} spellcheck="false" />
        <button class="button primary" disabled={!installed || busy !== null || app.job !== null} onclick={install}
          >{t("mods.install")}</button
        >
        <button class="button" disabled={app.job !== null} onclick={saveAs}>{t("mods.save")}</button>
      </div>
    {:else}
      <div class="drop">{t("mods.drop")}</div>
    {/if}
  </div>
</ToolPage>

<style>
  h2 {
    display: flex;
    align-items: center;
    gap: 2px;
    margin: 26px 0 10px;
    font-size: 14px;
    font-weight: 550;
  }

  h2 .icon:first-of-type {
    margin-left: auto;
  }

  ul {
    margin: 0;
    padding: 0;
    border: 1px solid var(--line);
    border-radius: 12px;
    list-style: none;
  }

  li {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 11px 12px 11px 16px;
  }

  li + li {
    border-top: 1px solid var(--line);
  }

  .status {
    color: var(--green);
  }

  .status.warn {
    color: var(--amber);
  }

  .status.bad {
    color: var(--red);
  }

  .about {
    display: grid;
    flex: 1;
    justify-items: start;
    min-width: 0;
  }

  .name {
    max-width: 100%;
  }

  .name:hover {
    color: var(--accent);
  }

  .note {
    color: var(--faint);
    font-size: 12px;
  }

  .problem {
    color: var(--red);
    font-size: 12px;
  }

  .empty,
  .drop {
    padding: 28px;
    border: 1px dashed var(--line-strong);
    border-radius: 12px;
    color: var(--faint);
    text-align: center;
  }

  .builder {
    display: grid;
    gap: 10px;
  }

  .bar {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .bar .note {
    margin: 0 auto 0 8px;
  }

  .bar .field {
    flex: 1;
  }

  .planned {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    height: 100%;
  }

  .planned input {
    flex: 1;
    min-width: 0;
    height: 28px;
    padding: 0 10px;
    border: 1px solid transparent;
    border-radius: 7px;
    background: none;
    outline: none;
    user-select: text;
  }

  .planned input:hover,
  .planned input:focus {
    border-color: var(--line);
    background: var(--raised);
  }

  .planned input.invalid {
    border-color: var(--red);
  }

  .badge {
    padding: 1px 8px;
    border-radius: 6px;
    background: var(--accent-bg);
    color: var(--accent);
    font-size: 11.5px;
  }

  .size {
    width: 70px;
    color: var(--faint);
    font-size: 12px;
    text-align: right;
  }
</style>
