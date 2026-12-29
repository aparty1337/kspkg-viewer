<script lang="ts">
  import CircleAlert from "@lucide/svelte/icons/circle-alert";
  import Info from "@lucide/svelte/icons/info";
  import X from "@lucide/svelte/icons/x";
  import { fly } from "svelte/transition";

  import { app } from "../lib/app.svelte";
  import { t } from "../lib/i18n.svelte";
</script>

<div class="toasts" role="status">
  {#each app.toasts as toast (toast.id)}
    <div class={["toast", { error: toast.kind === "error" }]} transition:fly={{ y: 12, duration: 140 }}>
      {#if toast.kind === "error"}<CircleAlert size={16} />{:else}<Info size={16} />{/if}
      <span class="selectable">{toast.text}</span>
      {#if toast.action}<button class="action" onclick={toast.action.run}>{toast.action.label}</button>{/if}
      <button class="icon" title={t("toast.dismiss")} onclick={() => app.dismiss(toast.id)}><X size={14} /></button>
    </div>
  {/each}
</div>

<style>
  .toasts {
    position: fixed;
    right: 20px;
    bottom: 20px;
    z-index: 40;
    display: grid;
    gap: 8px;
    justify-items: end;
  }

  .toast {
    display: flex;
    align-items: center;
    gap: 10px;
    max-width: 460px;
    padding: 8px 8px 8px 14px;
    border: 1px solid var(--line-strong);
    border-radius: 11px;
    background: #101010;
    box-shadow: 0 12px 32px #000c;
  }

  .toast > :global(svg) {
    flex: none;
    color: var(--accent);
  }

  .toast.error > :global(svg) {
    color: var(--red);
  }

  .toast span {
    overflow-wrap: anywhere;
  }

  .action {
    flex: none;
    color: var(--accent);
  }
</style>
