<script lang="ts">
  import Copy from "@lucide/svelte/icons/copy";
  import Download from "@lucide/svelte/icons/download";
  import Info from "@lucide/svelte/icons/info";

  import * as api from "../lib/api";
  import { app, type FileTab } from "../lib/app.svelte";
  import FileIcon from "../lib/FileIcon.svelte";
  import { baseName, modes, textureHeader } from "../lib/files";
  import { formatBytes, t } from "../lib/i18n.svelte";
  import DataView from "../viewers/DataView.svelte";
  import FontView from "../viewers/FontView.svelte";
  import HexView from "../viewers/HexView.svelte";
  import ImageView from "../viewers/ImageView.svelte";
  import StringsView from "../viewers/StringsView.svelte";
  import TextureView from "../viewers/TextureView.svelte";
  import TextView from "../viewers/TextView.svelte";

  let { tab }: { tab: FileTab } = $props();

  const available = $derived(modes(tab.path));
  const mode = $derived(tab.mode ?? available[0]!);
  const parts = $derived(tab.path.split("\\"));
  let info = $state<api.FileInfo | null>(null);
  let details = $state(false);

  $effect(() => {
    void app.attempt(async () => (info = await api.fileInfo(tab.package, tab.file)));
  });

  const extract = () => info && app.extract(tab.package, { files: [tab.file] }, info.size, baseName(tab.path));
</script>

<header>
  <FileIcon path={tab.path} />
  <div class="path selectable" title={tab.path}>
    <bdi>{#each parts as part, at (at)}{#if at}<span class="slash">›</span>{/if}<span class={{ last: at === parts.length - 1 }}
        >{part}</span
      >{/each}</bdi>
  </div>
  {#if info}<span class="size">{formatBytes(info.size)}</span>{/if}
  {#if available.length > 1}
    <div class="modes">
      {#each available as option (option)}
        <button class={{ on: option === mode }} onclick={() => (tab.mode = option)}>{t(`mode.${option}`)}</button>
      {/each}
    </div>
  {/if}
  <button class={["icon", { on: details }]} title={t("file.details")} onclick={() => (details = !details)}
    ><Info size={16} /></button
  >
  <button class="icon" title={t("copy.path")} onclick={() => navigator.clipboard.writeText(tab.path)}
    ><Copy size={15} /></button
  >
  <button class="button" onclick={extract}><Download size={15} />{t("extract")}</button>
</header>

{#if details && info}
  <dl>
    <div><dt>{t("file.size")}</dt><dd class="mono selectable">{info.size}</dd></div>
    <div><dt>{t("file.offset")}</dt><dd class="mono selectable">0x{info.offset.toString(16)}</dd></div>
    <div><dt>{t("file.hash")}</dt><dd class="mono selectable">{info.hash}</dd></div>
    <div><dt>{t("file.encrypted")}</dt><dd>{info.encrypted ? t("yes") : t("no")}</dd></div>
  </dl>
{/if}

<section>
  {#if mode === "model"}
    {#await import("../viewers/model/ModelView.svelte") then { default: ModelView }}
      <ModelView packageId={tab.package} path={tab.path} />
    {/await}
  {:else if mode === "texture"}
    <TextureView packageId={tab.package} path={textureHeader(tab.path)} />
  {:else if mode === "image"}
    <ImageView packageId={tab.package} file={tab.file} path={tab.path} />
  {:else if mode === "font"}
    <FontView packageId={tab.package} file={tab.file} />
  {:else if mode === "text"}
    <TextView packageId={tab.package} file={tab.file} path={tab.path} />
  {:else if mode === "data"}
    <DataView packageId={tab.package} file={tab.file} />
  {:else if mode === "strings"}
    <StringsView packageId={tab.package} file={tab.file} />
  {:else if info}
    <HexView packageId={tab.package} file={tab.file} size={info.size} />
  {/if}
</section>

<style>
  header {
    display: flex;
    align-items: center;
    gap: 8px;
    flex: none;
    height: 46px;
    padding: 0 10px 0 16px;
    border-bottom: 1px solid var(--line);
    color: var(--dim);
  }

  header > :global(svg) {
    flex: none;
  }

  .path {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    direction: rtl;
    text-align: left;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .path bdi {
    direction: ltr;
  }

  .slash {
    margin: 0 6px;
    color: var(--faint);
  }

  .last {
    color: var(--text);
  }

  .size {
    flex: none;
    margin-right: 6px;
    font-size: 12px;
  }

  .modes {
    display: flex;
    flex: none;
    padding: 2px;
    border: 1px solid var(--line);
    border-radius: 8px;
  }

  .modes button {
    height: 22px;
    padding: 0 9px;
    border-radius: 6px;
    font-size: 12px;
  }

  .modes button:hover {
    color: var(--text);
  }

  .modes button.on {
    background: var(--active);
    color: var(--text);
  }

  dl {
    display: flex;
    flex-wrap: wrap;
    gap: 6px 28px;
    flex: none;
    margin: 0;
    padding: 10px 16px;
    border-bottom: 1px solid var(--line);
  }

  dl div {
    display: flex;
    gap: 8px;
  }

  dt {
    color: var(--faint);
  }

  dd {
    margin: 0;
  }

  section {
    position: relative;
    flex: 1;
    min-height: 0;
  }
</style>
