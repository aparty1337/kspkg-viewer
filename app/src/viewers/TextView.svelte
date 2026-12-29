<script lang="ts">
  import { EditorView } from "@codemirror/view";

  import * as api from "../lib/api";
  import { app } from "../lib/app.svelte";
  import { viewer } from "./editor";
  import Message from "./Message.svelte";

  let { packageId, file, path }: { packageId: number; file: number; path: string } = $props();

  let host = $state<HTMLDivElement>();
  let error = $state<string | null>(null);

  $effect(() => {
    const parent = host;
    if (!parent) return;
    let view: EditorView | undefined;
    let gone = false;
    api
      .readFile(packageId, file)
      .then((data) => {
        if (gone) return;
        const follow = (path: string) => void app.openPath(packageId, path);
        view = new EditorView({ parent, doc: new TextDecoder().decode(data), extensions: viewer(path, follow) });
      })
      .catch((reason) => (error = api.errorText(reason)));
    return () => {
      gone = true;
      view?.destroy();
    };
  });
</script>

{#if error}<Message text={error} error />{:else}<div bind:this={host}></div>{/if}

<style>
  div {
    height: 100%;
  }
</style>
