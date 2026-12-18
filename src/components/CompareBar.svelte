<script lang="ts">
  // Compare: progress while it runs, then the changes one at a time, with the
  // documents' names, stepping, and Compare Again when either has changed.
  import { compare, describe } from "../lib/compare.svelte";
  import { session } from "../lib/stores.svelte";
  import { t, tn } from "../lib/i18n.svelte";

  const name = (id: number | null) => session.tabs.find((t) => t.doc.id === id)?.doc.fileName ?? t("Untitled");
  const changes = $derived(compare.result?.changes ?? []);
  const fraction = $derived(compare.progress && compare.progress.total ? compare.progress.done / compare.progress.total : 0);
  const counts = $derived.by(() => {
    const text = changes.filter((c) => c.kind === "inserted" || c.kind === "deleted" || c.kind === "replaced").length;
    const looks = changes.filter((c) => c.kind === "visual").length;
    const pages = changes.length - text - looks;
    const part = (n: number, one: string, many: string) => (n ? tn(n, one, many) : "");
    return [
      part(text, "{n} text change", "{n} text changes"),
      part(looks, "{n} visual change", "{n} visual changes"),
      part(pages, "{n} page added or removed", "{n} pages added or removed"),
    ]
      .filter(Boolean)
      .join(", ");
  });

  function keys(e: KeyboardEvent) {
    if (!compare.result || !changes.length || e.target instanceof HTMLInputElement || e.target instanceof HTMLTextAreaElement) return;
    if (e.altKey && (e.key === "ArrowDown" || e.key === "ArrowUp")) {
      e.preventDefault();
      compare.step(e.key === "ArrowDown" ? 1 : -1);
    }
  }
</script>

<svelte:window onkeydown={keys} />

<div class="bar" role="region" aria-label={t("Compare")}>
  {#if compare.running}
    <span class="text">{t("Comparing {old} with {new}…", { old: name(compare.old), new: name(compare.new) })}</span>
    <div class="progress" role="progressbar" aria-valuemin="0" aria-valuemax="100" aria-valuenow={Math.round(fraction * 100)}>
      <div class="fill" style:width="{fraction * 100}%"></div>
    </div>
    <button onclick={() => compare.cancel()}>{t("Cancel")}</button>
  {:else if compare.error}
    <span class="text error" role="alert">{t("Couldn't compare: {error}", { error: compare.error })}</span>
    <button onclick={() => compare.clear()}>{t("Close")}</button>
  {:else if compare.result}
    <span class="legend" aria-hidden="true"><i class="removed"></i>{name(compare.old)} <i class="added"></i>{name(compare.new)}</span>
    {#if changes.length === 0}
      <span class="text" role="status">{t("No differences: the text and the pages are the same.")}</span>
    {:else}
      <span class="count" role="status">{counts}</span>
      <button class="step" aria-label={t("Previous change")} title="{t('Previous change')} (⌥↑)" onclick={() => compare.step(-1)}>‹</button>
      <span class="at">{t("{n} of {count}", { n: compare.index + 1, count: changes.length })}</span>
      <button class="step" aria-label={t("Next change")} title="{t('Next change')} (⌥↓)" onclick={() => compare.step(1)}>›</button>
      <span class="text current" title={compare.current ? describe(compare.current) : ""}>{compare.current ? describe(compare.current) : ""}</span>
    {/if}
    {#if compare.result.coarse}<span class="note" title={t("The documents differ so much that some changes cover more than what changed")}>{t("approximate")}</span>{/if}
    {#if compare.stale}
      <button onclick={() => void compare.again()}>{t("Compare Again")}</button>
    {:else if !compare.shown}
      <button onclick={() => compare.old !== null && session.activate(compare.old).then(() => session.showBeside(compare.new))}>{t("Show")}</button>
    {/if}
    <button class="close" aria-label={t("Close comparison")} title={t("Close")} onclick={() => compare.clear()}>×</button>
  {/if}
</div>

<style>
  .bar {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 5px 12px;
    background: var(--surface);
    border-bottom: 1px solid var(--line);
    font-size: 12px;
    min-width: 0;
  }
  .text {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .current {
    flex: 1;
  }
  .count {
    color: var(--muted);
    white-space: nowrap;
  }
  .at {
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
  }
  .step {
    padding: 0 7px;
    font-size: 15px;
    line-height: 1.2;
  }
  .legend {
    display: flex;
    align-items: center;
    gap: 4px;
    color: var(--muted);
    white-space: nowrap;
    max-width: 30%;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .legend i {
    display: inline-block;
    width: 10px;
    height: 10px;
    border-radius: 2px;
    margin-left: 4px;
  }
  .legend .removed {
    background: rgba(230, 60, 60, 0.5);
  }
  .legend .added {
    background: rgba(40, 170, 90, 0.5);
  }
  .note {
    color: var(--muted);
    font-style: italic;
  }
  .progress {
    flex: 1;
    height: 6px;
    border-radius: 3px;
    background: var(--line);
    overflow: hidden;
  }
  .fill {
    height: 100%;
    background: var(--accent);
    transition: width 0.2s;
  }
  .error {
    flex: 1;
    color: var(--danger);
  }
  .close {
    margin-left: auto;
    padding: 0 7px;
  }
</style>
