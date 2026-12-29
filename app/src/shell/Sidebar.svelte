<script lang="ts">
  import ChevronDown from "@lucide/svelte/icons/chevron-down";
  import ChevronRight from "@lucide/svelte/icons/chevron-right";
  import GitCompare from "@lucide/svelte/icons/git-compare";
  import Languages from "@lucide/svelte/icons/languages";
  import Package from "@lucide/svelte/icons/package";
  import Plus from "@lucide/svelte/icons/plus";
  import Search from "@lucide/svelte/icons/search";
  import Settings from "@lucide/svelte/icons/settings";
  import X from "@lucide/svelte/icons/x";

  import { app, type FileTab, type OpenPackage, type ToolTab } from "../lib/app.svelte";
  import FileIcon from "../lib/FileIcon.svelte";
  import { baseName } from "../lib/files";
  import { t } from "../lib/i18n.svelte";
  import { showMenu } from "../lib/Menu.svelte";

  const TOOLS: { kind: ToolTab["kind"]; Icon: typeof Package }[] = [
    { kind: "mods", Icon: Package },
    { kind: "languages", Icon: Languages },
    { kind: "compare", Icon: GitCompare },
    { kind: "settings", Icon: Settings },
  ];

  let filter = $state("");
  let collapsed = $state<Record<number, boolean>>({});

  const words = $derived(filter.toLowerCase().split(/\s+/).filter(Boolean));
  const shown = (item: OpenPackage) =>
    app.tabs.filter(
      (tab): tab is FileTab =>
        tab.kind === "file" && tab.package === item.id && words.every((word) => tab.path.toLowerCase().includes(word)),
    );

  function packageMenu(event: MouseEvent, item: OpenPackage) {
    showMenu(event, [
      { label: t("copy.path"), run: () => void navigator.clipboard.writeText(item.path) },
      { label: t("package.close"), run: () => app.closePackage(item.id), danger: true },
    ]);
  }

  function auxclick(event: MouseEvent, key: string) {
    if (event.button === 1) app.closeTab(key);
  }
</script>

{#snippet close(key: string)}
  <button class="close" title="{t('tab.close')} (Ctrl+W)" onclick={() => app.closeTab(key)}><X size={13} /></button>
{/snippet}

<nav>
  <button class="add" onclick={() => app.pickPackage()}><Plus size={17} />{t("package.open")}</button>

  <div class="list">
    {#each app.packages as item (item.id)}
      {const tabs = $derived(shown(item))}
      <button
        class={["group", { current: item.id === app.packageId }]}
        title={item.path}
        onclick={() => (app.packageId = item.id)}
        oncontextmenu={(event) => packageMenu(event, item)}
      >
        <i style:background={item.color}></i>
        <span class="ellipsis">{item.name.replace(/\.kspkg$/i, "")}</span>
        {#if tabs.length}
          <span
            class="count"
            role="presentation"
            onclick={(event) => {
              event.stopPropagation();
              collapsed[item.id] = !collapsed[item.id];
            }}
          >
            {#if collapsed[item.id]}<ChevronRight size={14} />{:else}<ChevronDown size={14} />{/if}
            {tabs.length}
          </span>
        {/if}
      </button>
      {#if !collapsed[item.id]}
        {#each tabs as tab (tab.key)}
          <div class={["tab", { active: tab.key === app.activeKey }]} title={tab.path}>
            <button
              class={["open", { preview: tab.preview }]}
              onclick={() => app.activate(tab.key)}
              ondblclick={() => (tab.preview = false)}
              onauxclick={(event) => auxclick(event, tab.key)}
            >
              <FileIcon path={tab.path} />
              <span class="ellipsis">{baseName(tab.path)}</span>
            </button>
            {@render close(tab.key)}
          </div>
        {/each}
      {/if}
    {/each}

    <div class="heading">{t("tools")}</div>
    {#each TOOLS as { kind, Icon } (kind)}
      <div class={["tab", { active: app.activeKey === kind }]}>
        <button class="open" onclick={() => app.openTool(kind)} onauxclick={(event) => auxclick(event, kind)}>
          <Icon size={15} strokeWidth={1.7} />
          <span class="ellipsis">{t(`tool.${kind}`)}</span>
        </button>
        {#if app.tabs.some((tab) => tab.key === kind)}{@render close(kind)}{/if}
      </div>
    {/each}
  </div>

  <label class="filter">
    <Search size={14} />
    <input placeholder={t("tab.filter")} bind:value={filter} spellcheck="false" />
  </label>
</nav>

<style>
  nav {
    display: flex;
    flex-direction: column;
    flex: none;
    width: 262px;
    padding: 6px 8px 0 12px;
  }

  .add {
    display: flex;
    align-items: center;
    gap: 10px;
    height: 36px;
    padding: 0 10px;
    border-radius: 9px;
    font-size: 14px;
  }

  .add:hover {
    background: var(--hover);
  }

  .list {
    flex: 1;
    overflow-y: auto;
    margin-right: -6px;
    padding: 6px 6px 12px 0;
  }

  .group {
    display: flex;
    align-items: center;
    gap: 9px;
    width: 100%;
    height: 32px;
    margin-top: 8px;
    padding: 0 10px;
    border-radius: 8px;
    color: var(--dim);
    font-size: 13.5px;
  }

  .group:hover,
  .group.current {
    color: var(--text);
  }

  i {
    flex: none;
    width: 9px;
    height: 9px;
    border-radius: 50%;
  }

  .count {
    display: flex;
    align-items: center;
    gap: 5px;
    margin-left: auto;
    color: var(--dim);
  }

  .heading {
    margin: 18px 10px 4px;
    color: var(--faint);
    font-size: 12px;
  }

  .tab {
    display: flex;
    align-items: center;
    height: 34px;
    border: 1px solid transparent;
    border-radius: 9px;
    color: var(--dim);
  }

  .tab:hover {
    background: var(--hover);
  }

  .tab.active {
    border-color: var(--line-strong);
    background: #111;
    color: var(--text);
  }

  .open {
    display: flex;
    align-items: center;
    gap: 11px;
    flex: 1;
    min-width: 0;
    height: 100%;
    padding: 0 4px 0 10px;
    font-size: 13.5px;
  }

  .open :global(svg) {
    flex: none;
  }

  .open.preview span {
    font-style: italic;
  }

  .close {
    display: none;
    place-items: center;
    width: 22px;
    height: 22px;
    margin-right: 6px;
    border-radius: 6px;
    color: var(--dim);
  }

  .tab:hover .close,
  .tab.active .close {
    display: grid;
  }

  .close:hover {
    background: var(--active);
    color: var(--text);
  }

  .filter {
    display: flex;
    align-items: center;
    gap: 9px;
    height: 34px;
    padding: 0 12px;
    border-radius: 9px;
    background: #0e0e0e;
    color: var(--dim);
  }

  .filter input {
    flex: 1;
    min-width: 0;
    border: 0;
    background: none;
    outline: none;
  }

  .filter input::placeholder {
    color: var(--faint);
  }
</style>
