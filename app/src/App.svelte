<script lang="ts">
  import { getCurrentWebview } from "@tauri-apps/api/webview";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { onMount } from "svelte";

  import { app } from "./lib/app.svelte";
  import Menu from "./lib/Menu.svelte";
  import FilePanel from "./shell/FilePanel.svelte";
  import Sidebar from "./shell/Sidebar.svelte";
  import TitleBar from "./shell/TitleBar.svelte";
  import Toasts from "./shell/Toasts.svelte";
  import CompareView from "./views/CompareView.svelte";
  import FileView from "./views/FileView.svelte";
  import LanguagesView from "./views/LanguagesView.svelte";
  import ModsView from "./views/ModsView.svelte";
  import SettingsView from "./views/SettingsView.svelte";
  import WelcomeView from "./views/WelcomeView.svelte";

  let dropping = $state(false);
  let search = $state<HTMLInputElement>();
  let mods = $state<ModsView>();

  onMount(() => {
    void getCurrentWindow().show();
    void app.start();
    const listening = getCurrentWebview().onDragDropEvent(({ payload }) => {
      dropping = payload.type === "enter" || payload.type === "over";
      if (payload.type === "drop") void drop(payload.paths);
    });
    return () => void listening.then((stop) => stop());
  });

  async function drop(paths: string[]) {
    if (app.active?.kind === "mods" && mods) return mods.add(paths);
    for (const path of paths.filter((path) => path.toLowerCase().endsWith(".kspkg"))) await app.openPackage(path);
  }

  /** The Latin letter of a key; on other layouts, the letter at its place on a US keyboard. */
  function letter({ key, code }: KeyboardEvent): string {
    return /^[a-z]$/i.test(key) ? key.toLowerCase() : code.replace(/^Key/, "").toLowerCase();
  }

  function keydown(event: KeyboardEvent) {
    if (!event.ctrlKey || event.altKey) return;
    const key = letter(event);
    if (key === "p" || (event.shiftKey && key === "f")) {
      app.filesVisible = true;
      requestAnimationFrame(() => search?.select());
    } else if (key === "w") {
      if (app.activeKey) app.closeTab(app.activeKey);
    } else if (key === "o") {
      void app.pickPackage();
    } else if (key === "b") {
      app.filesVisible = !app.filesVisible;
    } else if (key === "tab" && app.tabs.length > 1) {
      const at = app.tabs.findIndex((tab) => tab.key === app.activeKey);
      const next = app.tabs.at((at + (event.shiftKey ? -1 : 1)) % app.tabs.length);
      if (next) app.activate(next.key);
    } else {
      return;
    }
    event.preventDefault();
  }
</script>

<svelte:window onkeydown={keydown} oncontextmenu={(event) => event.preventDefault()} />

<div class="shell">
  <TitleBar />
  <div class="body">
    <Sidebar />
    <main class={{ dropping }}>
      {#if app.active?.kind === "file"}
        {#key app.active.key}
          <FileView tab={app.active} />
        {/key}
      {:else if !app.active}
        <WelcomeView />
      {/if}
      <!-- Tools keep their state while another tab is shown. -->
      {#each app.tabs as tab (tab.key)}
        {#if tab.kind !== "file"}
          <div class="tool" hidden={tab.key !== app.activeKey}>
            {#if tab.kind === "mods"}
              <ModsView bind:this={mods} />
            {:else if tab.kind === "languages"}
              <LanguagesView />
            {:else if tab.kind === "compare"}
              <CompareView />
            {:else}
              <SettingsView />
            {/if}
          </div>
        {/if}
      {/each}
    </main>
    {#if app.filesVisible && app.package}
      {#key `${app.package.id}:${app.package.revision}`}
        <FilePanel item={app.package} bind:search />
      {/key}
    {/if}
  </div>
</div>
<Menu />
<Toasts />

<style>
  .shell {
    display: grid;
    grid-template: 44px minmax(0, 1fr) / minmax(0, 1fr);
    height: 100%;
  }

  .body {
    display: flex;
    min-height: 0;
    padding: 0 8px 8px 0;
  }

  main {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-width: 0;
    overflow: hidden;
    border: 1px solid var(--line);
    border-radius: 12px;
    background: var(--bg);
  }

  .tool {
    display: flex;
    flex-direction: column;
    height: 100%;
  }

  .tool[hidden] {
    display: none;
  }

  main.dropping {
    border-color: var(--accent);
  }
</style>
