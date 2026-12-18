<script lang="ts">
  import { onMount } from "svelte";
  import { viewer } from "../lib/viewer.svelte";
  import { modKey } from "../lib/format";
  import { t } from "../lib/i18n.svelte";

  let input: HTMLInputElement;
  let timer: ReturnType<typeof setTimeout> | undefined;

  const s = $derived(viewer.search);
  const count = $derived(s.results?.hits.length ?? 0);
  const status = $derived(
    s.error
      ? t("Search failed")
      : !s.query.trim()
        ? ""
        : s.busy && !s.results
          ? t("Searching…")
          : count === 0
            ? t("No matches")
            : t("{n} of {count}", { n: s.index + 1, count: `${count}${s.results?.truncated ? "+" : ""}` }),
  );

  function schedule() {
    clearTimeout(timer);
    timer = setTimeout(() => void viewer.runSearch(), 220);
  }

  function onKeydown(e: KeyboardEvent) {
    if (e.key === "Enter") {
      e.preventDefault();
      clearTimeout(timer);
      if (viewer.search.results && !viewer.search.busy) viewer.stepHit(e.shiftKey ? -1 : 1);
      else void viewer.runSearch();
    } else if (e.key === "Escape") {
      e.preventDefault();
      close();
    }
  }

  function toggle(option: "matchCase" | "wholeWord") {
    viewer.search.options[option] = !viewer.search.options[option];
    void viewer.runSearch();
    input.focus();
  }

  function close() {
    clearTimeout(timer);
    viewer.closeSearch();
    viewer.scroller?.focus({ preventScroll: true });
  }

  export function focus() {
    input.focus();
    input.select();
  }

  onMount(() => {
    focus();
    return () => clearTimeout(timer);
  });
</script>

<div class="bar" role="search">
  <svg class="glass" viewBox="0 0 16 16" width="14" height="14" aria-hidden="true">
    <circle cx="7" cy="7" r="4.5" fill="none" stroke="currentColor" />
    <line x1="10.5" y1="10.5" x2="14" y2="14" stroke="currentColor" stroke-linecap="round" />
  </svg>
  <input
    bind:this={input}
    bind:value={viewer.search.query}
    oninput={schedule}
    onkeydown={onKeydown}
    placeholder={t("Find in document")}
    aria-label={t("Find in document")}
    spellcheck="false"
  />
  <button
    class="opt"
    class:on={s.options.matchCase}
    aria-pressed={s.options.matchCase}
    title={t("Match case")}
    onclick={() => toggle("matchCase")}>Aa</button
  >
  <button
    class="opt"
    class:on={s.options.wholeWord}
    aria-pressed={s.options.wholeWord}
    title={t("Whole words")}
    onclick={() => toggle("wholeWord")}><u>ab</u></button
  >
  <span class="status" aria-live="polite">{status}</span>
  <button class="icon" title="{t("Previous")} (Shift+Enter)" aria-label={t("Previous match")} disabled={!count} onclick={() => viewer.stepHit(-1)}>
    <svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true"><path d="M4 10l4-4 4 4" fill="none" stroke="currentColor" stroke-width="1.3" /></svg>
  </button>
  <button class="icon" title="{t("Next")} (Enter)" aria-label={t("Next match")} disabled={!count} onclick={() => viewer.stepHit(1)}>
    <svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true"><path d="M4 6l4 4 4-4" fill="none" stroke="currentColor" stroke-width="1.3" /></svg>
  </button>
  <button class="icon" title="{t("Close")} (Esc)" aria-label={t("Close search")} onclick={close}>
    <svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true"><path d="M4 4l8 8M12 4l-8 8" stroke="currentColor" stroke-width="1.3" /></svg>
  </button>
  <kbd class="hint">{modKey}F</kbd>
</div>

<style>
  .bar {
    height: 38px;
    flex: none;
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 0 8px 0 12px;
    background: var(--surface);
    border-bottom: 1px solid var(--line);
  }
  .glass {
    color: var(--muted);
    flex: none;
  }
  input {
    width: 280px;
    padding: 4px 6px;
    border-color: transparent;
    background: transparent;
  }
  input:focus {
    box-shadow: none;
    border-color: transparent;
  }
  .opt {
    padding: 2px 6px;
    font-size: 12px;
    color: var(--muted);
  }
  .opt.on {
    color: var(--accent);
    background: var(--accent-soft);
  }
  .status {
    min-width: 90px;
    padding: 0 6px;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }
  .icon {
    padding: 4px;
    display: grid;
    place-items: center;
  }
  .hint {
    margin-left: auto;
  }
</style>
