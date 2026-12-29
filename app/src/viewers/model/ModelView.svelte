<script lang="ts">
  import Grid3x3 from "@lucide/svelte/icons/grid-3x3";
  import Palette from "@lucide/svelte/icons/palette";
  import RotateCcw from "@lucide/svelte/icons/rotate-ccw";
  import TriangleAlert from "@lucide/svelte/icons/triangle-alert";

  import * as api from "../../lib/api";
  import { t } from "../../lib/i18n.svelte";
  import Message from "../Message.svelte";
  import type { Scene } from "./scene";
  import { drawThumbnails } from "./thumbnails";
  import { type Choice, Viewer } from "./viewer";

  let { packageId, path }: { packageId: number; path: string } = $props();

  let canvas = $state<HTMLCanvasElement>();
  let viewer = $state.raw<Viewer | null>(null);
  let scene = $state.raw<Scene | null>(null);
  let choice = $state<Choice>({ livery: 0, rim: 0, lod: 0, wireframe: false });
  let error = $state<string | null>(null);
  let problems = $state<string[]>([]);
  let counts = $state<{ vertices: number; triangles: number } | null>(null);
  let textures = $state(0);
  let panel = $state<"liveries" | "problems" | null>(null);
  let panelWidth = $state(0);
  let pictures = $state<Record<string, string>>({});

  const lods = $derived(scene ? scene.parts[scene.liveries[choice.livery]!.parts[0]!.part]!.lods : []);
  /** Liveries under the version of the car they belong to. */
  const versions = $derived.by(() => {
    const groups: { name: string; liveries: number[] }[] = [];
    scene?.liveries.forEach(({ version }, at) => {
      const group = groups.find(({ name }) => name === version);
      if (group) group.liveries.push(at);
      else groups.push({ name: version, liveries: [at] });
    });
    return groups;
  });

  // Every file gets a canvas of its own, since a canvas cannot outlive its WebGL context.
  $effect(() => {
    if (!canvas) return;
    const [target, from, file] = [canvas, packageId, path];
    let gone = false;
    let view: Viewer | undefined;
    [scene, viewer, error, problems, counts, textures, panel] = [null, null, null, [], null, 0, null];
    api
      .modelScene<Scene>(from, file)
      .then((found) => {
        if (gone) return;
        view = new Viewer(target, from, found, {
          shown: (vertices, triangles) => (counts = { vertices, triangles }),
          loading: (count) => (textures = count),
          problem: (text) => (problems = [...problems, text]),
        });
        problems = found.problems;
        choice = { livery: found.livery, rim: found.liveries[found.livery]!.rim, lod: 0, wireframe: false };
        scene = found;
        viewer = view;
        if (found.liveries.length > 1) panel = "liveries";
      })
      .catch((reason) => {
        if (!gone) error = api.errorText(reason);
      });
    return () => {
      gone = true;
      view?.dispose();
    };
  });

  $effect(() => {
    if (!viewer) return;
    error = null;
    viewer.show($state.snapshot(choice)).catch((reason) => (error = api.errorText(reason)));
  });

  $effect(() => viewer?.cover(panel ? panelWidth + 14 : 0));

  $effect(() => {
    if (panel !== "liveries" || !scene) return;
    const paths = scene.liveries.flatMap(({ thumbnail }) => (thumbnail ? [thumbnail] : []));
    const stop = drawThumbnails(packageId, paths, (picture, url) => (pictures[picture] = url));
    return () => {
      stop();
      pictures = {};
    };
  });

  function pick(livery: number) {
    choice.livery = livery;
    choice.rim = scene!.liveries[livery]!.rim;
  }

  const toggle = (which: typeof panel) => (panel = panel === which ? null : which);
</script>

