<script lang="ts">
  import * as api from "../lib/api";
  import { mimeType } from "../lib/files";
  import { t } from "../lib/i18n.svelte";
  import Message from "./Message.svelte";
  import PanZoom from "./PanZoom.svelte";

  let { packageId, file, path }: { packageId: number; file: number; path: string } = $props();

  let image = $state<{ url: string; width: number; height: number } | null>(null);
  let error = $state<string | null>(null);

  $effect(() => {
    let url: string | undefined;
    let gone = false;
    api
      .readFile(packageId, file)
      .then(async (data) => {
        if (gone) return;
        url = URL.createObjectURL(new Blob([data], { type: mimeType(path) }));
        const element = new Image();
        element.src = url;
        await element.decode().catch(() => Promise.reject(new Error(t("image.damaged"))));
        // An SVG without a size of its own reports none.
        if (!gone) image = { url, width: element.naturalWidth || 512, height: element.naturalHeight || 512 };
      })
      .catch((reason) => (error = api.errorText(reason)));
    return () => {
      gone = true;
      if (url) URL.revokeObjectURL(url);
    };
  });
</script>

{#if error}
  <Message text={error} error />
{:else if image}
  <PanZoom width={image.width} height={image.height}><img src={image.url} alt={path} draggable="false" /></PanZoom>
{/if}
