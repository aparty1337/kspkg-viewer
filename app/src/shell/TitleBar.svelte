<script lang="ts">
  import Copy from "@lucide/svelte/icons/copy";
  import FolderTree from "@lucide/svelte/icons/folder-tree";
  import GitCompare from "@lucide/svelte/icons/git-compare";
  import Minus from "@lucide/svelte/icons/minus";
  import Plus from "@lucide/svelte/icons/plus";
  import Settings from "@lucide/svelte/icons/settings";
  import X from "@lucide/svelte/icons/x";
  import { getCurrentWindow } from "@tauri-apps/api/window";

  import { app } from "../lib/app.svelte";
  import { baseName } from "../lib/files";
  import { t } from "../lib/i18n.svelte";

  const window = getCurrentWindow();
  const active = $derived(app.active);
  const color = $derived(active?.kind === "file" ? app.packages.find((item) => item.id === active.package)?.color : null);
  const percent = $derived(app.job && app.job.total > 0 ? Math.min(100, (app.job.done / app.job.total) * 100) : 0);
</script>

<header data-tauri-drag-region>
  <div class="brand" data-tauri-drag-region>
    <svg viewBox="0 0 1024 1024" aria-hidden="true">
      <g fill="none" stroke-linecap="round" stroke-linejoin="round" stroke-width="72">
        <path stroke="currentColor" d="M512 180 800 346v332L512 844 224 678V346z" />
        <path stroke="var(--accent)" d="m224 346 288 166 288-166M512 512v332" />
      </g>
    </svg>
    <span>kspkg viewer</span>
  </div>

  {#if active}
    <div class="tab" data-tauri-drag-region>
      <i style:background={color ?? "var(--faint)"}></i>
      <span class="ellipsis">{active.kind === "file" ? baseName(active.path) : t(`tool.${active.kind}`)}</span>
    </div>
  {/if}
  <button class="icon" title="{t('package.open')} (Ctrl+O)" onclick={() => app.pickPackage()}><Plus size={17} /></button>

  {#if app.job}
    <div class="button primary job" style:--percent="{percent}%">
      <span class="ellipsis">{app.job.label}</span>
      <span class="percent">{Math.floor(percent)}%</span>
      <button title={t("job.cancel")} onclick={app.job.cancel}><X size={14} /></button>
    </div>
  {/if}

  <div class="space" data-tauri-drag-region></div>

  <button
    class={["icon", { on: app.filesVisible }]}
    title="{t('files.toggle')} (Ctrl+B)"
    onclick={() => (app.filesVisible = !app.filesVisible)}><FolderTree size={16} /></button
  >
  <button
    class={["icon", { on: active?.kind === "compare" }]}
    title={t("tool.compare")}
    onclick={() => app.openTool("compare")}><GitCompare size={16} /></button
  >
  <button
    class={["icon", { on: active?.kind === "settings" }]}
    title={t("tool.settings")}
    onclick={() => app.openTool("settings")}><Settings size={16} /></button
  >
  <div class="window">
    <button title={t("window.minimize")} onclick={() => window.minimize()}><Minus size={15} /></button>
    <button title={t("window.maximize")} onclick={() => window.toggleMaximize()}><Copy size={12} /></button>
    <button class="close" title={t("window.close")} onclick={() => window.close()}><X size={16} /></button>
  </div>
</header>

<style>
  header {
    display: flex;
    align-items: center;
    gap: 6px;
    padding-left: 16px;
  }

  .brand {
    display: flex;
    align-items: center;
    gap: 9px;
    width: 246px;
    flex: none;
    font-weight: 500;
  }

  .brand svg {
    width: 20px;
    height: 20px;
  }

  .brand > * {
    pointer-events: none;
  }

  .tab {
    display: flex;
    align-items: center;
    gap: 9px;
    min-width: 0;
    max-width: 420px;
    padding: 0 8px;
    font-size: 14px;
  }

  .tab > * {
    pointer-events: none;
  }

  i {
    flex: none;
    width: 9px;
    height: 9px;
    border-radius: 50%;
  }

  .job {
    max-width: 360px;
    margin-left: 6px;
    background: linear-gradient(90deg, #12305f var(--percent), var(--accent-bg) var(--percent));
  }

  .job button {
    display: grid;
    color: inherit;
  }

  .percent {
    min-width: 30px;
    text-align: right;
  }

  .space {
    flex: 1;
    align-self: stretch;
  }

  .window {
    display: flex;
    align-self: stretch;
    margin-left: 6px;
  }

  .window button {
    display: grid;
    place-items: center;
    width: 44px;
    color: var(--dim);
  }

  .window button:hover {
    background: var(--active);
    color: var(--text);
  }

  .window .close:hover {
    background: #c42b1c;
    color: #fff;
  }
</style>
