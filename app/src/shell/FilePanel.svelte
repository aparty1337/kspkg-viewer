<script lang="ts">
  import ChevronRight from "@lucide/svelte/icons/chevron-right";
  import Download from "@lucide/svelte/icons/download";
  import Folder from "@lucide/svelte/icons/folder";
  import FolderOpen from "@lucide/svelte/icons/folder-open";
  import Search from "@lucide/svelte/icons/search";
  import X from "@lucide/svelte/icons/x";
  import { untrack } from "svelte";
  import { SvelteMap, SvelteSet } from "svelte/reactivity";

  import * as api from "../lib/api";
  import { app, type OpenPackage } from "../lib/app.svelte";
  import FileIcon from "../lib/FileIcon.svelte";
  import { baseName, dirName } from "../lib/files";
  import { formatBytes, formatNumber, t } from "../lib/i18n.svelte";
  import { showMenu, type MenuEvent } from "../lib/Menu.svelte";
  import VirtualList from "../lib/VirtualList.svelte";

  let { item, search = $bindable() }: { item: OpenPackage; search?: HTMLInputElement } = $props();

  type Row =
    | { kind: "dir"; dir: api.DirRow; depth: number; path: string }
    | { kind: "file"; file: api.FileRow; depth: number; path: string };

  // The panel is made anew for every package, and answers may arrive when another one is shown.
  const { id } = untrack(() => item);
  let gone = false;

  const ROOT = 0;
  const PAGE = 200;

  const listings = new SvelteMap<number, api.Listing>();
  const expanded = new SvelteSet<number>();
  let query = $state("");
  let results = $state<{ query: string; total: number; bytes: number } | null>(null);
  let pages = $state.raw(new SvelteMap<number, api.SearchPage["rows"]>());
  let tree = $state<VirtualList>();
  let panel = $state<HTMLDivElement>();
  /** Row the keyboard is on. */
  let cursor = $state(-1);

  const rows = $derived.by(() => {
    const out: Row[] = [];
    const walk = (dir: number, depth: number, prefix: string) => {
      const listing = listings.get(dir);
      if (!listing) return;
      for (const dir of listing.dirs) {
        const path = prefix + dir.name;
        out.push({ kind: "dir", dir, depth, path });
        if (expanded.has(dir.id)) walk(dir.id, depth + 1, `${path}\\`);
      }
      for (const file of listing.files) out.push({ kind: "file", file, depth, path: prefix + file.name });
    };
    walk(ROOT, 0, "");
    return out;
  });
  const activeFile = $derived(app.active?.kind === "file" && app.active.package === id ? app.active.file : null);

  void app.attempt(() => load(ROOT));

  async function load(dir: number) {
    if (!listings.has(dir)) listings.set(dir, await api.listDir(id, dir));
  }

  async function toggle(dir: number) {
    if (expanded.has(dir)) expanded.delete(dir);
    else await expand(dir);
  }

  async function expand(dir: number) {
    await load(dir);
    expanded.add(dir);
  }

  // Shows the active file in the tree.
  $effect(() => {
    const file = activeFile;
    if (file === null) return;
    void untrack(() =>
      app.attempt(async () => {
        const current = () => !gone && activeFile === file;
        for (const dir of await api.reveal(id, file)) if (current()) await expand(dir);
        if (!current()) return;
        const at = rows.findIndex((row) => row.kind === "file" && row.file.id === file);
        if (at >= 0) {
          cursor = at;
          requestAnimationFrame(() => tree?.scrollTo(at));
        }
      }),
    );
  });

  $effect(() => () => {
    gone = true;
  });

  // Back from the search results, the tree starts where the cursor is.
  $effect(() => {
    const list = tree;
    if (list) untrack(() => cursor >= 0 && requestAnimationFrame(() => list.scrollTo(cursor)));
  });

  // Results for an outdated query are dropped.
  $effect(() => {
    const wanted = query.trim();
    if (!wanted) {
      results = null;
      return;
    }
    void untrack(() =>
      app.attempt(async () => {
        const page = await api.search(id, wanted, 0, PAGE);
        if (gone || query.trim() !== wanted) return;
        pages = new SvelteMap([[0, page.rows]]);
        results = { query: wanted, total: page.total, bytes: page.bytes };
      }),
    );
  });

  const loading = new Set<string>();
  async function loadPages(first: number, last: number) {
    const found = results;
    if (!found) return;
    for (let page = Math.floor(first / PAGE); page * PAGE < Math.min(last, found.total); page++) {
      const key = `${found.query}:${page}`;
      if (pages.has(page) || loading.has(key)) continue;
      loading.add(key);
      const answer = await app.attempt(() => api.search(id, found.query, page * PAGE, PAGE));
      loading.delete(key);
      if (answer && results?.query === found.query) pages.set(page, answer.rows);
    }
  }

  function dirMenu(event: MenuEvent, row: Row & { kind: "dir" }) {
    showMenu(event, [
      { label: t("extract.folder"), run: () => void app.extract(id, { dir: row.dir.id }, row.dir.bytes, row.dir.name) },
      { label: t("copy.path"), run: () => void navigator.clipboard.writeText(row.path) },
    ]);
  }

  function fileMenu(event: MenuEvent, file: number, path: string, size: number) {
    showMenu(event, [
      { label: t("file.open"), run: () => app.openFile(id, file, path, true) },
      { label: t("extract.file"), run: () => void app.extract(id, { files: [file] }, size, baseName(path)) },
      { label: t("copy.path"), run: () => void navigator.clipboard.writeText(path) },
      { label: t("copy.name"), run: () => void navigator.clipboard.writeText(baseName(path)) },
    ]);
  }

  function rowMenu(event: MenuEvent, row: Row) {
    if (row.kind === "dir") dirMenu(event, row);
    else fileMenu(event, row.file.id, row.path, row.file.size);
  }

  function open(row: Row, keep = false) {
    if (row.kind === "dir") void app.attempt(() => toggle(row.dir.id));
    else app.openFile(id, row.file.id, row.path, keep);
  }

  function keydown(event: KeyboardEvent) {
    const row = rows[cursor];
    if (row && (event.key === "ContextMenu" || (event.shiftKey && event.key === "F10"))) {
      const box = panel?.querySelector(".cursor")?.getBoundingClientRect();
      event.preventDefault();
      return rowMenu({ clientX: box?.right ?? 0, clientY: box?.bottom ?? 0 }, row);
    }
    const move = (to: number) => {
      cursor = Math.max(0, Math.min(rows.length - 1, to));
      tree?.scrollTo(cursor);
    };
    if (event.key === "ArrowDown") move(cursor + 1);
    else if (event.key === "ArrowUp") move(cursor - 1);
    else if (event.key === "Enter" && row) open(row, true);
    else if (event.key === "ArrowRight" && row?.kind === "dir") {
      if (expanded.has(row.dir.id)) move(cursor + 1);
      else void app.attempt(() => expand(row.dir.id));
    } else if (event.key === "ArrowLeft" && row) {
      if (row.kind === "dir" && expanded.has(row.dir.id)) expanded.delete(row.dir.id);
      else move(rows.findLastIndex((other, at) => at < cursor && other.depth < row.depth));
    } else return;
    event.preventDefault();
  }
