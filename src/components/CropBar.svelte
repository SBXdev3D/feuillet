<script lang="ts">
  // Crop Pages controls, under the toolbar while cropping.
  import { onMount } from "svelte";
  import { crop, type CropScope } from "../lib/crop.svelte";
  import { t } from "../lib/i18n.svelte";

  const SCOPES: CropScope[] = ["page", "all", "range"];
  const pages = $derived(crop.pages());
  const problem = $derived(typeof pages === "string" ? pages : "");
  let bar = $state<HTMLElement>();

  onMount(() => {
    // Keyboard users start on the box itself.
    setTimeout(() => document.querySelector<HTMLElement>(".crop .box")?.focus({ preventScroll: true }), 50);
  });
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div
  class="bar"
  role="toolbar"
  aria-label={t("Crop Pages")}
  tabindex="-1"
  bind:this={bar}
  onkeydown={(e) => {
    if (e.key === "Escape") {
      e.preventDefault();
      crop.stop();
    }
  }}
>
  <span class="title">{t("Crop Pages")}</span>
  <span class="hint">{t("Drag the box or its handles, or draw a new one.")}</span>
  <select aria-label={t("Which pages")} bind:value={crop.scope}>
    {#each SCOPES as s (s)}
      <option value={s}>{crop.scopeLabel(s)}</option>
    {/each}
  </select>
  {#if crop.scope === "range"}
    <input class="range" aria-label={t("Pages to crop")} placeholder="1-3, 5" bind:value={crop.range} />
  {/if}
  {#if problem}<span class="problem" role="alert">{problem}</span>{/if}
  <span class="grow"></span>
  <button disabled={!!problem} onclick={() => crop.apply("trim")} title={t("Cut each page to its content, keeping a little white")}>{t("Trim White Margins")}</button>
  <button disabled={!!problem} onclick={() => crop.apply("reset")}>{t("Show Whole Page")}</button>
  <button onclick={() => crop.stop()}>{t("Cancel")}</button>
  <button class="primary" disabled={!!problem} onclick={() => crop.apply("box")}>{t("Crop")}</button>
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
  .hint {
    color: var(--muted);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    min-width: 0;
  }
  .range {
    width: 110px;
  }
  .problem {
    color: var(--danger);
    white-space: nowrap;
  }
  .grow {
    flex: 1;
  }
</style>
