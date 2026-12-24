<script lang="ts">
  // Measure controls, under the toolbar while measuring.
  import { measure, PAPER_UNITS, UNITS, type MeasureTool } from "../lib/measure.svelte";
  import { viewer } from "../lib/viewer.svelte";
  import { t } from "../lib/i18n.svelte";

  const TOOLS: [MeasureTool, string][] = [
    ["distance", "Distance"],
    ["perimeter", "Perimeter"],
    ["area", "Area"],
  ];
  const page = $derived(measure.page ?? viewer.currentPage);
  const source = $derived(measure.describe(page));
  const usesPaper = $derived(!measure.custom && !measure.viewportAt(page, measure.points[0]));
  $effect(() => {
    void measure.loadScales(viewer.currentPage);
  });

  let length = $state(1);
  let unit = $state("m");
  let input = $state<HTMLInputElement>();
  $effect(() => {
    if (measure.calibrating !== null) setTimeout(() => input?.select(), 0);
  });

  const hint = $derived(
    measure.calibrating !== null
      ? ""
      : measure.tool === "calibrate"
        ? t("Click both ends of a length you know.")
        : measure.tool === "distance"
          ? t("Click two points.")
          : t("Click each corner; double-click or press Enter to finish."),
  );

  function key(e: KeyboardEvent) {
    const target = e.target as HTMLElement;
    if (target.tagName === "INPUT" || target.tagName === "SELECT") return;
    if (e.key === "Escape") {
      e.preventDefault();
      if (measure.points.length) measure.reset();
      else measure.stop();
    } else if (e.key === "Enter" && measure.ready) {
      e.preventDefault();
      void measure.finish();
    } else if (e.key === "Backspace" && measure.points.length) {
      e.preventDefault();
      measure.undoPoint();
    }
  }
</script>

<svelte:window onkeydown={key} />

<div class="bar" role="toolbar" aria-label={t("Measure")}>
  <span class="title">{t("Measure")}</span>
  <div class="tools" role="radiogroup" aria-label={t("What to measure")}>
    {#each TOOLS as [id, label] (id)}
      <button role="radio" aria-checked={measure.tool === id} class:on={measure.tool === id} onclick={() => measure.use(id)}>{t(label)}</button>
    {/each}
  </div>
  {#if measure.calibrating !== null}
    <form
      class="calibrate"
      onsubmit={(e) => {
        e.preventDefault();
        measure.calibrate(length, unit);
      }}
    >
      <label>{t("This line is")} <input bind:this={input} type="number" min="0" step="any" bind:value={length} aria-label={t("Known length")} /></label>
      <select bind:value={unit} aria-label={t("Unit")}>
        {#each UNITS as u (u)}<option value={u}>{u}</option>{/each}
      </select>
      <button class="primary" type="submit" disabled={!(length > 0)}>{t("Set Scale")}</button>
      <button type="button" onclick={() => measure.use("distance")}>{t("Cancel")}</button>
    </form>
  {:else}
    <span class="hint">{hint}</span>
    <span class="grow"></span>
    <span class="source">{source}</span>
    {#if usesPaper}
      <select aria-label={t("Unit")} value={measure.paperUnit} onchange={(e) => measure.setPaperUnit((e.target as HTMLSelectElement).value)}>
        {#each Object.keys(PAPER_UNITS) as u (u)}<option value={u}>{u}</option>{/each}
      </select>
    {/if}
    {#if measure.custom}
      <button onclick={() => measure.clearScale()}>{t("Reset Scale")}</button>
    {/if}
    <button class:on={measure.tool === "calibrate"} onclick={() => measure.use("calibrate")} title={t("Measure a length you know to set the scale")}>{t("Set Scale…")}</button>
  {/if}
  <button onclick={() => measure.stop()}>{t("Done")}</button>
</div>

<style>
  .bar {
    height: 40px;
    flex: none;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 0 8px 0 12px;
    background: var(--surface);
    border-bottom: 1px solid var(--line);
  }
  .title {
    font-weight: 600;
  }
  .tools {
    display: flex;
    gap: 2px;
  }
  .on {
    background: var(--accent);
    color: #fff;
    border-color: var(--accent);
  }
  .hint,
  .source {
    color: var(--muted);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    min-width: 0;
  }
  .calibrate {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .calibrate input {
    width: 90px;
  }
  .grow {
    flex: 1;
  }
</style>
