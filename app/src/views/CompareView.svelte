<script lang="ts">
  import ArrowRight from "@lucide/svelte/icons/arrow-right";
  import FolderOpen from "@lucide/svelte/icons/folder-open";
  import { SvelteSet } from "svelte/reactivity";

  import * as api from "../lib/api";
  import { app } from "../lib/app.svelte";
  import { baseName, dirName } from "../lib/files";
  import { formatBytes, formatNumber, t } from "../lib/i18n.svelte";
  import VirtualList from "../lib/VirtualList.svelte";
  import DiffView from "../viewers/DiffView.svelte";
  import Message from "../viewers/Message.svelte";

  type Kind = api.Change["kind"];
  const KINDS: { kind: Kind; mark: string }[] = [
    { kind: "changed", mark: "M" },
    { kind: "added", mark: "A" },
    { kind: "removed", mark: "D" },
  ];

  let old = $state<number | null>(app.packages[0]?.id ?? null);
  let next = $state<number | null>(app.packages.find((item) => item.id !== old)?.id ?? null);
  let skipRemoved = $state(true);
  let result = $state.raw<(api.DiffResult & { old: number; new: number; complete: boolean }) | null>(null);
  let filter = $state("");
  const hidden = new SvelteSet<Kind>();
  let selected = $state.raw<api.Change | null>(null);

  const words = $derived(filter.toLowerCase().split(/\s+/).filter(Boolean));
  const shown = $derived(
    result?.changes.filter((change) =>
        !hidden.has(change.kind) &&
        !(skipRemoved && change.kind === "removed") &&
        words.every((word) => change.path.toLowerCase().includes(word)),
   ) ??
      [],
  );
  const count = (kind: Kind) =>
    (kind === "removed" ? result?.removed : result?.changes.filter((change) => change.kind === kind).length) ?? 0;

  /** Removed files are left out of the answer until somebody wants to see them. */
  function removedToggled() {
    if (result && !skipRemoved && !result.complete) void compare();
  }

  async function pick(side: "old" | "new") {
    const item = await app.pickPackage();
    if (!item) return;
    if (side === "old") old = item.id;
    else next = item.id;
  }

  async function compare() {
    const [from, to, skip] = [old, next, skipRemoved];
    if (from === null || to === null) return;
    const size = Math.min(...app.packages.filter((item) => item.id === from || item.id === to).map((item) => item.bytes));
    const found = await app.run(t("compare.running"), size, (job) => api.diff(job, from, to, skip));
    if (!found || found.cancelled) return;
    result = { ...found, old: from, new: to, complete: !skip };
    selected = null;
  }

  const toggle = (kind: Kind) => (hidden.has(kind) ? hidden.delete(kind) : hidden.add(kind));
</script>

{#snippet side(label: string, value: number | null, set: (id: number) => void, which: "old" | "new")}
  <label>
    <span>{label}</span>
    <select class="field" {value} onchange={(event) => set(Number(event.currentTarget.value))}>
      {#each app.packages as item (item.id)}<option value={item.id}>{item.name}</option>{/each}
    </select>
    <button class="icon" title={t("package.open")} onclick={() => pick(which)}><FolderOpen size={15} /></button>
  </label>
{/snippet}

{#snippet row(at: number)}
  {const change = $derived(shown[at]!)}
  <button class={["row", { active: change === selected }]} title={change.path} onclick={() => (selected = change)}>
    <b class={change.kind}>{KINDS.find((item) => item.kind === change.kind)!.mark}</b>
    <span class="lines">
      <span class="ellipsis">{baseName(change.path)}</span>
      <span class="ellipsis dir">{dirName(change.path)}</span>
    </span>
    <span class="size">{formatBytes(change.new_size ?? change.old_size ?? 0)}</span>
  </button>
{/snippet}

<header>
  {@render side(t("compare.old"), old, (id) => (old = id), "old")}
  <ArrowRight size={16} />
  {@render side(t("compare.new"), next, (id) => (next = id), "new")}
  <label class="check"><input type="checkbox" bind:checked={skipRemoved} onchange={removedToggled} />{t("compare.skipRemoved")}</label>
  <button
    class="button primary"
    disabled={old === null || next === null || old === next || app.job !== null}
    onclick={compare}>{t("compare.start")}</button
  >
</header>

{#if result}
  <div class="result">
    <div class="changes">
      <div class="kinds">
        {#each KINDS as { kind, mark } (kind)}
          <button class={{ off: hidden.has(kind) }} onclick={() => toggle(kind)}
            ><b class={kind}>{mark}</b>{formatNumber(count(kind))}</button
          >
        {/each}
        <span class="ellipsis">{t("compare.same", { count: result.same })}</span>
      </div>
      <input class="field" placeholder={t("compare.filter")} bind:value={filter} spellcheck="false" />
      <div class="list">
        {#if shown.length}<VirtualList count={shown.length} rowHeight={42} {row} />{:else}<Message
            text={t("compare.none")}
          />{/if}
      </div>
    </div>
    <div class="diff">
      {#if selected}
        {#key selected}<DiffView change={selected} oldPackage={result.old} newPackage={result.new} />{/key}
      {:else}
        <Message text={t("compare.select")} />
      {/if}
    </div>
  </div>
{:else}
  <Message text={t("compare.hint")} />
{/if}

<style>
  header {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px 10px;
    flex: none;
    padding: 9px 12px 9px 16px;
    border-bottom: 1px solid var(--line);
    color: var(--dim);
  }

  header label {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  header select {
    max-width: 200px;
    color: var(--text);
  }

  .check {
    margin-left: auto;
  }

  .check input {
    accent-color: var(--accent);
  }

  .result {
    display: flex;
    flex: 1;
    min-height: 0;
  }

  .changes {
    display: flex;
    flex-direction: column;
    flex: none;
    width: 330px;
    padding: 10px 0 0 10px;
    border-right: 1px solid var(--line);
  }

  .kinds {
    display: flex;
    align-items: center;
    gap: 4px;
    margin-bottom: 8px;
    color: var(--faint);
    font-size: 12px;
  }

  .kinds button {
    display: flex;
    gap: 6px;
    height: 24px;
    align-items: center;
    padding: 0 8px;
    border-radius: 6px;
    background: var(--raised);
    color: var(--text);
  }

  .kinds button.off {
    opacity: 0.4;
  }

  .kinds span {
    margin-left: 6px;
  }

  .changes .field {
    margin: 0 10px 8px 0;
  }

  .list {
    flex: 1;
    min-height: 0;
  }

  .row {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    height: 100%;
    padding: 0 10px;
    border-radius: 8px;
    text-align: left;
  }

  .row:hover {
    background: var(--hover);
  }

  .row.active {
    background: var(--active);
  }

  .lines {
    display: grid;
    flex: 1;
    min-width: 0;
    line-height: 1.3;
  }

  .dir,
  .size {
    color: var(--faint);
    font-size: 11.5px;
  }

  b {
    font-family: var(--mono);
    font-size: 12px;
  }

  .changed {
    color: var(--amber);
  }

  .added {
    color: var(--green);
  }

  .removed {
    color: var(--red);
  }

  .diff {
    flex: 1;
    min-width: 0;
  }
</style>
