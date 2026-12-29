<script lang="ts">
  import FolderSearch from "@lucide/svelte/icons/folder-search";
  import GitCompare from "@lucide/svelte/icons/git-compare";
  import Languages from "@lucide/svelte/icons/languages";
  import Package from "@lucide/svelte/icons/package";

  import { app } from "../lib/app.svelte";
  import { formatBytes, t } from "../lib/i18n.svelte";

  const stock = $derived(app.packages.find((item) => item.path === app.game?.package));

  const KEYS = [
    ["Ctrl P", "files.search.short"],
    ["Ctrl O", "package.open"],
    ["Ctrl W", "tab.close"],
    ["Ctrl B", "files.toggle"],
  ] as const;
</script>

<div class="welcome">
  {#if app.game && stock}
    <h1>Assetto Corsa EVO</h1>
    <p>
      {t("files.count", { count: stock.files })} · {formatBytes(stock.bytes)}
      {#if app.game.build}· {t("game.build", { build: app.game.build })}{/if}
    </p>
  {:else if app.ready && !app.game}
    <h1>{t("game.missing")}</h1>
    <p>{t("game.missing.hint")}</p>
    <button class="button primary" onclick={() => app.pickGameFolder()}
      ><FolderSearch size={15} />{t("game.pick")}</button
    >
  {/if}

  {#if app.ready}
    <div class="cards">
      <button onclick={() => app.openTool("mods")}>
        <Package size={18} /><b>{t("tool.mods")}</b><span>{t("welcome.mods")}</span>
      </button>
      <button onclick={() => app.openTool("languages")}>
        <Languages size={18} /><b>{t("tool.languages")}</b><span>{t("welcome.languages")}</span>
      </button>
      <button onclick={() => app.openTool("compare")}>
        <GitCompare size={18} /><b>{t("tool.compare")}</b><span>{t("welcome.compare")}</span>
      </button>
    </div>
    <dl>
      {#each KEYS as [keys, label] (keys)}<dt>{t(label)}</dt><dd>{keys}</dd>{/each}
    </dl>
  {/if}
</div>

<style>
  .welcome {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    height: 100%;
    padding: 24px;
    text-align: center;
  }

  h1 {
    margin: 0;
    font-size: 24px;
    font-weight: 550;
  }

  p {
    margin: 8px 0 18px;
    color: var(--dim);
  }

  .cards {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 210px));
    gap: 10px;
    margin-top: 18px;
  }

  .cards button {
    display: grid;
    align-content: start;
    gap: 6px;
    padding: 16px;
    border: 1px solid var(--line);
    border-radius: 12px;
    text-align: left;
  }

  .cards button:hover {
    border-color: var(--line-strong);
    background: var(--raised);
  }

  .cards :global(svg) {
    color: var(--accent);
  }

  .cards b {
    margin-top: 6px;
    font-weight: 550;
  }

  .cards span {
    color: var(--dim);
    font-size: 12px;
  }

  dl {
    display: grid;
    grid-template-columns: auto auto;
    gap: 6px 22px;
    margin: 30px 0 0;
    color: var(--faint);
    font-size: 12px;
  }

  dt {
    text-align: right;
  }

  dd {
    margin: 0;
    color: var(--dim);
    text-align: left;
  }
</style>
