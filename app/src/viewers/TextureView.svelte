<script lang="ts">
  import * as api from "../lib/api";
  import { t } from "../lib/i18n.svelte";
  import Message from "./Message.svelte";
  import PanZoom from "./PanZoom.svelte";
  import { TextureCanvas, type Look } from "./textureCanvas";

  let { packageId, path }: { packageId: number; path: string } = $props();

  const CHANNELS = ["R", "G", "B", "A"];

  let canvas = $state<HTMLCanvasElement>();
  let renderer: TextureCanvas | undefined;
  let header = $state.raw<api.TextureHeader | null>(null);
  let error = $state<string | null>(null);
  let mip = $state(0);
  let layer = $state(0);
  const look = $state<Look>({ channels: [true, true, true, true], exposure: 0 });

  // A mip is asked for by its size; the first one needs no header to know it.
  const maxSide = $derived(header && mip > 0 ? Math.max(1, Math.max(header.width, header.height) >> mip) : 16384);
  const layers = $derived(!header ? 1 : header.volume ? Math.max(1, header.layers >> mip) : header.layers);
  const shownLayer = $derived(Math.min(layer, layers - 1));

  $effect(() => {
    if (!canvas) return;
    try {
      renderer = new TextureCanvas(canvas);
    } catch (reason) {
      error = api.errorText(reason);
    }
    return () => renderer?.dispose();
  });

  $effect(() => {
    let gone = false;
    api
      .texture(packageId, path, { layer: shownLayer, maxSide })
      .then((frame) => {
        if (gone || !renderer) return;
        renderer.load(frame);
        header = frame.header;
        renderer.draw($state.snapshot(look) as Look);
        error = null;
      })
      .catch((reason) => {
        if (!gone) error = api.errorText(reason);
      });
    return () => (gone = true);
  });

  $effect(() => renderer?.draw($state.snapshot(look) as Look));

  /** A click shows one channel alone, a second click all of them; Ctrl toggles. */
  function pick(at: number, toggle: boolean) {
    const alone = look.channels.every((on, other) => on === (other === at));
    look.channels = CHANNELS.map((_, other) =>
      toggle ? (other === at ? !look.channels[other] : look.channels[other]) : alone || other === at,
    ) as Look["channels"];
  }
</script>

{#snippet tools()}
  {#if header}
    <span class="mono">{header.format}</span>
    {#each CHANNELS as channel, at (channel)}
      <button class={{ on: look.channels[at] }} title={t("texture.channel")} onclick={(event) => pick(at, event.ctrlKey)}
        >{channel}</button
      >
    {/each}
    {#if header.mips > 1}
      <select title={t("texture.mip")} bind:value={mip}>
        {#each { length: header.mips }, level (level)}<option value={level}>mip {level}</option>{/each}
      </select>
    {/if}
    {#if layers > 1}
      <label title={t("texture.layer")}>
        <input type="range" min="0" max={layers - 1} bind:value={layer} />
        <span class="mono">{shownLayer + 1}/{layers}</span>
      </label>
    {/if}
    {#if header.encoding === "bc6h" || header.format.endsWith("F")}
      <label title={t("texture.exposure")}>
        <input type="range" min="-6" max="6" step="0.25" bind:value={look.exposure} />
        <span class="mono">{look.exposure > 0 ? "+" : ""}{look.exposure} EV</span>
      </label>
    {/if}
  {/if}
{/snippet}

<PanZoom width={header?.width ?? 1} height={header?.height ?? 1} {tools}>
  <canvas class={{ hidden: error !== null }} bind:this={canvas}></canvas>
</PanZoom>
{#if error}<div class="error"><Message text={error} error /></div>{/if}

<style>
  .hidden {
    visibility: hidden;
  }

  .error {
    position: absolute;
    inset: 0;
    pointer-events: none;
  }

  select {
    height: 24px;
    border: 0;
    border-radius: 6px;
    background: var(--active);
  }

  label {
    display: flex;
    align-items: center;
  }

  input[type="range"] {
    width: 90px;
    accent-color: var(--accent);
  }
</style>
