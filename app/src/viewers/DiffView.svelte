<script lang="ts">
  import { unifiedMergeView } from "@codemirror/merge";
  import { EditorView } from "@codemirror/view";

  import * as api from "../lib/api";
  import { app } from "../lib/app.svelte";
  import { isImage, isMessage, isText, textureHeader } from "../lib/files";
  import { formatBytes, t } from "../lib/i18n.svelte";
  import { viewer } from "./editor";
  import ImageView from "./ImageView.svelte";
  import Message from "./Message.svelte";
  import TextureView from "./TextureView.svelte";

  interface Props {
    change: api.Change;
    oldPackage: number;
    newPackage: number;
  }

  let { change, oldPackage, newPackage }: Props = $props();

  /** Beyond this the comparison itself would freeze the page. */
  const MAX_TEXT = 3_000_000;

  const kind = $derived(
    isText(change.path)
      ? "text"
      : isImage(change.path)
        ? "image"
        : /\.texture(mips)?$/i.test(change.path)
          ? "texture"
          : isMessage(change.path)
            ? "data"
            : "binary",
  );
  const sides = $derived([
    { label: t("compare.old"), package: oldPackage, file: change.old, size: change.old_size },
    { label: t("compare.new"), package: newPackage, file: change.new, size: change.new_size },
  ]);
  let host = $state<HTMLDivElement>();
  let error = $state<string | null>(null);

  async function read(id: number, file: number | null): Promise<string> {
    if (file === null) return "";
    const text = kind === "data" ? await api.decodeText(id, file) : new TextDecoder().decode(await api.readFile(id, file));
    if (text.length > MAX_TEXT) throw new Error(t("compare.tooLarge"));
    return text;
  }

  $effect(() => {
    const parent = host;
    if (!parent) return;
    let view: EditorView | undefined;
    let gone = false;
    Promise.all([read(oldPackage, change.old), read(newPackage, change.new)])
      .then(([original, doc]) => {
        if (gone) return;
        if (original === doc) throw new Error(t("compare.sameText"));
        view = new EditorView({
          parent,
          doc,
          extensions: [
            viewer(kind === "data" ? "" : change.path),
            unifiedMergeView({
              original,
              mergeControls: false,
              highlightChanges: true,
              collapseUnchanged: { margin: 3, minSize: 6 },
              diffConfig: { scanLimit: 2000, timeout: 3000 },
            }),
          ],
        });
      })
      .catch((reason) => (error = api.errorText(reason)));
    return () => {
      gone = true;
      view?.destroy();
    };
  });
</script>

<div class="view">
  <div class="head">
    <span class="ellipsis selectable">{change.path}</span>
    <span class="sizes">
      {change.old_size === null ? "—" : formatBytes(change.old_size)} → {change.new_size === null
        ? "—"
        : formatBytes(change.new_size)}
    </span>
    {#each sides as side (side.label)}
      {#if side.file !== null}
        <button class="button" onclick={() => app.openFile(side.package, side.file!, change.path, true)}
          >{side.label}</button
        >
      {/if}
    {/each}
  </div>
  <div class="body">
    {#if error}
      <Message text={error} />
    {:else if kind === "text" || kind === "data"}
      <div class="editor" bind:this={host}></div>
    {:else if kind === "binary"}
      <Message text={t("compare.binary")} />
    {:else}
      <div class="pair">
        {#each sides as side (side.label)}
          <div>
            {#if side.file === null}
              <Message text={t("compare.absent")} />
            {:else if kind === "image"}
              <ImageView packageId={side.package} file={side.file} path={change.path} />
            {:else}
              <TextureView packageId={side.package} path={textureHeader(change.path)} />
            {/if}
          </div>
        {/each}
      </div>
    {/if}
  </div>
</div>

<style>
  .view {
    display: flex;
    flex-direction: column;
    height: 100%;
  }

  .head {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 8px 10px 8px 16px;
    border-bottom: 1px solid var(--line);
  }

  .head .selectable {
    flex: 1;
  }

  .sizes {
    flex: none;
    color: var(--faint);
    font-size: 12px;
  }

  .body {
    flex: 1;
    min-height: 0;
  }

  .editor {
    height: 100%;
  }

  .pair {
    display: grid;
    grid-template-columns: 1fr 1fr;
    height: 100%;
  }

  .pair > div {
    position: relative;
    min-width: 0;
  }

  .pair > div + div {
    border-left: 1px solid var(--line);
  }
</style>
