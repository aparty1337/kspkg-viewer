<script lang="ts">
  import ChevronRight from "@lucide/svelte/icons/chevron-right";
  import { SvelteMap } from "svelte/reactivity";

  import * as api from "../lib/api";
  import { app } from "../lib/app.svelte";
  import { looksLikePath } from "../lib/files";
  import { formatBytes, formatNumber, t } from "../lib/i18n.svelte";
  import VirtualList from "../lib/VirtualList.svelte";
  import Message from "./Message.svelte";

  let { packageId, file }: { packageId: number; file: number } = $props();

  interface Row {
    node: api.Node;
    depth: number;
    key: string;
    /** Position among fields of the same name, when there are several. */
    index: number | null;
  }

  const root = $derived(api.decodeFile(packageId, file));
  const open = new SvelteMap<string, api.Node[]>();

  function rows(nodes: api.Node[]): Row[] {
    const out: Row[] = [];
    const walk = (nodes: api.Node[], depth: number, prefix: string) => {
      const counts = new Map<number, number>();
      for (const node of nodes) counts.set(node.number, (counts.get(node.number) ?? 0) + 1);
      const seen = new Map<number, number>();
      nodes.forEach((node, at) => {
        const index = seen.get(node.number) ?? 0;
        seen.set(node.number, index + 1);
        const key = `${prefix}${at}/`;
        out.push({ node, depth, key, index: counts.get(node.number)! > 1 ? index : null });
        const children = open.get(key);
        if (children) walk(children, depth + 1, key);
      });
    };
    walk(nodes, 0, "");
    return out;
  }

  async function toggle({ node, key }: Row) {
    if (node.kind !== "message") return;
    if (open.has(key)) open.delete(key);
    else {
      const decoded = await app.attempt(() => api.decodeFile(packageId, file, node.range, node.type));
      if (!decoded) return;
      open.set(key, decoded.nodes);
      if (decoded.truncated) app.toast(t("data.truncated", { count: decoded.nodes.length }));
    }
  }
</script>

{#await root then decoded}
  {const all = $derived(rows(decoded.nodes))}
  {#snippet row(at: number)}
    {const item = $derived(all[at]!)}
    {const node = $derived(item.node)}
    <div class={["row", { message: node.kind === "message" }]} style:padding-left="{14 + item.depth * 18}px">
      {#if node.kind === "message"}
        <button class={["toggle", { open: open.has(item.key) }]} onclick={() => toggle(item)}
          ><ChevronRight size={14} /></button
        >
      {:else}
        <span class="toggle"></span>
      {/if}
      <span
        class={["name", { unknown: node.name === null }]}
        title="#{node.number}"
        role="presentation"
        ondblclick={() => toggle(item)}
        >{node.name ?? `#${node.number}`}{#if item.index !== null}<i>[{item.index}]</i>{/if}</span
      >
      {#if node.kind === "message"}
        <span class="summary ellipsis">{node.summary}</span>
        <span class="type">{node.type_name ?? ""} {formatBytes(node.range.end - node.range.start)}</span>
      {:else if node.kind === "text"}
        {#if looksLikePath(node.text)}
          <button class="link ellipsis" onclick={() => app.openPath(packageId, node.text)}>{node.text}</button>
        {:else}
          <span class="text ellipsis selectable">{node.text}{node.cut ? "…" : ""}</span>
        {/if}
      {:else if node.kind === "number"}
        <span class="number selectable">{node.text}</span>
      {:else if node.kind === "bool"}
        <span class="number">{node.value}</span>
      {:else if node.kind === "enum"}
        <span class="enum selectable">{node.name ?? node.number}</span>
      {:else if node.kind === "list"}
        <span class="number ellipsis selectable"
          >{node.preview.join(", ")}{node.count > node.preview.length ? " …" : ""}</span
        >
        <span class="type">{node.item} × {formatNumber(node.count)}</span>
      {:else}
        <span class="type">{formatBytes(node.range.end - node.range.start)}</span>
      {/if}
    </div>
  {/snippet}
  <div class="data mono">
    <div class="head">
      {#if decoded.type_name}<b>{decoded.type_name}</b>{:else}{t(
          app.game?.schemas ? "data.unknown" : "data.noSchemas",
        )}{/if}{#if decoded.truncated}
        · {t("data.truncated", { count: decoded.nodes.length })}{/if}
    </div>
    <div class="list">
      {#if all.length}<VirtualList count={all.length} rowHeight={23} {row} />{:else}<Message
          text={t("file.empty")}
        />{/if}
    </div>
  </div>
{:catch reason}
  <Message text={api.errorText(reason)} error />
{/await}

<style>
  .data {
    display: flex;
    flex-direction: column;
    height: 100%;
  }

  .head {
    padding: 10px 18px 6px;
    color: var(--faint);
  }

  .head b {
    color: #ff8a80;
    font-weight: 500;
  }

  .list {
    flex: 1;
    min-height: 0;
  }

  .row {
    display: flex;
    align-items: center;
    gap: 10px;
    height: 100%;
    max-width: calc(100vw - 300px);
    padding-right: 18px;
    white-space: pre;
  }

  .row:hover {
    background: #ffffff08;
  }

  .toggle {
    display: grid;
    flex: none;
    width: 14px;
    margin-right: -6px;
    color: var(--dim);
  }

  .toggle.open {
    rotate: 90deg;
  }

  .name {
    flex: none;
    color: #6aa5ff;
  }

  .name.unknown {
    color: var(--faint);
  }

  .name i {
    color: var(--faint);
    font-style: normal;
  }

  .summary,
  .type {
    color: var(--faint);
  }

  .type {
    flex: none;
  }

  .text {
    color: #a5d177;
  }

  .number {
    color: #f0a35e;
  }

  .enum {
    color: #c792ea;
  }

  .link {
    color: #a5d177;
    cursor: pointer;
    text-decoration: underline;
    text-decoration-color: #a5d17755;
    text-underline-offset: 3px;
  }

  .link:hover {
    text-decoration-color: currentColor;
  }
</style>
