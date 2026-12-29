<script lang="ts">
  import type { Snippet } from "svelte";

  let { title, hint, children }: { title: string; hint?: string; children: Snippet } = $props();
</script>

<div class="page">
  <div class="column">
    <h1>{title}</h1>
    {#if hint}<p>{hint}</p>{/if}
    {@render children()}
  </div>
</div>

<style>
  .page {
    height: 100%;
    overflow: auto;
  }

  .column {
    max-width: 860px;
    margin: 0 auto;
    padding: 32px 32px 48px;
  }

  h1 {
    margin: 0;
    font-size: 20px;
    font-weight: 550;
  }

  p {
    max-width: 660px;
    margin: 6px 0 24px;
    color: var(--dim);
  }
</style>
