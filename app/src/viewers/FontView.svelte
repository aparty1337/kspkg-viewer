<script lang="ts">
  import * as api from "../lib/api";
  import { t } from "../lib/i18n.svelte";
  import Message from "./Message.svelte";

  let { packageId, file }: { packageId: number; file: number } = $props();

  const SIZES = [14, 20, 32, 56, 88];
  const family = $derived(`package-font-${packageId}-${file}`);
  let ready = $state(false);
  let error = $state<string | null>(null);
  let sample = $state("ABCDEFGHIJKLMNOPQRSTUVWXYZ abcdefghijklmnopqrstuvwxyz 0123456789 АБВГД абвгд 汉字");

  $effect(() => {
    let face: FontFace | undefined;
    let gone = false;
    api
      .readFile(packageId, file)
      .then(async (data) => {
        face = await new FontFace(family, data.buffer as ArrayBuffer).load();
        if (gone) return;
        document.fonts.add(face);
        ready = true;
      })
      .catch((reason) => (error = api.errorText(reason)));
    return () => {
      gone = true;
      if (face) document.fonts.delete(face);
    };
  });
</script>

{#if error}
  <Message text={error} error />
{:else if ready}
  <div class="font">
    <input class="field" bind:value={sample} title={t("font.sample")} spellcheck="false" />
    {#each SIZES as size (size)}
      <p class="selectable" style:font-family={family} style:font-size="{size}px">{sample}</p>
    {/each}
  </div>
{/if}

<style>
  .font {
    height: 100%;
    overflow: auto;
    padding: 20px 24px;
  }

  input {
    width: 100%;
  }

  p {
    margin: 20px 0 0;
    line-height: 1.25;
    overflow-wrap: anywhere;
  }
</style>
