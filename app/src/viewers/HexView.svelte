<script lang="ts">
  import { SvelteMap } from "svelte/reactivity";

  import * as api from "../lib/api";
  import { app } from "../lib/app.svelte";
  import { t } from "../lib/i18n.svelte";
  import VirtualList from "../lib/VirtualList.svelte";
  import Message from "./Message.svelte";

  let { packageId, file, size }: { packageId: number; file: number; size: number } = $props();

  const WIDTH = 16;
  const PAGE = 0x4000;
  const pages = new SvelteMap<number, Uint8Array>();
  const loading = new Set<number>();
  let list = $state<VirtualList>();
  let jump = $state("");

  const digits = $derived(Math.max(8, size.toString(16).length));

  async function load(first: number, last: number) {
    for (let page = Math.floor((first * WIDTH) / PAGE); page * PAGE < Math.min(last * WIDTH, size); page++) {
      if (pages.has(page) || loading.has(page)) continue;
      loading.add(page);
      const data = await app.attempt(() => api.readFile(packageId, file, page * PAGE, PAGE));
      loading.delete(page);
      if (data) pages.set(page, data);
    }
  }

  function bytes(row: number): Uint8Array {
    const start = row * WIDTH;
    return pages.get(Math.floor(start / PAGE))?.subarray(start % PAGE, (start % PAGE) + WIDTH) ?? new Uint8Array();
  }

  const hex = (data: Uint8Array) =>
    Array.from(data, (byte, at) => byte.toString(16).padStart(2, "0") + (at === 7 ? "  " : " ")).join("");
  const text = (data: Uint8Array) =>
    Array.from(data, (byte) => (byte >= 32 && byte < 127 ? String.fromCharCode(byte) : "·")).join("");

  const target = $derived(/^\s*(0x)?[\da-f]+\s*$/i.test(jump) ? parseInt(jump, 16) : NaN);
  const invalid = $derived(jump.trim() !== "" && !(target < size));
</script>

{#snippet row(index: number)}
  {const data = $derived(bytes(index))}
  <div class="row mono">
    <span class="offset">{(index * WIDTH).toString(16).padStart(digits, "0")}</span>
    <span class="hex selectable">{hex(data)}</span>
    <span class="text selectable">{text(data)}</span>
  </div>
{/snippet}

{#if size === 0}
  <Message text={t("file.empty")} />
{:else}
  <VirtualList bind:this={list} count={Math.ceil(size / WIDTH)} rowHeight={21} {row} onrange={load} />
  <input
    class={["field mono", { invalid }]}
    placeholder={t("hex.jump")}
    bind:value={jump}
    onkeydown={(event) => event.key === "Enter" && target < size && list?.scrollTo(Math.floor(target / WIDTH))}
    spellcheck="false"
  />
{/if}

<style>
  .row {
    display: flex;
    gap: 24px;
    padding: 0 18px;
    line-height: 21px;
    white-space: pre;
  }

  .offset {
    color: var(--faint);
  }

  .hex {
    width: 50ch;
  }

  .text {
    color: #a5d177;
  }

  input {
    position: absolute;
    top: 10px;
    right: 20px;
    width: 150px;
  }

  input.invalid {
    border-color: var(--red);
  }
</style>
