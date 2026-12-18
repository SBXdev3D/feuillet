<script lang="ts">
  // PDF/A Archive: checks the document against PDF/A-2b, the archiving
  // standard, and converts it as one undoable edit.
  import { onMount } from "svelte";
  import { editApi, errorMessage, type PdfaReport } from "../lib/api";
  import { editor } from "../lib/editor.svelte";
  import { session } from "../lib/stores.svelte";

  let { onClose }: { onClose: () => void } = $props();

  let report = $state<PdfaReport | null>(null);
  let busy = $state(false);
  let error = $state<string | null>(null);

  const blockers = $derived(report?.issues.filter((i) => !i.fixable) ?? []);
  const fixable = $derived(report?.issues.filter((i) => i.fixable) ?? []);

  async function check() {
    const doc = session.doc;
    if (!doc) return;
    error = null;
    await editor.settle();
    try {
      report = await editApi.pdfaCheck(doc.id);
    } catch (err) {
      error = errorMessage(err);
    }
  }

  onMount(() => void check());

  async function convert() {
    const doc = session.doc;
    if (!doc) return;
    busy = true;
    error = null;
    await editor.settle();
    try {
      const r = await editApi.pdfaConvert(doc.id);
      await editor.apply(r.state);
      editor.notice = "Converted to PDF/A-2b. Save to keep it.";
      onClose();
    } catch (err) {
      error = errorMessage(err);
      busy = false;
    }
  }
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && !busy && onClose()} />

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="scrim" onclick={(e) => e.target === e.currentTarget && !busy && onClose()}>
  <div class="sheet" role="dialog" aria-modal="true" aria-label="PDF/A Archive" tabindex="-1">
    <h1>PDF/A Archive</h1>
    <p class="lede">PDF/A is the standard for keeping documents readable for decades: everything needed to show them is inside the file.</p>

    {#if !report && !error}
      <p class="muted">Checking…</p>
    {:else if report}
      {#if report.issues.length === 0}
        <p class="status ok" role="status">This document meets PDF/A-2b.</p>
      {:else}
        <p class="status" role="status">
          {report.claimed ? `The file claims PDF/A-${report.claimed.toLowerCase()}, but it` : "This document"}
          doesn't meet PDF/A-2b{blockers.length ? "" : " yet. Converting fixes this"}:
        </p>
        <ul class="issues">
          {#each blockers as issue (issue.id)}<li class="blocker">{issue.message}</li>{/each}
          {#each fixable as issue (issue.id)}<li>{issue.message}</li>{/each}
        </ul>
        {#if blockers.length}
          <p class="muted small">Feuillet can't fix the first {blockers.length === 1 ? "problem" : `${blockers.length} problems`}, so it can't convert this document.</p>
        {:else}
          <p class="muted small">
            Converting embeds fonts, adds the sRGB colour profile and the PDF/A label, and removes scripts, attachments and actions that
            launch or play things. The pages look the same.
          </p>
        {/if}
      {/if}
    {/if}
    {#if error}<p class="error" role="alert">{error}</p>{/if}

    <div class="actions">
      <button onclick={onClose} disabled={busy}>{report?.issues.length === 0 ? "Done" : "Cancel"}</button>
      {#if report && report.issues.length > 0}
        <button class="primary" disabled={busy || blockers.length > 0} onclick={convert}>{busy ? "Converting…" : "Convert to PDF/A"}</button>
      {/if}
    </div>
  </div>
</div>

<style>
  .scrim {
    position: fixed;
    inset: 0;
    z-index: 10;
    display: grid;
    place-items: center;
    padding: 24px;
    background: rgba(0, 0, 0, 0.18);
  }
  .sheet {
    width: min(460px, 100%);
    padding: 28px 32px;
    background: var(--surface);
    border: 1px solid var(--line);
    border-radius: var(--radius);
    box-shadow: 0 12px 40px rgba(0, 0, 0, 0.18);
  }
  h1 {
    margin: 0 0 6px;
    font-size: 20px;
    font-weight: 600;
  }
  .lede,
  .muted {
    color: var(--muted);
  }
  .lede {
    margin: 0 0 14px;
  }
  .small {
    font-size: 12px;
  }
  .status {
    margin: 0 0 6px;
    font-weight: 500;
  }
  .ok::before {
    content: "✓ ";
    color: var(--accent);
  }
  .issues {
    margin: 0 0 10px;
    padding-left: 20px;
  }
  .issues li {
    padding: 2px 0;
  }
  .blocker {
    color: var(--danger);
  }
  .error {
    color: var(--danger);
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 18px;
  }
</style>