</script>

{#snippet treeRow(at: number)}
  {const row = $derived(rows[at]!)}
  {#if row.kind === "dir"}
    <button
      class={["row", { cursor: at === cursor }]}
      tabindex="-1"
      style:padding-left="{10 + row.depth * 15}px"
      title="{t('files.count', { count: row.dir.files })} · {formatBytes(row.dir.bytes)}"
      onclick={() => {
        cursor = at;
        open(row);
      }}
      oncontextmenu={(event) => rowMenu(event, row)}
    >
      <span class={["chevron", { open: expanded.has(row.dir.id) }]}><ChevronRight size={14} /></span>
      {#if expanded.has(row.dir.id)}<FolderOpen size={15} strokeWidth={1.7} />{:else}<Folder size={15} strokeWidth={1.7} />{/if}
      <span class="ellipsis name">{row.dir.name}</span>
      <span class="size">{formatNumber(row.dir.files)}</span>
    </button>
  {:else}
    <button
      class={["row file", { cursor: at === cursor, active: row.file.id === activeFile }]}
      tabindex="-1"
      style:padding-left="{28 + row.depth * 15}px"
      title={row.path}
      onclick={() => {
        cursor = at;
        open(row);
      }}
      ondblclick={() => open(row, true)}
      oncontextmenu={(event) => rowMenu(event, row)}
    >
      <FileIcon path={row.file.name} />
      <span class="ellipsis name">{row.file.name}</span>
      <span class="size">{formatBytes(row.file.size)}</span>
    </button>
  {/if}
{/snippet}

{#snippet resultRow(at: number)}
  {const row = $derived(pages.get(Math.floor(at / PAGE))?.[at % PAGE])}
  {#if row}
    <button
      class={["row result", { active: row.id === activeFile }]}
      title={row.path}
      onclick={() => app.openFile(id, row.id, row.path)}
      ondblclick={() => app.openFile(id, row.id, row.path, true)}
      oncontextmenu={(event) => fileMenu(event, row.id, row.path, row.size)}
    >
      <FileIcon path={row.path} />
      <span class="lines">
        <span class="ellipsis">{baseName(row.path)}</span>
        <span class="ellipsis dir">{dirName(row.path)}</span>
      </span>
      <span class="size">{formatBytes(row.size)}</span>
    </button>
  {/if}
{/snippet}

<aside>
  <div class="head">
    <Folder size={16} strokeWidth={1.7} />
    <span class="ellipsis" title={item.path}>{item.name}</span>
    <span class="total">{formatBytes(item.bytes)}</span>
  </div>
  <label class="search">
    <Search size={14} />
    <input
      bind:this={search}
      bind:value={query}
      placeholder={t("files.search", { count: item.files })}
      spellcheck="false"
      onkeydown={(event) => event.key === "Escape" && (query = "")}
    />
    {#if query}<button title={t("files.clear")} onclick={() => (query = "")}><X size={14} /></button>{/if}
  </label>

  {#if results}
    <div class="summary">
      <span class="ellipsis">{t("files.found", { count: results.total })} · {formatBytes(results.bytes)}</span>
      {#if results.total}
        <button
          class="icon"
          title={t("extract.results")}
          onclick={() => results && app.extract(id, { query: results.query }, results.bytes, results.query)}
          ><Download size={15} /></button
        >
      {/if}
    </div>
    <div class="rows">
      {#key results.query}
        <VirtualList count={results.total} rowHeight={42} row={resultRow} onrange={loadPages} />
      {/key}
    </div>
  {:else}
    <!-- Rows come and go while scrolling, so the focus stays on the list. -->
    <div
      class="rows"
      role="tree"
      tabindex="0"
      bind:this={panel}
      onkeydown={keydown}
      onmousedown={(event) => {
        if (!(event.target as Element).closest(".row")) return;
        event.preventDefault();
        panel?.focus();
      }}
    >
      <VirtualList bind:this={tree} count={rows.length} rowHeight={27} row={treeRow} />
    </div>
  {/if}
</aside>

<style>
  aside {
    display: flex;
    flex-direction: column;
    flex: none;
    width: 312px;
    padding-left: 8px;
  }

  .head {
    display: flex;
    align-items: center;
    gap: 9px;
    height: 34px;
    padding: 0 6px 0 10px;
    font-size: 14px;
    font-weight: 500;
  }

  .total {
    flex: none;
    margin-left: auto;
    color: var(--faint);
    font-size: 12px;
    font-weight: 400;
  }

  .search {
    display: flex;
    align-items: center;
    gap: 9px;
    flex: none;
    height: 32px;
    margin: 4px 0 8px;
    padding: 0 11px;
    border-radius: 9px;
    background: #0e0e0e;
    color: var(--dim);
  }

  .search input {
    flex: 1;
    min-width: 0;
    border: 0;
    background: none;
    outline: none;
  }

  .search input::placeholder {
    color: var(--faint);
  }

  .search button {
    display: grid;
    color: var(--dim);
  }

  .summary {
    display: flex;
    align-items: center;
    justify-content: space-between;
    height: 28px;
    margin-bottom: 4px;
    padding: 0 4px 0 11px;
    color: var(--dim);
    font-size: 12px;
  }

  .rows {
    flex: 1;
    min-height: 0;
  }

  .row {
    display: flex;
    align-items: center;
    gap: 9px;
    width: 100%;
    height: 100%;
    padding-right: 10px;
    border-radius: 7px;
    text-align: left;
  }

  .row :global(svg) {
    flex: none;
    color: var(--dim);
  }

  .row:hover {
    background: var(--hover);
  }

  .rows:focus-visible {
    outline: none;
  }

  .rows:focus .row.cursor {
    box-shadow: inset 0 0 0 1px var(--line-strong);
  }

  .row.active {
    background: var(--accent-bg);
    color: var(--accent);
  }

  .row.active :global(svg) {
    color: var(--accent);
  }

  .chevron {
    display: grid;
    margin-right: -5px;
    transition: rotate 80ms;
  }

  .chevron.open {
    rotate: 90deg;
  }

  .name {
    flex: 1;
  }

  .size {
    flex: none;
    color: var(--faint);
    font-size: 11.5px;
  }

  .result {
    padding-left: 11px;
  }

  .lines {
    display: grid;
    flex: 1;
    min-width: 0;
    line-height: 1.3;
  }

  .dir {
    color: var(--faint);
    font-size: 11.5px;
    direction: rtl;
    text-align: left;
  }
</style>
