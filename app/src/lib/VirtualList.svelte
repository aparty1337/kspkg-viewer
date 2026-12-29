<script lang="ts">
  import type { Snippet } from "svelte";

  interface Props {
    count: number;
    rowHeight?: number;
    row: Snippet<[number]>;
    /** Called with the visible range whenever it changes. */
    onrange?: (first: number, last: number) => void;
  }

  let { count, rowHeight = 26, row, onrange }: Props = $props();

  // Browsers stop laying out elements at about 33 million pixels; longer lists are scrolled
  // proportionally instead.
  const MAX_HEIGHT = 16_000_000;
  const OVERSCAN = 6;

  let viewport: HTMLDivElement;
  let height = $state(0);
  let scrollTop = $state(0);

  const total = $derived(count * rowHeight);
  const spacer = $derived(Math.min(total, MAX_HEIGHT));
  const ratio = $derived(spacer > height ? (total - height) / (spacer - height) : 1);
  const offset = $derived(scrollTop * ratio);
  const first = $derived(Math.max(0, Math.floor(offset / rowHeight) - OVERSCAN));
  const last = $derived(Math.min(count, Math.ceil((offset + height) / rowHeight) + OVERSCAN));
  const visible = $derived(Array.from({ length: Math.max(0, last - first) }, (_, at) => first + at));
  const top = $derived(scrollTop + first * rowHeight - offset);

  $effect(() => onrange?.(first, last));

  export function scrollTo(index: number) {
    const target = index * rowHeight;
    if (target >= offset && target + rowHeight <= offset + height) return;
    viewport.scrollTop = Math.max(0, target - height / 2) / ratio;
  }
</script>

<div class="viewport" bind:this={viewport} bind:clientHeight={height} onscroll={() => (scrollTop = viewport.scrollTop)}>
  <div class="spacer" style:height="{spacer}px">
    <div class="rows" style:transform="translateY({top}px)">
      {#each visible as index (index)}
        <div style:height="{rowHeight}px">{@render row(index)}</div>
      {/each}
    </div>
  </div>
</div>

<style>
  .viewport {
    height: 100%;
    overflow: auto;
    contain: strict;
  }

  .spacer {
    position: relative;
    min-width: 100%;
    width: max-content;
  }

  .rows {
    position: absolute;
    inset: 0 0 auto;
  }
</style>
