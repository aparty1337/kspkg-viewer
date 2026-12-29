<script lang="ts">
  import { getVersion } from "@tauri-apps/api/app";
  import { openUrl } from "@tauri-apps/plugin-opener";

  import type { TextureOutput } from "../lib/api";
  import { app } from "../lib/app.svelte";
  import { locale, LOCALES, t } from "../lib/i18n.svelte";
  import ToolPage from "./ToolPage.svelte";

  const REPOSITORY = "https://github.com/aparty1337/kspkg-viewer";
  const OUTPUTS: TextureOutput[] = ["original", "png", "dds"];
</script>

<ToolPage title={t("tool.settings")}>
  <div class="rows">
    <label>
      <span>{t("settings.language")}</span>
      <select class="field" bind:value={locale.code}>
        {#each Object.entries(LOCALES) as [code, name] (code)}<option value={code}>{name}</option>{/each}
      </select>
    </label>
    <label>
      <span>{t("settings.textures")}<small>{t("settings.textures.hint")}</small></span>
      <select
        class="field"
        value={app.textures}
        onchange={(event) => app.setTextures(event.currentTarget.value as TextureOutput)}
      >
        {#each OUTPUTS as output (output)}<option value={output}>{t(`textures.${output}`)}</option>{/each}
      </select>
    </label>
    <div class="row">
      <span>{t("settings.game")}<small class="selectable">{app.game?.folder ?? t("game.missing")}</small></span>
      <button class="button" onclick={() => app.pickGameFolder()}>{t("settings.change")}</button>
    </div>
    <div class="row">
      <span
        >kspkg viewer<small
          >{#await getVersion() then version}{t("settings.version", { version })}{/await}</small
        ></span
      >
      <button class="button" onclick={() => app.attempt(() => openUrl(REPOSITORY))}>GitHub</button>
    </div>
  </div>
</ToolPage>

<style>
  .rows {
    margin-top: 22px;
    border: 1px solid var(--line);
    border-radius: 12px;
  }

  .rows > * {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 20px;
    padding: 12px 14px 12px 16px;
  }

  .rows > * + * {
    border-top: 1px solid var(--line);
  }

  small {
    display: block;
    color: var(--faint);
    font-size: 12px;
  }

  select {
    min-width: 190px;
  }
</style>