<div class="view">
  {#key `${packageId}|${path}`}
    <canvas bind:this={canvas}></canvas>
  {/key}
</div>

{#if error}
  <div class="cover"><Message text={error} error /></div>
{:else if !counts}
  <div class="cover"><Message text={t("model.loading")} /></div>
{/if}

{#if scene && panel === "liveries"}
  <aside bind:offsetWidth={panelWidth}>
    {#each versions as version (version.name)}
      {#if version.name}<h3 class="ellipsis" title={version.name}>{version.name}</h3>{/if}
      {#each version.liveries as at (at)}
        {const livery = $derived(scene.liveries[at]!)}
        {const picture = $derived(livery.thumbnail ? pictures[livery.thumbnail] : undefined)}
        <button class={["livery", { on: at === choice.livery }]} onclick={() => pick(at)}>
          <span class="picture">{#if picture}<img src={picture} alt="" />{/if}</span>
          <span class="ellipsis" title={livery.name}>{livery.name || t("model.unnamed", { number: at + 1 })}</span>
        </button>
      {/each}
    {/each}
  </aside>
{:else if panel === "problems"}
  <aside class="problems selectable" bind:offsetWidth={panelWidth}>
    <h3>{t("model.problems")}</h3>
    {#each problems as problem, at (at)}<p>{problem}</p>{/each}
  </aside>
{/if}

{#if scene}
  <div class="bar">
    {#if scene.liveries.length > 1}
      <button
        class={["icon", { on: panel === "liveries" }]}
        title={t("model.liveries")}
        onclick={() => toggle("liveries")}><Palette size={15} /></button
      >
    {/if}
    {#if scene.rims.length > 1}
      <select title={t("model.rims")} bind:value={choice.rim}>
        {#each scene.rims as rim, at (at)}<option value={at}>{rim.name || at + 1}</option>{/each}
      </select>
    {/if}
    {#if lods.length > 1}
      <select title={t("model.lod")} bind:value={choice.lod}>
        {#each lods as lod, at (at)}
          <option value={at}>LOD {lod.distance ? t("model.lodDistance", { lod: at, distance: lod.distance }) : at}</option>
        {/each}
      </select>
    {/if}
    <button
      class={["icon", { on: choice.wireframe }]}
      title={t("model.wireframe")}
      onclick={() => (choice.wireframe = !choice.wireframe)}><Grid3x3 size={15} /></button
    >
    <button class="icon" title={t("model.reset")} onclick={() => viewer?.reset()}><RotateCcw size={15} /></button>
    {#if counts && !error}
      <span title={t("model.vertices", { count: counts.vertices })}
        >{t("model.triangles", { count: counts.triangles })}</span
      >
    {/if}
    {#if textures > 0}<span class="faint">{t("model.textures", { count: textures })}</span>{/if}
    {#if problems.length > 0}
      <button
        class={["icon warning", { on: panel === "problems" }]}
        title={t("model.problems")}
        onclick={() => toggle("problems")}><TriangleAlert size={15} /></button
      >
    {/if}
  </div>
{/if}

<style>
  .view {
    position: absolute;
    inset: 0;
    overflow: hidden;
  }

  canvas {
    display: block;
    outline: none;
  }

  .cover {
    position: absolute;
    inset: 0;
    background: var(--bg);
  }

  .bar {
    position: absolute;
    bottom: 14px;
    left: 50%;
    display: flex;
    align-items: center;
    gap: 4px;
    max-width: calc(100% - 28px);
    padding: 4px;
    border: 1px solid var(--line-strong);
    border-radius: 11px;
    background: #0c0c0ce6;
    color: var(--dim);
    transform: translateX(-50%);
  }

  .bar span {
    padding: 0 8px;
    white-space: nowrap;
  }

  .faint {
    color: var(--faint);
  }

  .bar .icon {
    width: 26px;
    height: 26px;
  }

  .bar .warning {
    color: var(--amber);
  }

  select {
    min-width: 0;
    height: 26px;
    padding: 0 4px;
    border: 0;
    border-radius: 7px;
    background: var(--active);
    text-overflow: ellipsis;
  }

  aside {
    position: absolute;
    top: 14px;
    right: 14px;
    display: grid;
    grid-auto-rows: max-content;
    gap: 4px;
    width: 164px;
    max-height: calc(100% - 28px);
    padding: 8px;
    border: 1px solid var(--line);
    border-radius: 11px;
    background: #0c0c0ce6;
    overflow: hidden auto;
    /* Pictures arrive one by one and must not move the list. */
    overflow-anchor: none;
  }

  h3 {
    margin: 4px 4px 2px;
    color: var(--faint);
    font-size: 11px;
    font-weight: 500;
  }

  .livery {
    display: grid;
    gap: 5px;
    padding: 4px 4px 6px;
    border: 1px solid transparent;
    border-radius: 8px;
    color: var(--dim);
    font-size: 12px;
    text-align: left;
  }

  .livery:hover {
    background: var(--hover);
    color: var(--text);
  }

  .livery.on {
    border-color: var(--accent-line);
    background: var(--accent-bg);
    color: var(--text);
  }

  .picture {
    display: block;
    aspect-ratio: 232 / 108;
    border-radius: 5px;
    background: var(--active);
    overflow: hidden;
  }

  img {
    display: block;
    width: 100%;
  }

  .problems {
    width: 340px;
    font-size: 12px;
  }

  p {
    margin: 0 4px 4px;
    color: var(--dim);
    overflow-wrap: anywhere;
  }
</style>
