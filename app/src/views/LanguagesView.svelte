<script lang="ts">
  import Check from "@lucide/svelte/icons/check";
  import { untrack } from "svelte";
  import { SvelteSet } from "svelte/reactivity";

  import * as api from "../lib/api";
  import { app } from "../lib/app.svelte";
  import { t } from "../lib/i18n.svelte";
  import Message from "../viewers/Message.svelte";
  import ToolPage from "./ToolPage.svelte";

  let languages = $state<api.GameLanguage[]>([]);
  let problem = $state<api.GameLanguages["problem"]>(null);
  let error = $state<string | null>(null);
  let busy = $state(false);
  const chosen = new SvelteSet<string>();

  const installed = $derived(languages.some((language) => language.installed));

  // The view stays alive in the background, and other mods can disturb the pack meanwhile.
  $effect(() => {
    if (app.activeKey === "languages") void untrack(load);
  });

  async function load(reset = !languages.length) {
    try {
      ({ languages, problem } = await api.languages());
      if (!reset) return;
      chosen.clear();
      for (const language of languages) if (language.installed) chosen.add(language.code);
    } catch (reason) {
      error = api.errorText(reason);
    }
  }

  const toggle = (code: string) => (chosen.has(code) ? chosen.delete(code) : chosen.add(code));

  async function apply() {
    busy = true;
    await app.attempt(async () => {
      const built = await api.installLanguages([...chosen]);
      if (built) await app.packageChanged(built.path);
      if (built?.lost.length) app.toast(t("languages.lost"), "error");
      else app.toast(built ? t("languages.done") : t("languages.removed"));
      await load(true);
    });
    busy = false;
  }
</script>

{#if error}
  <Message text={error} error />
{:else}
  <ToolPage title={t("tool.languages")} hint={t("languages.hint")}>
    <div class="grid">
      {#each languages as language (language.code)}
        <button class={{ on: chosen.has(language.code) }} disabled={busy} onclick={() => toggle(language.code)}>
          <span class="box">{#if chosen.has(language.code)}<Check size={13} strokeWidth={3} />{/if}</span>
          <span class="name">{language.name}</span>
          <span class="state">
            {#if language.installed}{t("languages.installed")} ·
            {/if}{Math.floor((language.translated / language.total) * 100)}%
          </span>
        </button>
      {/each}
    </div>
    {#if problem}<div class="problem">{t(`languages.${problem}`)}</div>{/if}
    <div class="actions">
      <button class="button primary" disabled={busy || (!chosen.size && !installed)} onclick={apply}>
        {busy ? t("languages.busy") : chosen.size ? t("languages.install") : t("languages.remove")}
      </button>
      <span>{t("languages.after")}</span>
    </div>
  </ToolPage>
{/if}

<style>
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(250px, 1fr));
    gap: 8px;
  }

  .grid button {
    display: flex;
    align-items: center;
    gap: 12px;
    height: 48px;
    padding: 0 14px;
    border: 1px solid var(--line);
    border-radius: 11px;
  }

  .grid button:hover {
    background: var(--raised);
  }

  .grid button.on {
    border-color: var(--accent-line);
    background: var(--accent-bg);
  }

  .box {
    display: grid;
    place-items: center;
    width: 18px;
    height: 18px;
    border: 1px solid var(--line-strong);
    border-radius: 5px;
  }

  .on .box {
    border-color: var(--accent);
    background: var(--accent);
    color: #000;
  }

  .state {
    margin-left: auto;
    color: var(--faint);
    font-size: 12px;
  }

  .problem {
    margin-top: 16px;
    color: var(--amber);
  }

  .actions {
    display: flex;
    align-items: center;
    gap: 14px;
    margin-top: 20px;
    color: var(--faint);
    font-size: 12px;
  }

  .actions button {
    font-size: 13px;
  }
</style>
