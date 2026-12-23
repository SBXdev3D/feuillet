<script lang="ts">
  // Read Aloud controls, under the toolbar while reading: pause, voice,
  // speed and stop. Clicking a word on a page reads from there.
  import { RATES, speech } from "../lib/speech.svelte";
  import { t } from "../lib/i18n.svelte";

  const voices = $derived(speech.sortedVoices());
  const status = $derived(
    speech.notice ||
      (speech.voices.length === 0 && speech.available
        ? t("No voices are installed")
        : speech.paused
          ? t("Paused")
          : speech.speaking
            ? t("Reading page {n}", { n: (speech.spot?.page ?? 0) + 1 })
            : t("Click a word to read from there")),
  );

  function onKeydown(e: KeyboardEvent) {
    if (e.key === "Escape") {
      e.preventDefault();
      speech.stop();
    }
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div class="bar" role="toolbar" aria-label={t("Read Aloud")} tabindex="-1" onkeydown={onKeydown}>
  <svg class="mark" viewBox="0 0 16 16" width="14" height="14" aria-hidden="true">
    <path d="M2 6h2.5L8 3v10l-3.5-3H2z" fill="none" stroke="currentColor" stroke-linejoin="round" />
    <path d="M10.5 5.5a3.5 3.5 0 0 1 0 5M12 3.5a6 6 0 0 1 0 9" fill="none" stroke="currentColor" stroke-linecap="round" />
  </svg>
  <button
    class="icon"
    title={speech.speaking && !speech.paused ? t("Pause") : t("Read")}
    aria-label={speech.speaking && !speech.paused ? t("Pause") : t("Read")}
    onclick={() => speech.toggle()}
  >
    {#if speech.speaking && !speech.paused}
      <svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true"><path d="M5 3.5v9M11 3.5v9" stroke="currentColor" stroke-width="2" /></svg>
    {:else}
      <svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true"><path d="M5 3l8 5-8 5z" fill="currentColor" /></svg>
    {/if}
  </button>
  <select
    aria-label={t("Voice")}
    title={t("Voice")}
    value={speech.voiceURI}
    onchange={(e) => speech.setVoice((e.currentTarget as HTMLSelectElement).value)}
  >
    <option value="">{t("System voice")}</option>
    {#each voices as v (v.voiceURI)}
      <option value={v.voiceURI}>{v.name} ({v.lang})</option>
    {/each}
  </select>
  <select
    aria-label={t("Speed")}
    title={t("Speed")}
    value={String(speech.rate)}
    onchange={(e) => speech.setRate(Number((e.currentTarget as HTMLSelectElement).value))}
  >
    {#each RATES as r (r)}
      <option value={String(r)}>{r.toLocaleString(undefined, { maximumFractionDigits: 2 })}×</option>
    {/each}
  </select>
  <span class="status" aria-live="polite">{status}</span>
  <button class="icon" title="{t("Stop Reading")} (Esc)" aria-label={t("Stop Reading")} onclick={() => speech.stop()}>
    <svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true"><path d="M4 4l8 8M12 4l-8 8" stroke="currentColor" stroke-width="1.3" /></svg>
  </button>
</div>

<style>
  .bar {
    height: 38px;
    flex: none;
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 0 8px 0 12px;
    background: var(--surface);
    border-bottom: 1px solid var(--line);
  }
  .mark {
    color: var(--muted);
    flex: none;
  }
  select {
    max-width: 220px;
  }
  .status {
    flex: 1;
    min-width: 0;
    padding: 0 6px;
    color: var(--muted);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .icon {
    padding: 4px;
    display: grid;
    place-items: center;
  }
</style>
