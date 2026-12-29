<script lang="ts">
  import * as api from "../lib/api";
  import { app } from "../lib/app.svelte";
  import { looksLikePath } from "../lib/files";
  import { t } from "../lib/i18n.svelte";
  import VirtualList from "../lib/VirtualList.svelte";
  import Message from "./Message.svelte";

  let { packageId, file }: { packageId: number; file: number } = $props();

  let filter = $state("");
  const all = $derived(api.strings(packageId, file));
</script>

{#await all then { strings, truncated }}
  {const shown = $derived(strings.filter((item) => item.text.toLowerCase().includes(filter.toLowerCase())))}
  {#snippet row(at: number)}
    {const item = $derived(shown[at]!)}
    <div class="row mono">
      <span class="offset">{item.offset.toString(16).padStart(8, "0")}</span>
      {#if looksLikePath(item.text)}
        <button onclick={() => app.openPath(packageId, item.text)}>{item.text}</button>
      {:else}
        <span class="selectable">{item.text}</span>
      {/if}
    </div>
  {/snippet}
  <div class="strings">
    <input
      class="field"
      placeholder={t("strings.filter", { count: strings.length })}
      bind:value={filter}
      spellcheck="false"
    />
    {#if truncated}<div class="note">{t("strings.truncated", { count: strings.length })}</div>{/if}
    <div class="list">
      {#if shown.length}<VirtualList count={shown.length} rowHeight={22} {row} />{:else}<Message
          text={t("strings.none")}
        />{/if}
    </div>
  </div>
{:catch reason}
  <Message text={api.errorText(reason)} error />
{/await}

<style>
  .strings {
    display: flex;
    flex-direction: column;
    height: 100%;
  }

  input {
    margin: 12px 16px;
  }

  .note {
    margin: -4px 18px 8px;
    color: var(--amber);
    font-size: 12px;
  }

  .list {
    flex: 1;
    min-height: 0;
  }

  .row {
    display: flex;
    gap: 20px;
    padding: 0 18px;
    line-height: 22px;
    white-space: pre;
  }

  .offset {
    color: var(--faint);
  }

  button {
    color: var(--accent);
    cursor: pointer;
  }

  button:hover {
    text-decoration: underline;
  }
</style>
