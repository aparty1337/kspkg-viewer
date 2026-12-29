<script lang="ts">
  import type { Snippet } from "svelte";

  import { t } from "../lib/i18n.svelte";

  interface Props {
    width: number;
    height: number;
    children: Snippet;
    /** Controls next to the zoom level. */
    tools?: Snippet;
  }

  let { width, height, children, tools }: Props = $props();

  let boxWidth = $state(0);
  let boxHeight = $state(0);
  /** `null` fits the image into the view. */
  let zoom = $state<number | null>(null);
  let x = $state(0);
  let y = $state(0);
  let dragging = $state(false);

  const fitting = $derived(Math.min(1, (boxWidth - 48) / width, (boxHeight - 48) / height));
  const scale = $derived(zoom ?? Math.max(0.001, fitting));

  function zoomTo(next: number, atX = 0, atY = 0) {
    next = Math.min(64, Math.max(0.02, next));
    x = atX - ((atX - x) * next) / scale;
    y = atY - ((atY - y) * next) / scale;
    zoom = next;
  }

  function wheel(event: WheelEvent) {
    event.preventDefault();
    const box = (event.currentTarget as HTMLElement).getBoundingClientRect();
    const [atX, atY] = [event.clientX - box.x - box.width / 2, event.clientY - box.y - box.height / 2];
    zoomTo(scale * Math.exp(-event.deltaY / 500), atX, atY);
  }

  function reset(next: number | null) {
    zoom = next;
    x = 0;
    y = 0;
  }
</script>

<div
  class={["box", { dragging }]}
  role="presentation"
  bind:clientWidth={boxWidth}
  bind:clientHeight={boxHeight}
  onwheel={wheel}
  onpointerdown={(event) => {
    event.currentTarget.setPointerCapture(event.pointerId);
    dragging = true;
  }}
  onpointermove={(event) => {
    if (!dragging) return;
    x += event.movementX;
    y += event.movementY;
    zoom ??= scale;
  }}
  onpointerup={() => (dragging = false)}
  ondblclick={() => reset(zoom === null ? 1 : null)}
>
  <div
    class={["content", { pixels: scale >= 3 }]}
    style:width="{width}px"
    style:height="{height}px"
    style:transform="translate(-50%, -50%) translate({x}px, {y}px) scale({scale})"
  >
    {@render children()}
  </div>
</div>
<div class="bar">
  {@render tools?.()}
  <span class="mono">{width} × {height}</span>
  <button class={{ on: zoom === null }} onclick={() => reset(null)}>{t("image.fit")}</button>
  <button class={{ on: zoom === 1 }} onclick={() => reset(1)}>100%</button>
  <span class="mono level">{Math.round(scale * 100)}%</span>
</div>

<style>
  .box {
    position: absolute;
    inset: 0;
    overflow: hidden;
    cursor: grab;
  }

  .dragging {
    cursor: grabbing;
  }

  .content {
    position: absolute;
    top: 50%;
    left: 50%;
    background: repeating-conic-gradient(#1b1b1b 0 25%, #101010 0 50%) 0 0 / 16px 16px;
  }

  .content :global(> *) {
    display: block;
    width: 100%;
    height: 100%;
  }

  .pixels :global(> *) {
    image-rendering: pixelated;
  }

  .bar {
    position: absolute;
    bottom: 14px;
    left: 50%;
    display: flex;
    align-items: center;
    gap: 4px;
    width: max-content;
    max-width: calc(100% - 28px);
    padding: 4px 12px 4px 6px;
    border: 1px solid var(--line-strong);
    border-radius: 11px;
    background: #0c0c0ce6;
    color: var(--dim);
    transform: translateX(-50%);
  }

  .bar span {
    padding: 0 6px;
    white-space: nowrap;
  }

  .bar :global(button) {
    height: 24px;
    padding: 0 8px;
    border-radius: 6px;
    white-space: nowrap;
  }

  .bar :global(button:hover) {
    color: var(--text);
  }

  .bar :global(button.on) {
    background: var(--active);
    color: var(--text);
  }

  .level {
    min-width: 46px;
    text-align: right;
  }
</style>
